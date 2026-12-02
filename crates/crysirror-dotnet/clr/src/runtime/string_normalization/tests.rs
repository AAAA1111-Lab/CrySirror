use super::*;fn method(vm: &mut Runtime, name: &str) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type("System.String"),
        name: name.into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params: vec![],
            return_type: if name == "Normalize" {
                TypeSig::String
            } else { TypeSig::Bool },
            calling_convention: 0,
            sentinel: None,
        },
    }
}
fn fixture_method(vm: &mut Runtime, name: &str) -> ExternalMethod {
    let module =
        vm.load_assembly(include_bytes!("../../../tests/fixtures/NormalizationDev33.dll")).unwrap();
    let tokens =
        vm.assembly(module).unwrap().member_refs.iter().filter(|m|
                        m.name == name).map(|m| m.token).collect::<Vec<_>>();
    for token in tokens {
        if let Ok(CallTarget::External(e)) =
                vm.resolve_method(module, token, &[], &[]) {
            if vm.base_type_name(&e.owner).unwrap() == "System.String" &&
                    vm.external_key(&e).unwrap().parameter_types == [FORM] {
                return e;
            }
        }
    }
    panic!("independent normalization fixture lacks requested declaration")
}
fn is_resource(result: Option<VmResult<Option<Value>>>) -> bool {
    matches!(result,Some(Err(Trap::Error(Error::ResourceLimit(_)))))
}
#[test]
fn malformed_normalization_declarations_fail_before_allocation() {
    for name in ["Normalize", "IsNormalized"] {
        let mut vm = Runtime::new();
        let source = Value::Object(vm.string("e\u{301}").unwrap());
        let good = fixture_method(&mut vm, name);
        for mode in 0..9 {
            let mut bad = good.clone();
            match mode {
                0 => bad.signature.has_this = false,
                1 => bad.signature.return_type = TypeSig::I4,
                2 => bad.signature.explicit_this = true,
                3 => bad.signature.calling_convention = 5,
                4 => bad.signature.sentinel = Some(0),
                5 => bad.signature.generic_arity = 1,
                6 => bad.method_args.push(TypeHandle::builtin(8)),
                7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                _ => {
                    let TypeSig::ValueType(token) =
                        bad.signature.params[0] else { panic!("enum signature") };
                    bad.signature.params[0] = TypeSig::Class(token);
                }
            }
            let allocated = vm.heap.stats().allocated_objects;
            let result =
                call(&mut vm, &bad, &[source.clone(), Value::I32(1)]);
            assert!(matches!(result,Some(Err(Trap::Error(Error::Unsupported(_))))),"{name}/{mode}: {result:?}");
            assert_eq!(vm.heap.stats().allocated_objects,allocated);
            assert!(vm.transient_roots.is_empty());
            assert!(vm.pending_exception.is_none());
        }
    }
}
#[test]
fn normalization_work_limits_precede_input_copy_and_native_work() {
    let mut vm =
        Runtime::with_config(RuntimeConfig {
                max_steps: Some(32),
                ..RuntimeConfig::default()
            });
    let source = Value::Object(vm.string(&"x".repeat(1024)).unwrap());
    let api = method(&mut vm, "Normalize");
    let allocated = vm.heap.stats().allocated_objects;
    assert!(is_resource(call(&mut vm,&api,std::slice::from_ref(&source))));
    assert_eq!(vm.heap.stats().allocated_objects,allocated);
    assert!(vm.transient_roots.is_empty());
    assert!(vm.pending_exception.is_none());

    let mut vm =
        Runtime::with_config(RuntimeConfig {
                max_steps: Some(10_000),
                ..RuntimeConfig::default()
            });
    let source = Value::Object(vm.string(&"\u{301}".repeat(100)).unwrap());
    let api = method(&mut vm, "Normalize");
    let allocated = vm.heap.stats().allocated_objects;
    assert!(is_resource(call(&mut vm,&api,std::slice::from_ref(&source))));
    assert_eq!(vm.heap.stats().allocated_objects,allocated);
    assert!(vm.transient_roots.is_empty());
    assert!(vm.pending_exception.is_none());
}
#[test]
fn normalization_expansion_is_admitted_before_output_allocation() {
    let mut vm = Runtime::new();
    let api = fixture_method(&mut vm, "Normalize");
    let source = Value::Object(vm.string("ﬃ").unwrap());
    let mut limits = crate::HeapResourceLimits::default();
    limits.max_string_code_units = Some(2);
    vm.heap.set_resource_limits(limits).unwrap();
    let allocated = vm.heap.stats().allocated_objects;
    assert!(is_resource(call(&mut vm,&api,&[source.clone(),Value::I32(5)])));
    assert_eq!(vm.string_value(&source).unwrap(),vec![0xfb03]);
    assert_eq!(vm.heap.stats().allocated_objects,allocated);
    assert!(vm.transient_roots.is_empty());
    assert!(vm.pending_exception.is_none());
}
#[test]
fn already_normalized_text_preserves_identity_at_object_limit() {
    let mut vm = Runtime::new();
    let api = method(&mut vm, "Normalize");
    let source = Value::Object(vm.string("é").unwrap());
    let mut limits = crate::HeapResourceLimits::default();
    limits.max_live_objects = Some(vm.heap.stats().live_objects);
    vm.heap.set_resource_limits(limits).unwrap();
    let allocated = vm.heap.stats().allocated_objects;
    assert_eq!(call(&mut
    vm,&api,std::slice::from_ref(&source)).unwrap().unwrap(),Some(source.clone()));
    assert_eq!(vm.heap.stats().allocated_objects,allocated);
    assert!(vm.transient_roots.is_empty());
    assert!(vm.pending_exception.is_none());
}
#[test]
fn normalization_root_cleanup_preserves_outer_roots_on_success_and_failure() {
    let mut vm = Runtime::new();
    let api = fixture_method(&mut vm, "Normalize");
    let source = Value::Object(vm.string("e\u{301}").unwrap());
    vm.transient_roots.push(source.clone());
    let result =
        call(&mut vm, &api,
                        &[source.clone(),
                                    Value::I32(1)]).unwrap().unwrap().unwrap();
    assert_eq!(vm.string_value(&result).unwrap(),vec![0xe9]);
    assert_eq!(vm.transient_roots,vec![source.clone()]);
    assert!(matches!(call(&mut
    vm,&api,&[source.clone(),Value::I32(99)]),Some(Err(Trap::Exception(_)))));
    assert_eq!(vm.transient_roots,vec![source]);
    assert!(vm.pending_exception.is_none());
}
