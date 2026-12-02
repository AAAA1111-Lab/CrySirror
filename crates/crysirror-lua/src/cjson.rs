// SPDX-License-Identifier: MPL-2.0
// Behaviour follows lua-cjson 2.1 (`lua_cjson.c`, MIT), the module engines
// such as quick-cocos2d-x register as `cjson`.
//! `cjson`: JSON encode/decode for Lua values.
//!
//! Tables with only positive integer keys encode as arrays (holes become
//! `null`, an "excessively sparse" array fails as in `encode_sparse_array`'s
//! default `false, 2, 10`); other tables encode as objects with string or
//! number keys; an empty table is `{}`. Numbers use `%.14g`; `/` is escaped
//! as `\/`. `cjson.null` is a sentinel userdata. The `safe` variant
//! (`luaopen_cjson_safe`) returns `nil, message` instead of raising.
use crate::interp::Lua;
use crate::stdlib::Builtin;
use crate::value::{Value, format_float_51};
use anyhow::{Result, bail};

/// `cjson.null` (the C module's `NULL` light userdata).
pub const NULL: Value = Value::UserData(u32::MAX);

const MAX_DEPTH: usize = 1000;

/// The module table; `safe` selects `cjson.safe` error returns.
pub fn module(lua: &mut Lua, safe: bool) -> Result<Value> {
    let t = lua.new_table();
    let state = vec![Value::Bool(safe)];
    for (name, id) in [("encode", Builtin::CjsonEncode), ("decode", Builtin::CjsonDecode), ("new", Builtin::CjsonNew)] {
        let f = lua.builtin(id, state.clone());
        lua.set_field(t, name, f)?;
    }
    for name in [
        "encode_sparse_array", "encode_max_depth", "decode_max_depth", "encode_number_precision", "encode_keep_buffer",
        "encode_invalid_numbers", "decode_invalid_numbers",
    ] {
        let f = lua.builtin(Builtin::CjsonConfig, vec![Value::str(name)]);
        lua.set_field(t, name, f)?;
    }
    lua.set_field(t, "null", NULL)?;
    lua.set_field(t, "_NAME", Value::str(if safe { "cjson.safe" } else { "cjson" }))?;
    lua.set_field(t, "_VERSION", Value::str("2.1.0"))?;
    Ok(Value::Table(t))
}

pub(crate) fn call(lua: &mut Lua, id: Builtin, state: &[Value], args: Vec<Value>) -> Result<Vec<Value>> {
    let safe = matches!(state.first(), Some(Value::Bool(true)));
    let result = match id {
        Builtin::CjsonEncode => {
            let mut out = Vec::new();
            encode(lua, args.first().unwrap_or(&Value::Nil), 0, &mut out).map(|_| vec![Value::bytes(&out)])
        }
        Builtin::CjsonDecode => match args.first().and_then(Value::as_bytes) {
            Some(text) => {
                let text = text.to_vec();
                let mut p = Parser { s: &text, i: 0 };
                p.value(lua, 0).and_then(|v| {
                    p.ws();
                    if p.i < p.s.len() { bail!("Expected the end but found invalid token at character {}", p.i + 1) } else { Ok(vec![v]) }
                })
            }
            None => Err(anyhow::anyhow!("bad argument #1 to 'decode' (string expected)")),
        },
        Builtin::CjsonNew => module(lua, safe).map(|m| vec![m]),
        // The configuration getters/setters report their defaults; the
        // encoder applies the defaults.
        Builtin::CjsonConfig => {
            let name = state.first().and_then(Value::as_bytes).unwrap_or_default();
            Ok(match name {
                b"encode_sparse_array" => vec![Value::Bool(false), Value::Int(2), Value::Int(10)],
                b"encode_max_depth" | b"decode_max_depth" => vec![Value::Int(MAX_DEPTH as i64)],
                b"encode_number_precision" => vec![Value::Int(14)],
                _ => vec![Value::Bool(true)],
            })
        }
        _ => unreachable!("not a cjson builtin"),
    };
    match result {
        Ok(v) => Ok(v),
        Err(e) if safe => Ok(vec![Value::Nil, Value::str(&format!("{e:#}"))]),
        Err(e) => Err(e),
    }
}

fn encode_string(s: &[u8], out: &mut Vec<u8>) {
    out.push(b'"');
    for &c in s {
        match c {
            b'"' => out.extend(b"\\\""),
            b'\\' => out.extend(b"\\\\"),
            b'/' => out.extend(b"\\/"),
            b'\n' => out.extend(b"\\n"),
            b'\r' => out.extend(b"\\r"),
            b'\t' => out.extend(b"\\t"),
            8 => out.extend(b"\\b"),
            12 => out.extend(b"\\f"),
            0..=31 | 127 => out.extend(format!("\\u{:04x}", c).bytes()),
            _ => out.push(c),
        }
    }
    out.push(b'"');
}

