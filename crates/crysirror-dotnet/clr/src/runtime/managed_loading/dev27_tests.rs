use super::*;

#[test]
fn dev27_rooted_error_keeps_identity_inner_and_clone_lifetime() {
    let mut vm = Runtime::new();
    let inner_ty = vm.builtin_type("System.InvalidOperationException");
    let inner = vm
        .heap
        .allocate(ObjectData::Exception {
            ty: inner_ty,
            message: "original".into(),
            inner: None,
            stack_trace: vec!["original-frame".into()],
        })
        .unwrap();
    let outer_ty = vm.builtin_type("System.IO.FileLoadException");
    let outer = vm
        .heap
        .allocate(ObjectData::Exception {
            ty: outer_ty,
            message: "wrapper".into(),
            inner: Some(inner),
            stack_trace: vec!["outer-frame".into()],
        })
        .unwrap();
    let usage = vm.heap.stats();
    let error = vm.transport_error(Trap::Exception(outer));
    assert_eq!(error.category(), "managed");
    assert_eq!(
        error.managed_type_name(),
        Some("System.IO.FileLoadException")
    );
    let copy = error.clone();
    assert_eq!(error, copy);
    assert_eq!(
        vm.heap.stats().root_registrations,
        usage.root_registrations + 1
    );
    vm.heap.collect(&[]).unwrap();
    assert!(vm.heap.is_live(outer) && vm.heap.is_live(inner));
    assert_eq!(vm.exception_details(outer).unwrap().2, Some(inner));
    drop(error);
    vm.heap.collect(&[]).unwrap();
    assert!(vm.heap.is_live(outer));
    let public = vm.public_error(copy.clone().into());
    assert!(
        matches!(public, Error::Managed { ref type_name, ref stack_trace, .. } if type_name == "System.IO.FileLoadException" && stack_trace == &["outer-frame"])
    );
    assert_eq!(public.to_json(), copy.to_json());
    assert_eq!(public.to_string(), copy.to_string());
    assert!(matches!(vm.normalize_trap(copy.into()), Trap::Exception(object) if object == outer));
    assert_eq!(vm.heap.stats().root_registrations, usage.root_registrations);
    vm.heap.collect(&[]).unwrap();
    assert!(!vm.heap.is_live(outer) && !vm.heap.is_live(inner));
}

#[test]
fn dev27_rooted_error_rejects_foreign_heap_and_cleans_during_unwind() {
    let mut origin = Runtime::new();
    let ty = origin.builtin_type("System.Exception");
    let object = origin
        .heap
        .allocate(ObjectData::Exception {
            ty,
            message: "origin".into(),
            inner: None,
            stack_trace: Vec::new(),
        })
        .unwrap();
    let error = origin.transport_error(Trap::Exception(object));
    let mut foreign = Runtime::new();
    assert!(matches!(
        foreign.normalize_trap(error.clone().into()),
        Trap::Error(Error::InvalidHandle(_))
    ));
    assert!(matches!(
        foreign.public_error(error.clone().into()),
        Error::InvalidHandle(_)
    ));
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _owned = error;
        panic!("release the owned error root");
    }));
    assert!(outcome.is_err());
    assert_eq!(origin.heap.stats().root_registrations, 0);
    origin.heap.collect(&[]).unwrap();
    assert!(!origin.heap.is_live(object));
}

include!("../../../tests/fixtures/dev27_loading_legacy_methods.rs");
#[test]
fn dev27_retained_loading_reference_failures_now_match_and_leave_no_search_state() {
    for stress in [false, true] {
        for &(method, expected) in DEV27_LOADING_LEGACY {
            let mut vm = Runtime::with_config(RuntimeConfig {
                gc_stress: stress,
                max_steps: Some(8_000_000),
                ..RuntimeConfig::default()
            });
            let assembly = vm
                .load_assembly(include_bytes!(
                    "../../../validation/dev26r/loading-reference-boundary-probe/Probe.dll"
                ))
                .unwrap();
            let result = vm.invoke_static(
                assembly,
                "LoadingReferenceBoundaryDev26r.Cases",
                method,
                &[],
            );
            let value = result
                .unwrap_or_else(|error| panic!("{method}/gc={stress}: {error:?}"))
                .unwrap();
            assert_eq!(
                vm.get_string(value.as_object().unwrap()).unwrap(),
                expected,
                "{method}/gc={stress}"
            );
            assert!(
                vm.managed_loading.resolving.is_empty(),
                "{method}/gc={stress}"
            );
            assert!(vm.filter_boundaries.is_empty(), "{method}/gc={stress}");
            assert!(vm.pending_exception.is_none(), "{method}/gc={stress}");
            assert!(vm.transient_roots.is_empty(), "{method}/gc={stress}");
            assert_eq!(
                vm.heap.stats().root_registrations,
                0,
                "{method}/gc={stress}"
            );
        }
    }
}

