use super::*;

#[test]
fn resolved_collection_bridge_forwards_array_indexers_and_copy() {
    let mut vm = Runtime::new();
    let int = TypeHandle::builtin(8);
    let void = TypeHandle::builtin(1);
    let boolean = TypeHandle::builtin(2);
    let array = Value::Object(
        vm.make_array(int.clone(), vec![Value::I32(3), Value::I32(7)])
            .unwrap(),
    );
    let destination = Value::Object(vm.make_array(int.clone(), vec![Value::I32(0); 4]).unwrap());
    let vector = vm
        .compound_type(int.clone(), CompoundTypeKind::Vector)
        .unwrap();
    let mut list = vm.builtin_type("System.Collections.Generic.IList`1");
    list.generic_args = vec![int.clone()];
    let mut collection = vm.builtin_type("System.Collections.Generic.ICollection`1");
    collection.generic_args = vec![int.clone()];
    assert_eq!(
        vm.async_interface_call(
            array.clone(),
            list.clone(),
            "get_Item",
            &[int.clone()],
            int.clone(),
            &[Value::I32(1)]
        )
        .unwrap(),
        Some(Value::I32(7))
    );
    assert_eq!(
        vm.async_interface_call(
            array.clone(),
            list.clone(),
            "set_Item",
            &[int.clone(), int.clone()],
            void.clone(),
            &[Value::I32(0), Value::I32(19)]
        )
        .unwrap(),
        None
    );
    assert_eq!(
        vm.async_interface_call(
            array.clone(),
            list,
            "IndexOf",
            &[int.clone()],
            int.clone(),
            &[Value::I32(19)]
        )
        .unwrap(),
        Some(Value::I32(0))
    );
    assert_eq!(
        vm.async_interface_call(
            array.clone(),
            collection.clone(),
            "Contains",
            &[int.clone()],
            boolean,
            &[Value::I32(7)]
        )
        .unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(
        vm.async_interface_call(
            array,
            collection,
            "CopyTo",
            &[vector, int],
            void,
            &[destination.clone(), Value::I32(1)]
        )
        .unwrap(),
        None
    );
    assert_eq!(
        vm.array_elements(&destination).unwrap(),
        vec![Value::I32(0), Value::I32(19), Value::I32(7), Value::I32(0)]
    );
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn malformed_private_array_bridge_cannot_write_destination() {
    let mut vm = Runtime::new();
    let mut owner = vm.builtin_type("System.Collections.Generic.IList`1");
    owner.generic_args = vec![TypeHandle::builtin(8)];
    let array = Value::Object(
        vm.make_array(TypeHandle::builtin(8), vec![Value::I32(5)])
            .unwrap(),
    );
    let method = ExternalMethod {
        owner,
        name: "set_Item".into(),
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            return_type: TypeSig::MVar(2),
            params: vec![TypeSig::MVar(0), TypeSig::MVar(1)],
            calling_convention: 0,
            sentinel: None,
        },
        assembly: usize::MAX,
        method_args: vec![
            TypeHandle::builtin(8),
            TypeHandle::builtin(8),
            TypeHandle::builtin(1),
        ],
        method_token: None,
    };
    let args = [array.clone(), Value::I32(0), Value::I32(23)];
    let mut mutations = Vec::new();
    let mut bad = method.clone();
    bad.method_args[1] = TypeHandle::builtin(10);
    mutations.push(bad);
    let mut bad = method.clone();
    bad.method_args[2] = TypeHandle::builtin(2);
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.params.swap(0, 1);
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.return_type = TypeSig::MVar(0);
    mutations.push(bad);
    let mut bad = method.clone();
    bad.method_token = Some(0x0a00_0001);
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.sentinel = Some(1);
    mutations.push(bad);
    let mut bad = method.clone();
    bad.method_args.push(TypeHandle::builtin(8));
    mutations.push(bad);
    let before = vm.heap.stats();
    for bad in mutations {
        let actual = vm.array_completion_call(&bad, &args).unwrap();
        assert!(
            matches!(actual, Err(Trap::Error(Error::Unsupported(_)))),
            "{actual:?}"
        );
        assert_eq!(vm.array_elements(&array).unwrap(), vec![Value::I32(5)]);
        assert_eq!(vm.heap.stats(), before);
        assert!(vm.transient_roots.is_empty());
    }
    assert_eq!(
        vm.array_completion_call(&method, &args).unwrap().unwrap(),
        None
    );
    assert_eq!(vm.array_elements(&array).unwrap(), vec![Value::I32(23)]);
}
