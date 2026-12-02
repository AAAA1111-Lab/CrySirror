use super::*;

fn attach(vm: &mut Runtime, parent: ObjectRef, child: ObjectRef) {
    vm.lifecycle_with_current_task(parent, false, |vm| {
        attach_current(vm, child, 4)?;
        Ok(())
    })
    .unwrap();
}

#[test]
fn platform_attachment_children_retain_parent_without_retaining_siblings() {
    let mut vm = Runtime::new();
    let parent = vm.async_new_task(None).unwrap();
    let parent_root = vm.heap.root(parent).unwrap();
    let first = vm.async_new_task(None).unwrap();
    let child_root = vm.heap.root(first).unwrap();
    attach(&mut vm, parent, first);
    let last = vm.async_new_task(None).unwrap();
    let last_root = vm.heap.root(last).unwrap();
    attach(&mut vm, parent, last);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(first).is_ok());
    assert!(vm.heap.get(last).is_ok());
    drop(parent_root);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(parent).is_ok());
    assert!(vm.heap.get(last).is_ok());
    assert!(vm
        .async_complete(parent, SUCCEEDED, Value::I32(37), Value::Null)
        .unwrap());
    assert_eq!(vm.async_status(parent).unwrap(), WAITING_FOR_CHILDREN);
    assert!(!vm
        .async_complete(parent, FAULTED, Value::Null, Value::Null)
        .unwrap());
    vm.async_complete(last, CANCELLED, Value::Null, Value::Null)
        .unwrap();
    drop(last_root);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.async_status(parent).unwrap(), WAITING_FOR_CHILDREN);
    vm.async_complete(first, SUCCEEDED, Value::Null, Value::Null)
        .unwrap();
    vm.collect_garbage().unwrap();
    assert_eq!(vm.async_status(parent).unwrap(), SUCCEEDED);
    assert_eq!(
        vm.async_get(&Value::Object(parent), RESULT).unwrap(),
        Value::I32(37)
    );
    assert_eq!(
        vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)
            .unwrap(),
        0
    );
    assert!(vm.heap.get(last).is_err());
    drop(child_root);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(parent).is_err());
    assert!(vm.heap.get(first).is_err());
    assert!(vm.task_scheduler.active_tasks.is_empty());
}

#[test]
fn platform_attachment_parent_does_not_root_abandoned_children() {
    let mut vm = Runtime::new();
    let parent = vm.async_new_task(None).unwrap();
    let parent_root = vm.heap.root(parent).unwrap();
    let child = vm.async_new_task(None).unwrap();
    attach(&mut vm, parent, child);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(child).is_err());
    vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)
        .unwrap();
    assert_eq!(vm.async_status(parent).unwrap(), WAITING_FOR_CHILDREN);
    assert_eq!(
        vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)
            .unwrap(),
        1
    );
    drop(parent_root);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(parent).is_err());
}

#[test]
fn platform_attachment_deep_completion_uses_no_native_recursion() {
    let mut vm = Runtime::new();
    let top = vm.async_new_task(None).unwrap();
    let _root = vm.heap.root(top).unwrap();
    let mut parent = top;
    for _ in 0..2048 {
        let child = vm.async_new_task(None).unwrap();
        attach(&mut vm, parent, child);
        vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)
            .unwrap();
        assert_eq!(vm.async_status(parent).unwrap(), WAITING_FOR_CHILDREN);
        parent = child;
    }
    let leaf = vm.heap.root(parent).unwrap();
    vm.collect_garbage().unwrap();
    vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)
        .unwrap();
    assert_eq!(vm.async_status(top).unwrap(), SUCCEEDED);
    drop(leaf);
    vm.collect_garbage().unwrap();
    assert!(vm.heap.get(parent).is_err());
    assert!(vm.task_scheduler.active_tasks.is_empty());
}

