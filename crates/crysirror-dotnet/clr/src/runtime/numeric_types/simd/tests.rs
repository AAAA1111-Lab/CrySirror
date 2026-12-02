use super::*;

#[test]
fn simd_dev19_percent_formats_match_independent_coreclr_without_double_rounding() {
    let release = include_str!("../../../../validation/dev19/simd-format-reference/Release.txt");
    let debug = include_str!("../../../../validation/dev19/simd-format-reference/Debug.txt");
    assert_eq!(release, debug);
    let mut count = 0;
    for row in release.lines() {
        let columns: Vec<_> = row.split('|').collect();
        assert_eq!(columns.len(), 3);
        let value = f64::from_bits(u64::from_str_radix(columns[0], 16).unwrap());
        assert_eq!(
            text::float(value, false, columns[1]).unwrap(),
            columns[2],
            "{} {}",
            columns[0],
            columns[1]
        );
        count += 1;
    }
    assert_eq!(count, 36);
}

fn load(vm: &mut Runtime) -> usize {
    vm.load_assembly(include_bytes!(
        "../../../../tests/fixtures/SimdDev19Fixture.dll"
    ))
    .unwrap()
}
fn method(
    vm: &mut Runtime,
    assembly: usize,
    owner: &str,
    name: &str,
    parameters: &[&str],
) -> ExternalMethod {
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .filter(|m| m.name == name)
        .map(|m| m.token)
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(e)) = vm.resolve_method(assembly, token, &[], &[]) else {
            continue;
        };
        if vm.base_type_name(&e.owner).unwrap() == owner
            && vm
                .external_key(&e)
                .is_ok_and(|k| k.parameter_types == parameters)
        {
            return e;
        }
    }
    panic!("independent SIMD member missing: {owner}::{name} {parameters:?}");
}
fn address(array: ObjectRef) -> Value {
    Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 })
}
fn rejected(result: Option<VmResult<Option<Value>>>) -> bool {
    matches!(
        result,
        Some(Err(Trap::Error(
            Error::InvalidProgram(_) | Error::Unsupported(_)
        )))
    )
}

#[test]
fn simd_dev19_schema_and_record_identity_reject_before_writes() {
    let mut vm = Runtime::new();
    let assembly = load(&mut vm);
    let original = method(
        &mut vm,
        assembly,
        Fixed::M44.name(),
        "Invert",
        &[Fixed::M44.name(), "System.Numerics.Matrix4x4&"],
    );
    let ty = vm.builtin_type(Fixed::M44.name());
    let initial = fixed_value(&mut vm, Fixed::M44, &fixed::identity(Fixed::M44));
    let output_array = vm.make_array(ty.clone(), vec![initial.clone()]).unwrap();
    let args = [initial.clone(), address(output_array)];
    let before = vm.heap.stats();
    for variant in 0..11 {
        let mut e = original.clone();
        match variant {
            0 => e.signature.has_this = true,
            1 => e.signature.explicit_this = true,
            2 => e.signature.calling_convention = 5,
            3 => e.signature.sentinel = Some(0),
            4 => e.signature.generic_arity = 1,
            5 => e.method_args.push(TypeHandle::builtin(8)),
            6 => e.signature.return_type = TypeSig::I4,
            7 => e.signature.params[1] = TypeSig::Object,
            8 => e.signature.params.push(TypeSig::R4),
            9 => e.owner.generic_args.push(TypeHandle::builtin(8)),
            _ => {
                if let TypeSig::ValueType(token) = e.signature.params[0] {
                    e.signature.params[0] = TypeSig::Class(token);
                }
            }
        }
        assert!(
            rejected(vm.numeric_types_call(&e, &args)),
            "signature {variant}"
        );
        assert_eq!(
            vm.array_elements(&Value::Object(output_array)).unwrap(),
            vec![initial.clone()]
        );
        assert_eq!(vm.heap.stats(), before);
    }
    let Value::Struct(record) = initial.clone() else {
        unreachable!()
    };
    let mut wrong_float = record.clone();
    wrong_float
        .fields
        .insert(field(&ty, FIELD), Value::F64(1.0));
    let mut extra = record.clone();
    extra.fields.insert(field(&ty, FIELD + 16), Value::F32(1.0));
    let wrong_ty = vm.builtin_type(Fixed::V4.name());
    let boxed = vm
        .heap
        .allocate(ObjectData::Boxed {
            ty: wrong_ty,
            value: initial.clone(),
        })
        .unwrap();
    for value in [
        Value::Struct(wrong_float),
        Value::Struct(extra),
        Value::Object(boxed),
    ] {
        assert!(rejected(
            vm.numeric_types_call(&original, &[value, address(output_array)])
        ));
        assert_eq!(
            vm.array_elements(&Value::Object(output_array)).unwrap(),
            vec![initial.clone()]
        );
    }
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn simd_dev19_all_out_locations_and_budget_validate_before_first_write() {
    let mut vm = Runtime::new();
    let assembly = load(&mut vm);
    let e = method(
        &mut vm,
        assembly,
        Fixed::M44.name(),
        "Decompose",
        &[
            Fixed::M44.name(),
            "System.Numerics.Vector3&",
            "System.Numerics.Quaternion&",
            "System.Numerics.Vector3&",
        ],
    );
    let m = fixed_value(&mut vm, Fixed::M44, &fixed::identity(Fixed::M44));
    let vt = vm.builtin_type(Fixed::V3.name());
    let qt = vm.builtin_type(Fixed::Q.name());
    let v = fixed_value(&mut vm, Fixed::V3, &[7.0; 16]);
    let q = fixed_value(&mut vm, Fixed::Q, &[9.0; 16]);
    let scales = vm.make_array(vt.clone(), vec![v.clone()]).unwrap();
    let rotations = vm.make_array(qt.clone(), vec![q.clone()]).unwrap();
    let translations = vm.make_array(vt.clone(), vec![v.clone()]).unwrap();
    let readonly = field(&vt, FIELD + 100);
    vm.statics.insert(readonly.clone(), v.clone());
    let wrong_array = vm
        .make_array(TypeHandle::builtin(8), vec![v.clone()])
        .unwrap();
    for bad_output in [
        Value::Null,
        Value::I32(17),
        address(wrong_array),
        Value::ByRef(ManagedByRef::Static(readonly.clone())),
    ] {
        let before = vm.heap.stats();
        assert!(rejected(vm.numeric_types_call(
            &e,
            &[m.clone(), address(scales), address(rotations), bad_output]
        )));
        assert_eq!(
            vm.array_elements(&Value::Object(scales)).unwrap(),
            vec![v.clone()]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(rotations)).unwrap(),
            vec![q.clone()]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(translations)).unwrap(),
            vec![v.clone()]
        );
        assert_eq!(vm.heap.stats(), before);
    }
    for allowance in [0, 1, 32] {
        vm.config.max_steps = Some(vm.steps + allowance);
        assert!(matches!(
            vm.numeric_types_call(
                &e,
                &[
                    m.clone(),
                    address(scales),
                    address(rotations),
                    address(translations)
                ]
            ),
            Some(Err(Trap::Error(Error::ResourceLimit(_))))
        ));
        assert_eq!(
            vm.array_elements(&Value::Object(scales)).unwrap(),
            vec![v.clone()]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(rotations)).unwrap(),
            vec![q.clone()]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(translations)).unwrap(),
            vec![v.clone()]
        );
    }
    assert_eq!(vm.read_byref(&ManagedByRef::Static(readonly)).unwrap(), v);
}

