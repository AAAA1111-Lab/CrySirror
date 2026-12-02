use super::*;
use std::collections::BTreeMap;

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

fn collection(
    vm: &mut Runtime,
    name: &str,
    capacity: Option<i32>,
) -> (TypeHandle, ObjectRef, RootedObject) {
    let parameters = if name == DICT {
        vec![TypeHandle::builtin(8), TypeHandle::builtin(8)]
    } else {
        vec![TypeHandle::builtin(8)]
    };
    let ty = vm.cc_generic(name, &parameters);
    let object = vm.cc_instance(ty.clone(), vec![]).unwrap();
    let root = vm.heap.root(object).unwrap();
    let mut args = vec![Value::Object(object)];
    let params = if let Some(capacity) = capacity {
        args.extend([Value::I32(1), Value::I32(capacity)]);
        vec![TypeSig::I4, TypeSig::I4]
    } else {
        vec![]
    };
    assert_eq!(
        vm.concurrent_collections_call(&method(&ty, ".ctor", params, TypeSig::Void), &args)
            .unwrap()
            .unwrap(),
        None
    );
    (ty, object, root)
}

fn add(
    vm: &mut Runtime,
    ty: &TypeHandle,
    object: ObjectRef,
    key: i32,
    value: i32,
) -> VmResult<Option<Value>> {
    vm.concurrent_collections_call(
        &method(
            ty,
            "TryAdd",
            vec![TypeSig::Var(0), TypeSig::Var(1)],
            TypeSig::Bool,
        ),
        &[Value::Object(object), Value::I32(key), Value::I32(value)],
    )
    .unwrap()
}

fn contents(vm: &Runtime, object: ObjectRef) -> BTreeMap<i32, i32> {
    let buckets = vm.cc_get(object, BUCKETS).unwrap().as_object().unwrap();
    let mut result = BTreeMap::new();
    let length = vm.cc_array_len(buckets).unwrap();
    for index in 0..length {
        let mut node = vm.cc_array_get(buckets, index).unwrap();
        while let Value::Object(current) = node {
            let key = vm.cc_number(current, KEY).unwrap();
            let value = vm.cc_number(current, VALUE).unwrap();
            assert_eq!(
                vm.cc_number(current, HASH).unwrap() as u32 as usize % length,
                index
            );
            assert!(result.insert(key, value).is_none(), "duplicate chain key");
            node = vm.cc_get(current, NEXT).unwrap();
        }
    }
    assert_eq!(vm.cc_number(object, COUNT).unwrap() as usize, result.len());
    result
}

#[test]
fn concurrent_dictionary_rehash_and_unlink_preserve_unique_bucket_members() {
    let mut vm = Runtime::new();
    let (ty, object, _root) = collection(&mut vm, DICT, Some(1));
    let mut expected = BTreeMap::new();
    let interface = vm.cc_generic("System.Collections.Generic.IDictionary`2", &ty.generic_args);
    let remove = method(&interface, "Remove", vec![TypeSig::Var(0)], TypeSig::Bool);
    for i in 0..257 {
        let key = i * 97 % 257;
        assert_eq!(
            add(&mut vm, &ty, object, key, key * 3).unwrap(),
            boolean(true)
        );
        expected.insert(key, key * 3);
        if i % 31 == 0 {
            assert_eq!(contents(&vm, object), expected);
        }
    }
    for i in 0..257 {
        let key = i * 173 % 257;
        assert_eq!(
            vm.concurrent_collections_call(&remove, &[Value::Object(object), Value::I32(key)])
                .unwrap()
                .unwrap(),
            boolean(true)
        );
        expected.remove(&key);
        if i % 29 == 0 {
            assert_eq!(contents(&vm, object), expected);
        }
    }
    assert_eq!(contents(&vm, object), expected);
}

