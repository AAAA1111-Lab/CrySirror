use super::*;
use crate::resource_limits::HeapResourceLimits;
use crate::runtime::native_memory::AllocationKind;

fn method(vm: &mut Runtime, name: &str, parameters: &[&str]) -> ExternalMethod {
    let owner = vm.builtin_type(GC);
    for handle in vm.gc_reflection_members(&owner).unwrap().unwrap() {
        let definition = vm.reflection_method_definition(&handle).unwrap();
        if definition.name != name || definition.signature.params.len() != parameters.len() { continue; }
        let actual: Vec<_> = definition.signature.params.iter().map(|p| {
            let ty = vm.resolve_sig(usize::MAX, p, &[], &[]).unwrap();
            vm.type_name(&ty).unwrap()
        }).collect();
        if actual == parameters {
            let CallTarget::External(method) = vm.reflection_call_target(&handle, &definition) else { panic!() };
            return method;
        }
    }
    panic!("missing GC descriptor {name} {parameters:?}");
}

fn start(vm: &mut Runtime, bytes: i64, disallow: bool) -> VmResult<Option<Value>> {
    let e = method(vm, "TryStartNoGCRegion", &[I64, BOOL]);
    vm.gc_call(&e, &[Value::I64(bytes), Value::I32(i32::from(disallow))])
}

#[test]
fn gc_control_occupancy_and_publication_counters_are_independent() {
    let mut vm = Runtime::new();
    let first = vm.string("first").unwrap();
    let root = vm.root(first).unwrap();
    let initial = vm.heap.resource_usage().unwrap().live_payload_bytes;
    assert_eq!(vm.heap.gc_control_stats().allocated_payload_bytes, initial as u64);
    vm.string("discarded").unwrap();
    let total = vm.heap.gc_control_stats().allocated_payload_bytes;
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.resource_usage().unwrap().live_payload_bytes, initial);
    assert_eq!(vm.heap.gc_control_stats().allocated_payload_bytes, total);
    if let ObjectData::String(value) = vm.heap.get_mut(first).unwrap() { value.extend([65u16; 64]); }
    assert!(vm.heap.resource_usage().unwrap().live_payload_bytes > initial);
    assert_eq!(vm.heap.gc_control_stats().allocated_payload_bytes, total,
        "in-place host growth is occupancy, not a publication counter");
    assert_eq!(vm.get_string(root.object()).unwrap().len(), 69);
}

#[test]
fn gc_control_failed_allocation_preserves_counters_and_no_gc_reserve() {
    let mut vm = Runtime::new();
    let root = vm.string("root").unwrap();
    let _root = vm.root(root).unwrap();
    assert_eq!(start(&mut vm, 4096, true).unwrap(), Some(Value::I32(1)));
    let mut limits = vm.heap.resource_limits().clone();
    limits.max_live_objects = Some(vm.heap.stats().live_objects);
    vm.heap.set_resource_limits(limits).unwrap();
    let before = vm.heap.gc_control_stats();
    let stats = vm.heap.stats();
    assert!(matches!(vm.string("rejected"), Err(Error::ResourceLimit(_))));
    assert_eq!(vm.heap.gc_control_stats(), before);
    assert_eq!(vm.heap.stats(), stats);
    assert_eq!(vm.heap.end_no_gc_region().unwrap(), Some(None));
    assert_eq!(vm.heap.gc_control_stats().no_gc_reserved_bytes, 0);
    vm.heap.set_resource_limits(HeapResourceLimits::default()).unwrap();
    assert!(vm.string("recovered").is_ok());
}

#[test]
fn gc_control_no_gc_reserve_is_real_bounded_and_obeys_both_host_budgets() {
    let mut vm = Runtime::new();
    let mut limits = vm.resource_limits();
    limits.max_native_buffer_bytes = Some(4096);
    vm.set_resource_limits(limits.clone()).unwrap();
    let before = vm.heap.stats();
    assert_eq!(start(&mut vm, 4096, true).unwrap(), Some(Value::I32(0)), "header capacity is also charged");
    assert_eq!(vm.heap.stats(), before);
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    assert!(start(&mut vm, i64::MAX, true).is_err());
    assert!(!vm.heap.no_gc_region_active());
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    limits.max_native_buffer_bytes = None;
    limits.heap.max_live_payload_bytes = Some(vm.heap.resource_usage().unwrap().live_payload_bytes + 1000);
    vm.set_resource_limits(limits).unwrap();
    assert_eq!(start(&mut vm, 4096, true).unwrap(), Some(Value::I32(0)));
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
    vm.set_resource_limits(Default::default()).unwrap();
    assert_eq!(start(&mut vm, 4096, true).unwrap(), Some(Value::I32(1)));
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, Heap::no_gc_reservation_charge(4096).unwrap());
    vm.heap.end_no_gc_region().unwrap();
}

