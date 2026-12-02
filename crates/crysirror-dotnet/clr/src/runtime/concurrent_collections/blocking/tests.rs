use super::*;

fn method(
    owner: &TypeHandle,
    name: &str,
    params: Vec<TypeSig>,
    returned: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: owner.clone(),
        name: name.into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: returned,
            calling_convention: 0,
            sentinel: None,
        },
    }
}

fn collection(vm: &mut Runtime, capacity: i32) -> (TypeHandle, ObjectRef, RootedObject) {
    let ty = vm.cc_generic(BLOCKING, &[TypeHandle::builtin(8)]);
    let object = vm.cc_instance(ty.clone(), vec![]).unwrap();
    let root = vm.heap.root(object).unwrap();
    vm.blocking_collection_call(
        &method(&ty, ".ctor", vec![TypeSig::I4], TypeSig::Void),
        &[Value::Object(object), Value::I32(capacity)],
    )
    .unwrap()
    .unwrap();
    (ty, object, root)
}

fn add(
    vm: &mut Runtime,
    ty: &TypeHandle,
    object: ObjectRef,
    value: i32,
) -> VmResult<Option<Value>> {
    vm.blocking_collection_call(
        &method(ty, "TryAdd", vec![TypeSig::Var(0)], TypeSig::Bool),
        &[Value::Object(object), Value::I32(value)],
    )
    .unwrap()
}

fn take(
    vm: &mut Runtime,
    ty: &TypeHandle,
    object: ObjectRef,
    output: Value,
) -> VmResult<Option<Value>> {
    vm.blocking_collection_call(
        &method(
            ty,
            "TryTake",
            vec![TypeSig::ByRef(Box::new(TypeSig::Var(0)))],
            TypeSig::Bool,
        ),
        &[Value::Object(object), output],
    )
    .unwrap()
}

#[test]
fn blocking_collection_underlying_allocation_failure_releases_reservation() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(2),
        ..Default::default()
    });
    let (ty, object, _root) = collection(&mut vm, 1);
    let before = vm.heap.get(object).unwrap().clone();
    assert!(matches!(
        add(&mut vm, &ty, object, 7),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.heap.get(object).unwrap(), &before);
    assert_eq!(vm.cc_number(object, FREE).unwrap(), 1);
    assert_eq!(vm.cc_number(object, ADDERS).unwrap(), 0);
    assert!(vm.transient_roots.is_empty());
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 2);
}

#[test]
fn blocking_collection_budget_failure_does_not_consume_capacity() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = collection(&mut vm, 1);
    vm.config.max_steps = Some(vm.steps);
    assert!(matches!(
        add(&mut vm, &ty, object, 7),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.cc_number(object, FREE).unwrap(), 1);
    assert_eq!(vm.cc_number(object, OCCUPIED).unwrap(), 0);
    assert_eq!(vm.cc_number(object, ADDERS).unwrap(), 0);
    assert!(vm.transient_roots.is_empty());
    vm.config.max_steps = None;
    assert_eq!(add(&mut vm, &ty, object, 8).unwrap(), boolean(true));
}

#[test]
fn blocking_collection_malformed_signatures_reject_before_mutation() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = collection(&mut vm, 2);
    add(&mut vm, &ty, object, 1).unwrap();
    let original = method(&ty, "TryAdd", vec![TypeSig::Var(0)], TypeSig::Bool);
    let before = vm.heap.get(object).unwrap().clone();
    let stats = vm.heap.stats();
    for variant in 0..15 {
        let mut call = original.clone();
        match variant {
            0 => call.signature.has_this = false,
            1 => call.signature.explicit_this = true,
            2 => call.signature.generic_arity = 1,
            3 => call.method_args.push(TypeHandle::builtin(8)),
            4 => call.signature.calling_convention = 5,
            5 => call.signature.sentinel = Some(0),
            6 => call.signature.return_type = TypeSig::Void,
            7 => call.signature.params[0] = TypeSig::String,
            8 => call.signature.params[0] = TypeSig::Class(8),
            9 => call.signature.params[0] = TypeSig::Pinned(Box::new(TypeSig::I4)),
            10 => call.name = "Push".into(),
            11 => call.owner.generic_args[0] = TypeHandle::builtin(14),
            12 => call.signature.params.push(TypeSig::Bool),
            13 => {
                call.owner = vm.cc_generic(
                    "System.Collections.Generic.IReadOnlyCollection`1",
                    &ty.generic_args,
                )
            }
            _ => call.signature.return_type = TypeSig::Class(2),
        }
        let result = vm
            .blocking_collection_call(&call, &[Value::Object(object), Value::I32(2)])
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{variant}: {result:?}"
        );
        assert_eq!(vm.heap.get(object).unwrap(), &before);
        assert_eq!(vm.heap.stats(), stats);
        assert!(vm.transient_roots.is_empty());
    }
}

