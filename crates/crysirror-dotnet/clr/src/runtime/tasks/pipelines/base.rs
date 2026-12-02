//! The reference base-class algorithms call virtual endpoints at each step.
use super::*;
use loops::*;

pub(super) fn token_type(vm: &mut Runtime) -> TypeHandle {
    vm.builtin_type("System.Threading.CancellationToken")
}
pub(super) fn read_task_type(vm: &mut Runtime) -> TypeHandle {
    let result = vm.builtin_type(READ_RESULT);
    vm.async_named_type("System.Threading.Tasks.ValueTask`1", &[result])
}
pub(super) fn flush_task_type(vm: &mut Runtime) -> TypeHandle {
    let result = vm.builtin_type(FLUSH_RESULT);
    vm.async_named_type("System.Threading.Tasks.ValueTask`1", &[result])
}
pub(super) fn invoke(
    vm: &mut Runtime,
    receiver: Value,
    reader: bool,
    name: &str,
    params: &[TypeHandle],
    returned: TypeHandle,
    args: &[Value],
) -> VmResult<Value> {
    let owner = vm.builtin_type(if reader { READER } else { WRITER });
    Ok(vm
        .async_interface_call(receiver, owner, name, params, returned, args)?
        .unwrap_or(Value::Null))
}
pub(super) fn read(vm: &mut Runtime, reader: Value, token: Value) -> VmResult<Value> {
    let token_type = token_type(vm);
    let result = read_task_type(vm);
    invoke(
        vm,
        reader,
        true,
        "ReadAsync",
        &[token_type],
        result,
        &[token],
    )
}
pub(super) fn advance(
    vm: &mut Runtime,
    reader: Value,
    consumed: Value,
    examined: Option<Value>,
) -> VmResult<()> {
    let position = vm.builtin_type("System.SequencePosition");
    let mut params = vec![position.clone()];
    let mut args = vec![consumed];
    if let Some(examined) = examined {
        params.push(position);
        args.push(examined);
    }
    invoke(
        vm,
        reader,
        true,
        "AdvanceTo",
        &params,
        TypeHandle::builtin(1),
        &args,
    )?;
    Ok(())
}
pub(super) fn stream_read(
    vm: &mut Runtime,
    stream: Value,
    memory: Value,
    token: Value,
) -> VmResult<Value> {
    let owner = vm.builtin_type("System.IO.Stream");
    let memory_type = memory_type(vm, false);
    let token_type = token_type(vm);
    let returned = vm.async_named_type(
        "System.Threading.Tasks.ValueTask`1",
        &[TypeHandle::builtin(8)],
    );
    Ok(vm
        .async_interface_call(
            stream,
            owner,
            "ReadAsync",
            &[memory_type, token_type],
            returned,
            &[memory, token],
        )?
        .ok_or_else(|| invalid("Stream.ReadAsync returned void"))?)
}
pub(super) fn stream_write(
    vm: &mut Runtime,
    stream: Value,
    memory: Value,
    token: Value,
) -> VmResult<Value> {
    let owner = vm.builtin_type("System.IO.Stream");
    let memory_type = memory_type(vm, true);
    let token_type = token_type(vm);
    let returned = vm.builtin_type("System.Threading.Tasks.ValueTask");
    Ok(vm
        .async_interface_call(
            stream,
            owner,
            "WriteAsync",
            &[memory_type, token_type],
            returned,
            &[memory, token],
        )?
        .ok_or_else(|| invalid("Stream.WriteAsync returned void"))?)
}
pub(super) fn canceled(vm: &mut Runtime, read: bool) -> VmResult<()> {
    let _ = vm;
    Err(managed(
        "System.OperationCanceledException",
        if read {
            "The read operation was canceled."
        } else {
            "The flush operation was canceled."
        },
    )
    .into())
}
pub(super) fn canceled_task(vm: &mut Runtime, token: Value) -> VmResult<Value> {
    let task = vm.async_new_task(None)?;
    let _task = vm.heap.root(task)?;
    put(vm, &Value::Object(task), CANCELLATION_TOKEN, token)?;
    vm.async_complete(task, CANCELLED, Value::Null, Value::Null)?;
    Ok(Value::Object(task))
}
pub(super) fn validate(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    reader: bool,
    params: &[TypeHandle],
    returned: &TypeHandle,
) -> VmResult<()> {
    let void = TypeHandle::builtin(1);
    let boolean = TypeHandle::builtin(2);
    let integer = TypeHandle::builtin(8);
    let token = token_type(vm);
    let error = vm.builtin_type("System.Exception");
    let read_result = vm.builtin_type(READ_RESULT);
    let byref = vm.compound_type(read_result, CompoundTypeKind::ByRef)?;
    let position = vm.builtin_type("System.SequencePosition");
    let stream = vm.builtin_type("System.IO.Stream");
    let writer = vm.builtin_type(WRITER);
    let task = vm.builtin_type("System.Threading.Tasks.Task");
    let vt = vm.builtin_type("System.Threading.Tasks.ValueTask");
    let expected = match e.name.as_str() {
        "ReadAsync" if reader => (vec![token], read_task_type(vm)),
        "ReadAtLeastAsync" | "ReadAtLeastAsyncCore" if reader => {
            (vec![integer, token], read_task_type(vm))
        }
        "TryRead" if reader => (vec![byref], boolean),
        "AdvanceTo" if reader && params.len() == 1 => (vec![position], void),
        "AdvanceTo" if reader => (vec![position.clone(), position], void),
        "CancelPendingRead" if reader => (vec![], void),
        "CancelPendingFlush" if !reader => (vec![], void),
        "Complete" => (vec![error], void),
        "CompleteAsync" => (vec![error], vt),
        "AsStream" => (vec![boolean], stream),
        "CopyToAsync" if reader && params.first() == Some(&writer) => (vec![writer, token], task),
        "CopyToAsync" if reader => (vec![stream, token], task),
        "CopyFromAsync" if !reader => (vec![stream, token], task),
        "WriteAsync" if !reader => (vec![memory_type(vm, true), token], flush_task_type(vm)),
        "FlushAsync" if !reader => (vec![token], flush_task_type(vm)),
        "get_CanGetUnflushedBytes" if !reader => (vec![], boolean),
        "get_UnflushedBytes" if !reader => (vec![], TypeHandle::builtin(10)),
        "GetMemory" if !reader => (vec![integer], memory_type(vm, false)),
        "GetSpan" if !reader => (
            vec![integer],
            vm.async_named_type("System.Span`1", &[TypeHandle::builtin(5)]),
        ),
        "Advance" if !reader => (vec![integer], void),
        "OnWriterCompleted" if reader => (
            vec![
                vm.async_named_type("System.Action`2", &[error, TypeHandle::builtin(28)]),
                TypeHandle::builtin(28),
            ],
            void,
        ),
        "OnReaderCompleted" if !reader => (
            vec![
                vm.async_named_type("System.Action`2", &[error, TypeHandle::builtin(28)]),
                TypeHandle::builtin(28),
            ],
            void,
        ),
        _ => return Err(unsupported(e)),
    };
    if params != expected.0
        || *returned != expected.1
        || !shape(vm, e, args, true, 0, params, returned)
    {
        return Err(unsupported(e));
    }
    Ok(())
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    reader: bool,
    params: &[TypeHandle],
    returned: &TypeHandle,
) -> VmResult<Option<Value>> {
    validate(vm, e, args, reader, params, returned)?;
    match e.name.as_str() {
        "AsStream" => as_stream::create(vm, args[0].clone(), reader, args[1].as_i32()? != 0)
            .map(Some)
            .map_err(Into::into),
        "ReadAtLeastAsync" => {
            if args[1].as_i32()? < 0 {
                return Err(vm.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "minimumSize",
                ));
            }
            let result = invoke(
                vm,
                args[0].clone(),
                true,
                "ReadAtLeastAsyncCore",
                params,
                returned.clone(),
                &args[1..],
            )?;
            Ok(Some(result))
        }
        "ReadAtLeastAsyncCore" => {
            let result_type = vm.builtin_type(READ_RESULT);
            let task = start(
                vm,
                READ_AT_LEAST,
                args[0].clone(),
                Value::Null,
                Value::Null,
                args[2].clone(),
                args[1].as_i32()?,
                0,
                Some(result_type.clone()),
            )?;
            Ok(Some(task_value(vm, task, Some(result_type))))
        }
        "CopyToAsync" => {
            if matches!(args[1], Value::Null) {
                return Err(
                    vm.completion_parameter_error("System.ArgumentNullException", "destination")
                );
            }
            if vm.async_token_cancelled(&args[2])? {
                return canceled_task(vm, args[2].clone()).map(Some);
            }
            let stream = vm.builtin_type("System.IO.Stream");
            start(
                vm,
                COPY_READER,
                args[0].clone(),
                args[1].clone(),
                Value::Null,
                args[2].clone(),
                0,
                i32::from(params[0] == stream),
                None,
            )
            .map(|task| Some(Value::Object(task)))
        }
        "CopyFromAsync" => start(
            vm,
            COPY_STREAM,
            args[0].clone(),
            args[1].clone(),
            Value::Null,
            args[2].clone(),
            0,
            0,
            None,
        )
        .map(|task| Some(Value::Object(task))),
        "WriteAsync" => {
            let source = vm.memory_span(&args[1])?;
            vm.buffer_write_span(args[0].clone(), &source, &TypeHandle::builtin(5))?;
            let token_type = token_type(vm);
            invoke(
                vm,
                args[0].clone(),
                false,
                "FlushAsync",
                &[token_type],
                returned.clone(),
                &args[2..],
            )
            .map(Some)
        }
        "CompleteAsync" => {
            let error = vm.builtin_type("System.Exception");
            let outcome = vm
                .with_exception_boundary(|vm| {
                    invoke(
                        vm,
                        args[0].clone(),
                        reader,
                        "Complete",
                        &[error],
                        TypeHandle::builtin(1),
                        &args[1..],
                    )
                })
                .map_err(|trap| vm.normalize_trap(trap));
            match outcome {
                Ok(_) => Ok(Some(vm.default_value(returned)?)),
                Err(Trap::Exception(error)) => {
                    let _error = vm.heap.root(error)?;
                    let task = vm.async_new_task(None)?;
                    let _task = vm.heap.root(task)?;
                    vm.async_complete(task, FAULTED, Value::Null, Value::Object(error))?;
                    Ok(Some(task_value(vm, task, None)))
                }
                Err(error) => Err(error),
            }
        }
        "get_CanGetUnflushedBytes" => Ok(Some(Value::I32(0))),
        "get_UnflushedBytes" => Err(managed(
            "System.NotSupportedException",
            "UnflushedBytes is not supported by this writer.",
        )
        .into()),
        "OnWriterCompleted" | "OnReaderCompleted" => Ok(None),
        _ => Err(unsupported(e)),
    }
}
pub(super) fn step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let operation = number(vm, state, OP)?;
    let stage = number(vm, state, STAGE)?;
    let receiver = get(vm, state, RECEIVER)?;
    let token = get(vm, state, TOKEN)?;
    match operation {
        READ_AT_LEAST => {
            if stage == 0 {
                return read(vm, receiver, token).map(|value| Step::Await(value, 1));
            }
            let result = get(vm, state, VALUE)?;
            let buffer = get(vm, &result, R_BUFFER)?;
            if vm.sequence_length(&buffer)? >= number(vm, state, MINIMUM)? as i64
                || number(vm, &result, R_COMPLETE)? != 0
                || number(vm, &result, R_CANCELED)? != 0
            {
                return Ok(Step::Return(result));
            }
            let (start, end, _) = vm.sequence_bounds(&buffer)?;
            advance(vm, receiver, start, Some(end))?;
            put(vm, state, STAGE, Value::I32(0))?;
            Ok(Step::Continue)
        }
        COPY_READER => {
            if stage == 0 {
                return read(vm, receiver, token).map(|value| Step::Await(value, 1));
            }
            if stage == 1 {
                let result = get(vm, state, VALUE)?;
                let buffer = get(vm, &result, R_BUFFER)?;
                let (start, _, _) = vm.sequence_bounds(&buffer)?;
                put(vm, state, INPUT, result.clone())?;
                put(vm, state, BUFFER, buffer)?;
                put(vm, state, POSITION, start.clone())?;
                put(vm, state, CONSUMED, start)?;
                put(vm, state, ACTIVE, Value::I32(1))?;
                if number(vm, &result, R_CANCELED)? != 0 {
                    canceled(vm, true)?;
                }
                put(vm, state, STAGE, Value::I32(2))?;
                return Ok(Step::Continue);
            }
            if stage == 3 {
                let result = get(vm, state, VALUE)?;
                let stream = number(vm, state, FLAGS)? != 0;
                if !stream && number(vm, &result, R_CANCELED)? != 0 {
                    canceled(vm, false)?;
                }
                put(vm, state, CONSUMED, get(vm, state, POSITION)?)?;
                if !stream && number(vm, &result, R_COMPLETE)? != 0 {
                    return Ok(Step::Return(Value::Null));
                }
                put(vm, state, STAGE, Value::I32(2))?;
                return Ok(Step::Continue);
            }
            let buffer = get(vm, state, BUFFER)?;
            let position = get(vm, state, POSITION)?;
            if let Some((memory, next)) =
                vm.sequence_next_memory(&buffer, &position, &TypeHandle::builtin(5))?
            {
                put(vm, state, POSITION, next.clone())?;
                if vm.memory_parts(&memory)?.3 == 0 {
                    put(vm, state, CONSUMED, next)?;
                    return Ok(Step::Continue);
                }
                let destination = get(vm, state, OTHER_VALUE)?;
                let value = if number(vm, state, FLAGS)? != 0 {
                    stream_write(vm, destination, memory, token)?
                } else {
                    let memory_type = memory_type(vm, true);
                    let token_type = token_type(vm);
                    let returned = flush_task_type(vm);
                    invoke(
                        vm,
                        destination,
                        false,
                        "WriteAsync",
                        &[memory_type, token_type],
                        returned,
                        &[memory, token],
                    )?
                };
                return Ok(Step::Await(value, 3));
            }
            let (_, end, _) = vm.sequence_bounds(&buffer)?;
            put(vm, state, CONSUMED, end)?;
            let result = get(vm, state, INPUT)?;
            if number(vm, &result, R_COMPLETE)? != 0 {
                return Ok(Step::Return(Value::Null));
            }
            cleanup(vm, state)?;
            put(vm, state, STAGE, Value::I32(0))?;
            Ok(Step::Continue)
        }
        COPY_STREAM => {
            if stage == 0 {
                let returned = memory_type(vm, false);
                let memory = invoke(
                    vm,
                    receiver,
                    false,
                    "GetMemory",
                    &[TypeHandle::builtin(8)],
                    returned,
                    &[Value::I32(0)],
                )?;
                put(vm, state, BUFFER, memory.clone())?;
                let source = get(vm, state, OTHER_VALUE)?;
                return stream_read(vm, source, memory, token).map(|value| Step::Await(value, 1));
            }
            if stage == 1 {
                let count = get(vm, state, VALUE)?.as_i32()?;
                if count == 0 {
                    return Ok(Step::Return(Value::Null));
                }
                invoke(
                    vm,
                    receiver.clone(),
                    false,
                    "Advance",
                    &[TypeHandle::builtin(8)],
                    TypeHandle::builtin(1),
                    &[Value::I32(count)],
                )?;
                let token_type = token_type(vm);
                let returned = flush_task_type(vm);
                return invoke(
                    vm,
                    receiver,
                    false,
                    "FlushAsync",
                    &[token_type],
                    returned,
                    &[token],
                )
                .map(|value| Step::Await(value, 2));
            }
            let result = get(vm, state, VALUE)?;
            if number(vm, &result, R_CANCELED)? != 0 {
                canceled(vm, false)?;
            }
            if number(vm, &result, R_COMPLETE)? != 0 {
                return Ok(Step::Return(Value::Null));
            }
            put(vm, state, STAGE, Value::I32(0))?;
            Ok(Step::Continue)
        }
        _ => Err(invalid("unknown Pipe async loop operation").into()),
    }
}
pub(super) fn cleanup(vm: &mut Runtime, state: &Value) -> VmResult<()> {
    if number(vm, state, OP)? == COPY_READER && number(vm, state, ACTIVE)? != 0 {
        put(vm, state, ACTIVE, Value::I32(0))?;
        advance(
            vm,
            get(vm, state, RECEIVER)?,
            get(vm, state, CONSUMED)?,
            None,
        )?;
        put(vm, state, BUFFER, Value::Null)?;
    }
    Ok(())
}
