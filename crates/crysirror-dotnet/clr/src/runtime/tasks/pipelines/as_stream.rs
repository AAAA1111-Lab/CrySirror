//! Stream views preserve the Pipe endpoint, its virtual methods, and pending work.
use super::*;
use loops::*;

pub(super) const READER_STREAM: &str = "System.IO.Pipelines.PipeReaderStream";
pub(super) const WRITER_STREAM: &str = "System.IO.Pipelines.PipeWriterStream";
pub(super) const APM_RESULT: &str = "UnityClr.PipeStreamAsyncResult";
pub(super) const APM_CALLBACK: i32 = 45;
const CACHE: u32 = 0xfe13_0201;
const ENDPOINT: u32 = 0xfe13_0202;
const LEAVE: u32 = 0xfe13_0203;
const APM_SYNC: u32 = 0xfe13_0204;
const APM_STATE: u32 = 0xfe13_0205;
pub(super) const APM_READ: u32 = 0xfe13_0206;
pub(super) const READ_VIEW: i32 = 3;
pub(super) const FLUSH_VIEW: i32 = 4;

fn unsupported_stream() -> Trap {
    managed(
        "System.NotSupportedException",
        "Stream does not support this operation.",
    )
    .into()
}
pub(super) fn create(
    vm: &mut Runtime,
    endpoint: Value,
    reader: bool,
    leave: bool,
) -> Result<Value> {
    let current = get(vm, &endpoint, CACHE)?;
    if !matches!(current, Value::Null) {
        if leave {
            put(vm, &current, LEAVE, Value::I32(1))?;
        }
        return Ok(current);
    }
    let ty = vm.builtin_type(if reader { READER_STREAM } else { WRITER_STREAM });
    let result = object(
        vm,
        ty,
        &[
            (ENDPOINT, endpoint.clone()),
            (LEAVE, Value::I32(i32::from(leave))),
        ],
    )?;
    let _result = roots(vm, &result)?;
    put(vm, &endpoint, CACHE, result.clone())?;
    Ok(result)
}
fn default_token(vm: &mut Runtime) -> Result<Value> {
    let ty = base::token_type(vm);
    vm.default_value(&ty)
}
pub(super) fn ready_value(vm: &mut Runtime, value: &Value) -> VmResult<Option<Value>> {
    let ty = vm.value_type(value)?;
    if !matches!(get(vm, value, SOURCE)?, Value::Null) {
        return if vm.value_source_status(value, &ty)? == 1 {
            vm.value_source_result(value, &ty)
                .map(|value| Some(value.unwrap_or(Value::Null)))
        } else {
            Ok(None)
        };
    }
    if let Value::Object(task) = get(vm, value, TASK)? {
        return if vm.async_status(task)? == SUCCEEDED {
            vm.async_result(task, false)
                .map(|value| Some(value.unwrap_or(Value::Null)))
        } else {
            Ok(None)
        };
    }
    let result = get(vm, value, RESULT)?;
    Ok(Some(if matches!(result, Value::Null) {
        ty.generic_args
            .first()
            .map(|ty| vm.default_value(ty))
            .transpose()?
            .unwrap_or(Value::Null)
    } else {
        result
    }))
}

