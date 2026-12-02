use super::*;
#[test]
fn numeric_types_binary16_all_finite_values_round_trip() {
    for bits in 0..=u16::MAX {
        if bits & 0x7c00 != 0x7c00 {
            assert_eq!(half::from_single(half::to_single(bits)), bits);
            assert_eq!(half::from_double(f64::from(half::to_single(bits))), bits);
        }
    }
}
#[test]
fn binary16_all_encodings_match_independent_coreclr_8_words_and_text() {
    let oracle = include_str!("../../../validation/dev18/numeric-types-reference/HalfTable.tsv");
    let formats = ["", "G3", "G5", "F2", "E2"];
    let mut mismatches = Vec::new();
    let mut rows = 0;
    for line in oracle.lines() {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 10);
        let bits: u16 = row[0].parse().unwrap();
        let number = Number {
            kind: Kind::Half,
            bits: u128::from(bits),
        };
        assert_eq!(
            half::to_single(bits).to_bits().to_string(),
            row[1],
            "Single bits {bits}"
        );
        assert_eq!(
            half::to_double(bits).to_bits().to_string(),
            row[2],
            "Double bits {bits}"
        );
        assert_eq!(number.hash().to_string(), row[3], "hash bits {bits}");
        for (format, expected) in formats.iter().zip(&row[4..9]) {
            let actual = text::format(number, format).unwrap();
            if actual != *expected && mismatches.len() < 30 {
                mismatches.push(format!("{bits} {format}: {actual:?} != {expected:?}"));
            }
        }
        assert_eq!(
            text::parse(Kind::Half, row[4], 167)
                .unwrap()
                .bits
                .to_string(),
            row[9],
            "parse bits {bits}"
        );
        rows += 1;
    }
    assert_eq!(rows, 65536);
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

