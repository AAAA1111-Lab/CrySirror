//! Display-name lexer operating on UTF-16 code units. Quoting and escaping
//! are independent of the host's filesystem separators and locale.
use super::*;
#[derive(Default)]
pub(super) struct Parsed {
    pub name: Vec<u16>,
    pub version: Option<[i32; 4]>,
    pub culture: Option<Vec<u16>>,
    pub key: Option<Vec<u8>>,
    pub token: Option<Vec<u8>>,
    pub flags: i32,
}
fn bad() -> Error {
    managed(
        "System.IO.FileLoadException",
        "Invalid assembly display name.",
    )
}
fn whitespace(unit: u16) -> bool {
    matches!(unit, 9 | 10 | 13 | 32)
}
struct Lexer<'a> {
    input: &'a [u16],
    at: usize,
}
impl Lexer<'_> {
    fn spaces(&mut self) {
        while self.input.get(self.at).is_some_and(|v| whitespace(*v)) {
            self.at += 1;
        }
    }
    fn word(&mut self) -> Result<Vec<u16>> {
        self.spaces();
        let quote = self
            .input
            .get(self.at)
            .copied()
            .filter(|v| matches!(*v, 34 | 39));
        if quote.is_some() {
            self.at += 1;
        }
        let mut out = Vec::new();
        let mut closed = quote.is_none();
        while let Some(&unit) = self.input.get(self.at) {
            if Some(unit) == quote {
                self.at += 1;
                closed = true;
                break;
            }
            if quote.is_none() && matches!(unit, 44 | 61) {
                break;
            }
            if matches!(unit, 34 | 39) {
                return Err(bad());
            }
            self.at += 1;
            if unit == 92 {
                let escaped = self.input.get(self.at).copied().ok_or_else(bad)?;
                self.at += 1;
                out.push(match escaped {
                    92 | 44 | 61 | 34 | 39 => escaped,
                    116 => 9,
                    114 => 13,
                    110 => 10,
                    _ => return Err(bad()),
                });
            } else {
                out.push(unit);
            }
        }
        if !closed {
            return Err(bad());
        }
        if quote.is_none() {
            while out.last().is_some_and(|v| whitespace(*v)) {
                out.pop();
            }
        } else {
            self.spaces();
            if self
                .input
                .get(self.at)
                .is_some_and(|v| !matches!(*v, 44 | 61))
            {
                return Err(bad());
            }
        }
        if out.is_empty() && quote.is_none() {
            return Err(bad());
        }
        Ok(out)
    }
}
fn ascii(word: &[u16]) -> Option<String> {
    word.iter().all(|v| *v < 128).then(|| {
        word.iter()
            .map(|v| (*v as u8 as char).to_ascii_lowercase())
            .collect()
    })
}
fn hex(word: &[u16], empty: bool) -> Result<Vec<u8>> {
    if empty && ascii(word).as_deref() == Some("null") {
        return Ok(vec![]);
    }
    if word.len() % 2 != 0 {
        return Err(bad());
    }
    let digit = |v: u16| -> Result<u8> {
        match v {
            48..=57 => Ok((v - 48) as u8),
            65..=70 => Ok((v - 55) as u8),
            97..=102 => Ok((v - 87) as u8),
            _ => Err(bad()),
        }
    };
    word.chunks_exact(2)
        .map(|v| Ok((digit(v[0])? << 4) | digit(v[1])?))
        .collect()
}
fn version(input: &[u16]) -> Result<[i32; 4]> {
    let words = input.split(|v| *v == 46).take(5).collect::<Vec<_>>();
    if !(2..=4).contains(&words.len()) {
        return Err(bad());
    }
    let mut values = [0, 0, -1, -1];
    for (index, word) in words.into_iter().enumerate() {
        if word.is_empty() {
            return Err(bad());
        }
        let mut value = 0u32;
        for unit in word {
            if !(48..=57).contains(unit) {
                return Err(bad());
            }
            value = value
                .checked_mul(10)
                .and_then(|v| v.checked_add(u32::from(*unit) - 48))
                .filter(|v| *v <= 65535)
                .ok_or_else(bad)?;
        }
        if index < 2 && value == 65535 {
            return Err(bad());
        }
        values[index] = if value == 65535 { -1 } else { value as i32 };
    }
    if values[2] < 0 {
        values[3] = -1;
    }
    Ok(values)
}
pub(super) fn parse(input: &[u16]) -> Result<Parsed> {
    let mut lexer = Lexer { input, at: 0 };
    let name = lexer.word()?;
    if name.is_empty() || name.iter().any(|v| matches!(*v, 47 | 92 | 58)) {
        return Err(bad());
    }
    let mut result = Parsed {
        name,
        ..Parsed::default()
    };
    let mut seen = 0u8;
    while lexer.at < input.len() {
        if input[lexer.at] != 44 {
            return Err(bad());
        }
        lexer.at += 1;
        let key = lexer.word()?;
        if lexer.input.get(lexer.at) != Some(&61) {
            return Err(bad());
        }
        lexer.at += 1;
        let value = lexer.word()?;
        let key = ascii(&key).unwrap_or_default();
        let flag = match key.as_str() {
            "version" => 1,
            "culture" => 2,
            "publickeytoken" | "publickey" => 4,
            "processorarchitecture" => 8,
            "retargetable" => 16,
            "contenttype" => 32,
            _ => 0,
        };
        if flag != 0 && seen & flag != 0 {
            return Err(bad());
        }
        seen |= flag;
        match key.as_str() {
            "version" => result.version = Some(version(&value)?),
            "culture" => {
                result.culture = Some(if ascii(&value).as_deref() == Some("neutral") {
                    vec![]
                } else {
                    value
                })
            }
            "publickeytoken" => {
                let bytes = hex(&value, true)?;
                if !bytes.is_empty() && bytes.len() != 8 {
                    return Err(bad());
                }
                result.token = Some(bytes);
            }
            "publickey" => {
                result.key = Some(hex(&value, true)?);
                result.flags |= 1;
            }
            "processorarchitecture" => {
                result.flags |= match ascii(&value).as_deref() {
                    Some("msil") => 1,
                    Some("x86") => 2,
                    Some("ia64") => 3,
                    Some("amd64") => 4,
                    Some("arm") => 5,
                    _ => return Err(bad()),
                } << 4
            }
            "retargetable" => match ascii(&value).as_deref() {
                Some("yes") => result.flags |= 0x100,
                Some("no") => {}
                _ => return Err(bad()),
            },
            "contenttype" => {
                if ascii(&value).as_deref() != Some("windowsruntime") {
                    return Err(bad());
                }
                result.flags |= 0x200;
            }
            _ => {}
        }
    }
    Ok(result)
}
