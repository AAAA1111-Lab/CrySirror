use super::*;

fn codepage(kind: i32) -> i32 {
    match kind {
        0 => 65001,
        1 => 1200,
        2 => 1201,
        3 => 20127,
        4 => 12000,
        5 => 12001,
        6 => 28591,
        _ => 1252,
    }
}
fn type_name(kind: i32) -> &'static str {
    match kind {
        0 => "System.Text.UTF8Encoding",
        1 | 2 => "System.Text.UnicodeEncoding",
        3 => "System.Text.ASCIIEncoding",
        4 | 5 => "System.Text.UTF32Encoding",
        6 => "System.Text.Latin1Encoding",
        _ => "System.Text.SBCSCodePageEncoding",
    }
}
pub(super) fn prefix(kind: i32) -> &'static [u16] {
    match kind {
        0 => &[239, 187, 191],
        1 => &[255, 254],
        2 => &[254, 255],
        4 => &[255, 254, 0, 0],
        5 => &[0, 0, 254, 255],
        _ => &[],
    }
}
fn cp_kind(cp: i32) -> Option<i32> {
    match cp {
        0 | 65001 => Some(0),
        1200 => Some(1),
        1201 => Some(2),
        20127 => Some(3),
        12000 => Some(4),
        12001 => Some(5),
        28591 => Some(6),
        _ => None,
    }
}
impl Runtime {
    pub(super) fn enc_ensure_descriptor(&mut self, o: ObjectRef) -> Result<()> {
        if matches!(self.enc_field(o, ENCODE_FALLBACK)?, Value::Null)
            && !matches!(self.enc_field(o, KIND)?, Value::Null)
        {
            let read_only = match self.enc_field(o, READ_ONLY)? {
                Value::Null => true,
                value => value.as_i32()? != 0,
            };
            self.enc_initialize(
                o,
                self.enc_int(o, KIND)?,
                self.enc_int(o, BOM)? != 0,
                self.enc_int(o, STRICT)? != 0,
                read_only,
            )?;
        }
        Ok(())
    }
    fn enc_initialize(
        &mut self,
        o: ObjectRef,
        kind: i32,
        bom: bool,
        strict: bool,
        read_only: bool,
    ) -> Result<()> {
        self.enc_set(o, KIND, Value::I32(kind))?;
        self.enc_set(o, BOM, Value::I32(i32::from(bom)))?;
        self.enc_set(o, STRICT, Value::I32(i32::from(strict)))?;
        self.enc_set(o, READ_ONLY, Value::I32(i32::from(read_only)))?;
        let replacement = if matches!(kind, 3 | 6 | 7) {
            b'?' as u16
        } else {
            0xfffd
        };
        let encoder = if matches!(kind, 6 | 7) && !strict {
            let ty = self.builtin_type(if kind == 6 {
                "System.Text.EncoderLatin1BestFitFallback"
            } else {
                "System.Text.InternalEncoderBestFitFallback"
            });
            let fallback = self.new_object(&ty)?;
            self.enc_set(fallback, KIND, Value::I32(kind))?;
            fallback
        } else if strict || replacement == 63 {
            self.enc_standard_fallback(true, strict)?
        } else {
            self.enc_new_fallback(true, strict, &[replacement])?
        };
        self.enc_set(o, ENCODE_FALLBACK, Value::Object(encoder))?;
        let decoder = if strict || replacement == 63 {
            self.enc_standard_fallback(false, strict)?
        } else {
            self.enc_new_fallback(false, strict, &[replacement])?
        };
        self.enc_set(o, DECODE_FALLBACK, Value::Object(decoder))?;
        Ok(())
    }
    pub(super) fn enc_new(&mut self, kind: i32, bom: bool) -> Result<ObjectRef> {
        let ty = self.builtin_type(type_name(kind));
        let o = self.new_object(&ty)?;
        self.enc_initialize(o, kind, bom, false, true)?;
        Ok(o)
    }
    fn enc_cached(&mut self, kind: i32, bom: bool) -> Result<ObjectRef> {
        let ty = self.builtin_type(ENC);
        let key = FieldHandle::new(usize::MAX, CACHE + kind as u32 * 2 + u32::from(bom), ty);
        if let Some(Value::Object(o)) = self.statics.get(&key) {
            return Ok(*o);
        }
        let o = self.enc_new(kind, bom)?;
        self.statics.insert(key, Value::Object(o));
        Ok(o)
    }
    fn enc_clone(&mut self, o: ObjectRef) -> Result<ObjectRef> {
        let data = self.heap.get(o)?.clone();
        let clone = self.heap.allocate(data)?;
        self.enc_set(clone, READ_ONLY, Value::I32(0))?;
        Ok(clone)
    }
    fn enc_check_fallback(&mut self, v: &Value, encoder: bool) -> Result<()> {
        if matches!(v, Value::Null) {
            return Err(null("fallback"));
        }
        let actual = self.value_type(v)?;
        let expected = self.builtin_type(if encoder { EF } else { DF });
        if !self.type_assignable(&actual, &expected)? {
            return Err(argument("wrong fallback type"));
        }
        Ok(())
    }
    pub(super) fn encoding_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        owner: &str,
    ) -> VmResult<Option<Value>> {
        if !e.signature.has_this {
            let selected = match e.name.as_str() {
                "get_UTF8" => Some((0, true)),
                "get_Default" => Some((0, false)),
                "get_Unicode" => Some((1, true)),
                "get_BigEndianUnicode" => Some((2, true)),
                "get_ASCII" => Some((3, false)),
                "get_UTF32" => Some((4, true)),
                "get_Latin1" => Some((6, false)),
                _ => None,
            };
            if let Some((kind, bom)) = selected {
                if !self.enc_signature(e, false, &[], N(ENC)) {
                    return Err(unsupported(e));
                }
                return Ok(Some(Value::Object(self.enc_cached(kind, bom)?)));
            }
            if e.name == "GetEncoding" {
                let extended = args.len() == 3;
                let by_number = self.enc_signature(
                    e,
                    false,
                    if extended {
                        &[P(8), N(EF), N(DF)]
                    } else {
                        &[P(8)]
                    },
                    N(ENC),
                );
                let by_name = self.enc_signature(
                    e,
                    false,
                    if extended {
                        &[P(14), N(EF), N(DF)]
                    } else {
                        &[P(14)]
                    },
                    N(ENC),
                );
                if !by_number && !by_name {
                    return Err(unsupported(e));
                }
                let cp = if by_number {
                    args[0].as_i32()?
                } else {
                    if matches!(args[0], Value::Null) {
                        return Err(null("name").into());
                    }
                    let text = String::from_utf16_lossy(&self.string_value(&args[0])?)
                        .to_ascii_lowercase();
                    match text.as_str() {
                        "utf-8" | "unicode-1-1-utf-8" => 65001,
                        "utf-16" | "unicode" => 1200,
                        "utf-16be" | "unicodefffe" => 1201,
                        "utf-32" => 12000,
                        "utf-32be" => 12001,
                        "us-ascii" | "ascii" => 20127,
                        "iso-8859-1" | "latin1" => 28591,
                        "windows-1252" => 1252,
                        _ => return Err(argument("unknown encoding name").into()),
                    }
                };
                if !(0..=65535).contains(&cp) {
                    return Err(range("codepage").into());
                }
                let registered = self.enc_provider_registered();
                let kind = if cp == 1252 && registered {
                    7
                } else if registered && cp_kind(cp).is_none() {
                    return Err(Error::Unsupported(format!(
                        "registered codepage mapping {cp}; selected additional mapping is Windows-1252"
                    )).into());
                } else {
                    cp_kind(cp).ok_or_else(|| {
                        managed(
                            "System.NotSupportedException",
                            "code page requires a supported registered provider",
                        )
                    })?
                };
                let original = self.enc_cached(kind, !matches!(kind, 3 | 6 | 7) && cp != 0)?;
                let result = if extended {
                    self.enc_check_fallback(&args[1], true)?;
                    self.enc_check_fallback(&args[2], false)?;
                    let copy = self.enc_clone(original)?;
                    self.enc_set(copy, ENCODE_FALLBACK, args[1].clone())?;
                    self.enc_set(copy, DECODE_FALLBACK, args[2].clone())?;
                    copy
                } else {
                    original
                };
                return Ok(Some(Value::Object(result)));
            }
            if e.name == "RegisterProvider"
                && self.enc_signature(e, false, &[N("System.Text.EncodingProvider")], P(1))
            {
                if matches!(args[0], Value::Null) {
                    return Err(null("provider").into());
                }
                let actual = self.value_type(&args[0])?;
                if !actual.is_builtin()
                    || self.base_type_name(&actual)? != "System.Text.CodePagesEncodingProvider"
                {
                    return Err(Error::Unsupported(
                        "guest EncodingProvider implementations".into(),
                    )
                    .into());
                }
                let ty = self.builtin_type(ENC);
                self.statics
                    .insert(FieldHandle::new(usize::MAX, PROVIDER, ty), args[0].clone());
                return Ok(None);
            }
            if e.name == "Convert"
                && (self.enc_signature(e, false, &[N(ENC), N(ENC), A(5)], A(5))
                    || self.enc_signature(e, false, &[N(ENC), N(ENC), A(5), P(8), P(8)], A(5)))
            {
                if matches!(args[0], Value::Null) || matches!(args[1], Value::Null) {
                    return Err(null("encoding").into());
                }
                let bytes = if args.len() == 5 {
                    self.enc_slice(&args[2], &args[3], &args[4], 5)?
                } else {
                    self.enc_units(&args[2], 5)?
                };
                let chars = self.enc_allocating_conversion(
                    args[0].as_object()?,
                    &bytes,
                    false,
                    Some((
                        args[2].as_object()?,
                        if args.len() == 5 {
                            args[3].as_i32()? as usize
                        } else {
                            0
                        },
                    )),
                )?;
                let bytes =
                    self.enc_allocating_conversion(args[1].as_object()?, &chars, true, None)?;
                return Ok(Some(Value::Object(self.enc_array(5, &bytes)?)));
            }
            return Err(unsupported(e));
        }
        let o = args[0].as_object()?;
        if e.name == ".ctor" {
            let (kind, bom, strict) = match owner {
                "System.Text.UTF8Encoding" if self.enc_signature(e, true, &[], P(1)) => {
                    (0, false, false)
                }
                "System.Text.UTF8Encoding" if self.enc_signature(e, true, &[P(2)], P(1)) => {
                    (0, args[1].as_i32()? != 0, false)
                }
                "System.Text.UTF8Encoding" if self.enc_signature(e, true, &[P(2), P(2)], P(1)) => {
                    (0, args[1].as_i32()? != 0, args[2].as_i32()? != 0)
                }
                "System.Text.UnicodeEncoding" | "System.Text.UTF32Encoding"
                    if self.enc_signature(e, true, &[], P(1)) =>
                {
                    (if owner.contains("UTF32") { 4 } else { 1 }, true, false)
                }
                "System.Text.UnicodeEncoding" | "System.Text.UTF32Encoding"
                    if self.enc_signature(e, true, &[P(2), P(2)], P(1))
                        || self.enc_signature(e, true, &[P(2), P(2), P(2)], P(1)) =>
                {
                    (
                        if owner.contains("UTF32") { 4 } else { 1 }
                            + i32::from(args[1].as_i32()? != 0),
                        args[2].as_i32()? != 0,
                        args.get(3).map(Value::as_i32).transpose()?.unwrap_or(0) != 0,
                    )
                }
                "System.Text.ASCIIEncoding" if self.enc_signature(e, true, &[], P(1)) => {
                    (3, false, false)
                }
                ENC if self.enc_signature(e, true, &[], P(1)) => return Ok(None),
                _ => return Err(unsupported(e)),
            };
            self.enc_initialize(o, kind, bom, strict, true)?;
            return Ok(None);
        }
        if matches!(self.enc_field(o, KIND)?, Value::Null) {
            return Err(Error::Unsupported(
                "guest Encoding base implementation without a supported descriptor".into(),
            )
            .into());
        }
        if e.name == "Clone" && self.enc_signature(e, true, &[], P(28)) {
            self.enc_ensure_descriptor(o)?;
            return Ok(Some(Value::Object(self.enc_clone(o)?)));
        }
        let kind = self.enc_int(o, KIND)?;
        for (getter, setter, field, encoder, ty) in [
            (
                "get_EncoderFallback",
                "set_EncoderFallback",
                ENCODE_FALLBACK,
                true,
                EF,
            ),
            (
                "get_DecoderFallback",
                "set_DecoderFallback",
                DECODE_FALLBACK,
                false,
                DF,
            ),
        ] {
            if e.name == getter && self.enc_signature(e, true, &[], N(ty)) {
                self.enc_ensure_descriptor(o)?;
                return Ok(Some(self.enc_field(o, field)?));
            }
            if e.name == setter && self.enc_signature(e, true, &[N(ty)], P(1)) {
                self.enc_ensure_descriptor(o)?;
                if self.enc_int(o, READ_ONLY)? != 0 {
                    return Err(managed(
                        "System.InvalidOperationException",
                        "encoding is read-only",
                    )
                    .into());
                }
                self.enc_check_fallback(&args[1], encoder)?;
                self.enc_set(o, field, args[1].clone())?;
                return Ok(None);
            }
        }
        if matches!(e.name.as_str(), "GetEncoder" | "GetDecoder")
            && self.enc_signature(
                e,
                true,
                &[],
                N(if e.name == "GetEncoder" {
                    ENCODER
                } else {
                    DECODER
                }),
            )
        {
            return Ok(Some(Value::Object(
                self.enc_state(o, e.name == "GetEncoder")?,
            )));
        }
        if e.name == "GetPreamble" && self.enc_signature(e, true, &[], A(5)) {
            let units = if self.enc_int(o, BOM)? != 0 {
                prefix(kind)
            } else {
                &[]
            };
            return Ok(Some(Value::Object(self.enc_array(5, units)?)));
        }
        if matches!(e.name.as_str(), "get_CodePage" | "get_WindowsCodePage")
            && self.enc_signature(e, true, &[], P(8))
        {
            return Ok(Some(Value::I32(if e.name == "get_CodePage" {
                codepage(kind)
            } else if matches!(kind, 3 | 6 | 7) {
                1252
            } else {
                1200
            })));
        }
        if matches!(e.name.as_str(), "get_IsReadOnly" | "get_IsSingleByte")
            && self.enc_signature(e, true, &[], P(2))
        {
            self.enc_ensure_descriptor(o)?;
            return Ok(Some(Value::I32(if e.name == "get_IsReadOnly" {
                self.enc_int(o, READ_ONLY)?
            } else {
                i32::from(matches!(kind, 3 | 6 | 7))
            })));
        }
        if matches!(
            e.name.as_str(),
            "get_WebName" | "get_BodyName" | "get_HeaderName" | "get_EncodingName"
        ) && self.enc_signature(e, true, &[], P(14))
        {
            let text = if e.name == "get_EncodingName" {
                match kind {
                    0 => "Unicode (UTF-8)",
                    1 => "Unicode",
                    2 => "Unicode (Big-Endian)",
                    3 => "US-ASCII",
                    4 => "Unicode (UTF-32)",
                    5 => "Unicode (UTF-32 Big-Endian)",
                    6 => "Western European (ISO)",
                    _ => "Western European (Windows)",
                }
            } else {
                match kind {
                    0 => "utf-8",
                    1 => "utf-16",
                    2 => "utf-16BE",
                    3 => "us-ascii",
                    4 => "utf-32",
                    5 => "utf-32BE",
                    6 => "iso-8859-1",
                    _ => "windows-1252",
                }
            };
            return Ok(Some(Value::Object(self.string(text)?)));
        }
        if matches!(e.name.as_str(), "GetMaxByteCount" | "GetMaxCharCount")
            && self.enc_signature(e, true, &[P(8)], P(8))
        {
            self.enc_ensure_descriptor(o)?;
            let count = i64::from(args[1].as_i32()?);
            if count < 0 {
                return Err(range("count").into());
            }
            let encode = e.name == "GetMaxByteCount";
            let fallback = self
                .enc_field(
                    o,
                    if encode {
                        ENCODE_FALLBACK
                    } else {
                        DECODE_FALLBACK
                    },
                )?
                .as_object()?;
            let factor = i64::from(
                self.enc_virtual(
                    fallback,
                    if encode { EF } else { DF },
                    "get_MaxCharCount",
                    vec![],
                    TypeSig::I4,
                    &[],
                )?
                .as_i32()?
                .max(1),
            );
            let result = if encode {
                (count + 1)
                    * factor
                    * match kind {
                        0 => 3,
                        1 | 2 => 2,
                        4 | 5 => 4,
                        _ => 1,
                    }
            } else {
                match kind {
                    0 => (count + 1) * factor,
                    1 | 2 => (count / 2 + count % 2 + 1) * factor,
                    4 | 5 => {
                        if factor > 2 {
                            (count / 2 + 2) * factor / 2
                        } else {
                            count / 2 + 2
                        }
                    }
                    6 => count,
                    _ => count * factor,
                }
            };
            return Ok(Some(Value::I32(
                i32::try_from(result).map_err(|_| range("maximum conversion count overflow"))?,
            )));
        }
        if let Some(result) = self.encoding_view_api(e, args, o) {
            return result;
        }
        self.encoding_stateless_conversion(e, args, o)
    }

    fn encoding_stateless_conversion(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        o: ObjectRef,
    ) -> VmResult<Option<Value>> {
        let encode = matches!(e.name.as_str(), "GetBytes" | "GetByteCount");
        let decode = matches!(e.name.as_str(), "GetChars" | "GetCharCount" | "GetString");
        if !encode && !decode {
            return Err(unsupported(e));
        }
        let count = matches!(e.name.as_str(), "GetByteCount" | "GetCharCount");
        let string = e.name == "GetString";
        let output_code = if encode { 5 } else { 3 };
        let input_code = if encode { 3 } else { 5 };
        let result = if count {
            P(8)
        } else if string {
            P(14)
        } else {
            A(output_code)
        };
        let input = if encode && self.enc_signature(e, true, &[P(14)], result.clone()) {
            if matches!(args[1], Value::Null) {
                return Err(null("text").into());
            }
            self.string_value(&args[1])?
        } else if self.enc_signature(e, true, &[A(input_code)], result.clone()) {
            self.enc_units(&args[1], input_code)?
        } else if self.enc_signature(e, true, &[A(input_code), P(8), P(8)], result.clone()) {
            self.enc_slice(&args[1], &args[2], &args[3], input_code)?
        } else if encode && self.enc_signature(e, true, &[P(14), P(8), P(8)], result.clone()) {
            if matches!(args[1], Value::Null) {
                return Err(null("text").into());
            }
            let text = self.string_value(&args[1])?;
            let i = usize::try_from(args[2].as_i32()?).map_err(|_| range("index"))?;
            let n = usize::try_from(args[3].as_i32()?).map_err(|_| range("count"))?;
            text.get(i..i.checked_add(n).ok_or_else(|| range("count"))?)
                .ok_or_else(|| range("text range"))?
                .to_vec()
        } else if !count
            && !string
            && (self.enc_signature(
                e,
                true,
                &[A(input_code), P(8), P(8), A(output_code), P(8)],
                P(8),
            ) || encode && self.enc_signature(e, true, &[P(14), P(8), P(8), A(5), P(8)], P(8)))
        {
            let source = if encode && matches!(e.signature.params[0], TypeSig::String) {
                if matches!(args[1], Value::Null) {
                    return Err(null("text").into());
                }
                let t = self.string_value(&args[1])?;
                let i = usize::try_from(args[2].as_i32()?).map_err(|_| range("index"))?;
                let n = usize::try_from(args[3].as_i32()?).map_err(|_| range("count"))?;
                t.get(i..i.checked_add(n).ok_or_else(|| range("count"))?)
                    .ok_or_else(|| range("text range"))?
                    .to_vec()
            } else {
                self.enc_slice(&args[1], &args[2], &args[3], input_code)?
            };
            let out = self.enc_units(&args[4], output_code)?;
            let offset = usize::try_from(args[5].as_i32()?).map_err(|_| range("output index"))?;
            let capacity = out
                .len()
                .checked_sub(offset)
                .ok_or_else(|| range("output index"))?;
            if !encode && self.enc_int(o, KIND)? == 6 && source.len() > capacity {
                return Err(argument("conversion output too small").into());
            }
            let state = self.enc_state(o, encode)?;
            let (_, output, _) = if encode {
                self.enc_encode(
                    state,
                    &source,
                    capacity,
                    true,
                    false,
                    false,
                    Some(args[4].as_object()?),
                    offset,
                    if matches!(e.signature.params[0], TypeSig::String) {
                        None
                    } else {
                        Some((args[1].as_object()?, args[2].as_i32()? as usize))
                    },
                )?
            } else {
                self.enc_decode(
                    state,
                    &source,
                    capacity,
                    true,
                    false,
                    false,
                    Some(args[4].as_object()?),
                    offset,
                    if matches!(e.signature.params[0], TypeSig::String) {
                        None
                    } else {
                        Some((args[1].as_object()?, args[2].as_i32()? as usize))
                    },
                )?
            };
            return Ok(Some(Value::I32(output.len() as i32)));
        } else {
            return Err(unsupported(e));
        };
        let live = if matches!(e.signature.params[0], TypeSig::String) {
            None
        } else {
            Some((
                args[1].as_object()?,
                if args.len() == 4 {
                    args[2].as_i32()? as usize
                } else {
                    0
                },
            ))
        };
        let output = if !count {
            self.enc_allocating_conversion(o, &input, encode, live)?
        } else {
            let state = self.enc_state(o, encode)?;
            if encode {
                self.enc_encode(state, &input, usize::MAX, true, false, true, None, 0, live)?
                    .1
            } else {
                self.enc_decode(state, &input, usize::MAX, true, false, true, None, 0, live)?
                    .1
            }
        };
        Ok(Some(if count {
            Value::I32(i32::try_from(output.len()).map_err(|_| range("conversion count"))?)
        } else if string {
            Value::Object(self.string_utf16(output)?)
        } else {
            Value::Object(self.enc_array(output_code, &output)?)
        }))
    }

    fn enc_allocating_conversion(
        &mut self,
        encoding: ObjectRef,
        input: &[u16],
        encoder: bool,
        live: Option<(ObjectRef, usize)>,
    ) -> VmResult<Vec<u16>> {
        // Array/string-producing Encoding overloads perform a count pass and
        // a conversion pass with separate fallback buffers. A guest callback
        // can observe both passes or change the encoding/input between them.
        let _encoding_root = self.heap.root(encoding)?;
        let _input_root = live.map(|(o, _)| self.heap.root(o)).transpose()?;
        let counter = self.enc_state(encoding, encoder)?;
        let count = if encoder {
            self.enc_encode(counter, input, usize::MAX, true, false, true, None, 0, live)?
                .1
                .len()
        } else {
            self.enc_decode(counter, input, usize::MAX, true, false, true, None, 0, live)?
                .1
                .len()
        };
        i32::try_from(count).map_err(|_| range("conversion count"))?;
        let state = self.enc_state(encoding, encoder)?;
        let mut output = if encoder {
            self.enc_encode(state, input, count, true, false, false, None, 0, live)?
                .1
        } else {
            self.enc_decode(state, input, count, true, false, false, None, 0, live)?
                .1
        };
        output.resize(count, 0);
        Ok(output)
    }

    pub(super) fn encoding_state_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        encoder: bool,
    ) -> VmResult<Option<Value>> {
        if !e.signature.has_this {
            return Err(unsupported(e));
        }
        let o = args[0].as_object()?;
        let fallback = if encoder { EF } else { DF };
        let buffer = if encoder { EB } else { DB };
        let (fallback_field, buffer_field) = if self.enc_int(o, KIND)? == 7 {
            (PUBLIC_FALLBACK, PUBLIC_BUFFER)
        } else {
            (FALLBACK, BUFFER)
        };
        if e.name == ".ctor" && self.enc_signature(e, true, &[], P(1)) {
            let f = self.enc_standard_fallback(encoder, false)?;
            self.enc_set(o, FALLBACK, Value::Object(f))?;
            return Ok(None);
        }
        if e.name == "get_Fallback" && self.enc_signature(e, true, &[], N(fallback)) {
            return Ok(Some(self.enc_field(o, fallback_field)?));
        }
        if e.name == "set_Fallback" && self.enc_signature(e, true, &[N(fallback)], P(1)) {
            self.enc_check_fallback(&args[1], encoder)?;
            if let Value::Object(b) = self.enc_field(o, buffer_field)? {
                if self.enc_remaining(b, encoder)? > 0 {
                    return Err(argument("fallback buffer is not empty").into());
                }
            }
            self.enc_set(o, fallback_field, args[1].clone())?;
            self.enc_set(o, buffer_field, Value::Null)?;
            return Ok(None);
        }
        if e.name == "get_FallbackBuffer" && self.enc_signature(e, true, &[], N(buffer)) {
            return Ok(Some(Value::Object(self.enc_buffer_fields(
                o,
                encoder,
                fallback_field,
                buffer_field,
            )?)));
        }
        if e.name == "Reset" && self.enc_signature(e, true, &[], P(1)) {
            self.enc_set(o, HIGH, Value::I32(0))?;
            self.enc_set(o, PENDING, Value::Null)?;
            if let Value::Object(b) = self.enc_field(o, BUFFER)? {
                self.enc_void(b, buffer, "Reset")?;
            }
            return Ok(None);
        }
        if let Some(result) = self.encoding_state_view_api(e, args, o, encoder) {
            return result;
        }
        let input_code = if encoder { 3 } else { 5 };
        let output_code = if encoder { 5 } else { 3 };
        if e.name
            == if encoder {
                "GetByteCount"
            } else {
                "GetCharCount"
            }
        {
            let with_flush = self.enc_signature(e, true, &[A(input_code), P(8), P(8), P(2)], P(8));
            if !with_flush
                && (encoder || !self.enc_signature(e, true, &[A(input_code), P(8), P(8)], P(8)))
            {
                return Err(unsupported(e));
            }
            let input = self.enc_slice(&args[1], &args[2], &args[3], input_code)?;
            let flush = with_flush && args[4].as_i32()? != 0;
            let (_, output, _) = if encoder {
                self.enc_encode(
                    o,
                    &input,
                    usize::MAX,
                    flush,
                    false,
                    true,
                    None,
                    0,
                    Some((args[1].as_object()?, args[2].as_i32()? as usize)),
                )?
            } else {
                self.enc_decode(
                    o,
                    &input,
                    usize::MAX,
                    flush,
                    false,
                    true,
                    None,
                    0,
                    Some((args[1].as_object()?, args[2].as_i32()? as usize)),
                )?
            };
            return Ok(Some(Value::I32(
                i32::try_from(output.len()).map_err(|_| range("conversion count"))?,
            )));
        }
        let convert = e.name == "Convert";
        let ordinary = e.name == if encoder { "GetBytes" } else { "GetChars" };
        let with_flush = ordinary
            && self.enc_signature(
                e,
                true,
                &[A(input_code), P(8), P(8), A(output_code), P(8), P(2)],
                P(8),
            );
        let without_flush = ordinary
            && !encoder
            && self.enc_signature(
                e,
                true,
                &[A(input_code), P(8), P(8), A(output_code), P(8)],
                P(8),
            );
        if !(with_flush
            || without_flush
            || convert
                && self.enc_signature(
                    e,
                    true,
                    &[
                        A(input_code),
                        P(8),
                        P(8),
                        A(output_code),
                        P(8),
                        P(8),
                        P(2),
                        R(8),
                        R(8),
                        R(2),
                    ],
                    P(1),
                ))
        {
            return Err(unsupported(e));
        }
        let input = self.enc_slice(&args[1], &args[2], &args[3], input_code)?;
        let out = self.enc_units(&args[4], output_code)?;
        let index = usize::try_from(args[5].as_i32()?).map_err(|_| range("output index"))?;
        let available = out
            .len()
            .checked_sub(index)
            .ok_or_else(|| range("output index"))?;
        let capacity = if convert {
            usize::try_from(args[6].as_i32()?).map_err(|_| range("output count"))?
        } else {
            available
        };
        if capacity > available {
            return Err(range("output count").into());
        }
        let flush = if convert {
            args[7].as_i32()? != 0
        } else {
            with_flush && args[6].as_i32()? != 0
        };
        if convert {
            for value in &args[8..11] {
                if !matches!(value, Value::ByRef(_)) {
                    return Err(unsupported(e));
                }
                self.deref(value)?;
            }
        }
        let (used, output, completed) = if encoder {
            self.enc_encode(
                o,
                &input,
                capacity,
                flush,
                convert,
                false,
                Some(args[4].as_object()?),
                index,
                Some((args[1].as_object()?, args[2].as_i32()? as usize)),
            )?
        } else {
            self.enc_decode(
                o,
                &input,
                capacity,
                flush,
                convert,
                false,
                Some(args[4].as_object()?),
                index,
                Some((args[1].as_object()?, args[2].as_i32()? as usize)),
            )?
        };
        if convert {
            // NLS publishes output-written, then input-used, then completed.
            // Managed callers may alias the two Int32 out arguments.
            for (slot, value) in [(9, output.len() as i32), (8, used as i32), (10, i32::from(completed))] {
                let Value::ByRef(reference) = &args[slot] else {
                    unreachable!()
                };
                self.write_byref(reference, Value::I32(value))?;
            }
            Ok(None)
        } else {
            Ok(Some(Value::I32(output.len() as i32)))
        }
    }
    fn enc_provider_registered(&mut self) -> bool {
        let ty = self.builtin_type(ENC);
        self.statics
            .contains_key(&FieldHandle::new(usize::MAX, PROVIDER, ty))
    }
    pub(super) fn encoding_provider_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        owner: &str,
    ) -> VmResult<Option<Value>> {
        if e.name == ".ctor" && self.enc_signature(e, true, &[], P(1)) {
            return Ok(None);
        }
        if owner == "System.Text.CodePagesEncodingProvider"
            && e.name == "get_Instance"
            && self.enc_signature(e, false, &[], N("System.Text.EncodingProvider"))
        {
            let ty = self.builtin_type(owner);
            let key = FieldHandle::new(usize::MAX, CACHE, ty.clone());
            if let Some(v) = self.statics.get(&key) {
                return Ok(Some(v.clone()));
            }
            let o = self.new_object(&ty)?;
            self.statics.insert(key, Value::Object(o));
            return Ok(Some(Value::Object(o)));
        }
        let by_name = self.enc_signature(e, true, &[P(14)], N(ENC));
        let by_number = self.enc_signature(e, true, &[P(8)], N(ENC));
        if e.name == "GetEncoding" && (by_name || by_number) {
            let cp = if by_number {
                args[1].as_i32()?
            } else {
                if matches!(args[1], Value::Null) {
                    return Err(null("name").into());
                }
                let name =
                    String::from_utf16_lossy(&self.string_value(&args[1])?).to_ascii_lowercase();
                if name == "windows-1252" {
                    1252
                } else {
                    return Ok(Some(Value::Null));
                }
            };
            if cp == 1252 {
                return Ok(Some(Value::Object(self.enc_cached(7, false)?)));
            }
            if cp_kind(cp).is_some() {
                return Ok(Some(Value::Null));
            }
            return Err(Error::Unsupported(format!(
                "codepage provider mapping {cp}; selected mapping is Windows-1252"
            ))
            .into());
        }
        Err(unsupported(e))
    }
}