fn encode_number(v: f64, out: &mut Vec<u8>) -> Result<()> {
    if !v.is_finite() {
        bail!("Cannot serialise number: must not be NaN or Inf");
    }
    out.extend(format_float_51(v).bytes());
    Ok(())
}

fn encode(lua: &Lua, v: &Value, depth: usize, out: &mut Vec<u8>) -> Result<()> {
    match v {
        Value::Nil => out.extend(b"null"),
        Value::Bool(b) => out.extend(if *b { &b"true"[..] } else { b"false" }),
        Value::Int(i) => encode_number(*i as f64, out)?,
        Value::Num(n) => encode_number(*n, out)?,
        Value::Str(s) => encode_string(s, out),
        v if v.raw_eq(&NULL) => out.extend(b"null"),
        Value::Table(t) => {
            if depth + 1 > MAX_DEPTH {
                bail!("Cannot serialise, excessive nesting ({})", depth + 1);
            }
            let table = lua.table(*t)?;
            // lua_array_length: every key a positive integer, else an object.
            let (mut max, mut items, mut array) = (0i64, 0i64, true);
            for (k, _) in table.values() {
                match k.as_f64() {
                    Some(f) if matches!(k, Value::Int(_) | Value::Num(_)) && f >= 1. && f.fract() == 0. => {
                        max = max.max(f as i64);
                        items += 1;
                    }
                    _ => {
                        array = false;
                        break;
                    }
                }
            }
            if array && max > 0 {
                if max > items * 2 && max > 10 {
                    bail!("Cannot serialise table: excessively sparse array");
                }
                out.push(b'[');
                for i in 1..=max {
                    if i > 1 {
                        out.push(b',');
                    }
                    encode(lua, &table.get_int(i), depth + 1, out)?;
                }
                out.push(b']');
            } else {
                out.push(b'{');
                let mut first = true;
                for (k, val) in table.values() {
                    if !first {
                        out.push(b',');
                    }
                    first = false;
                    match &k {
                        Value::Str(s) => encode_string(s, out),
                        Value::Int(_) | Value::Num(_) => {
                            out.push(b'"');
                            encode_number(k.as_f64().unwrap_or(0.), out)?;
                            out.push(b'"');
                        }
                        _ => bail!("Cannot serialise {}: table key must be a number or string", k.type_name()),
                    }
                    out.push(b':');
                    encode(lua, val, depth + 1, out)?;
                }
                out.push(b'}');
            }
        }
        other => bail!("Cannot serialise {}: type not supported", other.type_name()),
    }
    Ok(())
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn err<T>(&self, what: &str) -> Result<T> {
        let found = match self.s.get(self.i) {
            None => "T_END".to_owned(),
            Some(_) => "invalid token".to_owned(),
        };
        bail!("Expected {what} but found {found} at character {}", self.i + 1)
    }

    fn value(&mut self, lua: &mut Lua, depth: usize) -> Result<Value> {
        self.ws();
        let Some(&c) = self.s.get(self.i) else { return self.err("value") };
        match c {
            b'{' | b'[' => {
                if depth + 1 > MAX_DEPTH {
                    bail!("Found too many nested data structures ({}) at character {}", depth + 1, self.i + 1);
                }
                self.i += 1;
                let t = lua.new_table();
                let close = if c == b'{' { b'}' } else { b']' };
                self.ws();
                if self.s.get(self.i) == Some(&close) {
                    self.i += 1;
                    return Ok(Value::Table(t));
                }
                let mut n = 1i64;
                loop {
                    if c == b'{' {
                        self.ws();
                        if self.s.get(self.i) != Some(&b'"') {
                            return self.err("object key string");
                        }
                        let key = self.string()?;
                        self.ws();
                        if self.s.get(self.i) != Some(&b':') {
                            return self.err("colon");
                        }
                        self.i += 1;
                        let v = self.value(lua, depth + 1)?;
                        lua.table_mut(t)?.set(&Value::bytes(&key), v)?;
                    } else {
                        let v = self.value(lua, depth + 1)?;
                        lua.table_mut(t)?.set(&Value::Int(n), v)?;
                        n += 1;
                    }
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(x) if *x == close => {
                            self.i += 1;
                            return Ok(Value::Table(t));
                        }
                        _ => return self.err(if c == b'{' { "comma or object end" } else { "comma or array end" }),
                    }
                }
            }
            b'"' => Ok(Value::bytes(&self.string()?)),
            b't' if self.s[self.i..].starts_with(b"true") => {
                self.i += 4;
                Ok(Value::Bool(true))
            }
            b'f' if self.s[self.i..].starts_with(b"false") => {
                self.i += 5;
                Ok(Value::Bool(false))
            }
            b'n' if self.s[self.i..].starts_with(b"null") => {
                self.i += 4;
                Ok(NULL)
            }
            b'-' | b'0'..=b'9' => {
                let start = self.i;
                while self.i < self.s.len() && matches!(self.s[self.i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.i += 1;
                }
                let text = std::str::from_utf8(&self.s[start..self.i]).unwrap_or("");
                match text.parse::<f64>() {
                    Ok(f) => Ok(Value::Num(f)),
                    Err(_) => {
                        self.i = start;
                        self.err("value")
                    }
                }
            }
            _ => self.err("value"),
        }
    }

    fn hex4(&mut self) -> Result<u32> {
        let h = self.s.get(self.i..self.i + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok());
        match h {
            Some(v) => {
                self.i += 4;
                Ok(v)
            }
            None => self.err("unicode escape"),
        }
    }

    fn string(&mut self) -> Result<Vec<u8>> {
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let Some(&c) = self.s.get(self.i) else { return self.err("string end") };
            self.i += 1;
            match c {
                b'"' => return Ok(out),
                b'\\' => {
                    let Some(&e) = self.s.get(self.i) else { return self.err("escape") };
                    self.i += 1;
                    match e {
                        b'"' | b'\\' | b'/' => out.push(e),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let mut cp = self.hex4()?;
                            if (0xd800..0xdc00).contains(&cp) && self.s[self.i..].starts_with(b"\\u") {
                                self.i += 2;
                                let lo = self.hex4()?;
                                cp = 0x10000 + ((cp - 0xd800) << 10) + (lo.wrapping_sub(0xdc00) & 0x3ff);
                            }
                            let ch = char::from_u32(cp).unwrap_or('\u{fffd}');
                            let mut buf = [0; 4];
                            out.extend(ch.encode_utf8(&mut buf).bytes());
                        }
                        _ => {
                            self.i -= 1;
                            return self.err("valid escape");
                        }
                    }
                }
                _ => out.push(c),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Dialect, Host, Lua, Value};

    struct Out(Vec<u8>);
    impl Host for Out {
        fn call(&mut self, _: &mut Lua, id: u32, _: Vec<Value>) -> anyhow::Result<Vec<Value>> {
            anyhow::bail!("no host function {id}")
        }
        fn print(&mut self, text: &[u8]) {
            self.0.extend_from_slice(text);
            self.0.push(b'\n');
        }
    }

    fn run(src: &str, safe: bool) -> String {
        let mut lua = Lua::with_dialect(Dialect::LuaJit);
        let m = super::module(&mut lua, safe).unwrap();
        lua.set_global("cjson", m).unwrap();
        let f = lua.load_any(src.as_bytes(), "=t").unwrap();
        let mut out = Out(Vec::new());
        lua.call(&f, vec![], &mut out).unwrap();
        String::from_utf8(out.0).unwrap()
    }

    #[test]
    fn encodes_like_lua_cjson() {
        let out = run(
            r#"print(cjson.encode({1, 2, "a/b"}))
print(cjson.encode({}))
print(cjson.encode({x = 1.5}))
print(cjson.encode({[1] = true, [3] = false}))
print(cjson.encode("q\"\n\1"))
print(pcall(cjson.encode, {[20] = 1}))
print(pcall(cjson.encode, print))"#,
            false,
        );
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], r#"[1,2,"a\/b"]"#);
        assert_eq!(lines[1], "{}");
        assert_eq!(lines[2], r#"{"x":1.5}"#);
        assert_eq!(lines[3], "[true,null,false]");
        assert_eq!(lines[4], r#""q\"\n\u0001""#);
        assert!(lines[5].starts_with("false\t") && lines[5].contains("excessively sparse array"));
        assert!(lines[6].contains("Cannot serialise function"));
    }

    #[test]
    fn decodes_and_reports_errors_safely() {
        let out = run(
            r#"local t = cjson.decode('{"a": [1, 2.5, "xé"], "n": null, "b": true}')
print(t.a[1], t.a[2], t.a[3], t.n == cjson.null, t.b)
print(cjson.decode('[1,'))
print(cjson.decode('"😀"') == "\240\159\152\128")"#,
            true,
        );
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "1\t2.5\txé\ttrue\ttrue");
        assert!(lines[1].starts_with("nil\tExpected value but found T_END"));
        assert_eq!(lines[2], "true");
    }
}
