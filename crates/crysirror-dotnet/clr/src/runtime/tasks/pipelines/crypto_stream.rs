//! Resumable CryptoStream operations. Every suspended buffer and continuation is
//! a traced managed value. Await never blocks the interpreter's domain gate.
use super::*;
use crate::runtime::cryptography::crypto_stream as sync;
use loops::*;

pub(super) const APM_RESULT: &str = "System.Threading.Tasks.TaskToAsyncResult+TaskAsyncResult";
pub(super) const READ: i32 = 20;
const WRITE: i32 = 21;
const FINAL: i32 = 22;
const DISPOSE: i32 = 23;
pub(super) const COPY: i32 = 24;
const SEMAPHORE: u32 = 0xfcc6_200d;
const OFFSET: u32 = 0xfe13_0301;
const SIZE: u32 = 0xfe13_0302;
const WRITTEN: u32 = 0xfe13_0303;
const LAST: u32 = 0xfe13_0304;
const TEMP_OUTPUT: u32 = 0xfe13_0305;
const TEMP_INPUT: u32 = 0xfe13_0306;
const TEMP_INPUT_SIZE: u32 = 0xfe13_0307;
const TEMP_OUTPUT_SIZE: u32 = 0xfe13_0308;
const CT: &str = "System.Threading.CancellationToken";
const TASK_NAME: &str = "System.Threading.Tasks.Task";
const TASK_INT: &str = "System.Threading.Tasks.Task`1[System.Int32]";
const VT: &str = "System.Threading.Tasks.ValueTask";
const VT_INT: &str = "System.Threading.Tasks.ValueTask`1[System.Int32]";
const MEMORY: &str = "System.Memory`1[System.Byte]";
const READONLY: &str = "System.ReadOnlyMemory`1[System.Byte]";
const ARRAY: &str = "System.Byte[]";
const INT: &str = "System.Int32";
const STREAM: &str = "System.IO.Stream";