#[test]
fn platform_attachment_wide_completion_counts_arbitrary_siblings() {
    let mut vm = Runtime::new();
    let parent = vm.async_new_task(None).unwrap();
    let _root = vm.heap.root(parent).unwrap();
    let mut children = Vec::new();
    for _ in 0..512 {
        let child = vm.async_new_task(None).unwrap();
        attach(&mut vm, parent, child);
        children.push(vm.heap.root(child).unwrap());
    }
    vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)
        .unwrap();
    for child in children.iter().step_by(2) {
        vm.async_complete(child.object(), CANCELLED, Value::Null, Value::Null)
            .unwrap();
    }
    vm.collect_garbage().unwrap();
    assert_eq!(vm.async_status(parent).unwrap(), WAITING_FOR_CHILDREN);
    assert_eq!(
        vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)
            .unwrap(),
        256
    );
    for child in children.iter().skip(1).step_by(2).rev() {
        vm.async_complete(child.object(), SUCCEEDED, Value::Null, Value::Null)
            .unwrap();
    }
    assert_eq!(vm.async_status(parent).unwrap(), SUCCEEDED);
    assert_eq!(
        vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)
            .unwrap(),
        0
    );
}

#[test]
fn platform_attachment_rejected_storage_publishes_no_child_edge() {
    let mut vm = Runtime::new();
    let parent = vm.async_new_task(None).unwrap();
    let _parent = vm.heap.root(parent).unwrap();
    let prepared = vm.async_new_task(None).unwrap();
    attach(&mut vm, parent, prepared);
    disregard_child(&mut vm, prepared).unwrap();
    let child = vm.async_new_task(None).unwrap();
    let _child = vm.heap.root(child).unwrap();
    vm.collect_garbage().unwrap();
    let before = vm.heap.resource_usage().unwrap();
    let mut limits = vm.resource_limits();
    limits.heap.max_live_payload_bytes = Some(before.live_payload_bytes);
    vm.set_resource_limits(limits.clone()).unwrap();
    let outcome = vm.lifecycle_with_current_task(parent, false, |vm| {
        attach_current(vm, child, 4)?;
        Ok(())
    });
    assert!(matches!(outcome, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(
        vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)
            .unwrap(),
        0
    );
    assert_eq!(
        vm.async_get(&Value::Object(child), PARENT).unwrap(),
        Value::Null
    );
    assert_eq!(vm.heap.resource_usage().unwrap(), before);
    limits.heap.max_live_payload_bytes = None;
    vm.set_resource_limits(limits).unwrap();
    vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)
        .unwrap();
    assert_eq!(vm.async_status(parent).unwrap(), SUCCEEDED);
}

#[test]
fn platform_attachment_await_error_restores_entire_current_task_stack() {
    let mut vm = Runtime::new();
    let outer = vm.async_new_task(None).unwrap();
    let inner = vm.async_new_task(None).unwrap();
    let _outer = vm.heap.root(outer).unwrap();
    let _inner = vm.heap.root(inner).unwrap();
    let work = vm
        .async_work(MOVE_NEXT, Value::Null, Value::Null, Value::Null)
        .unwrap();
    let _work = vm.heap.root(work).unwrap();
    vm.lifecycle_with_current_task(outer, false, |vm| {
        vm.lifecycle_with_current_task(inner, false, |vm| {
            assert!(execute_await(vm, work, Value::Null, MOVE_NEXT).is_err());
            assert_eq!(current_task(vm), Some(inner));
            assert_eq!(vm.task_scheduler.active_tasks[&vm.thread_id].len(), 2);
            vm.collect_garbage()?;
            assert!(vm.heap.get(outer).is_ok());
            assert!(vm.heap.get(inner).is_ok());
            Ok(())
        })?;
        assert_eq!(current_task(vm), Some(outer));
        Ok(())
    })
    .unwrap();
    assert!(vm.task_scheduler.active_tasks.is_empty());
}

