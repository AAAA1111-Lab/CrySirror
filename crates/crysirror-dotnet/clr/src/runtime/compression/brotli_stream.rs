//! Managed synchronous BrotliStream integration. Endpoint references are traced
//! fields; native codec state contains no managed references and is GC-swept.
use super::*;
#[cfg(test)]
#[path = "brotli/managed_tests.rs"]
mod tests;

enum State {
    Decoder(Box<brotli::Decoder>),
    Encoder(brotli::Encoder),
}
#[derive(Default)]
pub(crate) struct CompressionState {
    streams: HashMap<ObjectRef, State>,
}
impl CompressionState {
    pub(crate) fn release_unreachable(&mut self, heap: &Heap) {
        self.streams.retain(|object, _| heap.is_live(*object));
    }
}
fn object(vm: &Runtime, r: &Value) -> Result<ObjectRef> {
    vm.deref(r)?.as_object()
}
fn error(e: brotli::Error) -> Trap {
    match e {
        brotli::Error::Invalid(code) => managed(
            "System.InvalidOperationException",
            &format!("Invalid Brotli data ({code})."),
        )
        .into(),
        brotli::Error::StateLimit => {
            Error::ResourceLimit("Brotli compression state byte budget".into()).into()
        }
        brotli::Error::Allocation => Error::ResourceLimit("Brotli allocation failed".into()).into(),
        brotli::Error::WorkLimit => {
            Error::ResourceLimit("Brotli compression work budget".into()).into()
        }
        brotli::Error::OutputLimit => {
            Error::ResourceLimit("Brotli cumulative decompressed byte budget".into()).into()
        }
    }
}
fn strict(vm: &mut Runtime) -> Result<bool> {
    let owner = vm.builtin_type(BROTLI);
    let key = field(&owner, STRICT_CACHE);
    if let Some(v) = vm.statics.get(&key) {
        return Ok(v.as_i32()? != 0);
    }
    let value = app_context::get_switch(
        vm,
        &"System.IO.Compression.UseStrictValidation"
            .encode_utf16()
            .collect::<Vec<_>>(),
    )?
    .unwrap_or(false);
    vm.statics.insert(key, Value::I32(i32::from(value)));
    Ok(value)
}
pub(super) fn ensure(vm: &Runtime, r: &Value, mode: Option<i32>) -> VmResult<()> {
    // BrotliStream checks mode before the disposed state for Read/Write.
    if mode.is_some_and(|m| number(vm, r, MODE).ok() != Some(m)) {
        return Err(managed(
            "System.InvalidOperationException",
            "The compression mode does not permit this operation.",
        )
        .into());
    }
    if number(vm, r, OPEN)? == 0 {
        return Err(managed(
            "System.ObjectDisposedException",
            "Cannot access a closed stream.",
        )
        .into());
    }
    if number(vm, r, FAILED)? != 0 {
        return Err(managed(
            "System.InvalidOperationException",
            "The Brotli stream is in a failed state.",
        )
        .into());
    }
    Ok(())
}
pub(super) fn construct(
    vm: &mut Runtime,
    r: &Value,
    endpoint: Value,
    compress: bool,
    level: u8,
    leave_open: bool,
) -> VmResult<()> {
    let state = if compress {
        let size = std::mem::size_of::<brotli::Encoder>();
        if size
            > vm.resource_limits()
                .max_compression_state_bytes_per_stream
                .unwrap_or(usize::MAX)
        {
            return Err(error(brotli::Error::StateLimit));
        }
        State::Encoder(brotli::Encoder::default())
    } else {
        State::Decoder(Box::new(
            brotli::Decoder::new(
                vm.resource_limits()
                    .max_compression_state_bytes_per_stream
                    .unwrap_or(usize::MAX),
                vm.resource_limits()
                    .max_decompressed_bytes_per_stream
                    .unwrap_or(usize::MAX),
            )
            .map_err(error)?,
        ))
    };
    let key = object(vm, r)?;
    vm.compression_state
        .streams
        .try_reserve(1)
        .map_err(|e| Error::ResourceLimit(e.to_string()))?;
    put(
        vm,
        r,
        &[
            (INNER, endpoint),
            (STATE, Value::Null),
            (MODE, Value::I32(i32::from(compress))),
            (LEVEL, Value::I32(i32::from(level))),
            (OPEN, Value::I32(1)),
            (LEAVE, Value::I32(i32::from(leave_open))),
            (BUSY, Value::I32(0)),
            (FAILED, Value::I32(0)),
            (EOF, Value::I32(0)),
            (INPUT_SEEN, Value::I32(0)),
            (FAILED_OUTPUT, Value::Null),
            (KIND, Value::I32(1)),
        ],
    )?;
    vm.compression_state.streams.insert(key, state);
    Ok(())
}
fn take(vm: &mut Runtime, r: &Value) -> VmResult<(ObjectRef, State)> {
    let key = object(vm, r)?;
    let state = vm
        .compression_state
        .streams
        .remove(&key)
        .ok_or_else(|| invalid("Missing Brotli stream state"))?;
    Ok((key, state))
}
fn work_limit(vm: &Runtime, prior: u64) -> u64 {
    vm.config.max_steps.map_or(u64::MAX, |n| {
        prior.saturating_add(n.saturating_sub(vm.steps))
    })
}
fn refresh_limits(vm: &Runtime, decoder: &mut brotli::Decoder) -> VmResult<()> {
    decoder
        .set_limits(
            vm.resource_limits()
                .max_compression_state_bytes_per_stream
                .unwrap_or(usize::MAX),
            vm.resource_limits()
                .max_decompressed_bytes_per_stream
                .unwrap_or(usize::MAX),
            work_limit(vm, decoder.work()),
        )
        .map_err(error)
}
fn encoder_limit(vm: &Runtime) -> VmResult<()> {
    if vm
        .resource_limits()
        .max_compression_state_bytes_per_stream
        .unwrap_or(usize::MAX)
        < std::mem::size_of::<brotli::Encoder>()
    {
        return Err(error(brotli::Error::StateLimit));
    }
    Ok(())
}
fn write_output(vm: &mut Runtime, r: &Value, data: &[u8]) -> VmResult<()> {
    if data.is_empty() {
        return Ok(());
    }
    let array = bytes(vm, data)?;
    let _root = vm.heap.root(array.as_object()?)?;
    let mut span_ty = vm.builtin_type("System.ReadOnlySpan`1");
    span_ty.generic_args.push(TypeHandle::builtin(5));
    let span = vm.span_from_array(&span_ty, array, 0, None)?;
    stream_call(
        vm,
        get(vm, r, INNER)?,
        "Write",
        &[span_ty],
        TypeHandle::builtin(1),
        &[span],
    )?;
    Ok(())
}
fn feed(vm: &mut Runtime, r: &Value, d: &mut brotli::Decoder) -> VmResult<bool> {
    let capacity = brotli::CHUNK.min(
        vm.heap
            .resource_limits()
            .max_array_elements
            .unwrap_or(brotli::CHUNK),
    );
    if capacity == 0 {
        return Err(
            Error::ResourceLimit("Brotli input needs a positive byte buffer".into()).into(),
        );
    }
    let array = bytes(vm, &vec![0; capacity])?;
    let _root = vm.heap.root(array.as_object()?)?;
    let ty = array_type(vm)?;
    let count = stream_call(
        vm,
        get(vm, r, INNER)?,
        "Read",
        &[ty, TypeHandle::builtin(8), TypeHandle::builtin(8)],
        TypeHandle::builtin(8),
        &[array.clone(), Value::I32(0), Value::I32(capacity as i32)],
    )?
    .ok_or_else(|| invalid("Stream.Read returned void"))?
    .as_i32()?;
    if count > capacity as i32 {
        return Err(managed(
            "System.IO.InvalidDataException",
            "Stream.Read returned an invalid count.",
        )
        .into());
    }
    // CoreCLR treats every nonpositive endpoint count as EOF.
    if count <= 0 {
        return Ok(false);
    }
    let prior = d.work();
    refresh_limits(vm, d)?;
    let result = d.feed(&vm.io_bytes(&array)?[..count as usize]);
    charge(vm, d.work() - prior)?;
    result.map_err(error)?;
    put(vm, r, &[(INPUT_SEEN, Value::I32(1))])?;
    Ok(true)
}
pub(super) fn read(vm: &mut Runtime, r: &Value, max: usize) -> VmResult<Vec<u8>> {
    put(vm, r, &[(FAILED_OUTPUT, Value::Null)])?;
    ensure(vm, r, Some(0))?;
    enter(vm, r)?;
    let result = (|| {
        let (key, mut state) = take(vm, r)?;
        let result = (|| {
            let State::Decoder(d) = &mut state else {
                return Err(invalid("Brotli decoder required").into());
            };
            refresh_limits(vm, d)?;
            let max = max.min(brotli::CHUNK);
            vm.heap.check_array_allocation_for_type(
                &TypeHandle::builtin(5),
                max,
                1,
                &Value::I32(0),
            )?;
            if max == 0 {
                if d.done {
                    return Ok(Vec::new());
                }
                if !d.has_input() && !feed(vm, r, d)? {
                    let _ = strict(vm)?;
                }
                return Ok(Vec::new());
            }
            loop {
                let prior = d.work();
                refresh_limits(vm, d)?;
                let result = d.read(max);
                charge(vm, d.work() - prior)?;
                let chunk = match result {
                    Ok(chunk) => chunk,
                    Err(e) => {
                        if matches!(e, brotli::Error::Invalid(_)) && !d.failed_output().is_empty() {
                            let value = bytes(vm, d.failed_output())?;
                            put(vm, r, &[(FAILED_OUTPUT, value)])?;
                        }
                        return Err(error(e));
                    }
                };
                if !chunk.bytes.is_empty() || chunk.done || (max == 0 && !chunk.need_input) {
                    return Ok(chunk.bytes);
                }
                if !chunk.need_input && max != 0 {
                    return Err(invalid("Brotli decoder made no progress").into());
                }
                if !feed(vm, r, d)? {
                    if strict(vm)? && number(vm, r, INPUT_SEEN)? != 0 && max != 0 {
                        return Err(managed(
                            "System.IO.InvalidDataException",
                            "Truncated Brotli data.",
                        )
                        .into());
                    }
                    return Ok(Vec::new());
                }
            }
        })();
        if result.is_ok() {
            vm.compression_state.streams.insert(key, state);
        }
        result
    })();
    leave(vm, r, result)
}
pub(super) fn write(vm: &mut Runtime, r: &Value, input: &[u8]) -> VmResult<()> {
    ensure(vm, r, Some(1))?;
    enter(vm, r)?;
    let result = (|| {
        let (key, mut state) = take(vm, r)?;
        let result = (|| {
            let State::Encoder(e) = &mut state else {
                return Err(invalid("Brotli encoder required").into());
            };
            encoder_limit(vm)?;
            for data in input.chunks(brotli::CHUNK) {
                charge(vm, data.len() as u64 + 3)?;
                let encoded = e.write(data).map_err(error)?;
                write_output(vm, r, &encoded)?;
            }
            Ok(())
        })();
        if result.is_ok() {
            vm.compression_state.streams.insert(key, state);
        }
        result
    })();
    leave(vm, r, result)
}
pub(super) fn flush(vm: &mut Runtime, r: &Value) -> VmResult<()> {
    ensure(vm, r, None)?;
    if number(vm, r, MODE)? == 0 {
        return Ok(());
    }
    encoder_limit(vm)?;
    enter(vm, r)?;
    let result = stream_call(
        vm,
        get(vm, r, INNER)?,
        "Flush",
        &[],
        TypeHandle::builtin(1),
        &[],
    )
    .map(|_| ());
    if result.is_err() {
        let key = object(vm, r)?;
        vm.compression_state.streams.remove(&key);
    }
    leave(vm, r, result)
}
pub(super) fn dispose(vm: &mut Runtime, r: &Value, disposing: bool) -> VmResult<()> {
    if number(vm, r, OPEN)? == 0 {
        return Ok(());
    }
    enter(vm, r)?;
    let key = object(vm, r)?;
    let state = vm.compression_state.streams.remove(&key);
    let result = (|| {
        if disposing {
            if let Some(State::Encoder(mut encoder)) = state {
                if number(vm, r, FAILED)? == 0 {
                    encoder_limit(vm)?;
                    charge(vm, 1)?;
                    write_output(vm, r, &encoder.finish().map_err(error)?)?;
                }
            }
            // Like CoreCLR, a final Write exception skips endpoint Dispose;
            // codec state and this stream's references are released regardless.
            if number(vm, r, LEAVE)? == 0 {
                stream_call(
                    vm,
                    get(vm, r, INNER)?,
                    "Dispose",
                    &[],
                    TypeHandle::builtin(1),
                    &[],
                )?;
            }
        }
        Ok(())
    })();
    put(
        vm,
        r,
        &[
            (OPEN, Value::I32(0)),
            (BUSY, Value::I32(0)),
            (INNER, Value::Null),
            (STATE, Value::Null),
            (FAILED_OUTPUT, Value::Null),
        ],
    )?;
    result
}
