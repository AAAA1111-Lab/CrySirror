use super::*;

const CASES: &str = "Dev19ChannelsFixtures.Cases";

fn setup() -> (Runtime, usize, ObjectRef, RootedObject) {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../../tests/fixtures/Dev19ChannelsFixture.dll"
        ))
        .unwrap();
    let channel = vm
        .invoke_static(assembly, CASES, "HostBounded", &[Value::I32(1)])
        .unwrap()
        .unwrap()
        .as_object()
        .unwrap();
    let root = vm.heap.root(channel).unwrap();
    (vm, assembly, channel, root)
}

fn token(vm: &mut Runtime) -> (ObjectRef, Value, RootedObject) {
    let ty = vm.builtin_type("System.Threading.CancellationTokenSource");
    let source = vm.new_object(&ty).unwrap();
    let root = vm.heap.root(source).unwrap();
    let ty = vm.builtin_type("System.Threading.CancellationToken");
    (
        source,
        vm.async_struct(ty, &[(SOURCE, Value::Object(source))]),
        root,
    )
}

fn pending(
    vm: &mut Runtime,
    channel: ObjectRef,
    kind: i32,
    item: Value,
    token: Value,
) -> ObjectRef {
    let value =
        operations::asynchronous(vm, channel, TypeHandle::builtin(8), kind, item, token).unwrap();
    vm.async_get(&value, TASK).unwrap().as_object().unwrap()
}

fn empty_token(vm: &mut Runtime) -> Value {
    vm.async_token_value(&Value::Null).unwrap()
}

#[test]
fn channel_parent_identity_keeps_write_and_read_types_separate() {
    let mut vm = Runtime::new();
    let ty = generic(&mut vm, CHANNEL1, &[TypeHandle::builtin(8)]);
    assert_eq!(
        parents(CHANNEL1, &ty),
        vec![(CHANNEL2, vec![TypeHandle::builtin(8); 2])]
    );
    let ty = generic(&mut vm, ITERATOR, &[TypeHandle::builtin(14)]);
    assert!(parents(ITERATOR, &ty).contains(&(
        "System.Collections.Generic.IAsyncEnumerator`1",
        vec![TypeHandle::builtin(14)]
    )));
}

#[test]
fn channel_execution_budget_is_charged_before_queue_changes() {
    let mut vm = Runtime::new();
    vm.config.max_steps = Some(0);
    assert!(matches!(charge(&mut vm, 1), Err(Error::ResourceLimit(_))));
}

#[test]
fn channel_item_admission_preserves_existing_buffer_and_waits() {
    let (mut vm, _, channel, _root) = setup();
    let token = empty_token(&mut vm);
    let wait = pending(&mut vm, channel, WAIT_READ, Value::Null, token);
    let _wait = vm.heap.root(wait).unwrap();
    vm.collect_garbage().unwrap();
    let before = vm.heap.stats();
    let mut limits = vm.resource_limits();
    limits.heap.max_live_objects = Some(before.live_objects);
    vm.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        operations::write(&mut vm, channel, Value::I32(9)),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(number(&vm, channel, CH_COUNT).unwrap(), 0);
    assert_eq!(vm.async_status(wait).unwrap(), WAITING);
    assert!(link(&vm, channel, CH_WAIT_BASE + WAIT_READ as u32 * 2)
        .unwrap()
        .is_some());
    assert_eq!(vm.queued_pool_resource_count(), 0);
    limits.heap.max_live_objects = None;
    vm.set_resource_limits(limits).unwrap();
    assert!(operations::write(&mut vm, channel, Value::I32(9)).unwrap());
    assert_eq!(vm.async_result(wait, false).unwrap(), Some(Value::I32(1)));
    assert_eq!(
        operations::read(&mut vm, channel, false).unwrap(),
        Some(Value::I32(9))
    );
}