fn fixture_methods(vm: &mut Runtime) -> Vec<ExternalMethod> {
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../../tests/fixtures/TaskAttachmentFixture.dll"
        ))
        .unwrap();
    let members = vm.assembly(assembly).unwrap().member_refs.clone();
    members
        .into_iter()
        .filter_map(
            |member| match vm.resolve_method(assembly, member.token, &[], &[]) {
                Ok(CallTarget::External(method)) => Some(method),
                _ => None,
            },
        )
        .collect()
}

#[test]
fn platform_attachment_factory_admission_failure_releases_parent() {
    // The host queue policy is checked before a worker backend is requested,
    // so its zero-budget failure is the same on native and restricted hosts.
    factory_admission_failure_releases_parent(true);
    if !crate::platform::supports_native_threads() {
        // Exercise unavailable-worker rollback independently, without a queue
        // budget masking the missing backend.
        factory_admission_failure_releases_parent(false);
    }
}

fn factory_admission_failure_releases_parent(zero_queue_budget: bool) {
    let mut vm = Runtime::new();
    let methods = fixture_methods(&mut vm);
    let get_factory = methods
        .iter()
        .find(|m| {
            m.name == "get_Factory"
                && vm.base_type_name(&m.owner).unwrap() == "System.Threading.Tasks.Task"
        })
        .unwrap();
    let factory = vm.task_call(get_factory, &[]).unwrap().unwrap();
    let start = methods
        .iter()
        .find(|m| {
            m.name == "StartNew"
                && m.signature.generic_arity == 0
                && vm.external_key(m).unwrap().parameter_types
                    == [
                        "System.Action",
                        "System.Threading.Tasks.TaskCreationOptions",
                    ]
        })
        .unwrap();
    vm.lifecycle_default_scheduler().unwrap();
    vm.capture_execution_context().unwrap();
    let parent = vm.async_new_task(None).unwrap();
    let _parent = vm.heap.root(parent).unwrap();
    let ty = vm.builtin_type("System.Action");
    let callback = vm
        .heap
        .allocate(ObjectData::Delegate {
            ty,
            invocations: vec![],
        })
        .unwrap();
    let _callback = vm.heap.root(callback).unwrap();
    let mut limits = vm.resource_limits();
    limits.max_queued_pool_work = zero_queue_budget.then_some(0);
    vm.set_resource_limits(limits).unwrap();
    vm.collect_garbage().unwrap();
    let before = vm.heap.stats();
    vm.lifecycle_with_current_task(parent, false, |vm| {
        let result = vm.task_call(start, &[factory, Value::Object(callback), Value::I32(4)]);
        if zero_queue_budget {
            assert!(
                matches!(&result, Err(Trap::Error(Error::ResourceLimit(message)))
                    if message == "host resource policy queued pool work: requested 1, limit 0"),
                "zero queue budget must reject before worker admission: {result:?}"
            );
        } else {
            assert!(!crate::platform::supports_native_threads());
            assert!(
                matches!(&result, Err(Trap::Error(Error::Unsupported(message)))
                    if message.starts_with("native managed threads has no enabled host backend for ")),
                "unavailable worker backend must reject without a queue budget: {result:?}"
            );
        }
        assert_eq!(vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)?, 0);
        vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)?;
        Ok(())
    })
    .unwrap();
    assert_eq!(vm.async_status(parent).unwrap(), SUCCEEDED);
    assert!(vm.task_scheduler.active_tasks.is_empty());
    assert_eq!(vm.queued_pool_resource_count(), 0);
    assert_eq!(vm.pool_resource_worker_count(), 0);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, before.live_objects);
    assert_eq!(
        vm.heap.stats().root_registrations,
        before.root_registrations
    );
}