fn default_token(vm: &mut Runtime) -> Result<Value> {
    let ty = vm.builtin_type(CT);
    vm.default_value(&ty)
}
fn iv(value: usize) -> VmResult<Value> {
    sync::iv(value)
}
fn count(vm: &Runtime, state: &Value, key: u32) -> Result<usize> {
    sync::n(vm, state, key)
}
fn stage(vm: &mut Runtime, state: &Value, value: i32) -> VmResult<Step> {
    put(vm, state, STAGE, Value::I32(value))?;
    Ok(Step::Continue)
}
fn memory(
    vm: &mut Runtime,
    array: Value,
    offset: usize,
    count: usize,
    readonly: bool,
) -> VmResult<Value> {
    let ty = memory_type(vm, readonly);
    Ok(vm.memory_from_array(
        &ty,
        array,
        iv(offset)?.as_i32()?,
        Some(iv(count)?.as_i32()?),
    )?)
}
fn slice(
    vm: &mut Runtime,
    source: &Value,
    offset: usize,
    length: usize,
    readonly: bool,
) -> VmResult<Value> {
    let ty = memory_type(vm, readonly);
    Ok(vm.memory_slice_view(
        &ty,
        source,
        iv(offset)?.as_i32()?,
        Some(iv(length)?.as_i32()?),
    )?)
}
fn clear(vm: &mut Runtime, array: &Value, count: usize) -> VmResult<()> {
    if matches!(array, Value::Null) {
        return Ok(());
    }
    let length = match vm.heap.get(array.as_object()?)? {
        ObjectData::Array { elements, .. } => elements.len(),
        _ => return Err(invalid("CryptoStream clear requires an array").into()),
    };
    if count > length {
        return Err(invalid("CryptoStream clear exceeds its buffer").into());
    }
    crate::runtime::cryptography::work(vm, count)?;
    for offset in (0..count).step_by(256) {
        vm.io_write_array(
            array.as_object()?,
            offset,
            &[0; 256][..(count - offset).min(256)],
        )?;
    }
    Ok(())
}
fn clear_temp(vm: &mut Runtime, state: &Value, array: u32, size: u32) -> VmResult<()> {
    clear(vm, &get(vm, state, array)?, count(vm, state, size)?)?;
    put(vm, state, array, Value::Null)?;
    put(vm, state, size, Value::I32(0))?;
    Ok(())
}
fn rented(vm: &mut Runtime, size: usize) -> VmResult<Value> {
    let capacity = if size == 0 {
        0
    } else if size > 1 << 30 {
        size
    } else {
        size.max(16).next_power_of_two()
    };
    sync::zero(vm, capacity)
}
fn copy_memory_to_array(
    vm: &mut Runtime,
    source: &Value,
    source_offset: usize,
    destination: &Value,
    offset: usize,
    size: usize,
) -> VmResult<()> {
    let source = slice(vm, source, source_offset, size, true)?;
    let _source = roots(vm, &source)?;
    let span = vm.memory_span(&source)?;
    let _span = roots(vm, &span)?;
    let values = vm.span_elements(&span)?.1;
    let bytes = values
        .iter()
        .map(|v| v.as_i32().map(|n| n as u8))
        .collect::<Result<Vec<_>>>()?;
    vm.io_write_array(destination.as_object()?, offset, &bytes)?;
    Ok(())
}
fn copy_array_to_memory(
    vm: &mut Runtime,
    source: &Value,
    source_offset: usize,
    destination: &Value,
    offset: usize,
    size: usize,
) -> VmResult<()> {
    let destination = slice(vm, destination, offset, size, false)?;
    let _destination = roots(vm, &destination)?;
    let span = vm.memory_span(&destination)?;
    let _span = roots(vm, &span)?;
    let data = vm.io_bytes(source)?;
    if source_offset > data.len() || size > data.len() - source_offset {
        return Err(invalid("CryptoStream source buffer range").into());
    }
    let values = data[source_offset..source_offset + size]
        .iter()
        .map(|b| Value::I32(i32::from(*b)))
        .collect::<Vec<_>>();
    vm.span_write_values(&span, 0, &values)?;
    Ok(())
}
fn stream_call(
    vm: &mut Runtime,
    receiver: Value,
    method: &str,
    params: &[TypeHandle],
    returned: TypeHandle,
    args: &[Value],
) -> VmResult<Value> {
    let owner = vm.builtin_type(STREAM);
    vm.async_interface_call(receiver, owner, method, params, returned, args)?
        .ok_or_else(|| invalid("CryptoStream asynchronous callback returned void").into())
}
fn write_inner(
    vm: &mut Runtime,
    state: &Value,
    array: Value,
    offset: usize,
    length: usize,
    next: i32,
) -> VmResult<Step> {
    let _array = roots(vm, &array)?;
    let stream = get(vm, &get(vm, state, RECEIVER)?, sync::INNER)?;
    let region = memory(vm, array, offset, length, true)?;
    let _region = roots(vm, &region)?;
    base::stream_write(vm, stream, region, get(vm, state, TOKEN)?)
        .map(|task| Step::Await(task, next))
}
fn read_inner(
    vm: &mut Runtime,
    state: &Value,
    array: Value,
    offset: usize,
    length: usize,
    next: i32,
) -> VmResult<Step> {
    let _array = roots(vm, &array)?;
    let stream = get(vm, &get(vm, state, RECEIVER)?, sync::INNER)?;
    let region = memory(vm, array, offset, length, false)?;
    let _region = roots(vm, &region)?;
    put(vm, state, SIZE, iv(length)?)?;
    base::stream_read(vm, stream, region, get(vm, state, TOKEN)?)
        .map(|task| Step::Await(task, next))
}
fn read_result(vm: &mut Runtime, state: &Value) -> VmResult<i32> {
    let value = get(vm, state, VALUE)?.as_i32()?;
    if value > number(vm, state, SIZE)? {
        return Err(invalid("Stream.ReadAsync returned count beyond its memory").into());
    }
    put(vm, state, LAST, Value::I32(value))?;
    Ok(value)
}
fn semaphore(vm: &mut Runtime, receiver: &Value, acquire: bool, token: Value) -> VmResult<Value> {
    let mut semaphore = get(vm, receiver, SEMAPHORE)?;
    let ty = vm.builtin_type("System.Threading.SemaphoreSlim");
    if matches!(semaphore, Value::Null) {
        semaphore = Value::Object(vm.new_object(&ty)?);
        let _semaphore = roots(vm, &semaphore)?;
        vm.async_interface_call(
            semaphore.clone(),
            ty.clone(),
            ".ctor",
            &[TypeHandle::builtin(8), TypeHandle::builtin(8)],
            TypeHandle::builtin(1),
            &[Value::I32(1), Value::I32(1)],
        )?;
        put(vm, receiver, SEMAPHORE, semaphore.clone())?;
    }
    let _semaphore = roots(vm, &semaphore)?;
    if acquire && !vm.async_token_cancelled(&token)? {
        let available = vm
            .async_interface_call(
                semaphore.clone(),
                ty.clone(),
                "get_CurrentCount",
                &[],
                TypeHandle::builtin(8),
                &[],
            )?
            .ok_or_else(|| invalid("CryptoStream semaphore count returned void"))?
            .as_i32()?;
        if available == 0 {
            // SemaphoreSlim promises RCAA completion. Reject an unavailable or
            // exhausted worker backend before publishing its queued waiter.
            crate::platform::require_native_threads()?;
            vm.check_pool_work_admission()?;
            vm.thread_pool_ensure_capacity(1)?;
        }
    }
    let (name, parameters, returned, arguments) = if acquire {
        (
            "WaitAsync",
            vec![vm.builtin_type(CT)],
            vm.builtin_type(TASK_NAME),
            vec![token],
        )
    } else {
        ("Release", vec![], TypeHandle::builtin(8), vec![])
    };
    vm.async_interface_call(semaphore, ty, name, &parameters, returned, &arguments)?
        .ok_or_else(|| invalid("CryptoStream semaphore callback returned void").into())
}
fn write_transform(
    vm: &mut Runtime,
    state: &Value,
    input: &Value,
    offset: usize,
    length: usize,
    output: Value,
) -> VmResult<usize> {
    let source = slice(vm, input, offset, length, true)?;
    let _source = roots(vm, &source)?;
    let receiver = get(vm, state, RECEIVER)?;
    if let Some((array, start, _)) = vm.memory_try_get_array(&source)? {
        return sync::transform_block(vm, &receiver, array, start as usize, length, output, 0);
    }
    let temporary = rented(vm, length)?;
    put(vm, state, TEMP_INPUT, temporary.clone())?;
    put(vm, state, TEMP_INPUT_SIZE, iv(length)?)?;
    copy_memory_to_array(vm, &source, 0, &temporary, 0, length)?;
    let result = sync::transform_block(vm, &receiver, temporary, 0, length, output, 0);
    // The copy is consumed synchronously by TransformBlock, before awaiting I/O.
    clear_temp(vm, state, TEMP_INPUT, TEMP_INPUT_SIZE)?;
    result
}
fn read_transform(
    vm: &mut Runtime,
    state: &Value,
    source: Value,
    length: usize,
    capacity: usize,
) -> VmResult<usize> {
    let destination = get(vm, state, INPUT)?;
    let receiver = get(vm, state, RECEIVER)?;
    if let Some((array, offset, _)) = vm.memory_try_get_array(&destination)? {
        return sync::transform_block(vm, &receiver, source, 0, length, array, offset as usize);
    }
    let temporary = rented(vm, capacity)?;
    put(vm, state, TEMP_OUTPUT, temporary.clone())?;
    put(vm, state, TEMP_OUTPUT_SIZE, iv(capacity)?)?;
    let result = sync::transform_block(vm, &receiver, source, 0, length, temporary.clone(), 0)?;
    put(vm, state, TEMP_OUTPUT_SIZE, iv(result)?)?;
    copy_array_to_memory(vm, &temporary, 0, &destination, 0, result)?;
    clear_temp(vm, state, TEMP_OUTPUT, TEMP_OUTPUT_SIZE)?;
    Ok(result)
}
fn write_step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let receiver = get(vm, state, RECEIVER)?;
    let input = get(vm, state, INPUT)?;
    let block = count(vm, &receiver, sync::INPUT_SIZE)?;
    let output_block = count(vm, &receiver, sync::OUTPUT_SIZE)?;
    if block == 0 {
        return Err(managed("System.DivideByZeroException", "Zero transform block size.").into());
    }
    let input_buffer = get(vm, &receiver, sync::INPUT)?;
    let output_buffer = get(vm, &receiver, sync::OUTPUT)?;
    let length = vm.memory_parts(&input)?.3 as usize;
    let position = count(vm, state, OFFSET)?;
    if position > length {
        return Err(invalid("CryptoStream write position overflow").into());
    }
    let remaining = length - position;
    match number(vm, state, STAGE)? {
        20 => {
            let mut held = count(vm, &receiver, sync::INPUT_COUNT)?;
            if held > 0 {
                if held > block {
                    return Err(invalid("CryptoStream input count exceeds block").into());
                }
                let add = remaining.min(block - held);
                copy_memory_to_array(vm, &input, position, &input_buffer, held, add)?;
                held += add;
                put(vm, &receiver, sync::INPUT_COUNT, iv(held)?)?;
                put(vm, state, OFFSET, iv(position + add)?)?;
                if held < block {
                    return Ok(Step::Return(Value::Null));
                }
            }
            if held == block {
                let written = sync::transform_block(
                    vm,
                    &receiver,
                    input_buffer,
                    0,
                    block,
                    output_buffer.clone(),
                    0,
                )?;
                return write_inner(vm, state, output_buffer, 0, written, 21);
            }
            stage(vm, state, 22)
        }
        21 => {
            put(vm, &receiver, sync::INPUT_COUNT, Value::I32(0))?;
            stage(vm, state, 22)
        }
        22 => {
            if remaining == 0 {
                return Ok(Step::Return(Value::Null));
            }
            if remaining < block {
                copy_memory_to_array(vm, &input, position, &input_buffer, 0, remaining)?;
                put(vm, &receiver, sync::INPUT_COUNT, iv(remaining)?)?;
                return Ok(Step::Return(Value::Null));
            }
            let blocks = remaining / block;
            let transform = get(vm, &receiver, sync::XFORM)?;
            let multiple = sync::boolean(
                vm,
                &transform,
                "System.Security.Cryptography.ICryptoTransform",
                "get_CanTransformMultipleBlocks",
            )? && blocks > 1;
            let size = if multiple {
                blocks.checked_mul(block).ok_or_else(|| {
                    Error::ResourceLimit("CryptoStream block size overflow".into())
                })?
            } else {
                block
            };
            let output = if multiple {
                let capacity = blocks.checked_mul(output_block).ok_or_else(|| {
                    Error::ResourceLimit("CryptoStream output size overflow".into())
                })?;
                let output = rented(vm, capacity)?;
                put(vm, state, TEMP_OUTPUT, output.clone())?;
                // The CLR's finally clears only the successfully returned prefix.
                put(vm, state, TEMP_OUTPUT_SIZE, Value::I32(0))?;
                output
            } else {
                output_buffer
            };
            let written = write_transform(vm, state, &input, position, size, output.clone())?;
            if multiple {
                put(vm, state, TEMP_OUTPUT_SIZE, iv(written)?)?;
            }
            put(vm, state, WRITTEN, iv(size)?)?;
            write_inner(vm, state, output, 0, written, 23)
        }
        23 => {
            clear_temp(vm, state, TEMP_OUTPUT, TEMP_OUTPUT_SIZE)?;
            put(
                vm,
                state,
                OFFSET,
                iv(position + count(vm, state, WRITTEN)?)?,
            )?;
            stage(vm, state, 22)
        }
        _ => Err(invalid("invalid CryptoStream write stage").into()),
    }
}
fn read_step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let receiver = get(vm, state, RECEIVER)?;
    let destination = get(vm, state, INPUT)?;
    let requested = vm.memory_parts(&destination)?.3 as usize;
    let block = count(vm, &receiver, sync::INPUT_SIZE)?;
    let output_block = count(vm, &receiver, sync::OUTPUT_SIZE)?;
    let buffer = get(vm, &receiver, sync::INPUT)?;
    let held = count(vm, &receiver, sync::INPUT_COUNT)?;
    match number(vm, state, STAGE)? {
        10 => {
            let available = count(vm, &receiver, sync::OUTPUT_COUNT)?;
            if available > 0 {
                let output = get(vm, &receiver, sync::OUTPUT)?;
                let copied = requested.min(available);
                if copied != 0 {
                    copy_array_to_memory(vm, &output, 0, &destination, 0, copied)?;
                    let mut data = vm.io_bytes(&output)?;
                    if available > data.len() {
                        return Err(invalid("CryptoStream cached output overflow").into());
                    }
                    data.copy_within(copied..available, 0);
                    data[available - copied..available].fill(0);
                    vm.io_write_array(output.as_object()?, 0, &data)?;
                    put(vm, &receiver, sync::OUTPUT_COUNT, iv(available - copied)?)?;
                }
                return Ok(Step::Return(iv(copied)?));
            }
            if number(vm, &receiver, sync::FINAL)? != 0 {
                return Ok(Step::Return(Value::I32(0)));
            }
            if block == 0 || output_block == 0 {
                return Err(
                    managed("System.DivideByZeroException", "Zero transform block size.").into(),
                );
            }
            put(vm, state, LAST, Value::I32(0))?;
            let blocks = requested / output_block;
            let multi = if blocks > 1 {
                sync::boolean(
                    vm,
                    &get(vm, &receiver, sync::XFORM)?,
                    "System.Security.Cryptography.ICryptoTransform",
                    "get_CanTransformMultipleBlocks",
                )?
            } else {
                false
            };
            if multi {
                let size = blocks.checked_mul(block).ok_or_else(|| {
                    Error::ResourceLimit("CryptoStream input size overflow".into())
                })?;
                if held > size {
                    return Err(invalid("CryptoStream buffered input overflow").into());
                }
                let temporary = rented(vm, size)?;
                put(vm, state, TEMP_INPUT, temporary.clone())?;
                put(vm, state, TEMP_INPUT_SIZE, iv(size)?)?;
                return read_inner(vm, state, temporary, held, size - held, 11);
            }
            stage(vm, state, 12)
        }
        11 => {
            let last = read_result(vm, state)?;
            let temporary = get(vm, state, TEMP_INPUT)?;
            let total = held
                .checked_add(last.max(0) as usize)
                .ok_or_else(|| Error::ResourceLimit("CryptoStream input count overflow".into()))?;
            let mut written = 0;
            if total >= block {
                let old = vm.io_bytes(&buffer)?;
                vm.io_write_array(temporary.as_object()?, 0, &old[..held])?;
                clear(vm, &buffer, held)?;
                let whole = total / block * block;
                let remainder = total - whole;
                if remainder > 0 {
                    let data = vm.io_bytes(&temporary)?;
                    vm.io_write_array(buffer.as_object()?, 0, &data[whole..total])?;
                }
                put(vm, &receiver, sync::INPUT_COUNT, iv(remainder)?)?;
                written = read_transform(
                    vm,
                    state,
                    temporary.clone(),
                    whole,
                    whole / block * output_block,
                )?;
            } else {
                if last > 0 {
                    let data = vm.io_bytes(&temporary)?;
                    vm.io_write_array(buffer.as_object()?, held, &data[held..total])?;
                }
                put(vm, &receiver, sync::INPUT_COUNT, iv(total)?)?;
            }
            clear_temp(vm, state, TEMP_INPUT, TEMP_INPUT_SIZE)?;
            if written > 0 {
                return Ok(Step::Return(iv(written)?));
            }
            stage(vm, state, if last == 0 { 14 } else { 12 })
        }
        12 => {
            if held < block {
                return read_inner(vm, state, buffer, held, block - held, 13);
            }
            stage(vm, state, 14)
        }
        13 => {
            let last = read_result(vm, state)?;
            if last > 0 {
                put(vm, &receiver, sync::INPUT_COUNT, iv(held + last as usize)?)?;
                stage(vm, state, 12)
            } else {
                stage(vm, state, 14)
            }
        }
        14 => {
            if number(vm, state, LAST)? <= 0 {
                let output = sync::transform_final(vm, &receiver)?;
                let len = vm.io_bytes(&output)?.len();
                put(vm, &receiver, sync::OUTPUT, output)?;
                put(vm, &receiver, sync::OUTPUT_COUNT, iv(len)?)?;
                put(vm, &receiver, sync::FINAL, Value::I32(1))?;
            } else {
                let output = get(vm, &receiver, sync::OUTPUT)?;
                let written = sync::transform_block(vm, &receiver, buffer, 0, held, output, 0)?;
                put(vm, &receiver, sync::OUTPUT_COUNT, iv(written)?)?;
            }
            put(vm, &receiver, sync::INPUT_COUNT, Value::I32(0))?;
            stage(vm, state, 10)
        }
        _ => Err(invalid("invalid CryptoStream read stage").into()),
    }
}
fn final_step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let receiver = get(vm, state, RECEIVER)?;
    match number(vm, state, STAGE)? {
        0 => {
            if number(vm, &receiver, sync::FINAL)? != 0 {
                return Err(sync::ns());
            }
            put(vm, &receiver, sync::FINAL, Value::I32(1))?;
            if number(vm, &receiver, sync::CAN_WRITE)? != 0 {
                let output = sync::transform_final(vm, &receiver)?;
                let length = vm.io_bytes(&output)?.len();
                return write_inner(vm, state, output, 0, length, 1);
            }
            stage(vm, state, 1)
        }
        1 => {
            let inner = get(vm, &receiver, sync::INNER)?;
            let actual = vm.value_type(&inner)?;
            let crypto = vm.builtin_type(sync::NAME);
            if vm.type_assignable(&actual, &crypto)? {
                if number(vm, &inner, sync::FINAL)? == 0 {
                    let task = start(
                        vm,
                        FINAL,
                        inner,
                        Value::Null,
                        Value::Null,
                        get(vm, state, TOKEN)?,
                        0,
                        0,
                        None,
                    )?;
                    return Ok(Step::Await(Value::Object(task), 2));
                }
                stage(vm, state, 2)
            } else {
                let token_type = vm.builtin_type(CT);
                let task = vm.builtin_type(TASK_NAME);
                let pending = stream_call(
                    vm,
                    inner,
                    "FlushAsync",
                    &[token_type],
                    task,
                    &[get(vm, state, TOKEN)?],
                )?;
                Ok(Step::Await(pending, 2))
            }
        }
        2 => {
            sync::clean(vm, &receiver)?;
            Ok(Step::Return(Value::Null))
        }
        _ => Err(invalid("invalid CryptoStream final block stage").into()),
    }
}
fn dispose_step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let receiver = get(vm, state, RECEIVER)?;
    match number(vm, state, STAGE)? {
        0 => {
            if number(vm, &receiver, sync::FINAL)? == 0 {
                let task = start(
                    vm,
                    FINAL,
                    receiver,
                    Value::Null,
                    Value::Null,
                    get(vm, state, TOKEN)?,
                    0,
                    0,
                    None,
                )?;
                return Ok(Step::Await(Value::Object(task), 1));
            }
            stage(vm, state, 1)
        }
        1 => {
            if number(vm, &receiver, sync::LEAVE_OPEN)? == 0 {
                let vt = vm.builtin_type(VT);
                let pending = stream_call(
                    vm,
                    get(vm, &receiver, sync::INNER)?,
                    "DisposeAsync",
                    &[],
                    vt,
                    &[],
                )?;
                return Ok(Step::Await(pending, 2));
            }
            Ok(Step::Return(Value::Null))
        }
        2 => Ok(Step::Return(Value::Null)),
        _ => Err(invalid("invalid CryptoStream dispose stage").into()),
    }
}
fn copy_step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let size = count(vm, state, MINIMUM)?;
    match number(vm, state, STAGE)? {
        0 => {
            let buffer = rented(vm, size)?;
            put(vm, state, BUFFER, buffer)?;
            stage(vm, state, 1)
        }
        1 => {
            let region = memory(vm, get(vm, state, BUFFER)?, 0, size, false)?;
            base::stream_read(
                vm,
                get(vm, state, RECEIVER)?,
                region,
                get(vm, state, TOKEN)?,
            )
            .map(|value| Step::Await(value, 2))
        }
        2 => {
            let length = get(vm, state, VALUE)?.as_i32()?;
            if length < 0 || length as usize > size {
                return Err(invalid("CryptoStream.CopyToAsync read outside buffer").into());
            }
            put(vm, state, LAST, Value::I32(length))?;
            let region = memory(vm, get(vm, state, BUFFER)?, 0, length as usize, true)?;
            base::stream_write(
                vm,
                get(vm, state, OTHER_VALUE)?,
                region,
                get(vm, state, TOKEN)?,
            )
            .map(|value| Step::Await(value, 3))
        }
        3 if number(vm, state, LAST)? == 0 => Ok(Step::Return(Value::Null)),
        3 => stage(vm, state, 1),
        _ => Err(invalid("invalid CryptoStream copy stage").into()),
    }
}
pub(super) fn step(vm: &mut Runtime, state: &Value) -> VmResult<Step> {
    let operation = number(vm, state, OP)?;
    if matches!(operation, READ | WRITE) {
        match number(vm, state, STAGE)? {
            0 => {
                let pending =
                    semaphore(vm, &get(vm, state, RECEIVER)?, true, get(vm, state, TOKEN)?)?;
                return Ok(Step::Await(pending, 1));
            }
            1 => {
                put(vm, state, ACTIVE, Value::I32(1))?;
                return stage(vm, state, if operation == READ { 10 } else { 20 });
            }
            _ => {}
        }
    }
    match operation {
        READ => read_step(vm, state),
        WRITE => write_step(vm, state),
        FINAL => final_step(vm, state),
        DISPOSE => dispose_step(vm, state),
        COPY => copy_step(vm, state),
        _ => Err(invalid("unknown CryptoStream operation").into()),
    }
}
pub(super) fn cleanup(vm: &mut Runtime, state: &Value) -> VmResult<()> {
    let operation = number(vm, state, OP)?;
    if !(READ..=COPY).contains(&operation) {
        return Ok(());
    }
    let receiver = get(vm, state, RECEIVER)?;
    let clean_buffers = (|| {
        clear_temp(vm, state, TEMP_INPUT, TEMP_INPUT_SIZE)?;
        clear_temp(vm, state, TEMP_OUTPUT, TEMP_OUTPUT_SIZE)?;
        if operation == COPY {
            clear(vm, &get(vm, state, BUFFER)?, count(vm, state, MINIMUM)?)?;
        }
        if operation == DISPOSE {
            put(vm, &receiver, sync::FINAL, Value::I32(1))?;
            sync::clean(vm, &receiver)?;
            for (key, value) in [
                (sync::INPUT, Value::Null),
                (sync::OUTPUT, Value::Null),
                (sync::CAN_READ, Value::I32(0)),
                (sync::CAN_WRITE, Value::I32(0)),
            ] {
                put(vm, &receiver, key, value)?;
            }
        }
        Ok(())
    })();
    let release = if matches!(operation, READ | WRITE) && number(vm, state, ACTIVE)? != 0 {
        // Clear before arbitrary continuations can run inline from Release.
        put(vm, state, ACTIVE, Value::I32(0))?;
        semaphore(vm, &receiver, false, Value::Null).map(|_| ())
    } else {
        Ok(())
    };
    release?;
    clean_buffers
}
fn completed(
    vm: &mut Runtime,
    reading: bool,
    status: i32,
    error: Value,
    cancellation: Value,
) -> VmResult<ObjectRef> {
    let _error = roots(vm, &error)?;
    let _token = roots(vm, &cancellation)?;
    let task = vm.async_new_task(reading.then(|| TypeHandle::builtin(8)))?;
    let _task = vm.heap.root(task)?;
    if status == CANCELLED {
        put(vm, &Value::Object(task), CANCELLATION_TOKEN, cancellation)?;
    }
    vm.async_complete(task, status, Value::Null, error)?;
    Ok(task)
}
fn unsupported_task(vm: &mut Runtime, reading: bool) -> VmResult<ObjectRef> {
    let error = vm.normalize_trap(sync::ns());
    match error {
        Trap::Exception(exception) => {
            completed(vm, reading, FAULTED, Value::Object(exception), Value::Null)
        }
        other => Err(other),
    }
}
fn validate_copy(
    vm: &mut Runtime,
    receiver: &Value,
    destination: &Value,
    size: i32,
) -> VmResult<()> {
    if matches!(destination, Value::Null) {
        return Err(vm.completion_parameter_error("System.ArgumentNullException", "destination"));
    }
    let readable = sync::boolean(vm, destination, STREAM, "get_CanRead")?;
    let writable = sync::boolean(vm, destination, STREAM, "get_CanWrite")?;
    if !readable && !writable {
        return Err(managed(
            "System.ObjectDisposedException",
            "Cannot access a disposed stream.",
        )
        .into());
    }
    if !writable {
        return Err(sync::ns());
    }
    if size <= 0 {
        return Err(
            vm.completion_parameter_error("System.ArgumentOutOfRangeException", "bufferSize")
        );
    }
    if number(vm, receiver, sync::CAN_READ)? == 0 {
        return Err(sync::ns());
    }
    Ok(())
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
) -> Option<VmResult<Option<Value>>> {
    let name = e.name.as_str();
    if !matches!(
        name,
        "ReadAsync"
            | "WriteAsync"
            | "FlushAsync"
            | "FlushFinalBlockAsync"
            | "DisposeAsync"
            | "CopyToAsync"
            | "BeginRead"
            | "BeginWrite"
            | "EndRead"
            | "EndWrite"
    ) {
        return None;
    }
    Some((|| {
        if !e.signature.has_this
            || args.is_empty()
            || (!e.method_args.is_empty() && !crate::runtime::cryptography::private_bridge(e))
            || e.signature.generic_arity != 0
        {
            return Err(unsupported(e));
        }
        let receiver = args[0].clone();
        let token = if p.last().map(String::as_str) == Some(CT) {
            args.last().unwrap().clone()
        } else {
            default_token(vm)?
        };
        let _token = roots(vm, &token)?;
        if matches!(name, "EndRead" | "EndWrite") {
            let reading = name == "EndRead";
            if p != ["System.IAsyncResult"] || ret != if reading { INT } else { "System.Void" } {
                return Err(unsupported(e));
            }
            if matches!(args[1], Value::Null) {
                return Err(
                    vm.completion_parameter_error("System.ArgumentNullException", "asyncResult")
                );
            }
            let actual = vm.value_type(&args[1])?;
            if vm.base_type_name(&actual)? != APM_RESULT
                || reading && number(vm, &args[1], as_stream::APM_READ)? == 0
            {
                return Err(
                    vm.completion_parameter_error("System.ArgumentException", "asyncResult")
                );
            }
            let result = vm.async_result(get(vm, &args[1], TASK)?.as_object()?, false)?;
            return Ok(if reading { result } else { None });
        }
        if name == "DisposeAsync" {
            if !p.is_empty() || ret != VT {
                return Err(unsupported(e));
            }
            let actual = vm.value_type(&receiver)?;
            if vm.base_type_name(&actual)? != sync::NAME {
                let mut base = e.clone();
                base.owner = vm.builtin_type(STREAM);
                return stream_bridge::call(vm, &base, args)
                    .ok_or_else(|| invalid("CryptoStream base DisposeAsync bridge unavailable"))?;
            }
            let task = start(
                vm,
                DISPOSE,
                receiver,
                Value::Null,
                Value::Null,
                token,
                0,
                0,
                None,
            )?;
            return Ok(Some(task_value(vm, task, None)));
        }
        if name == "FlushAsync" || name == "FlushFinalBlockAsync" {
            let final_block = name == "FlushFinalBlockAsync";
            if !(p == [CT] || !final_block && p.is_empty())
                || ret != if final_block { VT } else { TASK_NAME }
            {
                return Err(unsupported(e));
            }
            if !final_block {
                let actual = vm.value_type(&receiver)?;
                if vm.base_type_name(&actual)? != sync::NAME {
                    let mut base = e.clone();
                    base.owner = vm.builtin_type(STREAM);
                    return stream_bridge::call(vm, &base, args).ok_or_else(|| {
                        invalid("CryptoStream base FlushAsync bridge unavailable")
                    })?;
                }
            }
            let task = if vm.async_token_cancelled(&token)? {
                completed(vm, false, CANCELLED, Value::Null, token)?
            } else if final_block {
                start(
                    vm,
                    FINAL,
                    receiver,
                    Value::Null,
                    Value::Null,
                    token,
                    0,
                    0,
                    None,
                )?
            } else if number(vm, &receiver, sync::CAN_WRITE)? == 0 {
                completed(vm, false, SUCCEEDED, Value::Null, Value::Null)?
            } else {
                let ct = vm.builtin_type(CT);
                let task_ty = vm.builtin_type(TASK_NAME);
                return stream_call(
                    vm,
                    get(vm, &receiver, sync::INNER)?,
                    "FlushAsync",
                    &[ct],
                    task_ty,
                    &[token],
                )
                .map(Some);
            };
            return Ok(Some(if final_block {
                task_value(vm, task, None)
            } else {
                Value::Object(task)
            }));
        }
        if name == "CopyToAsync" {
            if ret != TASK_NAME
                || !(p == [STREAM]
                    || p == [STREAM, INT]
                    || p == [STREAM, CT]
                    || p == [STREAM, INT, CT])
            {
                return Err(unsupported(e));
            }
            let size = if p.get(1).map(String::as_str) == Some(INT) {
                args[2].as_i32()?
            } else {
                81920
            };
            if p.len() != 3 {
                let stream_ty = vm.builtin_type(STREAM);
                let ct = vm.builtin_type(CT);
                let task_ty = vm.builtin_type(TASK_NAME);
                return vm.async_interface_call(
                    receiver,
                    stream_ty.clone(),
                    name,
                    &[stream_ty, TypeHandle::builtin(8), ct],
                    task_ty,
                    &[args[1].clone(), Value::I32(size), token],
                );
            }
            validate_copy(vm, &receiver, &args[1], size)?;
            let task = start(
                vm,
                COPY,
                receiver,
                args[1].clone(),
                Value::Null,
                token,
                size,
                0,
                None,
            )?;
            return Ok(Some(Value::Object(task)));
        }
        let reading = matches!(name, "ReadAsync" | "BeginRead");
        let begin = name.starts_with("Begin");
        let is_memory = p == [if reading { MEMORY } else { READONLY }, CT];
        let array_parameters = [ARRAY, INT, INT];
        let valid = if begin {
            p == [ARRAY, INT, INT, "System.AsyncCallback", "System.Object"]
                && ret == "System.IAsyncResult"
        } else if is_memory {
            ret == if reading { VT_INT } else { VT }
        } else {
            (p == array_parameters || p == [ARRAY, INT, INT, CT])
                && ret == if reading { TASK_INT } else { TASK_NAME }
        };
        if !valid {
            return Err(unsupported(e));
        }
        // The inherited three-argument Stream overload must preserve virtual dispatch.
        if !begin && !is_memory && p.len() == 3 {
            let stream_ty = vm.builtin_type(STREAM);
            let array_ty = vm.compound_type(TypeHandle::builtin(5), CompoundTypeKind::Vector)?;
            let ct = vm.builtin_type(CT);
            let returned = vm.async_task_type(reading.then(|| TypeHandle::builtin(8)));
            return vm.async_interface_call(
                receiver,
                stream_ty,
                name,
                &[array_ty, TypeHandle::builtin(8), TypeHandle::builtin(8), ct],
                returned,
                &[args[1].clone(), args[2].clone(), args[3].clone(), token],
            );
        }
        let region = if is_memory {
            args[1].clone()
        } else {
            let (offset, length) = sync::validate(vm, &args[1], &args[2], &args[3])?;
            if number(
                vm,
                &receiver,
                if reading {
                    sync::CAN_READ
                } else {
                    sync::CAN_WRITE
                },
            )? == 0
            {
                return Err(sync::ns());
            }
            memory(vm, args[1].clone(), offset, length, !reading)?
        };
        let _region = roots(vm, &region)?;
        let task = if number(
            vm,
            &receiver,
            if reading {
                sync::CAN_READ
            } else {
                sync::CAN_WRITE
            },
        )? == 0
        {
            unsupported_task(vm, reading)?
        } else {
            start(
                vm,
                if reading { READ } else { WRITE },
                receiver,
                Value::Null,
                region,
                token,
                0,
                0,
                reading.then(|| TypeHandle::builtin(8)),
            )?
        };
        let _task = vm.heap.root(task)?;
        if begin {
            return as_stream::begin_named(
                vm,
                task,
                args[4].clone(),
                args[5].clone(),
                reading,
                APM_RESULT,
            )
            .map(Some);
        }
        Ok(Some(if is_memory {
            task_value(vm, task, reading.then(|| TypeHandle::builtin(8)))
        } else {
            Value::Object(task)
        }))
    })())
}

#[cfg(test)]
#[path = "crypto_stream_resources.rs"]
mod resource_tests;
