use super::*;

fn method(owner: &TypeHandle, name: &str, params: Vec<TypeSig>, result: TypeSig) -> ExternalMethod {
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
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
    }
}

fn bag(vm: &mut Runtime) -> (TypeHandle, ObjectRef, RootedObject) {
    let ty = vm.cc_generic(BAG, &[TypeHandle::builtin(8)]);
    let object = vm.cc_instance(ty.clone(), vec![]).unwrap();
    let root = vm.heap.root(object).unwrap();
    vm.concurrent_collections_call(
        &method(&ty, ".ctor", vec![], TypeSig::Void),
        &[Value::Object(object)],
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
    vm.concurrent_collections_call(
        &method(ty, "Add", vec![TypeSig::Var(0)], TypeSig::Void),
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
    vm.concurrent_collections_call(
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
fn concurrent_bag_failed_first_queue_item_allocation_publishes_nothing() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(2),
        ..Default::default()
    });
    let (ty, object, _root) = bag(&mut vm);
    let before = vm.heap.get(object).unwrap().clone();
    assert!(matches!(
        add(&mut vm, &ty, object, 7),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.heap.get(object).unwrap(), &before);
    assert!(vm.transient_roots.is_empty());
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 1);
}

#[test]
fn concurrent_bag_failed_existing_queue_allocation_preserves_links_and_count() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(3),
        ..Default::default()
    });
    let (ty, object, _root) = bag(&mut vm);
    add(&mut vm, &ty, object, 7).unwrap();
    let queue = vm.cc_link(object, HEAD).unwrap().unwrap();
    let node = vm.cc_link(queue, HEAD).unwrap().unwrap();
    let before = [object, queue, node].map(|object| vm.heap.get(object).unwrap().clone());
    assert!(matches!(
        add(&mut vm, &ty, object, 9),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    for (object, expected) in [object, queue, node].into_iter().zip(&before) {
        assert_eq!(vm.heap.get(object).unwrap(), expected);
    }
    assert_eq!(vm.cc_bag_values(object).unwrap(), vec![Value::I32(7)]);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn concurrent_bag_invalid_out_references_cannot_consume_items() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = bag(&mut vm);
    add(&mut vm, &ty, object, 7).unwrap();
    let storage = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(99)])
        .unwrap();
    let text = vm.string("x").unwrap();
    let readonly = field(&TypeHandle::builtin(8), 0xfb10_00f0);
    vm.statics.insert(readonly.clone(), Value::I32(99));
    let outputs = [
        Value::I32(0),
        Value::ByRef(ManagedByRef::ArrayElement {
            array: storage,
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
        Value::ByRef(ManagedByRef::Static(readonly.clone())),
    ];
    let before = vm.heap.get(object).unwrap().clone();
    for output in outputs {
        assert!(matches!(
            take(&mut vm, &ty, object, output),
            Err(Trap::Error(Error::InvalidProgram(_)))
        ));
        assert_eq!(vm.heap.get(object).unwrap(), &before);
        assert_eq!(vm.cc_bag_values(object).unwrap(), vec![Value::I32(7)]);
        assert!(vm.transient_roots.is_empty());
    }
    let output = Value::ByRef(ManagedByRef::ArrayElement {
        array: storage,
        index: 0,
    });
    assert_eq!(take(&mut vm, &ty, object, output).unwrap(), boolean(true));
    assert_eq!(vm.cc_array_get(storage, 0).unwrap(), Value::I32(7));
}

#[test]
fn concurrent_bag_budget_failure_during_clear_preserves_all_queues() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = bag(&mut vm);
    add(&mut vm, &ty, object, 1).unwrap();
    vm.thread_id = 2;
    add(&mut vm, &ty, object, 2).unwrap();
    let before = vm.cc_bag_values(object).unwrap();
    vm.config.max_steps = Some(vm.steps + 2);
    let result = vm
        .concurrent_collections_call(
            &method(&ty, "Clear", vec![], TypeSig::Void),
            &[Value::Object(object)],
        )
        .unwrap();
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    vm.config.max_steps = None;
    assert_eq!(vm.cc_bag_values(object).unwrap(), before);
    assert_eq!(vm.cc_number(object, COUNT).unwrap(), 2);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn concurrent_bag_thread_identity_uses_all_u64_bits_and_local_priority() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = bag(&mut vm);
    let high = (1u64 << 63) | 1;
    add(&mut vm, &ty, object, 10).unwrap();
    vm.thread_id = high;
    add(&mut vm, &ty, object, 20).unwrap();
    add(&mut vm, &ty, object, 21).unwrap();
    vm.thread_id = 1;
    let (_, node) = vm.cc_bag_candidate(object).unwrap().unwrap();
    assert_eq!(vm.cc_get(node, VALUE).unwrap(), Value::I32(10));
    vm.thread_id = high;
    let (_, node) = vm.cc_bag_candidate(object).unwrap().unwrap();
    assert_eq!(vm.cc_get(node, VALUE).unwrap(), Value::I32(21));
    vm.thread_id = u64::MAX;
    let (_, node) = vm.cc_bag_candidate(object).unwrap().unwrap();
    assert_eq!(vm.cc_get(node, VALUE).unwrap(), Value::I32(20));
}

#[test]
fn concurrent_bag_malformed_signatures_reject_before_allocation_or_mutation() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = bag(&mut vm);
    add(&mut vm, &ty, object, 1).unwrap();
    let original = method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Void);
    let before = vm.heap.get(object).unwrap().clone();
    let stats = vm.heap.stats();
    for variant in 0..12 {
        let mut call = original.clone();
        match variant {
            0 => call.signature.has_this = false,
            1 => call.signature.explicit_this = true,
            2 => call.signature.generic_arity = 1,
            3 => call.method_args.push(TypeHandle::builtin(8)),
            4 => call.signature.calling_convention = 5,
            5 => call.signature.sentinel = Some(0),
            6 => call.signature.return_type = TypeSig::Bool,
            7 => call.signature.params[0] = TypeSig::String,
            8 => call.name = "TryAdd".into(),
            9 => call.name = "Push".into(),
            10 => call.owner.generic_args[0] = TypeHandle::builtin(14),
            _ => {
                call.owner = vm.cc_generic(
                    "System.Collections.Generic.IReadOnlyCollection`1",
                    &ty.generic_args,
                )
            }
        }
        let result = vm
            .concurrent_collections_call(&call, &[Value::Object(object), Value::I32(2)])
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
fn concurrent_bag_snapshot_allocation_failure_preserves_items_and_roots() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(3),
        ..Default::default()
    });
    let (ty, object, _root) = bag(&mut vm);
    add(&mut vm, &ty, object, 1).unwrap();
    let result = vm
        .concurrent_collections_call(
            &method(
                &ty,
                "ToArray",
                vec![],
                TypeSig::SzArray(Box::new(TypeSig::Var(0))),
            ),
            &[Value::Object(object)],
        )
        .unwrap();
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(vm.cc_bag_values(object).unwrap(), vec![Value::I32(1)]);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn concurrent_bag_count_overflow_is_rejected_before_allocating_a_node() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = bag(&mut vm);
    vm.cc_put(object, COUNT, Value::I32(i32::MAX)).unwrap();
    let before = vm.heap.get(object).unwrap().clone();
    let stats = vm.heap.stats();
    assert!(
        matches!(add(&mut vm, &ty, object, 1), Err(Trap::Error(Error::Managed { type_name, .. })) if type_name == "System.OutOfMemoryException")
    );
    assert_eq!(vm.heap.get(object).unwrap(), &before);
    assert_eq!(vm.heap.stats(), stats);
}
