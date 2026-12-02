use super::*;
const CASES: &str = "Dev19PipelinesFixtures.Cases";
fn setup(default_scheduler: bool) -> (Runtime, usize, Value, Vec<RootedObject>) {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../../../tests/fixtures/Dev19PipelinesFixture.dll"
        ))
        .unwrap();
    let pipe = vm
        .invoke_static(
            assembly,
            CASES,
            if default_scheduler {
                "HostDefaultPipe"
            } else {
                "HostInlinePipe"
            },
            &[],
        )
        .unwrap()
        .unwrap();
    let roots = roots(&vm, &pipe).unwrap();
    (vm, assembly, pipe, roots)
}
fn call(vm: &mut Runtime, assembly: usize, name: &str, args: &[Value]) -> Result<Option<Value>> {
    vm.invoke_static(assembly, CASES, name, args)
}
fn token(vm: &mut Runtime) -> (Value, Value, Vec<RootedObject>) {
    let ty = vm.builtin_type("System.Threading.CancellationTokenSource");
    let source = Value::Object(vm.new_object(&ty).unwrap());
    let roots = roots(vm, &source).unwrap();
    let ty = vm.builtin_type("System.Threading.CancellationToken");
    let token = vm.async_struct(ty, &[(SOURCE, source.clone())]);
    (source, token, roots)
}
fn empty_token(vm: &mut Runtime) -> Value {
    vm.async_token_value(&Value::Null).unwrap()
}

#[test]
fn pipe_public_signature_guards_reject_before_reserving_storage() {
    let (mut vm, assembly, pipe, _root) = setup(false);
    let writer = get(&vm, &pipe, P_WRITER).unwrap();
    let owner = vm.builtin_type(WRITER);
    for signature in [
        MethodSig {
            has_this: true,
            explicit_this: false,
            calling_convention: 0,
            generic_arity: 0,
            params: vec![TypeSig::I4],
            return_type: TypeSig::I4,
            sentinel: None,
        },
        MethodSig {
            has_this: false,
            explicit_this: false,
            calling_convention: 0,
            generic_arity: 0,
            params: vec![TypeSig::I4],
            return_type: TypeSig::Void,
            sentinel: None,
        },
        MethodSig {
            has_this: true,
            explicit_this: false,
            calling_convention: 0,
            generic_arity: 1,
            params: vec![TypeSig::I4],
            return_type: TypeSig::I4,
            sentinel: None,
        },
    ] {
        let method = ExternalMethod {
            owner: owner.clone(),
            name: "GetMemory".into(),
            signature,
            assembly,
            method_args: vec![],
            method_token: None,
        };
        assert!(matches!(
            super::super::call(&mut vm, &method, &[writer.clone(), Value::I32(1)]),
            Some(Err(Trap::Error(Error::Unsupported(_))))
        ));
        assert_eq!(get(&vm, &pipe, P_HEAD).unwrap(), Value::Null);
        assert_eq!(wide(&vm, &pipe, P_ADVANCED).unwrap(), 0);
    }
}

#[test]
fn pipe_pending_registration_allocation_failure_rolls_back_and_retries() {
    let mut rejections = 0;
    for allowance in 0..5 {
        let (mut vm, assembly, pipe, _pipe) = setup(false);
        let (source, token, _source) = token(&mut vm);
        vm.collect_garbage().unwrap();
        let before = vm.heap.stats();
        let mut limits = vm.resource_limits();
        limits.heap.max_live_objects = Some(before.live_objects + allowance);
        vm.set_resource_limits(limits.clone()).unwrap();
        let outcome = call(
            &mut vm,
            assembly,
            "HostRead",
            &[pipe.clone(), token.clone()],
        );
        if matches!(outcome, Err(Error::ResourceLimit(_))) {
            rejections += 1;
            assert_eq!(get(&vm, &pipe, P_READ_OP).unwrap(), Value::Null);
            assert!(vm.async_list(&source, CALLBACKS).unwrap().is_empty());
            limits.heap.max_live_objects = None;
            vm.set_resource_limits(limits).unwrap();
            vm.collect_garbage().unwrap();
            assert_eq!(
                vm.heap.stats().live_objects,
                before.live_objects,
                "allowance={allowance}"
            );
            let read = call(&mut vm, assembly, "HostRead", &[pipe.clone(), token])
                .unwrap()
                .unwrap();
            let ty = vm.value_type(&read).unwrap();
            assert_eq!(vm.value_source_status(&read, &ty).unwrap(), 0);
            vm.async_cancel_source(source.as_object().unwrap(), false)
                .unwrap();
            assert_eq!(vm.value_source_status(&read, &ty).unwrap(), 1);
            assert!(vm.value_source_result(&read, &ty).is_err());
            assert_eq!(get(&vm, &pipe, P_READ_OP).unwrap(), Value::Null);
            assert!(vm.async_list(&source, CALLBACKS).unwrap().is_empty());
        } else {
            assert!(outcome.is_ok(), "{outcome:?}");
        }
    }
    assert!(rejections >= 3);
}

