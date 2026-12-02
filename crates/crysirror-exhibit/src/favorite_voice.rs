// SPDX-License-Identifier: MPL-2.0
//! Favorite-voice settings and saved catalog of the late residents
//! (`RetouchSystem::action288`, Vol. 1 RVA 0x13cb50, Vol. 2 0x13cc20).
//!
//! Mode 0 constructs the settings object once (0x34 bytes at
//! `this+0x9d18`, constructor RVA 0x113510): it reads
//! `res\c\favoriteVoice.settings.rnf` (loader 0x198ca0) with the native
//! defaults `folder=userdata\favorite\`, `quantity=0`, `flags=0`,
//! `unregisteredMessage=unregistered` and an empty `registeredMessage`,
//! clamps `quantity` to 256 and allocates that many 32-byte entries
//! (0x113470: voice −2, id −1, two empty strings). When the folder exists
//! its `favoriteVoice.rnf` supplies `item0`… (0x1d6440/0x1d6360: four
//! comma fields, blanks and tabs trimmed); otherwise the original creates
//! the folder. Here the folder belongs to the save mount and is created by
//! the first catalog write, as an empty directory is not observable.
use anyhow::{Result, bail};
use crysirror_core::path::{Mount, VfsPath};

pub const SETTINGS: &str = "res/c/favoriteVoice.settings.rnf";

/// One `RetouchSystem::action288` call: `288,result,mode,a,b,c,text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub mode: i32,
    pub a: i32,
    pub b: i32,
    pub c: i32,
}

impl Call {
    pub fn parse<'a>(mut fields: impl Iterator<Item = &'a [u8]>) -> Result<Call> {
        let _result = fields.next();
        let mut n = || -> Result<i32> {
            let f = fields.next().unwrap_or_default();
            if f.is_empty() {
                return Ok(0);
            }
            // The late calcExpression is not ported; admit scalar integers.
            match std::str::from_utf8(f).ok().and_then(|s| s.parse::<i32>().ok()) {
                Some(v) => Ok(v),
                None if f.starts_with(b"0x") => Ok(crate::native_numbers::integer2011(f)),
                None => bail!("unverified ExHibit action 288 expression"),
            }
        };
        Ok(Call { mode: n()?, a: n()?, b: n()?, c: n()? })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub voice: i32,
    pub id: i32,
    pub first: Vec<u8>,
    pub second: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub folder: Vec<u8>,
    pub flags: i32,
    pub unregistered: Vec<u8>,
    pub registered: Vec<u8>,
    pub entries: Vec<Entry>,
}

/// `key=value` lines of an RNF text resource; `;` starts a comment line.
pub(super) fn rnf(bytes: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut rv = Vec::new();
    for line in bytes.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.first() == Some(&b';') {
            continue;
        }
        if let Some(eq) = line.iter().position(|b| *b == b'=') {
            rv.push((&line[..eq], &line[eq + 1..]));
        }
    }
    rv
}

pub(super) fn get<'a>(map: &[(&[u8], &'a [u8])], key: &str) -> Option<&'a [u8]> {
    map.iter().rev().find(|(k, _)| *k == key.as_bytes()).map(|(_, v)| *v)
}

pub(super) fn int(v: &[u8]) -> i32 {
    let s = std::str::from_utf8(v).unwrap_or_default().trim();
    let (digits, radix) = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => (h, 16),
        None => (s, 10),
    };
    i64::from_str_radix(digits, radix).map_or(0, |v| v as i32)
}

pub(super) fn trim(v: &[u8]) -> &[u8] {
    let s = v.iter().position(|b| !matches!(b, b' ' | b'\t')).unwrap_or(v.len());
    let e = v.iter().rposition(|b| !matches!(b, b' ' | b'\t')).map_or(s, |e| e + 1);
    &v[s..e.max(s)]
}