#[test]
fn failed_concurrent_dictionary_resize_publishes_no_partial_table() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(5),
        ..Default::default()
    });
    let (ty, object, _root) = collection(&mut vm, DICT, Some(1));
    add(&mut vm, &ty, object, 1, 11).unwrap();
    let before = vm.heap.get(object).unwrap().clone();
    assert!(matches!(
        add(&mut vm, &ty, object, 2, 22),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.heap.get(object).unwrap(), &before);
    assert_eq!(contents(&vm, object), BTreeMap::from([(1, 11)]));
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 3);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn failed_stack_batch_allocation_preserves_the_preexisting_head() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(5),
        ..Default::default()
    });
    let (ty, object, _root) = collection(&mut vm, STACK, None);
    let push = method(&ty, "Push", vec![TypeSig::Var(0)], TypeSig::Void);
    vm.concurrent_collections_call(&push, &[Value::Object(object), Value::I32(7)])
        .unwrap()
        .unwrap();
    let items = vm
        .make_array(
            TypeHandle::builtin(8),
            vec![Value::I32(1), Value::I32(2), Value::I32(3)],
        )
        .unwrap();
    let before = vm.heap.get(object).unwrap().clone();
    let range = method(
        &ty,
        "PushRange",
        vec![TypeSig::SzArray(Box::new(TypeSig::Var(0)))],
        TypeSig::Void,
    );
    assert!(matches!(
        vm.concurrent_collections_call(&range, &[Value::Object(object), Value::Object(items)])
            .unwrap(),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.heap.get(object).unwrap(), &before);
    let head = vm.cc_get(object, HEAD).unwrap().as_object().unwrap();
    assert_eq!(vm.cc_number(head, VALUE).unwrap(), 7);
    assert_eq!(vm.cc_number(object, COUNT).unwrap(), 1);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 2);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn concurrent_signatures_reject_before_mutation_or_managed_allocation() {
    let mut vm = Runtime::new();
    let (queue_type, queue, _queue_root) = collection(&mut vm, QUEUE, None);
    let enqueue = method(&queue_type, "Enqueue", vec![TypeSig::Var(0)], TypeSig::Void);
    vm.concurrent_collections_call(&enqueue, &[Value::Object(queue), Value::I32(1)])
        .unwrap()
        .unwrap();
    let mut malformed = Vec::new();
    for variant in 0..10 {
        let mut e = enqueue.clone();
        match variant {
            0 => e.signature.return_type = TypeSig::Bool,
            1 => e.signature.params[0] = TypeSig::String,
            2 => e.signature.has_this = false,
            3 => e.signature.explicit_this = true,
            4 => e.signature.generic_arity = 1,
            5 => e.method_args.push(TypeHandle::builtin(8)),
            6 => e.signature.calling_convention = 5,
            7 => e.signature.sentinel = Some(0),
            8 => e.owner.generic_args[0] = TypeHandle::builtin(14),
            _ => {
                e.owner = vm.cc_generic(
                    "System.Collections.Generic.IReadOnlyCollection`1",
                    &queue_type.generic_args,
                )
            }
        }
        malformed.push((e, vec![Value::Object(queue), Value::I32(2)]));
    }
    for (name, result) in [
        ("TryAdd", TypeSig::Bool),
        ("Add", TypeSig::Void),
        ("Push", TypeSig::Void),
    ] {
        malformed.push((
            method(&queue_type, name, vec![TypeSig::Var(0)], result),
            vec![Value::Object(queue), Value::I32(2)],
        ));
    }
    for name in ["TryDequeue", "TryPeek"] {
        malformed.push((
            method(&queue_type, name, vec![TypeSig::Var(0)], TypeSig::Bool),
            vec![Value::Object(queue), Value::I32(2)],
        ));
    }
    let (dict_type, dict, _dict_root) = collection(&mut vm, DICT, Some(1));
    add(&mut vm, &dict_type, dict, 1, 11).unwrap();
    for (name, params, args, result) in [
        (
            "Add",
            vec![TypeSig::Var(0), TypeSig::Var(1)],
            vec![Value::I32(2), Value::I32(3)],
            TypeSig::Void,
        ),
        (
            "Remove",
            vec![TypeSig::Var(0)],
            vec![Value::I32(1)],
            TypeSig::Bool,
        ),
        (
            "Contains",
            vec![TypeSig::Var(0)],
            vec![Value::I32(1)],
            TypeSig::Bool,
        ),
        (
            "CopyTo",
            vec![TypeSig::Object, TypeSig::I4],
            vec![Value::Null, Value::I32(0)],
            TypeSig::Void,
        ),
        (
            "TryUpdate",
            vec![TypeSig::Var(0), TypeSig::Var(1)],
            vec![Value::I32(1), Value::I32(2)],
            TypeSig::Bool,
        ),
        (
            "TryRemove",
            vec![TypeSig::Var(0), TypeSig::Var(1)],
            vec![Value::I32(1), Value::I32(2)],
            TypeSig::Bool,
        ),
        (
            "GetOrAdd",
            vec![TypeSig::Var(0), TypeSig::Object],
            vec![Value::I32(1), Value::Null],
            TypeSig::Var(1),
        ),
        (
            "AddOrUpdate",
            vec![TypeSig::Var(0), TypeSig::Var(1), TypeSig::Object],
            vec![Value::I32(1), Value::I32(2), Value::Null],
            TypeSig::Var(1),
        ),
    ] {
        let mut call = vec![Value::Object(dict)];
        call.extend(args);
        malformed.push((method(&dict_type, name, params, result), call));
    }
    let mut wrong_arity = method(
        &dict_type,
        "GetOrAdd",
        vec![TypeSig::Var(0), TypeSig::Var(1)],
        TypeSig::Var(1),
    );
    wrong_arity.signature.generic_arity = 1;
    malformed.push((
        wrong_arity,
        vec![Value::Object(dict), Value::I32(1), Value::I32(2)],
    ));
    let iterator = vm
        .cc_new_snapshot_enum(TypeHandle::builtin(8), vec![Value::I32(1)], false)
        .unwrap();
    let iterator_type = vm.value_type(&iterator).unwrap();
    malformed.push((
        method(&iterator_type, "MoveNext", vec![], TypeSig::I4),
        vec![iterator.clone()],
    ));
    let snapshot = vm
        .cc_new_snapshot_collection(TypeHandle::builtin(8), vec![Value::I32(1)])
        .unwrap();
    let snapshot_type = vm.value_type(&snapshot).unwrap();
    malformed.push((
        method(&snapshot_type, "Add", vec![TypeSig::Var(0)], TypeSig::Void),
        vec![snapshot.clone(), Value::I32(2)],
    ));
    let queue_state = vm.heap.get(queue).unwrap().clone();
    let dictionary_state = vm.heap.get(dict).unwrap().clone();
    let table = contents(&vm, dict);
    let stats = vm.heap.stats();
    assert_eq!(malformed.len(), 26);
    for (entry, args) in malformed {
        let result = vm.concurrent_collections_call(&entry, &args).unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{}: {result:?}",
            entry.name
        );
        assert_eq!(vm.heap.get(queue).unwrap(), &queue_state);
        assert_eq!(vm.heap.get(dict).unwrap(), &dictionary_state);
        assert_eq!(contents(&vm, dict), table);
        assert_eq!(vm.heap.stats(), stats);
        assert!(vm.transient_roots.is_empty());
    }
}