#[test]
fn pipe_segment_admission_preserves_existing_tail_and_pending_read() {
    let mut rejections = 0;
    for allowance in 0..3 {
        let (mut vm, assembly, pipe, _pipe) = setup(false);
        call(
            &mut vm,
            assembly,
            "HostGetMemory",
            &[pipe.clone(), Value::I32(1)],
        )
        .unwrap();
        call(
            &mut vm,
            assembly,
            "HostAdvance",
            &[pipe.clone(), Value::I32(1)],
        )
        .unwrap();
        let token = empty_token(&mut vm);
        let read = call(&mut vm, assembly, "HostRead", &[pipe.clone(), token])
            .unwrap()
            .unwrap();
        let ty = vm.value_type(&read).unwrap();
        let tail = get(&vm, &pipe, P_TAIL).unwrap();
        let owner = get(&vm, &tail, S_OWNER).unwrap();
        vm.collect_garbage().unwrap();
        let before = vm.heap.stats();
        let mut limits = vm.resource_limits();
        limits.heap.max_live_objects = Some(before.live_objects + allowance);
        vm.set_resource_limits(limits.clone()).unwrap();
        let outcome = call(
            &mut vm,
            assembly,
            "HostGetMemory",
            &[pipe.clone(), Value::I32(128)],
        );
        if matches!(outcome, Err(Error::ResourceLimit(_))) {
            rejections += 1;
            assert_eq!(get(&vm, &pipe, P_TAIL).unwrap(), tail);
            assert_eq!(get(&vm, &tail, S_OWNER).unwrap(), owner);
            assert_eq!(wide(&vm, &pipe, P_ADVANCED).unwrap(), 1);
            assert_eq!(wide(&vm, &pipe, P_COMMITTED).unwrap(), 0);
            assert_eq!(vm.value_source_status(&read, &ty).unwrap(), 0);
            limits.heap.max_live_objects = None;
            vm.set_resource_limits(limits).unwrap();
            vm.collect_garbage().unwrap();
            assert_eq!(
                vm.heap.stats().live_objects,
                before.live_objects,
                "allowance={allowance}"
            );
            let memory = call(
                &mut vm,
                assembly,
                "HostGetMemory",
                &[pipe.clone(), Value::I32(128)],
            )
            .unwrap()
            .unwrap();
            assert!(vm.memory_parts(&memory).unwrap().3 >= 128);
            call(&mut vm, assembly, "HostFlush", std::slice::from_ref(&pipe)).unwrap();
            assert_eq!(
                call(&mut vm, assembly, "HostTakeRead", &[read]).unwrap(),
                Some(Value::I32(1))
            );
        } else {
            assert!(outcome.is_ok(), "{outcome:?}");
        }
    }
    assert_eq!(rejections, 3);
}

#[cfg(not(feature = "single-threaded"))]
#[test]
fn pipe_pool_queue_rejection_does_not_publish_a_flush() {
    let (mut vm, assembly, pipe, _pipe) = setup(true);
    let task = call(
        &mut vm,
        assembly,
        "HostReadTask",
        std::slice::from_ref(&pipe),
    )
    .unwrap()
    .unwrap();
    let _task = roots(&vm, &task).unwrap();
    call(
        &mut vm,
        assembly,
        "HostGetMemory",
        &[pipe.clone(), Value::I32(1)],
    )
    .unwrap();
    call(
        &mut vm,
        assembly,
        "HostAdvance",
        &[pipe.clone(), Value::I32(1)],
    )
    .unwrap();
    let mut limits = vm.resource_limits();
    limits.max_queued_pool_work = Some(0);
    vm.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        call(&mut vm, assembly, "HostFlush", std::slice::from_ref(&pipe)),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(wide(&vm, &pipe, P_COMMITTED).unwrap(), 0);
    assert_eq!(wide(&vm, &pipe, P_ADVANCED).unwrap(), 1);
    assert_eq!(vm.async_status(task.as_object().unwrap()).unwrap(), WAITING);
    assert_eq!(vm.queued_pool_resource_count(), 0);
    limits.max_queued_pool_work = None;
    vm.set_resource_limits(limits).unwrap();
    call(&mut vm, assembly, "HostFlush", std::slice::from_ref(&pipe)).unwrap();
    let result = vm
        .async_result(task.as_object().unwrap(), false)
        .unwrap()
        .unwrap();
    let sequence = get(&vm, &result, R_BUFFER).unwrap();
    assert_eq!(vm.sequence_length(&sequence).unwrap(), 1);
}

