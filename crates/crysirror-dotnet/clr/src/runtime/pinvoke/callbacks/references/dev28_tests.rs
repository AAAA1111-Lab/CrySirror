use super::*;

fn string_part() -> Part {
    Part {
        kind: NativeKind::String,
        ty: TypeHandle::builtin(14),
        layout: None,
        custom: None,
        text: Some(TextEncoding::Utf8),
        array: None,
        by_ref: true,
        input: true,
        output: true,
        blittable: false,
    }
}

fn fixture() -> (Runtime, usize) {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let image = vm
        .load_file(root.join("tests/fixtures/dev28_native_references_release.dll"))
        .unwrap();
    vm.register_native_library_path(
        root.join("tests/fixtures/dev28-native/libunityclr_dev28_references.so"),
    )
    .unwrap();
    (vm, image)
}

#[test]
fn dev28_reverse_reference_dynamic_failure_keeps_the_original_native_home() {
    let mut vm = Runtime::new();
    let replacement = Value::Object(vm.string("replacement that exceeds the limit").unwrap());
    let mut caller = OwnedPointer::input(b"old\0").unwrap();
    let old = *caller.cell;
    let address = caller.address();
    let mut limits = vm.resource_limits();
    limits.max_native_allocation_bytes = Some(8);
    vm.set_resource_limits(limits).unwrap();
    let mut charged = 0;
    let result = unsafe {
        vm.native_callback_reference_output(
            ReferenceHome {
                part: string_part(),
                value: replacement,
                address,
                pointer: old,
            },
            &mut charged,
        )
    };
    assert!(
        matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))),
        "{result:?}"
    );
    assert_eq!(*caller.cell, old);
    assert_eq!(
        unsafe { std::slice::from_raw_parts(old as *const u8, 4) },
        b"old\0"
    );
    assert_eq!(charged, 0);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    // The caller still owns a readable allocation and can safely free it.
    drop(caller);
}

#[test]
fn dev28_reverse_reference_scan_limit_stops_before_unterminated_storage_end() {
    let mut vm = Runtime::new();
    let caller = OwnedPointer::input(&[b'x'; 9]).unwrap();
    let mut limits = vm.resource_limits();
    limits.max_native_allocation_bytes = Some(8);
    vm.set_resource_limits(limits).unwrap();
    let mut charged = 0;
    let result = vm.native_text_decode_counted(*caller.cell, TextEncoding::Utf8, &mut charged);
    assert!(matches!(result, Err(Error::ResourceLimit(_))), "{result:?}");
    assert_eq!(charged, 0);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}

#[test]
fn dev28_reverse_reference_input_failure_retires_roots_and_is_retryable() {
    let (mut vm, image) = fixture();
    let roots = vm.transient_roots.len();
    let mut limits = vm.resource_limits();
    limits.max_native_allocation_bytes = Some(8);
    vm.set_resource_limits(limits).unwrap();
    let error = vm
        .invoke_static(image, "Dev28NativeReferences.Cases", "ArrayRecords", &[])
        .unwrap_err();
    assert!(matches!(error, Error::ResourceLimit(_)), "{error:?}");
    assert_eq!(vm.transient_roots.len(), roots);
    assert_eq!(vm.native_callback_region_count(), 0);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert!(vm.frames.is_empty());
    assert!(CONTEXTS.with(|contexts| contexts.borrow().is_empty()));
    vm.set_resource_limits(crate::ResourceLimits::default())
        .unwrap();
    let result = vm
        .invoke_static(image, "Dev28NativeReferences.Cases", "ArrayRecords", &[])
        .unwrap()
        .unwrap();
    assert_eq!(
        vm.get_string(result.as_object().unwrap()).unwrap(),
        "200017230|2:True:3:False:5/2"
    );
    assert_eq!(vm.transient_roots.len(), roots);
    assert_eq!(vm.native_callback_region_count(), 0);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}

#[test]
fn dev28_reverse_reference_return_copyback_and_rejection_release_invocation_state() {
    let (mut vm, image) = fixture();
    let roots = vm.transient_roots.len();
    for method in [
        "Utf8Ref",
        "UnicodeRef",
        "TextRefClear",
        "BuilderReference",
        "BuilderOutReference",
        "BuilderReturnValue",
        "ArrayRefReplace",
        "ArrayRefEmpty",
        "ArrayRecords",
        "DelegateReference",
        "DelegateReturned",
        "DelegateManagedIdentity",
        "SafeInvocation",
        "CriticalReturnedInvocation",
        "RefReturnedInvocation",
        "ArrayReturnedInvocation",
    ] {
        let result = vm
            .invoke_static(image, "Dev28NativeReferences.Cases", method, &[])
            .unwrap()
            .unwrap();
        assert!(
            vm.get_string(result.as_object().unwrap()).is_ok(),
            "{method}"
        );
        assert_eq!(vm.transient_roots.len(), roots, "{method}");
        assert_eq!(vm.native_callback_region_count(), 0, "{method}");
        assert_eq!(
            vm.resource_usage().unwrap().native_buffer_bytes,
            0,
            "{method}"
        );
        assert!(vm.frames.is_empty(), "{method}");
        assert!(vm.pending_exception.is_none(), "{method}");
        assert!(
            CONTEXTS.with(|contexts| contexts.borrow().is_empty()),
            "{method}"
        );
    }
}

#[test]
fn dev28_reverse_reference_utf8_builder_capacity_counts_original_native_bytes() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    // The invalid leading UTF-8 byte expands when decoded and re-encoded. The
    // native byte count, rather than that expansion, fixes initial capacity.
    let caller = OwnedPointer::input(&[0xc3, b'(', 0]).unwrap();
    let mut part = string_part();
    part.kind = NativeKind::Builder;
    part.ty = vm.builtin_type("System.Text.StringBuilder");
    part.by_ref = false;
    let signature = Signature {
        parameters: vec![part.clone()],
        result: string_part(),
        token: None,
        invocation: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            return_type: TypeSig::Void,
            params: vec![],
            calling_convention: 0,
            sentinel: None,
        },
        flags: CALLCONV_CDECL,
        deferred_error: None,
    };
    let raw = (*caller.cell).to_ne_bytes().to_vec();
    let mut charged = 0;
    let (value, _) = unsafe {
        vm.native_callback_reference_input(&part, &raw, &signature, &[raw.clone()], &mut charged)
    }
    .unwrap();
    let object = value.as_object().unwrap();
    assert_eq!(vm.string_builder_capacity(object).unwrap(), 2);
    assert_eq!(vm.string_builder_text(object).unwrap(), [0xfffd, 40]);
    assert_eq!(charged, 3);
    vm.native_marshaling_release(charged);
    vm.transient_roots.clear();
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}
