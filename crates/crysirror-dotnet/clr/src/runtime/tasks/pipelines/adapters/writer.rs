use super::*;
fn reserve(vm: &mut Runtime, endpoint: &Value, hint: i32) -> VmResult<Value> {
    if number(vm, endpoint, A_DONE)? != 0 {
        return Err(invalid_operation(
            "Writing is not allowed after writer was completed.",
        ));
    }
    if hint < 0 {
        return Err(vm.completion_parameter_error("System.ArgumentOutOfRangeException", "sizeHint"));
    }
    let tail = get(vm, endpoint, A_TAIL)?;
    let available = if matches!(tail, Value::Null) {
        0
    } else {
        let memory = unused_memory(vm, &tail)?;
        vm.memory_parts(&memory)?.3
    };
    let tail = if matches!(get(vm, endpoint, A_HEAD)?, Value::Null) || available < hint.max(1) {
        let segment = rental(vm, endpoint, hint, false)?;
        let _segment = roots(vm, &segment)?;
        append(vm, endpoint, segment.clone())?;
        segment
    } else {
        tail
    };
    unused_memory(vm, &tail).map_err(Into::into)
}
fn dispose_source(vm: &mut Runtime, endpoint: &Value) -> VmResult<()> {
    let source = get(vm, endpoint, A_CTS)?;
    if !matches!(source, Value::Null) {
        dispose_owner(vm, source)?;
    }
    Ok(())
}
fn flush_sync(vm: &mut Runtime, endpoint: &Value, write: bool) -> VmResult<()> {
    let mut segment = get(vm, endpoint, A_HEAD)?;
    while !matches!(segment, Value::Null) {
        tick(vm)?;
        let next = vm.sequence_segment_next(&segment, None)?;
        if write && number(vm, &segment, S_USED)? > 0 {
            let memory = get(vm, &segment, S_MEMORY)?;
            let readonly = memory_type(vm, true);
            let part =
                vm.memory_slice_view(&readonly, &memory, 0, Some(number(vm, &segment, S_USED)?))?;
            let span = vm.memory_span(&part)?;
            let span_type = vm.value_type(&span)?;
            stream_call(
                vm,
                endpoint,
                "Write",
                &[span_type],
                TypeHandle::builtin(1),
                &[span],
            )?;
        }
        release(vm, &segment)?;
        put(vm, endpoint, A_HEAD, next.clone())?;
        segment = next;
    }
    if write && wide(vm, endpoint, A_BYTES)? > 0 {
        stream_call(vm, endpoint, "Flush", &[], TypeHandle::builtin(1), &[])?;
    }
    empty_buffers(vm, endpoint)?;
    Ok(())
}
fn complete_sync(vm: &mut Runtime, endpoint: &Value, error: &Value) -> VmResult<()> {
    if number(vm, endpoint, A_DONE)? != 0 {
        return Ok(());
    }
    put(vm, endpoint, A_DONE, Value::I32(1))?;
    let outcome =
        vm.with_exception_boundary(|vm| flush_sync(vm, endpoint, matches!(error, Value::Null)));
    dispose_source(vm, endpoint)?;
    if number(vm, &get(vm, endpoint, A_OPTIONS)?, O_LEAVE)? == 0 {
        stream_dispose(vm, endpoint, false)?;
    }
    outcome
}
fn flush_async(
    vm: &mut Runtime,
    endpoint: Value,
    input: Value,
    token: Value,
    write: bool,
) -> VmResult<Value> {
    let returned = vm.builtin_type(FLUSH_RESULT);
    let task = start(
        vm,
        FLUSH_IO,
        endpoint,
        Value::Null,
        input,
        token,
        0,
        i32::from(write),
        Some(returned.clone()),
    )?;
    Ok(task_value(vm, task, Some(returned)))
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    params: &[TypeHandle],
    returned: &TypeHandle,
) -> VmResult<Option<Value>> {
    let endpoint = &args[0];
    match e.name.as_str() {
        "GetMemory" | "GetSpan" => {
            let value = reserve(vm, endpoint, args[1].as_i32()?)?;
            Ok(Some(if e.name == "GetSpan" {
                vm.memory_span(&value)?
            } else {
                value
            }))
        }
        "Advance" => {
            let count = args[1].as_i32()?;
            let tail = get(vm, endpoint, A_TAIL)?;
            if matches!(tail, Value::Null) {
                if count != 0 {
                    return Err(vm.completion_parameter_error(
                        "System.ArgumentOutOfRangeException",
                        "bytes",
                    ));
                }
            } else {
                add_bytes(vm, endpoint, &tail, count)?;
            }
            Ok(None)
        }
        "get_CanGetUnflushedBytes" => Ok(Some(Value::I32(1))),
        "get_UnflushedBytes" => Ok(Some(Value::I64(wide(vm, endpoint, A_BYTES)?))),
        "CancelPendingFlush" => {
            let source = internal_source(vm, endpoint)?;
            vm.async_cancel_source(source.as_object()?, false)?;
            Ok(None)
        }
        "FlushAsync" => {
            if wide(vm, endpoint, A_BYTES)? == 0 {
                let result = flush_result(vm, false, false);
                let ty = vm.builtin_type(FLUSH_RESULT);
                return Ok(Some(value_task(vm, ty, result)));
            }
            let input = empty_memory(vm, true)?;
            flush_async(vm, endpoint.clone(), input, args[1].clone(), true).map(Some)
        }
        "WriteAsync" => {
            flush_async(vm, endpoint.clone(), args[1].clone(), args[2].clone(), true).map(Some)
        }
        "Complete" => {
            complete_sync(vm, endpoint, &args[1])?;
            Ok(None)
        }
        "CompleteAsync" => {
            let token = default_token(vm)?;
            let task = start(
                vm,
                COMPLETE_IO,
                endpoint.clone(),
                Value::Null,
                args[1].clone(),
                token,
                0,
                0,
                None,
            )?;
            Ok(Some(task_value(vm, task, None)))
        }
        _ => base::call(vm, e, args, false, params, returned),
    }
}
pub(super) fn step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    if number(vm, state, OP)? == COMPLETE_IO {
        return complete_step(vm, state);
    }
    let endpoint = get(vm, state, RECEIVER)?;
    let stage = number(vm, state, STAGE)?;
    if stage == 90 {
        return Ok(Step::Return(get(vm, state, VALUE)?));
    }
    let write = number(vm, state, FLAGS)? != 0;
    if stage == 0 {
        prepare_cancel(vm, state)?;
        put(vm, state, STAGE, Value::I32(1))?;
        return Ok(Step::Continue);
    }
    if stage == 2 {
        let segment = get(vm, state, BUFFER)?;
        let next = get(vm, state, POSITION)?;
        release(vm, &segment)?;
        put(vm, &endpoint, A_HEAD, next)?;
        put(vm, state, BUFFER, Value::Null)?;
        put(vm, state, STAGE, Value::I32(1))?;
        return Ok(Step::Continue);
    }
    if stage == 1 {
        let segment = get(vm, &endpoint, A_HEAD)?;
        if !matches!(segment, Value::Null) {
            let next = vm.sequence_segment_next(&segment, None)?;
            put(vm, state, BUFFER, segment.clone())?;
            put(vm, state, POSITION, next)?;
            if write && number(vm, &segment, S_USED)? > 0 {
                let memory = get(vm, &segment, S_MEMORY)?;
                let readonly = memory_type(vm, true);
                let part = vm.memory_slice_view(
                    &readonly,
                    &memory,
                    0,
                    Some(number(vm, &segment, S_USED)?),
                )?;
                return base::stream_write(
                    vm,
                    get(vm, &endpoint, A_STREAM)?,
                    part,
                    get(vm, state, LOCAL_TOKEN)?,
                )
                .map(|value| Step::Await(value, 2));
            }
            put(vm, state, STAGE, Value::I32(2))?;
            return Ok(Step::Continue);
        }
        put(vm, state, STAGE, Value::I32(3))?;
        return Ok(Step::Continue);
    }
    if stage == 3 {
        let input = get(vm, state, INPUT)?;
        if write && vm.memory_parts(&input)?.3 > 0 {
            return base::stream_write(
                vm,
                get(vm, &endpoint, A_STREAM)?,
                input,
                get(vm, state, LOCAL_TOKEN)?,
            )
            .map(|value| Step::Await(value, 4));
        }
        put(vm, state, STAGE, Value::I32(4))?;
        return Ok(Step::Continue);
    }
    if stage == 4
        && write
        && (wide(vm, &endpoint, A_BYTES)? > 0 || vm.memory_parts(&get(vm, state, INPUT)?)?.3 > 0)
    {
        let ct = base::token_type(vm);
        let task = vm.builtin_type("System.Threading.Tasks.Task");
        return stream_call(
            vm,
            &endpoint,
            "FlushAsync",
            &[ct],
            task,
            &[get(vm, state, LOCAL_TOKEN)?],
        )
        .map(|value| Step::Await(value, 5));
    }
    empty_buffers(vm, &endpoint)?;
    Ok(Step::Return(flush_result(vm, false, false)))
}
fn complete_step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let endpoint = get(vm, state, RECEIVER)?;
    let stage = number(vm, state, STAGE)?;
    if stage == 0 {
        if number(vm, &endpoint, A_DONE)? != 0 {
            return Ok(Step::Return(Value::Null));
        }
        put(vm, &endpoint, A_DONE, Value::I32(1))?;
        let input = empty_memory(vm, true)?;
        let token = default_token(vm)?;
        let write = matches!(get(vm, state, INPUT)?, Value::Null);
        let value = flush_async(vm, endpoint, input, token, write)?;
        return Ok(Step::Await(value, 1));
    }
    if stage <= 2 {
        // Advancing the state first prevents a throwing Dispose from running twice.
        put(vm, state, STAGE, Value::I32(3))?;
        dispose_source(vm, &endpoint)?;
        if number(vm, &get(vm, &endpoint, A_OPTIONS)?, O_LEAVE)? == 0 {
            return stream_dispose(vm, &endpoint, true).map(|value| Step::Await(value, 3));
        }
    }
    let error = get(vm, state, SAVED_ERROR)?;
    if let Value::Object(error) = error {
        return Err(Trap::Exception(error));
    }
    Ok(Step::Return(Value::Null))
}
pub(super) fn recover_complete(vm: &mut Runtime, state: &Value, error: &Value) -> VmResult<bool> {
    if number(vm, state, STAGE)? != 1 {
        return Ok(false);
    }
    put(vm, state, SAVED_ERROR, error.clone())?;
    put(vm, state, STAGE, Value::I32(2))?;
    Ok(true)
}
