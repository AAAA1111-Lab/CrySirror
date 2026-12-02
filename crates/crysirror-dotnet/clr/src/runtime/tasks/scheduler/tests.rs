use super::*;

fn continuation_method(vm: &mut Runtime) -> ExternalMethod {
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../../tests/fixtures/TaskSchedulerFixture.dll"
        ))
        .unwrap();
    let members = vm.assembly(assembly).unwrap().member_refs.clone();
    for member in members {
        let Ok(CallTarget::External(method)) = vm.resolve_method(assembly, member.token, &[], &[])
        else {
            continue;
        };
        if method.name != "ContinueWith" || method.signature.generic_arity != 0 {
            continue;
        }
        let Ok(key) = vm.external_key(&method) else {
            continue;
        };
        if key.type_name == "System.Threading.Tasks.Task"
            && key.parameter_types
                == [
                    "System.Action`1[System.Threading.Tasks.Task]",
                    "System.Threading.CancellationToken",
                    "System.Threading.Tasks.TaskContinuationOptions",
                    "System.Threading.Tasks.TaskScheduler",
                ]
        {
            return method;
        }
    }
    panic!("missing direct continuation member reference");
}

#[test]
fn platform_scheduler_continuation_admission_releases_parent_and_callbacks() {
    // Refuse each allocation through creation of the antecedent waiter array.
    // This exercises failures both before and after CTS callback publication.
    for (allowance, complete_antecedent) in (0..6).map(|n| (Some(n), false)).chain([(None, true)]) {
        let mut vm = Runtime::new();
        let method = continuation_method(&mut vm);
        let scheduler = vm.lifecycle_default_scheduler().unwrap();
        vm.capture_execution_context().unwrap();
        let parent = vm.async_new_task(None).unwrap();
        let _parent = vm.heap.root(parent).unwrap();
        let antecedent = vm.async_new_task(None).unwrap();
        let _antecedent = vm.heap.root(antecedent).unwrap();
        if complete_antecedent {
            vm.async_complete(antecedent, SUCCEEDED, Value::Null, Value::Null)
                .unwrap();
        }
        let task_type = vm.async_task_type(None);
        let mut callback_type = vm.builtin_type("System.Action`1");
        callback_type.generic_args = vec![task_type];
        let callback = vm
            .heap
            .allocate(ObjectData::Delegate {
                ty: callback_type,
                invocations: vec![],
            })
            .unwrap();
        let _callback = vm.heap.root(callback).unwrap();
        let source_type = vm.builtin_type("System.Threading.CancellationTokenSource");
        let source = vm.new_object(&source_type).unwrap();
        let _source = vm.heap.root(source).unwrap();
        let token_type = vm.builtin_type("System.Threading.CancellationToken");
        let token = vm.async_struct(token_type, &[(SOURCE, Value::Object(source))]);
        vm.collect_garbage().unwrap();
        let before = vm.heap.stats();
        let baseline_limits = vm.resource_limits();
        let mut limited = baseline_limits.clone();
        limited.heap.max_live_objects = allowance.map(|n| before.live_objects + n);
        limited.max_queued_pool_work = complete_antecedent.then_some(0);
        vm.set_resource_limits(limited).unwrap();
        vm.lifecycle_with_current_task(parent, false, |vm| {
            let outcome = continue_with(vm, &method, &[
                Value::Object(antecedent), Value::Object(callback), token,
                Value::I32(4), Value::Object(scheduler),
            ]);
            assert!(matches!(&outcome, Err(Trap::Error(Error::ResourceLimit(message)))
                if message.contains(if complete_antecedent {"queued pool work"} else {"live managed objects"})),
                "allowance={allowance:?}/complete={complete_antecedent}: {outcome:?}");
            vm.set_resource_limits(baseline_limits).unwrap();
            assert!(vm.async_list(&Value::Object(source), CALLBACKS)?.is_empty());
            assert!(vm.async_list(&Value::Object(antecedent), WAITERS)?.is_empty());
            vm.async_complete(parent, SUCCEEDED, Value::Null, Value::Null)?;
            assert_eq!(vm.async_status(parent)?, SUCCEEDED, "no inaccessible attached child");
            Ok(())
        }).unwrap();
        assert!(vm.task_scheduler.active_tasks.is_empty());
        assert_eq!(vm.queued_pool_resource_count(), 0);
        assert_eq!(vm.pool_resource_worker_count(), 0);
        vm.collect_garbage().unwrap();
        assert_eq!(
            vm.heap.stats().live_objects,
            before.live_objects,
            "allowance={allowance:?}"
        );
        assert_eq!(
            vm.heap.stats().root_registrations,
            before.root_registrations,
            "allowance={allowance:?}"
        );
    }
}