#[test]
fn simd_dev19_field_metadata_and_explicit_lane_endian_contract() {
    let mut vm = Runtime::new();
    let assembly = load(&mut vm);
    let ty = vm.builtin_type(Fixed::V3.name());
    assert_eq!(
        vm.numeric_simd_field(&ty, "Y", assembly, &TypeSig::R4, &[])
            .unwrap(),
        Some(field(&ty, FIELD + 1))
    );
    for sig in [
        TypeSig::R8,
        TypeSig::I4,
        TypeSig::ByRef(Box::new(TypeSig::R4)),
    ] {
        assert!(matches!(
            vm.numeric_simd_field(&ty, "Y", assembly, &sig, &[]),
            Err(Error::MissingField(_))
        ));
    }
    let plane = vm.builtin_type(Fixed::Plane.name());
    assert!(matches!(
        vm.numeric_simd_field(&plane, "Normal", assembly, &TypeSig::R4, &[]),
        Err(Error::MissingField(_))
    ));
    assert!(vm
        .numeric_simd_field(&ty, "Unknown", assembly, &TypeSig::R4, &[])
        .unwrap()
        .is_none());
    let words = [
        0x0807_0605_0403_0201,
        0x100f_0e0d_0c0b_0a09,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    for (token, bytes) in [(5, 1), (7, 2), (9, 4), (11, 8)] {
        let lane = packed::lane_type(&vm, &TypeHandle::builtin(token)).unwrap();
        for index in 0..16 / bytes {
            let mut expected = 0u64;
            for offset in 0..bytes {
                let byte = (index * bytes + offset + 1) as u64;
                let significance = if cfg!(target_endian = "little") {
                    offset
                } else {
                    bytes - 1 - offset
                };
                expected |= byte << (significance * 8);
            }
            assert_eq!(packed::get(&words, index, lane), expected);
        }
    }
    assert_eq!(
        packed::lane_type(&vm, &TypeHandle::builtin(24))
            .unwrap()
            .bytes,
        std::mem::size_of::<usize>()
    );
    assert_eq!(catalog::API.len(), 1483);
    assert_eq!(catalog::FIELDS.len(), 37);
    assert!(catalog::API
        .windows(2)
        .all(|rows| (rows[0].0, rows[0].1) <= (rows[1].0, rows[1].1)));
}
