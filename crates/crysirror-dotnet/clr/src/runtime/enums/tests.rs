//! Structural signatures, transactional output and real weak-cache ownership.
use super::*;

fn method(vm: &mut Runtime, name: &str, type_name: &str, arity: usize) -> ExternalMethod {
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/EnumDev23Fixture.dll"
        ))
        .unwrap();
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .method_specs
        .iter()
        .map(|row| row.token)
        .collect();
    for token in tokens {
        let Ok(CallTarget::External(method)) = vm.resolve_method(assembly, token, &[], &[]) else {
            continue;
        };
        if vm.base_type_name(&method.owner).unwrap() == ENUM
            && method.name == name
            && method.method_args.len() == 1
            && method.signature.params.len() == arity
            && vm.base_type_name(&method.method_args[0]).unwrap() == type_name
        {
            return method;
        }
    }
    panic!("missing independently compiled Enum.{name}<{type_name}>");
}

fn address(array: ObjectRef, index: usize) -> Value {
    Value::ByRef(ManagedByRef::ArrayElement { array, index })
}

fn formatting_arguments(vm: &mut Runtime) -> (ObjectRef, ObjectRef, Vec<Value>) {
    let target = vm
        .make_array(TypeHandle::builtin(3), vec![Value::I32(b'?' as i32); 8])
        .unwrap();
    let output = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(99)])
        .unwrap();
    let span_ty = named_type(vm, "System.Span`1", &[TypeHandle::builtin(3)]);
    let read_ty = named_type(vm, "System.ReadOnlySpan`1", &[TypeHandle::builtin(3)]);
    let span = vm
        .span_from_array(&span_ty, Value::Object(target), 1, Some(4))
        .unwrap();
    let format = vm.default_value(&read_ty).unwrap();
    (
        target,
        output,
        vec![Value::I32(5), span, address(output, 0), format],
    )
}

#[test]
fn malformed_enum_format_signature_cannot_mutate_or_allocate() {
    let mut vm = Runtime::new();
    let good = method(&mut vm, "TryFormat", "EnumDev23Fixtures.Bits", 4);
    let (target, output, args) = formatting_arguments(&mut vm);
    let initial = vm.array_elements(&Value::Object(target)).unwrap();
    for variation in 0..11 {
        let mut malformed = good.clone();
        match variation {
            0 => malformed.signature.has_this = true,
            1 => malformed.signature.explicit_this = true,
            2 => malformed.signature.calling_convention = 5,
            3 => malformed.signature.sentinel = Some(0),
            4 => malformed.signature.generic_arity = 0,
            5 => malformed.method_args.push(TypeHandle::builtin(8)),
            6 => malformed.signature.return_type = TypeSig::I4,
            7 => malformed.signature.params[2] = TypeSig::I4,
            8 => malformed.signature.params.push(TypeSig::I4),
            9 => malformed.owner.generic_args.push(TypeHandle::builtin(8)),
            _ => malformed.signature.params[3] = TypeSig::String,
        }
        let before = vm.heap.stats();
        assert!(
            matches!(
                vm.enum_contract_call(&malformed, &args).unwrap(),
                Err(Trap::Error(
                    Error::Unsupported(_) | Error::InvalidProgram(_)
                ))
            ),
            "variation {variation}"
        );
        assert_eq!(vm.array_elements(&Value::Object(target)).unwrap(), initial);
        assert_eq!(
            vm.array_elements(&Value::Object(output)).unwrap(),
            [Value::I32(99)]
        );
        assert_eq!(vm.heap.stats(), before);
    }
}

