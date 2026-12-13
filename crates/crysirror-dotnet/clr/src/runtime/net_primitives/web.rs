// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::fmt::Write;

fn url(input: &[u8], encode: bool) -> Vec<u8> {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let mut result = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b = input[i];
        i += 1;
        if encode {
            if b.is_ascii_alphanumeric() || b"!*()-._".contains(&b) {
                result.push(b)
            } else if b == b' ' {
                result.push(b'+')
            } else {
                result.extend([b'%', HEX[(b >> 4) as usize], HEX[(b & 15) as usize]])
            }
        } else if b == b'+' {
            result.push(b' ')
        } else if b == b'%'
            && i + 1 < input.len()
            && let (Some(hi), Some(lo)) = (
                (input[i] as char).to_digit(16),
                (input[i + 1] as char).to_digit(16),
            )
        {
            result.push((hi * 16 + lo) as u8);
            i += 2;
        } else {
            result.push(b)
        }
    }
    result
}
fn html_encode(input: &[u16]) -> Vec<u16> {
    let mut s = String::new();
    for ch in char::decode_utf16(input.iter().copied()) {
        match ch.unwrap_or(char::REPLACEMENT_CHARACTER) {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&#39;"),
            c if (160..=255).contains(&(c as u32)) || c as u32 > 65535 => {
                let _ = write!(s, "&#{};", c as u32);
            }
            c => s.push(c),
        }
    }
    s.encode_utf16().collect()
}
fn entity(s: &[u16]) -> Option<char> {
    let name = String::from_utf16(s).ok()?;
    if let Some(num) = name.strip_prefix('#') {
        let n = if let Some(hex) = num.strip_prefix(['x', 'X']) {
            if hex.starts_with('+') {
                return None;
            }
            u32::from_str_radix(hex, 16).ok()?
        } else {
            num.trim_ascii().parse::<u32>().ok()?
        };
        return char::from_u32(n);
    }
    let index = entities::ENTITIES
        .binary_search_by_key(&name.as_str(), |&(k, _)| k)
        .ok()?;
    char::from_u32(entities::ENTITIES[index].1.into())
}
fn html_decode(input: &[u16]) -> Vec<u16> {
    let mut dst = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == 38 {
            let end = input[i + 1..]
                .iter()
                .position(|&u| u == 38 || u == 59)
                .map(|n| i + 1 + n);
            if let Some(end) = end
                && input[end] == 59
                && let Some(c) = entity(&input[i + 1..end])
            {
                dst.extend_from_slice(c.encode_utf16(&mut [0; 2]));
                i = end + 1;
                continue;
            }
        }
        dst.push(input[i]);
        i += 1;
    }
    dst
}
pub(super) fn call(vm: &mut Runtime, n: &str, a: &[Value]) -> Reply {
    if n.ends_with("ToBytes") {
        let offset = a[1].as_i32()?;
        let count = a[2].as_i32()?;
        if a[0].is_null() {
            if count == 0 {
                return Ok(Some(Value::Null));
            }
            return Err(null(vm, "bytes"));
        }
        let data = vm.byte_array(a[0].as_object()?)?;
        if offset < 0 || offset as usize > data.len() {
            return Err(range(vm, "offset"));
        }
        let rest = &data[offset as usize..];
        if count < 0 || count as usize > rest.len() {
            return Err(range(vm, "count"));
        }
        work(vm, count as usize)?;
        return Ok(Some(Value::Object(vm.new_byte_array(url(
            &rest[..count as usize],
            n == "UrlEncodeToBytes",
        ))?)));
    }
    if a.len() == 2 && a[1].is_null() {
        return Err(null(vm, "output"));
    }
    if a[0].is_null() {
        return Ok((a.len() == 1).then_some(Value::Null));
    }
    let input = vm.string_value(&a[0])?;
    work(vm, input.len())?;
    let result = match n {
        "HtmlEncode" => html_encode(&input),
        "HtmlDecode" => html_decode(&input),
        "UrlEncode" | "UrlDecode" => {
            let bytes = url(
                String::from_utf16_lossy(&input).as_bytes(),
                n == "UrlEncode",
            );
            String::from_utf8_lossy(&bytes).encode_utf16().collect()
        }
        _ => return Err(invalid("invalid WebUtility operation").into()),
    };
    let v = if result == input {
        a[0].clone()
    } else {
        Value::Object(vm.string_utf16(result)?)
    };
    if a.len() == 1 {
        return Ok(Some(v));
    }
    vm.transient_roots.push(v.clone());
    vm.linq_interface(
        a[1].clone(),
        "System.IO.TextWriter",
        vec![],
        "Write",
        vec![TypeSig::String],
        TypeSig::Void,
        &[v],
    )?;
    Ok(None)
}

#[test]
fn all_named_entities_and_invalid_references() {
    for &(name, value) in entities::ENTITIES {
        let s = format!("&{name};").encode_utf16().collect::<Vec<_>>();
        assert_eq!(html_decode(&s), [value], "{name}");
    }
    let invalid = "&#xD800;&#1114112;&bad;".encode_utf16().collect::<Vec<_>>();
    assert_eq!(html_decode(&invalid), invalid);
    assert_eq!(html_decode(&html_encode(&[0xd800])), [0xfffd]);
    let bytes = (0..=255).collect::<Vec<u8>>();
    assert_eq!(url(&url(&bytes, true), false), bytes);
}
