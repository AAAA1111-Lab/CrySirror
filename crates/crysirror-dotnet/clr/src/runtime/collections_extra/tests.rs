use super::*;

fn method(
    owner: &TypeHandle,
    name: &str,
    parameters: Vec<TypeSig>,
    result: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: owner.clone(),
        name: name.into(),
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params: parameters,
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
    }
}

fn linear(vm: &mut Runtime, name: &str) -> (TypeHandle, ObjectRef, RootedObject) {
    let mut ty = vm.builtin_type(name);
    ty.generic_args = vec![TypeHandle::builtin(28)];
    let object = vm.new_object(&ty).unwrap();
    let root = vm.heap.root(object).unwrap();
    vm.collections_extra_call(
        &method(&ty, ".ctor", vec![], TypeSig::Void),
        &[Value::Object(object)],
    )
    .unwrap()
    .unwrap();
    (ty, object, root)
}

#[test]
fn dequeue_pop_remove_and_clear_release_element_roots() {
    for (name, add, remove) in [
        ("System.Collections.Generic.Queue`1", "Enqueue", "Dequeue"),
        ("System.Collections.Generic.Stack`1", "Push", "Pop"),
    ] {
        let mut vm = Runtime::new();
        let (ty, object, _root) = linear(&mut vm, name);
        let first = vm.string("only collection retains this").unwrap();
        vm.collections_extra_call(
            &method(&ty, add, vec![TypeSig::Var(0)], TypeSig::Void),
            &[Value::Object(object), Value::Object(first)],
        )
        .unwrap()
        .unwrap();
        vm.collect_garbage().unwrap();
        assert!(vm.heap.is_live(first));
        vm.collections_extra_call(
            &method(&ty, remove, vec![], TypeSig::Var(0)),
            &[Value::Object(object)],
        )
        .unwrap()
        .unwrap();
        vm.collect_garbage().unwrap();
        assert!(!vm.heap.is_live(first));
        let second = vm.string("cleared value").unwrap();
        vm.collections_extra_call(
            &method(&ty, add, vec![TypeSig::Var(0)], TypeSig::Void),
            &[Value::Object(object), Value::Object(second)],
        )
        .unwrap()
        .unwrap();
        vm.collections_extra_call(
            &method(&ty, "Clear", vec![], TypeSig::Void),
            &[Value::Object(object)],
        )
        .unwrap()
        .unwrap();
        vm.collect_garbage().unwrap();
        assert!(!vm.heap.is_live(second));
    }
    let mut vm = Runtime::new();
    let value = vm
        .collections_new_hash_set(TypeHandle::builtin(28), Value::Null)
        .unwrap();
    let object = value.as_object().unwrap();
    let _root = vm.heap.root(object).unwrap();
    let ty = vm.value_type(&value).unwrap();
    let first = vm.string("hash-set value").unwrap();
    vm.collections_extra_call(
        &method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Bool),
        &[value.clone(), Value::Object(first)],
    )
    .unwrap()
    .unwrap();
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(first));
    vm.collections_extra_call(
        &method(&ty, "Remove", vec![TypeSig::Var(0)], TypeSig::Bool),
        &[value.clone(), Value::Object(first)],
    )
    .unwrap()
    .unwrap();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(first));
    let second = vm.string("hash-set cleared").unwrap();
    vm.collections_extra_call(
        &method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Bool),
        &[value.clone(), Value::Object(second)],
    )
    .unwrap()
    .unwrap();
    vm.collections_extra_call(&method(&ty, "Clear", vec![], TypeSig::Void), &[value])
        .unwrap()
        .unwrap();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(second));
}

