use super::*;

fn external(vm: &mut Runtime, enumerable: bool) -> ExternalMethod {
    let assembly = if vm.assembly(0).is_ok() {
        0
    } else {
        vm.load_assembly(include_bytes!(
            "../../../../../tests/fixtures/StringJoinFixture.dll"
        ))
        .unwrap()
    };
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .filter(|method| method.name == "Join")
        .map(|method| method.token)
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(method)) = vm.resolve_method(assembly, token, &[], &[]) else {
            continue;
        };
        let s = &method.signature;
        if s.params.len() == 2
            && s.generic_arity == 0
            && s.params[0] == TypeSig::String
            && if enumerable {
                matches!(&s.params[1], TypeSig::GenericInst { args, .. } if args == &[TypeSig::String])
            } else {
                s.params[1] == TypeSig::SzArray(Box::new(TypeSig::String))
            }
        {
            return method;
        }
    }
    panic!("independently compiled String.Join entry point");
}

#[test]
fn string_join_rejects_forged_and_nonexistent_signatures() {
    let mut vm = Runtime::new();
    let method = external(&mut vm, false);
    assert!(shape(&mut vm, &method, 2).is_some());
    let mut invalid_methods = Vec::new();
    let mut copy = method.clone();
    copy.signature.has_this = true;
    invalid_methods.push(copy);
    let mut copy = method.clone();
    copy.signature.explicit_this = true;
    invalid_methods.push(copy);
    let mut copy = method.clone();
    copy.signature.return_type = TypeSig::Object;
    invalid_methods.push(copy);
    let mut copy = method.clone();
    copy.signature.calling_convention = 5;
    invalid_methods.push(copy);
    let mut copy = method.clone();
    copy.signature.sentinel = Some(1);
    invalid_methods.push(copy);
    let mut copy = method.clone();
    copy.signature.generic_arity = 1;
    copy.method_args = vec![TypeHandle::builtin(8)];
    invalid_methods.push(copy);
    let mut copy = method.clone();
    copy.owner.generic_args = vec![TypeHandle::builtin(8)];
    invalid_methods.push(copy);
    let mut copy = method.clone();
    copy.signature.params[1] = TypeSig::SzArray(Box::new(TypeSig::I4));
    invalid_methods.push(copy);
    let mut copy = external(&mut vm, true);
    copy.signature.params[0] = TypeSig::Char;
    invalid_methods.push(copy);
    for method in invalid_methods {
        assert!(shape(&mut vm, &method, 2).is_none());
    }
    let mut instance = method;
    instance.signature.has_this = true;
    let key = MethodKey::new(
        "System.String",
        "Join",
        &["System.String", "System.String[]"],
        true,
    );
    assert!(matches!(
        super::super::call(&mut vm, &instance, &[], &key),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
}

#[test]
fn string_join_checks_work_and_heap_limits_before_output_allocation() {
    for (budget, limit, length) in [(Some(16), None, 80), (None, Some(5), 3)] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            max_steps: budget,
            ..RuntimeConfig::default()
        });
        let method = external(&mut vm, false);
        let value = Value::Object(vm.string(&"a".repeat(length)).unwrap());
        let separator = Value::Object(vm.string("-").unwrap());
        let array = vm
            .make_array(TypeHandle::builtin(14), vec![value.clone(), value.clone()])
            .unwrap();
        if let Some(limit) = limit {
            let mut limits = vm.heap.resource_limits().clone();
            limits.max_string_code_units = Some(limit);
            vm.heap.set_resource_limits(limits).unwrap();
        }
        let roots = vm.transient_roots.len();
        let usage = vm.heap.resource_usage().unwrap();
        let result = call(&mut vm, &method, &[separator, Value::Object(array)]);
        assert!(
            matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
            "{result:?}"
        );
        assert_eq!(vm.transient_roots.len(), roots);
        assert_eq!(
            vm.heap.resource_usage().unwrap().live_objects,
            usage.live_objects
        );
        assert_eq!(
            vm.heap.resource_usage().unwrap().live_payload_bytes,
            usage.live_payload_bytes
        );
        assert_eq!(item(&vm, array, 0).unwrap(), value);
        assert_eq!(item(&vm, array, 1).unwrap(), value);
    }
}

#[test]
fn string_join_restores_roots_and_exception_state_after_callbacks() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            max_steps: Some(500_000),
            ..RuntimeConfig::default()
        });
        let module = vm
            .load_assembly(include_bytes!(
                "../../../../../tests/fixtures/StringJoinFixture.dll"
            ))
            .unwrap();
        let roots = vm.transient_roots.len();
        for _ in 0..2 {
            assert_eq!(
                vm.invoke_static(
                    module,
                    "StringJoinFixtures.Cases",
                    "PlatformStringJoin",
                    &[]
                )
                .unwrap(),
                Some(Value::I32(1))
            );
            let value = vm
                .invoke_static(
                    module,
                    "StringJoinFixtures.Cases",
                    "DisposalExceptionAndFilterOrder",
                    &[],
                )
                .unwrap()
                .unwrap();
            assert!(vm
                .get_string(value.as_object().unwrap())
                .unwrap()
                .starts_with("cleanup/"));
            assert_eq!(vm.transient_roots.len(), roots);
            assert!(vm.pending_exception.is_none());
            vm.collect_garbage().unwrap();
        }
    }
}
