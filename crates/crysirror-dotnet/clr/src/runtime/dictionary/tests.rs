use super::*;

fn method(ty: &TypeHandle, name: &str, params: Vec<TypeSig>, result: TypeSig) -> ExternalMethod {
    ExternalMethod {
        owner: ty.clone(),
        name: name.into(),
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params,
            return_type: result,
            calling_convention: 0,
            sentinel: None,
        },
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
    }
}
fn internal_method(ty: &TypeHandle, name: &str, result: TypeHandle) -> ExternalMethod {
    let mut call = method(ty, name, vec![], TypeSig::MVar(0));
    call.method_args.push(result);
    call
}
fn dictionary(vm: &mut Runtime) -> (TypeHandle, Value, RootedObject) {
    let ty = vm.dict_type(DICT, &[TypeHandle::builtin(8), TypeHandle::builtin(8)]);
    let value = vm.dictionary_new(&ty, 3, Value::Null).unwrap();
    let root = vm.heap.root(value.as_object().unwrap()).unwrap();
    (ty, value, root)
}

#[test]
fn dictionary_async_interface_bridge_covers_views_without_accepting_guest_mvars() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..Default::default()
        });
        let assembly = vm
            .load_assembly(include_bytes!("../../../tests/fixtures/AsyncExtended.dll"))
            .unwrap();
        assert_eq!(assembly, 0);
        let (ty, value, _dictionary) = dictionary(&mut vm);
        let object = value.as_object().unwrap();
        vm.dictionary_add(object, Value::I32(1), Value::I32(7))
            .unwrap();
        vm.dictionary_add(object, Value::I32(2), Value::I32(8))
            .unwrap();
        let pair = vm.dict_type(PAIR, &ty.generic_args);
        let expected = vec![
            vm.ordered_pair(&pair, Value::I32(1), Value::I32(7)),
            vm.ordered_pair(&pair, Value::I32(2), Value::I32(8)),
        ];
        let mut collections = vec![(value.clone(), pair, expected)];
        let mut view_roots = Vec::new();
        for (property, name, expected) in [
            ("get_Keys", KEYS_NAME, vec![Value::I32(1), Value::I32(2)]),
            (
                "get_Values",
                VALUES_NAME,
                vec![Value::I32(7), Value::I32(8)],
            ),
        ] {
            let view = vm.dict_type(name, &ty.generic_args);
            let result = vm
                .dictionary_runtime_call(
                    &internal_method(&ty, property, view),
                    std::slice::from_ref(&value),
                )
                .unwrap()
                .unwrap()
                .unwrap();
            view_roots.push(vm.heap.root(result.as_object().unwrap()).unwrap());
            collections.push((result, TypeHandle::builtin(8), expected));
        }
        let untyped = vm.builtin_type("System.Collections.IEnumerator");
        let disposable = vm.builtin_type("System.IDisposable");
        let next = internal_method(&untyped, "MoveNext", TypeHandle::builtin(2));
        let dispose = internal_method(&disposable, "Dispose", TypeHandle::builtin(1));
        for (collection, element, expected) in collections {
            let enumerable = vm.dict_type(
                "System.Collections.Generic.IEnumerable`1",
                std::slice::from_ref(&element),
            );
            let enumerator = vm.dict_type(
                "System.Collections.Generic.IEnumerator`1",
                std::slice::from_ref(&element),
            );
            let get = internal_method(&enumerable, "GetEnumerator", enumerator.clone());
            for variant in 0..4 {
                let mut bad = get.clone();
                match variant {
                    0 => bad.assembly = assembly,
                    1 => bad.method_token = Some(0x0a00_0001),
                    2 => bad.method_args[0] = TypeHandle::builtin(28),
                    3 => bad.signature.generic_arity = 1,
                    _ => unreachable!(),
                }
                let state = vm.heap.get(object).unwrap().clone();
                let stats = vm.heap.stats();
                assert!(
                    matches!(
                        vm.dictionary_runtime_call(&bad, std::slice::from_ref(&collection)),
                        Some(Err(Trap::Error(Error::Unsupported(_))))
                    ),
                    "{bad:?}"
                );
                assert_eq!(vm.heap.stats(), stats);
                assert_eq!(vm.heap.get(object).unwrap(), &state);
                assert!(vm.transient_roots.is_empty());
            }
            let iterator = vm
                .dictionary_runtime_call(&get, std::slice::from_ref(&collection))
                .unwrap()
                .unwrap()
                .unwrap();
            let _iterator = vm.heap.root(iterator.as_object().unwrap()).unwrap();
            let current = internal_method(&enumerator, "get_Current", element);
            for expected in expected {
                vm.collect_garbage().unwrap();
                assert_eq!(
                    vm.dictionary_runtime_call(&next, std::slice::from_ref(&iterator))
                        .unwrap()
                        .unwrap(),
                    Some(Value::I32(1))
                );
                assert_eq!(
                    vm.dictionary_runtime_call(&current, std::slice::from_ref(&iterator))
                        .unwrap()
                        .unwrap(),
                    Some(expected)
                );
            }
            assert_eq!(
                vm.dictionary_runtime_call(&next, std::slice::from_ref(&iterator))
                    .unwrap()
                    .unwrap(),
                Some(Value::I32(0))
            );
            assert_eq!(
                vm.dictionary_runtime_call(&dispose, std::slice::from_ref(&iterator))
                    .unwrap()
                    .unwrap(),
                None
            );
            assert!(vm.transient_roots.is_empty());
        }
    }
}