#[test]
fn gc_control_limits_cannot_be_lowered_under_active_reservation() {
    let mut vm = Runtime::new();
    assert_eq!(start(&mut vm, 100_000, true).unwrap(), Some(Value::I32(1)));
    let policy = vm.resource_limits();
    let usage = vm.resource_usage().unwrap();
    for single in [false, true] {
        let mut lowered = policy.clone();
        if single { lowered.max_native_allocation_bytes = Some(vm.heap.active_no_gc_largest_block() - 1); }
        else { lowered.max_native_buffer_bytes = Some(usage.native_buffer_bytes - 1); }
        assert!(matches!(vm.set_resource_limits(lowered), Err(Error::ResourceLimit(_))));
        assert_eq!(vm.resource_limits(), policy);
        assert_eq!(vm.resource_usage().unwrap(), usage);
    }
    vm.heap.end_no_gc_region().unwrap();
    let mut lowered = policy; lowered.max_native_allocation_bytes = Some(0);
    vm.set_resource_limits(lowered).unwrap();
}

#[test]
fn gc_control_reservation_and_native_buffers_cannot_double_spend_policy() {
    let mut vm = Runtime::new();
    let charge = Heap::no_gc_reservation_charge(4096).unwrap();
    let mut limits = vm.resource_limits(); limits.max_native_buffer_bytes = Some(charge + 32);
    vm.set_resource_limits(limits).unwrap();
    assert_eq!(start(&mut vm, 4096, true).unwrap(), Some(Value::I32(1)));
    let native = vm.allocate_native_memory(24, 8, AllocationKind::Native).unwrap();
    vm.native_marshaling_reserve(8).unwrap();
    let before = vm.resource_usage().unwrap();
    assert!(vm.allocate_native_memory(1, 1, AllocationKind::Native).is_err());
    assert!(vm.native_marshaling_reserve(1).is_err());
    assert_eq!(vm.resource_usage().unwrap(), before);
    vm.heap.end_no_gc_region().unwrap();
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 32);
    vm.native_marshaling_release(8); vm.free_native_memory(native, AllocationKind::Native).unwrap();
    assert_eq!(vm.resource_usage().unwrap().native_buffer_bytes, 0);
}

#[test]
fn gc_control_explicit_collection_releases_reserve_automatic_collection_waits() {
    let mut vm = Runtime::with_config(RuntimeConfig { gc_stress: true, ..Default::default() });
    let object = vm.string("held").unwrap(); let root = vm.root(object).unwrap();
    assert_eq!(start(&mut vm, 16_384, true).unwrap(), Some(Value::I32(1)));
    let before = vm.heap.stats().collections;
    vm.collect_garbage_automatic().unwrap(); vm.gc_safepoint().unwrap();
    assert_eq!(vm.heap.stats().collections, before);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().collections, before + 1);
    assert_eq!(vm.heap.gc_control_stats().no_gc_reserved_bytes, 0);
    assert_eq!(vm.heap.end_no_gc_region().unwrap(), Some(Some(crate::heap::NoGcFailure::Collection)));
    assert_eq!(vm.get_string(root.object()).unwrap(), "held");
}

