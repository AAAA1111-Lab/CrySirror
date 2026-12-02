use super::*;

fn fixture() -> (Runtime, usize) {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let image = vm
        .load_file(root.join("tests/fixtures/dev27_native_ref_policy_release.dll"))
        .unwrap();
    vm.register_native_library_path(
        root.join("tests/fixtures/dev27-native/libunityclr_dev27_ref_policy.so"),
    )
    .unwrap();
    (vm, image)
}

#[test]
fn dev27_deferred_reverse_exception_policy_retires_regions_and_roots() {
    // This is the explicit VM host policy, NOT CoreCLR parity: each reference
    // process aborts. See dev27_native_ref_policy_reference.json for all twelve
    // independently executed Release/Debug termination records.
    let cases = [
        ("ThrowAfterWrite", "System.InvalidOperationException|99|"),
        (
            "ThrowAfterConvertedWrite",
            "System.InvalidOperationException|7|",
        ),
        (
            "ThrowAfterCustomReplace",
            "System.InvalidOperationException|107|G;N;D:31;",
        ),
        ("NullBlittable", "System.NullReferenceException|7|"),
        ("NullCustom", "System.NullReferenceException|107|G;"),
        (
            "CleanupFailure",
            "System.ArgumentException|131|G;N;C;M;D:31;",
        ),
    ];
    for (method, expected) in cases {
        let (mut vm, image) = fixture();
        let roots = vm.transient_roots.len();
        let result = vm
            .invoke_static(image, "Dev27RefPolicy.Cases", method, &[])
            .unwrap()
            .unwrap();
        assert_eq!(
            vm.get_string(result.as_object().unwrap()).unwrap(),
            expected,
            "{method}"
        );
        assert_eq!(vm.native_callback_region_count(), 0, "{method}");
        assert_eq!(
            vm.resource_usage().unwrap().native_buffer_bytes,
            0,
            "{method}"
        );
        assert_eq!(vm.transient_roots.len(), roots, "{method}");
        assert!(vm.frames.is_empty(), "{method}");
        assert!(vm.pending_exception.is_none(), "{method}");
        assert!(
            CONTEXTS.with(|contexts| contexts.borrow().is_empty()),
            "{method}"
        );
    }
}

#[test]
fn dev27_reverse_ref_resource_failure_is_retryable_without_stale_regions() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let image = vm
        .load_file(root.join("tests/fixtures/dev27_native_ref_release.dll"))
        .unwrap();
    vm.register_native_library_path(
        root.join("tests/fixtures/dev27-native/libunityclr_dev27_ref.so"),
    )
    .unwrap();
    let mut limits = vm.resource_limits();
    limits.max_native_buffer_bytes = Some(64);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(image, "Dev27Ref.Cases", "Scalar", &[])
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.native_callback_region_count(), 0);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert!(CONTEXTS.with(|contexts| contexts.borrow().is_empty()));
    vm.set_resource_limits(crate::ResourceLimits::default())
        .unwrap();
    let result = vm
        .invoke_static(image, "Dev27Ref.Cases", "Scalar", &[])
        .unwrap()
        .unwrap();
    assert_eq!(
        vm.get_string(result.as_object().unwrap()).unwrap(),
        "10009|H:7;"
    );
    assert_eq!(vm.native_callback_region_count(), 0);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}
