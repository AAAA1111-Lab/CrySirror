use super::*;

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_reverse_frame_offsets_match_fixed_assembly() {
    use std::mem::offset_of;
    assert_eq!(offset_of!(Frame, integer), 0);
    assert_eq!(offset_of!(Frame, float), 48);
    assert_eq!(offset_of!(Frame, stack), 112);
    assert_eq!(offset_of!(Frame, integer_return), 120);
    assert_eq!(offset_of!(Frame, float_return), 136);
    assert!(std::mem::size_of::<Frame>() <= 160);
    assert_eq!(thunk(255).unwrap() - thunk(0).unwrap(), 255 * 16);
    assert!(thunk(256).is_err());
}

#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn fixture() -> (Runtime, usize) {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let assembly = vm
        .load_file(root.join("tests/fixtures/NativeCallbacksDev25Fixture.dll"))
        .unwrap();
    vm.register_native_library_path(
        root.join("tests/fixtures/dev25-native-callbacks/libunityclr_callbacks_dev25.so"),
    )
    .unwrap();
    (vm, assembly)
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_callback_failure_releases_temporary_budget_and_scope() {
    let (mut vm, assembly) = fixture();
    let mut limits = vm.resource_limits();
    limits.max_native_buffer_bytes = Some(64);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "StaticCallback",
            &[],
        )
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert!(CONTEXTS.with(|contexts| contexts.borrow().is_empty()));
    vm.set_resource_limits(crate::ResourceLimits::default())
        .unwrap();
    let value = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "StaticCallback",
            &[],
        )
        .unwrap()
        .unwrap();
    assert_eq!(vm.get_string(value.as_object().unwrap()).unwrap(), "12");
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_foreign_callback_is_reported_without_reentering_domain() {
    let (mut vm, assembly) = fixture();
    let error = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "ForeignThreadBoundary",
            &[],
        )
        .unwrap_err();
    assert!(
        matches!(error,Error::Unsupported(ref message) if message.contains("foreign thread")),
        "{error:?}"
    );
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert!(CONTEXTS.with(|contexts| contexts.borrow().is_empty()));
    let value = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "StaticCallback",
            &[],
        )
        .unwrap()
        .unwrap();
    assert_eq!(vm.get_string(value.as_object().unwrap()).unwrap(), "12");
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_deferred_callback_exception_policy_cleans_native_aliases() {
    let (mut vm, assembly) = fixture();
    let value = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "ExceptionUnwindBoundary",
            &[],
        )
        .unwrap()
        .unwrap();
    // This is the documented deferred policy, deliberately NOT claimed as
    // CoreCLR parity. Fixed CLR 8.0.22 terminates this isolated Linux process
    // with an unhandled callback exception; see callback-boundaries-01.json.
    assert_eq!(
        vm.get_string(value.as_object().unwrap()).unwrap(),
        "System.InvalidOperationException,99"
    );
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert_eq!(vm.heap.stats().pinned_objects, 0);
    assert!(CONTEXTS.with(|contexts| contexts.borrow().is_empty()));
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_thunk_capacity_rejects_before_native_output_write() {
    const CHILD: &str = "UNITY_CLR_DEV25_CALLBACK_CAPACITY_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let test="runtime::pinvoke::callbacks::dev25_tests::dev25_thunk_capacity_rejects_before_native_output_write";
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let (mut vm, assembly) = fixture();
    let error = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "ExhaustCallbackCapacity",
            &[],
        )
        .unwrap_err();
    assert!(
        matches!(error,Error::ResourceLimit(ref text) if text.contains("256 permanent")),
        "{error:?}"
    );
    let output = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "ReadHostOutput",
            &[],
        )
        .unwrap()
        .unwrap();
    let entered = vm
        .invoke_static(
            assembly,
            "NativeCallbacksDev25Fixtures.Cases",
            "ReadNativeEntries",
            &[],
        )
        .unwrap()
        .unwrap();
    assert_eq!(output.as_i32().unwrap(), 123);
    assert_eq!(entered.as_i32().unwrap(), 256);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert_eq!(vm.heap.stats().pinned_objects, 0);
}

#[test]
#[cfg(all(
    target_arch = "x86_64",
    target_pointer_width = "64",
    target_os = "linux"
))]
fn dev25_stale_thunk_does_not_root_or_retarget_collected_delegate() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type("System.Action");
    let object = vm
        .heap
        .allocate(ObjectData::Delegate {
            ty: ty.clone(),
            invocations: vec![],
        })
        .unwrap();
    let pointer = vm
        .native_callback_pointer(&Value::Object(object), &ty)
        .unwrap();
    vm.heap.collect(&[]).unwrap();
    assert!(!vm.heap.is_live(object));
    let scope = Scope::enter(&mut vm).unwrap();
    let function: unsafe extern "C" fn() = unsafe { std::mem::transmute(pointer) };
    unsafe { function() };
    assert!(
        matches!(scope.finish(),Some(Trap::Error(Error::Host(text))) if text.contains("collected"))
    );
}
