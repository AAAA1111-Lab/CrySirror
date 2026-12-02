//! Stream adapters retain owned segments and await the actual virtual stream.
use super::*;
use loops::*;
mod reader;
#[cfg(test)]
mod tests;
mod writer;
pub(super) const STREAM_READER: &str = "System.IO.Pipelines.StreamPipeReader";
pub(super) const STREAM_WRITER: &str = "System.IO.Pipelines.StreamPipeWriter";
pub(super) const READ_IO: i32 = 5;
pub(super) const FLUSH_IO: i32 = 6;
pub(super) const COMPLETE_IO: i32 = 7;
pub(super) const COPY_IO: i32 = 8;
const A_STREAM: u32 = 0xfe13_0301;
const A_OPTIONS: u32 = 0xfe13_0302;
const A_DONE: u32 = 0xfe13_0303;
const A_EOF: u32 = 0xfe13_0304;
const A_CTS: u32 = 0xfe13_0305;
const A_HEAD: u32 = 0xfe13_0306;
const A_TAIL: u32 = 0xfe13_0307;
const A_INDEX: u32 = 0xfe13_0308;
const A_BYTES: u32 = 0xfe13_0309;
const A_EXAMINED: u32 = 0xfe13_030a;
const A_MAXIMUM: u32 = 0xfe13_030b;
const S_OWNER: u32 = 0xfe13_0311;
const S_MEMORY: u32 = 0xfe13_0312;
const S_USED: u32 = 0xfe13_0313;
const S_RUNNING: u32 = 0xfe13_0314;
pub(super) const LOCAL_SOURCE: u32 = 0xfe13_0321;
pub(super) const LOCAL_TOKEN: u32 = 0xfe13_0322;
pub(super) const REGISTRATION: u32 = 0xfe13_0323;
pub(super) const SAVED_ERROR: u32 = 0xfe13_0324;
const COPY_SEGMENT: u32 = 0xfe13_0325;
const COPY_INDEX: u32 = 0xfe13_0326;
const COPY_ACTIVE: u32 = 0xfe13_0327;