impl Settings {
    /// The settings resource (absent: the native defaults).
    pub fn parse(bytes: Option<&[u8]>) -> Settings {
        let map = bytes.map(rnf).unwrap_or_default();
        let quantity = get(&map, "quantity").map_or(0, int).min(256);
        Settings {
            folder: get(&map, "folder").unwrap_or(br"userdata\favorite\").to_vec(),
            flags: get(&map, "flags").map_or(0, int),
            unregistered: get(&map, "unregisteredMessage").unwrap_or(b"unregistered").to_vec(),
            registered: get(&map, "registeredMessage").unwrap_or_default().to_vec(),
            entries: (0..quantity.max(0))
                .map(|_| Entry { voice: -2, id: -1, ..Entry::default() })
                .collect(),
        }
    }

    /// The saved catalog in the folder, `<folder>favoriteVoice.rnf`.
    pub fn catalog_path(&self) -> Result<VfsPath> {
        let folder = String::from_utf8_lossy(&self.folder).replace('\\', "/");
        let path = format!("{}/favoriteVoice.rnf", folder.trim_matches('/'));
        Ok(VfsPath::new(Mount::Save, &path)?)
    }

    /// Fills every entry from `item<i>`; missing items keep their defaults.
    pub fn load_catalog(&mut self, bytes: &[u8]) {
        let map = rnf(bytes);
        for (i, entry) in self.entries.iter_mut().enumerate() {
            let Some(v) = get(&map, &format!("item{i}")) else { continue };
            let mut f = v.splitn(4, |b| *b == b',').map(trim);
            entry.voice = f.next().map_or(0, int);
            entry.id = f.next().map_or(0, int);
            entry.first = f.next().unwrap_or_default().to_vec();
            entry.second = f.next().unwrap_or_default().to_vec();
        }
    }
}

/// Mode 0 needs to load when no settings object exists yet; a second
/// mode-0 call with `a == 1` reloads (0x1e3930), not yet implemented.
pub fn needs_load(call: &Call, current: Option<&Settings>) -> Result<bool> {
    match (call.mode, current) {
        (0, None) => Ok(true),
        (0, Some(_)) if call.a != 1 => Ok(false),
        (mode, _) => bail!("unsupported ExHibit action 288 mode {mode} (a={})", call.a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_settings_and_native_defaults() {
        let bytes = b";flags=0x0101\t\t; comment\nflags=0x0001\nfolder=userdata\\favorite\\\nquantity=90\nunregisteredMessage=\x96\xa2\x93\x6f\x98\x5e\nregisteredMessage=\x90\xdd\x92\xe8\x8d\xcf\n\n";
        let s = Settings::parse(Some(bytes));
        assert_eq!(s.flags, 1);
        assert_eq!(s.entries.len(), 90);
        assert_eq!(s.entries[0], Entry { voice: -2, id: -1, ..Entry::default() });
        assert_eq!(s.unregistered, b"\x96\xa2\x93\x6f\x98\x5e");
        assert_eq!(s.catalog_path().unwrap(), VfsPath::new(Mount::Save, "userdata/favorite/favoriteVoice.rnf").unwrap());

        let d = Settings::parse(None);
        assert_eq!((d.flags, d.entries.len()), (0, 0));
        assert_eq!(d.folder, br"userdata\favorite\");
        assert_eq!(d.unregistered, b"unregistered");
        assert!(d.registered.is_empty());
        assert_eq!(Settings::parse(Some(b"quantity=999\n")).entries.len(), 256);
    }

    #[test]
    fn catalog_items_fill_their_entries() {
        let mut s = Settings::parse(Some(b"quantity=3\n"));
        s.load_catalog(b"item0= 12 ,\t7,a.ogg , label\nitem2=5,1,x,y\nitem9=1,1,z,z\n");
        assert_eq!(s.entries[0], Entry { voice: 12, id: 7, first: b"a.ogg".to_vec(), second: b"label".to_vec() });
        assert_eq!(s.entries[1].voice, -2);
        assert_eq!(s.entries[2].voice, 5);
    }

    #[test]
    fn mode_zero_loads_once_and_other_modes_are_explicit() {
        let call = |mode, a| Call { mode, a, b: 0, c: 0 };
        let s = Settings::parse(None);
        assert!(needs_load(&call(0, 0), None).unwrap());
        assert!(!needs_load(&call(0, 0), Some(&s)).unwrap());
        assert!(needs_load(&call(0, 1), Some(&s)).is_err());
        assert!(needs_load(&call(1, 0), Some(&s)).is_err());
        assert_eq!(
            Call::parse(b"-1,0,0,0,0,*".split(|b| *b == b',')).unwrap(),
            call(0, 0)
        );
    }
}