#[cfg(not(feature = "single-threaded"))]
#[test]
fn pipe_completion_admits_pending_read_and_callback_batch_together() {
    let (mut vm, assembly, pipe, _pipe) = setup(true);
    let task = call(
        &mut vm,
        assembly,
        "HostReadTask",
        std::slice::from_ref(&pipe),
    )
    .unwrap()
    .unwrap();
    let _task = roots(&vm, &task).unwrap();
    call(
        &mut vm,
        assembly,
        "HostRegisterCompleted",
        std::slice::from_ref(&pipe),
    )
    .unwrap();
    let mut limits = vm.resource_limits();
    limits.max_queued_pool_work = Some(1);
    vm.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        call(
            &mut vm,
            assembly,
            "HostCompleteWriter",
            std::slice::from_ref(&pipe)
        ),
        Err(Error::ResourceLimit(_))
    ));
    assert_eq!(number(&vm, &pipe, P_WRITER_DONE).unwrap(), 0);
    assert_eq!(vm.async_status(task.as_object().unwrap()).unwrap(), WAITING);
    assert!(!matches!(
        get(&vm, &pipe, completions::ON_WRITER).unwrap(),
        Value::Null
    ));
    assert_eq!(vm.queued_pool_resource_count(), 0);
    limits.max_queued_pool_work = None;
    vm.set_resource_limits(limits).unwrap();
    call(
        &mut vm,
        assembly,
        "HostCompleteWriter",
        std::slice::from_ref(&pipe),
    )
    .unwrap();
    let result = vm
        .async_result(task.as_object().unwrap(), false)
        .unwrap()
        .unwrap();
    assert_eq!(number(&vm, &result, R_COMPLETE).unwrap(), 1);
}

#[test]
fn pipe_reset_rejects_old_source_without_detaching_new_waiter() {
    let (mut vm, assembly, pipe, _pipe) = setup(false);
    let token = empty_token(&mut vm);
    let old = call(
        &mut vm,
        assembly,
        "HostRead",
        &[pipe.clone(), token.clone()],
    )
    .unwrap()
    .unwrap();
    let _old = roots(&vm, &old).unwrap();
    call(&mut vm, assembly, "HostFinish", std::slice::from_ref(&pipe)).unwrap();
    call(&mut vm, assembly, "HostReset", std::slice::from_ref(&pipe)).unwrap();
    let current = call(&mut vm, assembly, "HostRead", &[pipe.clone(), token])
        .unwrap()
        .unwrap();
    let pending = get(&vm, &pipe, P_READ_OP).unwrap();
    let ty = vm.value_type(&old).unwrap();
    let error = vm.value_source_result(&old, &ty).unwrap_err();
    assert!(vm
        .public_error(error)
        .to_string()
        .contains("already been consumed"));
    assert_eq!(get(&vm, &pipe, P_READ_OP).unwrap(), pending);
    assert_eq!(vm.value_source_status(&current, &ty).unwrap(), 0);
}

#[test]
fn pipe_pending_source_preserves_buffer_across_gc_and_cancellation_cleanup() {
    let (mut vm, assembly, pipe, _pipe) = setup(false);
    let (source, token, _source) = token(&mut vm);
    let read = call(&mut vm, assembly, "HostRead", &[pipe.clone(), token])
        .unwrap()
        .unwrap();
    let _read = roots(&vm, &read).unwrap();
    let ty = vm.value_type(&read).unwrap();
    call(
        &mut vm,
        assembly,
        "HostGetMemory",
        &[pipe.clone(), Value::I32(2)],
    )
    .unwrap();
    call(
        &mut vm,
        assembly,
        "HostAdvance",
        &[pipe.clone(), Value::I32(2)],
    )
    .unwrap();
    vm.collect_garbage().unwrap();
    vm.async_cancel_source(source.as_object().unwrap(), false)
        .unwrap();
    assert!(vm.value_source_result(&read, &ty).is_err());
    assert!(vm.async_list(&source, CALLBACKS).unwrap().is_empty());
    assert_eq!(wide(&vm, &pipe, P_ADVANCED).unwrap(), 2);
    assert_eq!(wide(&vm, &pipe, P_COMMITTED).unwrap(), 0);
    call(&mut vm, assembly, "HostFlush", std::slice::from_ref(&pipe)).unwrap();
    let token = empty_token(&mut vm);
    let next = call(&mut vm, assembly, "HostRead", &[pipe, token])
        .unwrap()
        .unwrap();
    let result = vm.async_value_task_result(&next, &ty).unwrap().unwrap();
    let sequence = get(&vm, &result, R_BUFFER).unwrap();
    assert_eq!(vm.sequence_length(&sequence).unwrap(), 2);
}
