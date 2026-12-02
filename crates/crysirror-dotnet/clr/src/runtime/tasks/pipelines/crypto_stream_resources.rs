use super::*;
use crate::resource_limits::{HeapResourceLimits, ResourceLimits};

#[test]
fn crypto_async_queued_refusal_does_not_consume_the_next_permit() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type(sync::NAME);
    let receiver = Value::Object(vm.new_object(&ty).unwrap());
    let _receiver = roots(&vm, &receiver).unwrap();
    let token = default_token(&mut vm).unwrap();
    let first = semaphore(&mut vm, &receiver, true, token.clone())
        .unwrap()
        .as_object()
        .unwrap();
    assert_eq!(vm.async_status(first).unwrap(), SUCCEEDED);
    let before = vm.resource_usage().unwrap();
    vm.set_resource_limits(ResourceLimits {
        max_queued_pool_work: Some(0),
        ..Default::default()
    })
    .unwrap();
    let failed = semaphore(&mut vm, &receiver, true, token.clone());
    if crate::platform::supports_native_threads() {
        assert!(
            matches!(failed, Err(Trap::Error(Error::ResourceLimit(_)))),
            "{failed:?}"
        );
    } else {
        assert!(
            matches!(failed, Err(Trap::Error(Error::Unsupported(_)))),
            "{failed:?}"
        );
    }
    assert_eq!(vm.resource_usage().unwrap().live_tasks, before.live_tasks);
    semaphore(&mut vm, &receiver, false, Value::Null).unwrap();
    vm.set_resource_limits(ResourceLimits::default()).unwrap();
    let next = semaphore(&mut vm, &receiver, true, token)
        .unwrap()
        .as_object()
        .unwrap();
    assert_eq!(
        vm.async_status(next).unwrap(),
        SUCCEEDED,
        "refused queue entry must not steal a release"
    );
}

#[test]
fn crypto_async_pooled_capacity_is_budgeted_before_allocation() {
    let mut vm = Runtime::new();
    vm.heap
        .set_resource_limits(HeapResourceLimits {
            max_array_elements: Some(31),
            ..Default::default()
        })
        .unwrap();
    let before = vm.heap.resource_usage().unwrap();
    for length in [17, 33, usize::MAX] {
        assert!(matches!(
            rented(&mut vm, length),
            Err(Trap::Error(Error::ResourceLimit(_)))
        ));
        assert_eq!(vm.heap.resource_usage().unwrap(), before);
    }
}

#[test]
fn crypto_async_faulted_task_does_not_retain_discarded_stream_state() {
    for stress in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            ..Default::default()
        });
        let ty = vm.builtin_type(sync::NAME);
        let receiver = Value::Object(vm.new_object(&ty).unwrap());
        let receiver_root = roots(&vm, &receiver).unwrap();
        put(&mut vm, &receiver, sync::FINAL, Value::I32(1)).unwrap();
        let token = default_token(&mut vm).unwrap();
        let mark = vm.transient_roots.len();
        let task = start(
            &mut vm,
            FINAL,
            receiver.clone(),
            Value::Null,
            Value::Null,
            token,
            0,
            0,
            None,
        )
        .unwrap();
        let _task = vm.heap.root(task).unwrap();
        assert_eq!(vm.async_status(task).unwrap(), FAULTED);
        vm.transient_roots.truncate(mark);
        drop(receiver_root);
        vm.collect_garbage().unwrap();
        assert!(
            !vm.heap.is_live(receiver.as_object().unwrap()),
            "completed operation retained its stream (gc_stress={stress})"
        );
        assert_eq!(vm.async_status(task).unwrap(), FAULTED);
    }
}
