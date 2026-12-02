use super::*;
fn method(
    owner: TypeHandle,
    name: &str,
    params: Vec<TypeSig>,
    returned: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner,
        name: name.into(),
        assembly: usize::MAX,
        method_token: None,
        method_args: vec![],
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: returned,
            calling_convention: 0,
            sentinel: None,
        },
    }
}
#[test]
fn platform_core_identity_rejects_forged_signatures_before_mutation() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type(ASSEMBLY_NAME);
    let receiver = new(&mut vm, ASSEMBLY_NAME, &[]).unwrap();
    let name = text(&mut vm, "kept").unwrap();
    let set = method(ty.clone(), "set_Name", vec![TypeSig::String], TypeSig::Void);
    call(&mut vm, &set, &[receiver.clone(), name.clone()])
        .unwrap()
        .unwrap();
    let bad = method(ty, "set_Name", vec![TypeSig::String], TypeSig::I4);
    let roots = vm.transient_roots.len();
    let before = vm.heap.get(receiver.as_object().unwrap()).unwrap().clone();
    assert!(matches!(
        call(&mut vm, &bad, &[receiver.clone(), Value::Null]).unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
    let after = vm.heap.get(receiver.as_object().unwrap()).unwrap();
    let ObjectData::Instance { fields: before, .. } = before else {
        panic!("instance")
    };
    let ObjectData::Instance { fields: after, .. } = after else {
        panic!("instance")
    };
    assert_eq!(&before, after);
    assert_eq!(vm.transient_roots.len(), roots);
    let ty = vm.builtin_type(VERSION);
    let value = version::make(&mut vm, [2, 3, 4, 5]).unwrap();
    let bad = method(ty, "ToString", vec![TypeSig::String], TypeSig::String);
    assert!(matches!(
        call(&mut vm, &bad, &[value, Value::Null]).unwrap(),
        Err(Trap::Error(Error::Unsupported(_)))
    ));
}
#[test]
fn platform_core_identity_version_width_is_int32_on_every_host() {
    let maximum = "2147483647.2147483647.2147483647.2147483647"
        .encode_utf16()
        .collect::<Vec<_>>();
    assert_eq!(version::parse(&maximum).unwrap(), [i32::MAX; 4]);
    assert!(version::parse(&"2147483648.1".encode_utf16().collect::<Vec<_>>()).is_err());
    assert_eq!(version::hash([1, 2, 3, 4]), 270544900);
    assert_eq!(version::hash([1, 2, -1, -1]), 271581183);
}

#[test]
fn version_string_builder_bridge_uses_the_explicit_formattable_slot() {
    // VersionUtf8 and the unchanged dev19 VersionParseEdges /
    // AssemblyVersionSentinels oracles independently establish these contracts:
    // explicit IFormattable ignores format/provider, and Append(object) emits
    // the actual Version component count.
    for (parts, expected) in [
        ([1, 2, -1, -1], "1.2|1.2"),
        ([1, 2, 3, -1], "1.2.3|1.2.3"),
        ([1, 2, 3, 4], "1.2.3.4|1.2.3.4"),
    ] {
        let mut vm = Runtime::new();
        let value = version::make(&mut vm, parts).unwrap();
        let builder = new(&mut vm, "System.Text.StringBuilder", &[]).unwrap();
        let builder_type = vm.builtin_type("System.Text.StringBuilder");
        let ctor = method(builder_type.clone(), ".ctor", vec![], TypeSig::Void);
        vm.invoke_target(CallTarget::External(ctor), vec![builder.clone()]).unwrap();
        let append = method(builder_type.clone(), "Append", vec![TypeSig::Object],
                            TypeSig::Class(builder_type.token));
        vm.invoke_target(CallTarget::External(append), vec![builder.clone(), value.clone()]).unwrap();
        let formatting = text(&mut vm, "|{0:bad}").unwrap();
        let append_format = method(builder_type.clone(), "AppendFormat",
                                   vec![TypeSig::String, TypeSig::Object], TypeSig::Class(builder_type.token));
        vm.invoke_target(CallTarget::External(append_format), vec![builder.clone(), formatting, value]).unwrap();
        vm.collect_garbage().unwrap();
        let to_string = method(builder_type, "ToString", vec![], TypeSig::String);
        let result = vm.invoke_target(CallTarget::External(to_string), vec![builder]).unwrap().unwrap();
        assert_eq!(vm.get_string(result.as_object().unwrap()).unwrap(), expected);
    }
}

#[test]
fn version_format_bridge_does_not_admit_forged_public_or_interface_signatures() {
    let mut vm = Runtime::new();
    let value = version::make(&mut vm, [1, 2, 3, 4]).unwrap();
    let version_type = vm.builtin_type(VERSION);
    let interface = vm.builtin_type("System.IFormattable");
    let provider = vm.builtin_type("System.IFormatProvider");
    let signature = vec![TypeSig::String, TypeSig::Class(provider.token)];
    let good = method(interface, "ToString", signature.clone(), TypeSig::String);
    let args = [value, Value::Null, Value::Null];
    let result = call(&mut vm, &good, &args).unwrap().unwrap().unwrap();
    assert_eq!(vm.get_string(result.as_object().unwrap()).unwrap(), "1.2.3.4");
    for variant in 0..9 {
        let mut bad = good.clone();
        match variant {
            0 => bad.owner = version_type.clone(),
            1 => bad.signature.explicit_this = true,
            2 => bad.signature.generic_arity = 1,
            3 => bad.method_args.push(TypeHandle::builtin(14)),
            4 => bad.signature.return_type = TypeSig::Object,
            5 => bad.signature.params[1] = TypeSig::ValueType(provider.token),
            6 => bad.signature.calling_convention = 5,
            7 => bad.signature.sentinel = Some(0),
            _ => bad.signature.params[0] = TypeSig::I4,
        }
        let allocated = vm.heap.stats().allocated_objects;
        let statics = vm.statics.clone();
        let roots = vm.transient_roots.clone();
        assert!(matches!(call(&mut vm, &bad, &args).unwrap(),
                         Err(Trap::Error(Error::Unsupported(_)))), "variant {variant}");
        assert_eq!(vm.heap.stats().allocated_objects, allocated);
        assert_eq!(vm.statics, statics);
        assert_eq!(vm.transient_roots, roots);
    }
}
#[test]
fn platform_core_identity_no_external_resource_on_display_name_parse() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type(ASSEMBLY_NAME);
    let receiver = new(&mut vm, ASSEMBLY_NAME, &[]).unwrap();
    let input = text(
        &mut vm,
        "Unloaded, Version=2.3, Culture=neutral, PublicKeyToken=null",
    )
    .unwrap();
    let ctor = method(ty, ".ctor", vec![TypeSig::String], TypeSig::Void);
    let count = vm.assemblies.len();
    call(&mut vm, &ctor, &[receiver, input]).unwrap().unwrap();
    assert_eq!(vm.assemblies.len(), count);
}
#[test]
fn platform_core_identity_display_name_budget_precedes_storage_mutation() {
    let mut vm = Runtime::new();
    let receiver = new(&mut vm, ASSEMBLY_NAME, &[]).unwrap();
    let input = text(&mut vm, &"a".repeat(256)).unwrap();
    let ty = vm.builtin_type(ASSEMBLY_NAME);
    let ctor = method(ty, ".ctor", vec![TypeSig::String], TypeSig::Void);
    vm.config.max_steps = Some(vm.steps + 16);
    assert!(matches!(
        call(&mut vm, &ctor, &[receiver.clone(), input]).unwrap(),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    let ObjectData::Instance { fields, .. } = vm.heap.get(receiver.as_object().unwrap()).unwrap()
    else {
        panic!("instance")
    };
    assert!(fields.is_empty());
}

#[test]
fn platform_core_identity_profile_assembly_is_cached_but_never_fabricates_an_image() {
    let mut vm = Runtime::new();
    let a = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/CoreIdentityAdvancedDev19Fixture.dll"
        ))
        .unwrap();
    let row = vm
        .assembly(a)
        .unwrap()
        .member_refs
        .iter()
        .find(|r| r.name == "get_Assembly")
        .unwrap()
        .token;
    let CallTarget::External(e) = vm.resolve_method(a, row, &[], &[]).unwrap() else {
        panic!("framework method")
    };
    let reflection = Value::Object(
        vm.reflection_object(RuntimeToken::Type(TypeHandle::builtin(8)))
            .unwrap(),
    );
    let first = call(&mut vm, &e, &[reflection.clone()])
        .unwrap()
        .unwrap()
        .unwrap();
    let second = call(&mut vm, &e, &[reflection]).unwrap().unwrap().unwrap();
    assert_eq!(first, second);
    assert!(matches!(
        vm.reflected_resource_assembly(&first),
        Err(Error::Unsupported(_))
    ));
    assert!(vm.statics.values().any(|v| v == &first));
}
