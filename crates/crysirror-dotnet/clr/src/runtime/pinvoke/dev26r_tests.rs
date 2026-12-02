use super::*;

fn fixture(custom: bool) -> (Runtime, usize) {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let stem = if custom {
        "dev26r_native_custom"
    } else {
        "dev26r_native_contracts"
    };
    let image = vm
        .load_file(root.join(format!("tests/fixtures/{stem}_release.dll")))
        .unwrap();
    let library = if custom { "custom" } else { "native" };
    vm.register_native_library_path(root.join(format!(
        "tests/fixtures/dev26r-native/libunityclr_dev26r_{library}.so"
    )))
    .unwrap();
    (vm, image)
}

#[test]
fn dev26r_builder_reservation_failure_releases_budget_and_allows_retry() {
    let (mut vm, image) = fixture(false);
    let mut limits = vm.resource_limits();
    limits.max_native_buffer_bytes = Some(20);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(image, "Dev26RNative.Cases", "BuilderDefault", &[])
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    vm.set_resource_limits(crate::ResourceLimits::default())
        .unwrap();
    let result = vm
        .invoke_static(image, "Dev26RNative.Cases", "BuilderDefault", &[])
        .unwrap()
        .unwrap();
    assert_eq!(
        vm.get_string(result.as_object().unwrap()).unwrap(),
        "2|done|10"
    );
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}

#[test]
fn dev26r_fixed_array_copyback_admission_preserves_original_record() {
    let (mut vm, image) = fixture(false);
    let ty = vm.find_type(image, "Dev26RNative.Cases+FixedU").unwrap();
    let before = vm.default_value(&ty).unwrap();
    let array = vm
        .heap
        .allocate(ObjectData::Array {
            element_type: ty,
            lengths: vec![1],
            lower_bounds: vec![0],
            elements: vec![before.clone()],
        })
        .unwrap();
    let _root = vm.heap.root(array).unwrap();
    let reference = ManagedByRef::ArrayElement { array, index: 0 };
    let mut limits = vm.resource_limits();
    limits.heap.max_array_elements = Some(2);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(
            image,
            "Dev26RNative.Cases",
            "Update",
            &[Value::ByRef(reference.clone())],
        )
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.read_byref(&reference).unwrap(), before);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert_eq!(vm.heap.stats().pinned_objects, 0);
    vm.set_resource_limits(crate::ResourceLimits::default())
        .unwrap();
    vm.invoke_static(
        image,
        "Dev26RNative.Cases",
        "Update",
        &[Value::ByRef(reference.clone())],
    )
    .unwrap();
    assert_ne!(vm.read_byref(&reference).unwrap(), before);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}

#[test]
fn dev26r_custom_factory_cache_failure_is_retryable() {
    let (mut vm, image) = fixture(true);
    let mut limits = vm.resource_limits();
    limits.heap.max_array_elements = Some(1);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(image, "Dev26RCustom.Cases", "Input", &[])
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    vm.set_resource_limits(crate::ResourceLimits::default())
        .unwrap();
    let result = vm
        .invoke_static(image, "Dev26RCustom.Cases", "Input", &[])
        .unwrap()
        .unwrap();
    assert_eq!(
        vm.get_string(result.as_object().unwrap()).unwrap(),
        "108|Ga;Ma;Ca:107;"
    );
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}

#[test]
fn dev26r_custom_owned_pointer_is_released_after_real_c_reads() {
    let (mut vm, image) = fixture(true);
    for _ in 0..3 {
        let result = vm
            .invoke_static(image, "Dev26RCustom.Cases", "OwnedAllocation", &[])
            .unwrap()
            .unwrap();
        assert!(vm
            .get_string(result.as_object().unwrap())
            .unwrap()
            .starts_with("42|"));
        let usage = vm.resource_usage().unwrap();
        assert_eq!(usage.native_buffer_bytes, 0);
        assert_eq!(usage.native_allocations, 0);
    }
}
