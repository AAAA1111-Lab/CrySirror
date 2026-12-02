use super::*;
const CASES: &str = "Dev20PipelinesAdaptersFixtures.Cases";
fn setup() -> (Runtime, usize) {
    let mut vm = Runtime::new();
    let assembly = vm
        .load_assembly(include_bytes!(
            "../../../../../tests/fixtures/Dev20PipelinesAdaptersFixture.dll"
        ))
        .unwrap();
    (vm, assembly)
}
fn call(vm: &mut Runtime, assembly: usize, name: &str, args: &[Value]) -> Result<Value> {
    vm.invoke_static(assembly, CASES, name, args)
        .map(|value| value.unwrap_or(Value::Null))
}
fn cancellation(vm: &mut Runtime) -> (Value, Value, Vec<RootedObject>) {
    let ty = vm.builtin_type("System.Threading.CancellationTokenSource");
    let source = Value::Object(vm.new_object(&ty).unwrap());
    let roots = roots(vm, &source).unwrap();
    let ty = base::token_type(vm);
    let token = vm.async_struct(ty, &[(SOURCE, source.clone())]);
    (source, token, roots)
}
#[test]
fn pipe_adapter_signature_guards_precede_stream_or_pool_access() {
    let (mut vm, assembly) = setup();
    let refs: Vec<_> = vm
        .assembly(assembly)
        .unwrap()
        .member_refs
        .iter()
        .map(|r| r.token)
        .collect();
    let mut checked = 0;
    for token in refs {
        let Ok(CallTarget::External(good)) = vm.resolve_method(assembly, token, &[], &[]) else {
            continue;
        };
        let name = vm.base_type_name(&good.owner).unwrap();
        if !matches!(name.as_str(), READER | WRITER)
            || !matches!(
                good.name.as_str(),
                "Create" | "AsStream" | "CopyToAsync" | "ReadAtLeastAsync"
            )
        {
            continue;
        }
        let receiver = if name == READER {
            let ty = sequence_type(&mut vm);
            let sequence = vm.default_value(&ty).unwrap();
            sequence_reader::create(&mut vm, sequence).unwrap()
        } else {
            let ty = vm.builtin_type(WRITER);
            object(&mut vm, ty, &[]).unwrap()
        };
        let _receiver = roots(&vm, &receiver).unwrap();
        let mut arguments = if good.signature.has_this {
            vec![receiver.clone()]
        } else {
            vec![]
        };
        arguments.resize(
            good.signature.params.len() + usize::from(good.signature.has_this),
            Value::Null,
        );
        let before = vm.heap.get(receiver.as_object().unwrap()).unwrap().clone();
        for variant in 0..6 {
            let mut bad = good.clone();
            match variant {
                0 => bad.signature.explicit_this = true,
                1 => bad.signature.calling_convention = 5,
                2 => bad.signature.return_type = TypeSig::String,
                3 => bad.signature.generic_arity = 1,
                4 => bad.signature.sentinel = Some(0),
                _ => bad.signature.params.push(TypeSig::I4),
            }
            let result = super::super::call(&mut vm, &bad, &arguments);
            assert!(
                matches!(result, Some(Err(Trap::Error(Error::Unsupported(_))))),
                "{good:?} variant {variant}: {result:?}"
            );
            assert_eq!(
                format!("{before:?}"),
                format!("{:?}", vm.heap.get(receiver.as_object().unwrap()).unwrap())
            );
            assert_eq!(vm.queued_pool_resource_count(), 0);
        }
        checked += 1;
    }
    assert!(checked >= 7, "only {checked} public Pipe descriptors found");
}
#[test]
fn pipe_adapter_read_admission_failure_does_not_invoke_stream() {
    let (mut vm, assembly) = setup();
    let stream = call(&mut vm, assembly, "HostControlled", &[]).unwrap();
    let _stream = roots(&vm, &stream).unwrap();
    let reader = call(&mut vm, assembly, "HostReader", &[stream.clone()]).unwrap();
    let _reader = roots(&vm, &reader).unwrap();
    let token = default_token(&mut vm).unwrap();
    vm.collect_garbage().unwrap();
    let mut limits = vm.resource_limits();
    limits.heap.max_live_objects = Some(vm.heap.stats().live_objects);
    vm.set_resource_limits(limits.clone()).unwrap();
    assert!(matches!(
        call(
            &mut vm,
            assembly,
            "HostRead",
            &[reader.clone(), token.clone()]
        ),
        Err(Error::ResourceLimit(_))
    ));
    limits.heap.max_live_objects = None;
    vm.set_resource_limits(limits).unwrap();
    assert_eq!(
        call(&mut vm, assembly, "HostReadCalls", &[stream.clone()]).unwrap(),
        Value::I32(0)
    );
    let read = call(&mut vm, assembly, "HostRead", &[reader, token]).unwrap();
    let _read = roots(&vm, &read).unwrap();
    let task = get(&vm, &read, TASK).unwrap().as_object().unwrap();
    assert!(vm.async_status(task).unwrap() < SUCCEEDED);
    vm.collect_garbage().unwrap();
    call(&mut vm, assembly, "HostFinishRead", &[stream]).unwrap();
    let result = vm.async_result(task, false).unwrap().unwrap();
    assert_eq!(
        vm.sequence_length(&get(&vm, &result, R_BUFFER).unwrap())
            .unwrap(),
        3
    );
}
#[test]
fn pipe_adapter_cancel_registration_failure_removes_only_its_node() {
    let mut rejected = 0;
    for allowance in 0..16 {
        let (mut vm, assembly) = setup();
        let stream = call(&mut vm, assembly, "HostControlled", &[]).unwrap();
        let _stream = roots(&vm, &stream).unwrap();
        let reader = call(&mut vm, assembly, "HostReader", &[stream]).unwrap();
        let _reader = roots(&vm, &reader).unwrap();
        internal_source(&mut vm, &reader).unwrap();
        vm.capture_execution_context().unwrap();
        let (source, token, _source) = cancellation(&mut vm);
        let (other, _, _other) = cancellation(&mut vm);
        let existing = vm
            .async_work(CANCEL_SOURCE, other, Value::Null, Value::Null)
            .unwrap();
        let _existing = vm.heap.root(existing).unwrap();
        vm.async_register_work(&token, existing).unwrap();
        vm.collect_garbage().unwrap();
        let mut limits = vm.resource_limits();
        limits.heap.max_live_objects = Some(vm.heap.stats().live_objects + allowance);
        vm.set_resource_limits(limits.clone()).unwrap();
        let outcome = call(&mut vm, assembly, "HostRead", &[reader, token]);
        limits.heap.max_live_objects = None;
        vm.set_resource_limits(limits).unwrap();
        match outcome {
            Err(Error::ResourceLimit(_)) => {
                rejected += 1;
                assert_eq!(
                    vm.async_list(&source, CALLBACKS).unwrap(),
                    vec![Value::Object(existing)],
                    "allowance={allowance}"
                );
            }
            Ok(value) => {
                let _value = roots(&vm, &value).unwrap();
                vm.async_cancel_source(source.as_object().unwrap(), false)
                    .unwrap();
            }
            other => panic!("unexpected {other:?} allowance={allowance}"),
        }
    }
    assert!(rejected >= 5);
}
#[test]
fn pipe_adapter_segment_failure_preserves_tail_and_disposes_new_rental() {
    let mut rejected = 0;
    let mut returned = 0;
    for allowance in 0..12 {
        let (mut vm, assembly) = setup();
        let stream = call(&mut vm, assembly, "HostOutput", &[]).unwrap();
        let _stream = roots(&vm, &stream).unwrap();
        let pool = call(&mut vm, assembly, "HostPool", &[]).unwrap();
        let _pool = roots(&vm, &pool).unwrap();
        let writer = call(&mut vm, assembly, "HostWriter", &[stream, pool.clone()]).unwrap();
        let _writer = roots(&vm, &writer).unwrap();
        call(
            &mut vm,
            assembly,
            "HostGetMemory",
            &[writer.clone(), Value::I32(2)],
        )
        .unwrap();
        call(
            &mut vm,
            assembly,
            "HostAdvance",
            &[writer.clone(), Value::I32(1)],
        )
        .unwrap();
        let tail = get(&vm, &writer, A_TAIL).unwrap();
        let owner = get(&vm, &tail, S_OWNER).unwrap();
        vm.collect_garbage().unwrap();
        let mut limits = vm.resource_limits();
        limits.heap.max_live_objects = Some(vm.heap.stats().live_objects + allowance);
        vm.set_resource_limits(limits.clone()).unwrap();
        let outcome = call(
            &mut vm,
            assembly,
            "HostGetMemory",
            &[writer.clone(), Value::I32(2)],
        );
        limits.heap.max_live_objects = None;
        vm.set_resource_limits(limits).unwrap();
        if matches!(outcome, Err(Error::ResourceLimit(_))) {
            rejected += 1;
            assert_eq!(get(&vm, &writer, A_TAIL).unwrap(), tail);
            assert_eq!(get(&vm, &tail, S_OWNER).unwrap(), owner);
            assert_eq!(wide(&vm, &writer, A_BYTES).unwrap(), 1);
            let count = call(&mut vm, assembly, "HostPoolOwnerCount", &[pool.clone()])
                .unwrap()
                .as_i32()
                .unwrap();
            let disposals = call(&mut vm, assembly, "HostPoolDisposals", &[pool])
                .unwrap()
                .as_i32()
                .unwrap();
            assert_eq!(disposals, count - 1, "allowance={allowance}");
            returned += disposals;
        } else {
            assert!(outcome.is_ok(), "{outcome:?}");
        }
    }
    assert!(
        rejected >= 3 && returned >= 1,
        "{rejected} failures, {returned} returned owners"
    );
}
#[test]
fn pipe_adapter_loop_budget_exhaustion_is_not_a_completed_task() {
    let mut vm = Runtime::new();
    let ty = sequence_type(&mut vm);
    let sequence = vm.default_value(&ty).unwrap();
    let reader = sequence_reader::create(&mut vm, sequence).unwrap();
    let _reader = roots(&vm, &reader).unwrap();
    let token = default_token(&mut vm).unwrap();
    vm.config.max_steps = Some(vm.steps);
    let result = loops::start(
        &mut vm,
        loops::READ_AT_LEAST,
        reader,
        Value::Null,
        Value::Null,
        token,
        0,
        0,
        None,
    );
    assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert_eq!(vm.queued_pool_resource_count(), 0);
}
#[cfg(not(feature = "single-threaded"))]
#[test]
fn pipe_adapter_rcaa_queue_admission_rolls_back_waiter_and_retries() {
    let mut vm = Runtime::new();
    let result_type = vm.builtin_type(FLUSH_RESULT);
    let source = vm.async_new_task(Some(result_type.clone())).unwrap();
    let _source = vm.heap.root(source).unwrap();
    put(
        &mut vm,
        &Value::Object(source),
        ASYNC_CONTINUATIONS,
        Value::I32(1),
    )
    .unwrap();
    let input = task_value(&mut vm, source, Some(result_type));
    let token = default_token(&mut vm).unwrap();
    let mut limits = vm.resource_limits();
    limits.max_queued_pool_work = Some(0);
    vm.set_resource_limits(limits.clone()).unwrap();
    let outcome = start(
        &mut vm,
        as_stream::FLUSH_VIEW,
        Value::Null,
        Value::Null,
        input.clone(),
        token.clone(),
        0,
        0,
        None,
    );
    assert!(matches!(outcome, Err(Trap::Error(Error::ResourceLimit(_)))));
    assert!(vm
        .async_list(&Value::Object(source), WAITERS)
        .unwrap()
        .is_empty());
    assert!(vm.async_status(source).unwrap() < SUCCEEDED);
    limits.max_queued_pool_work = None;
    vm.set_resource_limits(limits).unwrap();
    let output = start(
        &mut vm,
        as_stream::FLUSH_VIEW,
        Value::Null,
        Value::Null,
        input,
        token,
        0,
        0,
        None,
    )
    .unwrap();
    let _output = vm.heap.root(output).unwrap();
    let result = flush_result(&mut vm, false, false);
    vm.async_complete(source, SUCCEEDED, result, Value::Null)
        .unwrap();
    vm.async_result(output, false).unwrap();
    assert_eq!(vm.async_status(output).unwrap(), SUCCEEDED);
}
#[cfg(feature = "single-threaded")]
#[test]
fn pipe_adapter_rcaa_refusal_has_no_waiter_or_completed_output() {
    let mut vm = Runtime::new();
    let ty = vm.builtin_type(FLUSH_RESULT);
    let source = vm.async_new_task(Some(ty.clone())).unwrap();
    let _source = vm.heap.root(source).unwrap();
    put(
        &mut vm,
        &Value::Object(source),
        ASYNC_CONTINUATIONS,
        Value::I32(1),
    )
    .unwrap();
    let input = task_value(&mut vm, source, Some(ty));
    let token = default_token(&mut vm).unwrap();
    let outcome = start(
        &mut vm,
        as_stream::FLUSH_VIEW,
        Value::Null,
        Value::Null,
        input,
        token,
        0,
        0,
        None,
    );
    assert!(matches!(outcome, Err(Trap::Error(Error::Unsupported(_)))));
    assert!(vm
        .async_list(&Value::Object(source), WAITERS)
        .unwrap()
        .is_empty());
    assert!(vm.async_status(source).unwrap() < SUCCEEDED);
}
