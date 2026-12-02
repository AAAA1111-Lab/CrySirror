use super::super::text as scalar_text;
use super::*;
fn provider(vm: &Runtime, input: &Value) -> Result<()> {
    if vm.time_invariant_provider(input)? {
        Ok(())
    } else {
        Err(Error::Unsupported(
            "Complex formatting/parsing supports null or InvariantCulture providers".into(),
        ))
    }
}
fn input(vm: &mut Runtime, value: &Value, ty: &str) -> Result<Option<String>> {
    if ty == "System.String" {
        if matches!(value, Value::Null) {
            return Ok(None);
        }
        let units = vm.string_value(value)?;
        charge(vm, units.len())?;
        return String::from_utf16(&units)
            .map(Some)
            .map_err(|_| format_error());
    }
    let element = if ty == "System.ReadOnlySpan`1[System.Char]" {
        3
    } else if ty == "System.ReadOnlySpan`1[System.Byte]" {
        5
    } else {
        return Err(invalid("Complex text input shape"));
    };
    let view = scalar_text::view(vm, value, element, false)?;
    charge(vm, view.length)?;
    let data = scalar_text::units(vm, &view)?;
    if element == 3 {
        String::from_utf16(&data)
            .map(Some)
            .map_err(|_| format_error())
    } else {
        String::from_utf8(data.into_iter().map(|n| n as u8).collect())
            .map(Some)
            .map_err(|_| format_error())
    }
}
pub(super) fn format(vm: &mut Runtime, n: C, format: &str) -> Result<String> {
    charge(vm, format.len() + 1)?;
    let re = simd::scalar_float_text(n.re, format)?;
    let im = simd::scalar_float_text(n.im, format)?;
    charge(vm, re.len() + im.len() + 4)?;
    Ok(format!("<{re}; {im}>"))
}
fn parsed(text: &str, style: i32) -> Result<Option<C>> {
    // Keep the selected .NET 8 parser's exact outer-delimiter rules, including
    // its rejection of characters after '>' despite AllowTrailingWhite.
    if style < 0 || style & !0x3ff != 0 {
        return Err(managed("System.ArgumentException", "style"));
    }
    if style & 0x200 != 0 {
        return Err(managed(
            "System.ArgumentException",
            "hexadecimal styles are not supported",
        ));
    }
    let Some(open) = text.find('<') else {
        return Ok(None);
    };
    let Some(semi) = text.find(';') else {
        return Ok(None);
    };
    let Some(close) = text.find('>') else {
        return Ok(None);
    };
    if text.chars().count() < 5 || open > semi || semi > close {
        return Ok(None);
    }
    if open != 0 && (style & 1 == 0 || !text[..open].chars().all(char::is_whitespace)) {
        return Ok(None);
    }
    if close + 1 != text.len() {
        return Ok(None);
    }
    let mut imaginary = &text[semi + 1..close];
    if let Some(ch) = imaginary.chars().next() {
        if ch.is_whitespace() {
            imaginary = &imaginary[ch.len_utf8()..];
        }
    }
    let real = match scalar_text::parse_double(&text[open + 1..semi], style) {
        Ok(n) => n,
        Err(Error::Managed { type_name, .. }) if type_name == "System.FormatException" => {
            return Ok(None)
        }
        Err(error) => return Err(error),
    };
    let imaginary = match scalar_text::parse_double(imaginary, style) {
        Ok(n) => n,
        Err(Error::Managed { type_name, .. }) if type_name == "System.FormatException" => {
            return Ok(None)
        }
        Err(error) => return Err(error),
    };
    Ok(Some(C::new(real, imaginary)))
}
pub(super) fn call(
    vm: &mut Runtime,
    _e: &ExternalMethod,
    args: &[Value],
    p: &[String],
    name: &str,
) -> Option<VmResult<Option<Value>>> {
    if !matches!(name, "ToString" | "TryFormat" | "Parse" | "TryParse") {
        return None;
    }
    Some((|| {
        if name == "ToString" {
            let n = operand(vm, &args[0])?;
            let mut format_string = String::new();
            for (i, ty) in p.iter().enumerate() {
                if ty == "System.IFormatProvider" {
                    provider(vm, &args[i + 1])?;
                } else {
                    format_string = input(vm, &args[i + 1], ty)?.unwrap_or_default();
                }
            }
            let formatted = format(vm, n, &format_string)?;
            return Ok(Some(Value::Object(vm.string(&formatted)?)));
        }
        if name == "TryFormat" {
            let n = operand(vm, &args[0])?;
            let element = if p[0] == "System.Span`1[System.Char]" {
                3
            } else {
                5
            };
            let destination = scalar_text::view(vm, &args[1], element, true)?;
            let count = conversions::output(vm, &args[2], &TypeHandle::builtin(8))?;
            let format_string =
                input(vm, &args[3], "System.ReadOnlySpan`1[System.Char]")?.unwrap_or_default();
            if destination.length < 6 {
                vm.write_byref(&count, Value::I32(0))?;
                return Ok(Some(Value::I32(0)));
            }
            provider(vm, &args[4])?;
            let units = |s: String| -> Vec<u16> {
                if element == 3 {
                    s.encode_utf16().collect()
                } else {
                    s.bytes().map(u16::from).collect()
                }
            };
            let real = units(simd::scalar_float_text(n.re, &format_string)?);
            charge(vm, format_string.len() + real.len() + destination.length)?;
            let mut staged = scalar_text::units(vm, &destination)?;
            let mut written = 0;
            if real.len() <= destination.length - 1 {
                staged[1..1 + real.len()].copy_from_slice(&real);
                staged[0] = b'<' as u16;
                let offset = 1 + real.len();
                let remaining = destination.length - offset;
                if remaining >= 4 {
                    let imaginary = units(simd::scalar_float_text(n.im, &format_string)?);
                    charge(vm, imaginary.len())?;
                    if imaginary.len() <= remaining - 2 {
                        staged[offset + 2..offset + 2 + imaginary.len()]
                            .copy_from_slice(&imaginary);
                        if imaginary.len() + 2 < remaining {
                            staged[offset] = b';' as u16;
                            staged[offset + 1] = b' ' as u16;
                            staged[offset + 2 + imaginary.len()] = b'>' as u16;
                            written = real.len() + imaginary.len() + 4;
                        }
                    }
                }
            }
            scalar_text::write(vm, &destination, &staged)?;
            vm.write_byref(&count, Value::I32(written as i32))?;
            return Ok(Some(Value::I32(i32::from(written != 0))));
        }
        let address = if name == "TryParse" {
            Some(output(vm, args.last().unwrap())?)
        } else {
            None
        };
        let original = input(vm, &args[0], &p[0]);
        let original = match original {
            Err(Error::Managed { type_name, .. }) if type_name == "System.FormatException" => {
                Some(String::new())
            }
            result => result?,
        };
        let mut style = 0xe7;
        let result = if let Some(original) = original {
            for (i, ty) in p.iter().enumerate() {
                if ty == "System.Globalization.NumberStyles" {
                    style = args[i].as_i32()?;
                } else if ty == "System.IFormatProvider" {
                    provider(vm, &args[i])?;
                }
            }
            parsed(&original, style).map_err(|error| match error {
                Error::Managed {
                    type_name, message, ..
                } if type_name == "System.ArgumentException" && message == "style" => {
                    vm.completion_parameter_error(&type_name, &message)
                }
                other => other.into(),
            })?
        } else {
            if address.is_none() {
                return Err(vm.completion_parameter_error("System.ArgumentNullException", "s"));
            }
            None
        };
        if let Some(address) = address {
            let success = result.is_some();
            let value = value(vm, result.unwrap_or(C::ZERO));
            vm.write_byref(&address, value)?;
            Ok(Some(Value::I32(i32::from(success))))
        } else {
            Ok(Some(value(vm, result.ok_or_else(overflow)?)))
        }
    })())
}
