//! Strict, bounded JSON for host deployment files. No guest heap is involved.
use crate::{Error, Result};
use std::collections::BTreeMap;
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>, Vec<String>),
}
impl Json {
    pub fn object(&self) -> Result<&BTreeMap<String, Json>> {
        match self {
            Self::Object(value, _) => Ok(value),
            _ => Err(bad("expected object")),
        }
    }
    pub fn ordered_object(&self) -> Result<Vec<(&str, &Json)>> {
        match self {
            Self::Object(values, order) => Ok(order
                .iter()
                .map(|key| (key.as_str(), &values[key]))
                .collect()),
            _ => Err(bad("expected object")),
        }
    }
    pub fn array(&self) -> Result<&[Json]> {
        match self {
            Self::Array(value) => Ok(value),
            _ => Err(bad("expected array")),
        }
    }
    pub fn string(&self) -> Result<&str> {
        match self {
            Self::String(value) => Ok(value),
            _ => Err(bad("expected string")),
        }
    }
    pub fn boolean(&self) -> Result<bool> {
        match self {
            Self::Bool(value) => Ok(*value),
            _ => Err(bad("expected boolean")),
        }
    }
    pub fn unsigned(&self) -> Result<u32> {
        match self {
            Self::Number(value) => value
                .parse()
                .map_err(|_| bad("expected unsigned 32-bit integer")),
            _ => Err(bad("expected integer")),
        }
    }
    pub fn get(&self, key: &str) -> Result<Option<&Json>> {
        Ok(self.object()?.get(key))
    }
    pub fn required(&self, key: &str) -> Result<&Json> {
        self.get(key)?
            .ok_or_else(|| bad(&format!("missing property {key}")))
    }
    pub fn text(&self, key: &str) -> Result<Option<&str>> {
        self.get(key)?.map(Self::string).transpose()
    }
    pub fn to_json(&self) -> String {
        match self {
            Self::Null => "null".into(),
            Self::Bool(b) => b.to_string(),
            Self::Number(n) => n.clone(),
            Self::String(s) => quote(s),
            Self::Array(a) => format!(
                "[{}]",
                a.iter().map(Self::to_json).collect::<Vec<_>>().join(",")
            ),
            Self::Object(o, order) => format!(
                "{{{}}}",
                order
                    .iter()
                    .map(|k| format!("{}:{}", quote(k), o[k].to_json()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
}
fn bad(message: &str) -> Error {
    Error::BadImage(format!("deployment JSON: {message}"))
}
pub fn quote(value: &str) -> String {
    use std::fmt::Write;
    let mut output = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c <= '\u{1f}' => {
                write!(output, "\\u{:04x}", c as u32).unwrap();
            }
            c => output.push(c),
        }
    }
    output.push('"');
    output
}
pub fn parse(bytes: &[u8], maximum_bytes: usize, maximum_nodes: usize) -> Result<Json> {
    if bytes.len() > maximum_bytes {
        return Err(Error::ResourceLimit(
            "deployment JSON byte budget exceeded".into(),
        ));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| bad("input is not UTF-8"))?;
    let mut parser = Parser {
        text,
        at: 0,
        nodes: 0,
        maximum_nodes,
    };
    if text.starts_with('\u{feff}') {
        parser.at = 3;
    }
    let value = parser.value(0)?;
    parser.space();
    if parser.at != text.len() {
        return Err(bad("trailing content"));
    }
    Ok(value)
}
struct Parser<'a> {
    text: &'a str,
    at: usize,
    nodes: usize,
    maximum_nodes: usize,
}
impl Parser<'_> {
    fn byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }
    fn space(&mut self) {
        while matches!(self.byte(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }
    fn consume(&mut self, value: u8) -> bool {
        if self.byte() == Some(value) {
            self.at += 1;
            true
        } else {
            false
        }
    }
    fn literal(&mut self, value: &str) -> Result<()> {
        if self.text[self.at..].starts_with(value) {
            self.at += value.len();
            Ok(())
        } else {
            Err(bad("invalid literal"))
        }
    }
    fn value(&mut self, depth: usize) -> Result<Json> {
        self.nodes += 1;
        if self.nodes > self.maximum_nodes || depth > 64 {
            return Err(Error::ResourceLimit(
                "deployment JSON node/depth budget exceeded".into(),
            ));
        }
        self.space();
        match self.byte() {
            Some(b'n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(b't') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'"') => Ok(Json::String(self.string()?)),
            Some(b'[') => {
                self.at += 1;
                self.space();
                let mut values = Vec::new();
                if self.consume(b']') {
                    return Ok(Json::Array(values));
                }
                loop {
                    values
                        .try_reserve(1)
                        .map_err(|e| Error::ResourceLimit(e.to_string()))?;
                    values.push(self.value(depth + 1)?);
                    self.space();
                    if self.consume(b']') {
                        break;
                    }
                    if !self.consume(b',') {
                        return Err(bad("expected array comma"));
                    }
                }
                Ok(Json::Array(values))
            }
            Some(b'{') => {
                self.at += 1;
                self.space();
                let mut values = BTreeMap::new();
                let mut order = Vec::new();
                if self.consume(b'}') {
                    return Ok(Json::Object(values, order));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.space();
                    if !self.consume(b':') {
                        return Err(bad("expected object colon"));
                    }
                    let value = self.value(depth + 1)?;
                    order.push(key.clone());
                    if values.insert(key, value).is_some() {
                        return Err(bad("duplicate object property"));
                    }
                    self.space();
                    if self.consume(b'}') {
                        break;
                    }
                    if !self.consume(b',') {
                        return Err(bad("expected object comma"));
                    }
                }
                Ok(Json::Object(values, order))
            }
            Some(b'-' | b'0'..=b'9') => {
                let start = self.at;
                self.consume(b'-');
                if self.consume(b'0') {
                    if matches!(self.byte(), Some(b'0'..=b'9')) {
                        return Err(bad("leading zero in number"));
                    }
                } else {
                    let digits = self.at;
                    while matches!(self.byte(), Some(b'0'..=b'9')) {
                        self.at += 1;
                    }
                    if self.at == digits {
                        return Err(bad("missing number digits"));
                    }
                }
                if self.consume(b'.') {
                    let digits = self.at;
                    while matches!(self.byte(), Some(b'0'..=b'9')) {
                        self.at += 1;
                    }
                    if self.at == digits {
                        return Err(bad("missing fractional digits"));
                    }
                }
                if self.consume(b'e') || self.consume(b'E') {
                    if !self.consume(b'+') {
                        self.consume(b'-');
                    }
                    let digits = self.at;
                    while matches!(self.byte(), Some(b'0'..=b'9')) {
                        self.at += 1;
                    }
                    if self.at == digits {
                        return Err(bad("missing exponent digits"));
                    }
                }
                Ok(Json::Number(self.text[start..self.at].into()))
            }
            _ => Err(bad("expected JSON value")),
        }
    }
    fn hex(&mut self) -> Result<u16> {
        let mut value = 0;
        for _ in 0..4 {
            let byte = self.byte().ok_or_else(|| bad("truncated Unicode escape"))?;
            self.at += 1;
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                b'a'..=b'f' => byte - b'a' + 10,
                b'A'..=b'F' => byte - b'A' + 10,
                _ => return Err(bad("invalid Unicode escape")),
            };
            value = (value << 4) | digit as u16;
        }
        Ok(value)
    }
    fn string(&mut self) -> Result<String> {
        if !self.consume(b'"') {
            return Err(bad("expected string"));
        }
        let mut result = String::new();
        loop {
            let byte = self.byte().ok_or_else(|| bad("unterminated string"))?;
            match byte {
                b'"' => {
                    self.at += 1;
                    return Ok(result);
                }
                0..=31 => return Err(bad("unescaped control in string")),
                b'\\' => {
                    self.at += 1;
                    let escape = self.byte().ok_or_else(|| bad("truncated escape"))?;
                    self.at += 1;
                    match escape {
                        b'"' => result.push('"'),
                        b'\\' => result.push('\\'),
                        b'/' => result.push('/'),
                        b'b' => result.push('\u{8}'),
                        b'f' => result.push('\u{c}'),
                        b'n' => result.push('\n'),
                        b'r' => result.push('\r'),
                        b't' => result.push('\t'),
                        b'u' => {
                            let high = self.hex()?;
                            let scalar = if (0xd800..=0xdbff).contains(&high) {
                                if !self.consume(b'\\') || !self.consume(b'u') {
                                    return Err(bad("unpaired high surrogate"));
                                }
                                let low = self.hex()?;
                                if !(0xdc00..=0xdfff).contains(&low) {
                                    return Err(bad("invalid surrogate pair"));
                                }
                                0x10000 + ((high as u32 - 0xd800) << 10) + (low as u32 - 0xdc00)
                            } else {
                                high as u32
                            };
                            result.push(
                                char::from_u32(scalar)
                                    .ok_or_else(|| bad("unpaired low surrogate"))?,
                            );
                        }
                        _ => return Err(bad("unknown escape")),
                    }
                }
                _ => {
                    let c = self.text[self.at..]
                        .chars()
                        .next()
                        .ok_or_else(|| bad("invalid string boundary"))?;
                    self.at += c.len_utf8();
                    result.push(c)
                }
            }
        }
    }
}