#[test]
fn dev27_empty_unloaded_context_releases_registry_root_but_keeps_stable_identity() {
    let mut vm = Runtime::new();
    default_context(&mut vm).unwrap();
    let ty = vm.builtin_type(ALC);
    let receiver = Value::Object(vm.new_object(&ty).unwrap());
    let id = initialize(&mut vm, &receiver, Value::Null, true).unwrap();
    let object = receiver.as_object().unwrap();
    let held = vm.heap.root(object).unwrap();
    vm.transient_roots.clear();
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(object));
    unload(&mut vm, &receiver, id).unwrap();
    assert!(vm.managed_loading.unloading.contains(&id));
    drop(held);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(object));
    vm.run_pending_finalizers().unwrap();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(object));
    let replacement = Value::Object(vm.new_object(&ty).unwrap());
    let next = initialize(&mut vm, &replacement, Value::Null, true).unwrap();
    assert!(next > id);
    assert_eq!(vm.managed_loading.contexts[id], object);
    assert_eq!(
        vm.managed_loading.contexts[next],
        replacement.as_object().unwrap()
    );
    assert_ne!(object, replacement.as_object().unwrap());
}

#[test]
fn dev27_unload_keeps_image_owners_rooted_until_image_reclamation_is_supported() {
    let mut vm = Runtime::new();
    default_context(&mut vm).unwrap();
    let ty = vm.builtin_type(ALC);
    let receiver = Value::Object(vm.new_object(&ty).unwrap());
    let id = initialize(&mut vm, &receiver, Value::Null, true).unwrap();
    let bytes = include_bytes!(
        "../../../validation/dev26r/loading-reference/payloads/v1/Dev26RLoadingPayload.dll"
    );
    let assembly = install(&mut vm, id, bytes, None).unwrap();
    let wrapper = context_assembly(&mut vm, assembly).unwrap();
    let wrapper_root = vm.heap.root(wrapper.as_object().unwrap()).unwrap();
    vm.transient_roots.clear();
    unload(&mut vm, &receiver, id).unwrap();
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(receiver.as_object().unwrap()));
    assert_eq!(
        vm.managed_loading.assembly_contexts.get(&assembly),
        Some(&id)
    );
    assert_eq!(
        vm.reflected_resource_assembly(&Value::Object(wrapper_root.object()))
            .unwrap(),
        assembly
    );
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, bytes.len());
    assert!(vm
        .find_type(assembly, "ManagedLoadingPayload.Counter")
        .is_ok());
}

#[test]
fn dev27_host_error_handoff_and_diagnostic_survive_domain_destruction() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type("System.InvalidOperationException");
    let object = vm
        .heap
        .allocate(ObjectData::Exception {
            ty,
            message: "host handoff".into(),
            inner: None,
            stack_trace: vec!["managed frame".into()],
        })
        .unwrap();
    let error = vm.transport_error(Trap::Exception(object));
    let independently_rooted = vm.transport_error(Trap::Exception(object));
    assert_eq!(error, independently_rooted);
    drop(independently_rooted);
    let held = error.clone();
    let callback: HostCallback = Arc::new(move |runtime, _| {
        runtime.collect_garbage()?;
        Err(held.clone())
    });
    let handed = vm.call_host_binding(&callback, &[]).unwrap_err();
    assert!(
        matches!(vm.normalize_trap(handed.into()), Trap::Exception(actual) if actual == object)
    );
    assert_eq!(vm.heap.stats().root_registrations, 1);
    drop(callback);
    let before = error.to_json();
    drop(vm);
    assert_eq!(error.to_json(), before);
    assert!(error.to_string().contains("host handoff"));
    let mut unrelated = Runtime::new();
    assert!(matches!(
        unrelated.normalize_trap(error.into()),
        Trap::Error(Error::InvalidHandle(_))
    ));
}

#[test]
fn dev27_automatic_empty_context_uses_two_real_finalizer_stages() {
    let mut vm = Runtime::new();
    default_context(&mut vm).unwrap();
    let ty = vm.builtin_type(ALC);
    let object = vm.new_object(&ty).unwrap();
    let id = initialize(&mut vm, &Value::Object(object), Value::Null, true).unwrap();
    vm.transient_roots.clear();
    vm.collect_garbage().unwrap();
    assert_eq!(vm.pending_finalizer_count(), 1);
    assert!(!vm.managed_loading.unloading.contains(&id));
    assert_eq!(vm.run_pending_finalizers().unwrap(), 1);
    assert!(vm.managed_loading.unloading.contains(&id));
    assert_eq!(vm.pending_finalizer_count(), 0);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(object));
    assert_eq!(vm.pending_finalizer_count(), 1);
    assert_eq!(vm.run_pending_finalizers().unwrap(), 1);
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(object));
    assert!(vm.transient_roots.is_empty());
    assert!(vm.filter_boundaries.is_empty());
    assert!(vm.pending_exception.is_none());
    assert_eq!(vm.heap.stats().root_registrations, 0);
}

