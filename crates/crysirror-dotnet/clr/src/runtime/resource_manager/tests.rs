use super::*;
const RESOURCE_DATA: &[u8] =
    include_bytes!("../../../tests/fixtures/resource_manager/assets/Data.resources");
const IMAGE: &[u8] =
    include_bytes!("../../../tests/fixtures/resource_manager/ResourceManagerFixture.dll");

fn layout(bytes: &[u8]) -> (usize, usize, usize, usize) {
    let mut c = file_format::Cursor::new(bytes);
    c.take(12).unwrap();
    c.string().unwrap();
    c.string().unwrap();
    let header = c.position;
    assert_eq!(c.u32().unwrap(), 2);
    let count = c.length().unwrap();
    let types = c.length().unwrap();
    for _ in 0..types {
        c.string().unwrap();
    }
    c.take((8 - (c.position & 7)) & 7).unwrap();
    let hashes = c.position;
    c.take(count * 8).unwrap();
    let data = c.length().unwrap();
    (header, hashes, c.position, data)
}
fn set_u32(bytes: &mut [u8], position: usize, value: u32) {
    bytes[position..position + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn binary_resource_metadata_bounds_are_checked_before_allocating_records() {
    let (header, hashes, names, data) = layout(RESOURCE_DATA);
    let count =
        u32::from_le_bytes(RESOURCE_DATA[header + 4..header + 8].try_into().unwrap()) as usize;
    let positions = hashes + count * 4;
    let mut variants = Vec::new();
    for (position, value) in [
        (header + 4, u32::MAX),
        (header + 8, u32::MAX),
        (names - 4, 0),
        (names - 4, u32::MAX),
        (positions, u32::MAX),
    ] {
        let mut b = RESOURCE_DATA.to_vec();
        set_u32(&mut b, position, value);
        variants.push(b);
    }
    let mut duplicate = RESOURCE_DATA.to_vec();
    duplicate.copy_within(hashes..hashes + 4, hashes + 4);
    duplicate.copy_within(positions..positions + 4, positions + 4);
    variants.push(duplicate);
    let first = u32::from_le_bytes(RESOURCE_DATA[positions..positions + 4].try_into().unwrap())
        as usize
        + names;
    let mut odd = RESOURCE_DATA.to_vec();
    odd[first] |= 1;
    variants.push(odd);
    let mut invalid_code = RESOURCE_DATA.to_vec();
    invalid_code[data] = 17;
    variants.push(invalid_code);
    let mut invalid_user = RESOURCE_DATA.to_vec();
    invalid_user[data] = 64;
    variants.push(invalid_user);
    for bytes in variants {
        assert!(file_format::parse(&bytes).is_err());
    }
    for end in [0, 1, 4, 8, 12, header + 8, names - 1] {
        assert!(
            file_format::parse(&RESOURCE_DATA[..end]).is_err(),
            "length={end}"
        );
    }
}

#[test]
fn binary_resource_payload_lengths_and_reserved_encodings_are_bounded() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..RuntimeConfig::default()
        });
        let set = vm
            .rm_instance(RUNTIME_SET, &[])
            .unwrap()
            .as_object()
            .unwrap();
        let root = vm.root(set).unwrap();
        vm.rm_initialize(set, RESOURCE_DATA, Value::Null, 1)
            .unwrap();
        let entry = vm
            .rm_find(set, &"Bytes".encode_utf16().collect::<Vec<_>>(), false)
            .unwrap()
            .unwrap();
        for data in [
            &[255, 255, 255, 127][..],
            &[255, 255, 255, 255][..],
            &[3, 0, 0, 0, 1][..],
        ] {
            let payload = vm.rm_bytes(data).unwrap();
            vm.rm_set(entry, DATA, payload).unwrap();
            assert!(vm.rm_entry_value(entry, false).is_err());
        }
        for bad in [
            &[128, 128, 128, 128, 16][..],
            &[255, 255, 255, 255, 255][..],
            &[128][..],
        ] {
            assert!(file_format::Cursor::new(bad).seven().is_err());
        }
        drop(root);
    }
}

