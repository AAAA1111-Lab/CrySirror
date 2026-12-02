use super::*;
fn method(ty: &TypeHandle, name: &str, params: Vec<TypeSig>, result: TypeSig) -> ExternalMethod {
    ExternalMethod {
        owner: ty.clone(),
        name: name.into(),
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
    }
}

fn internal_method(
    ty: &TypeHandle,
    name: &str,
    params: &[TypeHandle],
    result: TypeHandle,
) -> ExternalMethod {
    let mut call = method(
        ty,
        name,
        (0..params.len()).map(|i| TypeSig::MVar(i as u32)).collect(),
        TypeSig::MVar(params.len() as u32),
    );
    call.method_args = params.iter().cloned().chain([result]).collect();
    call
}

#[test]
fn list_async_interface_bridge_enumerates_live_views_but_rejects_guest_substitutions() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..Default::default()
        });
        let assembly = vm
            .load_assembly(include_bytes!("../../../tests/fixtures/AsyncExtended.dll"))
            .unwrap();
        assert_eq!(assembly, 0);
        let int = TypeHandle::builtin(8);
        let ty = vm.list_type(LIST, std::slice::from_ref(&int));
        let object = vm
            .list_new_values(&ty, vec![Value::I32(4), Value::I32(7)], 4)
            .unwrap();
        let _list = vm.heap.root(object).unwrap();
        let readonly = vm.list_type(READONLY, std::slice::from_ref(&int));
        let read_only = vm
            .list_runtime_call(
                &internal_method(&ty, "AsReadOnly", &[], readonly),
                &[Value::Object(object)],
            )
            .unwrap()
            .unwrap()
            .unwrap();
        let _view = vm.heap.root(read_only.as_object().unwrap()).unwrap();
        let enumerable = vm.list_type(
            "System.Collections.Generic.IEnumerable`1",
            std::slice::from_ref(&int),
        );
        let enumerator = vm.list_type(
            "System.Collections.Generic.IEnumerator`1",
            std::slice::from_ref(&int),
        );
        let get = internal_method(&enumerable, "GetEnumerator", &[], enumerator.clone());
        let untyped = vm.builtin_type("System.Collections.IEnumerator");
        let disposable = vm.builtin_type("System.IDisposable");
        let next = internal_method(&untyped, "MoveNext", &[], TypeHandle::builtin(2));
        let current = internal_method(&enumerator, "get_Current", &[], int.clone());
        let dispose = internal_method(&disposable, "Dispose", &[], TypeHandle::builtin(1));
        for collection in [Value::Object(object), read_only] {
            for variant in 0..10 {
                let mut bad = get.clone();
                match variant {
                    0 => bad.assembly = assembly,
                    1 => bad.method_token = Some(0x0a00_0001),
                    2 => bad.signature.return_type = TypeSig::MVar(1),
                    3 => bad.method_args.push(int.clone()),
                    4 => bad.method_args[0] = TypeHandle::builtin(28),
                    5 => bad.signature.generic_arity = 1,
                    6 => bad.signature.explicit_this = true,
                    7 => bad.signature.calling_convention = 5,
                    8 => bad.signature.sentinel = Some(0),
                    9 => bad.signature.params.push(TypeSig::MVar(0)),
                    _ => unreachable!(),
                }
                let state = vm.heap.get(object).unwrap().clone();
                let stats = vm.heap.stats();
                assert!(
                    matches!(
                        vm.list_runtime_call(&bad, std::slice::from_ref(&collection)),
                        Some(Err(Trap::Error(Error::Unsupported(_))))
                    ),
                    "{bad:?}"
                );
                assert_eq!(vm.heap.stats(), stats);
                assert_eq!(vm.heap.get(object).unwrap(), &state);
                assert!(vm.transient_roots.is_empty());
            }
            let iterator = vm
                .list_runtime_call(&get, std::slice::from_ref(&collection))
                .unwrap()
                .unwrap()
                .unwrap();
            let _iterator = vm.heap.root(iterator.as_object().unwrap()).unwrap();
            for expected in [4, 7] {
                vm.collect_garbage().unwrap();
                assert_eq!(
                    vm.list_runtime_call(&next, std::slice::from_ref(&iterator))
                        .unwrap()
                        .unwrap(),
                    Some(Value::I32(1))
                );
                assert_eq!(
                    vm.list_runtime_call(&current, std::slice::from_ref(&iterator))
                        .unwrap()
                        .unwrap(),
                    Some(Value::I32(expected))
                );
            }
            assert_eq!(
                vm.list_runtime_call(&next, std::slice::from_ref(&iterator))
                    .unwrap()
                    .unwrap(),
                Some(Value::I32(0))
            );
            assert_eq!(
                vm.list_runtime_call(&dispose, std::slice::from_ref(&iterator))
                    .unwrap()
                    .unwrap(),
                None
            );
        }
        let indexed = vm.list_type(
            "System.Collections.Generic.IList`1",
            std::slice::from_ref(&int),
        );
        let item = internal_method(
            &indexed,
            "get_Item",
            std::slice::from_ref(&int),
            int.clone(),
        );
        assert_eq!(
            vm.list_runtime_call(&item, &[Value::Object(object), Value::I32(1)])
                .unwrap()
                .unwrap(),
            Some(Value::I32(7))
        );
        let mut guest_item = item;
        guest_item.assembly = assembly;
        let stats = vm.heap.stats();
        assert!(matches!(
            vm.list_runtime_call(&guest_item, &[Value::Object(object), Value::I32(1)]),
            Some(Err(Trap::Error(Error::Unsupported(_))))
        ));
        assert_eq!(vm.heap.stats(), stats);
        assert!(vm.transient_roots.is_empty());
    }
}