#[test]
fn dev27_reclamation_owner_budget_failure_has_no_false_unload_or_leaked_root() {
    let mut vm = Runtime::new();
    default_context(&mut vm).unwrap();
    let ty = vm.builtin_type(ALC);
    let object = vm.new_object(&ty).unwrap();
    let id = initialize(&mut vm, &Value::Object(object), Value::Null, true).unwrap();
    vm.transient_roots.clear();
    vm.collect_garbage().unwrap();
    let mut limits = crate::resource_limits::ResourceLimits::default();
    limits.heap.max_live_objects = Some(vm.heap.stats().live_objects);
    vm.set_resource_limits(limits).unwrap();
    let error = vm.run_pending_finalizers().unwrap_err();
    assert!(
        matches!(error, Error::Host(ref message) if message.contains("execution limit")),
        "{error:?}"
    );
    assert!(!vm.managed_loading.unloading.contains(&id));
    assert!(vm.managed_loading.assembly_contexts.is_empty());
    assert_eq!(vm.resource_usage().unwrap().metadata_bytes, 0);
    assert!(vm.transient_roots.is_empty());
    assert!(vm.filter_boundaries.is_empty());
    assert!(vm.pending_exception.is_none());
    assert_eq!(vm.heap.stats().root_registrations, 0);
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(object));
}

#[test]
fn dev27_uninitialized_load_context_finalizer_has_no_registry_effect() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type(ALC);
    let object = vm.new_object(&ty).unwrap();
    vm.collect_garbage().unwrap();
    assert_eq!(vm.pending_finalizer_count(), 1);
    assert_eq!(vm.run_pending_finalizers().unwrap(), 1);
    assert!(vm.managed_loading.contexts.is_empty());
    assert!(vm.managed_loading.unloading.is_empty());
    assert!(vm.transient_roots.is_empty());
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(object));
    assert_eq!(vm.heap.stats().root_registrations, 0);
}

#[test]
fn dev27_automatic_unloading_exception_uses_host_finalizer_policy_and_releases_roots() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            max_steps: Some(8_000_000),
            ..RuntimeConfig::default()
        });
        let assembly = vm
            .load_assembly(include_bytes!(
                "../../../tests/fixtures/Dev27ContextAutomaticFixture.dll"
            ))
            .unwrap();
        let method = vm
            .find_method(assembly, "Dev27ContextAutomatic.Cases", "Throw", 1)
            .unwrap();
        default_context(&mut vm).unwrap();
        let ty = vm.builtin_type(ALC);
        let receiver = Value::Object(vm.new_object(&ty).unwrap());
        let id = initialize(&mut vm, &receiver, Value::Null, true).unwrap();
        let mut action = vm.builtin_type("System.Action`1");
        action.generic_args = vec![ty];
        let handler = vm
            .heap
            .allocate(ObjectData::Delegate {
                ty: action,
                invocations: vec![DelegateTarget {
                    method,
                    target: Value::Null,
                }],
            })
            .unwrap();
        put(&mut vm, &receiver, &[(UNLOADING, Value::Object(handler))]).unwrap();
        vm.transient_roots.clear();
        vm.collect_garbage().unwrap();
        let error = vm.run_pending_finalizers().unwrap_err();
        assert!(
            matches!(error, Error::Host(ref message) if message.contains("unhandled managed finalizer failure") && message.contains("InvalidOperationException") && message.contains("event")),
            "{error:?}"
        );
        assert!(!vm.managed_loading.unloading.contains(&id));
        assert_eq!(get(&mut vm, &receiver, UNLOADING).unwrap(), Value::Null);
        assert!(vm.transient_roots.is_empty());
        assert!(vm.filter_boundaries.is_empty());
        assert!(vm.pending_exception.is_none());
        assert_eq!(vm.heap.stats().root_registrations, 0);
        assert_eq!(vm.run_pending_finalizers().unwrap(), 0);
        vm.collect_garbage().unwrap();
        assert!(!vm.heap.is_live(receiver.as_object().unwrap()));
    }
}

#[cfg(all(unity_clr_std_threads, not(feature = "single-threaded")))]
#[test]
fn dev27_background_finalizer_reclaims_empty_context_and_deferred_owner() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            finalizer_mode: FinalizerMode::Background,
            max_steps: Some(8_000_000),
            ..RuntimeConfig::default()
        });
        default_context(&mut vm).unwrap();
        let ty = vm.builtin_type(ALC);
        let object = vm.new_object(&ty).unwrap();
        let id = initialize(&mut vm, &Value::Object(object), Value::Null, true).unwrap();
        vm.transient_roots.clear();
        let shared = vm.into_shared();
        shared
            .with_runtime(|vm| {
                for _ in 0..3 {
                    vm.collect_garbage()?;
                    vm.run_pending_finalizers()?;
                }
                vm.collect_garbage()?;
                assert!(vm.managed_loading.unloading.contains(&id));
                assert!(!vm.heap.is_live(object));
                assert_eq!(vm.pending_finalizer_count(), 0);
                assert!(vm.transient_roots.is_empty());
                assert!(vm.filter_boundaries.is_empty());
                assert!(vm.pending_exception.is_none());
                // The dedicated finalizer's System.Threading.Thread owns one
                // persistent root between batches. No ALC/release/error root
                // remains in addition to that existing worker lifetime root.
                assert_eq!(vm.heap.stats().root_registrations, 1);
                Ok(())
            })
            .unwrap();
    }
}
