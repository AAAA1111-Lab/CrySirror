use super::*;

#[test]
fn malformed_reflection_entry_points_do_not_allocate_or_publish_singletons() {
    let mut runtime = Runtime::new();
    let owner = runtime.builtin_type("System.Type");
    let binder = runtime.builtin_type("System.Reflection.Binder");
    let baseline = runtime.heap.stats();
    for variant in 0..6 {
        let mut e = ExternalMethod {
            owner: owner.clone(),
            name: "get_DefaultBinder".into(),
            assembly: usize::MAX,
            method_token: None,
            method_args: vec![binder.clone()],
            signature: MethodSig {
                has_this: false,
                explicit_this: false,
                generic_arity: 0,
                calling_convention: 0,
                sentinel: None,
                params: vec![],
                return_type: TypeSig::MVar(0),
            },
        };
        match variant {
            0 => e.signature.explicit_this = true,
            1 => e.signature.has_this = true,
            2 => e.signature.calling_convention = 5,
            3 => e.signature.sentinel = Some(0),
            4 => e.signature.generic_arity = 1,
            _ => e.owner.generic_args.push(TypeHandle::builtin(8)),
        }
        let result = runtime.reflection_completion_call(&e, &[]).unwrap();
        assert!(matches!(result, Err(Trap::Error(Error::Unsupported(_)))));
        assert_eq!(runtime.heap.stats(), baseline);
        assert!(runtime.transient_roots.is_empty());
    }
}

#[test]
fn missing_and_dbnull_are_distinct_canonical_traced_singletons() {
    let mut runtime = Runtime::new();
    let missing = runtime.reflection_sentinel(MISSING).unwrap();
    let dbnull = runtime.reflection_sentinel(DBNULL).unwrap();
    assert_ne!(missing, dbnull);
    assert_eq!(runtime.reflection_sentinel(MISSING).unwrap(), missing);
    assert_eq!(runtime.reflection_sentinel(DBNULL).unwrap(), dbnull);
    assert!(runtime.reflection_is_sentinel(&missing, MISSING).unwrap());
    assert!(!runtime.reflection_is_sentinel(&missing, DBNULL).unwrap());
    assert!(runtime.statics.values().any(|value| value == &missing));
    assert!(runtime.statics.values().any(|value| value == &dbnull));
}

#[test]
fn reflection_discovery_real_memberrefs_reject_forged_shapes_before_receiver_access() {
    let mut runtime = Runtime::new();
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/ReflectionDiscoveryFixture.dll"
        ))
        .unwrap();
    let tokens: Vec<_> = runtime
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .map(|row| row.token)
        .collect();
    let mut checked = 0;
    for token in tokens {
        let Ok(CallTarget::External(good)) = runtime.resolve_method(assembly, token, &[], &[])
        else {
            continue;
        };
        let name = runtime.base_type_name(&good.owner).unwrap();
        if !((name == "System.Type"
            && matches!(good.name.as_str(), "GetConstructor" | "GetConstructors"))
            || (name == "System.Reflection.EventInfo"
                && matches!(good.name.as_str(), "AddEventHandler" | "RemoveEventHandler"))
            || (name == "System.Reflection.ParameterModifier"
                && matches!(good.name.as_str(), ".ctor" | "get_Item" | "set_Item")))
        {
            continue;
        }
        let args = vec![Value::Null; good.signature.params.len() + 1];
        for variant in 0..9 {
            let mut bad = good.clone();
            match variant {
                0 => bad.signature.explicit_this = true,
                1 => bad.signature.has_this = false,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.sentinel = Some(0),
                4 => bad.signature.generic_arity = 1,
                5 => bad.method_args.push(TypeHandle::builtin(8)),
                6 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                7 => {
                    bad.signature.return_type = if bad.signature.return_type == TypeSig::Void {
                        TypeSig::Object
                    } else {
                        TypeSig::Void
                    }
                }
                _ => {
                    if bad.signature.params.is_empty() {
                        bad.signature.params.push(TypeSig::I4);
                    } else {
                        bad.signature.params[0] =
                            TypeSig::Pinned(Box::new(bad.signature.params[0].clone()));
                    }
                }
            }
            let before = runtime.heap.stats();
            let statics = runtime.statics.clone();
            let result = runtime.reflection_completion_call(&bad, &args);
            assert!(
                matches!(result, Some(Err(Trap::Error(Error::Unsupported(_))))),
                "{bad:?}: {result:?}"
            );
            assert_eq!(before, runtime.heap.stats());
            assert_eq!(statics, runtime.statics);
            assert!(runtime.transient_roots.is_empty());
            checked += 1;
        }
    }
    assert!(
        checked >= 90,
        "only {checked} malformed real member references checked"
    );
}

