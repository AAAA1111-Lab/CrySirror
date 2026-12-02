//! Base Stream copying is resumable and calls the actual asynchronous overrides.
use super::*;
use loops::*;
pub(super) const STREAM_COPY: i32 = 9;
fn token(vm: &mut Runtime) -> Result<Value> {
    let ty = base::token_type(vm);
    vm.default_value(&ty)
}
fn property(vm: &mut Runtime, value: Value, name: &str, returned: TypeHandle) -> VmResult<Value> {
    let owner = vm.builtin_type("System.IO.Stream");
    vm.async_interface_call(value, owner, name, &[], returned, &[])?
        .ok_or_else(|| invalid("Stream property returned void").into())
}
fn default_size(vm: &mut Runtime, stream: Value) -> VmResult<i32> {
    if property(vm, stream.clone(), "get_CanSeek", TypeHandle::builtin(2))?.as_i32()? == 0 {
        return Ok(81920);
    }
    let length = property(vm, stream.clone(), "get_Length", TypeHandle::builtin(10))?.as_i64()?;
    let position = property(vm, stream, "get_Position", TypeHandle::builtin(10))?.as_i64()?;
    Ok((length - position).clamp(1, 81920) as i32)
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> VmResult<Option<Value>> {
    let stream = vm.builtin_type("System.IO.Stream");
    let ct = base::token_type(vm);
    let integer = TypeHandle::builtin(8);
    let task = vm.builtin_type("System.Threading.Tasks.Task");
    let params = e
        .signature
        .params
        .iter()
        .map(|sig| vm.resolve_sig(e.assembly, sig, &e.owner.generic_args, &e.method_args))
        .collect::<Result<Vec<_>>>()?;
    let valid = params == [stream.clone()]
        || params == [stream.clone(), ct.clone()]
        || params == [stream.clone(), integer.clone()]
        || params == [stream.clone(), integer.clone(), ct.clone()];
    if !valid || !shape(vm, e, args, true, 0, &params, &task) {
        return Err(unsupported(e));
    }
    let size = if params.get(1) == Some(&integer) {
        args[2].as_i32()?
    } else {
        default_size(vm, args[0].clone())?
    };
    let cancellation = if params.last() == Some(&ct) {
        args.last().cloned().unwrap()
    } else {
        token(vm)?
    };
    if params.len() != 3 {
        return vm.async_interface_call(
            args[0].clone(),
            stream.clone(),
            "CopyToAsync",
            &[stream, integer, ct],
            task,
            &[args[1].clone(), Value::I32(size), cancellation],
        );
    }
    if matches!(args[1], Value::Null) {
        return Err(vm.completion_parameter_error("System.ArgumentNullException", "destination"));
    }
    if size <= 0 {
        return Err(
            vm.completion_parameter_error("System.ArgumentOutOfRangeException", "bufferSize")
        );
    }
    if property(vm, args[0].clone(), "get_CanRead", TypeHandle::builtin(2))?.as_i32()? == 0 {
        let writable =
            property(vm, args[0].clone(), "get_CanWrite", TypeHandle::builtin(2))?.as_i32()? != 0;
        return Err(managed(
            if writable {
                "System.NotSupportedException"
            } else {
                "System.ObjectDisposedException"
            },
            "Source cannot be read.",
        )
        .into());
    }
    if property(vm, args[1].clone(), "get_CanWrite", TypeHandle::builtin(2))?.as_i32()? == 0 {
        let readable =
            property(vm, args[1].clone(), "get_CanRead", TypeHandle::builtin(2))?.as_i32()? != 0;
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
    if vm.async_token_cancelled(&cancellation)? {
        return base::canceled_task(vm, cancellation).map(Some);
    }
    let actual = vm.value_type(&args[0])?;
    let memory = vm.base_type_name(&actual)? == "System.IO.MemoryStream";
    start(
        vm,
        STREAM_COPY,
        args[0].clone(),
        args[1].clone(),
        Value::Null,
        cancellation,
        size,
        i32::from(memory),
        None,
    )
    .map(|task| Some(Value::Object(task)))
}
pub(super) fn step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let stage = number(vm, state, STAGE)?;
    let source = get(vm, state, RECEIVER)?;
    let destination = get(vm, state, OTHER_VALUE)?;
    let token = get(vm, state, TOKEN)?;
    if number(vm, state, FLAGS)? != 0 {
        if stage != 0 {
            return Ok(Step::Return(Value::Null));
        }
        let (array, offset, count) = vm.io_memory_async_copy_source(source.as_object()?)?;
        if count == 0 {
            return Ok(Step::Return(Value::Null));
        }
        let _array = roots(vm, &array)?;
        let owner = vm.builtin_type("System.IO.Stream");
        let array_type = vm.compound_type(TypeHandle::builtin(5), CompoundTypeKind::Vector)?;
        let ct = base::token_type(vm);
        let task = vm.builtin_type("System.Threading.Tasks.Task");
        let value = vm
            .async_interface_call(
                destination,
                owner,
                "WriteAsync",
                &[
                    array_type,
                    TypeHandle::builtin(8),
                    TypeHandle::builtin(8),
                    ct,
                ],
                task,
                &[array, Value::I32(offset), Value::I32(count), token],
            )?
            .ok_or_else(|| invalid("Stream.WriteAsync returned void"))?;
        return Ok(Step::Await(value, 1));
    }
    if stage == 0 {
        let minimum = number(vm, state, MINIMUM)? as usize;
        let count = if minimum > 1 << 30 {
            minimum
        } else {
            minimum.max(16).next_power_of_two()
        };
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|error| Error::ResourceLimit(error.to_string()))?;
        values.resize(count, Value::I32(0));
        let array = Value::Object(vm.make_array(TypeHandle::builtin(5), values)?);
        let _array = roots(vm, &array)?;
        let writable = memory_type(vm, false);
        let memory = vm.memory_from_array(&writable, array, 0, None)?;
        put(vm, state, INPUT, memory)?;
        put(vm, state, STAGE, Value::I32(1))?;
        return Ok(Step::Continue);
    }
    if stage == 1 {
        return base::stream_read(vm, source, get(vm, state, INPUT)?, token)
            .map(|value| Step::Await(value, 2));
    }
    if stage == 2 {
        let count = get(vm, state, VALUE)?.as_i32()?;
        if count == 0 {
            return Ok(Step::Return(Value::Null));
        }
        let input = get(vm, state, INPUT)?;
        let readonly = memory_type(vm, true);
        let memory = vm.memory_slice_view(&readonly, &input, 0, Some(count))?;
        return base::stream_write(vm, destination, memory, token)
            .map(|value| Step::Await(value, 3));
    }
    put(vm, state, STAGE, Value::I32(1))?;
    Ok(Step::Continue)
}