#[test]
fn channel_pending_task_admission_keeps_prior_waiter_and_token_registration() {
    let (mut vm, _, channel, _root) = setup();
    assert!(operations::write(&mut vm, channel, Value::I32(1)).unwrap());
    let (source, token, _source) = token(&mut vm);
    let first = pending(&mut vm, channel, WRITE, Value::I32(2), token.clone());
    let _first = vm.heap.root(first).unwrap();
    vm.collect_garbage().unwrap();
    let before = vm.heap.stats();
    let registrations = vm.async_list(&Value::Object(source), CALLBACKS).unwrap();
    let mut limits = vm.resource_limits();
    limits.max_live_tasks = Some(vm.resource_usage().unwrap().live_tasks);
    vm.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        operations::asynchronous(
            &mut vm,
            channel,
            TypeHandle::builtin(8),
            WRITE,
            Value::I32(3),
            token
        ),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(
        vm.async_list(&Value::Object(source), CALLBACKS).unwrap(),
        registrations
    );
    assert_eq!(number(&vm, channel, CH_COUNT).unwrap(), 1);
    assert_eq!(vm.async_status(first).unwrap(), WAITING);
    vm.collect_garbage().unwrap();
    assert_eq!(vm.heap.stats().live_objects, before.live_objects);
    assert_eq!(
        vm.heap.stats().root_registrations,
        before.root_registrations
    );
    limits.max_live_tasks = None;
    vm.set_resource_limits(limits).unwrap();
    assert_eq!(
        operations::read(&mut vm, channel, false).unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(vm.async_status(first).unwrap(), SUCCEEDED);
    assert_eq!(
        operations::read(&mut vm, channel, false).unwrap(),
        Some(Value::I32(2))
    );
    assert!(vm
        .async_list(&Value::Object(source), CALLBACKS)
        .unwrap()
        .is_empty());
}

#[test]
fn channel_pending_allocation_failures_remove_only_new_cancellation_callbacks() {
    let mut rejected = 0;
    for allowance in 0..7 {
        let (mut vm, _, channel, _root) = setup();
        let (source, token, _source) = token(&mut vm);
        vm.collect_garbage().unwrap();
        let before = vm.heap.stats();
        let mut limits = vm.resource_limits();
        limits.heap.max_live_objects = Some(before.live_objects + allowance);
        vm.set_resource_limits(limits.clone()).unwrap();
        let result = operations::asynchronous(
            &mut vm,
            channel,
            TypeHandle::builtin(8),
            READ,
            Value::Null,
            token.clone(),
        );
        if matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))) {
            rejected += 1;
            assert!(link(&vm, channel, CH_WAIT_BASE).unwrap().is_none());
            assert!(vm
                .async_list(&Value::Object(source), CALLBACKS)
                .unwrap()
                .is_empty());
            limits.heap.max_live_objects = None;
            vm.set_resource_limits(limits).unwrap();
            vm.collect_garbage().unwrap();
            assert_eq!(
                vm.heap.stats().live_objects,
                before.live_objects,
                "allowance={allowance}"
            );
            assert_eq!(
                vm.heap.stats().root_registrations,
                before.root_registrations
            );
            let task = pending(&mut vm, channel, READ, Value::Null, token);
            assert!(operations::write(&mut vm, channel, Value::I32(7)).unwrap());
            assert_eq!(vm.async_result(task, false).unwrap(), Some(Value::I32(7)));
        } else {
            assert!(result.is_ok(), "{result:?}");
        }
    }
    assert!(rejected >= 4);
}

#[test]
fn channel_enumerator_admission_failure_can_retry_without_orphaning_waits() {
    let mut rejected = 0;
    for allowance in 0..10 {
        let (mut vm, assembly, channel, _root) = setup();
        let (source, token, _source) = token(&mut vm);
        let iterator = vm
            .invoke_static(
                assembly,
                CASES,
                "HostReadAll",
                &[Value::Object(channel), token],
            )
            .unwrap()
            .unwrap();
        let _iterator = vm.heap.root(iterator.as_object().unwrap()).unwrap();
        vm.capture_execution_context().unwrap();
        vm.collect_garbage().unwrap();
        let before = vm.heap.stats();
        let mut limits = vm.resource_limits();
        limits.heap.max_live_objects = Some(before.live_objects + allowance);
        vm.set_resource_limits(limits.clone()).unwrap();
        let result = vm.invoke_static(assembly, CASES, "HostMoveNext", &[iterator.clone()]);
        if matches!(result, Err(Error::ResourceLimit(_))) {
            rejected += 1;
            assert!(
                link(&vm, channel, CH_WAIT_BASE + WAIT_READ as u32 * 2)
                    .unwrap()
                    .is_none(),
                "orphan at allowance {allowance}"
            );
            assert!(vm
                .async_list(&Value::Object(source), CALLBACKS)
                .unwrap()
                .is_empty());
            limits.heap.max_live_objects = None;
            vm.set_resource_limits(limits).unwrap();
            vm.collect_garbage().unwrap();
            assert_eq!(
                vm.heap.stats().live_objects,
                before.live_objects,
                "allowance={allowance}"
            );
            let value = vm
                .invoke_static(assembly, CASES, "HostMoveNext", &[iterator])
                .unwrap()
                .unwrap();
            let task = vm.async_get(&value, TASK).unwrap().as_object().unwrap();
            let _task = vm.heap.root(task).unwrap();
            assert!(operations::write(&mut vm, channel, Value::I32(7)).unwrap());
            vm.run_task(task).unwrap();
            assert_eq!(vm.async_result(task, false).unwrap(), Some(Value::I32(1)));
        } else {
            assert!(result.is_ok(), "{result:?}");
        }
    }
    assert!(rejected >= 6);
}