#[test]
fn reflection_static_field_memberrefs_validate_before_any_singleton_allocation() {
    fn wrong_marker(sig: &TypeSig) -> Option<TypeSig> {
        match sig {
            TypeSig::Class(token) => Some(TypeSig::ValueType(*token)),
            TypeSig::SzArray(element) => {
                wrong_marker(element).map(|wrong| TypeSig::SzArray(Box::new(wrong)))
            }
            _ => None,
        }
    }
    let images: [&[u8]; 2] = [
        include_bytes!("../../../tests/fixtures/ReflectionCompletionFixture.dll"),
        include_bytes!("../../../tests/fixtures/ReflectionDiscoveryFixture.dll"),
    ];
    let mut checked = 0;
    for image in images {
        let mut probe = Runtime::new();
        let assembly = probe.load_assembly(image).unwrap();
        let references = probe.assembly(assembly).unwrap().member_refs.clone();
        for reference in references {
            let MemberRefSig::Field(signature) = &reference.signature else {
                continue;
            };
            if !matches!(reference.name.as_str(), "Value" | "Missing" | "EmptyTypes") {
                continue;
            }
            // Unrelated fields on open generic parents require a calling
            // context and are outside these four builtin static declarations.
            let Ok(owner) = probe.resolve_type(assembly, reference.parent, &[], &[]) else {
                continue;
            };
            if probe
                .reflection_completion_field_type(&owner, &reference.name)
                .unwrap()
                .is_none()
            {
                continue;
            }
            let mut signatures = vec![
                (Some(TypeSig::I4), false),
                (Some(TypeSig::I8), false),
                (None, true),
            ];
            if let Some(marker) = wrong_marker(signature) {
                signatures.push((Some(marker), false));
            }
            for (signature, wrong_name) in signatures {
                let mut runtime = Runtime::new();
                let assembly = runtime.load_assembly(image).unwrap();
                let row = &mut Arc::make_mut(&mut runtime.assemblies[assembly]).member_refs
                    [(reference.token as usize & 0xff_ffff) - 1];
                if wrong_name {
                    row.name.push_str("_does_not_exist");
                }
                if let Some(signature) = signature {
                    row.signature = MemberRefSig::Field(signature);
                }
                let before = runtime.heap.stats();
                let statics = runtime.statics.clone();
                let mut limits = runtime.resource_limits();
                limits.heap.max_live_objects = Some(before.live_objects);
                runtime.set_resource_limits(limits).unwrap();
                let result = runtime.resolve_field(assembly, reference.token, &[], &[]);
                if wrong_name {
                    assert!(matches!(result, Err(Error::Unsupported(_))), "{result:?}");
                } else {
                    assert!(matches!(result, Err(Error::MissingField(_))), "{result:?}");
                }
                assert_eq!(runtime.heap.stats(), before);
                assert_eq!(runtime.statics, statics);
                assert!(runtime.transient_roots.is_empty());
                checked += 1;
            }
        }
    }
    assert!(
        checked >= 15,
        "only {checked} real static field mutations checked"
    );
}

#[test]
fn reflection_static_singleton_aliases_survive_collection_and_share_array_empty() {
    let mut runtime = Runtime::new();
    let missing_type = runtime.builtin_type(MISSING);
    let dbnull_type = runtime.builtin_type(DBNULL);
    let type_type = runtime.builtin_type("System.Type");
    let before = runtime.heap.stats();
    for (owner, name) in [
        (&missing_type, "Value"),
        (&dbnull_type, "Value"),
        (&type_type, "Missing"),
        (&type_type, "EmptyTypes"),
    ] {
        assert!(runtime
            .reflection_completion_field_type(owner, name)
            .unwrap()
            .is_some());
    }
    assert_eq!(runtime.heap.stats(), before);
    let missing = runtime
        .reflection_completion_field(&missing_type, "Value")
        .unwrap()
        .unwrap()
        .0;
    let alias = runtime
        .reflection_completion_field(&type_type, "Missing")
        .unwrap()
        .unwrap()
        .0;
    let dbnull = runtime
        .reflection_completion_field(&dbnull_type, "Value")
        .unwrap()
        .unwrap()
        .0;
    let empty = runtime
        .reflection_completion_field(&type_type, "EmptyTypes")
        .unwrap()
        .unwrap()
        .0;
    assert_eq!(runtime.statics[&missing], runtime.statics[&alias]);
    assert_ne!(runtime.statics[&missing], runtime.statics[&dbnull]);
    let canonical = runtime.arr_empty(&type_type).unwrap();
    assert_eq!(runtime.statics[&empty], canonical);
    runtime.collect_garbage().unwrap();
    for key in [&missing, &alias, &dbnull, &empty] {
        assert!(runtime
            .heap
            .get(runtime.statics[key].as_object().unwrap())
            .is_ok());
    }
    let allocations = runtime.heap.stats().allocated_objects;
    for (owner, name) in [
        (&missing_type, "Value"),
        (&dbnull_type, "Value"),
        (&type_type, "Missing"),
        (&type_type, "EmptyTypes"),
    ] {
        runtime
            .reflection_completion_field(owner, name)
            .unwrap()
            .unwrap();
    }
    assert_eq!(runtime.heap.stats().allocated_objects, allocations);
}
