// SPDX-License-Identifier: MPL-2.0
//! Utf8Parser reads a prefix. Passing the whole span to Parse would accept
//! whitespace, reject valid suffixes and decode bytes that do not belong to
//! the token. StandardFormat here is invariant even under a guest culture.
use super::*;

pub(super) fn handles(name: &str) -> bool {
    matches!(name, "System.Single" | "System.Double" | "System.Decimal")
        || time::is_time_value(name)
}

pub(super) fn format(
    vm: &mut Runtime,
    name: &str,
    value: &Value,
    s: u8,
    precision: u8,
) -> VmResult<String> {
    if time::is_time_value(name) {
        return time::utf8::format(vm, name, value, s);
    }
    let mut fmt = String::new();
    if s != 0 {
        // Non-finite binary floats return their symbol even with an
        // otherwise invalid specifier. Decimal accepts R as an alias of G.
        let code = match (name, s) {
            ("System.Decimal", b'R') => b'G',
            ("System.Decimal", b'r') => b'g',
            _ => s,
        };
        fmt.push(char::from(code));
        if precision != 255 {
            fmt.push_str(&precision.to_string());
        }
    }
    Ok(match name {
        "System.Single" => numeric_types::format_float(value.as_f32()? as f64, true, &fmt)?,
        "System.Double" => numeric_types::format_float(value.as_f64()?, false, &fmt)?,
        "System.Decimal" => vm.decimal_invariant_format(value, &fmt)?,
        _ => return Err(invalid("UTF-8 scalar type").into()),
    })
}

fn read(vm: &mut Runtime, src: &Value, i: usize) -> VmResult<u8> {
    vm.steps = vm
        .steps
        .checked_add(1)
        .ok_or_else(|| Error::ResourceLimit("UTF-8 parse work".into()))?;
    if vm.config.max_steps.is_some_and(|limit| vm.steps > limit) {
        return Err(Error::ResourceLimit("UTF-8 parse work".into()).into());
    }
    Ok(vm
        .read_byref(&vm.span_element_address(src, i as i32)?)?
        .as_i32()? as u8)
}

pub(super) fn valid_symbol(name: &str, symbol: u16) -> bool {
    let Ok(s) = u8::try_from(symbol) else {
        return false;
    };
    match name {
        "System.TimeSpan" => matches!(s, 0 | b'c' | b't' | b'T' | b'g' | b'G'),
        "System.DateTime" | "System.DateTimeOffset" => matches!(s, 0 | b'G' | b'R' | b'O' | b'l'),
        _ => matches!(s.to_ascii_uppercase(), 0 | b'G' | b'E' | b'F'),
    }
}

pub(super) fn parse(
    vm: &mut Runtime,
    name: &str,
    src: &Value,
    symbol: u8,
    len: usize,
) -> VmResult<Option<(Value, usize)>> {
    if time::is_time_value(name) {
        let mut buf = Vec::new();
        let span = name == "System.TimeSpan";
        for i in 0..if span { len } else { len.min(33) } {
            let c = read(vm, src, i)?;
            if span && !matches!(c, b'0'..=b'9' | b' ' | b'\t' | b'-' | b':' | b'.') {
                break;
            }
            if !c.is_ascii() {
                break;
            }
            buf.try_reserve(1)
                .map_err(|_| Error::ResourceLimit("UTF-8 time prefix".into()))?;
            buf.push(c);
        }
        return time::utf8::parse(vm, name, &buf, symbol);
    }
    let symbol = symbol.to_ascii_uppercase();
    if !matches!(symbol, 0 | b'G' | b'E' | b'F') {
        return Err(bad_format());
    }
    let mut token = String::new();
    let mut digits = 0;
    let mut point = false;
    let mut exponent = false;
    let mut exp_digits = 0;
    for i in 0..len {
        let b = read(vm, src, i)?;
        match b {
            b'+' | b'-' if i == 0 || token.ends_with(['e', 'E']) => {}
            b'0'..=b'9' => {
                if exponent {
                    exp_digits += 1
                } else {
                    digits += 1
                }
            }
            b'.' if !point && !exponent => point = true,
            b'e' | b'E' if digits > 0 && !exponent => {
                if symbol == b'F' {
                    return Ok(None);
                }
                exponent = true;
            }
            b'n' | b'N' | b'i' | b'I' if digits == 0 && !point && name != "System.Decimal" => {
                let nan = b.eq_ignore_ascii_case(&b'n');
                let word = if nan { "nan" } else { "infinity" };
                if len - i < word.len() {
                    return Ok(None);
                }
                for (j, c) in word.bytes().enumerate().skip(1) {
                    if !read(vm, src, i + j)?.eq_ignore_ascii_case(&c) {
                        return Ok(None);
                    }
                }
                let x = if nan {
                    -f64::NAN
                } else if token == "-" {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                };
                return Ok(Some((
                    if name == "System.Single" {
                        Value::F32(x as f32)
                    } else {
                        Value::F64(x)
                    },
                    i + word.len(),
                )));
            }
            _ => break,
        }
        token
            .try_reserve(1)
            .map_err(|_| Error::ResourceLimit("UTF-8 number prefix".into()))?;
        token.push(char::from(b));
    }
    if digits == 0 || (exponent || symbol == b'E') && exp_digits == 0 {
        return Ok(None);
    }
    let v = match name {
        "System.Single" => token.parse::<f32>().ok().map(Value::F32),
        "System.Double" => token.parse::<f64>().ok().map(Value::F64),
        "System.Decimal" => match vm.decimal_from_json_number(&token) {
            Ok(n) => Some(n),
            Err(e)
                if matches!(
                    e.managed_type_name(),
                    Some("System.FormatException" | "System.OverflowException")
                ) =>
            {
                None
            }
            Err(e) => return Err(e.into()),
        },
        _ => return Err(invalid("UTF-8 scalar type").into()),
    };
    Ok(v.map(|x| (x, token.len())))
}
