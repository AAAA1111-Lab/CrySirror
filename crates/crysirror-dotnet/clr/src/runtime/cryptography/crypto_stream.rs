//! CryptoStream's synchronous core and shared transform state. The async core
//! in tasks/pipelines/crypto_stream.rs suspends on real managed asynchronous I/O.
use super::*;
pub(in crate::runtime) const NAME: &str = "System.Security.Cryptography.CryptoStream";
const STREAM: &str = "System.IO.Stream";
const TRANSFORM: &str = "System.Security.Cryptography.ICryptoTransform";
const MODE: &str = "System.Security.Cryptography.CryptoStreamMode";
pub(in crate::runtime) const INNER: u32 = 0xfcc6_2001;
pub(in crate::runtime) const XFORM: u32 = 0xfcc6_2002;
pub(in crate::runtime) const INPUT: u32 = 0xfcc6_2003;
pub(in crate::runtime) const OUTPUT: u32 = 0xfcc6_2004;
pub(in crate::runtime) const INPUT_COUNT: u32 = 0xfcc6_2005;
pub(in crate::runtime) const OUTPUT_COUNT: u32 = 0xfcc6_2006;
pub(in crate::runtime) const INPUT_SIZE: u32 = 0xfcc6_2007;
pub(in crate::runtime) const OUTPUT_SIZE: u32 = 0xfcc6_2008;
pub(in crate::runtime) const CAN_READ: u32 = 0xfcc6_2009;
pub(in crate::runtime) const CAN_WRITE: u32 = 0xfcc6_200a;
pub(in crate::runtime) const FINAL: u32 = 0xfcc6_200b;
pub(in crate::runtime) const LEAVE_OPEN: u32 = 0xfcc6_200c;
pub(in crate::runtime) fn iv(n: usize) -> VmResult<Value> {
    Ok(Value::I32(i32::try_from(n).map_err(|_| {
        Error::ResourceLimit("CryptoStream size overflow".into())
    })?))
}
pub(in crate::runtime) fn n(vm: &Runtime, r: &Value, t: u32) -> Result<usize> {
    let value = number(vm, r, t)?;
    if value < 0 {
        Err(invalid("negative CryptoStream state"))
    } else {
        Ok(value as usize)
    }
}
pub(in crate::runtime) fn zero(vm: &mut Runtime, count: usize) -> VmResult<Value> {
    vm.heap.check_array_allocation(count, 1, &Value::I32(0))?;
    work(vm, count)?;
    let mut v = Vec::new();
    v.try_reserve_exact(count)
        .map_err(|e| Error::ResourceLimit(e.to_string()))?;
    v.resize(count, 0);
    Ok(bytes(vm, &v)?)
}
pub(in crate::runtime) fn ns() -> Trap {
    managed(
        "System.NotSupportedException",
        "Stream does not support the requested operation.",
    )
    .into()
}
fn stream(
    vm: &mut Runtime,
    r: &Value,
    name: &str,
    params: Vec<TypeSig>,
    ret: TypeSig,
    args: &[Value],
) -> VmResult<Option<Value>> {
    let inner = get(vm, r, INNER)?;
    virtual_call(vm, &inner, STREAM, name, params, ret, args)
}
fn xf(
    vm: &mut Runtime,
    r: &Value,
    name: &str,
    params: Vec<TypeSig>,
    ret: TypeSig,
    args: &[Value],
) -> VmResult<Option<Value>> {
    let t = get(vm, r, XFORM)?;
    virtual_call(vm, &t, TRANSFORM, name, params, ret, args)
}
pub(in crate::runtime) fn boolean(
    vm: &mut Runtime,
    r: &Value,
    owner: &str,
    name: &str,
) -> VmResult<bool> {
    Ok(
        virtual_call(vm, r, owner, name, vec![], TypeSig::Bool, &[])?
            .ok_or_else(|| invalid("CryptoStream bool callback returned void"))?
            .as_i32()?
            != 0,
    )
}
pub(in crate::runtime) fn transform_block(
    vm: &mut Runtime,
    r: &Value,
    source: Value,
    offset: usize,
    count: usize,
    output: Value,
    out_offset: usize,
) -> VmResult<usize> {
    let capacity = vm
        .io_bytes(&output)?
        .len()
        .checked_sub(out_offset)
        .ok_or_else(|| invalid("CryptoStream transform output offset"))?;
    let value = xf(
        vm,
        r,
        "TransformBlock",
        vec![
            TypeSig::SzArray(Box::new(TypeSig::U1)),
            TypeSig::I4,
            TypeSig::I4,
            TypeSig::SzArray(Box::new(TypeSig::U1)),
            TypeSig::I4,
        ],
        TypeSig::I4,
        &[source, iv(offset)?, iv(count)?, output, iv(out_offset)?],
    )?
    .ok_or_else(|| invalid("TransformBlock returned void"))?
    .as_i32()?;
    // A guest transform is executable code, not a trusted buffer-length oracle.
    // Match the CLR range failure before publishing an impossible cache index.
    if value < 0 || value as usize > capacity {
        let param = if number(vm, r, CAN_READ)? != 0 {
            ""
        } else {
            "count"
        };
        return Err(argument(vm, "System.ArgumentOutOfRangeException", param));
    }
    Ok(value as usize)
}
pub(in crate::runtime) fn transform_final(vm: &mut Runtime, r: &Value) -> VmResult<Value> {
    let source = get(vm, r, INPUT)?;
    let count = n(vm, r, INPUT_COUNT)?;
    xf(
        vm,
        r,
        "TransformFinalBlock",
        vec![
            TypeSig::SzArray(Box::new(TypeSig::U1)),
            TypeSig::I4,
            TypeSig::I4,
        ],
        TypeSig::SzArray(Box::new(TypeSig::U1)),
        &[source, iv(0)?, iv(count)?],
    )?
    .ok_or_else(|| invalid("TransformFinalBlock returned void").into())
}
fn write_to_inner(
    vm: &mut Runtime,
    r: &Value,
    source: Value,
    offset: usize,
    count: usize,
) -> VmResult<()> {
    stream(
        vm,
        r,
        "Write",
        vec![
            TypeSig::SzArray(Box::new(TypeSig::U1)),
            TypeSig::I4,
            TypeSig::I4,
        ],
        TypeSig::Void,
        &[source, iv(offset)?, iv(count)?],
    )?;
    Ok(())
}
fn read_inner(
    vm: &mut Runtime,
    r: &Value,
    source: Value,
    offset: usize,
    count: usize,
) -> VmResult<i32> {
    let value = stream(
        vm,
        r,
        "Read",
        vec![
            TypeSig::SzArray(Box::new(TypeSig::U1)),
            TypeSig::I4,
            TypeSig::I4,
        ],
        TypeSig::I4,
        &[source, iv(offset)?, iv(count)?],
    )?
    .ok_or_else(|| invalid("Stream.Read returned void"))?
    .as_i32()?;
    if value > count as i32 {
        return Err(invalid("Stream.Read returned count beyond supplied buffer").into());
    }
    Ok(value)
}
pub(in crate::runtime) fn clean(vm: &mut Runtime, r: &Value) -> VmResult<()> {
    let mut buffers = Vec::new();
    let mut total = 0usize;
    for t in [INPUT, OUTPUT] {
        let v = get(vm, r, t)?;
        if let Value::Object(o) = v {
            let len = vm.io_bytes(&v)?.len();
            total = total
                .checked_add(len)
                .ok_or_else(|| Error::ResourceLimit("CryptoStream clear overflow".into()))?;
            buffers.push((o, len));
        }
    }
    work(vm, total)?;
    for (o, len) in buffers {
        for at in (0..len).step_by(256) {
            vm.io_write_array(o, at, &[0; 256][..(len - at).min(256)])?;
        }
    }
    Ok(())
}
fn flush_final(vm: &mut Runtime, r: &Value) -> VmResult<()> {
    if number(vm, r, FINAL)? != 0 {
        return Err(ns());
    }
    put(vm, r, &[(FINAL, Value::I32(1))])?;
    if number(vm, r, CAN_WRITE)? != 0 {
        let value = transform_final(vm, r)?;
        let len = vm.io_bytes(&value)?.len();
        vm.transient_roots.push(value.clone());
        write_to_inner(vm, r, value, 0, len)?;
    }
    let inner = get(vm, r, INNER)?;
    let ty = vm.value_type(&inner)?;
    let target = vm.builtin_type(NAME);
    if vm.type_assignable(&ty, &target)? {
        if number(vm, &inner, FINAL)? == 0 {
            flush_final(vm, &inner)?;
        }
    } else {
        stream(vm, r, "Flush", vec![], TypeSig::Void, &[])?;
    }
    clean(vm, r)
}
fn dispose(vm: &mut Runtime, r: &Value, disposing: bool) -> VmResult<()> {
    let result = (|| {
        if disposing {
            if number(vm, r, FINAL)? == 0 {
                flush_final(vm, r)?;
            }
            if number(vm, r, LEAVE_OPEN)? == 0 {
                let inner = get(vm, r, INNER)?;
                virtual_call(vm, &inner, STREAM, "Dispose", vec![], TypeSig::Void, &[])?;
            }
        }
        Ok(())
    })();
    let cleanup = (|| {
        clean(vm, r)?;
        put(
            vm,
            r,
            &[
                (FINAL, Value::I32(1)),
                (INPUT, Value::Null),
                (OUTPUT, Value::Null),
                (CAN_READ, Value::I32(0)),
                (CAN_WRITE, Value::I32(0)),
            ],
        )?;
        Ok(())
    })();
    match cleanup {
        Err(error) => Err(error),
        Ok(()) => result,
    }
}
pub(in crate::runtime) fn validate(
    vm: &mut Runtime,
    value: &Value,
    offset: &Value,
    count: &Value,
) -> VmResult<(usize, usize)> {
    let data = array(vm, value, "buffer")?;
    let offset = offset.as_i32()?;
    let count = count.as_i32()?;
    if offset < 0 {
        return Err(argument(vm, "System.ArgumentOutOfRangeException", "offset"));
    }
    if count < 0 {
        return Err(argument(vm, "System.ArgumentOutOfRangeException", "count"));
    }
    if offset as usize > data.len() || count as usize > data.len() - offset as usize {
        return Err(argument(vm, "System.ArgumentOutOfRangeException", "count"));
    }
    Ok((offset as usize, count as usize))
}
fn write(
    vm: &mut Runtime,
    r: &Value,
    source: &Value,
    mut offset: usize,
    mut count: usize,
) -> VmResult<()> {
    if number(vm, r, CAN_WRITE)? == 0 {
        return Err(ns());
    }
    let block = n(vm, r, INPUT_SIZE)?;
    let out_block = n(vm, r, OUTPUT_SIZE)?;
    if block == 0 {
        return Err(managed("System.DivideByZeroException", "Zero transform block size.").into());
    }
    let buffer = get(vm, r, INPUT)?;
    let output = get(vm, r, OUTPUT)?;
    let mut held = n(vm, r, INPUT_COUNT)?;
    let data = vm.io_bytes(source)?;
    if held > 0 {
        let add = count.min(block - held);
        vm.io_write_array(buffer.as_object()?, held, &data[offset..offset + add])?;
        held += add;
        offset += add;
        count -= add;
        put(vm, r, &[(INPUT_COUNT, iv(held)?)])?;
        if held < block {
            return Ok(());
        }
    }
    if held == block {
        let written = transform_block(vm, r, buffer.clone(), 0, block, output.clone(), 0)?;
        write_to_inner(vm, r, output.clone(), 0, written)?;
        put(vm, r, &[(INPUT_COUNT, iv(0)?)])?;
    }
    while count > 0 {
        work(vm, 1)?;
        if count < block {
            let current = vm.io_bytes(source)?;
            vm.io_write_array(buffer.as_object()?, 0, &current[offset..offset + count])?;
            put(vm, r, &[(INPUT_COUNT, iv(count)?)])?;
            return Ok(());
        }
        let blocks = count / block;
        let t = get(vm, r, XFORM)?;
        let multi = boolean(vm, &t, TRANSFORM, "get_CanTransformMultipleBlocks")? && blocks > 1;
        let size = if multi {
            blocks
                .checked_mul(block)
                .ok_or_else(|| Error::ResourceLimit("CryptoStream block overflow".into()))?
        } else {
            block
        };
        let dst = if multi {
            let len = blocks
                .checked_mul(out_block)
                .ok_or_else(|| Error::ResourceLimit("CryptoStream output overflow".into()))?;
            zero(vm, len)?
        } else {
            output.clone()
        };
        let written = transform_block(vm, r, source.clone(), offset, size, dst.clone(), 0)?;
        write_to_inner(vm, r, dst.clone(), 0, written)?;
        if multi {
            let len = vm.io_bytes(&dst)?.len();
            vm.io_write_array(dst.as_object()?, 0, &vec![0; len])?;
        }
        offset += size;
        count -= size;
    }
    Ok(())
}
fn read(
    vm: &mut Runtime,
    r: &Value,
    destination: &Value,
    offset: usize,
    count: usize,
) -> VmResult<usize> {
    if number(vm, r, CAN_READ)? == 0 {
        return Err(ns());
    }
    let block = n(vm, r, INPUT_SIZE)?;
    let out_block = n(vm, r, OUTPUT_SIZE)?;
    if block == 0 || out_block == 0 {
        return Err(managed("System.DivideByZeroException", "Zero transform block size.").into());
    }
    loop {
        work(vm, 1)?;
        let available = n(vm, r, OUTPUT_COUNT)?;
        if available > 0 {
            let output = get(vm, r, OUTPUT)?;
            let mut data = vm.io_bytes(&output)?;
            let copied = count.min(available);
            if copied > 0 {
                vm.io_write_array(destination.as_object()?, offset, &data[..copied])?;
                data.copy_within(copied.., 0);
                data[available - copied..available].fill(0);
                vm.io_write_array(output.as_object()?, 0, &data)?;
                put(vm, r, &[(OUTPUT_COUNT, iv(available - copied)?)])?;
            }
            return Ok(copied);
        }
        if number(vm, r, FINAL)? != 0 {
            return Ok(0);
        }
        let buffer = get(vm, r, INPUT)?;
        let mut held = n(vm, r, INPUT_COUNT)?;
        let mut last = 0;
        let mut eof = false;
        let blocks = count / out_block;
        let multi = if blocks > 1 {
            let t = get(vm, r, XFORM)?;
            boolean(vm, &t, TRANSFORM, "get_CanTransformMultipleBlocks")?
        } else {
            false
        };
        if multi {
            let size = blocks
                .checked_mul(block)
                .ok_or_else(|| Error::ResourceLimit("CryptoStream input overflow".into()))?;
            let temp = zero(vm, size)?;
            last = read_inner(vm, r, temp.clone(), held, size - held)?;
            eof = last == 0;
            let total = held
                .checked_add(last.max(0) as usize)
                .ok_or_else(|| Error::ResourceLimit("CryptoStream read overflow".into()))?;
            if total >= block {
                let previous = vm.io_bytes(&buffer)?;
                vm.io_write_array(temp.as_object()?, 0, &previous[..held])?;
                vm.io_write_array(buffer.as_object()?, 0, &vec![0; held])?;
                let whole = total / block * block;
                held = total - whole;
                if held > 0 {
                    let b = vm.io_bytes(&temp)?;
                    vm.io_write_array(buffer.as_object()?, 0, &b[whole..whole + held])?;
                }
                put(vm, r, &[(INPUT_COUNT, iv(held)?)])?;
                let written =
                    transform_block(vm, r, temp.clone(), 0, whole, destination.clone(), offset)?;
                vm.io_write_array(temp.as_object()?, 0, &vec![0; size])?;
                if written > 0 {
                    return Ok(written);
                }
            } else {
                let data = vm.io_bytes(&temp)?;
                if last > 0 {
                    vm.io_write_array(buffer.as_object()?, held, &data[held..total])?;
                }
                held = total;
                put(vm, r, &[(INPUT_COUNT, iv(held)?)])?;
            }
        }
        if !eof {
            while held < block {
                last = read_inner(vm, r, buffer.clone(), held, block - held)?;
                if last <= 0 {
                    break;
                }
                held += last as usize;
                put(vm, r, &[(INPUT_COUNT, iv(held)?)])?;
            }
        }
        if last <= 0 {
            let output = transform_final(vm, r)?;
            let len = vm.io_bytes(&output)?.len();
            put(
                vm,
                r,
                &[
                    (OUTPUT, output),
                    (OUTPUT_COUNT, iv(len)?),
                    (FINAL, Value::I32(1)),
                ],
            )?;
        } else {
            let output = get(vm, r, OUTPUT)?;
            let written = transform_block(vm, r, buffer.clone(), 0, held, output, 0)?;
            put(vm, r, &[(OUTPUT_COUNT, iv(written)?)])?;
        }
        put(vm, r, &[(INPUT_COUNT, iv(0)?)])?;
    }
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    ret: &str,
) -> VmResult<Option<Value>> {
    if !e.signature.has_this {
        return Err(unsupported(e));
    }
    if let Some(result) = vm.crypto_stream_async_call(e, args, p, ret) {
        return result;
    }
    let r = &args[0];
    if e.name == ".ctor"
        && (p == [STREAM, TRANSFORM, MODE] || p == [STREAM, TRANSFORM, MODE, BOOL])
        && ret == VOID
    {
        if matches!(args[2], Value::Null) {
            return Err(argument(vm, "System.ArgumentNullException", "transform"));
        }
        let mode = args[3].as_i32()?;
        if !matches!(mode, 0 | 1) {
            return Err(argument(vm, "System.ArgumentException", "mode"));
        }
        if !boolean(
            vm,
            &args[1],
            STREAM,
            if mode == 0 {
                "get_CanRead"
            } else {
                "get_CanWrite"
            },
        )? {
            return Err(argument(vm, "System.ArgumentException", "stream"));
        }
        let input = virtual_call(
            vm,
            &args[2],
            TRANSFORM,
            "get_InputBlockSize",
            vec![],
            TypeSig::I4,
            &[],
        )?
        .ok_or_else(|| invalid("InputBlockSize returned void"))?
        .as_i32()?;
        if input < 0 {
            return Err(managed("System.OverflowException", "Negative buffer size.").into());
        }
        let input_buffer = zero(vm, input as usize)?;
        let output = virtual_call(
            vm,
            &args[2],
            TRANSFORM,
            "get_OutputBlockSize",
            vec![],
            TypeSig::I4,
            &[],
        )?
        .ok_or_else(|| invalid("OutputBlockSize returned void"))?
        .as_i32()?;
        if output < 0 {
            return Err(managed("System.OverflowException", "Negative buffer size.").into());
        }
        let output_buffer = zero(vm, output as usize)?;
        put(
            vm,
            r,
            &[
                (INNER, args[1].clone()),
                (XFORM, args[2].clone()),
                (INPUT_SIZE, Value::I32(input)),
                (OUTPUT_SIZE, Value::I32(output)),
                (INPUT, input_buffer),
                (OUTPUT, output_buffer),
                (CAN_READ, Value::I32(i32::from(mode == 0))),
                (CAN_WRITE, Value::I32(i32::from(mode == 1))),
                (
                    LEAVE_OPEN,
                    if p.len() == 4 {
                        args[4].clone()
                    } else {
                        Value::I32(0)
                    },
                ),
            ],
        )?;
        return Ok(None);
    }
    if p.is_empty() {
        if ret == BOOL {
            let token = match e.name.as_str() {
                "get_CanRead" => Some(CAN_READ),
                "get_CanWrite" => Some(CAN_WRITE),
                "get_HasFlushedFinalBlock" => Some(FINAL),
                "get_CanSeek" | "get_CanTimeout" => return Ok(Some(Value::I32(0))),
                _ => None,
            };
            if let Some(t) = token {
                return Ok(Some(Value::I32(number(vm, r, t)?)));
            }
        }
        if ret == VOID {
            match e.name.as_str() {
                "FlushFinalBlock" => {
                    flush_final(vm, r)?;
                    return Ok(None);
                }
                "Flush" => {
                    if number(vm, r, CAN_WRITE)? != 0 {
                        stream(vm, r, "Flush", vec![], TypeSig::Void, &[])?;
                    }
                    return Ok(None);
                }
                "Clear" | "Close" | "Dispose" => {
                    dispose(vm, r, true)?;
                    return Ok(None);
                }
                _ => {}
            }
        }
        if e.name == "ReadByte" && ret == INT {
            let dst = bytes(vm, &[0])?;
            let count = read(vm, r, &dst, 0, 1)?;
            return Ok(Some(Value::I32(if count == 0 {
                -1
            } else {
                i32::from(vm.io_bytes(&dst)?[0])
            })));
        }
    }
    if e.name == "Dispose" && p == [BOOL] && ret == VOID {
        dispose(vm, r, args[1].as_i32()? != 0)?;
        return Ok(None);
    }
    let unseekable = match e.name.as_str() {
        "get_Length" | "get_Position" => p.is_empty() && ret == "System.Int64",
        "set_Position" | "SetLength" => p == ["System.Int64"] && ret == VOID,
        "Seek" => p == ["System.Int64", "System.IO.SeekOrigin"] && ret == "System.Int64",
        _ => false,
    };
    if unseekable {
        return Err(ns());
    }
    if (matches!(e.name.as_str(), "get_ReadTimeout" | "get_WriteTimeout")
        && p.is_empty()
        && ret == INT)
        || (matches!(e.name.as_str(), "set_ReadTimeout" | "set_WriteTimeout")
            && p == [INT]
            && ret == VOID)
    {
        return Err(managed(
            "System.InvalidOperationException",
            "Timeouts are not supported on this stream.",
        )
        .into());
    }
    if e.name == "Read" && p == [BYTE_ARRAY, INT, INT] && ret == INT {
        let (offset, count) = validate(vm, &args[1], &args[2], &args[3])?;
        return Ok(Some(iv(read(vm, r, &args[1], offset, count)?)?));
    }
    if e.name == "Write" && p == [BYTE_ARRAY, INT, INT] && ret == VOID {
        let (offset, count) = validate(vm, &args[1], &args[2], &args[3])?;
        write(vm, r, &args[1], offset, count)?;
        return Ok(None);
    }
    if e.name == "Write" && p == [READ_SPAN] && ret == VOID {
        let data = span(vm, &args[1])?;
        let buffer = bytes(vm, &data)?;
        virtual_call(
            vm,
            r,
            NAME,
            "Write",
            vec![
                TypeSig::SzArray(Box::new(TypeSig::U1)),
                TypeSig::I4,
                TypeSig::I4,
            ],
            TypeSig::Void,
            &[buffer, iv(0)?, iv(data.len())?],
        )?;
        return Ok(None);
    }
    if e.name == "Read" && p == [SPAN] && ret == INT {
        let len = capacity(vm, &args[1])?;
        let buffer = zero(vm, len)?;
        let value = virtual_call(
            vm,
            r,
            NAME,
            "Read",
            vec![
                TypeSig::SzArray(Box::new(TypeSig::U1)),
                TypeSig::I4,
                TypeSig::I4,
            ],
            TypeSig::I4,
            &[buffer.clone(), iv(0)?, iv(len)?],
        )?
        .ok_or_else(|| invalid("Read callback returned void"))?;
        let count = value.as_i32()?;
        if count < 0 || count as usize > len {
            return Err(invalid("Read callback returned invalid count").into());
        }
        let data = vm.io_bytes(&buffer)?;
        write_span(vm, &args[1], &data[..count as usize])?;
        return Ok(Some(value));
    }
    if e.name == "WriteByte" && p == ["System.Byte"] && ret == VOID {
        let held = n(vm, r, INPUT_COUNT)?;
        let block = n(vm, r, INPUT_SIZE)?;
        let byte = args[1].as_i32()? as u8;
        if held + 1 < block {
            let buffer = get(vm, r, INPUT)?;
            vm.io_write_array(buffer.as_object()?, held, &[byte])?;
            put(vm, r, &[(INPUT_COUNT, iv(held + 1)?)])?;
        } else {
            let buffer = bytes(vm, &[byte])?;
            write(vm, r, &buffer, 0, 1)?;
        }
        return Ok(None);
    }
    if e.name == "CopyTo" && (p == [STREAM] || p == [STREAM, INT]) && ret == VOID {
        if matches!(args[1], Value::Null) {
            return Err(argument(vm, "System.ArgumentNullException", "destination"));
        }
        let readable = boolean(vm, &args[1], STREAM, "get_CanRead")?;
        let writable = boolean(vm, &args[1], STREAM, "get_CanWrite")?;
        if !readable && !writable {
            return Err(disposed());
        }
        if !writable {
            return Err(ns());
        }
        let size = if p.len() == 2 {
            args[2].as_i32()?
        } else {
            81920
        };
        if size <= 0 {
            return Err(argument(
                vm,
                "System.ArgumentOutOfRangeException",
                "bufferSize",
            ));
        }
        if number(vm, r, CAN_READ)? == 0 {
            return Err(ns());
        }
        let buffer = zero(vm, size as usize)?;
        loop {
            let count = read(vm, r, &buffer, 0, size as usize)?;
            virtual_call(
                vm,
                &args[1],
                STREAM,
                "Write",
                vec![
                    TypeSig::SzArray(Box::new(TypeSig::U1)),
                    TypeSig::I4,
                    TypeSig::I4,
                ],
                TypeSig::Void,
                &[buffer.clone(), iv(0)?, iv(count)?],
            )?;
            if count == 0 {
                break;
            }
        }
        let len = vm.io_bytes(&buffer)?.len();
        vm.io_write_array(buffer.as_object()?, 0, &vec![0; len])?;
        return Ok(None);
    }
    Err(unsupported(e))
}

#[cfg(test)]
#[path = "crypto_stream_resource_tests.rs"]
mod resource_tests;