#[test]
fn blocking_collection_invalid_outputs_cannot_consume_items() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = collection(&mut vm, 1);
    add(&mut vm, &ty, object, 7).unwrap();
    let cell = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(99)])
        .unwrap();
    let text = vm.string("x").unwrap();
    let readonly = field(&TypeHandle::builtin(8), 0xfb11_00f0);
    vm.statics.insert(readonly.clone(), Value::I32(99));
    let outputs = [
        Value::I32(0),
        Value::ByRef(ManagedByRef::ArrayElement {
            array: cell,
            index: 5,
        }),
        Value::ByRef(ManagedByRef::Local {
            frame: u64::MAX,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::StringElement {
            string: text,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::Static(readonly)),
    ];
    let before = vm.heap.get(object).unwrap().clone();
    for output in outputs {
        assert!(matches!(
            take(&mut vm, &ty, object, output),
            Err(Trap::Error(Error::InvalidProgram(_)))
        ));
        assert_eq!(vm.heap.get(object).unwrap(), &before);
        assert!(vm.transient_roots.is_empty());
    }
    assert_eq!(
        take(
            &mut vm,
            &ty,
            object,
            Value::ByRef(ManagedByRef::ArrayElement {
                array: cell,
                index: 0
            })
        )
        .unwrap(),
        boolean(true)
    );
    assert_eq!(vm.cc_array_get(cell, 0).unwrap(), Value::I32(7));
}

#[test]
fn blocking_collection_dispose_with_pending_operation_has_explicit_boundary() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = collection(&mut vm, 1);
    for counter in [WAITERS, ADDERS, TAKERS] {
        vm.cc_put(object, counter, Value::I32(1)).unwrap();
        let before = vm.heap.get(object).unwrap().clone();
        let result = vm
            .blocking_collection_call(
                &method(&ty, "Dispose", vec![TypeSig::Bool], TypeSig::Void),
                &[Value::Object(object), Value::I32(1)],
            )
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(message))) if message.contains("Dispose while operations are pending"))
        );
        assert_eq!(vm.heap.get(object).unwrap(), &before);
        vm.cc_put(object, counter, Value::I32(0)).unwrap();
    }
    assert_eq!(
        vm.blocking_collection_call(
            &method(&ty, "Dispose", vec![TypeSig::Bool], TypeSig::Void),
            &[Value::Object(object), Value::I32(0)],
        )
        .unwrap()
        .unwrap(),
        None
    );
    assert_eq!(vm.cc_number(object, DISPOSED).unwrap(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn blocking_collection_wait_registration_overflow_is_atomic_with_duplicate_owners() {
    let mut vm = Runtime::new();
    let (_, first, _first_root) = collection(&mut vm, 1);
    let (_, second, _second_root) = collection(&mut vm, 1);
    vm.cc_put(second, WAITERS, Value::I32(i32::MAX - 1))
        .unwrap();
    let stats = vm.heap.stats();
    assert!(matches!(
        bc_waiter(&mut vm, &[first, second, second], &Value::Null),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.cc_number(first, WAITERS).unwrap(), 0);
    assert_eq!(vm.cc_number(second, WAITERS).unwrap(), i32::MAX - 1);
    assert_eq!(vm.heap.stats(), stats);
}

#[test]
fn blocking_collection_any_forged_element_type_is_rejected_before_mutation() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = collection(&mut vm, 1);
    let array = vm
        .make_array(ty.clone(), vec![Value::Object(object)])
        .unwrap();
    let _array_root = vm.heap.root(array).unwrap();
    let mut call = method(
        &ty,
        "TryAddToAny",
        vec![
            TypeSig::SzArray(Box::new(TypeSig::GenericInst {
                is_value_type: false,
                base: ty.token,
                args: vec![TypeSig::String],
            })),
            TypeSig::Var(0),
        ],
        TypeSig::I4,
    );
    call.signature.has_this = false;
    let result = vm
        .blocking_collection_call(&call, &[Value::Object(array), Value::I32(7)])
        .unwrap();
    assert!(matches!(result, Err(Trap::Error(Error::Unsupported(_)))));
    assert_eq!(vm.cc_number(object, OCCUPIED).unwrap(), 0);
    assert!(vm.transient_roots.is_empty());
}