fn fixture_method(
    vm: &mut Runtime,
    owner: &str,
    name: &str,
    parameters: &[&str],
) -> ExternalMethod {
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/NumericTypesDev18Fixture.dll"
        ))
        .unwrap();
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .filter(|m| m.name == name)
        .map(|m| m.token)
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(method)) = vm.resolve_method(assembly, token, &[], &[]) else {
            continue;
        };
        if vm.base_type_name(&method.owner).unwrap() == owner
            && vm
                .external_key(&method)
                .is_ok_and(|key| key.parameter_types == parameters)
        {
            return method;
        }
    }
    panic!("missing independent fixture method {owner}::{name}");
}
fn span(vm: &mut Runtime, array: Value, element: u32, writable: bool) -> Value {
    let mut ty = vm.builtin_type(if writable {
        "System.Span`1"
    } else {
        "System.ReadOnlySpan`1"
    });
    ty.generic_args = vec![TypeHandle::builtin(element)];
    vm.span_from_array(&ty, array, 0, None).unwrap()
}
#[test]
fn platform_numeric_types_signatures_validate_before_effects() {
    let mut vm = Runtime::new();
    let method = fixture_method(
        &mut vm,
        "System.Int128",
        "TryFormat",
        &[
            "System.Span`1[System.Char]",
            "System.Int32&",
            "System.ReadOnlySpan`1[System.Char]",
            "System.IFormatProvider",
        ],
    );
    let chars = vm
        .make_array(TypeHandle::builtin(3), vec![Value::I32(35); 16])
        .unwrap();
    let counts = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(73)])
        .unwrap();
    let destination = span(&mut vm, Value::Object(chars), 3, true);
    let empty = span(&mut vm, Value::Null, 3, false);
    let n = value(
        &mut vm,
        Number {
            kind: Kind::Signed,
            bits: 123,
        },
    );
    let out = Value::ByRef(ManagedByRef::ArrayElement {
        array: counts,
        index: 0,
    });
    let args = [n, destination, out, empty, Value::Null];
    let heap = vm.heap.stats();
    for variant in 0..14 {
        let mut bad = method.clone();
        match variant {
            0 => bad.signature.has_this = false,
            1 => bad.signature.explicit_this = true,
            2 => bad.signature.calling_convention = 5,
            3 => bad.signature.sentinel = Some(0),
            4 => bad.signature.generic_arity = 1,
            5 => bad.method_args.push(TypeHandle::builtin(8)),
            6 => bad.signature.return_type = TypeSig::I4,
            7 => bad.signature.params[1] = TypeSig::I4,
            8 => bad.signature.params.push(TypeSig::I4),
            9 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
            10 => {
                if let TypeSig::GenericInst { is_value_type, .. } = &mut bad.signature.params[0] {
                    *is_value_type = false;
                }
            }
            11 => {
                if let TypeSig::GenericInst { args, .. } = &mut bad.signature.params[0] {
                    args[0] = TypeSig::I4;
                }
            }
            12 => bad.signature.params[2] = TypeSig::String,
            _ => bad.signature.params[3] = TypeSig::Object,
        }
        assert!(
            matches!(
                vm.numeric_types_call(&bad, &args),
                Some(Err(Trap::Error(Error::Unsupported(_))))
            ),
            "signature variant {variant}"
        );
        assert_eq!(
            vm.array_elements(&Value::Object(chars)).unwrap(),
            vec![Value::I32(35); 16]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(counts)).unwrap(),
            vec![Value::I32(73)]
        );
        assert_eq!(vm.heap.stats(), heap);
        assert!(vm.transient_roots.is_empty());
    }
    // A metadata type with the same full name remains a foreign identity.
    // Reuse an existing fixture TypeDef rather than changing the oracle DLL.
    let metadata = Arc::make_mut(&mut vm.assemblies[method.assembly]);
    let fake = metadata
        .types
        .iter_mut()
        .find(|ty| ty.name == "Cases")
        .unwrap();
    fake.namespace = "System".into();
    fake.name = "Int128".into();
    let forged = TypeHandle::new(method.assembly, fake.token);
    let mut owner = vm.builtin_type("System.IEquatable`1");
    owner.generic_args = vec![forged];
    let foreign = ExternalMethod {
        owner,
        name: "Equals".into(),
        assembly: method.assembly,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params: vec![TypeSig::Var(0)],
            return_type: TypeSig::Bool,
            calling_convention: 0,
            sentinel: None,
        },
    };
    assert!(matches!(
        vm.numeric_types_call(&foreign, &[args[0].clone(), args[0].clone()]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
    assert_eq!(
        vm.numeric_types_call(&method, &args).unwrap().unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(
        vm.array_elements(&Value::Object(counts)).unwrap(),
        vec![Value::I32(3)]
    );
}
#[test]
fn platform_numeric_types_bad_output_and_budget_leave_buffers_unchanged() {
    let mut vm = Runtime::new();
    let method = fixture_method(
        &mut vm,
        "System.Half",
        "TryFormat",
        &[
            "System.Span`1[System.Char]",
            "System.Int32&",
            "System.ReadOnlySpan`1[System.Char]",
            "System.IFormatProvider",
        ],
    );
    let chars = vm
        .make_array(TypeHandle::builtin(3), vec![Value::I32(35); 16])
        .unwrap();
    let counts = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(73)])
        .unwrap();
    let wrong = vm
        .make_array(TypeHandle::builtin(10), vec![Value::I64(73)])
        .unwrap();
    let destination = span(&mut vm, Value::Object(chars), 3, true);
    let empty = span(&mut vm, Value::Null, 3, false);
    let n = value(
        &mut vm,
        Number {
            kind: Kind::Half,
            bits: 0x3e00,
        },
    );
    let string = vm.string("x").unwrap();
    let readonly = field(&TypeHandle::builtin(8), 0xfa61_7000);
    vm.statics.insert(readonly.clone(), Value::I32(73));
    let nested_root = field(&TypeHandle::builtin(8), 0xfa61_7001);
    let nested_field = field(&TypeHandle::builtin(8), 0xfa61_7002);
    let mut record = StructValue::new(TypeHandle::builtin(8));
    record.fields.insert(nested_field.clone(), Value::I32(73));
    vm.statics
        .insert(nested_root.clone(), Value::Struct(Box::new(record)));
    let outputs = [
        Value::Null,
        Value::I32(1),
        Value::ByRef(ManagedByRef::StringElement { string, index: 0 }),
        Value::ByRef(ManagedByRef::Static(readonly.clone())),
        Value::ByRef(ManagedByRef::ArrayElement {
            array: wrong,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::ArrayElement {
            array: counts,
            index: 1,
        }),
        Value::ByRef(ManagedByRef::Local {
            frame: u64::MAX,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::StructField {
            parent: Box::new(ManagedByRef::Static(nested_root)),
            field: nested_field,
        }),
    ];
    for output in outputs {
        let before = vm.heap.stats();
        let result = vm
            .numeric_types_call(
                &method,
                &[
                    n.clone(),
                    destination.clone(),
                    output,
                    empty.clone(),
                    Value::Null,
                ],
            )
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::InvalidProgram(_)))),
            "{result:?}"
        );
        assert_eq!(
            vm.array_elements(&Value::Object(chars)).unwrap(),
            vec![Value::I32(35); 16]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(counts)).unwrap(),
            vec![Value::I32(73)]
        );
        assert_eq!(vm.heap.stats(), before);
    }
    for allowance in [0, 1, 2] {
        vm.config.max_steps = Some(vm.steps + allowance);
        let result = vm
            .numeric_types_call(
                &method,
                &[
                    n.clone(),
                    destination.clone(),
                    Value::ByRef(ManagedByRef::ArrayElement {
                        array: counts,
                        index: 0,
                    }),
                    empty.clone(),
                    Value::Null,
                ],
            )
            .unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
            "{allowance}: {result:?}"
        );
        assert_eq!(
            vm.array_elements(&Value::Object(chars)).unwrap(),
            vec![Value::I32(35); 16]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(counts)).unwrap(),
            vec![Value::I32(73)]
        );
    }
    assert_eq!(
        vm.read_byref(&ManagedByRef::Static(readonly)).unwrap(),
        Value::I32(73)
    );
    assert_eq!(vm.get_string(string).unwrap(), "x");
    assert!(vm.transient_roots.is_empty());
}
#[test]
fn platform_numeric_types_payload_schema_rejects_noncanonical_words_and_boxes() {
    let mut vm = Runtime::new();
    for kind in [Kind::Signed, Kind::Unsigned, Kind::Half] {
        let good = value(&mut vm, Number { kind, bits: 1 });
        let Value::Struct(structure) = good else {
            unreachable!()
        };
        let ty = structure.ty.clone();
        for variant in 0..5 {
            let mut malformed = structure.clone();
            match variant {
                0 => {
                    malformed.fields.remove(&field(&ty, LOW));
                }
                1 => {
                    malformed.fields.insert(field(&ty, LOW), Value::Null);
                }
                2 => {
                    malformed
                        .fields
                        .insert(field(&ty, 0xfa61_9999), Value::I32(0));
                }
                3 => {
                    malformed.fields.insert(
                        field(&ty, LOW),
                        if kind == Kind::Half {
                            Value::I32(65536)
                        } else {
                            Value::I32(1)
                        },
                    );
                }
                _ => {
                    malformed.fields.insert(
                        field(&ty, LOW),
                        if kind == Kind::Half {
                            Value::I32(-1)
                        } else {
                            Value::F64(1.0)
                        },
                    );
                }
            }
            assert!(matches!(
                read(&vm, &Value::Struct(malformed)),
                Err(Error::InvalidProgram(_))
            ));
        }
        let bad = vm
            .heap
            .allocate(ObjectData::Boxed {
                ty: ty.clone(),
                value: Value::I32(1),
            })
            .unwrap();
        assert!(matches!(
            read(&vm, &Value::Object(bad)),
            Err(Error::InvalidProgram(_))
        ));
        let other = vm.builtin_type(if kind == Kind::Half {
            "System.Int128"
        } else {
            "System.Half"
        });
        let bad = vm
            .heap
            .allocate(ObjectData::Boxed {
                ty,
                value: Value::Struct(Box::new(StructValue::new(other))),
            })
            .unwrap();
        assert!(matches!(
            read(&vm, &Value::Object(bad)),
            Err(Error::InvalidProgram(_))
        ));
    }
}
#[test]
fn numeric_types_api_index_matches_exact_independent_inventory_order() {
    assert_eq!(catalog::API.len(), 876);
    assert!(catalog::API
        .windows(2)
        .all(|r| (r[0].0, r[0].1) <= (r[1].0, r[1].1)));
}
