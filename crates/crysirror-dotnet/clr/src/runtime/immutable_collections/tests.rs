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
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            calling_convention: 0,
            generic_arity: 0,
            sentinel: None,
            params,
            return_type: returned,
        },
    }
}
#[test]
fn immutable_builder_mutation_retains_old_backing_and_interior_reference() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..Default::default()
    });
    let ty = generic(&mut vm, Family::List.name(), &[TypeHandle::builtin(8)]);
    let original = make(
        &mut vm,
        ty.clone(),
        Family::List,
        vec![Value::I32(1), Value::I32(2)],
        Value::Null,
        Value::Null,
    )
    .unwrap();
    let old = vm.heap.root(original.as_object().unwrap()).unwrap();
    let builder = to_builder(&mut vm, &original, &ty, Family::List).unwrap();
    let _builder_root = vm.heap.root(builder.as_object().unwrap()).unwrap();
    let builder_ty = vm.value_type(&builder).unwrap();
    let root = tree::root(&vm, &original).unwrap();
    let node = tree::at(&mut vm, root, 0).unwrap();
    let Value::ByRef(reference) = tree::address(&mut vm, &node, false).unwrap() else {
        panic!("list ItemRef must address its managed node");
    };
    let set = method(
        builder_ty,
        "set_Item",
        vec![TypeSig::I4, TypeSig::I4],
        TypeSig::Void,
    );
    assert_eq!(
        call(
            &mut vm,
            &set,
            &[builder.clone(), Value::I32(0), Value::I32(9)]
        )
        .unwrap()
        .unwrap(),
        None
    );
    vm.collect_garbage().unwrap();
    assert_eq!(vm.read_byref(&reference).unwrap(), Value::I32(1));
    assert_eq!(
        snapshot(&vm, &builder).unwrap().values,
        vec![Value::I32(9), Value::I32(2)]
    );
    drop(old);
}
#[test]
fn immutable_malformed_overloads_fail_without_builder_mutation() {
    let mut vm = Runtime::new();
    let ty = generic(
        &mut vm,
        "System.Collections.Immutable.ImmutableList`1+Builder",
        &[TypeHandle::builtin(8)],
    );
    let builder = make(
        &mut vm,
        ty.clone(),
        Family::List,
        vec![Value::I32(1)],
        Value::Null,
        Value::Null,
    )
    .unwrap();
    let _root = vm.heap.root(builder.as_object().unwrap()).unwrap();
    let normal = method(
        ty,
        "set_Item",
        vec![TypeSig::I4, TypeSig::I4],
        TypeSig::Void,
    );
    for mode in 0..5 {
        let mut bad = normal.clone();
        match mode {
            0 => bad.signature.params[1] = TypeSig::I8,
            1 => bad.signature.return_type = TypeSig::I4,
            2 => bad.signature.explicit_this = true,
            3 => bad.signature.calling_convention = 5,
            _ => bad.signature.sentinel = Some(0),
        }
        assert!(matches!(
            call(
                &mut vm,
                &bad,
                &[builder.clone(), Value::I32(0), Value::I32(9)]
            ),
            Some(Err(Trap::Error(Error::Unsupported(_))))
        ));
        assert_eq!(snapshot(&vm, &builder).unwrap().values, vec![Value::I32(1)]);
    }
}
#[test]
fn immutable_nonexistent_queue_count_is_not_a_success_stub() {
    let mut vm = Runtime::new();
    let ty = generic(&mut vm, Family::Queue.name(), &[TypeHandle::builtin(8)]);
    let queue = make(
        &mut vm,
        ty.clone(),
        Family::Queue,
        vec![],
        Value::Null,
        Value::Null,
    )
    .unwrap();
    let count = method(ty, "get_Count", vec![], TypeSig::I4);
    assert!(matches!(
        call(&mut vm, &count, &[queue]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
}
#[test]
fn immutable_work_honors_execution_budget_before_publication() {
    let mut vm = Runtime::new();
    let ty = generic(&mut vm, Family::List.name(), &[TypeHandle::builtin(8)]);
    let value = make(
        &mut vm,
        ty.clone(),
        Family::List,
        (0..40).map(Value::I32).collect(),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    let _root = vm.heap.root(value.as_object().unwrap()).unwrap();
    vm.config.max_steps = Some(vm.steps + 3);
    let search = method(ty, "Contains", vec![TypeSig::I4], TypeSig::Bool);
    assert!(matches!(
        call(&mut vm, &search, &[value.clone(), Value::I32(99)]),
        Some(Err(Trap::Error(Error::ResourceLimit(_))))
    ));
    assert_eq!(snapshot(&vm, &value).unwrap().values.len(), 40);
}
#[test]
fn immutable_default_and_empty_have_distinct_managed_value_identity() {
    let mut vm = Runtime::new();
    let ty = generic(&mut vm, Family::Array.name(), &[TypeHandle::builtin(8)]);
    let default = default_value(&mut vm, &ty).unwrap().unwrap();
    let empty = empty(&mut vm, &ty, Family::Array).unwrap();
    assert_eq!(get(&vm, &default, DATA).unwrap(), Value::Null);
    assert_ne!(get(&vm, &empty, DATA).unwrap(), Value::Null);
    assert_eq!(vm.statics.get(&field(&ty, EMPTY)), Some(&empty));
}

#[test]
fn immutable_refreadonly_memberrefs_preserve_exact_modifier_contract() {
    let mut vm = Runtime::new();
    let a = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/Dev19ImmutableFixture.dll"
        ))
        .unwrap();
    let members = vm.assembly(a).unwrap().member_refs.clone();
    let mut checked = 0;
    for member in members {
        if !matches!(
            member.name.as_str(),
            "ItemRef" | "PeekRef" | "ValueRef" | "get_Item" | "GetValueRefOrNullRef"
        ) {
            continue;
        }
        let Ok(CallTarget::External(method)) = vm.resolve_method(a, member.token, &[], &[]) else {
            continue;
        };
        let name = vm.base_type_name(&method.owner).unwrap();
        if family(&name).is_none() {
            continue;
        }
        let TypeSig::Modified {
            required: true,
            modifier,
            ty,
        } = &method.signature.return_type
        else {
            continue;
        };
        let TypeSig::ByRef(element) = ty.as_ref() else {
            panic!("readonly return not byref")
        };
        let modifier = *modifier;
        let element = element.clone();
        vm.validate_intrinsic_modifiers(&method).unwrap();
        checked += 1;
        for mode in 0..9 {
            let mut bad = method.clone();
            match mode {
                0 => bad.signature.return_type = TypeSig::ByRef(element.clone()),
                1 => {
                    bad.signature.return_type = TypeSig::Modified {
                        required: false,
                        modifier,
                        ty: ty.clone(),
                    }
                }
                2 => {
                    bad.signature.return_type = TypeSig::ByRef(Box::new(TypeSig::Modified {
                        required: true,
                        modifier,
                        ty: element.clone(),
                    }))
                }
                3 => {
                    bad.signature.return_type = TypeSig::Modified {
                        required: true,
                        modifier,
                        ty: Box::new(TypeSig::ByRef(Box::new(TypeSig::I4))),
                    }
                }
                4 => {
                    bad.signature.return_type = TypeSig::Modified {
                        required: true,
                        modifier,
                        ty: Box::new(method.signature.return_type.clone()),
                    }
                }
                5 => bad.signature.params.push(TypeSig::I4),
                6 => bad.signature.has_this = false,
                7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                _ => bad.name = "UnrelatedReadonlyMethod".into(),
            };
            assert!(
                matches!(vm.validate_intrinsic_modifiers(&bad),Err(Error::Managed{ref type_name,..}) if type_name=="System.MissingMethodException"),
                "{name} mode={mode}"
            );
        }
    }
    assert!(
        checked >= 8,
        "readonly corpus had only {checked} declarations"
    );
}

#[test]
fn default_equality_comparer_interface_preserves_closed_signature() {
    let mut vm = Runtime::new();
    let item = TypeHandle::builtin(8);
    let comparer = comparer_value(&mut vm, &item, false, Value::Null).unwrap();
    let owner = generic(
        &mut vm,
        "System.Collections.Generic.IEqualityComparer`1",
        &[item.clone()],
    );
    let equals = method(
        owner,
        "Equals",
        vec![TypeSig::Var(0), TypeSig::Var(0)],
        TypeSig::Bool,
    );
    let args = [comparer.clone(), Value::I32(7), Value::I32(7)];
    assert_eq!(
        vm.modern_virtual_call(&equals, &args).unwrap().unwrap(),
        Some(Value::I32(1))
    );
    for index in 0..7 {
        let mut bad = equals.clone();
        match index {
            0 => bad.signature.params[1] = TypeSig::I8,
            1 => bad.signature.return_type = TypeSig::I4,
            2 => bad.signature.explicit_this = true,
            3 => bad.signature.calling_convention = 5,
            4 => bad.signature.sentinel = Some(0),
            5 => {
                bad.signature.generic_arity = 1;
                bad.method_args.push(item.clone());
            }
            _ => bad.owner.generic_args[0] = TypeHandle::builtin(10),
        }
        assert!(matches!(
            vm.modern_virtual_call(&bad, &args),
            Some(Err(Trap::Error(Error::Unsupported(_))))
        ));
    }
    let owner = vm.builtin_type("System.Collections.IEqualityComparer");
    let equals = method(
        owner.clone(),
        "Equals",
        vec![TypeSig::Object, TypeSig::Object],
        TypeSig::Bool,
    );
    let boxed = vm.box_for_type(Value::I32(7), &item).unwrap();
    assert_eq!(
        vm.modern_virtual_call(&equals, &[comparer.clone(), boxed.clone(), Value::Null])
            .unwrap()
            .unwrap(),
        Some(Value::I32(0))
    );
    assert_eq!(
        vm.modern_virtual_call(&equals, &[comparer.clone(), boxed.clone(), boxed])
            .unwrap()
            .unwrap(),
        Some(Value::I32(1))
    );
    let hash = method(owner, "GetHashCode", vec![TypeSig::Object], TypeSig::I4);
    assert_eq!(
        vm.modern_virtual_call(&hash, &[comparer, Value::Null])
            .unwrap()
            .unwrap(),
        Some(Value::I32(0))
    );
}

#[test]
fn immutable_exact_internal_cursor_bridge_rejects_erased_guest_contracts() {
    let mut vm = Runtime::new();
    let item = TypeHandle::builtin(8);
    let ty = generic(&mut vm, Family::Array.name(), &[item.clone()]);
    let collection = make(
        &mut vm,
        ty,
        Family::Array,
        vec![Value::I32(19)],
        Value::Null,
        Value::Null,
    )
    .unwrap();
    vm.transient_roots.push(collection.clone());
    let owner = generic(
        &mut vm,
        "System.Collections.Generic.IEnumerable`1",
        &[item.clone()],
    );
    let erased = method(owner.clone(), "GetEnumerator", vec![], TypeSig::Object);
    assert!(matches!(
        call(&mut vm, &erased, &[collection.clone()]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
    let cursor_type = generic(
        &mut vm,
        "System.Collections.Generic.IEnumerator`1",
        &[item.clone()],
    );
    let mut false_member = method(owner, "GetEnumerator", vec![], TypeSig::MVar(0));
    false_member.method_args = vec![cursor_type];
    false_member.method_token = Some(0x0a00_0001);
    assert!(matches!(
        call(&mut vm, &false_member, &[collection.clone()]),
        Some(Err(Trap::Error(Error::Unsupported(_))))
    ));
    let cursor = vm.linq_enumerator(collection, &item).unwrap();
    vm.transient_roots.push(cursor.clone());
    assert!(vm.linq_next(&cursor).unwrap());
    assert_eq!(vm.linq_current(&cursor, &item).unwrap(), Value::I32(19));
    assert!(!vm.linq_next(&cursor).unwrap());
    vm.linq_dispose(cursor).unwrap();
}

fn additional_method(
    vm: &mut Runtime,
    name: &str,
    generic_args: Vec<TypeHandle>,
) -> ExternalMethod {
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/Dev19ImmutableAdditionalFixture.dll"
        ))
        .unwrap();
    let members = vm.assembly(assembly).unwrap().member_refs.clone();
    for member in members {
        if member.name != name {
            continue;
        }
        let Ok(CallTarget::External(mut method)) =
            vm.resolve_method(assembly, member.token, &[], &[])
        else {
            continue;
        };
        if vm.base_type_name(&method.owner).unwrap() != atomic::OWNER_NAME {
            continue;
        }
        method.method_args = generic_args;
        return method;
    }
    panic!("missing independent {name} declaration");
}
#[test]
fn immutable_atomic_memberref_validation_precedes_location_mutation() {
    let mut vm = Runtime::new();
    let item = TypeHandle::builtin(8);
    let method = additional_method(&mut vm, "InterlockedCompareExchange", vec![item.clone()]);
    let ty = generic(&mut vm, Family::Array.name(), &[item]);
    let before = make(
        &mut vm,
        ty.clone(),
        Family::Array,
        vec![Value::I32(1)],
        Value::Null,
        Value::Null,
    )
    .unwrap();
    let after = make(
        &mut vm,
        ty.clone(),
        Family::Array,
        vec![Value::I32(2)],
        Value::Null,
        Value::Null,
    )
    .unwrap();
    let storage = vm.make_array(ty, vec![before.clone()]).unwrap();
    let _root = vm.heap.root(storage).unwrap();
    vm.transient_roots.push(after.clone());
    let reference = ManagedByRef::ArrayElement {
        array: storage,
        index: 0,
    };
    let args = [
        Value::ByRef(reference.clone()),
        after.clone(),
        before.clone(),
    ];
    for mode in 0..7 {
        let mut bad = method.clone();
        match mode {
            0 => bad.signature.params[2] = TypeSig::I4,
            1 => bad.signature.return_type = TypeSig::Bool,
            2 => bad.signature.explicit_this = true,
            3 => bad.signature.calling_convention = 5,
            4 => bad.signature.sentinel = Some(0),
            5 => bad.signature.generic_arity = 0,
            _ => bad.name = "UnknownCompareExchange".into(),
        }
        assert!(matches!(
            call(&mut vm, &bad, &args),
            Some(Err(Trap::Error(Error::Unsupported(_))))
        ));
        assert_eq!(vm.read_byref(&reference).unwrap(), before);
    }
    assert_eq!(
        call(&mut vm, &method, &args).unwrap().unwrap(),
        Some(before)
    );
    assert_eq!(vm.read_byref(&reference).unwrap(), after);
}
#[test]
fn immutable_atomic_budget_failure_does_not_publish_candidate() {
    let mut vm = Runtime::new();
    let item = TypeHandle::builtin(8);
    let method = additional_method(&mut vm, "TryAdd", vec![item.clone(), item.clone()]);
    let ty = generic(&mut vm, Family::Dictionary.name(), &[item.clone(), item]);
    let before = empty(&mut vm, &ty, Family::Dictionary).unwrap();
    let storage = vm.make_array(ty, vec![before.clone()]).unwrap();
    let _root = vm.heap.root(storage).unwrap();
    let reference = ManagedByRef::ArrayElement {
        array: storage,
        index: 0,
    };
    vm.config.max_steps = Some(vm.steps + 1);
    let args = [
        Value::ByRef(reference.clone()),
        Value::I32(1),
        Value::I32(2),
    ];
    assert!(matches!(
        call(&mut vm, &method, &args),
        Some(Err(Trap::Error(Error::ResourceLimit(_))))
    ));
    assert_eq!(vm.read_byref(&reference).unwrap(), before);
}

#[test]
fn immutable_array_builder_budget_failure_preserves_escaped_storage() {
    let mut vm = Runtime::new();
    let ty = generic(&mut vm, Family::Array.name(), &[TypeHandle::builtin(8)]);
    let original = make(
        &mut vm,
        ty.clone(),
        Family::Array,
        vec![Value::I32(7)],
        Value::Null,
        Value::Null,
    )
    .unwrap();
    vm.transient_roots.push(original.clone());
    let builder = to_builder(&mut vm, &original, &ty, Family::Array).unwrap();
    vm.transient_roots.push(builder.clone());
    let builder_type = vm.value_type(&builder).unwrap();
    let storage = get(&vm, &builder, ARRAY_STORAGE)
        .unwrap()
        .as_object()
        .unwrap();
    let reference = ManagedByRef::ArrayElement {
        array: storage,
        index: 0,
    };
    for (name, parameters, arguments) in [
        (
            "set_Item",
            vec![TypeSig::I4, TypeSig::I4],
            vec![builder.clone(), Value::I32(0), Value::I32(99)],
        ),
        (
            "set_Capacity",
            vec![TypeSig::I4],
            vec![builder.clone(), Value::I32(20)],
        ),
    ] {
        vm.config.max_steps = Some(vm.steps + 1);
        let method = method(builder_type.clone(), name, parameters, TypeSig::Void);
        assert!(matches!(
            call(&mut vm, &method, &arguments),
            Some(Err(Trap::Error(Error::ResourceLimit(_))))
        ));
        assert_eq!(vm.read_byref(&reference).unwrap(), Value::I32(7));
        assert_eq!(
            get(&vm, &builder, ARRAY_STORAGE).unwrap(),
            Value::Object(storage)
        );
        assert_eq!(number(&vm, &builder, CAPACITY, 0).unwrap(), 1);
        assert_eq!(snapshot(&vm, &builder).unwrap().values, vec![Value::I32(7)]);
    }
}

#[test]
fn immutable_array_builder_in_place_sort_budget_keeps_partial_state_and_source() {
    let mut vm = Runtime::new();
    let ty = generic(&mut vm, Family::Array.name(), &[TypeHandle::builtin(8)]);
    let original = make(
        &mut vm,
        ty.clone(),
        Family::Array,
        vec![5, 4, 3, 2, 1].into_iter().map(Value::I32).collect(),
        Value::Null,
        Value::Null,
    )
    .unwrap();
    vm.transient_roots.push(original.clone());
    let builder = to_builder(&mut vm, &original, &ty, Family::Array).unwrap();
    vm.transient_roots.push(builder.clone());
    let builder_type = vm.value_type(&builder).unwrap();
    let sort = method(builder_type, "Sort", vec![], TypeSig::Void);
    let roots = vm.heap.stats().root_registrations;
    let transient = vm.transient_roots.len();
    vm.config.max_steps = Some(vm.steps + 2);
    assert!(matches!(
        call(&mut vm, &sort, &[builder.clone()]),
        Some(Err(Trap::Error(Error::ResourceLimit(_))))
    ));
    assert_eq!(vm.heap.stats().root_registrations, roots);
    assert_eq!(vm.transient_roots.len(), transient);
    let actual = snapshot(&vm, &builder).unwrap().values;
    assert_ne!(
        actual,
        vec![5, 4, 3, 2, 1]
            .into_iter()
            .map(Value::I32)
            .collect::<Vec<_>>()
    );
    let logical = get(&vm, &builder, DATA).unwrap().as_object().unwrap();
    assert_eq!(array_values(&vm, logical).unwrap(), actual);
    assert_eq!(
        snapshot(&vm, &original).unwrap().values,
        vec![5, 4, 3, 2, 1]
            .into_iter()
            .map(Value::I32)
            .collect::<Vec<_>>()
    );
}

#[test]
fn immutable_array_builder_failed_sort_releases_overwritten_references() {
    // String comparison has its own work charges. Search a small fuel window
    // instead of coupling this lifetime regression to one exact tick count.
    for fuel in 1..=64 {
        let mut vm = Runtime::new();
        let item = TypeHandle::builtin(14);
        let ty = generic(
            &mut vm,
            "System.Collections.Immutable.ImmutableArray`1+Builder",
            &[item],
        );
        let mut initial = Vec::new();
        for text in ["e", "d", "c", "b", "a"] {
            initial.push(Value::Object(vm.string(text).unwrap()));
        }
        let builder = make(
            &mut vm,
            ty.clone(),
            Family::Array,
            initial.clone(),
            Value::Null,
            Value::Null,
        )
        .unwrap();
        let _root = vm.heap.root(builder.as_object().unwrap()).unwrap();
        array_builder::ensure(&mut vm, &builder, &ty).unwrap();
        let sort = method(ty, "Sort", vec![], TypeSig::Void);
        let roots = vm.heap.stats().root_registrations;
        let transient = vm.transient_roots.len();
        vm.config.max_steps = Some(vm.steps + fuel);
        let result = call(&mut vm, &sort, &[builder.clone()]);
        assert_eq!(vm.heap.stats().root_registrations, roots);
        assert_eq!(vm.transient_roots.len(), transient);
        if !matches!(result, Some(Err(Trap::Error(Error::ResourceLimit(_))))) {
            continue;
        }
        let actual = snapshot(&vm, &builder).unwrap().values;
        let Some(lost) = initial.iter().find(|value| !actual.contains(value)) else {
            continue;
        };
        let lost = lost.as_object().unwrap();
        vm.collect_garbage().unwrap();
        assert!(
            vm.heap.get(lost).is_err(),
            "count bookkeeping retained an overwritten reference"
        );
        for value in actual {
            assert!(vm.heap.get(value.as_object().unwrap()).is_ok());
        }
        return;
    }
    panic!("no budget interruption occurred after a reference insertion shift");
}
