//! Pipe ownership, segment boundaries, commit points, and reader progress.
use super::*;
#[cfg(test)]
mod tests;

pub(super) const P_OPTIONS: u32 = 0xfe12_0101;
const P_READER: u32 = 0xfe12_0102;
const P_WRITER: u32 = 0xfe12_0103;
const P_HEAD: u32 = 0xfe12_0104;
const P_TAIL: u32 = 0xfe12_0105;
const P_INDEX: u32 = 0xfe12_0106;
const P_END: u32 = 0xfe12_0107;
const P_END_INDEX: u32 = 0xfe12_0108;
const P_CONSUMED: u32 = 0xfe12_0109;
const P_COMMITTED: u32 = 0xfe12_010a;
const P_ADVANCED: u32 = 0xfe12_010b;
const P_EXAMINED: u32 = 0xfe12_010c;
const P_ACTIVE: u32 = 0xfe12_010d;
pub(super) const P_READER_DONE: u32 = 0xfe12_010e;
pub(super) const P_WRITER_DONE: u32 = 0xfe12_010f;
pub(super) const P_READER_ERROR: u32 = 0xfe12_0110;
pub(super) const P_WRITER_ERROR: u32 = 0xfe12_0111;
pub(super) const P_READ_OP: u32 = 0xfe12_0112;
pub(super) const P_FLUSH_OP: u32 = 0xfe12_0113;
const P_CANCEL_READ: u32 = 0xfe12_0114;
const P_CANCEL_FLUSH: u32 = 0xfe12_0115;
const P_OFFSET: u32 = 0xfe12_0116;
const P_READ_HEAD: u32 = 0xfe12_0117;
const P_READ_END: u32 = 0xfe12_0118;
const P_READ_INDEX: u32 = 0xfe12_0119;
const P_READ_END_INDEX: u32 = 0xfe12_011a;
pub(super) const P_EPOCH: u32 = 0xfe12_011b;
const ENDPOINT_PIPE: u32 = 0xfe12_0120;
const S_OWNER: u32 = 0xfe12_0201;
const S_MEMORY: u32 = 0xfe12_0202;
const S_USED: u32 = 0xfe12_0203;

