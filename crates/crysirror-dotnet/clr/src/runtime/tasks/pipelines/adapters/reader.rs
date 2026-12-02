use super::*;
fn allowed(vm: &Runtime, endpoint: &Value) -> VmResult<()> {
    if number(vm, endpoint, A_DONE)? != 0 {
        return Err(invalid_operation(
            "Reading is not allowed after reader was completed.",
        ));
    }
    Ok(())
}
fn try_read(vm: &mut Runtime, endpoint: &Value) -> VmResult<Option<Value>> {
    let source = internal_source(vm, endpoint)?;
    let canceled = number(vm, &source, CANCELED)? != 0;
    if canceled
        || wide(vm, endpoint, A_BYTES)? > 0
            && (number(vm, endpoint, A_EXAMINED)? == 0 || number(vm, endpoint, A_EOF)? != 0)
    {
        if canceled {
            put(vm, endpoint, A_CTS, Value::Null)?;
        }
        let sequence = current_sequence(vm, endpoint)?;
        return Ok(Some(read_result(
            vm,
            sequence,
            canceled,
            number(vm, endpoint, A_EOF)? != 0,
        )));
    }
    Ok(None)
}
fn advance(vm: &mut Runtime, endpoint: &Value, consumed: Value, examined: Value) -> VmResult<()> {
    let (consumed_segment, consumed_index) = vm.sequence_position_parts(&consumed)?;
    let (examined_segment, examined_index) = vm.sequence_position_parts(&examined)?;
    if matches!(consumed_segment, Value::Null) || matches!(examined_segment, Value::Null) {
        return Ok(());
    }
    let mut head = get(vm, endpoint, A_HEAD)?;
    if matches!(head, Value::Null) {
        return Err(invalid_operation("The consumed position is invalid."));
    }
    let sequence = current_sequence(vm, endpoint)?;
    let consumed_bytes = vm.sequence_relative_offset(&sequence, &consumed, &byte())?;
    let bytes = wide(vm, endpoint, A_BYTES)? - consumed_bytes;
    put(vm, endpoint, A_BYTES, Value::I64(bytes))?;
    let tail = get(vm, endpoint, A_TAIL)?;
    let examined_all = examined_segment == tail && examined_index == number(vm, &tail, S_USED)?;
    put(
        vm,
        endpoint,
        A_EXAMINED,
        Value::I32(i32::from(examined_all)),
    )?;
    let end = if bytes == 0 {
        empty_buffers(vm, endpoint)?;
        Value::Null
    } else if consumed_index == number(vm, &consumed_segment, S_USED)? {
        let next = vm.sequence_segment_next(&consumed_segment, None)?;
        put(vm, endpoint, A_HEAD, next.clone())?;
        put(vm, endpoint, A_INDEX, Value::I32(0))?;
        next
    } else {
        put(vm, endpoint, A_HEAD, consumed_segment.clone())?;
        put(vm, endpoint, A_INDEX, Value::I32(consumed_index))?;
        consumed_segment
    };
    while head != end {
        tick(vm)?;
        let next = vm.sequence_segment_next(&head, None)?;
        release(vm, &head)?;
        head = next;
    }
    Ok(())
}
fn complete(vm: &mut Runtime, endpoint: &Value, asynchronous: bool) -> VmResult<Value> {
    let vt = vm.builtin_type("System.Threading.Tasks.ValueTask");
    if number(vm, endpoint, A_DONE)? != 0 {
        return vm.default_value(&vt).map_err(Into::into);
    }
    put(vm, endpoint, A_DONE, Value::I32(1))?;
    let mut segment = get(vm, endpoint, A_HEAD)?;
    while !matches!(segment, Value::Null) {
        tick(vm)?;
        let next = vm.sequence_segment_next(&segment, None)?;
        release(vm, &segment)?;
        segment = next;
    }
    if number(vm, &get(vm, endpoint, A_OPTIONS)?, O_LEAVE)? == 0 {
        stream_dispose(vm, endpoint, asynchronous)
    } else {
        vm.default_value(&vt).map_err(Into::into)
    }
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
        "TryRead" => {
            allowed(vm, endpoint)?;
            let value = try_read(vm, endpoint)?;
            let ready = value.is_some();
            let ty = vm.builtin_type(READ_RESULT);
            let value = value.unwrap_or(vm.default_value(&ty)?);
            write_value(vm, &args[1], value)?;
            Ok(Some(Value::I32(i32::from(ready))))
        }
        "ReadAsync" | "ReadAtLeastAsyncCore" => {
            allowed(vm, endpoint)?;
            let minimum = if e.name == "ReadAsync" {
                -1
            } else {
                args[1].as_i32()?
            };
            let token = args[if minimum == -1 { 1 } else { 2 }].clone();
            let result_type = vm.builtin_type(READ_RESULT);
            if vm.async_token_cancelled(&token)? {
                let task = vm.async_new_task(Some(result_type.clone()))?;
                let _task = vm.heap.root(task)?;
                put(vm, &Value::Object(task), CANCELLATION_TOKEN, token)?;
                vm.async_complete(task, CANCELLED, Value::Null, Value::Null)?;
                return Ok(Some(task_value(vm, task, Some(result_type))));
            }
            if let Some(result) = try_read(vm, endpoint)? {
                if minimum == -1
                    || vm.sequence_length(&get(vm, &result, R_BUFFER)?)? >= minimum as i64
                    || number(vm, &result, R_CANCELED)? != 0
                    || number(vm, &result, R_COMPLETE)? != 0
                {
                    return Ok(Some(value_task(vm, result_type, result)));
                }
            }
            if number(vm, endpoint, A_EOF)? != 0 {
                let ty = sequence_type(vm);
                let empty = vm.default_value(&ty)?;
                let result = read_result(vm, empty, false, true);
                return Ok(Some(value_task(vm, result_type, result)));
            }
            let task = start(
                vm,
                READ_IO,
                endpoint.clone(),
                Value::Null,
                Value::Null,
                token,
                minimum,
                0,
                Some(result_type.clone()),
            )?;
            Ok(Some(task_value(vm, task, Some(result_type))))
        }
        "AdvanceTo" => {
            allowed(vm, endpoint)?;
            advance(
                vm,
                endpoint,
                args[1].clone(),
                args.get(2).cloned().unwrap_or_else(|| args[1].clone()),
            )?;
            Ok(None)
        }
        "CancelPendingRead" => {
            let source = internal_source(vm, endpoint)?;
            vm.async_cancel_source(source.as_object()?, false)?;
            Ok(None)
        }
        "Complete" | "CompleteAsync" => {
            let value = complete(vm, endpoint, e.name == "CompleteAsync")?;
            Ok((e.name == "CompleteAsync").then_some(value))
        }
        "CopyToAsync" => {
            let stream = vm.builtin_type("System.IO.Stream");
            let task = start(
                vm,
                COPY_IO,
                endpoint.clone(),
                args[1].clone(),
                Value::Null,
                args[2].clone(),
                0,
                i32::from(params[0] == stream),
                None,
            )?;
            Ok(Some(Value::Object(task)))
        }
        _ => base::call(vm, e, args, true, params, returned),
    }
}
fn allocate(vm: &mut Runtime, endpoint: &Value, minimum: i32) -> VmResult<Value> {
    let tail = get(vm, endpoint, A_TAIL)?;
    let options = get(vm, endpoint, A_OPTIONS)?;
    let available = if matches!(tail, Value::Null) {
        0
    } else {
        let memory = unused_memory(vm, &tail)?;
        vm.memory_parts(&memory)?.3
    };
    if matches!(tail, Value::Null) || available < number(vm, &options, O_READ_MIN)? {
        let hint = if minimum < 0 {
            number(vm, &options, O_MINIMUM)?
        } else {
            minimum
        };
        let segment = rental(vm, endpoint, hint, true)?;
        let _segment = roots(vm, &segment)?;
        append(vm, endpoint, segment.clone())?;
        return Ok(segment);
    }
    Ok(tail)
}
pub(super) fn step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    if number(vm, state, OP)? == COPY_IO {
        return copy_step(vm, state);
    }
    let stage = number(vm, state, STAGE)?;
    if stage == 90 {
        return Ok(Step::Return(get(vm, state, VALUE)?));
    }
    let endpoint = get(vm, state, RECEIVER)?;
    if stage == 0 {
        prepare_cancel(vm, state)?;
        let options = get(vm, &endpoint, A_OPTIONS)?;
        if number(vm, &options, O_ZERO)? != 0 && wide(vm, &endpoint, A_BYTES)? == 0 {
            let empty = empty_memory(vm, false)?;
            return base::stream_read(
                vm,
                get(vm, &endpoint, A_STREAM)?,
                empty,
                get(vm, state, LOCAL_TOKEN)?,
            )
            .map(|value| Step::Await(value, 1));
        }
        put(vm, state, STAGE, Value::I32(1))?;
        return Ok(Step::Continue);
    }
    if stage == 1 {
        let segment = allocate(vm, &endpoint, number(vm, state, MINIMUM)?)?;
        let memory = unused_memory(vm, &segment)?;
        put(vm, state, BUFFER, segment)?;
        return base::stream_read(
            vm,
            get(vm, &endpoint, A_STREAM)?,
            memory,
            get(vm, state, LOCAL_TOKEN)?,
        )
        .map(|value| Step::Await(value, 2));
    }
    let count = get(vm, state, VALUE)?.as_i32()?;
    let segment = get(vm, state, BUFFER)?;
    add_bytes(vm, &endpoint, &segment, count)?;
    if count == 0 {
        put(vm, &endpoint, A_EOF, Value::I32(1))?;
    } else if number(vm, state, MINIMUM)? >= 0
        && wide(vm, &endpoint, A_BYTES)? < number(vm, state, MINIMUM)? as i64
    {
        put(vm, state, STAGE, Value::I32(1))?;
        return Ok(Step::Continue);
    }
    let sequence = current_sequence(vm, &endpoint)?;
    Ok(Step::Return(read_result(
        vm,
        sequence,
        false,
        number(vm, &endpoint, A_EOF)? != 0,
    )))
}
fn copy_step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let endpoint = get(vm, state, RECEIVER)?;
    let stage = number(vm, state, STAGE)?;
    let is_stream = number(vm, state, FLAGS)? != 0;
    if stage == 0 {
        allowed(vm, &endpoint)?;
        let source = internal_source(vm, &endpoint)?;
        if number(vm, &source, CANCELED)? != 0 {
            base::canceled(vm, true)?;
        }
        prepare_cancel(vm, state)?;
        put(vm, state, COPY_SEGMENT, get(vm, &endpoint, A_HEAD)?)?;
        put(
            vm,
            state,
            COPY_INDEX,
            Value::I32(number(vm, &endpoint, A_INDEX)?),
        )?;
        put(vm, state, COPY_ACTIVE, Value::I32(1))?;
        put(vm, state, STAGE, Value::I32(1))?;
        return Ok(Step::Continue);
    }
    if stage == 2 {
        let result = get(vm, state, VALUE)?;
        if !is_stream && number(vm, &result, R_CANCELED)? != 0 {
            base::canceled(vm, false)?;
        }
        let segment = get(vm, state, COPY_SEGMENT)?;
        let next = vm.sequence_segment_next(&segment, None)?;
        put(vm, state, COPY_SEGMENT, next)?;
        put(vm, state, COPY_INDEX, Value::I32(0))?;
        if !is_stream && number(vm, &result, R_COMPLETE)? != 0 {
            return Ok(Step::Return(Value::Null));
        }
        put(vm, state, STAGE, Value::I32(1))?;
        return Ok(Step::Continue);
    }
    if stage == 3 {
        return Ok(Step::Return(Value::Null));
    }
    let segment = get(vm, state, COPY_SEGMENT)?;
    let destination = get(vm, state, OTHER_VALUE)?;
    let token = get(vm, state, LOCAL_TOKEN)?;
    if !matches!(segment, Value::Null) {
        let memory = get(vm, &segment, S_MEMORY)?;
        let index = number(vm, state, COPY_INDEX)?;
        let readonly = memory_type(vm, true);
        let memory = vm.memory_slice_view(
            &readonly,
            &memory,
            index,
            Some(number(vm, &segment, S_USED)? - index),
        )?;
        let value = if is_stream {
            base::stream_write(vm, destination, memory, token)?
        } else {
            let ct = base::token_type(vm);
            let result = base::flush_task_type(vm);
            base::invoke(
                vm,
                destination,
                false,
                "WriteAsync",
                &[readonly, ct],
                result,
                &[memory, token],
            )?
        };
        return Ok(Step::Await(value, 2));
    }
    cleanup(vm, state)?;
    if number(vm, &endpoint, A_EOF)? != 0 {
        return Ok(Step::Return(Value::Null));
    }
    let inner = get(vm, &endpoint, A_STREAM)?;
    let stream = vm.builtin_type("System.IO.Stream");
    let ct = base::token_type(vm);
    let task = vm.builtin_type("System.Threading.Tasks.Task");
    let value = if is_stream {
        vm.async_interface_call(
            inner,
            stream.clone(),
            "CopyToAsync",
            &[stream, ct],
            task,
            &[destination, token],
        )?
        .ok_or_else(|| invalid("Stream.CopyToAsync returned void"))?
    } else {
        if matches!(destination, Value::Null) {
            return Err(
                vm.completion_parameter_error("System.ArgumentNullException", "destination")
            );
        }
        if vm.async_token_cancelled(&token)? {
            base::canceled_task(vm, token)?
        } else {
            base::invoke(
                vm,
                destination,
                false,
                "CopyFromAsync",
                &[stream, ct],
                task,
                &[inner, token],
            )?
        }
    };
    Ok(Step::Await(value, 3))
}
pub(super) fn cleanup(vm: &mut Runtime, state: &Value) -> VmResult<()> {
    if number(vm, state, OP)? == COPY_IO && number(vm, state, COPY_ACTIVE)? != 0 {
        put(vm, state, COPY_ACTIVE, Value::I32(0))?;
        let segment = get(vm, state, COPY_SEGMENT)?;
        if !matches!(segment, Value::Null) {
            let end = vm.sequence_position(segment.clone(), number(vm, &segment, S_USED)?);
            advance(vm, &get(vm, state, RECEIVER)?, end.clone(), end)?;
        }
    }
    Ok(())
}