#[test]
fn platform_scheduler_identity_exhaustion_does_not_wrap_or_publish() {
    let mut vm = Runtime::new();
    let default = vm.lifecycle_default_scheduler().unwrap();
    assert_eq!(scheduler_id(&mut vm, default).unwrap(), 1);
    let ty = vm.builtin_type("System.Threading.Tasks.TaskScheduler");
    let scheduler = vm.new_object(&ty).unwrap();
    let _scheduler = vm.heap.root(scheduler).unwrap();
    vm.task_scheduler.next_scheduler_id = i32::MAX;
    assert!(
        matches!(scheduler_id(&mut vm, scheduler), Err(Error::ResourceLimit(message))
        if message == "TaskScheduler ID space exhausted")
    );
    assert_eq!(vm.task_scheduler.next_scheduler_id, i32::MAX);
    assert_eq!(
        vm.async_i32(&Value::Object(scheduler), SCHEDULER_ID, 0)
            .unwrap(),
        0
    );
    assert_eq!(scheduler_id(&mut vm, default).unwrap(), 1);
}

#[test]
fn platform_scheduler_managed_execution_needs_no_native_workers() {
    for stress in [false, true] {
        for (bytes, owner, method) in [
            (
                &include_bytes!("../../../../tests/fixtures/TaskSchedulerFixture.dll")[..],
                "TaskSchedulerFixtures.Cases",
                "PlatformManagedSchedulerExecution",
            ),
            (
                &include_bytes!("../../../../tests/fixtures/TaskSchedulerDebugFixture.dll")[..],
                "TaskSchedulerFixtures.Cases",
                "PlatformManagedSchedulerExecution",
            ),
            (
                &include_bytes!("../../../../tests/fixtures/TaskSchedulerSourceFixture.dll")[..],
                "TaskSchedulerSourceFixtures.Cases",
                "PlatformSourceSchedulerCompletion",
            ),
            (
                &include_bytes!("../../../../tests/fixtures/TaskSchedulerSourceDebugFixture.dll")[..],
                "TaskSchedulerSourceFixtures.Cases",
                "PlatformSourceSchedulerCompletion",
            ),
        ] {
            let mut vm = Runtime::with_config(RuntimeConfig {
                gc_stress: stress,
                ..RuntimeConfig::default()
            });
            let assembly = vm.load_assembly(bytes).unwrap();
            assert_eq!(
                vm.invoke_static(assembly, owner, method, &[]).unwrap(),
                Some(Value::I32(1)),
                "{method}/stress={stress}"
            );
            assert!(vm.task_scheduler.active_tasks.is_empty());
            assert_eq!(vm.queued_pool_resource_count(), 0);
            assert_eq!(vm.pool_resource_worker_count(), 0);
        }
    }
}

#[test]
fn platform_scheduler_continuation_signature_validation_precedes_mutation() {
    let mut vm = Runtime::new();
    let method = continuation_method(&mut vm);
    let antecedent = vm.async_new_task(None).unwrap();
    let _root = vm.heap.root(antecedent).unwrap();
    let token = vm.async_token_value(&Value::Null).unwrap();
    let args = [
        Value::Object(antecedent),
        Value::Null,
        token,
        Value::I32(4),
        Value::Null,
    ];
    let before = vm.heap.stats();
    for variation in 0..9 {
        let mut bad = method.clone();
        match variation {
            0 => bad.signature.has_this = false,
            1 => bad.signature.explicit_this = true,
            2 => bad.signature.calling_convention = 5,
            3 => bad.signature.generic_arity = 1,
            4 => bad.method_args.push(TypeHandle::builtin(8)),
            5 => bad.signature.return_type = TypeSig::String,
            6 => bad.signature.sentinel = Some(0),
            7 => bad.owner.generic_args.push(TypeHandle::builtin(8)),
            8 => bad.signature.params.push(TypeSig::I4),
            _ => unreachable!(),
        }
        let result = continue_with(&mut vm, &bad, &args);
        assert!(
            matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
            "variation={variation}: {result:?}"
        );
        assert!(vm
            .async_list(&Value::Object(antecedent), WAITERS)
            .unwrap()
            .is_empty());
        assert_eq!(vm.heap.stats().live_objects, before.live_objects);
        assert_eq!(
            vm.heap.stats().root_registrations,
            before.root_registrations
        );
        assert!(vm.task_scheduler.active_tasks.is_empty());
        assert_eq!(vm.queued_pool_resource_count(), 0);
    }
}