#[test]
fn dictionary_argument_does_not_intercept_static_linq_routes() {
    let mut vm = Runtime::new();
    let (_, value, _root) = dictionary(&mut vm);
    let owner = vm.builtin_type("System.Linq.Enumerable");
    let mut call = method(&owner, "Count", vec![TypeSig::Object], TypeSig::I4);
    call.signature.has_this = false;
    assert!(vm.dictionary_runtime_call(&call, &[value]).is_none());
}
#[test]
fn dictionary_wrong_signatures_leave_contents_version_and_heap_unchanged() {
    let mut vm = Runtime::new();
    let (ty, value, _root) = dictionary(&mut vm);
    let object = value.as_object().unwrap();
    vm.dictionary_add(object, Value::I32(1), Value::I32(7))
        .unwrap();
    let good = method(
        &ty,
        "Add",
        vec![TypeSig::Var(0), TypeSig::Var(1)],
        TypeSig::Void,
    );
    for variant in 0..11 {
        let mut bad = good.clone();
        match variant {
            0 => bad.signature.has_this = false,
            1 => bad.signature.explicit_this = true,
            2 => bad.signature.generic_arity = 1,
            3 => bad.method_args.push(TypeHandle::builtin(8)),
            4 => bad.signature.calling_convention = 5,
            5 => bad.signature.sentinel = Some(0),
            6 => bad.signature.return_type = TypeSig::I4,
            7 => bad.signature.params[0] = TypeSig::String,
            8 => {
                bad.signature.params.pop();
            }
            9 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
            10 => bad.name = "get_IsReadOnly".into(),
            _ => unreachable!(),
        }
        let state = vm.heap.get(object).unwrap().clone();
        let stats = vm.heap.stats();
        assert!(
            matches!(
                vm.dictionary_runtime_call(&bad, &[value.clone(), Value::I32(2), Value::I32(8)]),
                Some(Err(Trap::Error(Error::Unsupported(_))))
            ),
            "{bad:?}"
        );
        assert_eq!(vm.heap.get(object).unwrap(), &state);
        assert_eq!(vm.heap.stats(), stats);
        assert!(vm.transient_roots.is_empty());
    }
}
#[test]
fn dictionary_failed_resize_does_not_publish_partial_storage() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(8),
    });
    let (ty, value, _root) = dictionary(&mut vm);
    let object = value.as_object().unwrap();
    for i in 0..3 {
        vm.dictionary_add(object, Value::I32(i), Value::I32(i + 10))
            .unwrap();
    }
    let state = vm.heap.get(object).unwrap().clone();
    let before = vm.dictionary_entries(object).unwrap();
    let result = vm.dictionary_add(object, Value::I32(3), Value::I32(13));
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(vm.heap.get(object).unwrap(), &state);
    assert_eq!(vm.dictionary_entries(object).unwrap(), before);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 5);
    assert!(vm.transient_roots.is_empty());
    assert_eq!(
        vm.dict_lookup(object, &ty, &Value::I32(2)).unwrap(),
        Some(Value::I32(12))
    );
}
#[test]
fn dictionary_actual_buckets_avoid_quadratic_distinct_hash_search() {
    let mut vm = Runtime::new();
    let (_, value, _root) = dictionary(&mut vm);
    let object = value.as_object().unwrap();
    let steps = vm.steps;
    for i in 0..4096 {
        vm.dictionary_add(object, Value::I32(i), Value::I32(i))
            .unwrap();
    }
    assert!(vm.steps - steps < 50000, "{} steps", vm.steps - steps);
    assert_eq!(vm.dict_number(object, COUNT).unwrap(), 4096);
    assert!(vm.transient_roots.is_empty());
}

#[test]
fn deserialization_allocation_failure_does_not_publish_incomplete_arrays() {
    let mut vm = Runtime::new();
    vm.heap = Heap::with_config(crate::heap::HeapConfig {
        max_objects: Some(8),
    });
    let (ty, value, _root) = dictionary(&mut vm);
    let object = value.as_object().unwrap();
    vm.dictionary_add(object, Value::I32(1), Value::I32(2))
        .unwrap();
    let before = vm.heap.get(object).unwrap().clone();
    let result = vm.dict_deserialization_initialize(object, &ty, 7);
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(vm.heap.get(object).unwrap(), &before);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, 5);
    assert_eq!(
        vm.dict_lookup(object, &ty, &Value::I32(1)).unwrap(),
        Some(Value::I32(2))
    );
    assert!(vm.transient_roots.is_empty());
}