#[test]
fn channel_detached_waiter_releases_channel_and_token_captures() {
    let (mut vm, _, channel, root) = setup();
    let (source, token, source_root) = token(&mut vm);
    let task = pending(&mut vm, channel, READ, Value::Null, token);
    let task_root = vm.heap.root(task).unwrap();
    let waiter = get(&vm, task, CH_KEEPALIVE).unwrap().as_object().unwrap();
    vm.collect_garbage().unwrap();
    assert!(vm.heap.is_live(channel) && vm.heap.is_live(source) && vm.heap.is_live(waiter));
    operations::cancel(&mut vm, waiter).unwrap();
    assert!(vm
        .async_list(&Value::Object(source), CALLBACKS)
        .unwrap()
        .is_empty());
    assert_eq!(get(&vm, task, CH_KEEPALIVE).unwrap(), Value::Null);
    drop(root);
    drop(source_root);
    // The canceled Task legitimately retains its token, while the channel and
    // detached waiter must be collectible even while that Task remains rooted.
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(channel));
    assert!(!vm.heap.is_live(waiter));
    assert!(vm.heap.is_live(source));
    drop(task_root);
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(source));
}

#[test]
fn channel_memberrefs_reject_forged_headers_and_return_types_before_mutation() {
    let (mut vm, assembly, channel, _root) = setup();
    let tokens = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .map(|m| m.token)
        .collect::<Vec<_>>();
    let reader = get(&vm, channel, CH_READER).unwrap();
    let writer = get(&vm, channel, CH_WRITER).unwrap();
    let mut checked = 0;
    for token in tokens {
        let Ok(CallTarget::External(good)) =
            vm.resolve_method(assembly, token, &[TypeHandle::builtin(8)], &[])
        else {
            continue;
        };
        let name = vm.base_type_name(&good.owner).unwrap();
        if good.owner.generic_args != [TypeHandle::builtin(8)] {
            continue;
        }
        let args = match (name.as_str(), good.name.as_str()) {
            (READER, "get_Count") => vec![reader.clone()],
            (WRITER, "TryWrite") => vec![writer.clone(), Value::I32(5)],
            _ => continue,
        };
        for variant in 0..7 {
            let mut bad = good.clone();
            match variant {
                0 => bad.signature.has_this = false,
                1 => bad.signature.explicit_this = true,
                2 => bad.signature.calling_convention = 5,
                3 => bad.signature.generic_arity = 1,
                4 => bad.signature.return_type = TypeSig::String,
                5 => bad.signature.sentinel = Some(0),
                6 => bad.signature.params.push(TypeSig::I4),
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    call(&mut vm, &bad, &args),
                    Some(Err(Trap::Error(Error::Unsupported(_))))
                ),
                "{} variant {variant}",
                good.name
            );
            assert_eq!(number(&vm, channel, CH_COUNT).unwrap(), 0);
            assert_eq!(number(&vm, channel, CH_CLOSED).unwrap(), 0);
            assert_eq!(vm.queued_pool_resource_count(), 0);
            checked += 1;
        }
    }
    assert!(checked >= 14);
}

#[test]
fn channel_dispatch_refusal_does_not_consume_item_or_publish_completion() {
    let (mut vm, _, channel, _root) = setup();
    assert!(operations::write(&mut vm, channel, Value::I32(1)).unwrap());
    let token = empty_token(&mut vm);
    let writer = pending(&mut vm, channel, WRITE, Value::I32(2), token);
    let _writer = vm.heap.root(writer).unwrap();
    let work = vm
        .async_work(ACTION, Value::Null, Value::Null, Value::Null)
        .unwrap();
    put(&mut vm, work, POOL_DISPATCH, Value::I32(1)).unwrap();
    vm.async_add_waiter(writer, work).unwrap();
    let mut limits = vm.resource_limits();
    limits.max_queued_pool_work = Some(0);
    vm.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        operations::read(&mut vm, channel, false),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(
        operations::read(&mut vm, channel, true).unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(vm.async_status(writer).unwrap(), WAITING);
    assert!(matches!(
        operations::complete(&mut vm, channel, Value::Null),
        Err(Trap::Error(Error::ResourceLimit(_)))
    ));
    assert_eq!(number(&vm, channel, CH_CLOSED).unwrap(), 0);
    assert_eq!(vm.async_status(writer).unwrap(), WAITING);
    assert_eq!(vm.queued_pool_resource_count(), 0);
    assert_eq!(vm.pool_resource_worker_count(), 0);
    scheduler::remove_registered_work(&mut vm, &Value::Object(writer), WAITERS, work).unwrap();
    limits.max_queued_pool_work = None;
    vm.set_resource_limits(limits).unwrap();
    assert_eq!(
        operations::read(&mut vm, channel, false).unwrap(),
        Some(Value::I32(1))
    );
    assert_eq!(
        operations::read(&mut vm, channel, false).unwrap(),
        Some(Value::I32(2))
    );
    assert!(operations::complete(&mut vm, channel, Value::Null).unwrap());
}
