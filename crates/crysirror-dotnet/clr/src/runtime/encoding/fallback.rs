use super::*;

impl Runtime {
    pub(super) fn enc_standard_fallback(
        &mut self,
        encoder: bool,
        strict: bool,
    ) -> Result<ObjectRef> {
        let ty = self.builtin_type(if encoder { EF } else { DF });
        let key = FieldHandle::new(usize::MAX, CACHE + u32::from(strict), ty);
        if let Some(Value::Object(o)) = self.statics.get(&key) {
            return Ok(*o);
        }
        let o = self.enc_new_fallback(encoder, strict, &[b'?' as u16])?;
        self.statics.insert(key, Value::Object(o));
        Ok(o)
    }
    pub(super) fn enc_new_fallback(
        &mut self,
        encoder: bool,
        strict: bool,
        replacement: &[u16],
    ) -> Result<ObjectRef> {
        let name = match (encoder, strict) {
            (true, true) => "System.Text.EncoderExceptionFallback",
            (false, true) => "System.Text.DecoderExceptionFallback",
            (true, false) => "System.Text.EncoderReplacementFallback",
            (false, false) => "System.Text.DecoderReplacementFallback",
        };
        let ty = self.builtin_type(name);
        let o = self.new_object(&ty)?;
        if !strict {
            let s = self.string_utf16(replacement.to_vec())?;
            self.enc_set(o, TEXT, Value::Object(s))?;
        }
        Ok(o)
    }
    pub(super) fn enc_buffer(&mut self, state: ObjectRef, encoder: bool) -> VmResult<ObjectRef> {
        self.enc_buffer_fields(state, encoder, FALLBACK, BUFFER)
    }
    pub(super) fn enc_buffer_fields(
        &mut self,
        state: ObjectRef,
        encoder: bool,
        fallback_field: u32,
        buffer_field: u32,
    ) -> VmResult<ObjectRef> {
        if let Value::Object(b) = self.enc_field(state, buffer_field)? {
            return Ok(b);
        }
        let fallback = match self.enc_field(state, fallback_field)? {
            Value::Null => self.enc_standard_fallback(encoder, false)?,
            value => value.as_object()?,
        };
        let ty = self.builtin_type(if encoder { EB } else { DB });
        let result = self.enc_virtual(
            fallback,
            if encoder { EF } else { DF },
            "CreateFallbackBuffer",
            vec![],
            TypeSig::Class(ty.token),
            &[],
        )?;
        if matches!(result, Value::Null) {
            return Err(managed(
                "System.NullReferenceException",
                "fallback returned a null buffer",
            )
            .into());
        }
        let actual = self.value_type(&result)?;
        if !self.type_assignable(&actual, &ty)? {
            return Err(argument("wrong fallback buffer type").into());
        }
        let b = result.as_object()?;
        self.enc_set(state, buffer_field, result)?;
        Ok(b)
    }
    pub(super) fn enc_remaining(&mut self, b: ObjectRef, encoder: bool) -> VmResult<usize> {
        let n = self
            .enc_virtual(
                b,
                if encoder { EB } else { DB },
                "get_Remaining",
                vec![],
                TypeSig::I4,
                &[],
            )?
            .as_i32()?;
        usize::try_from(n).map_err(|_| argument("negative fallback remaining count").into())
    }
    pub(super) fn enc_next(&mut self, b: ObjectRef, encoder: bool) -> VmResult<u16> {
        Ok(self
            .enc_virtual(
                b,
                if encoder { EB } else { DB },
                "GetNextChar",
                vec![],
                TypeSig::Char,
                &[],
            )?
            .as_i32()? as u16)
    }
    pub(super) fn enc_back(&mut self, b: ObjectRef, encoder: bool) -> VmResult<()> {
        self.enc_virtual(
            b,
            if encoder { EB } else { DB },
            "MovePrevious",
            vec![],
            TypeSig::Bool,
            &[],
        )?;
        Ok(())
    }
    pub(super) fn enc_fallback_units(
        &mut self,
        state: ObjectRef,
        units: &[u16],
        index: i32,
    ) -> VmResult<bool> {
        let buffer = self.enc_buffer(state, true)?;
        let mut values: Vec<Value> = units.iter().map(|v| Value::I32(i32::from(*v))).collect();
        values.push(Value::I32(index));
        let mut params = vec![TypeSig::Char; units.len()];
        params.push(TypeSig::I4);
        Ok(self
            .enc_virtual(buffer, EB, "Fallback", params, TypeSig::Bool, &values)?
            .as_i32()?
            != 0)
    }
    pub(super) fn enc_fallback_bytes(
        &mut self,
        state: ObjectRef,
        bytes: &[u8],
        index: i32,
    ) -> VmResult<Vec<u16>> {
        let buffer = self.enc_buffer(state, false)?;
        let bytes = self.enc_array(5, &bytes.iter().map(|x| u16::from(*x)).collect::<Vec<_>>())?;
        let root = self.heap.root(bytes)?;
        let result = (|| {
            if self
                .enc_virtual(
                    buffer,
                    DB,
                    "Fallback",
                    vec![TypeSig::SzArray(Box::new(TypeSig::U1)), TypeSig::I4],
                    TypeSig::Bool,
                    &[Value::Object(bytes), Value::I32(index)],
                )?
                .as_i32()?
                == 0
            {
                return Ok(Vec::new());
            }
            let mut output = Vec::new();
            loop {
                let ch = self.enc_next(buffer, false)?;
                if ch == 0 {
                    break;
                }
                output.push(ch);
            }
            if char::decode_utf16(output.iter().copied()).any(|c| c.is_err()) {
                return Err(argument("fallback returned invalid UTF-16").into());
            }
            Ok(output)
        })();
        drop(root);
        result
    }
    pub(super) fn encoding_fallback_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        name: &str,
    ) -> VmResult<Option<Value>> {
        let encoder = name.contains("Encoder");
        let buffer = name.ends_with("Buffer");
        let base = if encoder { EF } else { DF };
        let base_buffer = if encoder { EB } else { DB };
        let strict = name.contains("Exception");
        let best_fit = name.contains("BestFit");
        if !e.signature.has_this {
            if matches!(name, EF | DF)
                && matches!(
                    e.name.as_str(),
                    "get_ReplacementFallback" | "get_ExceptionFallback"
                )
                && self.enc_signature(e, false, &[], N(base))
            {
                let strict = e.name == "get_ExceptionFallback";
                let o = self.enc_standard_fallback(encoder, strict)?;
                return Ok(Some(Value::Object(o)));
            }
            return Err(unsupported(e));
        }
        let o = args[0].as_object()?;
        if e.name == ".ctor" {
            if self.enc_signature(e, true, &[], P(1)) {
                if name.contains("ReplacementFallback") && !buffer {
                    let text = self.string("?")?;
                    self.enc_set(o, TEXT, Value::Object(text))?;
                }
                self.enc_set(o, CURSOR, Value::I32(-1))?;
                self.enc_set(o, REPEAT, Value::I32(-1))?;
                return Ok(None);
            }
            if name.contains("ReplacementFallback")
                && !buffer
                && self.enc_signature(e, true, &[P(14)], P(1))
            {
                if matches!(args[1], Value::Null) {
                    return Err(null("replacement").into());
                }
                let text = self.string_value(&args[1])?;
                if char::decode_utf16(text.iter().copied()).any(|c| c.is_err()) {
                    return Err(argument("invalid replacement UTF-16").into());
                }
                self.enc_set(o, TEXT, args[1].clone())?;
                return Ok(None);
            }
            return Err(unsupported(e));
        }
        if !buffer {
            if e.name == "get_DefaultString"
                && name.contains("ReplacementFallback")
                && self.enc_signature(e, true, &[], P(14))
            {
                return Ok(Some(self.enc_field(o, TEXT)?));
            }
            if e.name == "get_MaxCharCount" && self.enc_signature(e, true, &[], P(8)) {
                if matches!(name, EF | DF) {
                    return Err(unsupported(e));
                }
                let length = if strict {
                    0
                } else if best_fit {
                    1
                } else {
                    self.string_value(&self.enc_field(o, TEXT)?)?.len()
                };
                return Ok(Some(Value::I32(length as i32)));
            }
            if e.name == "CreateFallbackBuffer" && self.enc_signature(e, true, &[], N(base_buffer))
            {
                if matches!(name, EF | DF) {
                    return Err(unsupported(e));
                }
                let ty = self.builtin_type(if best_fit {
                    if name.contains("Latin1") {
                        "System.Text.EncoderLatin1BestFitFallbackBuffer"
                    } else {
                        "System.Text.InternalEncoderBestFitFallbackBuffer"
                    }
                } else {
                    match (encoder, strict) {
                        (true, true) => "System.Text.EncoderExceptionFallbackBuffer",
                        (false, true) => "System.Text.DecoderExceptionFallbackBuffer",
                        (true, false) => "System.Text.EncoderReplacementFallbackBuffer",
                        (false, false) => "System.Text.DecoderReplacementFallbackBuffer",
                    }
                });
                let b = self.new_object(&ty)?;
                self.enc_set(b, TEXT, self.enc_field(o, TEXT)?)?;
                self.enc_set(b, CURSOR, Value::I32(-1))?;
                self.enc_set(b, REPEAT, Value::I32(-1))?;
                self.enc_set(b, KIND, self.enc_field(o, KIND)?)?;
                return Ok(Some(Value::Object(b)));
            }
        } else {
            if e.name == "Reset" && self.enc_signature(e, true, &[], P(1)) {
                let actual = self.value_type(&args[0])?;
                if !actual.is_builtin() {
                    while self.enc_next(o, encoder)? != 0 {}
                } else if best_fit {
                    // Best-fit buffers retain their last sequence size while
                    // setting the remaining count to -1.
                    self.enc_set(o, CURSOR, Value::I32(self.enc_int(o, REPEAT)?))?;
                } else {
                    let reset = if name == "System.Text.EncoderReplacementFallbackBuffer" {
                        0
                    } else {
                        -1
                    };
                    self.enc_set(o, CURSOR, Value::I32(reset))?;
                    self.enc_set(o, REPEAT, Value::I32(reset))?;
                }
                return Ok(None);
            }
            if e.name == "get_Remaining" && self.enc_signature(e, true, &[], P(8)) {
                let left = if strict {
                    0
                } else {
                    (self.enc_int(o, REPEAT)? - self.enc_int(o, CURSOR)? - 1).max(0)
                };
                return Ok(Some(Value::I32(left)));
            }
            if e.name == "GetNextChar" && self.enc_signature(e, true, &[], P(3)) {
                if strict {
                    return Ok(Some(Value::I32(0)));
                }
                let cursor = self.enc_int(o, CURSOR)?.saturating_add(1);
                self.enc_set(o, CURSOR, Value::I32(cursor))?;
                let total = self.enc_int(o, REPEAT)?;
                if best_fit {
                    return Ok(Some(Value::I32(if cursor >= 0 && cursor < total {
                        self.enc_int(o, BEST_FIT)?
                    } else {
                        0
                    })));
                }
                let text = self.string_value(&self.enc_field(o, TEXT)?)?;
                let ch = if cursor >= 0 && cursor < total && !text.is_empty() {
                    text[cursor as usize % text.len()]
                } else {
                    0
                };
                return Ok(Some(Value::I32(i32::from(ch))));
            }
            if e.name == "MovePrevious" && self.enc_signature(e, true, &[], P(2)) {
                let cursor = self.enc_int(o, CURSOR)?;
                if best_fit {
                    let size = self.enc_int(o, REPEAT)?;
                    let mut count = size - cursor - 1;
                    if count >= 0 {
                        self.enc_set(o, CURSOR, Value::I32(cursor - 1))?;
                        count += 1;
                    }
                    return Ok(Some(Value::I32(i32::from(count >= 0 && count <= size))));
                }
                let moved = !strict && cursor >= 0 && cursor <= self.enc_int(o, REPEAT)?;
                if moved {
                    self.enc_set(o, CURSOR, Value::I32(cursor - 1))?;
                }
                return Ok(Some(Value::I32(i32::from(moved))));
            }
            let valid = e.name == "Fallback"
                && if encoder {
                    self.enc_signature(e, true, &[P(3), P(8)], P(2))
                        || self.enc_signature(e, true, &[P(3), P(3), P(8)], P(2))
                } else {
                    self.enc_signature(e, true, &[A(5), P(8)], P(2))
                };
            if valid {
                if !encoder && matches!(args[1], Value::Null) {
                    return Err(null("bytesUnknown").into());
                }
                if encoder
                    && args.len() == 4
                    && (!(0xd800..=0xdbff).contains(&args[1].as_i32()?)
                        || !(0xdc00..=0xdfff).contains(&args[2].as_i32()?))
                {
                    return Err(range("surrogate pair").into());
                }
                if strict {
                    return Err(managed(
                        if encoder {
                            "System.Text.EncoderFallbackException"
                        } else {
                            "System.Text.DecoderFallbackException"
                        },
                        "invalid text sequence",
                    )
                    .into());
                }
                if !best_fit && self.enc_int(o, REPEAT)? - self.enc_int(o, CURSOR)? - 1 > 0 {
                    return Err(argument("recursive fallback").into());
                }
                let count = if best_fit {
                    let c = if args.len() == 4 {
                        63
                    } else {
                        single_byte::best_fit(self.enc_int(o, KIND)?, args[1].as_i32()? as u16)
                    };
                    self.enc_set(o, BEST_FIT, Value::I32(i32::from(c)))?;
                    if args.len() == 4 {
                        2
                    } else {
                        1
                    }
                } else {
                    self.string_value(&self.enc_field(o, TEXT)?)?.len()
                        * if encoder && args.len() == 4 { 2 } else { 1 }
                };
                self.enc_set(o, REPEAT, Value::I32(count as i32))?;
                self.enc_set(o, CURSOR, Value::I32(-1))?;
                return Ok(Some(Value::I32(i32::from(count > 0))));
            }
        }
        Err(unsupported(e))
    }
}
