// SPDX-License-Identifier: MPL-2.0
//! RNF settings files read by action250 (2011 0xcca70, late 0x137540).
//!
//! Each line is `key=value`; a tab ends the value. Lines that start with a
//! newline or ';' are skipped. The key's first character selects the
//! directive: `A` calls an action with four numbers and a string, `F` sets
//! a local flag, `R` writes a register and its system mirror, `S` a system
//! register, `L` a system register relative to sreg 15, `MM/MS/MG/MV` mark
//! sound/scene/CG/message experience and `@` names a converted setting.
use crate::midori_state::native_literal;
use anyhow::{Context, Result, ensure};
use crysirror_core::path::{Mount, VfsPath};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Directive {
    Action { code: i32, args: [i32; 4], text: Vec<u8> },
    LocalFlag(i32, bool),
    NormalAndSystem(i32, i32),
    System(i32, i32),
    Relative(i32, i32),
    /// Experience bank (0 sound, 1 scene, 2 CG, 3 message), index, set.
    Experience(u8, i32, bool),
    /// `@` settings: the native conversion of mode/value/maximum.
    Converted { code: i32, fields: Vec<i32>, text: Vec<u8> },
}

/// The settings path is resolved like any other resource name.
pub(super) fn path(raw: &[u8]) -> Result<VfsPath> {
    let name = std::str::from_utf8(raw).context("ExHibit settings path")?.replace('\\', "/");
    Ok(VfsPath::new(Mount::Asset, &name)?)
}

/// FCString::toInt: "0x"/"0b" prefixes, otherwise atoi (leading digits).
fn int(raw: &[u8]) -> i32 {
    let raw = raw.trim_ascii();
    if raw.starts_with(b"0x") || raw.starts_with(b"0b") {
        if let Ok(v) = native_literal(raw) {
            return v;
        }
    }
    let (sign, digits) = match raw.split_first() {
        Some((b'-', rest)) => (-1i64, rest),
        Some((b'+', rest)) => (1, rest),
        _ => (1, raw),
    };
    let value = digits
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .fold(0i64, |v, b| (v * 10 + i64::from(b - b'0')).min(i64::from(u32::MAX)));
    (sign * value) as i32
}

/// FCString split with trimming of spaces and tabs around each field.
fn fields(raw: &[u8], count: usize) -> Vec<&[u8]> {
    raw.splitn(count, |b| *b == b',').map(|f| f.trim_ascii()).collect()
}

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Directive>> {
    ensure!(bytes.len() <= 0x10000, "oversized ExHibit settings file");
    let mut out = Vec::new();
    for raw in bytes.split(|b| *b == b'\n') {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        if raw.is_empty() || raw[0] == b';' {
            continue;
        }
        let Some(eq) = raw.iter().position(|b| *b == b'=') else {
            continue;
        };
        let key = raw[..eq].trim_ascii();
        let value = &raw[eq + 1..];
        let value = value.split(|b| *b == b'\t').next().unwrap_or_default().trim_ascii();
        let Some((&tag, rest)) = key.split_first() else { continue };
        let directive = match tag.to_ascii_uppercase() {
            b'A' => {
                let f = fields(value, 5);
                let n = |i: usize| f.get(i).map_or(0, |v| int(v));
                let text = f.get(4).copied().unwrap_or_default();
                Directive::Action {
                    code: int(rest),
                    args: [n(0), n(1), n(2), n(3)],
                    text: if text == b"NULL" { Vec::new() } else { text.to_vec() },
                }
            }
            b'F' => Directive::LocalFlag(int(rest), int(value) != 0),
            b'R' => Directive::NormalAndSystem(int(rest), int(value)),
            b'S' => Directive::System(int(rest), int(value)),
            b'L' => Directive::Relative(int(rest), int(value)),
            b'M' => {
                let Some((&kind, index)) = rest.split_first() else { continue };
                let bank = match kind.to_ascii_uppercase() {
                    b'M' => 0,
                    b'S' => 1,
                    b'G' => 2,
                    b'V' => 3,
                    _ => continue,
                };
                Directive::Experience(bank, int(index), int(value) != 0)
            }
            b'@' => {
                let f = fields(value, 3);
                Directive::Converted {
                    code: int(rest),
                    fields: f.iter().map(|v| int(v)).collect(),
                    text: f.get(2).map(|v| v.to_vec()).unwrap_or_default(),
                }
            }
            _ => continue,
        };
        out.push(directive);
    }
    Ok(out)
}

/// Settings that action250 stores outside the register file.
#[derive(Clone, Debug, Default)]
pub(super) struct NativeSettings {
    /// action314: simple-log text and outline COLORREFs.
    pub log_colors: [Option<u32>; 2],
    /// action158 mode 1: the screenshot-to-file configuration string.
    pub snapshot: Option<Vec<u8>>,
    /// action264: message area, character-class flags, CP932 characters.
    pub kinsoku: Vec<(i32, i32, Vec<u8>)>,
}

/// sub_1022DA00 / sub_101A5880: percentage (mode 1) or reversed
/// percentage (mode 2) of a maximum.
pub(super) fn convert(mode: i32, value: i32, maximum: i32) -> i32 {
    match mode {
        1 => value * maximum / 100,
        2 => (100 - value) * maximum / 100,
        _ => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_lines_keep_native_tokenization() -> Result<()> {
        let parsed = parse(
            b"; comment\r\nA312=1500,0,0,0,NULL\t\t; wait\r\nA314=0xE0E0FF,0,0,0,NULL\nF2=0\nS17=250\n\
              @336=0,0,1\nA264=0,0x10000,0,0,ab\nMG12=1\nnot a line\n",
        )?;
        assert_eq!(parsed, vec![
            Directive::Action { code: 312, args: [1500, 0, 0, 0], text: vec![] },
            Directive::Action { code: 314, args: [0xe0e0ff, 0, 0, 0], text: vec![] },
            Directive::LocalFlag(2, false),
            Directive::System(17, 250),
            Directive::Converted { code: 336, fields: vec![0, 0, 1], text: b"1".to_vec() },
            Directive::Action { code: 264, args: [0, 0x10000, 0, 0], text: b"ab".to_vec() },
            Directive::Experience(2, 12, true),
        ]);
        assert_eq!(convert(1, 50, 256), 128);
        assert_eq!(convert(2, 25, 100), 75);
        Ok(())
    }
}

#[cfg(test)]
mod corpus {
    use super::*;

    #[test]
    #[ignore = "requires CRYSIRROR_EXHIBIT_RNF=<settings file>; static reads only"]
    fn installed_settings_file_parses() -> Result<()> {
        let path = std::env::var("CRYSIRROR_EXHIBIT_RNF").context("set CRYSIRROR_EXHIBIT_RNF")?;
        for directive in parse(&std::fs::read(path)?)? {
            println!("RNF {directive:?}");
        }
        Ok(())
    }
}