fn method(
    vm: &mut Runtime,
    assembly: usize,
    owner: &str,
    name: &str,
    params: Vec<TypeSig>,
    result: TypeSig,
) -> ExternalMethod {
    ExternalMethod {
        owner: vm.builtin_type(owner),
        name: name.into(),
        assembly,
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
fn resource_library_rejects_wrong_owner_generic_and_return_signatures() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(IMAGE).unwrap();
    let set = vm.rm_instance(SET, &[]).unwrap();
    let object = set.as_object().unwrap();
    vm.rm_initialize(object, RESOURCE_DATA, Value::Null, 2)
        .unwrap();
    let name = Value::Object(vm.string("Greeting").unwrap());
    let correct = method(
        &mut vm,
        assembly,
        SET,
        "GetString",
        vec![TypeSig::String],
        TypeSig::String,
    );
    let mut variants = Vec::new();
    let mut bad = correct.clone();
    bad.owner = vm.builtin_type(READER);
    variants.push(bad);
    let mut bad = correct.clone();
    bad.signature.return_type = TypeSig::Object;
    variants.push(bad);
    let mut bad = correct.clone();
    bad.signature.explicit_this = true;
    variants.push(bad);
    let mut bad = correct.clone();
    bad.signature.generic_arity = 1;
    variants.push(bad);
    let mut bad = correct.clone();
    bad.signature.calling_convention = 5;
    variants.push(bad);
    let mut bad = correct.clone();
    bad.method_args.push(TypeHandle::builtin(8));
    variants.push(bad);
    let mut bad = correct.clone();
    bad.signature.params[0] = TypeSig::I4;
    variants.push(bad);
    for bad in variants {
        assert!(matches!(
            vm.resource_manager_call(&bad, &[set.clone(), name.clone()]),
            Some(Err(Trap::Error(Error::Unsupported(_))))
        ));
    }
    assert!(matches!(
        vm.resource_manager_call(&correct, &[set, name]),
        Some(Ok(Some(Value::Object(_))))
    ));
}

#[test]
fn resource_registration_rejects_metadata_mismatches_and_does_not_publish_failures() {
    const FACADE: &[u8] =
        include_bytes!("../../../tests/fixtures/resource_manager/ResourceCompletionModule.dll");
    const MODULE: &[u8] =
        include_bytes!("../../../tests/fixtures/resource_manager/ResourceCompletionPart.netmodule");
    let mut vm = Runtime::new();
    let id = vm.load_assembly(FACADE).unwrap();
    Arc::make_mut(&mut vm.assemblies[id]).files[0]
        .hash_value
        .clear();
    Arc::make_mut(&mut vm.assemblies[id]).manifest_resources[1].offset = u32::MAX;
    assert!(matches!(
        vm.register_assembly_resource_file(id, "ResourceCompletionPart.netmodule", MODULE),
        Err(Error::BadImage(_))
    ));
    Arc::make_mut(&mut vm.assemblies[id]).manifest_resources[1].offset = 8;
    Arc::make_mut(&mut vm.assemblies[id]).manifest_resources[0].name = "missing".into();
    assert!(matches!(
        vm.register_assembly_resource_file(id, "ResourceCompletionPart.netmodule", MODULE),
        Err(Error::BadImage(_))
    ));
    Arc::make_mut(&mut vm.assemblies[id]).manifest_resources[0].name = "first".into();
    Arc::make_mut(&mut vm.assemblies[id]).files[0].name = "Other.netmodule".into();
    assert!(matches!(
        vm.register_assembly_resource_file(id, "Other.netmodule", MODULE),
        Err(Error::BadImage(_))
    ));
    Arc::make_mut(&mut vm.assemblies[id]).files[0].name = "ResourceCompletionPart.netmodule".into();
    vm.register_assembly_resource_file(id, "ResourceCompletionPart.netmodule", MODULE)
        .unwrap();
}

#[test]
fn resource_file_digests_are_validated_without_falling_back_to_another_algorithm() {
    let bytes =
        include_bytes!("../../../tests/fixtures/resource_manager/ResourceLinkedFixture.dll");
    let contents =
        include_bytes!("../../../tests/fixtures/resource_manager/registered-resource.bin");
    let mut assembly = Assembly::parse(bytes).unwrap();
    let token = assembly.files[0].token;
    assembly
        .validate_resource_file_contents(token, contents)
        .unwrap();
    assert!(matches!(
        assembly.validate_resource_file_contents(token, &[0, 0, 0, 0]),
        Err(Error::BadImage(_))
    ));
    assembly.hash_algorithm = 0x800c;
    assert!(matches!(
        assembly.validate_resource_file_contents(token, contents),
        Err(Error::Unsupported(_))
    ));
    assembly.files[0].hash_value.clear();
    assembly
        .validate_resource_file_contents(token, contents)
        .unwrap();
}