fn byte() -> TypeHandle {
    TypeHandle::builtin(5)
}
fn state_fields(options: Value, reader: Value, writer: Value) -> Vec<(u32, Value)> {
    let mut values = vec![(P_OPTIONS, options), (P_READER, reader), (P_WRITER, writer)];
    for key in [
        P_HEAD,
        P_TAIL,
        P_END,
        P_READER_ERROR,
        P_WRITER_ERROR,
        P_READ_OP,
        P_FLUSH_OP,
        P_READ_HEAD,
        P_READ_END,
        completions::ON_READER,
        completions::ON_WRITER,
    ] {
        values.push((key, Value::Null));
    }
    for key in [
        P_INDEX,
        P_END_INDEX,
        P_ACTIVE,
        P_READER_DONE,
        P_WRITER_DONE,
        P_CANCEL_READ,
        P_CANCEL_FLUSH,
        P_OFFSET,
        P_READ_INDEX,
        P_READ_END_INDEX,
        P_EPOCH,
    ] {
        values.push((key, Value::I32(0)));
    }
    for key in [P_CONSUMED, P_COMMITTED, P_ADVANCED, P_EXAMINED] {
        values.push((key, Value::I64(0)));
    }
    values
}
fn initialize(
    vm: &mut Runtime,
    pipe: &Value,
    options: Value,
    reader: Value,
    writer: Value,
) -> Result<()> {
    let values = state_fields(options, reader, writer);
    let ty = vm.value_type(pipe)?;
    vm.heap.mutate_data(pipe.as_object()?, |data| {
        let ObjectData::Instance { fields, .. } = data else {
            return Err(invalid("Pipe is not an object"));
        };
        fields
            .try_reserve(values.len())
            .map_err(|e| Error::ResourceLimit(e.to_string()))?;
        for (key, value) in values {
            fields.insert(field(&ty, key), value);
        }
        Ok(())
    })
}
pub(super) fn owner(vm: &Runtime, endpoint: &Value) -> Result<Value> {
    get(vm, endpoint, ENDPOINT_PIPE)
}
pub(super) fn buffer(vm: &mut Runtime, pipe: &Value) -> Result<Value> {
    let head = get(vm, pipe, P_HEAD)?;
    let tail = get(vm, pipe, P_END)?;
    if matches!(head, Value::Null) || matches!(tail, Value::Null) {
        let ty = sequence_type(vm);
        return vm.default_value(&ty);
    }
    let a = vm.sequence_position(head, number(vm, pipe, P_INDEX)?);
    let b = vm.sequence_position(tail, number(vm, pipe, P_END_INDEX)?);
    Ok(vm.sequence_from_positions(&byte(), a, b, true))
}
fn throw_error(vm: &Runtime, pipe: &Value, key: u32) -> VmResult<()> {
    if let Value::Object(error) = get(vm, pipe, key)? {
        return Err(Trap::Exception(error));
    }
    Ok(())
}
fn reading_allowed(vm: &Runtime, pipe: &Value) -> VmResult<()> {
    if number(vm, pipe, P_READER_DONE)? != 0 {
        return Err(invalid_operation(
            "Reading is not allowed after reader was completed.",
        ));
    }
    if number(vm, pipe, P_ACTIVE)? != 0
        && (wide(vm, pipe, P_COMMITTED)? > wide(vm, pipe, P_CONSUMED)?
            || number(vm, pipe, P_WRITER_DONE)? != 0)
    {
        return Err(invalid_operation("Reading is already in progress."));
    }
    Ok(())
}
fn read_ready(vm: &Runtime, pipe: &Value, minimum: i32) -> Result<bool> {
    Ok(number(vm, pipe, P_WRITER_DONE)? != 0
        || number(vm, pipe, P_CANCEL_READ)? != 0
        || wide(vm, pipe, P_COMMITTED)? > wide(vm, pipe, P_EXAMINED)?
            && wide(vm, pipe, P_COMMITTED)? - wide(vm, pipe, P_CONSUMED)? >= minimum as i64)
}
pub(super) fn take_read(vm: &mut Runtime, pipe: &Value, canceled: bool) -> VmResult<Value> {
    reading_allowed(vm, pipe)?;
    throw_error(vm, pipe, P_WRITER_ERROR)?;
    let sequence = buffer(vm, pipe)?;
    if vm.sequence_length(&sequence)? != wide(vm, pipe, P_COMMITTED)? - wide(vm, pipe, P_CONSUMED)?
    {
        return Err(invalid("Pipe segment positions disagree with committed byte count").into());
    }
    let complete = number(vm, pipe, P_WRITER_DONE)? != 0;
    put(vm, pipe, P_ACTIVE, Value::I32(1))?;
    for (source, target) in [
        (P_HEAD, P_READ_HEAD),
        (P_END, P_READ_END),
        (P_INDEX, P_READ_INDEX),
        (P_END_INDEX, P_READ_END_INDEX),
    ] {
        put(vm, pipe, target, get(vm, pipe, source)?)?;
    }
    Ok(read_result(vm, sequence, canceled, complete))
}
pub(super) fn current_flush(vm: &mut Runtime, pipe: &Value, canceled: bool) -> VmResult<Value> {
    throw_error(vm, pipe, P_READER_ERROR)?;
    Ok(flush_result(
        vm,
        canceled,
        number(vm, pipe, P_READER_DONE)? != 0,
    ))
}
fn wake_read(vm: &mut Runtime, pipe: &Value) -> VmResult<()> {
    let operation = get(vm, pipe, P_READ_OP)?;
    if !matches!(operation, Value::Null)
        && read_ready(vm, pipe, operations::minimum(vm, &operation)?)?
    {
        operations::ready(vm, &operation)?;
    }
    Ok(())
}
fn wake_flush(vm: &mut Runtime, pipe: &Value) -> VmResult<()> {
    let operation = get(vm, pipe, P_FLUSH_OP)?;
    if matches!(operation, Value::Null) {
        return Ok(());
    }
    let options = get(vm, pipe, P_OPTIONS)?;
    let remaining = wide(vm, pipe, P_COMMITTED)? - wide(vm, pipe, P_EXAMINED)?;
    if number(vm, pipe, P_READER_DONE)? != 0
        || remaining < wide(vm, &options, O_RESUME)?
        || remaining == 0
    {
        operations::ready(vm, &operation)?;
    }
    Ok(())
}
fn commit(vm: &mut Runtime, pipe: &Value) -> VmResult<()> {
    let advanced = wide(vm, pipe, P_ADVANCED)?;
    let pending = get(vm, pipe, P_READ_OP)?;
    if !matches!(pending, Value::Null)
        && (number(vm, pipe, P_WRITER_DONE)? != 0
            || advanced > wide(vm, pipe, P_EXAMINED)?
                && advanced - wide(vm, pipe, P_CONSUMED)?
                    >= operations::minimum(vm, &pending)? as i64)
    {
        operations::preflight(vm, &pending)?;
    }
    if advanced != wide(vm, pipe, P_COMMITTED)? {
        put(vm, pipe, P_END, get(vm, pipe, P_TAIL)?)?;
        put(
            vm,
            pipe,
            P_END_INDEX,
            Value::I32(number(vm, pipe, P_OFFSET)?),
        )?;
        put(vm, pipe, P_COMMITTED, Value::I64(advanced))?;
    }
    wake_read(vm, pipe)
}
fn write_memory(vm: &mut Runtime, pipe: &Value, hint: i32) -> VmResult<Value> {
    if hint < 0 {
        return Err(
            vm.completion_parameter_error("System.ArgumentOutOfRangeException", "minimumSize")
        );
    }
    if number(vm, pipe, P_WRITER_DONE)? != 0 {
        return Err(invalid_operation(
            "Writing is not allowed after writer was completed.",
        ));
    }
    let mut tail = get(vm, pipe, P_TAIL)?;
    let mut offset = number(vm, pipe, P_OFFSET)?;
    let available = if matches!(tail, Value::Null) {
        0
    } else {
        vm.memory_parts(&get(vm, &tail, S_MEMORY)?)?.3 - offset
    };
    if available < hint.max(1) {
        let options = get(vm, pipe, P_OPTIONS)?;
        let mut pool = get(vm, &options, O_POOL)?;
        let pool_type = vm.async_named_type("System.Buffers.MemoryPool`1", &[byte()]);
        let owner_type = vm.async_named_type("System.Buffers.IMemoryOwner`1", &[byte()]);
        let maximum = vm
            .async_interface_call(
                pool.clone(),
                pool_type.clone(),
                "get_MaxBufferSize",
                &[],
                TypeHandle::builtin(8),
                &[],
            )?
            .ok_or_else(|| invalid("MemoryPool.MaxBufferSize returned void"))?
            .as_i32()?;
        let mut minimum = hint.max(number(vm, &options, O_MINIMUM)?).max(0);
        if hint > maximum {
            pool = vm.buffer_shared_pool(&byte())?;
        } else {
            minimum = minimum.min(maximum);
        }
        let rental = vm
            .async_interface_call(
                pool,
                pool_type,
                "Rent",
                &[TypeHandle::builtin(8)],
                owner_type.clone(),
                &[Value::I32(minimum)],
            )?
            .ok_or_else(|| invalid("MemoryPool.Rent returned void"))?;
        let _rental = roots(vm, &rental)?;
        let construction = (|| -> VmResult<Value> {
            let writable_type = memory_type(vm, false);
            let memory = vm
                .async_interface_call(
                    rental.clone(),
                    owner_type,
                    "get_Memory",
                    &[],
                    writable_type,
                    &[],
                )?
                .ok_or_else(|| invalid("IMemoryOwner.Memory returned void"))?;
            let _memory = roots(vm, &memory)?;
            let (_, _, _, count) = vm.memory_parts(&memory)?;
            if count < hint {
                return Err(invalid_operation(
                    "The memory pool returned a buffer smaller than the requested minimum.",
                ));
            }
            let read_type = memory_type(vm, true);
            let visible = vm.memory_slice_view(&read_type, &memory, 0, Some(0))?;
            let ty = vm.builtin_type(SEGMENT);
            let mut fields = vm.sequence_segment_fields(&ty, visible, wide(vm, pipe, P_ADVANCED)?);
            fields.insert(field(&ty, S_OWNER), rental.clone());
            fields.insert(field(&ty, S_MEMORY), memory);
            fields.insert(field(&ty, S_USED), Value::I32(0));
            Ok(Value::Object(
                vm.heap.allocate(ObjectData::Instance { ty, fields })?,
            ))
        })();
        let segment = match construction {
            Ok(value) => value,
            Err(error) => {
                let dispose = vm.builtin_type("System.IDisposable");
                vm.async_interface_call(
                    rental,
                    dispose,
                    "Dispose",
                    &[],
                    TypeHandle::builtin(1),
                    &[],
                )?;
                return Err(error);
            }
        };
        let _segment = roots(vm, &segment)?;
        if matches!(tail, Value::Null) {
            put(vm, pipe, P_HEAD, segment.clone())?;
        } else {
            vm.sequence_segment_next(&tail, Some(segment.clone()))?;
        }
        put(vm, pipe, P_TAIL, segment.clone())?;
        put(vm, pipe, P_OFFSET, Value::I32(0))?;
        tail = segment;
        offset = 0;
    }
    let memory = get(vm, &tail, S_MEMORY)?;
    let (ty, _, _, count) = vm.memory_parts(&memory)?;
    Ok(vm.memory_slice_view(&ty, &memory, offset, Some(count - offset))?)
}
fn advance(vm: &mut Runtime, pipe: &Value, count: i32) -> VmResult<()> {
    if count < 0 {
        return Err(vm.completion_parameter_error("System.ArgumentOutOfRangeException", "bytes"));
    }
    let tail = get(vm, pipe, P_TAIL)?;
    let offset = number(vm, pipe, P_OFFSET)?;
    let available = if matches!(tail, Value::Null) {
        0
    } else {
        vm.memory_parts(&get(vm, &tail, S_MEMORY)?)?.3 - offset
    };
    if count > available {
        return Err(vm.completion_parameter_error("System.ArgumentOutOfRangeException", "bytes"));
    }
    if number(vm, pipe, P_READER_DONE)? != 0 {
        return Ok(());
    }
    let advanced = wide(vm, pipe, P_ADVANCED)?
        .checked_add(count as i64)
        .ok_or_else(|| Error::ResourceLimit("Pipe byte count overflow".into()))?;
    if count != 0 {
        let memory = get(vm, &tail, S_MEMORY)?;
        let ty = memory_type(vm, true);
        let visible = vm.memory_slice_view(&ty, &memory, 0, Some(offset + count))?;
        vm.sequence_segment_memory(&tail, visible)?;
        put(vm, &tail, S_USED, Value::I32(offset + count))?;
    }
    put(vm, pipe, P_OFFSET, Value::I32(offset + count))?;
    put(vm, pipe, P_ADVANCED, Value::I64(advanced))?;
    Ok(())
}
fn flush(vm: &mut Runtime, pipe: &Value, token: Value) -> VmResult<Value> {
    if vm.async_token_cancelled(&token)? {
        return operations::precanceled(vm, FLUSH_RESULT, token);
    }
    commit(vm, pipe)?;
    throw_error(vm, pipe, P_READER_ERROR)?;
    let options = get(vm, pipe, P_OPTIONS)?;
    let paused = wide(vm, &options, O_PAUSE)? > 0
        && wide(vm, pipe, P_COMMITTED)? - wide(vm, pipe, P_EXAMINED)?
            >= wide(vm, &options, O_PAUSE)?;
    let canceled = number(vm, pipe, P_CANCEL_FLUSH)? != 0;
    put(vm, pipe, P_CANCEL_FLUSH, Value::I32(0))?;
    if !paused || canceled || number(vm, pipe, P_READER_DONE)? != 0 {
        let result = current_flush(vm, pipe, canceled)?;
        let ty = vm.builtin_type(FLUSH_RESULT);
        return Ok(value_task(vm, ty, result));
    }
    operations::pending(vm, pipe, false, 1, token)
}
fn read(vm: &mut Runtime, pipe: &Value, minimum: i32, token: Value) -> VmResult<Value> {
    reading_allowed(vm, pipe)?;
    if vm.async_token_cancelled(&token)? {
        return operations::precanceled(vm, READ_RESULT, token);
    }
    if read_ready(vm, pipe, minimum)? {
        let canceled = number(vm, pipe, P_CANCEL_READ)? != 0;
        put(vm, pipe, P_CANCEL_READ, Value::I32(0))?;
        let result = take_read(vm, pipe, canceled)?;
        let ty = vm.builtin_type(READ_RESULT);
        return Ok(value_task(vm, ty, result));
    }
    put(vm, pipe, P_ACTIVE, Value::I32(0))?;
    operations::pending(vm, pipe, true, minimum, token)
}
fn dispose_segment(vm: &mut Runtime, segment: &Value) -> VmResult<()> {
    let rental = get(vm, segment, S_OWNER)?;
    if !matches!(rental, Value::Null) {
        put(vm, segment, S_OWNER, Value::Null)?;
        let contract = vm.builtin_type("System.IDisposable");
        vm.async_interface_call(
            rental,
            contract,
            "Dispose",
            &[],
            TypeHandle::builtin(1),
            &[],
        )?;
    }
    Ok(())
}
fn dispose_all(vm: &mut Runtime, pipe: &Value) -> VmResult<()> {
    let mut segment = get(vm, pipe, P_HEAD)?;
    while !matches!(segment, Value::Null) {
        let next = vm.sequence_segment_next(&segment, None)?;
        dispose_segment(vm, &segment)?;
        segment = next;
    }
    for key in [P_HEAD, P_TAIL, P_END, P_READ_HEAD, P_READ_END] {
        put(vm, pipe, key, Value::Null)?;
    }
    Ok(())
}
fn advance_reader(
    vm: &mut Runtime,
    pipe: &Value,
    consumed: &Value,
    examined: &Value,
) -> VmResult<()> {
    if number(vm, pipe, P_READER_DONE)? != 0 {
        return Err(invalid_operation(
            "Reading is not allowed after reader was completed.",
        ));
    }
    if number(vm, pipe, P_ACTIVE)? == 0 {
        return Err(invalid_operation("No reading operation to complete."));
    }
    let first = vm.sequence_position(get(vm, pipe, P_READ_HEAD)?, number(vm, pipe, P_READ_INDEX)?);
    let last = vm.sequence_position(
        get(vm, pipe, P_READ_END)?,
        number(vm, pipe, P_READ_END_INDEX)?,
    );
    let sequence = vm.sequence_from_positions(&byte(), first, last, true);
    let owner = vm.sequence_position_parts(consumed)?.0;
    let amount = if matches!(owner, Value::Null) {
        0
    } else {
        vm.sequence_relative_offset(&sequence, consumed, &byte())?
    };
    let inspected = if matches!(vm.sequence_position_parts(examined)?.0, Value::Null) {
        0
    } else {
        vm.sequence_relative_offset(&sequence, examined, &byte())?
    };
    if inspected < amount {
        return Err(invalid_operation(
            "The examined position must be greater than or equal to the consumed position.",
        ));
    }
    let before = wide(vm, pipe, P_CONSUMED)?;
    let absolute = before + inspected;
    if absolute < wide(vm, pipe, P_EXAMINED)? {
        return Err(invalid_operation(
            "The examined position cannot be less than the previously examined position.",
        ));
    }
    let remaining = wide(vm, pipe, P_COMMITTED)? - absolute;
    let options = get(vm, pipe, P_OPTIONS)?;
    if remaining == 0 || remaining < wide(vm, &options, O_RESUME)? {
        operations::preflight(vm, &get(vm, pipe, P_FLUSH_OP)?)?;
    }
    if !matches!(owner, Value::Null) {
        let mut head = get(vm, pipe, P_HEAD)?;
        while head != owner && !matches!(head, Value::Null) {
            let next = vm.sequence_segment_next(&head, None)?;
            dispose_segment(vm, &head)?;
            head = next;
        }
        let mut index = vm.sequence_position_parts(consumed)?.1;
        while !matches!(head, Value::Null) && index == number(vm, &head, S_USED)? {
            let next = vm.sequence_segment_next(&head, None)?;
            if matches!(next, Value::Null) {
                break;
            }
            dispose_segment(vm, &head)?;
            head = next;
            index = 0;
        }
        put(vm, pipe, P_HEAD, head.clone())?;
        put(vm, pipe, P_INDEX, Value::I32(index))?;
        if before + amount == wide(vm, pipe, P_COMMITTED)? {
            put(vm, pipe, P_END, head)?;
            put(vm, pipe, P_END_INDEX, Value::I32(index))?;
        }
    }
    put(vm, pipe, P_CONSUMED, Value::I64(before + amount))?;
    put(vm, pipe, P_EXAMINED, Value::I64(absolute))?;
    put(vm, pipe, P_ACTIVE, Value::I32(0))?;
    put(vm, pipe, P_READ_HEAD, Value::Null)?;
    put(vm, pipe, P_READ_END, Value::Null)?;
    wake_flush(vm, pipe)
}
fn complete(vm: &mut Runtime, pipe: &Value, reader: bool, error: Value) -> VmResult<()> {
    let (done, err) = if reader {
        (P_READER_DONE, P_READER_ERROR)
    } else {
        (P_WRITER_DONE, P_WRITER_ERROR)
    };
    if number(vm, pipe, done)? != 0 {
        return Ok(());
    }
    let callbacks = completions::prepare(vm, pipe, reader, error.clone())?;
    let _callbacks = roots(vm, &callbacks)?;
    let pending = get(vm, pipe, if reader { P_FLUSH_OP } else { P_READ_OP })?;
    operations::preflight_many(vm, &[callbacks.clone(), pending])?;
    put(vm, pipe, err, error)?;
    put(vm, pipe, done, Value::I32(1))?;
    put(
        vm,
        pipe,
        if reader {
            completions::ON_READER
        } else {
            completions::ON_WRITER
        },
        Value::Null,
    )?;
    if reader {
        wake_flush(vm, pipe)?;
    } else {
        commit(vm, pipe)?;
        wake_read(vm, pipe)?;
    }
    if number(vm, pipe, P_READER_DONE)? != 0 && number(vm, pipe, P_WRITER_DONE)? != 0 {
        dispose_all(vm, pipe)?;
    }
    if !matches!(callbacks, Value::Null) {
        operations::ready(vm, &callbacks)?;
    }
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
    let integer = TypeHandle::builtin(8);
    let boolean = TypeHandle::builtin(2);
    let long = TypeHandle::builtin(10);
    if name == PIPE {
        let result = match e.name.as_str() {
            ".ctor" | "Reset" => void.clone(),
            "get_Reader" => vm.builtin_type(READER),
            "get_Writer" => vm.builtin_type(WRITER),
            _ => return Err(unsupported(e)),
        };
        let options = vm.builtin_type(OPTIONS);
        let valid = if e.name == ".ctor" {
            params.is_empty() || params == [options]
        } else {
            params.is_empty()
        };
        if !valid || *returned != result || !shape(vm, e, args, true, 0, params, returned) {
            return Err(unsupported(e));
        }
        return match e.name.as_str() {
            ".ctor" => {
                let option = if args.len() == 1 {
                    options::default(vm)?
                } else {
                    if matches!(args[1], Value::Null) {
                        return Err(vm.completion_parameter_error(
                            "System.ArgumentNullException",
                            "options",
                        ));
                    }
                    args[1].clone()
                };
                let _option = roots(vm, &option)?;
                let reader_type = vm.builtin_type(PIPE_READER);
                let reader = object(vm, reader_type, &[(ENDPOINT_PIPE, args[0].clone())])?;
                let _reader = roots(vm, &reader)?;
                let writer_type = vm.builtin_type(PIPE_WRITER);
                let writer = object(vm, writer_type, &[(ENDPOINT_PIPE, args[0].clone())])?;
                initialize(vm, &args[0], option, reader, writer)?;
                Ok(None)
            }
            "get_Reader" => Ok(Some(get(vm, &args[0], P_READER)?)),
            "get_Writer" => Ok(Some(get(vm, &args[0], P_WRITER)?)),
            "Reset" => {
                if number(vm, &args[0], P_READER_DONE)? == 0
                    || number(vm, &args[0], P_WRITER_DONE)? == 0
                {
                    return Err(invalid_operation(
                        "Both reader and writer must be completed before resetting the pipe.",
                    ));
                }
                let option = get(vm, &args[0], P_OPTIONS)?;
                let reader = get(vm, &args[0], P_READER)?;
                let writer = get(vm, &args[0], P_WRITER)?;
                let epoch = number(vm, &args[0], P_EPOCH)?.wrapping_add(1);
                initialize(vm, &args[0], option, reader, writer)?;
                put(vm, &args[0], P_EPOCH, Value::I32(epoch))?;
                Ok(None)
            }
            _ => Err(unsupported(e)),
        };
    }
    if e.name == ".ctor"
        && matches!(name, READER | WRITER)
        && shape(vm, e, args, true, 0, &[], &void)
    {
        return Ok(None);
    }
    if !e.signature.has_this || args.is_empty() {
        return Err(unsupported(e));
    }
    let actual = vm.value_type(&args[0])?;
    let actual = vm.base_type_name(&actual)?;
    if !matches!(actual.as_str(), PIPE_READER | PIPE_WRITER) {
        return Err(unsupported(e));
    }
    let reader = actual == PIPE_READER;
    let pipe = owner(vm, &args[0])?;
    let _pipe = roots(vm, &pipe)?;
    let token = vm.builtin_type("System.Threading.CancellationToken");
    let position = vm.builtin_type("System.SequencePosition");
    let error = vm.builtin_type("System.Exception");
    let read_type = vm.builtin_type(READ_RESULT);
    let flush_type = vm.builtin_type(FLUSH_RESULT);
    let read_task = vm.async_named_type("System.Threading.Tasks.ValueTask`1", &[read_type.clone()]);
    let flush_task = vm.async_named_type("System.Threading.Tasks.ValueTask`1", &[flush_type]);
    let memory = memory_type(vm, false);
    let readonly = memory_type(vm, true);
    let span = vm.async_named_type("System.Span`1", &[byte()]);
    let nongeneric = vm.builtin_type("System.Threading.Tasks.ValueTask");
    let read_ref = vm.compound_type(read_type, CompoundTypeKind::ByRef)?;
    let completed_callback =
        vm.async_named_type("System.Action`2", &[error.clone(), TypeHandle::builtin(28)]);
    let (expected, result) = match (e.name.as_str(), reader) {
        ("ReadAsync", true) => (vec![token.clone()], read_task.clone()),
        ("ReadAtLeastAsync" | "ReadAtLeastAsyncCore", true) => {
            (vec![integer.clone(), token.clone()], read_task)
        }
        ("TryRead", true) => (vec![read_ref], boolean.clone()),
        ("AdvanceTo", true) => {
            let mut p = vec![position.clone()];
            if params.len() == 2 {
                p.push(position);
            }
            (p, void.clone())
        }
        ("CancelPendingRead", true) | ("CancelPendingFlush", false) => (vec![], void.clone()),
        ("Complete", _) => (vec![error.clone()], void.clone()),
        ("CompleteAsync", _) => (vec![error], nongeneric.clone()),
        ("OnWriterCompleted", true) | ("OnReaderCompleted", false) => (
            vec![completed_callback, TypeHandle::builtin(28)],
            void.clone(),
        ),
        ("GetMemory", false) => (vec![integer.clone()], memory),
        ("GetSpan", false) => (vec![integer.clone()], span),
        ("Advance", false) => (vec![integer.clone()], void.clone()),
        ("FlushAsync", false) => (vec![token.clone()], flush_task.clone()),
        ("WriteAsync", false) => (vec![readonly, token], flush_task),
        ("get_UnflushedBytes", false) => (vec![], long),
        ("get_CanGetUnflushedBytes", false) => (vec![], boolean),
        _ => return Err(unsupported(e)),
    };
    if params != expected || *returned != result || !shape(vm, e, args, true, 0, params, returned) {
        return Err(unsupported(e));
    }
    match e.name.as_str() {
        "GetMemory" | "GetSpan" => {
            let value = write_memory(vm, &pipe, args[1].as_i32()?)?;
            Ok(Some(if e.name == "GetSpan" {
                vm.memory_span(&value)?
            } else {
                value
            }))
        }
        "Advance" => {
            advance(vm, &pipe, args[1].as_i32()?)?;
            Ok(None)
        }
        "OnWriterCompleted" | "OnReaderCompleted" => {
            completions::register(vm, &pipe, reader, args[1].clone(), args[2].clone())?;
            Ok(None)
        }
        "get_UnflushedBytes" => Ok(Some(Value::I64(
            wide(vm, &pipe, P_ADVANCED)? - wide(vm, &pipe, P_COMMITTED)?,
        ))),
        "get_CanGetUnflushedBytes" => Ok(Some(Value::I32(1))),
        "FlushAsync" => flush(vm, &pipe, args[1].clone()).map(Some),
        "WriteAsync" => {
            if number(vm, &pipe, P_WRITER_DONE)? != 0 {
                return Err(invalid_operation(
                    "Writing is not allowed after writer was completed.",
                ));
            }
            throw_error(vm, &pipe, P_READER_ERROR)?;
            if number(vm, &pipe, P_READER_DONE)? != 0 {
                let result = flush_result(vm, false, true);
                let ty = vm.builtin_type(FLUSH_RESULT);
                return Ok(Some(value_task(vm, ty, result)));
            }
            if vm.async_token_cancelled(&args[2])? {
                return operations::precanceled(vm, FLUSH_RESULT, args[2].clone()).map(Some);
            }
            let source = vm.memory_span(&args[1])?;
            vm.buffer_write_span(args[0].clone(), &source, &byte())?;
            flush(vm, &pipe, args[2].clone()).map(Some)
        }
        "ReadAsync" => read(vm, &pipe, 1, args[1].clone()).map(Some),
        "ReadAtLeastAsync" | "ReadAtLeastAsyncCore" => {
            let minimum = args[1].as_i32()?;
            if minimum < 0 {
                return Err(vm.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "minimumSize",
                ));
            }
            read(vm, &pipe, minimum, args[2].clone()).map(Some)
        }
        "TryRead" => {
            reading_allowed(vm, &pipe)?;
            throw_error(vm, &pipe, P_WRITER_ERROR)?;
            let yes = read_ready(vm, &pipe, 0)?;
            let value = if yes {
                let canceled = number(vm, &pipe, P_CANCEL_READ)? != 0;
                put(vm, &pipe, P_CANCEL_READ, Value::I32(0))?;
                take_read(vm, &pipe, canceled)?
            } else {
                let ty = vm.builtin_type(READ_RESULT);
                vm.default_value(&ty)?
            };
            write_value(vm, &args[1], value)?;
            Ok(Some(Value::I32(i32::from(yes))))
        }
        "AdvanceTo" => {
            advance_reader(vm, &pipe, &args[1], args.get(2).unwrap_or(&args[1]))?;
            Ok(None)
        }
        "CancelPendingRead" | "CancelPendingFlush" => {
            let (operation, flag) = if reader {
                (P_READ_OP, P_CANCEL_READ)
            } else {
                (P_FLUSH_OP, P_CANCEL_FLUSH)
            };
            let pending = get(vm, &pipe, operation)?;
            if matches!(pending, Value::Null) {
                put(vm, &pipe, flag, Value::I32(1))?;
            } else {
                operations::cancel_pending(vm, &pending)?;
            }
            Ok(None)
        }
        "Complete" => {
            complete(vm, &pipe, reader, args[1].clone())?;
            Ok(None)
        }
        "CompleteAsync" => {
            let outcome = vm.with_exception_boundary(|vm| {
                complete(vm, &pipe, reader, args[1].clone())?;
                Ok(None::<Value>)
            });
            match outcome.map_err(|trap| vm.normalize_trap(trap)) {
                Ok(_) => Ok(Some(vm.default_value(&nongeneric)?)),
                Err(Trap::Exception(error)) => {
                    let _error = vm.heap.root(error)?;
                    let task = vm.async_new_task(None)?;
                    let _task = vm.heap.root(task)?;
                    vm.async_complete(task, FAULTED, Value::Null, Value::Object(error))?;
                    Ok(Some(
                        vm.async_struct(nongeneric, &[(TASK, Value::Object(task))]),
                    ))
                }
                Err(error) => Err(error),
            }
        }
        _ => Err(unsupported(e)),
    }
}