#[test]
fn list_rejected_member_shapes_preserve_backing_count_capacity_and_version() {
    let mut vm = Runtime::new();
    let ty = vm.list_type(LIST, &[TypeHandle::builtin(8)]);
    let object = vm.list_new_values(&ty, vec![Value::I32(4)], 4).unwrap();
    let _root = vm.heap.root(object).unwrap();
    let good = method(&ty, "Add", vec![TypeSig::Var(0)], TypeSig::Void);
    for variant in 0..12 {
        let mut bad = good.clone();
        match variant {
            0 => bad.signature.has_this = false,
            1 => bad.signature.explicit_this = true,
            2 => bad.signature.generic_arity = 1,
            3 => bad.method_args.push(TypeHandle::builtin(8)),
            4 => bad.signature.calling_convention = 5,
            5 => bad.signature.sentinel = Some(0),
            6 => bad.signature.return_type = TypeSig::I4,
            7 => bad.signature.params[0] = TypeSig::String,
            8 => bad.signature.params.clear(),
            9 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
            10 => bad.name = "get_IsReadOnly".into(),
            11 => {
                bad.owner = vm.list_type(
                    "System.Collections.Generic.IEnumerable`1",
                    &[TypeHandle::builtin(8)],
                )
            }
            _ => unreachable!(),
        }
        let instance = vm.heap.get(object).unwrap().clone();
        let array = vm.list_data(object).unwrap();
        let backing = vm.heap.get(array).unwrap().clone();
        let stats = vm.heap.stats();
        assert!(
            matches!(
                vm.list_runtime_call(&bad, &[Value::Object(object), Value::I32(7)]),
                Some(Err(Trap::Error(Error::Unsupported(_))))
            ),
            "{bad:?}"
        );
        assert_eq!(vm.heap.get(object).unwrap(), &instance);
        assert_eq!(vm.heap.get(array).unwrap(), &backing);
        assert_eq!(vm.heap.stats(), stats);
        assert!(vm.transient_roots.is_empty());
    }
    let owner = vm.builtin_type("System.Linq.Enumerable");
    let mut call = method(&owner, "ToArray", vec![TypeSig::Object], TypeSig::Object);
    call.signature.has_this = false;
    assert!(vm
        .list_runtime_call(&call, &[Value::Object(object)])
        .is_none());
}
#[test]
fn list_growth_failure_does_not_resize_the_existing_array_or_publish_count() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(2),
    });
    let ty = vm.list_type(LIST, &[TypeHandle::builtin(8)]);
    let object = vm.list_new_values(&ty, vec![Value::I32(11)], 1).unwrap();
    let _root = vm.heap.root(object).unwrap();
    let (array, count) = vm.list_storage(object).unwrap();
    let instance = vm.heap.get(object).unwrap().clone();
    let backing = vm.heap.get(array).unwrap().clone();
    assert!(matches!(
        vm.list_insert_one(object, &ty, 1, Value::I32(12)),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.list_storage(object).unwrap(), (array, count));
    assert_eq!(vm.heap.get(object).unwrap(), &instance);
    assert_eq!(vm.heap.get(array).unwrap(), &backing);
    assert_eq!(vm.collect_garbage().unwrap().live_objects, 2);
    assert!(vm.transient_roots.is_empty());
}
#[test]
fn list_growth_replaces_storage_and_cleared_reference_elements_release_roots() {
    let mut vm = Runtime::new();
    let ty = vm.list_type(LIST, &[TypeHandle::builtin(14)]);
    let retained = vm.string("old array").unwrap();
    let object = vm
        .list_new_values(&ty, vec![Value::Object(retained)], 1)
        .unwrap();
    let list_root = vm.heap.root(object).unwrap();
    let old = vm.list_data(object).unwrap();
    let old_root = vm.heap.root(old).unwrap();
    vm.list_insert_one(object, &ty, 1, Value::Null).unwrap();
    let new = vm.list_data(object).unwrap();
    assert_ne!(old, new);
    assert_eq!(vm.list_at(old, 0).unwrap(), Value::Object(retained));
    let clear = method(&ty, "Clear", vec![], TypeSig::Void);
    vm.list_runtime_call(&clear, &[Value::Object(object)])
        .unwrap()
        .unwrap();
    assert_eq!(vm.collect_garbage().unwrap().live_objects, 4);
    drop(old_root);
    assert_eq!(vm.collect_garbage().unwrap().live_objects, 2);
    drop(list_root);
    assert_eq!(vm.collect_garbage().unwrap().live_objects, 0);
}
