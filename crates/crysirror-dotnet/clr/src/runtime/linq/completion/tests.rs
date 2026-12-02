use super::*;

#[test]
fn malformed_completion_signatures_never_enumerate_or_allocate() {
    let mut vm = Runtime::new();
    let mut checked = 0;
    let mut named = std::collections::BTreeSet::new();
    for bytes in [
        include_bytes!("../../../../tests/fixtures/LinqCompletionFixture.dll").as_slice(),
        include_bytes!("../../../../tests/fixtures/LinqCompletionModernFixture.dll").as_slice(),
        include_bytes!("../../../../tests/fixtures/LinqCompletionDictionaryFixture.dll").as_slice(),
    ] {
        let assembly = vm.load_assembly(bytes).unwrap();
        let tokens: Vec<_> = vm.assemblies[assembly]
            .member_refs
            .iter()
            .map(|m| m.token)
            .chain(vm.assemblies[assembly].method_specs.iter().map(|m| m.token))
            .collect();
        for token in tokens {
            let Ok(CallTarget::External(good)) = vm.resolve_method(assembly, token, &[], &[])
            else {
                continue;
            };
            if vm.base_type_name(&good.owner).unwrap() != "System.Linq.Enumerable"
                || !matches!(
                    good.name.as_str(),
                    "Sum"
                        | "Average"
                        | "Min"
                        | "Max"
                        | "Order"
                        | "OrderDescending"
                        | "CountBy"
                        | "AggregateBy"
                        | "Index"
                        | "TryGetNonEnumeratedCount"
                        | "ToArray"
                        | "ToList"
                        | "ToDictionary"
                        | "Shuffle"
                        | "Reverse"
                )
            {
                continue;
            }
            // A naked generic MemberRef is an open definition, not an
            // invocable closed overload. The MethodSpec rows below supply
            // its actual type arguments and are the positive baseline.
            if good.signature.generic_arity as usize != good.method_args.len() {
                continue;
            }
            let args = vec![Value::Null; good.signature.params.len()];
            let result = vm.linq_completion_enumerable(&good, &args).unwrap();
            assert!(
                matches!(&result, Err(Trap::Error(Error::Managed { type_name, .. })) if type_name == "System.ArgumentNullException"),
                "{good:?}: {result:?}"
            );
            named.insert(good.name.clone());
            for variation in 0..12 {
                let mut bad = good.clone();
                match variation {
                    0 => bad.signature.return_type = TypeSig::Void,
                    1 => bad.signature.has_this = true,
                    2 => bad.signature.explicit_this = true,
                    3 => bad.signature.calling_convention = 5,
                    4 => bad.signature.sentinel = Some(0),
                    5 => bad.signature.generic_arity += 1,
                    6 => bad.method_args.push(TypeHandle::builtin(8)),
                    7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                    8 => bad.signature.params[0] = TypeSig::I4,
                    9 => {
                        bad.signature.params.pop();
                    }
                    10 => {
                        let TypeSig::GenericInst { is_value_type, .. } =
                            &mut bad.signature.params[0]
                        else {
                            continue;
                        };
                        *is_value_type = true;
                    }
                    11 => {
                        bad.signature.params[0] =
                            TypeSig::Pinned(Box::new(bad.signature.params[0].clone()))
                    }
                    _ => unreachable!(),
                }
                let stats = vm.heap.stats();
                assert!(
                    matches!(
                        vm.linq_completion_enumerable(&bad, &args),
                        Some(Err(Trap::Error(Error::Unsupported(_))))
                    ),
                    "{bad:?}"
                );
                assert_eq!(vm.heap.stats(), stats);
                assert!(vm.transient_roots.is_empty());
                checked += 1;
            }
        }
    }
    assert_eq!(named.len(), 15, "{named:?}");
    assert!(checked >= 1000, "{checked}");
}