#[test]
fn malformed_collection_signatures_fail_before_mutating_state() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = linear(&mut vm, "System.Collections.Generic.Queue`1");
    let correct = method(&ty, "Enqueue", vec![TypeSig::Var(0)], TypeSig::Void);
    let value = Value::Object(vm.string("input remains only an argument").unwrap());
    let mut wrong_return = correct.clone();
    wrong_return.signature.return_type = TypeSig::Bool;
    let mut wrong_parameter = correct.clone();
    wrong_parameter.signature.params[0] = TypeSig::String;
    let mut wrong_static = correct.clone();
    wrong_static.signature.has_this = false;
    let mut wrong_generic = correct.clone();
    wrong_generic.signature.generic_arity = 1;
    let mut wrong_method_arguments = correct.clone();
    wrong_method_arguments
        .method_args
        .push(TypeHandle::builtin(8));
    let mut wrong_calling = correct.clone();
    wrong_calling.signature.calling_convention = 5;
    let mut wrong_explicit = correct.clone();
    wrong_explicit.signature.explicit_this = true;
    let mut wrong_sentinel = correct.clone();
    wrong_sentinel.signature.sentinel = Some(0);
    let mut wrong_owner = correct.clone();
    wrong_owner.owner.generic_args[0] = TypeHandle::builtin(14);
    let mut wrong_slot = correct.clone();
    wrong_slot.owner = vm.builtin_type("System.Collections.Generic.IReadOnlyCollection`1");
    wrong_slot.owner.generic_args = ty.generic_args.clone();
    let state = vm.heap.get(object).unwrap().clone();
    let stats = vm.heap.stats();
    for entry in [
        wrong_return,
        wrong_parameter,
        wrong_static,
        wrong_generic,
        wrong_method_arguments,
        wrong_calling,
        wrong_explicit,
        wrong_sentinel,
        wrong_owner,
        wrong_slot,
    ] {
        let result = vm
            .collections_extra_call(&entry, &[Value::Object(object), value.clone()])
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        assert_eq!(vm.heap.get(object).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
    }
    let mut set_ty = vm.builtin_type("System.Collections.Generic.HashSet`1");
    set_ty.generic_args = vec![TypeHandle::builtin(8)];
    let set = vm
        .collections_new_hash_set(TypeHandle::builtin(8), Value::Null)
        .unwrap();
    let object = set.as_object().unwrap();
    let state = vm.heap.get(object).unwrap().clone();
    let mut invalid_add = method(&set_ty, "Add", vec![TypeSig::Var(0)], TypeSig::Void);
    assert!(matches!(
        vm.collections_extra_call(&invalid_add, &[set.clone(), Value::I32(7)])
            .unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    invalid_add.name = "EnsureCapacity".into();
    invalid_add.signature.params = vec![TypeSig::I4];
    assert!(matches!(
        vm.collections_extra_call(&invalid_add, &[set.clone(), Value::I32(7)])
            .unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    let invalid_read_only = method(&set_ty, "get_IsReadOnly", vec![], TypeSig::Bool);
    assert!(matches!(
        vm.collections_extra_call(&invalid_read_only, &[set])
            .unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    assert_eq!(vm.heap.get(object).unwrap(), &state);

    // Use a real resolved System.Array TypeRef: these calls used to reach the
    // explicit ICollection implementation through a forged concrete owner.
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/CollectionsExtraFixture.dll"
        ))
        .unwrap();
    let array_token = vm.assemblies[assembly]
        .type_refs
        .iter()
        .find(|ty| ty.namespace == "System" && ty.name == "Array")
        .unwrap()
        .token;
    for (name, property, result) in [
        (
            "System.Collections.Generic.Queue`1",
            "get_SyncRoot",
            TypeSig::Object,
        ),
        (
            "System.Collections.Generic.Stack`1",
            "get_IsSynchronized",
            TypeSig::Bool,
        ),
    ] {
        let (ty, object, _root) = linear(&mut vm, name);
        let state = vm.heap.get(object).unwrap().clone();
        let stats = vm.heap.stats();
        let mut copy = method(
            &ty,
            "CopyTo",
            vec![TypeSig::Class(array_token), TypeSig::I4],
            TypeSig::Void,
        );
        copy.assembly = assembly;
        assert!(matches!(
            vm.collections_extra_call(&copy, &[Value::Object(object), Value::Null, Value::I32(0)])
                .unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert!(matches!(
            vm.collections_extra_call(
                &method(&ty, property, vec![], result),
                &[Value::Object(object)]
            )
            .unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.get(object).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
    }
}

#[test]
fn failed_hash_set_growth_preserves_the_original_table() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(11),
    });
    let set = vm
        .collections_new_hash_set(TypeHandle::builtin(8), Value::Null)
        .unwrap();
    let object = set.as_object().unwrap();
    let _root = vm.heap.root(object).unwrap();
    let ty = vm.value_type(&set).unwrap();
    let add = method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Bool);
    for n in 1..=3 {
        vm.collections_extra_call(&add, &[set.clone(), Value::I32(n)])
            .unwrap()
            .unwrap();
    }
    vm.collect_garbage().unwrap();
    let filler_a = vm.string("hold a heap slot").unwrap();
    let filler_b = vm.string("hold another heap slot").unwrap();
    let _a = vm.heap.root(filler_a).unwrap();
    let _b = vm.heap.root(filler_b).unwrap();
    let state = vm.heap.get(object).unwrap().clone();
    let live = vm.heap.stats().live_objects;
    let result = vm
        .collections_extra_call(&add, &[set.clone(), Value::I32(4)])
        .unwrap();
    assert!(
        matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
        "{result:?}"
    );
    assert_eq!(vm.heap.get(object).unwrap(), &state);
    let contains = method(&ty, "Contains", vec![TypeSig::Var(0)], TypeSig::Bool);
    for n in 1..=4 {
        assert_eq!(
            vm.collections_extra_call(&contains, &[set.clone(), Value::I32(n)])
                .unwrap()
                .unwrap(),
            Some(Value::I32(i32::from(n <= 3)))
        );
    }
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, live);
}
