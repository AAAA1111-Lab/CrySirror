use super::*;
pub(super) fn handles(name: &str) -> bool {
    classify(name, 0).is_some()
        || matches!(
            name,
            "GetUnicodeCategory"
                | "GetNumericValue"
                | "GetDecimalDigitValue"
                | "GetDigitValue"
                | "Parse"
                | "TryParse"
                | "IsSurrogatePair"
                | "ConvertToUtf32"
                | "ConvertFromUtf32"
                | "IsBetween"
                | "ToUpper"
                | "ToLower"
                | "ToUpperInvariant"
                | "ToLowerInvariant"
        )
}
impl Runtime {
    pub(super) fn text_char_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        p: &[&str],
        r: &str,
        info: bool,
    ) -> VmResult<Option<Value>> {
        if e.signature.has_this {
            return Err(unsupported(e));
        }
        let method = e.name.as_str();
        if p.len() == 2 && method.starts_with("IsAscii") {
            return Err(unsupported(e));
        }
        if (p == ["System.Char"]
            || p == ["System.String", "System.Int32"]
            || info && method == "GetUnicodeCategory" && p == ["System.Int32"])
            && ((r == "System.Boolean" && !info && classify(method, 0).is_some())
                || r == CATEGORY && method == "GetUnicodeCategory"
                || r == "System.Double" && method == "GetNumericValue"
                || info
                    && r == "System.Int32"
                    && matches!(method, "GetDecimalDigitValue" | "GetDigitValue"))
        {
            let point = if p.len() == 2 {
                let (object, index) = self.text_index(&args[0], args[1].as_i32()?, "s")?;
                let text = self.text_units(object)?;
                if matches!(
                    method,
                    "IsHighSurrogate"
                        | "IsLowSurrogate"
                        | "IsSurrogate"
                        | "IsWhiteSpace"
                        | "IsControl"
                ) {
                    u32::from(text[index])
                } else {
                    at(&text, index)
                }
            } else if p == ["System.Int32"] {
                let point = args[0].as_i32()? as u32;
                if point > 0x10ffff {
                    return Err(self.completion_parameter_error(
                        "System.ArgumentOutOfRangeException",
                        "codePoint",
                    ));
                }
                point
            } else {
                u32::from(args[0].as_i32()? as u16)
            };
            return Ok(Some(match method {
                "GetUnicodeCategory" => Value::I32(i32::from(unicode_data::category(point))),
                "GetNumericValue" => Value::F64(unicode_data::numeric(point)),
                "GetDecimalDigitValue" | "GetDigitValue" => {
                    Value::I32(unicode_data::digit(point, method == "GetDecimalDigitValue"))
                }
                _ => Value::I32(i32::from(classify(method, point).unwrap())),
            }));
        }
        if info {
            return Err(unsupported(e));
        }
        match method {
            "IsBetween"
                if p == ["System.Char", "System.Char", "System.Char"] && r == "System.Boolean" =>
            {
                let c = args[0].as_i32()? as u16;
                let min = args[1].as_i32()? as u16;
                let max = args[2].as_i32()? as u16;
                Ok(Some(Value::I32(i32::from(
                    u32::from(c).wrapping_sub(u32::from(min))
                        <= u32::from(max).wrapping_sub(u32::from(min)),
                ))))
            }
            "Parse" if p == ["System.String"] && r == "System.Char" => {
                if matches!(args[0], Value::Null) {
                    return Err(
                        self.completion_parameter_error("System.ArgumentNullException", "s")
                    );
                }
                let text = self.string_value(&args[0])?;
                if text.len() != 1 {
                    return Err(managed(
                        "System.FormatException",
                        "String must be exactly one character long.",
                    )
                    .into());
                }
                Ok(Some(Value::I32(i32::from(text[0]))))
            }
            "TryParse" if p == ["System.String", "System.Char&"] && r == "System.Boolean" => {
                let text = if matches!(args[0], Value::Null) {
                    Vec::new()
                } else {
                    self.string_value(&args[0])?
                };
                let success = text.len() == 1;
                self.text_out(
                    &args[1],
                    Value::I32(if success { i32::from(text[0]) } else { 0 }),
                )?;
                Ok(Some(Value::I32(i32::from(success))))
            }
            "IsSurrogatePair"
                if r == "System.Boolean"
                    && (p == ["System.Char", "System.Char"]
                        || p == ["System.String", "System.Int32"]) =>
            {
                let result = if p[0] == "System.Char" {
                    pair(args[0].as_i32()? as u16, args[1].as_i32()? as u16).is_some()
                } else {
                    let (object, index) = self.text_index(&args[0], args[1].as_i32()?, "s")?;
                    let text = self.text_units(object)?;
                    text.get(index + 1)
                        .is_some_and(|&b| pair(text[index], b).is_some())
                };
                Ok(Some(Value::I32(i32::from(result))))
            }
            "ConvertFromUtf32" if p == ["System.Int32"] && r == "System.String" => {
                let point = args[0].as_i32()? as u32;
                if !valid(point) {
                    return Err(self.completion_parameter_error(
                        "System.ArgumentOutOfRangeException",
                        "utf32",
                    ));
                }
                Ok(Some(Value::Object(
                    self.string_utf16(encoding::utf16(point))?,
                )))
            }
            "ConvertToUtf32"
                if r == "System.Int32"
                    && (p == ["System.Char", "System.Char"]
                        || p == ["System.String", "System.Int32"]) =>
            {
                let point = if p[0] == "System.Char" {
                    self.text_pair(args[0].as_i32()? as u16, args[1].as_i32()? as u16)?
                } else {
                    let (object, index) = self.text_index(&args[0], args[1].as_i32()?, "s")?;
                    let text = self.text_units(object)?;
                    let point = at(&text, index);
                    if !valid(point) {
                        return Err(
                            self.completion_parameter_error("System.ArgumentException", "s")
                        );
                    }
                    point
                };
                Ok(Some(Value::I32(point as i32)))
            }
            "ToUpper" | "ToLower" | "ToUpperInvariant" | "ToLowerInvariant"
                if r == "System.Char"
                    && (p == ["System.Char"]
                        || !method.ends_with("Invariant")
                            && p == ["System.Char", "System.Globalization.CultureInfo"]) =>
            {
                let point = u32::from(args[0].as_i32()? as u16);
                let culture = if p.len() == 2 { Some(&args[1]) } else { None };
                if culture.is_some_and(|v| matches!(v, Value::Null)) {
                    return Err(
                        self.completion_parameter_error("System.ArgumentNullException", "culture")
                    );
                }
                let mapped = self.globalization_change_case_scalar(
                    point,
                    method.starts_with("ToUpper"),
                    culture,
                    method.ends_with("Invariant"),
                )?;
                Ok(Some(Value::I32(mapped as i32)))
            }
            _ => Err(unsupported(e)),
        }
    }
    pub(super) fn text_pair(&mut self, a: u16, b: u16) -> VmResult<u32> {
        if !high(a) {
            return Err(self.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                "highSurrogate",
            ));
        }
        pair(a, b).ok_or_else(|| {
            self.completion_parameter_error("System.ArgumentOutOfRangeException", "lowSurrogate")
        })
    }
}
