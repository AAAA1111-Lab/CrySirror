use super::*;

fn scalar_bytes(kind: i32, scalar: u32) -> Option<Vec<u16>> {
    let c = char::from_u32(scalar)?;
    let mut result = Vec::new();
    match kind {
        0 => result.extend(
            c.encode_utf8(&mut [0; 4])
                .as_bytes()
                .iter()
                .map(|x| u16::from(*x)),
        ),
        1 | 2 => {
            for unit in c.encode_utf16(&mut [0; 2]) {
                let bytes = if kind == 1 {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                };
                result.extend(bytes.into_iter().map(u16::from));
            }
        }
        4 | 5 => {
            let bytes = if kind == 4 {
                scalar.to_le_bytes()
            } else {
                scalar.to_be_bytes()
            };
            result.extend(bytes.into_iter().map(u16::from));
        }
        3 if scalar <= 127 => result.push(scalar as u16),
        6 if scalar <= 255 => result.push(scalar as u16),
        7 if scalar <= 65535 => result.push(super::single_byte::encode(scalar as u16)?),
        _ => return None,
    }
    Some(result)
}
fn pair(high: u16, low: u16) -> u32 {
    0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(low) - 0xdc00)
}
fn is_high(c: u16) -> bool {
    (0xd800..=0xdbff).contains(&c)
}
fn is_low(c: u16) -> bool {
    (0xdc00..=0xdfff).contains(&c)
}

enum Decoded {
    Valid(Vec<u16>, usize),
    Invalid(usize),
    Incomplete,
}
fn decode_one(kind: i32, bytes: &[u8], flush: bool) -> Decoded {
    let scalar = |c: u32, n| match char::from_u32(c) {
        Some(c) => Decoded::Valid(c.encode_utf16(&mut [0; 2]).to_vec(), n),
        None => Decoded::Invalid(n),
    };
    let incomplete = |n| {
        if flush {
            Decoded::Invalid(n)
        } else {
            Decoded::Incomplete
        }
    };
    match kind {
        0 => {
            let first = bytes[0];
            if first < 128 {
                return scalar(u32::from(first), 1);
            }
            let width = match first {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => return Decoded::Invalid(1),
            };
            for i in 1..width {
                if i >= bytes.len() {
                    return incomplete(i);
                }
                let b = bytes[i];
                if !(0x80..=0xbf).contains(&b)
                    || i == 1
                        && (first == 0xe0 && b < 0xa0
                            || first == 0xed && b > 0x9f
                            || first == 0xf0 && b < 0x90
                            || first == 0xf4 && b > 0x8f)
                {
                    return Decoded::Invalid(i);
                }
            }
            let mut value = u32::from(first & ((1 << (7 - width)) - 1));
            for b in &bytes[1..width] {
                value = (value << 6) | u32::from(b & 63);
            }
            scalar(value, width)
        }
        1 | 2 => {
            if bytes.len() < 2 {
                return incomplete(bytes.len());
            }
            let unit = |x: &[u8]| {
                if kind == 1 {
                    u16::from_le_bytes([x[0], x[1]])
                } else {
                    u16::from_be_bytes([x[0], x[1]])
                }
            };
            let first = unit(bytes);
            if is_low(first) {
                return Decoded::Invalid(2);
            }
            if is_high(first) {
                if bytes.len() < 4 {
                    return if flush {
                        Decoded::Invalid(2)
                    } else {
                        Decoded::Incomplete
                    };
                }
                let second = unit(&bytes[2..]);
                if is_low(second) {
                    return scalar(pair(first, second), 4);
                }
                return Decoded::Invalid(2);
            }
            scalar(u32::from(first), 2)
        }
        4 | 5 => {
            if bytes.len() < 4 {
                return incomplete(bytes.len());
            }
            scalar(
                if kind == 4 {
                    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
                } else {
                    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
                },
                4,
            )
        }
        3 if bytes[0] > 127 => Decoded::Invalid(1),
        7 => scalar(u32::from(super::single_byte::decode(bytes[0])), 1),
        _ => scalar(u32::from(bytes[0]), 1),
    }
}

