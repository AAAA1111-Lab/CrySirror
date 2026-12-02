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

#[test]
fn malformed_signatures_and_interface_slots_fail_without_mutation() {
    let mut vm = Runtime::new();
    let queue_type = vm.lp_type(QUEUE, &[TypeHandle::builtin(28), TypeHandle::builtin(8)]);
    let queue = vm.new_object(&queue_type).unwrap();
    let _root = vm.heap.root(queue).unwrap();
    vm.linked_priority_call(
        &method(&queue_type, ".ctor", vec![], TypeSig::Void),
        &[Value::Object(queue)],
    )
    .unwrap()
    .unwrap();
    let good = method(
        &queue_type,
        "Enqueue",
        vec![TypeSig::Var(0), TypeSig::Var(1)],
        TypeSig::Void,
    );
    let mut return_type = good.clone();
    return_type.signature.return_type = TypeSig::Bool;
    let mut parameter = good.clone();
    parameter.signature.params[0] = TypeSig::String;
    let mut static_call = good.clone();
    static_call.signature.has_this = false;
    let mut generic = good.clone();
    generic.signature.generic_arity = 1;
    let mut arguments = good.clone();
    arguments.method_args = vec![TypeHandle::builtin(8)];
    let mut convention = good.clone();
    convention.signature.calling_convention = 5;
    let mut explicit = good.clone();
    explicit.signature.explicit_this = true;
    let mut sentinel = good.clone();
    sentinel.signature.sentinel = Some(0);
    let mut closed = good.clone();
    closed.owner.generic_args[0] = TypeHandle::builtin(14);
    let mut arity = good.clone();
    arity.owner.generic_args.pop();
    let mut slot = good.clone();
    slot.owner = vm.lp_type(
        "System.Collections.Generic.ICollection`1",
        &[TypeHandle::builtin(28)],
    );
    let before = vm.heap.get(queue).unwrap().clone();
    let stats = vm.heap.stats();
    for bad in [
        return_type,
        parameter,
        static_call,
        generic,
        arguments,
        convention,
        explicit,
        sentinel,
        closed,
        arity,
        slot,
    ] {
        let result = vm
            .linked_priority_call(&bad, &[Value::Object(queue), Value::Null, Value::I32(7)])
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        assert_eq!(vm.heap.get(queue).unwrap(), &before);
        assert_eq!(vm.heap.stats(), stats);
    }
    let mut no_receiver = good;
    no_receiver.signature.has_this = false;
    assert!(matches!(
        vm.linked_priority_call(&no_receiver, &[]).unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    assert!(matches!(
        vm.linked_priority_call(
            &method(&queue_type, "get_Capacity", vec![], TypeSig::I4),
            &[Value::Object(queue)]
        )
        .unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/LinkedPriorityFixture.dll"
        ))
        .unwrap();
    let token = |name: &str| {
        vm.assemblies[assembly]
            .type_refs
            .iter()
            .find(|ty| ty.name == name)
            .unwrap()
            .token
    };
    let enumerable_token = token("IEnumerable`1");
    let tuple_token = token("ValueTuple`2");
    for (outer_value, inner_value) in [(false, false), (true, true)] {
        let source = TypeSig::GenericInst {
            is_value_type: outer_value,
            base: enumerable_token,
            args: vec![TypeSig::GenericInst {
                is_value_type: inner_value,
                base: tuple_token,
                args: vec![TypeSig::Var(0), TypeSig::Var(1)],
            }],
        };
        let mut malformed = method(&queue_type, ".ctor", vec![source], TypeSig::Void);
        malformed.assembly = assembly;
        let state = vm.heap.get(queue).unwrap().clone();
        let stats = vm.heap.stats();
        assert!(matches!(
            vm.linked_priority_call(&malformed, &[Value::Object(queue), Value::Null])
                .unwrap(),
            Err(Trap::Error(Error::Unsupported(_)))
        ));
        assert_eq!(vm.heap.get(queue).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
    }

    let list_type = vm.lp_type(LIST, &[TypeHandle::builtin(28)]);
    let list = vm.new_object(&list_type).unwrap();
    let _root = vm.heap.root(list).unwrap();
    vm.linked_priority_call(
        &method(&list_type, ".ctor", vec![], TypeSig::Void),
        &[Value::Object(list)],
    )
    .unwrap()
    .unwrap();
    let collection = vm.lp_type(
        "System.Collections.Generic.ICollection`1",
        &[TypeHandle::builtin(28)],
    );
    let enumerable = vm.lp_type(
        "System.Collections.Generic.IEnumerable`1",
        &[TypeHandle::builtin(28)],
    );
    let before = vm.heap.get(list).unwrap().clone();
    let stats = vm.heap.stats();
    for entry in [
        method(&collection, "AddLast", vec![TypeSig::Var(0)], TypeSig::Void),
        method(&enumerable, "Clear", vec![], TypeSig::Void),
        method(&list_type, "Add", vec![TypeSig::Var(0)], TypeSig::Void),
        method(&list_type, "get_IsReadOnly", vec![], TypeSig::Bool),
        method(&list_type, "get_SyncRoot", vec![], TypeSig::Object),
    ] {
        let args = if entry.signature.params.is_empty() {
            vec![Value::Object(list)]
        } else {
            vec![Value::Object(list), Value::Null]
        };
        let result = vm.linked_priority_call(&entry, &args).unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        assert_eq!(vm.heap.get(list).unwrap(), &before);
        assert_eq!(vm.heap.stats(), stats);
    }
}
