// SPDX-License-Identifier: MPL-2.0
//! Shared scalar Parse/TryParse for the string, character and UTF-8 entry points.
use super::*;
const STYLE: &str = "System.Globalization.NumberStyles";
const PROVIDER: &str = "System.IFormatProvider";
const STRING: &str = "System.String";
const CHARS: &str = "System.ReadOnlySpan`1[System.Char]";
const BYTES: &str = "System.ReadOnlySpan`1[System.Byte]";

pub(in crate::runtime) fn accepts(name: &str) -> bool {
    name != "System.Char"
        && (operations::primitive_shape(name).is_some()
            || matches!(name, "System.Single" | "System.Double"))
}

fn scalar(owner: &str, input: &str, style: i32) -> Result<Value> {
    if owner == "System.Double" {
        return Ok(Value::F64(text::parse_double(input, style)?));
    }
    if owner == "System.Single" {
        return Ok(Value::F32(text::parse_single(input, style)?));
    }
    let (signed, width) =
        operations::primitive_shape(owner).ok_or_else(|| invalid("non-numeric scalar"))?;
    let radix = style & 0x600 != 0;
    let kind = if signed && !radix {
        Kind::Signed
    } else {
        Kind::Unsigned
    };
    let n = text::parse(kind, input, style)?;
    if signed && !radix {
        let bound = 1i128 << (width - 1);
        if !(-bound..bound).contains(&(n.bits as i128)) {
            return Err(overflow());
        }
    } else if n.bits >= (1u128 << width) {
        return Err(overflow());
    }
    operations::primitive_value(owner, n.bits)
}

// Translate only the provider tokens used by the grammar. Consume each
// token once so swapped separators cannot be translated a second time.
fn normalize(input: &str, style: i32, names: &[String], float: bool) -> Result<String> {
    if style & 0x600 != 0 {
        return Ok(input.to_owned());
    }
    if float {
        let t = input.trim();
        for (i, name) in [(11, "NaN"), (12, "Infinity"), (13, "-Infinity")] {
            if t.eq_ignore_ascii_case(&names[i]) {
                return Ok(name.into());
            }
        }
        for (i, sign) in [(0, "+"), (1, "-")] {
            if let Some(rest) = t.strip_prefix(&names[i]) {
                if rest.eq_ignore_ascii_case(&names[11]) {
                    return Ok("NaN".into());
                }
                if i == 0 && rest.eq_ignore_ascii_case(&names[12]) {
                    return Ok(format!("{sign}Infinity"));
                }
            }
        }
    }
    let currency = style & 256 != 0;
    let mut seen_currency = false;
    let mut rest = input;
    let mut out = String::with_capacity(input.len());
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            out.push(c);
            rest = &rest[1..];
            continue;
        }
        let mut token = None;
        for (i, symbol, allowed) in [
            (0, '+', style & (4 | 8 | 128) != 0),
            (1, '-', style & (4 | 8 | 128) != 0),
            (4, '¤', currency),
            (5, '.', currency && style & 32 != 0),
            (2, '.', !seen_currency && style & 32 != 0),
            (6, ',', currency && style & 64 != 0),
            (3, ',', !seen_currency && style & 64 != 0),
        ] {
            if !allowed || names[i].is_empty() {
                continue;
            }
            if rest.starts_with(&names[i]) {
                token = Some((symbol, names[i].len()));
                break;
            }
            if c == ' ' && matches!(names[i].as_str(), "\u{a0}" | "\u{202f}") {
                token = Some((symbol, 1));
                break;
            }
        }
        if let Some((ch, len)) = token {
            seen_currency |= ch == '¤';
            out.push(ch);
            rest = &rest[len..];
        } else {
            if matches!(c, '+' | '-' | '.' | ',' | '¤')
                || (float && c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E'))
            {
                return Err(format_error());
            }
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    Ok(out)
}

pub(in crate::runtime) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    owner: &str,
) -> VmResult<Option<Value>> {
    let Some((p, result)) = shape(vm, e, args)? else {
        return Err(unsupported(e));
    };
    let trying = e.name == "TryParse";
    if e.signature.has_this
        || !e.owner.generic_args.is_empty()
        || !e.method_args.is_empty()
        || p.is_empty()
        || result != if trying { "System.Boolean" } else { owner }
    {
        return Err(unsupported(e));
    }
    let end = p.len() - usize::from(trying);
    if end == 0 || (trying && p[end] != format!("{owner}&")) {
        return Err(unsupported(e));
    }
    let input = p[0].as_str();
    if !matches!(input, STRING | CHARS | BYTES) {
        return Err(unsupported(e));
    }
    let float = matches!(owner, "System.Double" | "System.Single");
    let default = if float { 167 } else { 7 };
    let (style, provider) = match p[1..end]
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] if trying || input == STRING => (default, &Value::Null),
        [PROVIDER] => (default, &args[1]),
        [STYLE] if !trying && input == STRING => (args[1].as_i32()?, &Value::Null),
        [STYLE, PROVIDER] => (args[1].as_i32()?, &args[2]),
        _ => return Err(unsupported(e)),
    };
    if !text::style_valid(if float { Kind::Half } else { Kind::Signed }, style) {
        return Err(vm.reflection_instantiation_error(
            "System.ArgumentException",
            "Invalid number style",
            Some("style"),
        ));
    }
    let out = if trying {
        let Value::ByRef(slot) = &args[end] else {
            return Err(invalid("numeric output needs a byref").into());
        };
        vm.validate_memory_view_output(slot, Some(&e.owner))?;
        Some(slot)
    } else {
        None
    };
    let parsed = if input == STRING && args[0].is_null() {
        if !trying {
            return Err(vm.reflection_instantiation_error(
                "System.ArgumentNullException",
                "Value cannot be null.",
                Some("s"),
            ));
        }
        Err(format_error())
    } else {
        match text::read_text(vm, &args[0], input) {
            Ok(Some(s))
                if style & 0x600 != 0
                    || (provider.is_null() && s.bytes().all(|c| c.is_ascii_digit())) =>
            {
                scalar(owner, &s, style)
            }
            Ok(Some(s)) => {
                let names = vm.number_format_profile(provider)?.parse_symbols();
                normalize(&s, style, &names, float).and_then(|s| scalar(owner, &s, style))
            }
            Ok(None) => Err(format_error()),
            Err(e) => Err(e),
        }
    };
    if let Some(slot) = out {
        let (ok, value) = match parsed {
            Ok(v) => (true, v),
            Err(Error::Managed { ref type_name, .. })
                if matches!(
                    type_name.as_str(),
                    "System.OverflowException" | "System.FormatException"
                ) =>
            {
                (false, vm.default_value(&e.owner)?)
            }
            Err(e) => return Err(e.into()),
        };
        vm.write_byref(slot, value)?;
        Ok(Some(Value::I32(i32::from(ok))))
    } else {
        Ok(Some(parsed?))
    }
}
