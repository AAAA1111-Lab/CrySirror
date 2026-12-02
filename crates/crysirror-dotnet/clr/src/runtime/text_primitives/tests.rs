use super::*;
include!("../../../tests/fixtures/text_primitives_unicode_sweeps.rs");

#[test]
fn all_unicode_15_categories_numeric_values_and_bmp_digits_match_coreclr_sweeps() {
    let fold = |hash: i32, value: i32| hash.wrapping_mul(31).wrapping_add(value);
    let mut categories = 17;
    let mut numeric = 17;
    let mut digits = 17;
    for point in 0..=0x10ffff {
        categories = fold(categories, i32::from(unicode_data::category(point)));
        let value = if valid(point) {
            unicode_data::numeric(point)
        } else {
            -1.0
        };
        let bits = value.to_bits();
        numeric = fold(numeric, (bits as u32 ^ (bits >> 32) as u32) as i32);
        if point <= 0xffff {
            digits = fold(digits, unicode_data::digit(point, true));
            digits = fold(digits, unicode_data::digit(point, false));
        }
    }
    assert_eq!(categories, UNICODECATEGORYSWEEP);
    assert_eq!(numeric, UNICODENUMERICSWEEP);
    assert_eq!(digits, UNICODEDIGITSWEEP);
}

#[test]
fn utf_decoders_consume_maximal_subparts_without_repairing_the_source() {
    assert_eq!(
        encoding::decode_utf8(&[0xf0, 0x90, 0x80, 0x80]),
        (0, 0x10000, 4)
    );
    assert_eq!(encoding::decode_utf8(&[0xf0, 0x90, 0x80]), (2, 0xfffd, 3));
    assert_eq!(encoding::decode_utf8(&[0xf0, 0x90, 0x20]), (3, 0xfffd, 2));
    assert_eq!(encoding::decode_utf8(&[0xed, 0xa0, 0x80]), (3, 0xfffd, 1));
    assert_eq!(
        encoding::decode_last_utf8(&[0xf0, 0x90, 0x80]),
        (2, 0xfffd, 3)
    );
    assert_eq!(
        encoding::decode_last_utf8(&[0xf0, 0x90, 0x80, 0x80, 0x80]),
        (3, 0xfffd, 1)
    );
    assert_eq!(encoding::decode_utf16(&[0xd800], false), (2, 0xfffd, 1));
    assert_eq!(encoding::decode_utf16(&[0xdc00], false), (3, 0xfffd, 1));
    assert_eq!(
        encoding::decode_utf16(&[0xd800, 0xdc00], true),
        (0, 0x10000, 2)
    );
}

#[test]
fn unicode_categories_keep_surrogates_unassigned_and_numeric_fractions_distinct() {
    assert_eq!(unicode_data::category(0xd800), 16);
    assert_eq!(unicode_data::category(0x10ffff), 29);
    assert_eq!(unicode_data::category(0x1e4d0), 4);
    assert_eq!(unicode_data::numeric(0x4e00), -1.0);
    assert_eq!(unicode_data::numeric(0x2159), 1.0 / 6.0);
    assert_eq!(unicode_data::digit(0xb2, false), 2);
    assert_eq!(unicode_data::digit(0xb2, true), -1);
    assert!(!whitespace(0x180e));
    assert!(whitespace(0x85));
}

#[test]
fn default_rune_is_valid_and_default_enumerator_retains_no_guest_reference() {
    let mut runtime = Runtime::new();
    let rune = runtime.builtin_type(RUNE);
    let value = runtime
        .text_primitives_default_value(&rune)
        .unwrap()
        .unwrap();
    let Value::Struct(record) = value else {
        panic!("Rune is not a struct")
    };
    assert_eq!(record.fields[&field(&rune, SCALAR)], Value::I32(0));
    let enumerator = runtime.builtin_type(ENUMERATOR);
    let value = runtime
        .text_primitives_default_value(&enumerator)
        .unwrap()
        .unwrap();
    let Value::Struct(record) = value else {
        panic!("enumerator is not a struct")
    };
    assert_eq!(record.fields[&field(&enumerator, TEXT)], Value::Null);
}

#[test]
fn malformed_rune_out_signatures_do_not_modify_output_or_allocate_exceptions() {
    let mut runtime = Runtime::new();
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/TextPrimitivesFixture.dll"
        ))
        .unwrap();
    let tokens = runtime
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .filter(|m| m.name == "TryCreate")
        .map(|m| m.token)
        .collect::<Vec<_>>();
    let method = tokens
        .into_iter()
        .find_map(|token| {
            let CallTarget::External(e) = runtime.resolve_method(assembly, token, &[], &[]).ok()?
            else {
                return None;
            };
            (runtime.base_type_name(&e.owner).ok().as_deref() == Some(RUNE)
                && e.signature.params.len() == 2
                && e.signature.params[0] == TypeSig::I4)
                .then_some(e)
        })
        .unwrap();
    let rune = runtime.builtin_type(RUNE);
    let initial = runtime.rune_value(7);
    let object = runtime
        .heap
        .allocate(ObjectData::Boxed {
            ty: rune.clone(),
            value: initial,
        })
        .unwrap();
    let _root = runtime.heap.root(object).unwrap();
    let arguments = [Value::I32(-1), Value::ByRef(ManagedByRef::Boxed(object))];
    let original = runtime.heap.get(object).unwrap().clone();
    let before = runtime.heap.stats();
    for variant in 0..10 {
        let mut bad = method.clone();
        match variant {
            0 => bad.signature.return_type = TypeSig::Void,
            1 => bad.signature.params[0] = TypeSig::I8,
            2 => bad.signature.has_this = true,
            3 => bad.signature.explicit_this = true,
            4 => bad.signature.calling_convention = 5,
            5 => bad.signature.generic_arity = 1,
            6 => bad.signature.sentinel = Some(0),
            7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
            8 => bad.method_args.push(TypeHandle::builtin(8)),
            _ => {
                let TypeSig::ByRef(inner) = &bad.signature.params[1] else {
                    panic!("fixture out signature")
                };
                let TypeSig::ValueType(token) = **inner else {
                    panic!("fixture Rune signature")
                };
                bad.signature.params[1] = TypeSig::ByRef(Box::new(TypeSig::Class(token)));
            }
        }
        let result = runtime.text_primitives_call(&bad, &arguments).unwrap();
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "{result:?}"
        );
        assert_eq!(runtime.heap.get(object).unwrap(), &original);
        assert_eq!(runtime.heap.stats(), before);
        assert!(runtime.transient_roots.is_empty());
    }
    assert_eq!(
        runtime
            .text_primitives_call(&method, &arguments)
            .unwrap()
            .unwrap(),
        Some(Value::I32(0))
    );
    let expected = runtime.rune_value(0);
    assert_eq!(
        runtime.heap.get(object).unwrap(),
        &ObjectData::Boxed {
            ty: rune,
            value: expected
        }
    );
}