#[test]
fn enum_try_format_uses_existing_storage_under_zero_heap_allowance() {
    let mut vm = Runtime::new();
    let good = method(&mut vm, "TryFormat", "EnumDev23Fixtures.Bits", 4);
    let (target, output, mut args) = formatting_arguments(&mut vm);
    let initial = vm.array_elements(&Value::Object(target)).unwrap();
    vm.config.max_steps = Some(vm.steps);
    assert!(matches!(
        vm.enum_contract_call(&good, &args).unwrap(),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(vm.array_elements(&Value::Object(target)).unwrap(), initial);
    assert_eq!(
        vm.array_elements(&Value::Object(output)).unwrap(),
        [Value::I32(99)]
    );
    vm.config.max_steps = None;
    let usage = vm.heap.resource_usage().unwrap();
    let mut limits = vm.heap.resource_limits().clone();
    limits.max_live_objects = Some(usage.live_objects);
    limits.max_live_payload_bytes = Some(usage.live_payload_bytes);
    vm.heap.set_resource_limits(limits).unwrap();
    let span_ty = named_type(&mut vm, "System.Span`1", &[TypeHandle::builtin(3)]);
    args[1] = vm
        .span_from_array(&span_ty, Value::Object(target), 1, Some(3))
        .unwrap();
    assert_eq!(
        vm.enum_contract_call(&good, &args).unwrap().unwrap(),
        Some(Value::I32(0))
    );
    assert_eq!(vm.array_elements(&Value::Object(target)).unwrap(), initial);
    assert_eq!(
        vm.array_elements(&Value::Object(output)).unwrap(),
        [Value::I32(0)]
    );
    args[1] = vm
        .span_from_array(&span_ty, Value::Object(target), 1, Some(4))
        .unwrap();
    assert_eq!(
        vm.enum_contract_call(&good, &args).unwrap().unwrap(),
        Some(Value::I32(1))
    );
    let actual = vm.array_elements(&Value::Object(target)).unwrap();
    assert_eq!(&actual[..1], &initial[..1]);
    assert_eq!(
        &actual[1..5],
        &"A, C"
            .chars()
            .map(|c| Value::I32(c as i32))
            .collect::<Vec<_>>()
    );
    assert_eq!(&actual[5..], &initial[5..]);
    assert_eq!(
        vm.array_elements(&Value::Object(output)).unwrap(),
        [Value::I32(4)]
    );
    assert_eq!(vm.heap.resource_usage().unwrap(), usage);
}

#[test]
fn enum_output_validation_rejects_readonly_wrong_type_and_expired_addresses() {
    let mut vm = Runtime::new();
    let good = method(&mut vm, "TryFormat", "EnumDev23Fixtures.Bits", 4);
    let (target, output, mut args) = formatting_arguments(&mut vm);
    let wrong = vm
        .make_array(TypeHandle::builtin(5), vec![Value::I32(77)])
        .unwrap();
    let wrong_box = vm
        .heap
        .allocate(ObjectData::Boxed {
            ty: TypeHandle::builtin(9),
            value: Value::I32(55),
        })
        .unwrap();
    let text = vm.string("x").unwrap();
    let readonly = FieldHandle::new(usize::MAX, 0xff11_ffff, TypeHandle::builtin(8));
    vm.statics.insert(readonly.clone(), Value::I32(123));
    let stale = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(1)])
        .unwrap();
    let roots: Vec<_> = [target, output, wrong, wrong_box, text]
        .into_iter()
        .map(|o| vm.heap.root(o).unwrap())
        .collect();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(stale));
    let initial = vm.array_elements(&Value::Object(target)).unwrap();
    for out in [
        Value::Null,
        Value::I32(3),
        address(output, 1),
        address(wrong, 0),
        Value::ByRef(ManagedByRef::Boxed(wrong_box)),
        Value::ByRef(ManagedByRef::StringElement {
            string: text,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::Static(readonly)),
        address(stale, 0),
    ] {
        args[2] = out;
        assert!(vm.enum_contract_call(&good, &args).unwrap().is_err());
        assert_eq!(vm.array_elements(&Value::Object(target)).unwrap(), initial);
        assert_eq!(
            vm.array_elements(&Value::Object(output)).unwrap(),
            [Value::I32(99)]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(wrong)).unwrap(),
            [Value::I32(77)]
        );
    }
    assert_eq!(vm.get_string(text).unwrap(), "x");
    drop(roots);
}

#[test]
fn enum_metadata_name_cache_is_weak_and_returned_names_remain_live() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type("System.DayOfWeek");
    let info = info(&mut vm, &ty, "enumType").unwrap();
    let first = names(&mut vm, &info).unwrap();
    let name = name_value(&mut vm, &info, 1).unwrap();
    let retained = vm.heap.root(name.as_object().unwrap()).unwrap();
    assert_eq!(first, names(&mut vm, &info).unwrap());
    let weak = vm.statics[&FieldHandle::new(usize::MAX, NAMES, ty)]
        .as_object()
        .unwrap();
    assert!(vm.heap.managed_weak_tracks_resurrection(weak).unwrap());
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(first.as_object().unwrap()));
    assert_eq!(vm.heap.managed_weak_target(weak).unwrap(), None);
    assert_eq!(
        vm.string_value(&name).unwrap(),
        "Monday".encode_utf16().collect::<Vec<_>>()
    );
    let fresh = name_value(&mut vm, &info, 1).unwrap();
    assert_ne!(fresh, name);
    assert_eq!(
        vm.string_value(&fresh).unwrap(),
        vm.string_value(&name).unwrap()
    );
    drop(retained);
}
