// SPDX-License-Identifier: MPL-2.0
//! Midori 2011 authored shortcut bindings; physical events and actions are
//! separate owners and are not executed by these definition records.
use crate::branch::number;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::collections::BTreeMap;

const KEY_CODES: [u8; 17] = [
    27, 112, 113, 114, 115, 116, 117, 118, 119, 120, 8, 33, 34, 2, 121, 122, 123,
];

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Binding {
    key: u8,
    action: i32,
    allowed: u8,
    args: [i32; 4],
    parameter: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Define {
    clear: bool,
    binding: Binding,
}

impl Define {
    pub fn parse(flags: u8, raw: &[u8]) -> Result<Self> {
        let mut fields = raw.splitn(8, |&b| b == b',');
        let mut word = || number(fields.next().context("missing Midori shortcut operand")?);
        let id = usize::try_from(word()?)?;
        let key = if id < 32 {
            *KEY_CODES
                .get(id)
                .context("unknown Midori shortcut key ID")?
        } else {
            u8::try_from(id)?
        };
        let action = word()?;
        let mask = u8::try_from(word()?)?;
        ensure!(
            mask & !0x87 == 0 && (0..=4096).contains(&action),
            "unsupported Midori shortcut mask or action"
        );
        let args = [word()?, word()?, word()?, word()?];
        let parameter = match (flags, fields.next()) {
            (0x11, None) => None,
            (0x21, Some(packet)) if key != 2 && action == 104 => {
                // cmdDefKey1 converts each ';' to ',' while retaining other
                // bytes; keep this packet for the action owner, don't run it.
                ensure!(
                    packet.len() <= 1024
                        && !packet.is_empty()
                        && packet.contains(&b';')
                        && packet.iter().all(|b| b.is_ascii_hexdigit()
                            || matches!(b, b'x' | b'X' | b' ' | b'\t' | b';' | b'+' | b'-' | b'*')),
                    "unsupported Midori shortcut action packet"
                );
                Some(std::str::from_utf8(packet)?.replace(';', ","))
            }
            _ => anyhow::bail!("unsupported Midori shortcut operand form"),
        };
        Ok(Self {
            clear: mask & 0x80 != 0,
            binding: Binding {
                key,
                action,
                allowed: mask & 7,
                args,
                parameter,
            },
        })
    }
}

/// RetouchSystem::loadShortcut (late 0x1d9c40): `flags`, `keys` (N or -1 for
/// a run that ends at the first missing entry) and
/// `keyNNN=vkey,mask,action,p0,p1,p2,p3,s0`. The file replaces every binding.
pub(super) fn parse_file(bytes: &[u8]) -> Result<(i32, Vec<Define>)> {
    use crate::favorite_voice::{get, int, rnf, trim};
    ensure!(bytes.len() <= 0x10000, "oversized ExHibit shortcut file");
    let map = rnf(bytes);
    let flags = get(&map, "flags").map_or(0, int);
    let keys = get(&map, "keys").map_or(-1, int);
    let mut out = Vec::new();
    let mut index = 0;
    while keys < 0 || index < keys {
        let Some(value) = get(&map, &format!("key{index:03}")) else {
            if keys < 0 {
                break;
            }
            index += 1;
            continue;
        };
        let f: Vec<&[u8]> = value.splitn(8, |b| *b == b',').map(trim).collect();
        ensure!(f.len() == 8, "short ExHibit shortcut entry key{index:03}");
        let n = |i: usize| int(f[i]);
        let key = u8::try_from(n(0)).context("unsupported ExHibit flick or long-press shortcut")?;
        let mask = n(1);
        ensure!(mask & !0x87 == 0, "unsupported ExHibit shortcut mask");
        let text = trim(f[7].split(|b| *b == b';').next().unwrap_or_default());
        out.push(Define {
            clear: false,
            binding: Binding {
                key,
                action: n(2),
                allowed: (mask & 7) as u8,
                args: [n(3), n(4), n(5), n(6)],
                parameter: (text != b"NULL" && !text.is_empty())
                    .then(|| String::from_utf8_lossy(text).into_owned()),
            },
        });
        index += 1;
    }
    Ok((flags, out))
}

#[derive(Default, Serialize)]
pub(super) struct Catalog {
    keys: BTreeMap<u8, Binding>,
    right: Option<Binding>,
    legacy_key_slots: Option<[i32; 4]>,
}
impl Catalog {
    /// clearShortcut followed by the file's bindings.
    pub fn replace(&mut self, definitions: Vec<Define>) {
        *self = Self::default();
        for definition in definitions {
            self.define(definition);
        }
    }

    pub fn define(&mut self, definition: Define) {
        if definition.clear {
            self.keys.clear();
            self.legacy_key_slots = Some([-1; 4]);
        }
        if definition.binding.key == 2 {
            self.right = Some(definition.binding);
        } else {
            self.keys.insert(definition.binding.key, definition.binding);
        }
    }

    #[cfg(test)]
    pub fn ordinary_count(&self) -> usize {
        self.keys.len()
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[test]
    fn shortcut_file_binds_until_the_first_missing_key() -> Result<()> {
        let (flags, defs) = parse_file(
            b"; c\ninit=1\nkeys=-1\nflags=0x0002\nkey000=0x1B,0x03,120, 17,0,0,0,NULL\n\
              key001=0x02,0x03,162, 0,0,0,0,NULL   \nkey003=0x41,0x03,143,0,0,0,0,NULL\n",
        )?;
        assert_eq!(flags, 2);
        assert_eq!(defs.len(), 2);
        assert_eq!(defs[0].binding, Binding { key: 0x1b, action: 120, allowed: 3, args: [17, 0, 0, 0], parameter: None });
        let mut catalog = Catalog::default();
        catalog.replace(defs);
        assert_eq!(catalog.ordinary_count(), 1);
        assert!(catalog.right.is_some());
        Ok(())
    }
}
