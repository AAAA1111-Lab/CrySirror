use super::*;

fn empty_method(vm: &mut Runtime) -> ExternalMethod {
    let assembly = vm.load_assembly(include_bytes!(
        "../../../tests/fixtures/CollectionsDev33.dll"
    )).unwrap();
    let tokens: Vec<_> = vm.assembly(assembly).unwrap().member_refs.iter()
        .map(|row| row.token).collect();
    tokens.into_iter().find_map(|token| match vm.resolve_method(assembly, token, &[], &[]) {
        Ok(CallTarget::External(method))
            if method.name == "get_Empty"
                && method.owner.generic_args == [TypeHandle::builtin(8)]
                && vm.base_type_name(&method.owner).unwrap() == READONLY => Some(method),
        _ => None,
    }).expect("real ReadOnlyCollection<int>.Empty MemberRef")
}

#[test]
fn readonly_empty_uses_traced_closed_generic_statics_and_array_empty_identity() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig { gc_stress: stress, ..Default::default() });
        let method = empty_method(&mut vm);
        let value = vm.list_runtime_call(&method, &[]).unwrap().unwrap().unwrap();
        let object = value.as_object().unwrap();
        let backing = vm.list_get(object, OWNER).unwrap();
        assert_eq!(backing, vm.arr_empty(&TypeHandle::builtin(8)).unwrap());
        let mut string_method = method.clone();
        string_method.owner.generic_args = vec![TypeHandle::builtin(14)];
        let strings = vm.list_runtime_call(&string_method, &[]).unwrap().unwrap().unwrap();
        assert_ne!(value, strings);
        for _ in 0..5 { vm.collect_garbage().unwrap(); }
        assert!(vm.heap.get(object).is_ok());
        assert!(vm.heap.get(backing.as_object().unwrap()).is_ok());
        assert!(vm.heap.get(strings.as_object().unwrap()).is_ok());
        let stats = vm.heap.stats();
        assert_eq!(vm.list_runtime_call(&method, &[]).unwrap().unwrap(), Some(value));
        assert_eq!(vm.list_runtime_call(&string_method, &[]).unwrap().unwrap(), Some(strings));
        assert_eq!(vm.heap.stats(), stats, "cache reads allocate no replacement wrappers");
        assert!(vm.transient_roots.is_empty());
    }
}

#[test]
fn readonly_empty_rejects_forged_signatures_before_allocating_or_caching() {
    let mut vm = Runtime::new();
    let method = empty_method(&mut vm);
    for variant in 0..12 {
        let mut forged = method.clone();
        match variant {
            0 => forged.signature.has_this = true,
            1 => forged.signature.explicit_this = true,
            2 => forged.signature.generic_arity = 1,
            3 => forged.method_args.push(TypeHandle::builtin(8)),
            4 => forged.signature.params.push(TypeSig::I4),
            5 => forged.signature.return_type = TypeSig::Object,
            6 => forged.signature.return_type = TypeSig::SzArray(Box::new(TypeSig::Var(0))),
            7 => forged.signature.calling_convention = 5,
            8 => forged.signature.sentinel = Some(0),
            9 => match &mut forged.signature.return_type {
                TypeSig::GenericInst { is_value_type, .. } => *is_value_type = true,
                _ => panic!("get_Empty must return a class generic instantiation"),
            },
            10 => forged.owner.generic_args.clear(),
            11 => forged.signature.return_type = TypeSig::MVar(0),
            _ => unreachable!(),
        }
        let before = vm.heap.stats();
        let static_count = vm.statics.len();
        assert!(matches!(vm.list_runtime_call(&forged, &[]),
            Some(Err(Trap::Error(Error::Unsupported(_))))), "variant={variant}: {forged:?}");
        assert_eq!(vm.heap.stats(), before, "variant={variant}");
        assert_eq!(vm.statics.len(), static_count, "variant={variant}");
    }
    assert!(matches!(vm.list_runtime_call(&method, &[Value::I32(1)]),
        Some(Err(Trap::Error(Error::Unsupported(_))))));
}

#[test]
fn argument_constructor_rejects_forged_memberrefs_before_overwriting_payload() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(include_bytes!("../../../tests/fixtures/CollectionsDev33.dll")).unwrap();
    let tokens: Vec<_> = vm.assembly(assembly).unwrap().member_refs.iter().map(|row| row.token).collect();
    let method = tokens.into_iter().find_map(|token| match vm.resolve_method(assembly, token, &[], &[]) {
        Ok(CallTarget::External(e)) if e.name == ".ctor"
            && vm.base_type_name(&e.owner).unwrap() == "System.ArgumentException"
            && e.signature.params == [TypeSig::String, TypeSig::String] => Some(e),
        _ => None,
    }).unwrap();
    let object = vm.new_object(&method.owner).unwrap();
    let _root = vm.heap.root(object).unwrap();
    let text = vm.string("sentinel").unwrap();
    let _text = vm.heap.root(text).unwrap();
    let args = [Value::Object(object), Value::Object(text), Value::Object(text)];
    for variant in 0..8 {
        let mut forged = method.clone();
        match variant {
            0 => forged.signature.has_this = false,
            1 => forged.signature.explicit_this = true,
            2 => forged.signature.generic_arity = 1,
            3 => forged.method_args.push(TypeHandle::builtin(8)),
            4 => forged.signature.return_type = TypeSig::I4,
            5 => forged.signature.calling_convention = 5,
            6 => forged.signature.sentinel = Some(0),
            7 => forged.signature.params.push(TypeSig::String),
            _ => unreachable!(),
        }
        let before = vm.heap.get(object).unwrap().clone();
        let stats = vm.heap.stats();
        let rejected = vm.call_external(&forged, &args);
        if matches!(variant, 0 | 7) {
            // The shared dispatcher rejects arity before the intrinsic family.
            assert!(matches!(rejected, Err(Trap::Error(Error::InvalidProgram(_)))), "variant={variant}: {rejected:?}");
        } else {
            assert!(matches!(rejected, Err(Trap::Error(Error::Unsupported(_)))), "variant={variant}: {rejected:?}");
        }
        assert_eq!(vm.heap.get(object).unwrap(), &before);
        assert_eq!(vm.heap.stats(), stats);
    }
}
