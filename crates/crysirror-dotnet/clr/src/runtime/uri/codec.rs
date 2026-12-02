//! URI character conversion and bounded literal-address parsing.
use std::net::{Ipv4Addr, Ipv6Addr};

pub(super) fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}
pub(super) fn unreserved(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c,b'-'|b'.'|b'_'|b'~')
}
fn reserved(c: u8) -> bool { b":/?#[]@!$&'()*+,;=%".contains(&c) }
fn escaped_byte(out: &mut String, b: u8) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    out.push('%');
    out.push(HEX[(b >> 4) as usize] as char);
    out.push(HEX[(b & 15) as usize] as char);
}
fn allowed(c: u8, kind: u8) -> bool {
    unreserved(c) ||
        match kind {
            1 => b";/?:@&=+$,#[]!*'()".contains(&c),
            2 => b"/:@!$&'()*+,;=[]".contains(&c),
            3 => b"/?:@!$&'()*+,;=[]#".contains(&c),
            4 => b":!$&'()*+,;=".contains(&c),
            _ => false,
        }
}
pub(super) fn escaped_len(input: &str, kind: u8, existing: bool)
    -> Option<usize> {
    let b = input.as_bytes();
    let mut n = 0usize;
    let mut i = 0;
    while i < b.len() {
        if existing && b[i] == b'%' && i + 2 < b.len() {
            if let (Some(a), Some(z)) = (hex(b[i + 1]), hex(b[i + 2])) {
                n =
                    n.checked_add(if unreserved(a << 4 | z) { 1 } else { 3 })?;
                i += 3;
                continue;
            }
        }
        n = n.checked_add(if allowed(b[i], kind) { 1 } else { 3 })?;
        i += 1;
    }
    Some(n)
}

// kind 0: data, 1: whole URI, 2: path, 3: query/fragment, 4: userinfo.
// Canonical URI components retain existing escapes; public escape helpers do not.
pub(super) fn escape(input: &str, kind: u8, existing: bool) -> String {
    let b = input.as_bytes();
    let mut out =
        String::with_capacity(escaped_len(input, kind,
                    existing).unwrap_or(input.len()));
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if existing && c == b'%' && i + 2 < b.len() {
            if let (Some(a), Some(z)) = (hex(b[i + 1]), hex(b[i + 2])) {
                let v = (a << 4) | z;
                if unreserved(v) {
                    out.push(v as char);
                } else { out.push_str(&input[i..i + 3]); }
                i += 3;
                continue;
            }
        }
        if allowed(c, kind) {
            out.push(c as char);
        } else { escaped_byte(&mut out, c); }
        i += 1;
    }
    out
}
pub(super) fn unescape_unreserved(input: &str) -> String {
    let b = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(a), Some(z)) = (hex(b[i + 1]), hex(b[i + 2])) {
                let v = a << 4 | z;
                if unreserved(v) { out.push(v as char); i += 3; continue; }
            }
        }
        let c = input[i..].chars().next().unwrap();
        out.push(c);
        i += c.len_utf8();
    }
    out
}

// Decode only complete valid UTF-8 scalar sequences. Invalid octets retain their
// exact original escape spelling instead of silently introducing U+FFFD.
pub(super) fn unescape(input: &str, safe: bool) -> String {
    unescape_part(input, safe, false)
}
fn iri_scalar(c: char, private: bool) -> bool {
    let c = c as u32;
    (0xa0..=0xd7ff).contains(&c) || (0xf900..=0xfdcf).contains(&c) ||
                    (0xfdf0..=0xffef).contains(&c) ||
                ((0x10000..=0xdfffd).contains(&c) && c & 0xffff <= 0xfffd) ||
            (0xe1000..=0xefffd).contains(&c) ||
        private &&
            ((0xe000..=0xf8ff).contains(&c) ||
                    ((0xf0000..=0x10fffd).contains(&c) && c & 0xffff <= 0xfffd))
}
pub(super) fn unescape_part(input: &str, safe: bool, private: bool)
    -> String {
    let b = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let q = input.find('?');
    let f = input.find('#').unwrap_or(input.len());
    while i < b.len() {
        if b[i] != b'%' || i + 2 >= b.len() || hex(b[i + 1]).is_none() ||
                hex(b[i + 2]).is_none() {
            let c = input[i..].chars().next().unwrap();
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        let first = (hex(b[i + 1]).unwrap() << 4) | hex(b[i + 2]).unwrap();
        if first < 128 {
            if safe && (reserved(first) || first < 32 || first == 127) {
                out.push_str(&input[i..i + 3]);
            } else { out.push(first as char); }
            i += 3;
            continue;
        }
        let n =
            match first {
                0xc2..=0xdf => 2,
                0xe0..=0xef => 3,
                0xf0..=0xf4 => 4,
                _ => 0,
            };
        let mut octets = [0u8; 4];
        octets[0] = first;
        let mut valid = n != 0;
        for k in 1..n {
            let p = i + k * 3;
            if p + 2 >= b.len() || b[p] != b'%' { valid = false; break; }
            if let (Some(a), Some(z)) = (hex(b[p + 1]), hex(b[p + 2])) {
                octets[k] = (a << 4) | z;
            } else { valid = false; break; }
        }
        if valid {
            if let Ok(text) = std::str::from_utf8(&octets[..n]) {
                let c = text.chars().next().unwrap();
                if !safe ||
                        iri_scalar(c, private || q.is_some_and(|q| q < i && i < f))
                    {
                    out.push(c);
                    i += n * 3;
                    continue;
                }
            }
        }
        out.push_str(&input[i..i + 3]);
        i += 3;
    }
    out
}
pub(super) fn unescape_units(input: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        if input[i] == 37 &&
                    input.get(i +
                                1).is_some_and(|c| *c < 128 && hex(*c as u8).is_some()) &&
                input.get(i +
                            2).is_some_and(|c| *c < 128 && hex(*c as u8).is_some()) {
            let start = i;
            while input.get(i) == Some(&37) &&
                        input.get(i +
                                    1).is_some_and(|c| *c < 128 && hex(*c as u8).is_some()) &&
                    input.get(i +
                                2).is_some_and(|c| *c < 128 && hex(*c as u8).is_some()) {
                i += 3;
            }
            let text =
                input[start..i].iter().map(|c|
                            *c as u8 as char).collect::<String>();
            out.extend(unescape(&text, false).encode_utf16());
        } else { out.push(input[i]); i += 1; }
    }
    out
}

