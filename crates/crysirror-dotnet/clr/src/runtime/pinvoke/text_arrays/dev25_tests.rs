use super::*;

#[test]
fn dev25_variant_bool_array_retains_signed_native_true_representation() {
    // This checks the portable codec, not an executed Windows native ABI.
    // Fixed CoreCLR source defines VARIANT_TRUE as -1; Linux signatures still
    // reject MarshalAs(VARIANT_BOOL) before reaching this conversion.
    let mut vm = Runtime::new();
    let plan = ArrayPlan {
        element: TypeHandle::builtin(2),
        kind: NativeKind::VariantBool,
        layout: layout::scalar_layout(NativeKind::VariantBool).unwrap(),
        blittable: false,
        count: Count {
            parameter: None,
            additive: 3,
        },
    };
    let mut bytes = [0u8; 6];
    vm.native_array_encode(
        &plan,
        &[Value::I32(0), Value::I32(1), Value::I32(-7)],
        true,
        &mut bytes,
    )
    .unwrap();
    let native = bytes
        .chunks_exact(2)
        .map(|part| i16::from_ne_bytes([part[0], part[1]]))
        .collect::<Vec<_>>();
    assert_eq!(native, [0, -1, -1]);
    #[cfg(not(windows))]
    assert!(
        matches!(layout::descriptor_kind(NativeKind::Bool32, &[37]), Err(Error::Managed { type_name, .. })
        if type_name == "System.Runtime.InteropServices.MarshalDirectiveException")
    );
}
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
fn fixture() -> (Runtime, usize) {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let assembly = vm
        .load_file(root.join("tests/fixtures/NativeTextArraysDev25Fixture.dll"))
        .unwrap();
    vm.register_native_library_path(
        root.join("tests/fixtures/dev25-native-text-arrays/libunityclr_text_arrays_dev25.so"),
    )
    .unwrap();
    (vm, assembly)
}
#[test]
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
fn dev25_returned_string_budget_failure_releases_call_reservations() {
    let (mut vm, assembly) = fixture();
    let mut limits = vm.resource_limits();
    limits.max_native_buffer_bytes = Some(20);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(
            assembly,
            "NativeTextArraysDev25Fixtures.Native",
            "Utf8Return",
            &[Value::I32(2)],
        )
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    vm.set_resource_limits(crate::ResourceLimits::default())
        .unwrap();
    let value = vm
        .invoke_static(
            assembly,
            "NativeTextArraysDev25Fixtures.Native",
            "Utf8Return",
            &[Value::I32(2)],
        )
        .unwrap()
        .unwrap();
    assert_eq!(vm.get_string(value.as_object().unwrap()).unwrap(), "中😀");
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}
#[test]
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
fn dev25_converted_array_budget_failure_has_no_partial_writeback() {
    let (mut vm, assembly) = fixture();
    let elements = vec![Value::I32(1), Value::I32(0), Value::I32(1)];
    let object = vm
        .heap
        .allocate(ObjectData::Array {
            element_type: TypeHandle::builtin(2),
            lengths: vec![3],
            lower_bounds: vec![0],
            elements: elements.clone(),
        })
        .unwrap();
    let root = vm.heap.root(object).unwrap();
    let mut limits = vm.resource_limits();
    limits.max_native_buffer_bytes = Some(48);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(
            assembly,
            "NativeTextArraysDev25Fixtures.Native",
            "BoolInOut",
            &[Value::Object(object), Value::I32(3)],
        )
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    let ObjectData::Array {
        elements: actual, ..
    } = vm.heap.get(object).unwrap()
    else {
        panic!("array replaced")
    };
    assert_eq!(actual, &elements);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert_eq!(vm.heap.stats().pinned_objects, 0);
    drop(root);
}
#[test]
#[cfg(all(
    target_os = "linux",
    target_arch = "x86_64",
    target_pointer_width = "64"
))]
fn dev25_array_size_failure_keeps_output_reference_and_releases_lease() {
    let (mut vm, assembly) = fixture();
    let vector = vm
        .compound_type(TypeHandle::builtin(8), CompoundTypeKind::Vector)
        .unwrap();
    let output = vm
        .heap
        .allocate(ObjectData::Array {
            element_type: vector,
            lengths: vec![1],
            lower_bounds: vec![0],
            elements: vec![Value::Null],
        })
        .unwrap();
    let count = vm
        .heap
        .allocate(ObjectData::Array {
            element_type: TypeHandle::builtin(8),
            lengths: vec![1],
            lower_bounds: vec![0],
            elements: vec![Value::I32(7)],
        })
        .unwrap();
    let output_root = vm.heap.root(output).unwrap();
    let count_root = vm.heap.root(count).unwrap();
    let output_ref = ManagedByRef::ArrayElement {
        array: output,
        index: 0,
    };
    let count_ref = ManagedByRef::ArrayElement {
        array: count,
        index: 0,
    };
    let mut limits = vm.resource_limits();
    limits.heap.max_array_elements = Some(2);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(
            assembly,
            "NativeTextArraysDev25Fixtures.Native",
            "ArrayOutCount",
            &[
                Value::ByRef(output_ref.clone()),
                Value::ByRef(count_ref.clone()),
            ],
        )
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.read_byref(&output_ref).unwrap(), Value::Null);
    assert_eq!(vm.read_byref(&count_ref).unwrap(), Value::I32(3));
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert_eq!(vm.heap.stats().pinned_objects, 0);
    drop((output_root, count_root));
}
