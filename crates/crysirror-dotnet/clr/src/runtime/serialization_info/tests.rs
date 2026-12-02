use super::*;

fn fixture_methods(vm: &mut Runtime) -> Vec<ExternalMethod> {
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/DictionarySerializationFixture.dll"
        ))
        .unwrap();
    let refs = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .map(|row| row.token)
        .collect::<Vec<_>>();
    refs.into_iter()
        .filter_map(|token| {
            match vm.resolve_method(
                assembly,
                token,
                &[TypeHandle::builtin(8), TypeHandle::builtin(8)],
                &[],
            ) {
                Ok(CallTarget::External(method)) => Some(method),
                _ => None,
            }
        })
        .collect()
}
fn info(vm: &mut Runtime, methods: &[ExternalMethod]) -> (ObjectRef, ObjectRef, RootedObject) {
    let ty = vm.builtin_type(INFO);
    let object = vm.new_object(&ty).unwrap();
    let root = vm.heap.root(object).unwrap();
    let converter_ty = vm.builtin_type(CONVERTER);
    let converter = vm.new_object(&converter_ty).unwrap();
    let reflected = vm
        .reflection_object(RuntimeToken::Type(TypeHandle::builtin(8)))
        .unwrap();
    let method = methods
        .iter()
        .find(|e| e.owner == ty && e.name == ".ctor" && e.signature.params.len() == 2)
        .unwrap();
    vm.serialization_info_call(
        method,
        &[
            Value::Object(object),
            Value::Object(reflected),
            Value::Object(converter),
        ],
    )
    .unwrap()
    .unwrap();
    (object, converter, root)
}

#[test]
fn serialization_value_defaults_do_not_allocate_or_retain_guest_objects() {
    let mut vm = Runtime::new();
    for name in [CONTEXT, ENTRY, STATES] {
        let ty = vm.builtin_type(name);
        let before = vm.heap.stats();
        assert!(vm.serialization_info_default_value(&ty).unwrap().is_some());
        assert_eq!(before, vm.heap.stats());
    }
}