fn flush_task(vm: &mut Runtime, value: Value) -> VmResult<ObjectRef> {
    let _value = roots(vm, &value)?;
    if let Some(result) = ready_value(vm, &value)? {
        if number(vm, &result, R_CANCELED)? != 0 {
            base::canceled(vm, false)?;
        }
        let task = vm.async_new_task(None)?;
        let _task = vm.heap.root(task)?;
        vm.async_complete(task, SUCCEEDED, Value::Null, Value::Null)?;
        return Ok(task);
    }
    let token = default_token(vm)?;
    start(
        vm,
        FLUSH_VIEW,
        Value::Null,
        Value::Null,
        value,
        token,
        0,
        0,
        None,
    )
}
fn region(vm: &mut Runtime, args: &[Value], read: bool, span: bool) -> VmResult<(Value, bool)> {
    let ty = memory_type(vm, !read);
    if args.len() >= 4 {
        if matches!(args[1], Value::Null) {
            return Err(vm.completion_parameter_error("System.ArgumentNullException", "buffer"));
        }
        return vm
            .memory_from_array(
                &ty,
                args[1].clone(),
                args[2].as_i32()?,
                Some(args[3].as_i32()?),
            )
            .map(|memory| (memory, false))
            .map_err(Into::into);
    }
    if span {
        vm.span_validate(&args[1])?;
        let (_, owner, offset, count) = vm.span_parts(&args[1])?;
        if matches!(&owner, Value::Object(_) | Value::Null) {
            return vm
                .memory_from_array(&ty, owner, offset, Some(count))
                .map(|memory| (memory, false))
                .map_err(Into::into);
        }
        // A byte alias cannot become array-backed Memory<byte>. Keep the
        // caller's Span rooted in call(), stage a synchronous operation, and
        // copy back only its successful prefix after the read task completes.
        let values = if read {
            let mut values = Vec::new();
            values
                .try_reserve_exact(count as usize)
                .map_err(|e| Error::ResourceLimit(e.to_string()))?;
            values.resize(count as usize, Value::I32(0));
            values
        } else {
            vm.span_elements(&args[1])?.1
        };
        let array = Value::Object(vm.make_array(TypeHandle::builtin(5), values)?);
        return vm
            .memory_from_array(&ty, array, 0, Some(count))
            .map(|memory| (memory, true))
            .map_err(Into::into);
    }
    Ok((args[1].clone(), false))
}
fn read_task(vm: &mut Runtime, reader: Value, memory: Value, token: Value) -> VmResult<ObjectRef> {
    start(
        vm,
        READ_VIEW,
        reader,
        Value::Null,
        memory,
        token,
        0,
        0,
        Some(TypeHandle::builtin(8)),
    )
}
fn write_task(vm: &mut Runtime, writer: Value, memory: Value, token: Value) -> VmResult<ObjectRef> {
    let mem = memory_type(vm, true);
    let ct = base::token_type(vm);
    let result = base::flush_task_type(vm);
    let value = base::invoke(
        vm,
        writer,
        false,
        "WriteAsync",
        &[mem, ct],
        result,
        &[memory, token],
    )?;
    flush_task(vm, value)
}
fn complete(
    vm: &mut Runtime,
    endpoint: Value,
    reader: bool,
    asynchronous: bool,
) -> VmResult<Value> {
    let error = vm.builtin_type("System.Exception");
    let result = if asynchronous {
        vm.builtin_type("System.Threading.Tasks.ValueTask")
    } else {
        TypeHandle::builtin(1)
    };
    base::invoke(
        vm,
        endpoint,
        reader,
        if asynchronous {
            "CompleteAsync"
        } else {
            "Complete"
        },
        &[error],
        result,
        &[Value::Null],
    )
}
fn begin(
    vm: &mut Runtime,
    task: ObjectRef,
    callback: Value,
    state: Value,
    read: bool,
) -> VmResult<Value> {
    begin_named(vm, task, callback, state, read, APM_RESULT)
}
pub(super) fn begin_named(
    vm: &mut Runtime,
    task: ObjectRef,
    callback: Value,
    state: Value,
    read: bool,
    name: &str,
) -> VmResult<Value> {
    let _task = vm.heap.root(task)?;
    let synchronous = vm.async_status(task)? >= SUCCEEDED;
    let ty = vm.builtin_type(name);
    let result = object(
        vm,
        ty,
        &[
            (TASK, Value::Object(task)),
            (APM_STATE, state),
            (APM_SYNC, Value::I32(i32::from(synchronous))),
            (APM_READ, Value::I32(i32::from(read))),
        ],
    )?;
    let _result = roots(vm, &result)?;
    if !matches!(callback, Value::Null) {
        if synchronous {
            vm.async_invoke_delegate(callback, vec![result.clone()])?;
        } else {
            let work = vm.async_work(APM_CALLBACK, callback, result.clone(), Value::Null)?;
            let _work = vm.heap.root(work)?;
            vm.async_add_waiter(task, work)?;
        }
    }
    Ok(result)
}
pub(super) fn callback(vm: &mut Runtime, work: &Value) -> VmResult<()> {
    let callback = get(vm, work, PAYLOAD)?;
    let result = get(vm, work, OTHER)?;
    vm.async_invoke_delegate(callback, vec![result])?;
    Ok(())
}
pub(super) fn apm_call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> VmResult<Option<Value>> {
    let returned = match e.name.as_str() {
        "get_IsCompleted" | "get_CompletedSynchronously" => TypeHandle::builtin(2),
        "get_AsyncState" => TypeHandle::builtin(28),
        "get_AsyncWaitHandle" => vm.builtin_type("System.Threading.WaitHandle"),
        _ => return Err(unsupported(e)),
    };
    if !shape(vm, e, args, true, 0, &[], &returned) {
        return Err(unsupported(e));
    }
    match e.name.as_str() {
        "get_CompletedSynchronously" => get(vm, &args[0], APM_SYNC).map(Some).map_err(Into::into),
        "get_AsyncState" => get(vm, &args[0], APM_STATE).map(Some).map_err(Into::into),
        _ => {
            let owner = vm.builtin_type("System.IAsyncResult");
            vm.async_interface_call(get(vm, &args[0], TASK)?, owner, &e.name, &[], returned, &[])
        }
    }
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    reader: bool,
) -> VmResult<Option<Value>> {
    if e.name == "CopyToAsync" && e.signature.params.len() != 3 {
        return stream_copy::call(vm, e, args);
    }
    let params = e
        .signature
        .params
        .iter()
        .map(|sig| vm.resolve_sig(e.assembly, sig, &e.owner.generic_args, &e.method_args))
        .collect::<Result<Vec<_>>>()?;
    let returned = vm.resolve_sig(
        e.assembly,
        &e.signature.return_type,
        &e.owner.generic_args,
        &e.method_args,
    )?;
    let endpoint = get(vm, &args[0], ENDPOINT)?;
    let boolean = TypeHandle::builtin(2);
    let integer = TypeHandle::builtin(8);
    let long = TypeHandle::builtin(10);
    let void = TypeHandle::builtin(1);
    let token_type = base::token_type(vm);
    let task = vm.builtin_type("System.Threading.Tasks.Task");
    let task_int = vm.async_task_type(Some(integer.clone()));
    let vt = vm.builtin_type("System.Threading.Tasks.ValueTask");
    let vt_int = vm.async_named_type("System.Threading.Tasks.ValueTask`1", &[integer.clone()]);
    let bytes = vm.compound_type(TypeHandle::builtin(5), CompoundTypeKind::Vector)?;
    let mem = memory_type(vm, !reader);
    let span = vm.async_named_type(
        if reader {
            "System.Span`1"
        } else {
            "System.ReadOnlySpan`1"
        },
        &[TypeHandle::builtin(5)],
    );
    let async_result = vm.builtin_type("System.IAsyncResult");
    let callback = vm.builtin_type("System.AsyncCallback");
    let stream = vm.builtin_type("System.IO.Stream");
    let seek = vm.builtin_type("System.IO.SeekOrigin");
    let method = e.name.as_str();
    let expected = match method {
        "get_CanRead" | "get_CanWrite" | "get_CanSeek" | "get_CanTimeout" => {
            (vec![], boolean.clone())
        }
        "get_Length" | "get_Position" => (vec![], long.clone()),
        "set_Position" | "SetLength" => (vec![long.clone()], void.clone()),
        "Seek" => (vec![long, seek], TypeHandle::builtin(10)),
        "get_ReadTimeout" | "get_WriteTimeout" => (vec![], integer.clone()),
        "set_ReadTimeout" | "set_WriteTimeout" => (vec![integer.clone()], void.clone()),
        "DisposeAsync" => (vec![], vt.clone()),
        "Dispose" if params == [boolean.clone()] => (vec![boolean.clone()], void.clone()),
        "Close" | "Dispose" | "Flush" => (vec![], void.clone()),
        "FlushAsync" if params.is_empty() => (vec![], task.clone()),
        "FlushAsync" => (vec![token_type.clone()], task.clone()),
        "ReadByte" => (vec![], integer.clone()),
        "WriteByte" => (vec![TypeHandle::builtin(5)], void.clone()),
        "Read" | "Write" if params.len() == 1 => (
            vec![span.clone()],
            if method == "Read" {
                integer.clone()
            } else {
                void.clone()
            },
        ),
        "Read" | "Write" => (
            vec![bytes.clone(), integer.clone(), integer.clone()],
            if method == "Read" {
                integer.clone()
            } else {
                void.clone()
            },
        ),
        "ReadAsync" | "WriteAsync" if params.len() == 2 => (
            vec![mem, token_type.clone()],
            if method == "ReadAsync" {
                vt_int
            } else {
                vt.clone()
            },
        ),
        "ReadAsync" | "WriteAsync" if params.len() == 3 => (
            vec![bytes.clone(), integer.clone(), integer.clone()],
            if method == "ReadAsync" {
                task_int.clone()
            } else {
                task.clone()
            },
        ),
        "ReadAsync" | "WriteAsync" => (
            vec![
                bytes.clone(),
                integer.clone(),
                integer.clone(),
                token_type.clone(),
            ],
            if method == "ReadAsync" {
                task_int
            } else {
                task.clone()
            },
        ),
        "BeginRead" | "BeginWrite" => (
            vec![
                bytes,
                integer.clone(),
                integer.clone(),
                callback,
                TypeHandle::builtin(28),
            ],
            async_result.clone(),
        ),
        "EndRead" | "EndWrite" => (
            vec![async_result],
            if method == "EndRead" {
                integer.clone()
            } else {
                void.clone()
            },
        ),
        "CopyTo" if params.len() == 1 => (vec![stream.clone()], void.clone()),
        "CopyTo" => (vec![stream.clone(), integer.clone()], void.clone()),
        "CopyToAsync" => (
            vec![stream.clone(), integer.clone(), token_type.clone()],
            task.clone(),
        ),
        _ => return Err(unsupported(e)),
    };
    // Opposite-direction Span and Memory methods still have their own valid signature.
    let mut expected = expected;
    if method.starts_with("Read") && !reader && params.len() == 1 {
        expected.0 = vec![vm.async_named_type("System.Span`1", &[TypeHandle::builtin(5)])];
    }
    if method == "Write" && reader && params.len() == 1 {
        expected.0 = vec![vm.async_named_type("System.ReadOnlySpan`1", &[TypeHandle::builtin(5)])];
    }
    if method == "ReadAsync" && !reader && params.len() == 2 {
        expected.0[0] = memory_type(vm, false);
    }
    if method == "WriteAsync" && reader && params.len() == 2 {
        expected.0[0] = memory_type(vm, true);
    }
    if params != expected.0
        || returned != expected.1
        || !shape(vm, e, args, true, 0, &params, &returned)
    {
        return Err(unsupported(e));
    }
    match method {
        "get_CanRead" => Ok(Some(Value::I32(i32::from(reader)))),
        "get_CanWrite" => Ok(Some(Value::I32(i32::from(!reader)))),
        "get_CanSeek" | "get_CanTimeout" => Ok(Some(Value::I32(0))),
        "get_Length" | "get_Position" | "set_Position" | "Seek" | "SetLength" => {
            Err(unsupported_stream())
        }
        "get_ReadTimeout" | "get_WriteTimeout" | "set_ReadTimeout" | "set_WriteTimeout" => Err(
            invalid_operation("Timeouts are not supported on this stream."),
        ),
        "Dispose" | "Close" | "DisposeAsync" => {
            if number(vm, &args[0], LEAVE)? != 0 {
                return if method == "DisposeAsync" {
                    vm.default_value(&vt).map(Some).map_err(Into::into)
                } else {
                    Ok(None)
                };
            }
            if method == "DisposeAsync" && !reader {
                return complete(vm, endpoint, false, true).map(Some);
            }
            let outcome = vm
                .with_exception_boundary(|vm| complete(vm, endpoint, reader, false))
                .map_err(|trap| vm.normalize_trap(trap));
            if method != "DisposeAsync" {
                outcome?;
                return Ok(None);
            }
            match outcome {
                Ok(_) => vm.default_value(&vt).map(Some).map_err(Into::into),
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
        "Flush" | "FlushAsync" => {
            let token = args.get(1).cloned().unwrap_or(default_token(vm)?);
            let task = if reader {
                // Stream's default FlushAsync observes pre-cancellation before its no-op Flush.
                if method == "FlushAsync" && vm.async_token_cancelled(&token)? {
                    base::canceled_task(vm, token)?.as_object()?
                } else {
                    let task = vm.async_new_task(None)?;
                    vm.async_complete(task, SUCCEEDED, Value::Null, Value::Null)?;
                    task
                }
            } else {
                let returned = base::flush_task_type(vm);
                let value = base::invoke(
                    vm,
                    endpoint,
                    false,
                    "FlushAsync",
                    &[token_type],
                    returned,
                    &[token],
                )?;
                flush_task(vm, value)?
            };
            if method == "Flush" {
                vm.async_result(task, false)?;
                Ok(None)
            } else {
                Ok(Some(Value::Object(task)))
            }
        }
        "EndRead" | "EndWrite" => {
            if matches!(args[1], Value::Null) {
                return Err(
                    vm.completion_parameter_error("System.ArgumentNullException", "asyncResult")
                );
            }
            let actual = vm.value_type(&args[1])?;
            if vm.base_type_name(&actual)? != APM_RESULT
                || method == "EndRead" && number(vm, &args[1], APM_READ)? == 0
            {
                return Err(
                    vm.completion_parameter_error("System.ArgumentException", "asyncResult")
                );
            }
            let task = get(vm, &args[1], TASK)?.as_object()?;
            let value = vm.async_result(task, false)?;
            Ok(if method == "EndRead" { value } else { None })
        }
        "CopyTo" => {
            if matches!(args[1], Value::Null) {
                return Err(
                    vm.completion_parameter_error("System.ArgumentNullException", "destination")
                );
            }
            let requested = args.get(2).map(Value::as_i32).transpose()?.unwrap_or(81920);
            if requested <= 0 {
                return Err(vm.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "bufferSize",
                ));
            }
            if !reader {
                return Err(unsupported_stream());
            }
            let writable = vm
                .async_interface_call(
                    args[1].clone(),
                    stream.clone(),
                    "get_CanWrite",
                    &[],
                    boolean.clone(),
                    &[],
                )?
                .ok_or_else(|| invalid("CanWrite returned void"))?
                .as_i32()?
                != 0;
            if !writable {
                let readable = vm
                    .async_interface_call(
                        args[1].clone(),
                        stream.clone(),
                        "get_CanRead",
                        &[],
                        boolean,
                        &[],
                    )?
                    .ok_or_else(|| invalid("CanRead returned void"))?
                    .as_i32()?
                    != 0;
                return Err(managed(
                    if readable {
                        "System.NotSupportedException"
                    } else {
                        "System.ObjectDisposedException"
                    },
                    "Destination cannot be written.",
                )
                .into());
            }
            let count = if requested as usize > 1 << 30 {
                requested as usize
            } else {
                (requested as usize).max(16).next_power_of_two()
            };
            let mut values = Vec::new();
            values
                .try_reserve_exact(count)
                .map_err(|error| Error::ResourceLimit(error.to_string()))?;
            values.resize(count, Value::I32(0));
            let array = Value::Object(vm.make_array(TypeHandle::builtin(5), values)?);
            let _array = roots(vm, &array)?;
            let writable = memory_type(vm, false);
            let memory = vm.memory_from_array(&writable, array.clone(), 0, None)?;
            let token = default_token(vm)?;
            let array_type = vm.compound_type(TypeHandle::builtin(5), CompoundTypeKind::Vector)?;
            loop {
                tick(vm)?;
                let task = read_task(vm, endpoint.clone(), memory.clone(), token.clone())?;
                let _task = vm.heap.root(task)?;
                let count = vm
                    .async_result(task, false)?
                    .ok_or_else(|| invalid("Read returned void"))?
                    .as_i32()?;
                if count == 0 {
                    break;
                }
                vm.async_interface_call(
                    args[1].clone(),
                    stream.clone(),
                    "Write",
                    &[array_type.clone(), integer.clone(), integer.clone()],
                    void.clone(),
                    &[array.clone(), Value::I32(0), Value::I32(count)],
                )?;
            }
            Ok(None)
        }
        "CopyToAsync" => {
            if matches!(args[1], Value::Null) {
                return Err(
                    vm.completion_parameter_error("System.ArgumentNullException", "destination")
                );
            }
            if args[2].as_i32()? <= 0 {
                return Err(vm.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "bufferSize",
                ));
            }
            if !reader {
                return Err(unsupported_stream());
            }
            let can_write = vm
                .async_interface_call(
                    args[1].clone(),
                    stream.clone(),
                    "get_CanWrite",
                    &[],
                    boolean.clone(),
                    &[],
                )?
                .ok_or_else(|| invalid("CanWrite returned void"))?
                .as_i32()?
                != 0;
            if !can_write {
                let can_read = vm
                    .async_interface_call(
                        args[1].clone(),
                        stream.clone(),
                        "get_CanRead",
                        &[],
                        boolean,
                        &[],
                    )?
                    .ok_or_else(|| invalid("CanRead returned void"))?
                    .as_i32()?
                    != 0;
                return Err(managed(
                    if can_read {
                        "System.NotSupportedException"
                    } else {
                        "System.ObjectDisposedException"
                    },
                    "Destination cannot be written.",
                )
                .into());
            }
            base::invoke(
                vm,
                endpoint,
                true,
                "CopyToAsync",
                &[stream, token_type],
                task,
                &[args[1].clone(), args[3].clone()],
            )
            .map(Some)
        }
        _ => {
            let reading = matches!(method, "Read" | "ReadAsync" | "ReadByte" | "BeginRead");
            if reading != reader {
                return Err(unsupported_stream());
            }
            let byte = matches!(method, "ReadByte" | "WriteByte");
            let span_input = matches!(method, "Read" | "Write") && params.len() == 1;
            let _span = if span_input {
                vm.span_root(&args[1])?
            } else {
                None
            };
            let (memory, temporary) = if byte {
                let array = Value::Object(vm.make_array(
                    TypeHandle::builtin(5),
                    vec![if reading {
                        Value::I32(0)
                    } else {
                        args[1].clone()
                    }],
                )?);
                let ty = memory_type(vm, !reading);
                (vm.memory_from_array(&ty, array, 0, Some(1))?, false)
            } else {
                region(vm, args, reading, span_input)?
            };
            let _memory = roots(vm, &memory)?;
            let token = if method.ends_with("Async") {
                if params.len() == 2 {
                    args[2].clone()
                } else if params.len() == 4 {
                    args[4].clone()
                } else {
                    default_token(vm)?
                }
            } else {
                default_token(vm)?
            };
            let task = if reading {
                read_task(vm, endpoint, memory.clone(), token)?
            } else {
                write_task(vm, endpoint, memory.clone(), token)?
            };
            let _task = vm.heap.root(task)?;
            if method.starts_with("Begin") {
                return begin(vm, task, args[4].clone(), args[5].clone(), reading).map(Some);
            }
            if method.ends_with("Async") {
                return Ok(Some(if params.len() == 2 {
                    task_value(vm, task, reading.then(|| integer))
                } else {
                    Value::Object(task)
                }));
            }
            let output = vm.async_result(task, false)?;
            if temporary && reading {
                let count = output
                    .as_ref()
                    .ok_or_else(|| invalid("Read returned void"))?
                    .as_i32()?;
                let available = vm.memory_parts(&memory)?.3;
                if count < 0 || count > available {
                    return Err(managed("System.IO.IOException", "Stream was too long.").into());
                }
                let values = vm.memory_elements(&memory)?;
                vm.span_write_values(&args[1], 0, &values[..count as usize])?;
            }
            if method == "ReadByte" {
                let count = output
                    .ok_or_else(|| invalid("Read returned void"))?
                    .as_i32()?;
                return Ok(Some(if count == 0 {
                    Value::I32(-1)
                } else {
                    vm.memory_elements(&memory)?[0].clone()
                }));
            }
            Ok(if reading { output } else { None })
        }
    }
}
pub(super) fn step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    if number(vm, state, OP)? == FLUSH_VIEW {
        if number(vm, state, STAGE)? == 0 {
            return Ok(Step::Await(get(vm, state, INPUT)?, 1));
        }
        if number(vm, &get(vm, state, VALUE)?, R_CANCELED)? != 0 {
            base::canceled(vm, false)?;
        }
        return Ok(Step::Return(Value::Null));
    }
    if number(vm, state, STAGE)? == 0 {
        return base::read(vm, get(vm, state, RECEIVER)?, get(vm, state, TOKEN)?)
            .map(|value| Step::Await(value, 1));
    }
    let result = get(vm, state, VALUE)?;
    // PipeReaderStream obtains buffer.Span after the await, before it enters
    // HandleReadResult (including canceled and empty results). Keep that exact
    // destination span rooted while source segment GetSpan callbacks run.
    let destination = get(vm, state, INPUT)?;
    let destination_span = vm.memory_span(&destination)?;
    let _destination_span = roots(vm, &destination_span)?;
    let (_, _, _, available) = vm.span_parts(&destination_span)?;
    if number(vm, &result, R_CANCELED)? != 0 {
        base::canceled(vm, true)?;
    }
    let sequence = get(vm, &result, R_BUFFER)?;
    let (start, end, _) = vm.sequence_bounds(&sequence)?;
    put(vm, state, CONSUMED, start.clone())?;
    put(vm, state, ACTIVE, Value::I32(1))?;
    let length = vm.sequence_length(&sequence)?;
    if length != 0 {
        let count = length.min(available as i64) as i32;
        let consumed = if count as i64 == length {
            end
        } else {
            vm.sequence_seek(&sequence, count as i64, &start, &TypeHandle::builtin(5))?
        };
        put(vm, state, CONSUMED, consumed.clone())?;
        if count != 0 {
            let slice =
                vm.sequence_slice_positions(&sequence, start, consumed, &TypeHandle::builtin(5))?;
            let values = vm.sequence_elements(&slice, &TypeHandle::builtin(5))?;
            let bytes = values
                .iter()
                .map(|value| value.as_i32().map(|v| v as u8))
                .collect::<Result<Vec<_>>>()?;
            let values = bytes
                .iter()
                .map(|byte| Value::I32(i32::from(*byte)))
                .collect::<Vec<_>>();
            vm.span_write_values(&destination_span, 0, &values)?;
        }
        return Ok(Step::Return(Value::I32(count)));
    }
    if number(vm, &result, R_COMPLETE)? != 0 {
        return Ok(Step::Return(Value::I32(0)));
    }
    Err(invalid_operation(
        "The PipeReader returned an invalid zero-byte read.",
    ))
}
pub(super) fn cleanup(vm: &mut Runtime, state: &Value) -> VmResult<()> {
    if number(vm, state, OP)? == READ_VIEW && number(vm, state, ACTIVE)? != 0 {
        put(vm, state, ACTIVE, Value::I32(0))?;
        base::advance(
            vm,
            get(vm, state, RECEIVER)?,
            get(vm, state, CONSUMED)?,
            None,
        )?;
    }
    Ok(())
}
