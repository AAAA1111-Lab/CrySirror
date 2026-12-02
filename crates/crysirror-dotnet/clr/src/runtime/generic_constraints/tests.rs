use super::*;

#[test]
fn private_adapter_metadata_keeps_arity_and_invalid_argument_checks() {
    let mut runtime = Runtime::new();
    let byref = runtime
        .compound_type(TypeHandle::builtin(8), CompoundTypeKind::ByRef)
        .unwrap();
    for name in [
        "UnityClr.BlockingAsyncEnumerable`1",
        "UnityClr.BlockingAsyncEnumerator`1",
    ] {
        let definition = runtime.builtin_type(name);
        let mut valid = definition.clone();
        valid.generic_args.push(TypeHandle::builtin(8));
        runtime.new_object(&valid).unwrap();
        for arguments in [
            vec![TypeHandle::builtin(8), TypeHandle::builtin(14)],
            vec![byref.clone()],
        ] {
            let mut malformed = definition.clone();
            malformed.generic_args = arguments;
            let before = runtime.heap.stats();
            assert!(matches!(
                runtime.new_object(&malformed),
                Err(Error::TypeLoad(_))
            ));
            assert_eq!(runtime.heap.stats(), before);
        }
    }
    for name in ["UnityClr.UnknownAdapter`1", "System.UnknownGeneric`1"] {
        let mut unknown = runtime.builtin_type(name);
        unknown.generic_args.push(TypeHandle::builtin(8));
        let before = runtime.heap.stats();
        assert!(matches!(
            runtime.new_object(&unknown),
            Err(Error::Unsupported(_))
        ));
        assert_eq!(runtime.heap.stats(), before);
    }
}

#[test]
fn forged_generic_reflection_owner_and_value_marker_are_rejected_before_construction() {
    let mut runtime = Runtime::new();
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/GenericConstraintsFixture.dll"
        ))
        .unwrap();
    let token = runtime
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .find(|member| member.name == "MakeGenericType")
        .unwrap()
        .token;
    let CallTarget::External(valid) = runtime.resolve_method(assembly, token, &[], &[]).unwrap()
    else {
        panic!("expected reflection member reference")
    };
    let definition = runtime
        .find_type(assembly, "GenericConstraintFixtures.Any`1")
        .unwrap();
    let target = Value::Object(
        runtime
            .reflection_object(RuntimeToken::Type(definition))
            .unwrap(),
    );
    let argument = Value::Object(
        runtime
            .reflection_object(RuntimeToken::Type(TypeHandle::builtin(8)))
            .unwrap(),
    );
    let element = runtime.builtin_type("System.Type");
    let array = Value::Object(runtime.make_array(element, vec![argument]).unwrap());
    let arguments = [target, array];
    let mut forged_owner = valid.clone();
    forged_owner.owner = runtime.builtin_type("System.Reflection.MemberInfo");
    let mut forged_marker = valid;
    let TypeSig::Class(returned) = forged_marker.signature.return_type else {
        panic!("expected class return")
    };
    forged_marker.signature.return_type = TypeSig::ValueType(returned);
    for method in [forged_owner, forged_marker] {
        let key = runtime.external_key(&method).unwrap();
        let types = runtime.reflection_types.len();
        let roots = runtime.transient_roots.len();
        let result = runtime
            .generic_reflection_call(&method, &arguments, &key)
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Managed { ref type_name, .. })) if type_name == "System.MissingMethodException"),
            "{result:?}"
        );
        assert_eq!(runtime.reflection_types.len(), types);
        assert_eq!(runtime.transient_roots.len(), roots);
    }
}

#[test]
fn reflected_compound_nesting_has_an_explicit_resource_boundary() {
    let mut runtime = Runtime::new();
    let mut element = TypeHandle::builtin(8);
    for _ in 0..128 {
        element = runtime
            .compound_type(element, CompoundTypeKind::Vector)
            .unwrap();
    }
    assert!(!runtime
        .reflection_contains_generic_parameters(&element)
        .unwrap());
    assert!(matches!(
        runtime.compound_type(element, CompoundTypeKind::Vector),
        Err(Error::TypeLoad(_))
    ));
    let definition = runtime.builtin_type("System.Collections.Generic.List`1");
    let mut nested = TypeHandle::builtin(8);
    for _ in 0..128 {
        let mut ty = definition.clone();
        ty.generic_args.push(nested);
        runtime.validate_constructed_type(&ty).unwrap();
        nested = ty;
    }
    let mut too_deep = definition;
    too_deep.generic_args.push(nested);
    assert!(matches!(
        runtime.validate_constructed_type(&too_deep),
        Err(Error::TypeLoad(_))
    ));
}
