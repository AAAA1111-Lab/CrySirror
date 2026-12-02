use super::*;

#[test]
fn system_icu_collation_is_linguistic_and_options_keep_width_and_kana_distinct() {
    assert!(icu::description().contains("system-icu"));
    let u = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    assert!(icu::compare("sv-SE", 0, &u("z"), &u("ä")).unwrap() < 0);
    assert!(icu::compare("de-DE", 0, &u("z"), &u("ä")).unwrap() > 0);
    assert_eq!(icu::compare("tr-TR", 1, &u("i"), &u("İ")).unwrap(), 0);
    assert_ne!(icu::compare("", 1, &u("a"), &u("ａ")).unwrap(), 0);
    assert_eq!(icu::compare("", 17, &u("a"), &u("Ａ")).unwrap(), 0);
    assert_ne!(icu::compare("ja-JP", 1, &u("あ"), &u("ア")).unwrap(), 0);
    assert_eq!(icu::compare("ja-JP", 9, &u("あ"), &u("ア")).unwrap(), 0);
}
#[test]
fn ordinal_case_preserves_lone_surrogates_and_dotless_i_and_long_s() {
    let mapped = icu::change_case(&[0x69, 0x131, 0x17f, 0xd800, 0x3c2], true, "", true).unwrap();
    assert_eq!(mapped, vec![0x49, 0x131, 0x17f, 0xd800, 0x3a3]);
}

#[test]
fn malformed_globalization_signatures_never_publish_caches_or_change_culture() {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/GlobalizationFixture.dll"
        ))
        .unwrap();
    let culture = vm.global_new_culture_for_test();
    let comparer = vm.global_comparer_factory(5).unwrap();
    let compare = vm.global_compare_info("en-US").unwrap();
    let text = Value::Object(vm.string("text").unwrap());
    let tokens = vm.assemblies[assembly]
        .member_refs
        .iter()
        .map(|m| m.token)
        .collect::<Vec<_>>();
    let mut checked = 0;
    for token in tokens {
        let Ok(CallTarget::External(good)) = vm.resolve_method(assembly, token, &[], &[]) else {
            continue;
        };
        let owner = vm.base_type_name(&good.owner).unwrap();
        if !matches!(
            owner.as_str(),
            CULTURE | COMPARE | STRING_COMPARER | "System.String"
        ) {
            continue;
        }
        if owner == "System.String"
            && !matches!(
                good.name.as_str(),
                "Compare"
                    | "CompareTo"
                    | "ToUpper"
                    | "ToLower"
                    | "ToUpperInvariant"
                    | "ToLowerInvariant"
            )
        {
            continue;
        }
        let mut args =
            vec![Value::Null; good.signature.params.len() + usize::from(good.signature.has_this)];
        if good.signature.has_this {
            args[0] = match owner.as_str() {
                CULTURE => culture.clone(),
                COMPARE => compare.clone(),
                STRING_COMPARER => comparer.clone(),
                _ => text.clone(),
            };
        }
        for variation in 0..9 {
            let mut bad = good.clone();
            match variation {
                0 => bad.signature.explicit_this = true,
                1 => bad.signature.calling_convention = 5,
                2 => bad.signature.sentinel = Some(0),
                3 => bad.signature.generic_arity = 1,
                4 => bad.method_args.push(TypeHandle::builtin(8)),
                5 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                6 => {
                    bad.signature.return_type = if good.signature.return_type == TypeSig::Void {
                        TypeSig::Object
                    } else {
                        TypeSig::Void
                    }
                }
                7 => {
                    if bad.signature.params.is_empty() {
                        bad.signature.params.push(TypeSig::I4);
                    } else {
                        bad.signature.params[0] =
                            TypeSig::Pinned(Box::new(bad.signature.params[0].clone()));
                    }
                }
                _ => bad.signature.has_this = !bad.signature.has_this,
            }
            let heap = vm.heap.stats();
            let statics = vm.statics.clone();
            let context = vm.execution_context.clone();
            let result = vm.globalization_call(&bad, &args);
            assert!(
                matches!(result, Some(Err(Trap::Error(Error::Unsupported(_))))),
                "{bad:?}: {result:?}"
            );
            assert_eq!(vm.heap.stats(), heap);
            assert_eq!(vm.statics, statics);
            assert_eq!(vm.execution_context, context);
            assert!(vm.transient_roots.is_empty());
            checked += 1;
        }
    }
    assert!(checked >= 300, "only {checked} malformed variants checked");
}

impl Runtime {
    fn global_new_culture_for_test(&mut self) -> Value {
        let name = Value::Object(self.string("en-US").unwrap());
        self.global_instance(
            CULTURE,
            &[
                (NAME, name),
                (READ_ONLY, Value::I32(0)),
                (USER_OVERRIDE, Value::I32(1)),
            ],
        )
        .unwrap()
    }
}

#[test]
fn ordinal_supplementary_order_is_scalar_and_unpaired_units_remain_distinct() {
    assert_eq!(
        icu::compare_ordinal_ignore_case(&[0xd801, 0xdc28], &[0xe000]).unwrap(),
        1
    );
    assert_eq!(
        icu::compare_ordinal_ignore_case(&[0xd801], &[0xd801, 0xdc00]).unwrap(),
        -1
    );
    assert_eq!(
        icu::compare_ordinal_ignore_case(&[0xd801, 0xdc28], &[0xd801, 0xdc00]).unwrap(),
        0
    );
}