#[test]
fn comparer_and_source_exceptions_leave_no_transient_root_frames() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..Default::default()
        });
        let assembly = vm
            .load_assembly(include_bytes!(
                "../../../tests/fixtures/ConcurrentCollectionsFixture.dll"
            ))
            .unwrap();
        for name in [
            "DictionaryHashThrows",
            "DictionaryEqualsThrows",
            "DictionaryFactoryThrows",
            "DictionaryUpdateFactoryThrows",
            "QueueSourceCurrentCleanup",
            "DictionarySourceCleanup",
        ] {
            assert_eq!(
                vm.invoke_static(assembly, "ConcurrentCollectionsFixtures.Cases", name, &[]),
                Ok(Some(Value::I32(1))),
                "{name}"
            );
            assert!(
                vm.transient_roots.is_empty(),
                "{name} leaked temporary roots"
            );
            vm.collect_garbage().unwrap();
        }
    }
}

#[test]
fn comparer_and_value_equality_reentry_restart_after_clear_and_gc() {
    // Mutating a dictionary from its equality implementation is not a promised
    // CoreCLR compatibility contract. This is the VM's stronger host invariant:
    // a resumed search must never commit through a stale bucket/node graph.
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..Default::default()
        });
        let assembly = vm
            .load_assembly(include_bytes!(
                "../../../tests/fixtures/ConcurrentCollectionsFixture.dll"
            ))
            .unwrap();
        for name in ["HostComparerMutation", "HostValueComparisonMutation"] {
            assert_eq!(
                vm.invoke_static(
                    assembly,
                    "ConcurrentCollectionsFixtures.Cases",
                    name,
                    &[Value::I32(0)]
                ),
                Ok(Some(Value::I32(1))),
                "{name}"
            );
            assert!(vm.transient_roots.is_empty());
            vm.collect_garbage().unwrap();
        }
    }
}