fn construction_methods(runtime: &mut Runtime) -> (usize, Vec<ExternalMethod>) {
    let assembly = runtime
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/DictionaryConstructionFixture.dll"
        ))
        .unwrap();
    let tokens: Vec<_> = runtime
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .map(|row| row.token)
        .collect();
    let methods = tokens
        .into_iter()
        .filter_map(
            |token| match runtime.resolve_method(assembly, token, &[], &[]) {
                Ok(CallTarget::External(method)) => Some(method),
                _ => None,
            },
        )
        .collect();
    (assembly, methods)
}

#[test]
fn dictionary_collection_constructor_rejects_real_forged_memberrefs_before_count_or_mutation() {
    let mut runtime = Runtime::new();
    let (_, methods) = construction_methods(&mut runtime);
    let (ty, value, _root) = dictionary(&mut runtime);
    runtime
        .dictionary_add(value.as_object().unwrap(), Value::I32(9), Value::I32(90))
        .unwrap();
    let mut checked = 0;
    for good in methods
        .into_iter()
        .filter(|method| method.owner == ty && method.name == ".ctor")
    {
        let mut args = vec![Value::Null; good.signature.params.len() + 1];
        args[0] = value.clone();
        for variant in 0..9 {
            let mut bad = good.clone();
            match variant {
                0 => bad.signature.explicit_this = true,
                1 => bad.signature.has_this = false,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.sentinel = Some(0),
                4 => bad.signature.generic_arity = 1,
                5 => bad.method_args.push(TypeHandle::builtin(8)),
                6 => {
                    bad.owner.generic_args.pop();
                }
                7 => bad.signature.return_type = TypeSig::Object,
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
            let state = runtime
                .heap
                .get(value.as_object().unwrap())
                .unwrap()
                .clone();
            let result = runtime.dictionary_runtime_call(&bad, &args);
            assert!(
                matches!(result, Some(Err(Trap::Error(Error::Unsupported(_))))),
                "{bad:?}: {result:?}"
            );
            assert_eq!(before, runtime.heap.stats());
            assert_eq!(
                runtime.heap.get(value.as_object().unwrap()).unwrap(),
                &state
            );
            assert!(runtime.transient_roots.is_empty());
            checked += 1;
        }
    }
    assert!(
        checked >= 63,
        "only {checked} real constructor signature mutations checked"
    );
}

#[test]
fn dictionary_source_count_budget_failure_precedes_large_staging_and_preserves_destination() {
    for stress in [false, true] {
        let mut runtime = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..Default::default()
        });
        let (assembly, methods) = construction_methods(&mut runtime);
        let (ty, target, _target) = dictionary(&mut runtime);
        runtime
            .dictionary_add(target.as_object().unwrap(), Value::I32(9), Value::I32(90))
            .unwrap();
        let source_type = runtime
            .find_type(assembly, "DictionaryConstructionFixtures.Probe")
            .unwrap();
        let source = runtime.new_object(&source_type).unwrap();
        let _source = runtime.heap.root(source).unwrap();
        let find = |runtime: &Runtime, name: &str| {
            runtime
                .assembly(assembly)
                .unwrap()
                .fields
                .iter()
                .find(|f| f.owner == source_type.token && f.name == name)
                .unwrap()
                .token
        };
        let hint = FieldHandle::new(assembly, find(&runtime, "CountHint"), source_type.clone());
        let reads = FieldHandle::new(assembly, find(&runtime, "CountReads"), source_type.clone());
        let gets = FieldHandle::new(assembly, find(&runtime, "Gets"), source_type.clone());
        if let ObjectData::Instance { fields, .. } = runtime.heap.get_mut(source).unwrap() {
            fields.insert(hint, Value::I32(1_000_000));
        }
        let mut limits = runtime.resource_limits();
        limits.heap.max_array_elements = Some(16);
        runtime.set_resource_limits(limits).unwrap();
        let constructor = methods
            .into_iter()
            .find(|e| {
                e.owner == ty
                    && e.name == ".ctor"
                    && e.signature.params.len() == 1
                    && runtime.external_key(e).unwrap().parameter_types[0]
                        .starts_with("System.Collections.Generic.IEnumerable`1")
            })
            .unwrap();
        let state = runtime
            .heap
            .get(target.as_object().unwrap())
            .unwrap()
            .clone();
        let before = runtime.heap.stats().allocated_objects;
        let result =
            runtime.dictionary_runtime_call(&constructor, &[target.clone(), Value::Object(source)]);
        assert!(
            matches!(result, Some(Err(Trap::Error(Error::ResourceLimit(_))))),
            "{result:?}"
        );
        assert_eq!(runtime.heap.stats().allocated_objects, before);
        assert_eq!(
            runtime.heap.get(target.as_object().unwrap()).unwrap(),
            &state
        );
        match runtime.heap.get(source).unwrap() {
            ObjectData::Instance { fields, .. } => {
                assert_eq!(fields.get(&reads), Some(&Value::I32(1)));
                assert_eq!(fields.get(&gets), Some(&Value::I32(0)));
            }
            _ => panic!("source must remain alive"),
        }
        assert!(runtime.transient_roots.is_empty());
    }
}
