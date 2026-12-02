use super::*;

#[test]
fn intrinsic_binary_codecs_preserve_pin_policy_and_execute_padded_layouts() {
    let mut vm = Runtime::new();
    for name in [
        "System.Half",
        "System.Int128",
        "System.UInt128",
        "System.Decimal",
        "System.TimeSpan",
    ] {
        let ty = vm.builtin_type(name);
        if matches!(name, "System.Int128" | "System.UInt128")
            && !(cfg!(target_arch = "arm")
                || cfg!(target_arch = "x86")
                || cfg!(target_pointer_width = "64"))
        {
            assert!(matches!(
                vm.reference_free_value_layout(&ty),
                Err(Error::Unsupported(_))
            ));
            continue;
        }
        let layout = vm.reference_free_value_layout(&ty).unwrap();
        assert_eq!(layout.size,match name {"System.Half"=>2,"System.TimeSpan"=>8,_=>16},"{name}");
        let value = vm.default_value(&ty).unwrap();
        let object = vm.heap.allocate(ObjectData::Boxed { ty, value }).unwrap();
        assert!(matches!(
            vm.gc_object_layout(object),
            Err(Error::Unsupported(_))
        ));
    }
    for bytes in [
        include_bytes!("../../../../../tests/fixtures/MemoryLayoutDev23Fixture.dll").as_slice(),
        include_bytes!("../../../../../tests/fixtures/MemoryLayoutDev23DebugFixture.dll")
            .as_slice(),
    ] {
        let mut vm = Runtime::new();
        let assembly = vm.load_assembly(bytes).unwrap();
        let Some(Value::Object(value))=vm.invoke_static(assembly,"MemoryLayoutDev23Fixtures.Cases","BoundaryPaddedIntrinsic",&[]).unwrap() else {panic!("promoted padded value");};
        assert_eq!(vm.get_string(value).unwrap(),"0");
    }
}

#[test]
fn malformed_intrinsic_payload_cannot_partially_write_the_byte_owner() {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../../../tests/fixtures/MemoryLayoutDev23Fixture.dll"
        ))
        .unwrap();
    let half = vm.builtin_type("System.Half");
    let tokens: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .method_specs
        .iter()
        .map(|m| m.token)
        .collect();
    let method = tokens
        .into_iter()
        .find_map(|token| {
            let Ok(CallTarget::External(method)) = vm.resolve_method(assembly, token, &[], &[])
            else {
                return None;
            };
            (vm.base_type_name(&method.owner).unwrap() == MARSHAL
                && method.name == "Write"
                && method.method_args == [half.clone()])
            .then_some(method)
        })
        .expect("independent Write<Half> method");
    let target = vm
        .make_array(TypeHandle::builtin(5), vec![Value::I32(0xa5); 7])
        .unwrap();
    let _target = vm.heap.root(target).unwrap();
    let mut value = vm.default_value(&half).unwrap();
    let Value::Struct(record) = &mut value else {
        panic!("Half payload");
    };
    *record.fields.values_mut().next().unwrap() = Value::Object(target);
    let source = vm.make_array(half, vec![value]).unwrap();
    let _source = vm.heap.root(source).unwrap();
    let span_ty = vm.async_named_type("System.Span`1", &[TypeHandle::builtin(5)]);
    let span = vm
        .span_from_array(&span_ty, Value::Object(target), 3, Some(2))
        .unwrap();
    let before = vm.array_elements(&Value::Object(target)).unwrap();
    assert!(binary(
        &mut vm,
        &method,
        &[
            span,
            Value::ByRef(ManagedByRef::ArrayElement {
                array: source,
                index: 0
            })
        ]
    )
    .is_err());
    assert_eq!(vm.array_elements(&Value::Object(target)).unwrap(), before);
}