#[test]
fn serialization_metadata_and_dictionary_reject_forged_signatures_without_mutation() {
    let mut vm = Runtime::new();
    let methods = fixture_methods(&mut vm);
    let (info, _, _info) = info(&mut vm, &methods);
    let info_ty = vm.builtin_type(INFO);
    let mut dictionary_ty = vm.builtin_type("System.Collections.Generic.Dictionary`2");
    dictionary_ty.generic_args = vec![TypeHandle::builtin(8), TypeHandle::builtin(8)];
    let dictionary = vm.dictionary_new(&dictionary_ty, 3, Value::Null).unwrap();
    let _dictionary = vm.heap.root(dictionary.as_object().unwrap()).unwrap();
    let mut checked = 0;
    for good in methods {
        let owner = vm.base_type_name(&good.owner).unwrap();
        let dictionary_call = matches!(
            owner.as_str(),
            "System.Collections.Generic.Dictionary`2"
                | "System.Runtime.Serialization.ISerializable"
                | "System.Runtime.Serialization.IDeserializationCallback"
        ) && matches!(
            good.name.as_str(),
            "GetObjectData" | "OnDeserialization" | ".ctor"
        );
        if dictionary_call
            && good.name == ".ctor"
            && vm.external_key(&good).unwrap().parameter_types != [INFO, CONTEXT]
        {
            continue;
        }
        if !dictionary_call
            && !matches!(
                owner.as_str(),
                INFO | ENUMERATOR | ENTRY | CONTEXT | CONVERTER | CONVERTER_INTERFACE
            )
        {
            continue;
        }
        let mut args = vec![Value::Null; good.signature.params.len() + 1];
        args[0] = if dictionary_call {
            dictionary.clone()
        } else if owner == INFO {
            Value::Object(info)
        } else if matches!(owner.as_str(), ENTRY | CONTEXT) {
            vm.serialization_info_default_value(&good.owner)
                .unwrap()
                .unwrap()
        } else {
            let ty = vm.builtin_type(if owner == CONVERTER_INTERFACE {
                CONVERTER
            } else {
                &owner
            });
            Value::Object(vm.new_object(&ty).unwrap())
        };
        for variant in 0..9 {
            let mut bad = good.clone();
            match variant {
                0 => bad.signature.explicit_this = true,
                1 => bad.signature.calling_convention = 5,
                2 => bad.signature.sentinel = Some(0),
                3 => bad.signature.generic_arity = 1,
                4 => bad.method_args.push(TypeHandle::builtin(8)),
                5 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                6 => {
                    bad.signature.return_type = if bad.signature.return_type == TypeSig::Void {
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
                _ => bad.signature.has_this = false,
            }
            let before = vm.heap.stats();
            let state = vm.heap.get(info).unwrap().clone();
            let dictionary_state = vm
                .heap
                .get(dictionary.as_object().unwrap())
                .unwrap()
                .clone();
            let result = if dictionary_call {
                vm.dictionary_runtime_call(&bad, &args)
            } else {
                vm.serialization_info_call(&bad, &args)
            };
            assert!(
                matches!(result, Some(Err(Trap::Error(Error::Unsupported(_))))),
                "{bad:?}: {result:?}"
            );
            assert_eq!(vm.heap.stats(), before);
            assert_eq!(vm.heap.get(info).unwrap(), &state);
            assert_eq!(
                vm.heap.get(dictionary.as_object().unwrap()).unwrap(),
                &dictionary_state
            );
            assert!(vm.transient_roots.is_empty());
            checked += 1;
        }
    }
    assert!(
        checked >= 300,
        "only {checked} malformed signatures covered"
    );
    assert_eq!(vm.object_type_data(vm.heap.get(info).unwrap()), info_ty);
}

#[test]
fn pending_dictionary_metadata_is_rooted_until_success_and_released_afterward() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..Default::default()
        });
        let methods = fixture_methods(&mut vm);
        let (info, converter, info_root) = info(&mut vm, &methods);
        let mut ty = vm.builtin_type("System.Collections.Generic.Dictionary`2");
        ty.generic_args = vec![TypeHandle::builtin(8), TypeHandle::builtin(8)];
        let object = vm.new_object(&ty).unwrap();
        let _dictionary = vm.heap.root(object).unwrap();
        let constructor = methods
            .iter()
            .find(|e| {
                e.owner == ty
                    && e.name == ".ctor"
                    && e.signature.params.len() == 2
                    && vm.external_key(e).unwrap().parameter_types == [INFO, CONTEXT]
            })
            .unwrap();
        let context_ty = vm.builtin_type(CONTEXT);
        let context = vm
            .serialization_info_default_value(&context_ty)
            .unwrap()
            .unwrap();
        vm.dictionary_runtime_call(
            constructor,
            &[Value::Object(object), Value::Object(info), context],
        )
        .unwrap()
        .unwrap();
        drop(info_root);
        vm.collect_garbage().unwrap();
        assert!(vm.heap.get(info).is_ok());
        assert!(vm.heap.get(converter).is_ok());
        let callback = methods
            .iter()
            .find(|e| e.owner == ty && e.name == "OnDeserialization")
            .unwrap();
        assert!(matches!(
            vm.dictionary_runtime_call(callback, &[Value::Object(object), Value::Null]),
            Some(Err(Trap::Error(Error::Managed { .. })))
        ));
        assert!(vm.transient_roots.is_empty());
        vm.collect_garbage().unwrap();
        assert!(vm.heap.get(info).is_ok());
        let integer = TypeHandle::builtin(8);
        for (name, number) in [("Version", 9), ("HashSize", 0)] {
            let value = vm.box_for_type(Value::I32(number), &integer).unwrap();
            vm.serialization_info_add(info, name, value, integer.clone())
                .unwrap();
        }
        let mut comparer = vm.builtin_type("System.Collections.Generic.IEqualityComparer`1");
        comparer.generic_args = vec![integer];
        vm.serialization_info_add(info, "Comparer", Value::Null, comparer)
            .unwrap();
        vm.dictionary_runtime_call(callback, &[Value::Object(object), Value::Null])
            .unwrap()
            .unwrap();
        assert!(vm.transient_roots.is_empty());
        vm.collect_garbage().unwrap();
        assert!(vm.heap.get(info).is_err());
        assert!(vm.heap.get(converter).is_err());
    }
}

#[test]
fn serialization_enumerator_keeps_old_backing_array_after_info_and_converter_die() {
    let mut vm = Runtime::new();
    let methods = fixture_methods(&mut vm);
    let (info, converter, info_root) = info(&mut vm, &methods);
    let value = Value::Object(vm.string("retained").unwrap());
    let value_object = value.as_object().unwrap();
    vm.serialization_info_add(info, "name", value, TypeHandle::builtin(14))
        .unwrap();
    let owner = vm.builtin_type(INFO);
    let get = methods
        .iter()
        .find(|e| e.owner == owner && e.name == "GetEnumerator")
        .unwrap();
    let iterator = vm
        .serialization_info_call(get, &[Value::Object(info)])
        .unwrap()
        .unwrap()
        .unwrap();
    let _iterator = vm.heap.root(iterator.as_object().unwrap()).unwrap();
    drop(info_root);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(info).is_err());
    assert!(vm.heap.get(converter).is_err());
    assert!(vm.heap.get(value_object).is_ok());
    let iterator_ty = vm.builtin_type(ENUMERATOR);
    let next = methods
        .iter()
        .find(|e| e.owner == iterator_ty && e.name == "MoveNext")
        .unwrap();
    assert_eq!(
        vm.serialization_info_call(next, std::slice::from_ref(&iterator))
            .unwrap()
            .unwrap(),
        Some(Value::I32(1))
    );
    assert!(vm.transient_roots.is_empty());
}