fn byte() -> TypeHandle {
    TypeHandle::builtin(5)
}
fn default_token(vm: &mut Runtime) -> Result<Value> {
    let ty = base::token_type(vm);
    vm.default_value(&ty)
}
fn empty_memory(vm: &mut Runtime, readonly: bool) -> Result<Value> {
    let ty = memory_type(vm, readonly);
    vm.default_value(&ty)
}
fn dispose_owner(vm: &mut Runtime, owner: Value) -> VmResult<()> {
    if !matches!(owner, Value::Null) {
        let ty = vm.builtin_type("System.IDisposable");
        vm.async_interface_call(owner, ty, "Dispose", &[], TypeHandle::builtin(1), &[])?;
    }
    Ok(())
}
fn release(vm: &mut Runtime, segment: &Value) -> VmResult<()> {
    let owner = get(vm, segment, S_OWNER)?;
    put(vm, segment, S_OWNER, Value::Null)?;
    dispose_owner(vm, owner)?;
    let memory = empty_memory(vm, true)?;
    vm.sequence_segment_memory(segment, memory)?;
    let empty = empty_memory(vm, false)?;
    put(vm, segment, S_MEMORY, empty)?;
    put(vm, segment, S_USED, Value::I32(0))?;
    vm.sequence_segment_next(segment, Some(Value::Null))?;
    Ok(())
}
fn stream_call(
    vm: &mut Runtime,
    endpoint: &Value,
    name: &str,
    params: &[TypeHandle],
    returned: TypeHandle,
    args: &[Value],
) -> VmResult<Value> {
    let owner = vm.builtin_type("System.IO.Stream");
    Ok(vm
        .async_interface_call(
            get(vm, endpoint, A_STREAM)?,
            owner,
            name,
            params,
            returned,
            args,
        )?
        .unwrap_or(Value::Null))
}
fn stream_dispose(vm: &mut Runtime, endpoint: &Value, asynchronous: bool) -> VmResult<Value> {
    let returned = if asynchronous {
        vm.builtin_type("System.Threading.Tasks.ValueTask")
    } else {
        TypeHandle::builtin(1)
    };
    stream_call(
        vm,
        endpoint,
        if asynchronous {
            "DisposeAsync"
        } else {
            "Dispose"
        },
        &[],
        returned,
        &[],
    )
}
fn internal_source(vm: &mut Runtime, endpoint: &Value) -> Result<Value> {
    let source = get(vm, endpoint, A_CTS)?;
    if !matches!(source, Value::Null) {
        return Ok(source);
    }
    let ty = vm.builtin_type("System.Threading.CancellationTokenSource");
    let source = Value::Object(vm.new_object(&ty)?);
    let _source = roots(vm, &source)?;
    put(vm, endpoint, A_CTS, source.clone())?;
    Ok(source)
}
fn source_token(vm: &mut Runtime, source: Value) -> VmResult<Value> {
    if number(vm, &source, DISPOSED)? != 0 {
        return Err(managed(
            "System.ObjectDisposedException",
            "CancellationTokenSource is disposed",
        )
        .into());
    }
    let ty = base::token_type(vm);
    Ok(vm.async_struct(ty, &[(SOURCE, source)]))
}
fn prepare_cancel(vm: &mut Runtime, state: &Value) -> VmResult<()> {
    let endpoint = get(vm, state, RECEIVER)?;
    let source = internal_source(vm, &endpoint)?;
    let _source = roots(vm, &source)?;
    put(vm, state, LOCAL_SOURCE, source.clone())?;
    let caller = get(vm, state, TOKEN)?;
    if scheduler::can_cancel(vm, Some(&caller))? {
        let work = vm.async_work(CANCEL_SOURCE, source.clone(), Value::Null, Value::Null)?;
        let _work = vm.heap.root(work)?;
        let parent = get(vm, &caller, SOURCE)?;
        put(vm, &Value::Object(work), SOURCE, parent)?;
        put(vm, state, REGISTRATION, Value::Object(work))?;
        vm.async_register_work(&caller, work)?;
    }
    let token = source_token(vm, source)?;
    put(vm, state, LOCAL_TOKEN, token)?;
    Ok(())
}
fn cancel_cleanup(vm: &mut Runtime, state: &Value) -> Result<()> {
    let work = get(vm, state, REGISTRATION)?;
    if !matches!(work, Value::Null) {
        let parent = get(vm, &work, SOURCE)?;
        if number(vm, &work, REGISTRATION_STATE)? == 1 {
            put(vm, &work, REGISTRATION_STATE, Value::I32(0))?;
            put(vm, &work, DISPOSED, Value::I32(1))?;
            scheduler::remove_registered_work(vm, &parent, CALLBACKS, work.as_object()?)?;
        }
        // Completed callbacks also must stop retaining the adapter.
        put(vm, &work, PAYLOAD, Value::Null)?;
        put(vm, state, REGISTRATION, Value::Null)?;
    }
    Ok(())
}
fn pool_maximum(vm: &mut Runtime, pool: Value) -> VmResult<i32> {
    let owner = vm.async_named_type("System.Buffers.MemoryPool`1", &[byte()]);
    vm.async_interface_call(
        pool,
        owner,
        "get_MaxBufferSize",
        &[],
        TypeHandle::builtin(8),
        &[],
    )?
    .ok_or_else(|| invalid("MemoryPool.MaxBufferSize returned void"))?
    .as_i32()
    .map_err(Into::into)
}
fn rental(vm: &mut Runtime, endpoint: &Value, hint: i32, reader: bool) -> VmResult<Value> {
    let options = get(vm, endpoint, A_OPTIONS)?;
    let mut pool = get(vm, &options, O_POOL)?;
    let maximum = if reader {
        pool_maximum(vm, pool.clone())?
    } else {
        number(vm, endpoint, A_MAXIMUM)?
    };
    let mut minimum = hint.max(number(vm, &options, O_MINIMUM)?);
    if hint > maximum {
        pool = vm.buffer_shared_pool(&byte())?;
    } else {
        minimum = minimum.min(maximum);
    }
    let pool_type = vm.async_named_type("System.Buffers.MemoryPool`1", &[byte()]);
    let owner_type = vm.async_named_type("System.Buffers.IMemoryOwner`1", &[byte()]);
    let owner = vm
        .async_interface_call(
            pool,
            pool_type,
            "Rent",
            &[TypeHandle::builtin(8)],
            owner_type.clone(),
            &[Value::I32(minimum)],
        )?
        .ok_or_else(|| invalid("MemoryPool.Rent returned void"))?;
    let _owner = roots(vm, &owner)?;
    let result = (|| -> VmResult<Value> {
        let writable = memory_type(vm, false);
        let memory = vm
            .async_interface_call(owner.clone(), owner_type, "get_Memory", &[], writable, &[])?
            .ok_or_else(|| invalid("MemoryOwner.Memory returned void"))?;
        let _memory = roots(vm, &memory)?;
        let (_, _, _, count) = vm.memory_parts(&memory)?;
        if count < hint || count <= 0 {
            return Err(invalid_operation(
                "The pool returned an invalid segment size.",
            ));
        }
        let readonly = memory_type(vm, true);
        let visible = vm.memory_slice_view(&readonly, &memory, 0, Some(0))?;
        let tail = get(vm, endpoint, A_TAIL)?;
        let running = if matches!(tail, Value::Null) {
            0
        } else {
            wide(vm, &tail, S_RUNNING)? + number(vm, &tail, S_USED)? as i64
        };
        let ty = vm.builtin_type(SEGMENT);
        let mut fields = vm.sequence_segment_fields(&ty, visible, running);
        for (key, value) in [
            (S_OWNER, owner.clone()),
            (S_MEMORY, memory),
            (S_USED, Value::I32(0)),
            (S_RUNNING, Value::I64(running)),
        ] {
            fields.insert(field(&ty, key), value);
        }
        let segment = Value::Object(vm.heap.allocate(ObjectData::Instance { ty, fields })?);
        Ok(segment)
    })();
    match result {
        Ok(value) => Ok(value),
        Err(error) => {
            dispose_owner(vm, owner)?;
            Err(error)
        }
    }
}
fn append(vm: &mut Runtime, endpoint: &Value, segment: Value) -> Result<()> {
    let tail = get(vm, endpoint, A_TAIL)?;
    if matches!(tail, Value::Null) {
        put(vm, endpoint, A_HEAD, segment.clone())?;
    } else {
        vm.sequence_segment_next(&tail, Some(segment.clone()))?;
    }
    put(vm, endpoint, A_TAIL, segment)
}
fn unused_memory(vm: &mut Runtime, segment: &Value) -> Result<Value> {
    let memory = get(vm, segment, S_MEMORY)?;
    let (ty, _, _, count) = vm.memory_parts(&memory)?;
    let used = number(vm, segment, S_USED)?;
    vm.memory_slice_view(&ty, &memory, used, Some(count - used))
}
fn add_bytes(vm: &mut Runtime, endpoint: &Value, segment: &Value, count: i32) -> VmResult<()> {
    let memory = get(vm, segment, S_MEMORY)?;
    let (_, _, _, available) = vm.memory_parts(&memory)?;
    let used = number(vm, segment, S_USED)?;
    if count < 0 || count > available - used {
        return Err(vm.completion_parameter_error("System.ArgumentOutOfRangeException", "bytes"));
    }
    let new_count = wide(vm, endpoint, A_BYTES)?
        .checked_add(count as i64)
        .ok_or_else(|| Error::ResourceLimit("stream pipe byte count overflow".into()))?;
    let readonly = memory_type(vm, true);
    let visible = vm.memory_slice_view(&readonly, &memory, 0, Some(used + count))?;
    vm.sequence_segment_memory(segment, visible)?;
    put(vm, segment, S_USED, Value::I32(used + count))?;
    put(vm, endpoint, A_BYTES, Value::I64(new_count))?;
    Ok(())
}
fn current_sequence(vm: &mut Runtime, endpoint: &Value) -> Result<Value> {
    let head = get(vm, endpoint, A_HEAD)?;
    if matches!(head, Value::Null) {
        let ty = sequence_type(vm);
        return vm.default_value(&ty);
    }
    let tail = get(vm, endpoint, A_TAIL)?;
    let first = vm.sequence_position(head, number(vm, endpoint, A_INDEX)?);
    let last = vm.sequence_position(tail.clone(), number(vm, &tail, S_USED)?);
    Ok(vm.sequence_from_positions(&byte(), first, last, true))
}
fn empty_buffers(vm: &mut Runtime, endpoint: &Value) -> Result<()> {
    for key in [A_HEAD, A_TAIL] {
        put(vm, endpoint, key, Value::Null)?;
    }
    put(vm, endpoint, A_INDEX, Value::I32(0))?;
    put(vm, endpoint, A_BYTES, Value::I64(0))
}
pub(super) fn create(
    vm: &mut Runtime,
    stream: Value,
    options: Value,
    reader: bool,
) -> VmResult<Value> {
    if matches!(stream, Value::Null) {
        return Err(vm.completion_parameter_error(
            "System.ArgumentNullException",
            if reader {
                "readingStream"
            } else {
                "writingStream"
            },
        ));
    }
    let options = if matches!(options, Value::Null) {
        let pool = vm.buffer_shared_pool(&byte())?;
        let ty = vm.builtin_type(if reader {
            STREAM_READER_OPTIONS
        } else {
            STREAM_WRITER_OPTIONS
        });
        object(
            vm,
            ty,
            &[
                (O_POOL, pool),
                (O_MINIMUM, Value::I32(4096)),
                (O_READ_MIN, Value::I32(1024)),
                (O_LEAVE, Value::I32(0)),
                (O_ZERO, Value::I32(0)),
            ],
        )?
    } else {
        options
    };
    let _options = roots(vm, &options)?;
    let maximum = if reader {
        0
    } else {
        pool_maximum(vm, get(vm, &options, O_POOL)?)?
    };
    let ty = vm.builtin_type(if reader { STREAM_READER } else { STREAM_WRITER });
    object(
        vm,
        ty,
        &[
            (A_STREAM, stream),
            (A_OPTIONS, options),
            (A_MAXIMUM, Value::I32(maximum)),
            (A_HEAD, Value::Null),
            (A_TAIL, Value::Null),
            (A_CTS, Value::Null),
            (A_DONE, Value::I32(0)),
            (A_EOF, Value::I32(0)),
            (A_BYTES, Value::I64(0)),
            (A_INDEX, Value::I32(0)),
            (A_EXAMINED, Value::I32(0)),
        ],
    )
    .map_err(Into::into)
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    reader: bool,
    params: &[TypeHandle],
    returned: &TypeHandle,
) -> VmResult<Option<Value>> {
    base::validate(vm, e, args, reader, params, returned)?;
    if reader {
        reader::call(vm, e, args, params, returned)
    } else {
        writer::call(vm, e, args, params, returned)
    }
}
pub(super) fn step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    match number(vm, state, OP)? {
        READ_IO | COPY_IO => reader::step(vm, state),
        FLUSH_IO | COMPLETE_IO => writer::step(vm, state),
        _ => Err(invalid("unknown stream pipe operation").into()),
    }
}
pub(super) fn cleanup(vm: &mut Runtime, state: &Value) -> VmResult<()> {
    if matches!(
        number(vm, state, OP)?,
        READ_IO | COPY_IO | FLUSH_IO | COMPLETE_IO
    ) {
        let outcome = reader::cleanup(vm, state);
        cancel_cleanup(vm, state)?;
        outcome?;
    }
    Ok(())
}
pub(super) fn recover(vm: &mut Runtime, state: &Value, error: &Value) -> VmResult<bool> {
    let operation = number(vm, state, OP)?;
    if operation == COMPLETE_IO {
        return writer::recover_complete(vm, state, error);
    }
    if !matches!(operation, READ_IO | FLUSH_IO | COPY_IO)
        || matches!(get(vm, state, LOCAL_TOKEN)?, Value::Null)
    {
        return Ok(false);
    }
    let actual = vm.value_type(error)?;
    let canceled = vm.builtin_type("System.OperationCanceledException");
    if !vm.type_assignable(&actual, &canceled)? {
        return Ok(false);
    }
    let endpoint = get(vm, state, RECEIVER)?;
    put(vm, &endpoint, A_CTS, Value::Null)?;
    if operation == COPY_IO {
        return Ok(false);
    }
    let caller = get(vm, state, TOKEN)?;
    if vm.async_token_cancelled(&caller)? {
        if operation == READ_IO {
            let message = vm.exception_details(error.as_object()?)?.1;
            let wrapped =
                vm.async_cancellation_exception("System.OperationCanceledException", caller, None)?;
            let _wrapped = vm.heap.root(wrapped)?;
            let message = vm.string(&message)?;
            put(
                vm,
                &Value::Object(wrapped),
                EXCEPTION_MESSAGE,
                Value::Object(message),
            )?;
            put(vm, &Value::Object(wrapped), EXCEPTION_INNER, error.clone())?;
            return Err(Trap::Exception(wrapped));
        }
        return Ok(false);
    }
    if !vm.async_token_cancelled(&get(vm, state, LOCAL_TOKEN)?)? {
        return Ok(false);
    }
    let value = if operation == READ_IO {
        let sequence = current_sequence(vm, &endpoint)?;
        read_result(vm, sequence, true, number(vm, &endpoint, A_EOF)? != 0)
    } else {
        flush_result(vm, true, false)
    };
    put(vm, state, VALUE, value)?;
    put(vm, state, STAGE, Value::I32(90))?;
    Ok(true)
}