impl Runtime {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn enc_encode(
        &mut self, state: ObjectRef, input: &[u16], capacity: usize,
        flush: bool, partial: bool, count_only: bool,
        dest: Option<ObjectRef>, offset: usize, live: Option<(ObjectRef, usize)>,
    ) -> VmResult<(usize, Vec<u16>, bool)> {
        self.enc_encode_buffers(state, input, capacity, flush, partial, count_only,
            dest.map(|o| EncodingBuffer::Array(o, 0)), offset,
            live.map(|(o, start)| EncodingBuffer::Array(o, start)))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn enc_decode(
        &mut self, state: ObjectRef, input: &[u16], capacity: usize,
        flush: bool, partial: bool, count_only: bool,
        dest: Option<ObjectRef>, offset: usize, live: Option<(ObjectRef, usize)>,
    ) -> VmResult<(usize, Vec<u16>, bool)> {
        self.enc_decode_buffers(state, input, capacity, flush, partial, count_only,
            dest.map(|o| EncodingBuffer::Array(o, 0)), offset,
            live.map(|(o, start)| EncodingBuffer::Array(o, start)))
    }
    fn enc_live_unit(
        &self,
        input: &[u16],
        live: Option<EncodingBuffer<'_>>,
        index: usize,
    ) -> Result<u16> {
        if let Some(EncodingBuffer::Span(span)) = live {
            let address = self.span_element_address(span, index as i32)?;
            return Ok(self.read_byref(&address)?.as_i32()? as u16);
        }
        if let Some(EncodingBuffer::Array(array, start)) = live {
            match self.heap.get(array)? {
                ObjectData::Array { elements, .. } => Ok(elements
                    .get(start + index)
                    .ok_or_else(|| range("live encoding input"))?
                    .as_i32()? as u16),
                _ => Err(argument("live encoding input must be an array")),
            }
        } else {
            Ok(input[index])
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn enc_encode_buffers(
        &mut self,
        state: ObjectRef,
        input: &[u16],
        capacity: usize,
        flush: bool,
        partial: bool,
        count_only: bool,
        dest: Option<EncodingBuffer<'_>>,
        offset: usize,
        live: Option<EncodingBuffer<'_>>,
    ) -> VmResult<(usize, Vec<u16>, bool)> {
        let _state_root = self.heap.root(state)?;
        let _input_root = live.map(|b| self.enc_buffer_root(b)).transpose()?;
        let _output_root = dest.map(|b| self.enc_buffer_root(b)).transpose()?;
        let kind = self.enc_int(state, KIND)?;
        let mut high = match self.enc_int(state, HIGH)? {
            0 => None,
            x => Some(x as u16),
        };
        // EncoderNLS consumes its leftover before encoding it. The specialized
        // UTF-16/UTF-32 implementations commit their leftover only on success,
        // so a throwing output overflow preserves that original high surrogate.
        if !count_only && !matches!(kind, 1 | 2 | 4 | 5 | 7) {
            self.enc_set(state, HIGH, Value::I32(0))?;
        }
        let fallback = self.enc_field(state, FALLBACK)?.as_object()?;
        let fallback_type = self.object_type_data(self.heap.get(fallback)?);
        let fallback_name = self.base_type_name(&fallback_type)?;
        let replacement = if fallback_type.is_builtin()
            && fallback_name == "System.Text.EncoderReplacementFallback"
        {
            let text = self.string_value(&self.enc_field(fallback, TEXT)?)?;
            (text.len() == 1).then(|| text[0])
        } else {
            None
        };
        let ascii_replacement = if kind == 3 {
            replacement.filter(|c| *c < 128)
        } else {
            None
        };
        let latin_count_fast = count_only
            && kind == 6
            && (fallback_type.is_builtin()
                && fallback_name == "System.Text.EncoderLatin1BestFitFallback"
                || replacement.is_some_and(|c| c <= 255));
        let mut used = 0;
        let mut output = Vec::new();
        let mut falling = false;
        if let Value::Object(b) = self.enc_field(state, BUFFER)? {
            let _root = self.heap.root(b)?;
            falling = self.enc_remaining(b, true)? > 0;
            if falling && count_only {
                return Err(argument("nonempty encoder fallback buffer during count").into());
            }
        }
        loop {
            self.enc_tick()?;
            if falling {
                let b = self.enc_buffer(state, true)?;
                let _buffer_root = self.heap.root(b)?;
                let first = self.enc_next(b, true)?;
                if first == 0 {
                    falling = false;
                    continue;
                }
                let (scalar, rewind) = if is_high(first) {
                    let second = self.enc_next(b, true)?;
                    if !is_low(second) {
                        return Err(
                            argument("recursive encoder fallback produced invalid UTF-16").into(),
                        );
                    }
                    (pair(first, second), 2)
                } else {
                    (u32::from(first), 1)
                };
                let bytes = scalar_bytes(kind, scalar)
                    .ok_or_else(|| argument("recursive encoder fallback is unencodable"))?;
                if bytes.len() > capacity - output.len() {
                    for _ in 0..rewind {
                        self.enc_back(b, true)?;
                    }
                    if !partial || output.is_empty() {
                        self.enc_void(b, EB, "Reset")?;
                        return Err(argument("conversion output too small").into());
                    }
                    break;
                }
                self.enc_buffer_write(dest, offset + output.len(), &bytes)?;
                output.extend(bytes);
                continue;
            }
            if used == input.len() && high.is_none() {
                break;
            }
            let previous = high.is_some();
            let first = if let Some(h) = high {
                h
            } else {
                self.enc_live_unit(input, live, used)?
            };
            if !previous
                && (ascii_replacement.is_some() && output.len() < capacity || latin_count_fast)
            {
                let byte = if let Some(replacement) = ascii_replacement {
                    if first < 128 {
                        first
                    } else {
                        replacement
                    }
                } else {
                    // Only its length is observable in a count pass.
                    0
                };
                if output.len() == capacity {
                    if !partial || output.is_empty() {
                        return Err(argument("conversion output too small").into());
                    }
                    break;
                }
                self.enc_buffer_write(dest, offset + output.len(), &[byte])?;
                output.push(byte);
                used += 1;
                continue;
            }
            let next = used + usize::from(!previous);
            let (units, consumed, scalar) = if is_high(first) {
                if next == input.len() && !flush {
                    high = Some(first);
                    used += usize::from(!previous);
                    break;
                }
                if next < input.len() && is_low(self.enc_live_unit(input, live, next)?) {
                    let second = self.enc_live_unit(input, live, next)?;
                    (
                        vec![first, second],
                        usize::from(!previous) + 1,
                        Some(pair(first, second)),
                    )
                } else {
                    (vec![first], usize::from(!previous), None)
                }
            } else if is_low(first) {
                (vec![first], 1, None)
            } else {
                (vec![first], 1, Some(u32::from(first)))
            };
            if let Some(bytes) = scalar.and_then(|v| scalar_bytes(kind, v)) {
                if bytes.len() > capacity - output.len() {
                    if !partial || output.is_empty() {
                        return Err(argument("conversion output too small").into());
                    }
                    break;
                }
                self.enc_buffer_write(dest, offset + output.len(), &bytes)?;
                output.extend(bytes);
                high = None;
                used += consumed;
            } else {
                let index = if previous { -1 } else { used as i32 };
                falling = self.enc_fallback_units(state, &units, index)?;
                if kind == 7 && falling && !count_only {
                    let buffer = self.enc_buffer(state, true)?;
                    if self.enc_remaining(buffer, true)? > capacity - output.len() {
                        // SBCSCodePageEncoding requires space for the whole
                        // fallback sequence, then rewinds only the last input
                        // code unit on Convert overflow (including a pair).
                        self.enc_void(buffer, EB, "Reset")?;
                        let consumed_before_overflow = used + consumed.saturating_sub(1);
                        if previous || !partial || consumed_before_overflow == 0 {
                            return Err(argument("conversion output too small").into());
                        }
                        used = consumed_before_overflow;
                        high = None;
                        break;
                    }
                }
                high = None;
                used += consumed;
            }
        }
        if !count_only {
            self.enc_set(state, HIGH, Value::I32(high.map_or(0, i32::from)))?;
        }
        let remaining = if let Value::Object(b) = self.enc_field(state, BUFFER)? {
            self.enc_remaining(b, true)?
        } else {
            0
        };
        let completed = used == input.len() && (!flush || high.is_none()) && remaining == 0;
        Ok((used, output, completed))
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn enc_decode_buffers(
        &mut self,
        state: ObjectRef,
        input: &[u16],
        capacity: usize,
        flush: bool,
        partial: bool,
        count_only: bool,
        dest: Option<EncodingBuffer<'_>>,
        offset: usize,
        live: Option<EncodingBuffer<'_>>,
    ) -> VmResult<(usize, Vec<u16>, bool)> {
        let _state_root = self.heap.root(state)?;
        let _input_root = live.map(|b| self.enc_buffer_root(b)).transpose()?;
        let _output_root = dest.map(|b| self.enc_buffer_root(b)).transpose()?;
        let kind = self.enc_int(state, KIND)?;
        let pending = self.enc_field(state, PENDING)?;
        let old = if matches!(pending, Value::Null) {
            Vec::new()
        } else {
            self.enc_units(&pending, 5)?
        };
        let mut bytes: Vec<u8> = old.iter().chain(input).map(|x| *x as u8).collect();
        // SBCSCodePageEncoding validates its one-char-per-byte destination
        // before copying even for stateful GetChars. Convert still consumes
        // a prefix. Latin1 differs: only its stateless Encoding GetChars is
        // preflighted; DecoderNLS.GetChars can leave a written prefix.
        if kind == 7 && !partial && !count_only && bytes.len() > capacity {
            return Err(argument("conversion output too small").into());
        }
        let old_len = old.len();
        let mut used = 0;
        let mut output = Vec::new();
        let mut saved = Vec::new();
        while used < bytes.len() {
            self.enc_tick()?;
            // Managed fallback callbacks may modify input that has not yet
            // been consumed. Read only the next scalar from the live array.
            for index in used.max(old_len)..(used + 4).min(bytes.len()) {
                bytes[index] = self.enc_live_unit(input, live, index - old_len)? as u8;
            }
            let (units, n, fallback) = match decode_one(kind, &bytes[used..], flush) {
                Decoded::Valid(units, n) => (units, n, false),
                Decoded::Invalid(n) => {
                    let mut index = used as i32 - old_len as i32;
                    if matches!(kind, 1 | 2) && n == 2 {
                        let first = if kind == 1 {
                            u16::from_le_bytes([bytes[used], bytes[used + 1]])
                        } else {
                            u16::from_be_bytes([bytes[used], bytes[used + 1]])
                        };
                        if is_high(first) {
                            // UnicodeEncoding first reads the following code
                            // unit (or a trailing byte), then falls back the
                            // saved high surrogate using that cursor.
                            index += (bytes.len() - used).min(4) as i32 - 2;
                        }
                    }
                    let units = self.enc_fallback_bytes(state, &bytes[used..used + n], index)?;
                    (units, n, true)
                }
                Decoded::Incomplete => {
                    saved.extend(bytes[used..].iter().map(|b| u16::from(*b)));
                    used = bytes.len();
                    break;
                }
            };
            if units.len() > capacity - output.len() {
                // Decoder fallback writes a prefix, then rolls back its buffer
                // and input position; unlike Encoder it cannot defer this output.
                if fallback {
                    let available = capacity - output.len();
                    self.enc_buffer_write(dest, offset + output.len(), &units[..available])?;
                    let b = self.enc_buffer(state, false)?;
                    self.enc_void(b, DB, "Reset")?;
                }
                if !partial || output.is_empty() {
                    return Err(argument("conversion output too small").into());
                }
                if matches!(kind, 1 | 2) {
                    // UnicodeEncoding reads and retains a high surrogate
                    // before checking space for its low surrogate. An odd
                    // trailing byte is likewise consumed into decoder state.
                    // On Convert overflow these bytes count as consumed even
                    // though their character has not yet been emitted.
                    let available = bytes.len() - used;
                    let high = available >= 2
                        && is_high(if kind == 1 {
                            u16::from_le_bytes([bytes[used], bytes[used + 1]])
                        } else {
                            u16::from_be_bytes([bytes[used], bytes[used + 1]])
                        });
                    let retain = if high {
                        if available == 3 {
                            3
                        } else {
                            2
                        }
                    } else if available == 1 {
                        1
                    } else {
                        0
                    };
                    saved.extend(bytes[used..used + retain].iter().map(|b| u16::from(*b)));
                    used += retain;
                }
                if used < old_len {
                    saved.extend(bytes[used..old_len].iter().map(|b| u16::from(*b)));
                }
                break;
            }
            self.enc_buffer_write(dest, offset + output.len(), &units)?;
            output.extend(units);
            used += n;
        }
        if !count_only {
            let value = if saved.is_empty() {
                Value::Null
            } else {
                Value::Object(self.enc_array(5, &saved)?)
            };
            self.enc_set(state, PENDING, value)?;
        }
        let completed = used == bytes.len() && (!flush || saved.is_empty());
        bytes.clear();
        Ok((used.saturating_sub(old_len), output, completed))
    }
}