#[test]
fn gc_control_budget_exhaustion_growth_and_failed_collection_are_distinct() {
    let mut vm = Runtime::new();
    let object = vm.string("held").unwrap(); let _root = vm.root(object).unwrap();
    assert_eq!(start(&mut vm, 2048, true).unwrap(), Some(Value::I32(1)));
    let mut foreign = Heap::default();
    let invalid = foreign.allocate(ObjectData::String(vec![1])).unwrap();
    let before = vm.heap.gc_control_stats();
    let count = vm.heap.stats().collections;
    assert!(vm.heap.collect(&[Value::Object(invalid)]).is_err());
    assert_eq!(vm.heap.gc_control_stats(), before);
    assert_eq!(vm.heap.stats().collections, count);
    if let ObjectData::String(value) = vm.heap.get_mut(object).unwrap() { value.extend([1u16; 2048]); }
    vm.heap.check_no_gc_region_growth().unwrap();
    assert_eq!(vm.heap.gc_control_stats().no_gc_reserved_bytes, 0);
    assert_eq!(vm.heap.end_no_gc_region().unwrap(), Some(Some(crate::heap::NoGcFailure::Allocation)));
    assert_eq!(start(&mut vm, 2048, true).unwrap(), Some(Value::I32(1)));
    vm.string(&"x".repeat(2048)).unwrap();
    assert_eq!(vm.heap.gc_control_stats().no_gc_reserved_bytes, 0);
    assert_eq!(vm.heap.end_no_gc_region().unwrap(), Some(Some(crate::heap::NoGcFailure::Allocation)));
}

#[test]
fn gc_control_large_and_small_no_gc_subbudgets_are_enforced() {
    let mut heap = Heap::default();
    assert!(heap.start_no_gc_region(200_000, Some(100_000)).unwrap());
    heap.allocate(ObjectData::String(vec![1; 55_000])).unwrap();
    assert_eq!(heap.end_no_gc_region().unwrap(), Some(Some(crate::heap::NoGcFailure::Allocation)));
    assert!(heap.start_no_gc_region(200_000, Some(195_000)).unwrap());
    heap.allocate(ObjectData::String(vec![1; 3000])).unwrap();
    assert_eq!(heap.end_no_gc_region().unwrap(), Some(Some(crate::heap::NoGcFailure::Allocation)));
    assert_eq!(heap.gc_control_stats().no_gc_reserved_bytes, 0);
}

#[test]
fn gc_control_pressure_and_optimized_collect_use_actual_collector() {
    let mut vm = Runtime::new();
    let collect = method(&mut vm, "Collect", &[I32, MODE]);
    vm.collect_garbage().unwrap();
    let before = vm.heap.stats().collections;
    vm.gc_call(&collect, &[Value::I32(0), Value::I32(2)]).unwrap();
    assert_eq!(vm.heap.stats().collections, before);
    vm.string("new").unwrap();
    vm.gc_call(&collect, &[Value::I32(0), Value::I32(2)]).unwrap();
    assert_eq!(vm.heap.stats().collections, before + 1);
    assert_eq!(start(&mut vm, 4096, true).unwrap(), Some(Value::I32(1)));
    vm.heap.add_memory_pressure(2 << 20).unwrap(); vm.gc_safepoint().unwrap();
    assert_eq!(vm.heap.stats().collections, before + 1);
    vm.heap.end_no_gc_region().unwrap(); vm.gc_safepoint().unwrap();
    assert_eq!(vm.heap.stats().collections, before + 2);
    vm.gc_safepoint().unwrap(); assert_eq!(vm.heap.stats().collections, before + 2);
    vm.heap.remove_memory_pressure(2 << 20);
    assert_eq!(vm.heap.gc_control_stats().external_memory_pressure_bytes, 0);
}

#[test]
fn gc_control_active_region_scan_consumes_runtime_work_budget() {
    let mut vm = Runtime::new();
    for _ in 0..50 { vm.string("payload").unwrap(); }
    assert_eq!(start(&mut vm, 4096, true).unwrap(), Some(Value::I32(1)));
    vm.config.max_steps = Some(vm.steps + 10);
    assert!(matches!(vm.collect_garbage_automatic(), Err(Error::ResourceLimit(_))));
    assert!(vm.heap.no_gc_region_active());
    assert_eq!(vm.heap.stats().collections, 0);
    vm.heap.end_no_gc_region().unwrap();
}

