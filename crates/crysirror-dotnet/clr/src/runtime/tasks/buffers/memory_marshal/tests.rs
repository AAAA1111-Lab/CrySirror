use super::*;

fn fixture(vm: &mut Runtime) -> usize {
    vm.load_assembly(include_bytes!(
        "../../../../../tests/fixtures/MemoryMarshalDev22Fixture.dll"
    ))
    .unwrap()
}

fn method(vm: &mut Runtime, assembly: usize, name: &str) -> ExternalMethod {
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
        if vm.base_type_name(&method.owner).unwrap() == MARSHAL
            && method.name == name
            && method.method_args == [TypeHandle::builtin(8)]
        {
            return method;
        }
    }
    panic!("missing independently compiled MemoryMarshal.{name}<Int32>");
}

fn address(array: ObjectRef, index: usize) -> Value {
    Value::ByRef(ManagedByRef::ArrayElement { array, index })
}

fn bad(result: VmResult<Option<Value>>) -> bool {
    matches!(
        result,
        Err(Trap::Error(
            Error::InvalidProgram(_) | Error::Unsupported(_)
        ))
    )
}

#[test]
fn binary_signatures_and_work_budget_reject_before_target_mutation() {
    let mut vm = Runtime::new();
    let assembly = fixture(&mut vm);
    let good = method(&mut vm, assembly, "Write");
    let target = vm
        .make_array(TypeHandle::builtin(5), vec![Value::I32(9); 1024])
        .unwrap();
    let _target = vm.heap.root(target).unwrap();
    let source = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(0x12345678)])
        .unwrap();
    let _source = vm.heap.root(source).unwrap();
    let span_ty = vm.async_named_type("System.Span`1", &[TypeHandle::builtin(5)]);
    let span = vm
        .span_from_array(&span_ty, Value::Object(target), 7, Some(4))
        .unwrap();
    let args = [span, address(source, 0)];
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
            7 => malformed.signature.params[1] = TypeSig::I4,
            8 => malformed.signature.params.push(TypeSig::I4),
            9 => malformed.owner.generic_args.push(TypeHandle::builtin(8)),
            _ => {
                if let TypeSig::GenericInst { is_value_type, .. } =
                    &mut malformed.signature.params[0]
                {
                    *is_value_type = false;
                }
            }
        }
        let before = vm.heap.stats();
        assert!(
            bad(binary(&mut vm, &malformed, &args)),
            "variation {variation}"
        );
        assert_eq!(vm.array_elements(&Value::Object(target)).unwrap(), initial);
        assert_eq!(vm.heap.stats(), before);
    }
    for allowance in [0, 1, 3] {
        vm.config.max_steps = Some(vm.steps + allowance);
        assert!(matches!(
            binary(&mut vm, &good, &args),
            Err(Trap::Error(Error::ResourceLimit(_)))
        ));
        assert_eq!(vm.array_elements(&Value::Object(target)).unwrap(), initial);
    }
    vm.config.max_steps = None;
    let usage = vm.heap.resource_usage().unwrap();
    let mut limits = vm.heap.resource_limits().clone();
    limits.max_live_objects = Some(usage.live_objects);
    limits.max_live_payload_bytes = Some(usage.live_payload_bytes);
    vm.heap.set_resource_limits(limits).unwrap();
    assert_eq!(binary(&mut vm, &good, &args).unwrap(), None);
    let actual = vm.array_elements(&Value::Object(target)).unwrap();
    assert_eq!(&actual[..7], &initial[..7]);
    assert_eq!(
        &actual[7..11],
        &0x12345678i32
            .to_ne_bytes()
            .map(|byte| Value::I32(byte as i32))
    );
    assert_eq!(&actual[11..], &initial[11..]);
    assert_eq!(vm.heap.resource_usage().unwrap(), usage);
}

#[test]
fn try_read_rejects_readonly_wrong_type_and_expired_outputs() {
    let mut vm = Runtime::new();
    let assembly = fixture(&mut vm);
    let good = method(&mut vm, assembly, "TryRead");
    let source = vm
        .make_array(TypeHandle::builtin(5), vec![Value::I32(0); 4])
        .unwrap();
    let span_ty = vm.async_named_type("System.ReadOnlySpan`1", &[TypeHandle::builtin(5)]);
    let span = vm
        .span_from_array(&span_ty, Value::Object(source), 0, None)
        .unwrap();
    let target = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(99)])
        .unwrap();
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
    let readonly = field(&TypeHandle::builtin(8), 0xff11_ffff);
    vm.statics.insert(readonly.clone(), Value::I32(123));
    let stale = vm
        .make_array(TypeHandle::builtin(8), vec![Value::I32(1)])
        .unwrap();
    let roots: Vec<_> = [source, target, wrong, wrong_box, text]
        .into_iter()
        .map(|object| vm.heap.root(object).unwrap())
        .collect();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(stale));
    for out in [
        Value::Null,
        Value::I32(3),
        address(target, 1),
        address(wrong, 0),
        Value::ByRef(ManagedByRef::Boxed(wrong_box)),
        Value::ByRef(ManagedByRef::StringElement {
            string: text,
            index: 0,
        }),
        Value::ByRef(ManagedByRef::Static(readonly)),
        address(stale, 0),
    ] {
        let result = binary(&mut vm, &good, &[span.clone(), out]);
        assert!(result.is_err(), "invalid output unexpectedly accepted");
        assert_eq!(
            vm.array_elements(&Value::Object(target)).unwrap(),
            [Value::I32(99)]
        );
        assert_eq!(
            vm.array_elements(&Value::Object(wrong)).unwrap(),
            [Value::I32(77)]
        );
    }
    assert_eq!(vm.get_string(text).unwrap(), "x");
    assert_eq!(
        binary(&mut vm, &good, &[span, address(target, 0)]).unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(
        vm.array_elements(&Value::Object(target)).unwrap(),
        [Value::I32(0)]
    );
    drop(roots);
}

#[test]
fn archived_layout_boundaries_now_produce_the_recorded_coreclr_values() {
    for bytes in [
        include_bytes!("../../../../../tests/fixtures/MemoryMarshalDev22Fixture.dll").as_slice(),
        include_bytes!("../../../../../tests/fixtures/MemoryMarshalDev22DebugFixture.dll")
            .as_slice(),
    ] {
        for method in [
            "BoundaryPaddedRead",
            "BoundaryEmptyRead",
            "BoundaryGenericRead",
            "BoundaryOverlappingRead",
        ] {
            let mut vm = Runtime::new();
            let assembly = vm.load_assembly(bytes).unwrap();
            let Some(Value::Object(result))=vm.invoke_static(assembly,"MemoryMarshalDev22Fixtures.Cases",method,&[]).unwrap() else {panic!("missing promoted result");};
            let expected=if method=="BoundaryEmptyRead" {"MemoryMarshalDev22Fixtures.Empty"} else {"0"};
            assert_eq!(vm.get_string(result).unwrap(),expected,"{method}");
        }
    }
}