pub(super) fn scheme(input: &str) -> bool {
    let b = input.as_bytes();
    !b.is_empty() && b[0].is_ascii_alphabetic() &&
        b[1..].iter().all(|c|
                c.is_ascii_alphanumeric() || matches!(c,b'+'|b'-'|b'.'))
}
pub(super) fn default_port(scheme: &str) -> i32 {
    match scheme {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        "ftp" => 21,
        "gopher" => 70,
        "nntp" => 119,
        "mailto" => 25,
        "telnet" => 23,
        "net.tcp" => 808,
        _ => -1,
    }
}
pub(super) fn ipv4(host: &str) -> Option<Ipv4Addr> {
    let chunks: Vec<_> = host.split('.').collect();
    if chunks.is_empty() || chunks.len() > 4 { return None; }
    let mut values = Vec::new();
    for p in &chunks {
        if p.is_empty() { return None; }
        let (radix, digits) =
            if p.starts_with("0x") || p.starts_with("0X") {
                (16, &p[2..])
            } else if p.len() > 1 && p.starts_with('0') {
                (8, &p[1..])
            } else { (10, *p) };
        let v =
            if digits.is_empty() {
                0
            } else { u64::from_str_radix(digits, radix).ok()? };
        values.push(v);
    }
    let n = values.len();
    if values[..n - 1].iter().any(|v| *v > 255) { return None; }
    let remaining = 8 * (5 - n);
    let max = (1u64 << remaining) - 1;
    if values[n - 1] > max { return None; }
    let mut value = values[n - 1];
    for (k, v) in values[..n - 1].iter().enumerate() {
        value |= *v << (24 - k * 8);
    }
    Some(Ipv4Addr::from(value as u32))
}
pub(super) fn ipv6(host: &str) -> Option<(Ipv6Addr, String)> {
    let host =
        host.strip_prefix('[').and_then(|s|
                    s.strip_suffix(']')).unwrap_or(host);
    let (address, scope) =
        host.split_once('%').map(|(a, b)|
                    (a, format!("%{b}"))).unwrap_or((host, String::new()));
    Some((address.parse().ok()?, scope))
}
pub(super) fn host_kind(host: &str) -> i32 {
    if host.is_empty() { return 0; }
    if ipv6(host).is_some() { return 4; }
    if ipv4(host).is_some() { return 3; }
    let mapped = host.replace(['\u{3002}', '\u{ff0e}', '\u{ff61}'], ".");
    let labels = mapped.strip_suffix('.').unwrap_or(&mapped);
    if labels.is_empty() || mapped.len() > 32767 { return 0; }
    if labels.split('.').any(|l|
                {
                    if l.is_empty() { return true; }
                    let first = l.chars().next().unwrap();
                    if first < '\u{a0}' && !first.is_ascii_alphanumeric() {
                        return true;
                    }
                    if l.chars().any(|c|
                                c < '\u{a0}' && !c.is_ascii_alphanumeric() &&
                                    !matches!(c,'-'|'_')) {
                        return true;
                    }
                    let units = l.encode_utf16().collect::<Vec<_>>();
                    let size =
                        units.len() +
                            if l.is_ascii() {
                                0
                            } else { 4 + units.iter().filter(|c| **c > 255).count() };
                    size > 63
                }) {
        return 0;
    }
    2
}

pub(super) fn clean_path(path: &str) -> String {
    let absolute = path.starts_with('/');
    let trailing =
        path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut stack = Vec::new();
    for (index, piece) in path.split('/').enumerate() {
        if index == 0 && absolute { stack.push(""); continue; }
        if piece == "." { continue; }
        if piece == ".." {
            if stack.len() > usize::from(absolute) {
                stack.pop();
            } else if !absolute { stack.push(".."); }
        } else { stack.push(piece); }
    }
    let mut out = stack.join("/");
    if absolute && !out.starts_with('/') { out.insert(0, '/'); }
    if trailing && !out.ends_with('/') { out.push('/'); }
    out
}