#[test]
fn platform_attachment_tcs_signatures_validate_before_mutation() {
    let mut vm = Runtime::new();
    let methods = fixture_methods(&mut vm);
    let ctor = methods
        .into_iter()
        .find(|m| {
            m.name == ".ctor"
                && vm.base_type_name(&m.owner).unwrap()
                    == "System.Threading.Tasks.TaskCompletionSource`1"
                && vm.external_key(m).unwrap().parameter_types
                    == [
                        "System.Object",
                        "System.Threading.Tasks.TaskCreationOptions",
                    ]
                && m.owner.generic_args == [TypeHandle::builtin(8)]
        })
        .unwrap();
    let receiver = vm.new_object(&ctor.owner).unwrap();
    let _receiver = vm.heap.root(receiver).unwrap();
    let parent = vm.async_new_task(None).unwrap();
    let _parent = vm.heap.root(parent).unwrap();
    vm.lifecycle_with_current_task(parent, false, |vm| {
        for variation in 0..9 {
            let mut bad = ctor.clone();
            match variation {
                0 => bad.signature.has_this = false,
                1 => bad.signature.explicit_this = true,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.generic_arity = 1,
                4 => bad.method_args.push(TypeHandle::builtin(8)),
                5 => bad.signature.return_type = TypeSig::String,
                6 => bad.signature.sentinel = Some(0),
                7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
                8 => bad.signature.params[1] = TypeSig::String,
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    vm.task_call(&bad, &[Value::Object(receiver), Value::Null, Value::Null]),
                    Err(Trap::Error(Error::Unsupported(_)))
                ),
                "variation {variation}"
            );
            let ObjectData::Instance { fields, .. } = vm.heap.get(receiver)? else {
                unreachable!()
            };
            assert!(fields.is_empty());
            assert_eq!(vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)?, 0);
        }
        Ok(())
    })
    .unwrap();
}

#[test]
fn platform_attachment_tcs_receiver_admission_leaves_no_attached_promise() {
    let mut vm = Runtime::new();
    let methods = fixture_methods(&mut vm);
    let ctor = methods
        .into_iter()
        .find(|m| {
            m.name == ".ctor"
                && vm.base_type_name(&m.owner).unwrap()
                    == "System.Threading.Tasks.TaskCompletionSource`1"
                && vm.external_key(m).unwrap().parameter_types
                    == [
                        "System.Object",
                        "System.Threading.Tasks.TaskCreationOptions",
                    ]
                && m.owner.generic_args == [TypeHandle::builtin(8)]
        })
        .unwrap();
    let receiver = vm.new_object(&ctor.owner).unwrap();
    let _receiver = vm.heap.root(receiver).unwrap();
    // Make the receiver the largest object. The newly reserved publication
    // fields, rather than creating the small promise, must reject admission.
    for token in 1..=64 {
        vm.async_set(&Value::Object(receiver), token, Value::I32(0))
            .unwrap();
    }
    let parent = vm.async_new_task(None).unwrap();
    let _parent = vm.heap.root(parent).unwrap();
    vm.collect_garbage().unwrap();
    let before = vm.heap.stats();
    let mut limits = vm.resource_limits();
    limits.heap.max_object_payload_bytes = Some(
        vm.heap
            .resource_usage()
            .unwrap()
            .largest_object_payload_bytes,
    );
    vm.set_resource_limits(limits).unwrap();
    vm.lifecycle_with_current_task(parent, false, |vm| {
        let outcome = vm.task_call(&ctor, &[Value::Object(receiver), Value::Null, Value::I32(4)]);
        assert!(matches!(outcome, Err(Trap::Error(Error::ResourceLimit(ref message))) if message.contains("single managed payload")));
        assert_eq!(vm.async_i32(&Value::Object(parent), CHILD_COUNT, 0)?, 0);
        assert_eq!(vm.async_get(&Value::Object(receiver), TASK)?, Value::Null);
        vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)?;
        Ok(())
    }).unwrap();
    vm.collect_garbage().unwrap();
    assert_eq!(vm.async_status(parent).unwrap(), SUCCEEDED);
    assert_eq!(vm.heap.stats().live_objects, before.live_objects);
}