#[test]
fn gc_control_real_memberrefs_reject_forged_shapes_before_side_effects() {
    let mut vm = Runtime::new();
    let assembly = vm.load_assembly(include_bytes!("../../../tests/fixtures/GCControlDev34.dll")).unwrap();
    let tokens: Vec<_> = vm.assembly(assembly).unwrap().member_refs.iter().map(|row| row.token).collect();
    let mut checked = 0;
    for token in tokens {
        let Ok(CallTarget::External(good)) = vm.resolve_method(assembly, token, &[], &[]) else { continue; };
        let owner = vm.base_type_name(&good.owner).unwrap();
        if owner != GC && owner != SETTINGS { continue; }
        let args: Vec<_> = good.signature.params.iter().map(|p| match p {
            TypeSig::I8 => Value::I64(1), TypeSig::Bool | TypeSig::I4 | TypeSig::ValueType(_) => Value::I32(0),
            _ => Value::Null,
        }).collect();
        for variant in 0..9 {
            let mut bad = good.clone();
            match variant {
                0 => bad.signature.explicit_this = true,
                1 => bad.signature.has_this = true,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.sentinel = Some(0),
                4 => bad.signature.generic_arity = 1,
                5 => bad.method_args.push(TypeHandle::builtin(8)),
                6 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                7 => bad.signature.return_type = if bad.signature.return_type == TypeSig::Void { TypeSig::Object } else { TypeSig::Void },
                _ => {
                    let sig = bad.signature.params.first_mut().unwrap_or(&mut bad.signature.return_type);
                    *sig = match sig {
                        TypeSig::Class(token) => TypeSig::ValueType(*token),
                        TypeSig::ValueType(token) => TypeSig::Class(*token),
                        _ => TypeSig::Pinned(Box::new(sig.clone())),
                    };
                }
            }
            let before = vm.heap.stats(); let accounting = vm.heap.gc_control_stats();
            let result = vm.call_external(&bad, &args);
            assert!(matches!(result, Err(Trap::Error(Error::Unsupported(_) | Error::InvalidProgram(_)))),
                "forged GC shape was not rejected at dispatch/signature validation: {bad:?}: {result:?}");
            assert_eq!(vm.heap.stats(), before); assert_eq!(vm.heap.gc_control_stats(), accounting);
            checked += 1;
        }
    }
    assert!(checked >= 250, "too few real GC signatures tested: {checked}");
}

#[test]
fn gc_control_reserved_headroom_is_released_as_publications_consume_it() {
    let mut heap = Heap::default();
    assert!(heap.start_no_gc_region(200_000, None).unwrap());
    let before = heap.gc_control_stats();
    heap.allocate(ObjectData::String(vec![1u16; 32_768])).unwrap();
    let after = heap.gc_control_stats();
    assert!(after.no_gc_region_active);
    assert!(after.no_gc_reserved_bytes < before.no_gc_reserved_bytes);
    assert!(after.no_gc_region_allocated_bytes >= 65_536);
    assert_eq!(heap.end_no_gc_region().unwrap(), Some(None));
    assert_eq!(heap.gc_control_stats().no_gc_reserved_bytes, 0);
}

#[test]
#[cfg(unity_clr_std_threads)]
fn gc_control_thread_publication_counters_follow_actual_allocation_thread() {
    let mut heap = Heap::default();
    heap.allocate(ObjectData::String(vec![1u16; 10])).unwrap();
    let original = heap.gc_control_stats();
    let heap = std::thread::spawn(move || {
        assert_eq!(heap.gc_control_stats().current_thread_allocated_payload_bytes, 0);
        heap.allocate(ObjectData::String(vec![1u16; 20])).unwrap();
        let stats = heap.gc_control_stats();
        assert_eq!(stats.current_thread_allocated_payload_bytes,
            stats.allocated_payload_bytes - original.allocated_payload_bytes);
        heap
    }).join().unwrap();
    let after = heap.gc_control_stats();
    assert_eq!(after.current_thread_allocated_payload_bytes, original.current_thread_allocated_payload_bytes);
    assert!(after.allocated_payload_bytes > original.allocated_payload_bytes);
}

#[test]
fn gc_control_pause_capability_matches_host_without_blocking_collection() {
    let mut vm = Runtime::new();
    let pause = method(&mut vm, "GetTotalPauseDuration", &[]);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().collections, 1);
    let result = vm.gc_call(&pause, &[]);
    if cfg!(unity_clr_std_clocks) {
        let Some(value) = result.unwrap() else { panic!("missing measured duration") };
        assert!(vm.timespan_ticks(&value).unwrap() >= 0);
        assert!(vm.heap.gc_control_stats().collection_pause_available);
    } else {
        assert!(matches!(vm.public_error(result.unwrap_err()), Error::Managed { type_name, .. }
            if type_name == "System.PlatformNotSupportedException"));
    }
}
