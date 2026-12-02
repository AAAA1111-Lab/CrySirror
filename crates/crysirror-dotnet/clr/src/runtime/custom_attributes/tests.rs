use super::*;

#[test]
fn custom_attribute_dispatch_rejects_undeclared_signature_shapes() {
    let mut runtime = Runtime::new();
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/CustomAttributesFixture.dll"
        ))
        .unwrap();
    let refs = runtime.assembly(assembly).unwrap().member_refs.clone();
    let mut candidate = None;
    for row in refs {
        if row.name != "GetCustomAttributes" {
            continue;
        }
        let Ok(CallTarget::External(external)) =
            runtime.resolve_method(assembly, row.token, &[], &[])
        else {
            continue;
        };
        if external.signature.has_this && external.signature.params.len() == 2 {
            let name = runtime.base_type_name(&external.owner).unwrap();
            if matches!(
                name.as_str(),
                "System.Reflection.MemberInfo" | "System.Type"
            ) {
                candidate = Some(external);
                break;
            }
        }
    }
    let original = candidate.expect("real provider MemberRef");
    let target = runtime
        .find_type(assembly, "CustomAttributeFixtures.PayloadTarget")
        .unwrap();
    let target = Value::Object(
        runtime
            .reflection_object(RuntimeToken::Type(target))
            .unwrap(),
    );
    let object = Value::Object(
        runtime
            .reflection_object(RuntimeToken::Type(TypeHandle::builtin(28)))
            .unwrap(),
    );
    let args = [target, object, Value::I32(0)];
    let mark = runtime.transient_roots.len();
    for mode in 0..5 {
        let mut external = original.clone();
        match mode {
            0 => external.signature.return_type = TypeSig::I4,
            1 => external.signature.params.swap(0, 1),
            2 => external.signature.explicit_this = true,
            3 => external.signature.calling_convention = 5,
            _ => external.signature.has_this = false,
        }
        assert!(
            matches!(
                runtime.custom_attributes_call(&external, &args),
                Some(Err(Trap::Error(Error::Unsupported(_))))
            ),
            "mutation {mode}"
        );
        assert_eq!(runtime.transient_roots.len(), mark);
    }
}

#[test]
fn custom_attribute_value_type_signature_kind_is_not_erased() {
    let mut runtime = Runtime::new();
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/CustomAttributesFixture.dll"
        ))
        .unwrap();
    let refs = runtime.assembly(assembly).unwrap().type_refs.clone();
    let token = refs
        .iter()
        .find(|r| r.name == "CustomAttributeTypedArgument")
        .unwrap()
        .token;
    let typed = runtime.builtin_type(TYPED);
    let external = ExternalMethod {
        owner: typed.clone(),
        name: "Equals".into(),
        assembly,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            calling_convention: 0,
            sentinel: None,
            params: vec![TypeSig::Class(token)],
            return_type: TypeSig::Bool,
        },
    };
    let value = runtime.default_value(&typed).unwrap();
    assert!(matches!(
        runtime.custom_attributes_call(&external, &[value.clone(), value]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
}
