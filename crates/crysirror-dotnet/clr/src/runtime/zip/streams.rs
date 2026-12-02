use super::*;

pub(super) fn data_start(vm: &mut Runtime, entry: &Value) -> VmResult<u64> {
    let archive = get(vm, entry, E_ARCHIVE)?;
    let source = get(vm, &archive, SOURCE)?;
    let offset = number(vm, entry, E_OFFSET)?;
    let local = read_at(vm, &source, offset, 30)?;
    if format::u32_at(&local, 0)? != format::LOCAL {
        return Err(bad("Local ZIP header is corrupt.").into());
    }
    let flags = format::u16_at(&local, 6)?;
    let method = format::u16_at(&local, 8)?;
    if flags & 1 != 0 || int(vm, entry, E_FLAGS)? & 1 != 0 {
        return Err(bad("Encrypted ZIP entries are not supported.").into());
    }
    if method != int(vm, entry, E_METHOD)? as u16 {
        return Err(bad("Local and central ZIP compression methods differ.").into());
    }
    let n = u64::from(format::u16_at(&local, 26)?);
    let x = u64::from(format::u16_at(&local, 28)?);
    let start = offset
        .checked_add(30)
        .and_then(|v| v.checked_add(n))
        .and_then(|v| v.checked_add(x))
        .ok_or_else(|| bad("ZIP local offset overflow"))?;
    if start
        .checked_add(number(vm, entry, E_COMPRESSED)?)
        .is_none_or(|end| end > number(vm, &archive, DIR_OFFSET).unwrap_or(0))
    {
        return Err(bad("ZIP entry data is outside the local data area.").into());
    }
    Ok(start)
}
fn open_read(vm: &mut Runtime, entry: &Value) -> VmResult<Value> {
    let archive = get(vm, entry, E_ARCHIVE)?;
    let method = int(vm, entry, E_METHOD)?;
    if method != 0 && method != 8 {
        return Err(bad("This ZIP compression method is not supported.").into());
    }
    let at = data_start(vm, entry)?;
    let size = number(vm, entry, E_COMPRESSED)?;
    let bounded = object(
        vm,
        BOUNDED,
        &[
            (S_ENTRY, entry.clone()),
            (S_START, Value::I64(at as i64)),
            (S_LIMIT, Value::I64(size as i64)),
            (SOURCE, get(vm, &archive, SOURCE)?),
        ],
    )?;
    let inner = if method == 8 {
        super::compression::zip_deflate_stream(vm, bounded, false, 0, false)?
    } else {
        bounded
    };
    root(vm, inner.clone());
    object(
        vm,
        ENTRY_STREAM,
        &[
            (S_ENTRY, entry.clone()),
            (S_INNER, inner),
            (MODE, Value::I32(0)),
            (S_CRC, Value::I32(-1)),
        ],
    )
    .map_err(Into::into)
}
pub(super) fn open(vm: &mut Runtime, entry: &Value) -> VmResult<Value> {
    let archive = get(vm, entry, E_ARCHIVE)?;
    if matches!(archive, Value::Null) {
        return Err(state("The entry has been deleted."));
    }
    archive_open(vm, &archive)?;
    match int(vm, &archive, MODE)? {
        0 => open_read(vm, entry),
        1 => {
            if int(vm, entry, E_OPENED)? != 0 || int(vm, entry, E_FINISHED)? != 0 {
                return Err(managed(
                    "System.IO.IOException",
                    "The entry has already been written.",
                )
                .into());
            }
            let proxy = object(vm, OUTPUT, &[(S_ENTRY, entry.clone())])?;
            let inner = if int(vm, entry, E_METHOD)? == 8 {
                super::compression::zip_deflate_stream(
                    vm,
                    proxy,
                    true,
                    int(vm, entry, E_LEVEL)?,
                    false,
                )?
            } else {
                proxy
            };
            root(vm, inner.clone());
            let stream = object(
                vm,
                ENTRY_STREAM,
                &[
                    (S_ENTRY, entry.clone()),
                    (S_INNER, inner),
                    (MODE, Value::I32(1)),
                    (S_CRC, Value::I32(-1)),
                ],
            )?;
            set(vm, entry, E_STREAM, stream.clone())?;
            set(vm, entry, E_OPENED, Value::I32(1))?;
            set(vm, &archive, ACTIVE, entry.clone())?;
            Ok(stream)
        }
        2 => {
            if !matches!(get(vm, entry, E_STREAM)?, Value::Null) {
                return Err(managed("System.IO.IOException", "The entry is already open.").into());
            }
            let mut memory = get(vm, entry, E_MEMORY)?;
            if matches!(memory, Value::Null) {
                let size = usize::try_from(number(vm, entry, E_SIZE)?).map_err(|_| {
                    Error::ResourceLimit("ZIP update entry exceeds native address space".into())
                })?;
                vm.heap.check_array_allocation(size, 1, &Value::I32(0))?;
                crate::resource_limits::check_limit(
                    "ZIP update decompression",
                    vm.resource_limits().max_decompressed_bytes_per_stream,
                    size,
                )?;
                memory = memory_stream(vm)?;
                if int(vm, entry, E_NEW)? == 0 {
                    let input = open_read(vm, entry)?;
                    let buffer = bytes(vm, &vec![0; 8192])?;
                    loop {
                        let n = stream_read(vm, &input, &buffer, 0, 8192)?;
                        if n == 0 {
                            break;
                        }
                        stream_write(vm, &memory, &buffer, 0, n)?;
                    }
                    close(vm, &input)?;
                }
                set(vm, entry, E_MEMORY, memory.clone())?;
            }
            stream_seek(vm, &memory, 0)?;
            let stream = object(
                vm,
                ENTRY_STREAM,
                &[
                    (S_ENTRY, entry.clone()),
                    (S_INNER, memory),
                    (MODE, Value::I32(2)),
                ],
            )?;
            set(vm, entry, E_STREAM, stream.clone())?;
            set(vm, entry, E_OPENED, Value::I32(1))?;
            Ok(stream)
        }
        _ => Err(invalid("Invalid ZIP archive mode").into()),
    }
}
fn ensure(vm: &Runtime, r: &Value) -> VmResult<()> {
    if int(vm, r, CLOSED)? != 0 {
        return Err(disposed());
    }
    if int(vm, r, FAILED)? != 0 {
        return Err(bad("The ZIP entry stream is faulted.").into());
    }
    Ok(())
}
fn begin_header(vm: &mut Runtime, entry: &Value) -> VmResult<()> {
    if int(vm, entry, E_STARTED)? != 0 {
        return Ok(());
    }
    let archive = get(vm, entry, E_ARCHIVE)?;
    let offset = number(vm, &archive, POSITION)?;
    set_number(vm, entry, E_OFFSET, offset)?;
    let flags = int(vm, entry, E_FLAGS)? | 8;
    set(vm, entry, E_FLAGS, Value::I32(flags))?;
    let row = archive::record(vm, entry)?;
    archive::append(vm, &archive, &format::local_header(&row, true)?)?;
    let start = number(vm, &archive, POSITION)?;
    set_number(vm, entry, E_DATA_START, start)?;
    set(vm, entry, E_STARTED, Value::I32(1))?;
    Ok(())
}
fn range(vm: &mut Runtime, args: &[Value]) -> VmResult<(usize, usize)> {
    if matches!(args[1], Value::Null) {
        return Err(argument(
            vm,
            "System.ArgumentNullException",
            "buffer",
            "buffer",
        ));
    }
    let offset = args[2].as_i32()?;
    let count = args[3].as_i32()?;
    if offset < 0 {
        return Err(argument(
            vm,
            "System.ArgumentOutOfRangeException",
            "offset",
            "offset",
        ));
    }
    if count < 0 {
        return Err(argument(
            vm,
            "System.ArgumentOutOfRangeException",
            "count",
            "count",
        ));
    }
    let size = match vm.heap.get(args[1].as_object()?)? {
        ObjectData::Array {
            element_type,
            elements,
            lengths,
            lower_bounds,
        } if *element_type == TypeHandle::builtin(5)
            && lengths.len() == 1
            && lower_bounds == &[0] =>
        {
            elements.len()
        }
        _ => return Err(invalid("ZIP stream buffer requires byte[]").into()),
    };
    if offset as usize > size {
        return Err(argument(
            vm,
            "System.ArgumentOutOfRangeException",
            "offset",
            "Offset exceeds the array.",
        ));
    }
    if count as usize > size - offset as usize {
        return Err(argument(
            vm,
            "System.ArgumentOutOfRangeException",
            "count",
            "Length exceeds the array.",
        ));
    }
    Ok((offset as usize, count as usize))
}
fn read(
    vm: &mut Runtime,
    r: &Value,
    array: &Value,
    start: usize,
    count: usize,
    family: &str,
) -> VmResult<usize> {
    ensure(vm, r)?;
    if family == OUTPUT || family == ENTRY_STREAM && int(vm, r, MODE)? == 1 {
        return Err(not_supported("The stream does not support reading."));
    }
    if int(vm, r, BUSY)? != 0 {
        return Err(state(
            "A ZIP stream callback cannot reenter its active operation.",
        ));
    }
    let mark = vm.transient_roots.len();
    set(vm, r, BUSY, Value::I32(1))?;
    let result = read_core(vm, r, array, start, count, family);
    set(vm, r, BUSY, Value::I32(0))?;
    if result.is_err() {
        set(vm, r, FAILED, Value::I32(1))?;
    }
    vm.transient_roots.truncate(mark);
    if result.is_ok() {
        safepoint(vm)?;
    }
    result
}
fn read_core(
    vm: &mut Runtime,
    r: &Value,
    array: &Value,
    start: usize,
    count: usize,
    family: &str,
) -> VmResult<usize> {
    if count == 0 {
        return Ok(0);
    }
    if family == BOUNDED {
        let position = number(vm, r, S_POSITION)?;
        let size = number(vm, r, S_LIMIT)?;
        let n = count.min(usize::try_from(size.saturating_sub(position)).unwrap_or(usize::MAX));
        if n == 0 {
            return Ok(0);
        }
        let source = get(vm, r, SOURCE)?;
        let at = number(vm, r, S_START)?
            .checked_add(position)
            .ok_or_else(|| bad("ZIP input offset overflow"))?;
        stream_seek(vm, &source, at)?;
        let n = stream_read(vm, &source, array, start, n)?;
        if n == 0 {
            return Err(bad("Unexpected end of ZIP entry data.").into());
        }
        set_number(vm, r, S_POSITION, position + n as u64)?;
        return Ok(n);
    }
    let inner = get(vm, r, S_INNER)?;
    let mode = int(vm, r, MODE)?;
    if mode == 2 {
        return stream_read(vm, &inner, array, start, count);
    }
    let entry = get(vm, r, S_ENTRY)?;
    let position = number(vm, r, S_POSITION)?;
    let limit = vm.resource_limits().max_decompressed_bytes_per_stream;
    let wanted = count.min(8192);
    let buffer = bytes(vm, &vec![0; wanted])?;
    let n = stream_read(vm, &inner, &buffer, 0, wanted)?;
    let new = position
        .checked_add(n as u64)
        .ok_or_else(|| Error::ResourceLimit("ZIP expansion length overflow".into()))?;
    crate::resource_limits::check_limit(
        "ZIP entry decompressed bytes",
        limit,
        usize::try_from(new).map_err(|_| {
            Error::ResourceLimit("ZIP expansion exceeds native address space".into())
        })?,
    )?;
    if new > number(vm, &entry, E_SIZE)? {
        return Err(bad("ZIP expanded length exceeds the directory declaration.").into());
    }
    if n == 0 {
        if new != number(vm, &entry, E_SIZE)?
            || !int(vm, r, S_CRC)? as u32 != int(vm, &entry, E_CRC)? as u32
        {
            return Err(bad("ZIP entry length or CRC32 is invalid.").into());
        }
        if int(vm, &entry, E_METHOD)? == 8 {
            let (done, consumed, output) = super::compression::zip_decode_status(vm, &inner)?;
            if !done || consumed as u64 != number(vm, &entry, E_COMPRESSED)? || output as u64 != new
            {
                return Err(bad("ZIP DEFLATE terminator or compressed length is invalid.").into());
            }
        }
        set(vm, r, S_END, Value::I32(1))?;
        return Ok(0);
    }
    let data = vm.io_bytes(&buffer)?;
    work(vm, n)?;
    let crc = crc_update(int(vm, r, S_CRC)? as u32, &data[..n]);
    vm.io_write_array(array.as_object()?, start, &data[..n])?;
    set(vm, r, S_CRC, Value::I32(crc as i32))?;
    set_number(vm, r, S_POSITION, new)?;
    Ok(n)
}
fn write(
    vm: &mut Runtime,
    r: &Value,
    array: &Value,
    start: usize,
    count: usize,
    family: &str,
) -> VmResult<()> {
    if family == ENTRY_STREAM && int(vm, r, MODE)? == 1 && int(vm, r, CLOSED)? == 2 {
        return Err(not_supported("The ZIP entry no longer supports writing."));
    }
    ensure(vm, r)?;
    if family == BOUNDED || family == ENTRY_STREAM && int(vm, r, MODE)? == 0 {
        return Err(not_supported("The stream does not support writing."));
    }
    if int(vm, r, BUSY)? != 0 {
        return Err(state(
            "A ZIP stream callback cannot reenter its active operation.",
        ));
    }
    let mark = vm.transient_roots.len();
    set(vm, r, BUSY, Value::I32(1))?;
    let result = write_core(vm, r, array, start, count, family);
    set(vm, r, BUSY, Value::I32(0))?;
    if result.is_err() {
        set(vm, r, FAILED, Value::I32(1))?;
        if family == OUTPUT || int(vm, r, MODE)? == 1 {
            let entry = get(vm, r, S_ENTRY)?;
            let archive = get(vm, &entry, E_ARCHIVE)?;
            set(vm, &archive, FAILED, Value::I32(1))?;
        }
    }
    vm.transient_roots.truncate(mark);
    result
}
fn write_core(
    vm: &mut Runtime,
    r: &Value,
    array: &Value,
    start: usize,
    count: usize,
    family: &str,
) -> VmResult<()> {
    if family == OUTPUT {
        let entry = get(vm, r, S_ENTRY)?;
        let archive = get(vm, &entry, E_ARCHIVE)?;
        archive_open(vm, &archive)?;
        begin_header(vm, &entry)?;
        let compressed = number(vm, &archive, POSITION)?
            .checked_sub(number(vm, &entry, E_DATA_START)?)
            .and_then(|n| n.checked_add(count as u64))
            .ok_or_else(|| Error::ResourceLimit("ZIP compressed size overflow".into()))?;
        if compressed >= u32::MAX as u64 {
            return Err(Error::Unsupported(
                "Streaming ZIP Create compressed entries must be smaller than 4 GiB".into(),
            )
            .into());
        }
        for offset in (0..count).step_by(8192) {
            let n = (count - offset).min(8192);
            let data = byte_slice(vm, array, start + offset, n)?;
            archive::append(vm, &archive, &data)?;
        }
        return Ok(());
    }
    let inner = get(vm, r, S_INNER)?;
    if int(vm, r, MODE)? == 2 {
        return stream_write(vm, &inner, array, start, count);
    }
    let entry = get(vm, r, S_ENTRY)?;
    let archive = get(vm, &entry, E_ARCHIVE)?;
    archive_open(vm, &archive)?;
    let old = number(vm, r, S_POSITION)?;
    let new = old
        .checked_add(count as u64)
        .ok_or_else(|| Error::ResourceLimit("ZIP entry size overflow".into()))?;
    // A nonseekable Create writer cannot retroactively reserve the ZIP64 local
    // extra field. Reject this unimplemented crossing before writing a chunk.
    if new >= u32::MAX as u64 {
        return Err(Error::Unsupported("Streaming ZIP Create entries must be smaller than 4 GiB; unknown-length ZIP64 creation is not implemented".into()).into());
    }
    work(vm, count)?;
    let mut crc = int(vm, r, S_CRC)? as u32;
    for offset in (0..count).step_by(8192) {
        let data = byte_slice(vm, array, start + offset, (count - offset).min(8192))?;
        crc = crc_update(crc, &data);
    }
    stream_write(vm, &inner, array, start, count)?;
    set_number(vm, r, S_POSITION, new)?;
    set(vm, r, S_CRC, Value::I32(crc as i32))?;
    Ok(())
}
pub(super) fn close(vm: &mut Runtime, r: &Value) -> VmResult<()> {
    if int(vm, r, CLOSED)? != 0 {
        set(vm, r, CLOSED, Value::I32(1))?;
        return Ok(());
    }
    let entry = get(vm, r, S_ENTRY)?;
    let mode = int(vm, r, MODE)?;
    let inner = get(vm, r, S_INNER)?;
    if matches!(inner, Value::Null) {
        set(vm, r, CLOSED, Value::I32(1))?;
        return Ok(());
    }
    let result = (|| {
        if mode != 2 {
            stream_close(vm, &inner)?;
        }
        if mode == 1 {
            let archive = get(vm, &entry, E_ARCHIVE)?;
            if int(vm, &entry, E_STARTED)? == 0 {
                archive::finish_empty(vm, &entry)?;
            } else {
                let size = number(vm, r, S_POSITION)?;
                let compressed = number(vm, &archive, POSITION)?
                    .checked_sub(number(vm, &entry, E_DATA_START)?)
                    .ok_or_else(|| bad("ZIP output position changed"))?;
                let crc = !(int(vm, r, S_CRC)? as u32);
                set_number(vm, &entry, E_SIZE, size)?;
                set_number(vm, &entry, E_COMPRESSED, compressed)?;
                set(vm, &entry, E_CRC, Value::I32(crc as i32))?;
                let mut descriptor = Vec::new();
                format::put32(&mut descriptor, format::DESCRIPTOR);
                format::put32(&mut descriptor, crc);
                if size >= u32::MAX as u64 || compressed >= u32::MAX as u64 {
                    format::put64(&mut descriptor, compressed);
                    format::put64(&mut descriptor, size);
                } else {
                    format::put32(&mut descriptor, compressed as u32);
                    format::put32(&mut descriptor, size as u32);
                }
                archive::append(vm, &archive, &descriptor)?;
                set(vm, &entry, E_FINISHED, Value::I32(1))?;
                set(vm, &archive, ACTIVE, Value::Null)?;
            }
        }
        Ok(())
    })();
    set(vm, r, CLOSED, Value::I32(1))?;
    if mode != 0 {
        set(vm, &entry, E_STREAM, Value::Null)?;
    }
    result
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    family: &str,
) -> VmResult<Option<Value>> {
    let r = &args[0];
    let name = e.name.as_str();
    let mode = int(vm, r, MODE)?;
    if matches!(
        name,
        "get_CanRead" | "get_CanWrite" | "get_CanSeek" | "get_CanTimeout"
    ) {
        let open = int(vm, r, CLOSED)? == 0;
        let value = match name {
            "get_CanRead" => open && (family == BOUNDED || family == ENTRY_STREAM && mode != 1),
            "get_CanWrite" => open && (family == OUTPUT || family == ENTRY_STREAM && mode != 0),
            "get_CanSeek" => open && family == ENTRY_STREAM && mode == 2,
            _ => false,
        };
        return Ok(Some(Value::I32(value as i32)));
    }
    if matches!(name, "Dispose" | "Close") {
        close(vm, r)?;
        return Ok(None);
    }
    if matches!(
        name,
        "get_ReadTimeout" | "get_WriteTimeout" | "set_ReadTimeout" | "set_WriteTimeout"
    ) {
        return Err(state("Timeouts are not supported on this stream."));
    }
    if name == "Flush" {
        ensure(vm, r)?;
        if family == BOUNDED
            || family == ENTRY_STREAM && mode == 0 && int(vm, &get(vm, r, S_ENTRY)?, E_METHOD)? == 0
        {
            return Err(not_supported(
                "A stored read-only ZIP entry cannot be flushed.",
            ));
        }
        if family == ENTRY_STREAM {
            let inner = get(vm, r, S_INNER)?;
            virtual_call(vm, &inner, "Flush", vec![], TypeSig::Void, &[])?;
        }
        return Ok(None);
    }
    if matches!(
        name,
        "get_Length" | "get_Position" | "set_Position" | "SetLength" | "Seek"
    ) {
        ensure(vm, r)?;
        if family == ENTRY_STREAM && mode == 1 && name == "get_Position" {
            return Ok(Some(Value::I64(number(vm, r, S_POSITION)? as i64)));
        }
        if family == ENTRY_STREAM
            && mode == 0
            && matches!(name, "get_Length" | "get_Position")
            && int(vm, &get(vm, r, S_ENTRY)?, E_METHOD)? == 0
        {
            return Ok(Some(Value::I64(if name == "get_Length" {
                number(vm, &get(vm, r, S_ENTRY)?, E_SIZE)?
            } else {
                number(vm, r, S_POSITION)?
            } as i64)));
        }
        if family != ENTRY_STREAM || mode != 2 {
            return Err(not_supported("Seeking is not supported on this stream."));
        }
        ensure(vm, r)?;
        let inner = get(vm, r, S_INNER)?;
        // Reuse the exact public descriptor for the actual expandable MemoryStream.
        let mut copy = e.clone();
        copy.owner = vm.builtin_type("System.IO.MemoryStream");
        let mut values = args.to_vec();
        values[0] = inner;
        return vm.call_external(&copy, &values);
    }
    if name == "CopyTo" {
        if matches!(args[1], Value::Null) {
            return Err(argument(
                vm,
                "System.ArgumentNullException",
                "destination",
                "destination",
            ));
        }
        let count = if args.len() == 3 {
            args[2].as_i32()?
        } else {
            81920
        };
        if count <= 0 {
            return Err(argument(
                vm,
                "System.ArgumentOutOfRangeException",
                "bufferSize",
                "bufferSize",
            ));
        }
        ensure(vm, r)?;
        if !bool_property(vm, &args[1], "get_CanWrite")? {
            return Err(not_supported(
                "Destination stream does not support writing.",
            ));
        }
        let size = (count as usize).min(8192);
        let buffer = bytes(vm, &vec![0; size])?;
        loop {
            let n = read(vm, r, &buffer, 0, size, family)?;
            if n == 0 {
                break;
            }
            stream_write(vm, &args[1], &buffer, 0, n)?;
        }
        return Ok(None);
    }
    let mark = vm.transient_roots.len();
    let operation = (|| {
        if name == "ReadByte" {
            let buffer = bytes(vm, &[0])?;
            let n = read(vm, r, &buffer, 0, 1, family)?;
            return Ok(Some(Value::I32(if n == 0 {
                -1
            } else {
                i32::from(vm.io_bytes(&buffer)?[0])
            })));
        }
        if name == "WriteByte" {
            let buffer = bytes(vm, &[args[1].as_i32()? as u8])?;
            write(vm, r, &buffer, 0, 1, family)?;
            return Ok(None);
        }
        if p.len() == 1 {
            vm.span_validate(&args[1])?;
            let _hold = vm.span_root(&args[1])?;
            let (ty, _, _, count) = vm.span_parts(&args[1])?;
            let count = usize::try_from(count).map_err(|_| invalid("Negative ZIP span length"))?;
            if ty.generic_args != [TypeHandle::builtin(5)] {
                return Err(invalid("ZIP span requires byte elements").into());
            }
            let size = count.min(8192);
            vm.heap.check_array_allocation(size, 1, &Value::I32(0))?;
            let buffer = bytes(vm, &vec![0; size])?;
            if name == "Read" {
                let n = read(vm, r, &buffer, 0, size, family)?;
                let values = vm.array_elements(&buffer)?;
                vm.span_write_values(&args[1], 0, &values[..n])?;
                Ok(Some(Value::I32(n as i32)))
            } else {
                if count == 0 {
                    write(vm, r, &buffer, 0, 0, family)?;
                }
                for offset in (0..count).step_by(8192) {
                    let n = (count - offset).min(8192);
                    work(vm, n)?;
                    let mut data = Vec::new();
                    data.try_reserve_exact(n)
                        .map_err(|_| Error::ResourceLimit("ZIP span staging".into()))?;
                    for index in offset..offset + n {
                        let address = vm.span_element_address(&args[1], index as i32)?;
                        data.push(vm.read_byref(&address)?.as_i32()? as u8);
                    }
                    vm.io_write_array(buffer.as_object()?, 0, &data)?;
                    write(vm, r, &buffer, 0, n, family)?;
                }
                Ok(None)
            }
        } else {
            let (offset, count) = range(vm, args)?;
            if name == "Read" {
                Ok(Some(Value::I32(
                    read(vm, r, &args[1], offset, count, family)? as i32,
                )))
            } else {
                write(vm, r, &args[1], offset, count, family)?;
                Ok(None)
            }
        }
    })();
    vm.transient_roots.truncate(mark);
    operation
}
