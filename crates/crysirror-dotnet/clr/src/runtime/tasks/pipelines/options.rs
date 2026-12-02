use super::*;

pub(super) fn scheduler(vm: &mut Runtime, inline: bool) -> Result<Value> {
    let ty = vm.builtin_type(if inline { INLINE } else { POOL_SCHEDULER });
    let key = field(&ty, SINGLETON);
    if let Some(value) = vm.statics.get(&key) {
        return Ok(value.clone());
    }
    let value = object(vm, ty, &[])?;
    vm.statics.insert(key, value.clone());
    Ok(value)
}
fn initialize(vm: &mut Runtime, receiver: &Value, values: &[(u32, Value)]) -> Result<()> {
    let ty = vm.value_type(receiver)?;
    vm.heap.mutate_data(receiver.as_object()?, |data| {
        let ObjectData::Instance { fields, .. } = data else {
            return Err(invalid("Pipe options are not an object"));
        };
        fields
            .try_reserve(values.len())
            .map_err(|error| Error::ResourceLimit(error.to_string()))?;
        for (key, value) in values {
            fields.insert(field(&ty, *key), value.clone());
        }
        Ok(())
    })
}
pub(super) fn default(vm: &mut Runtime) -> VmResult<Value> {
    let ty = vm.builtin_type(OPTIONS);
    let key = field(&ty, SINGLETON);
    if let Some(value) = vm.statics.get(&key) {
        return Ok(value.clone());
    }
    let value = object(vm, ty, &[])?;
    let _value = roots(vm, &value)?;
    initialize_pipe(
        vm,
        &value,
        &[
            Value::Null,
            Value::Null,
            Value::Null,
            Value::I64(-1),
            Value::I64(-1),
            Value::I32(-1),
            Value::I32(1),
        ],
    )?;
    vm.statics.insert(key, value.clone());
    Ok(value)
}
fn initialize_pipe(vm: &mut Runtime, receiver: &Value, args: &[Value]) -> VmResult<()> {
    let pause = args[3].as_i64()?;
    let resume = args[4].as_i64()?;
    let minimum = args[5].as_i32()?;
    for (bad, param) in [
        (pause < -1, "pauseWriterThreshold"),
        (
            resume < -1 || resume > 0 && pause >= 0 && resume > pause,
            "resumeWriterThreshold",
        ),
    ] {
        if bad {
            return Err(vm.completion_parameter_error("System.ArgumentOutOfRangeException", param));
        }
    }
    let pool = if matches!(args[0], Value::Null) {
        vm.buffer_shared_pool(&TypeHandle::builtin(5))?
    } else {
        args[0].clone()
    };
    let reader = if matches!(args[1], Value::Null) {
        scheduler(vm, false)?
    } else {
        args[1].clone()
    };
    let writer = if matches!(args[2], Value::Null) {
        scheduler(vm, false)?
    } else {
        args[2].clone()
    };
    initialize(
        vm,
        receiver,
        &[
            (O_POOL, pool),
            (O_READER, reader),
            (O_WRITER, writer),
            (O_PAUSE, Value::I64(if pause < 0 { 65536 } else { pause })),
            (
                O_RESUME,
                Value::I64(if resume < 0 { 32768 } else { resume }),
            ),
            (
                O_MINIMUM,
                Value::I32(if minimum == -1 { 4096 } else { minimum }),
            ),
            (O_SYNC, Value::I32(i32::from(args[6].as_i32()? != 0))),
        ],
    )?;
    Ok(())
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    name: &str,
    params: &[TypeHandle],
    returned: &TypeHandle,
) -> VmResult<Option<Value>> {
    let void = TypeHandle::builtin(1);
    let boolean = TypeHandle::builtin(2);
    let integer = TypeHandle::builtin(8);
    let long = TypeHandle::builtin(10);
    let obj = TypeHandle::builtin(28);
    let pool = vm.async_named_type("System.Buffers.MemoryPool`1", &[TypeHandle::builtin(5)]);
    let schedule = vm.builtin_type(SCHEDULER);
    if matches!(name, SCHEDULER | INLINE | POOL_SCHEDULER) {
        let callback = vm.async_named_type("System.Action`1", &[obj.clone()]);
        let (instance, expected, result) = match e.name.as_str() {
            ".ctor" => (true, vec![], void.clone()),
            "get_Inline" | "get_ThreadPool" => (false, vec![], schedule),
            "Schedule" => (true, vec![callback, obj], void),
            _ => return Err(unsupported(e)),
        };
        if params != expected
            || *returned != result
            || !shape(vm, e, args, instance, 0, params, returned)
        {
            return Err(unsupported(e));
        }
        return match e.name.as_str() {
            ".ctor" => Ok(None),
            "get_Inline" | "get_ThreadPool" => scheduler(vm, e.name == "get_Inline")
                .map(Some)
                .map_err(Into::into),
            _ => {
                let actual = vm.value_type(&args[0])?;
                let actual = vm.base_type_name(&actual)?;
                if matches!(args[1], Value::Null) {
                    return if actual == INLINE {
                        Err(managed("System.NullReferenceException", "null action").into())
                    } else {
                        Err(vm
                            .completion_parameter_error("System.ArgumentNullException", "callBack"))
                    };
                }
                if actual == INLINE {
                    vm.async_invoke_delegate(args[1].clone(), vec![args[2].clone()])?;
                } else if actual == POOL_SCHEDULER {
                    let work =
                        vm.async_work(ACTION, args[1].clone(), args[2].clone(), Value::Null)?;
                    let _work = vm.heap.root(work)?;
                    put(vm, &Value::Object(work), HAS_STATE, Value::I32(1))?;
                    put(
                        vm,
                        &Value::Object(work),
                        POOL_DISPATCH,
                        Value::I32(i32::from(crate::platform::supports_native_threads())),
                    )?;
                    vm.async_enqueue(work)?;
                } else {
                    return Err(unsupported(e));
                }
                Ok(None)
            }
        };
    }
    if e.name == "get_Default" && name == OPTIONS {
        let ty = vm.builtin_type(OPTIONS);
        if !shape(vm, e, args, false, 0, &[], &ty) {
            return Err(unsupported(e));
        }
        return default(vm).map(Some);
    }
    if e.name == ".ctor" {
        let expected = match name {
            OPTIONS => vec![
                pool,
                schedule.clone(),
                schedule,
                long.clone(),
                long,
                integer.clone(),
                boolean.clone(),
            ],
            STREAM_READER_OPTIONS => {
                let mut p = vec![pool, integer.clone(), integer, boolean.clone()];
                if params.len() == 5 {
                    p.push(boolean);
                }
                p
            }
            STREAM_WRITER_OPTIONS => vec![pool, integer, boolean],
            _ => return Err(unsupported(e)),
        };
        if params != expected || *returned != void || !shape(vm, e, args, true, 0, params, returned)
        {
            return Err(unsupported(e));
        }
        if name == OPTIONS {
            initialize_pipe(vm, &args[0], &args[1..])?;
            return Ok(None);
        }
        let minimum = match args[2].as_i32()? {
            -1 => 4096,
            value => value,
        };
        let reader = name == STREAM_READER_OPTIONS;
        if minimum <= 0 {
            return Err(vm.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                if reader {
                    "bufferSize"
                } else {
                    "minimumBufferSize"
                },
            ));
        }
        let read_minimum = if reader {
            match args[3].as_i32()? {
                -1 => 1024,
                value => value,
            }
        } else {
            0
        };
        if reader && read_minimum <= 0 {
            return Err(vm.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                "minimumReadSize",
            ));
        }
        let pool = if matches!(args[1], Value::Null) {
            vm.buffer_shared_pool(&TypeHandle::builtin(5))?
        } else {
            args[1].clone()
        };
        let mut values = vec![
            (O_POOL, pool),
            (O_MINIMUM, Value::I32(minimum)),
            (
                O_LEAVE,
                Value::I32(i32::from(args[if reader { 4 } else { 3 }].as_i32()? != 0)),
            ),
        ];
        if reader {
            values.push((O_READ_MIN, Value::I32(read_minimum)));
            values.push((
                O_ZERO,
                Value::I32(i32::from(
                    args.get(5).map(Value::as_i32).transpose()?.unwrap_or(0) != 0,
                )),
            ));
        }
        initialize(vm, &args[0], &values)?;
        return Ok(None);
    }
    let (key, result) = match e.name.as_str() {
        "get_Pool" => (O_POOL, pool),
        "get_ReaderScheduler" if name == OPTIONS => (O_READER, schedule.clone()),
        "get_WriterScheduler" if name == OPTIONS => (O_WRITER, schedule),
        "get_PauseWriterThreshold" if name == OPTIONS => (O_PAUSE, long.clone()),
        "get_ResumeWriterThreshold" if name == OPTIONS => (O_RESUME, long),
        "get_MinimumSegmentSize" if name == OPTIONS => (O_MINIMUM, integer.clone()),
        "get_BufferSize" if name == STREAM_READER_OPTIONS => (O_MINIMUM, integer.clone()),
        "get_MinimumBufferSize" if name == STREAM_WRITER_OPTIONS => (O_MINIMUM, integer.clone()),
        "get_MinimumReadSize" if name == STREAM_READER_OPTIONS => (O_READ_MIN, integer),
        "get_UseSynchronizationContext" if name == OPTIONS => (O_SYNC, boolean.clone()),
        "get_LeaveOpen" if name != OPTIONS => (O_LEAVE, boolean.clone()),
        "get_UseZeroByteReads" if name == STREAM_READER_OPTIONS => (O_ZERO, boolean),
        _ => return Err(unsupported(e)),
    };
    if !shape(vm, e, args, true, 0, &[], &result) {
        return Err(unsupported(e));
    }
    Ok(Some(get(vm, &args[0], key)?))
}
