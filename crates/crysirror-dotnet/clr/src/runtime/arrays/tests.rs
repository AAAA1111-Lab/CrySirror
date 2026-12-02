use super::*;

fn external(vm: &mut Runtime, assembly: usize, name: &str, parameters: usize) -> ExternalMethod {
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .filter(|m| m.name == name)
        .map(|m| m.token)
        .collect();
    tokens
        .into_iter()
        .find_map(
            |token| match vm.resolve_method(assembly, token, &[], &[]).ok()? {
                CallTarget::External(e)
                    if vm.base_type_name(&e.owner).ok().as_deref() == Some(ARRAY)
                        && e.signature.params.len() == parameters
                        && e.method_args.is_empty() =>
                {
                    Some(e)
                }
                _ => None,
            },
        )
        .unwrap()
}

#[test]
fn forged_array_signatures_fail_before_output_or_heap_mutation() {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/ArrayCompletionFixture.dll"
        ))
        .unwrap();
    let method = external(&mut vm, assembly, "Clear", 3);
    let object = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(3), Value::I32(7)])
        .unwrap();
    let args = [Value::Object(object), Value::I32(0), Value::I32(2)];
    let mut mutations = Vec::new();
    let mut bad = method.clone();
    bad.signature.return_type = TypeSig::Bool;
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.params[1] = TypeSig::I8;
    mutations.push(bad);
    let mut bad = method.clone();
    if let TypeSig::Class(token) = bad.signature.params[0] {
        bad.signature.params[0] = TypeSig::ValueType(token);
    } else {
        panic!("reference fixture Array signature changed");
    }
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.has_this = true;
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.explicit_this = true;
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.calling_convention = 5;
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.sentinel = Some(1);
    mutations.push(bad);
    let mut bad = method.clone();
    bad.signature.generic_arity = 1;
    mutations.push(bad);
    let mut bad = method.clone();
    bad.method_args.push(TypeHandle::builtin(8));
    mutations.push(bad);
    let mut bad = method.clone();
    bad.owner.generic_args.push(TypeHandle::builtin(8));
    mutations.push(bad);
    let before = vm.heap.stats();
    for bad in mutations {
        let result = vm.array_completion_call(&bad, &args).unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        assert_eq!(
            vm.array_elements(&args[0]).unwrap(),
            vec![Value::I32(3), Value::I32(7)]
        );
        assert_eq!(vm.heap.stats(), before);
        assert!(vm.transient_roots.is_empty());
    }
    assert_eq!(
        vm.array_completion_call(&method, &args).unwrap().unwrap(),
        None
    );
    assert_eq!(
        vm.array_elements(&args[0]).unwrap(),
        vec![Value::I32(0), Value::I32(0)]
    );
}

#[test]
fn internal_array_iterator_bridge_is_exact_and_guest_object_return_remains_rejected() {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/ArrayCompletionFixture.dll"
        ))
        .unwrap();
    let mut method = external(&mut vm, assembly, "GetEnumerator", 0);
    let array = Value::Object(
        vm.make_array(TypeHandle::builtin(8), vec![Value::I32(19)])
            .unwrap(),
    );
    method.signature.return_type = TypeSig::Object;
    let before = vm.heap.stats();
    let result = vm
        .array_completion_call(&method, std::slice::from_ref(&array))
        .unwrap();
    assert!(
        matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
        "{result:?}"
    );
    assert_eq!(vm.heap.stats(), before);
    let enumerator = vm.linq_enumerator(array, &TypeHandle::builtin(8)).unwrap();
    assert!(vm.linq_next(&enumerator).unwrap());
    assert_eq!(
        vm.linq_current(&enumerator, &TypeHandle::builtin(8))
            .unwrap(),
        Value::I32(19)
    );
    assert!(!vm.linq_next(&enumerator).unwrap());
    vm.linq_dispose(enumerator).unwrap();
}

#[test]
fn constrained_copy_budget_failure_preserves_destination_and_releases_roots() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        max_steps: Some(2),
        ..RuntimeConfig::default()
    });
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/ArrayCompletionFixture.dll"
        ))
        .unwrap();
    let method = external(&mut vm, assembly, "ConstrainedCopy", 5);
    let source = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(1); 4])
        .unwrap();
    let destination = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(9); 4])
        .unwrap();
    let args = [
        Value::Object(source),
        Value::I32(0),
        Value::Object(destination),
        Value::I32(0),
        Value::I32(4),
    ];
    let roots = vm.heap.stats().root_registrations;
    let result = vm.array_completion_call(&method, &args).unwrap();
    assert!(
        matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
        "{result:?}"
    );
    assert_eq!(vm.array_elements(&args[2]).unwrap(), vec![Value::I32(9); 4]);
    assert_eq!(vm.heap.stats().root_registrations, roots);
    assert!(vm.transient_roots.is_empty());
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(source));
    assert!(!vm.heap.is_live(destination));
}

#[test]
fn reduced_element_relation_is_array_specific_and_excludes_boolean_char_native_width_aliases() {
    let mut vm = Runtime::new();
    for (a, b) in [(4, 5), (6, 7), (8, 9), (10, 11), (24, 25)] {
        assert!(vm
            .array_reduced_type_match(&TypeHandle::builtin(a), &TypeHandle::builtin(b))
            .unwrap());
        assert!(!vm
            .type_assignable(&TypeHandle::builtin(a), &TypeHandle::builtin(b))
            .unwrap());
    }
    for (a, b) in [(2, 5), (3, 7), (10, 24), (11, 25), (8, 12)] {
        assert!(!vm
            .array_reduced_type_match(&TypeHandle::builtin(a), &TypeHandle::builtin(b))
            .unwrap());
    }
}
