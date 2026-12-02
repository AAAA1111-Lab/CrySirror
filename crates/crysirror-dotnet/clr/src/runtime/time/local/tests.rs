use super::*;

fn method(vm: &mut Runtime, owner: &str, name: &str, instance: bool,
    parameters: Vec<TypeSig>, returned: TypeSig) -> ExternalMethod {
    ExternalMethod { owner: vm.builtin_type(owner), name: name.into(),
        assembly: usize::MAX, method_args: vec![], method_token: None,
        signature: MethodSig { has_this: instance, explicit_this: false,
            generic_arity: 0, params: parameters, return_type: returned,
            calling_convention: 0, sentinel: None } }
}

#[test]
fn conversion_rejects_a_different_time_value_before_touching_zone_state() {
    let mut vm = Runtime::new();
    let date = vm.builtin_type("System.DateTime");
    let e = method(&mut vm, "System.DateTime", "ToUniversalTime", true,
        vec![], TypeSig::ValueType(date.token));
    let duration = vm.time_value("System.TimeSpan", 123, 0, 0);
    let before = vm.heap.stats().allocated_objects;
    assert!(matches!(vm.datetime_call(&e, &[duration.clone()], false),
        Err(Trap::Error(Error::InvalidProgram(_)))));
    let offset = vm.builtin_type("System.DateTimeOffset");
    let e = method(&mut vm, "System.DateTimeOffset", "op_Implicit", false,
        vec![TypeSig::ValueType(date.token)], TypeSig::ValueType(offset.token));
    assert!(matches!(vm.datetime_call(&e, &[duration], true),
        Err(Trap::Error(Error::InvalidProgram(_)))));
    assert_eq!(before, vm.heap.stats().allocated_objects);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn malformed_empty_constructor_is_rejected_without_indexing_arguments() {
    let mut vm = Runtime::new();
    let e = method(&mut vm, "System.DateTime", ".ctor", true, vec![TypeSig::I8], TypeSig::Void);
    assert!(matches!(vm.datetime_call(&e, &[], false), Err(Trap::Error(Error::Unsupported(_)))));
    let mut e = e;
    e.signature.has_this = false;
    e.signature.params.clear();
    assert!(matches!(vm.datetime_call(&e, &[], false), Err(Trap::Error(Error::Unsupported(_)))));
}

#[test]
fn boxed_local_receiver_returns_a_value_and_preserves_ambiguity() {
    let mut vm = Runtime::new();
    let date = vm.builtin_type("System.DateTime");
    let value = vm.time_value("System.DateTime", 123, 2, 1);
    let boxed = vm.heap.allocate(ObjectData::Boxed { ty: date.clone(), value }).unwrap();
    let e = method(&mut vm, "System.DateTime", "ToLocalTime", true,
        vec![], TypeSig::ValueType(date.token));
    let result = vm.datetime_call(&e, &[Value::Object(boxed)], false).unwrap().unwrap();
    assert!(matches!(result, Value::Struct(_)));
    assert_eq!(vm.time_get(&result, TICKS).unwrap(), 123);
    assert_eq!(vm.time_get(&result, KIND).unwrap(), 2);
    assert_eq!(vm.time_get(&result, OFFSET).unwrap(), 1);
}
