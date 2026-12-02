// SPDX-License-Identifier: MPL-2.0
//! The framework scripts each release ships inside its runtime, packed
//! from the upstream tags by `tools/cocos2d_scripts.py` (MIT, see
//! SOURCE.md): Lua (`Cocos2d.lua`, `Cocos2dConstants.lua`, `extern.lua`,
//! the deprecation shims, the 3.x `cocos` framework) and JSB (`script/`:
//! `jsb_boot.js`, `jsb.js`, `jsb_cocos2d.js`, the create/property APIs,
//! ccui, studio, extension, chipmunk and spine glue). A game package that
//! relies on the engine copy finds them behind its own files.
use std::collections::BTreeMap;
use std::io::Read;
use std::sync::{Arc, OnceLock};

type Pack = BTreeMap<String, Vec<(String, Arc<[u8]>)>>;

fn pack(binding: crate::profile::Binding) -> &'static Pack {
    static LUA: OnceLock<Pack> = OnceLock::new();
    static JSB: OnceLock<Pack> = OnceLock::new();
    match binding {
        crate::profile::Binding::Jsb | crate::profile::Binding::Html5 => JSB.get_or_init(|| parse(include_bytes!("../scripts/jsb.pack"))),
        _ => LUA.get_or_init(|| parse(include_bytes!("../scripts/lua.pack"))),
    }
}

fn parse(packed: &[u8]) -> Pack {
    {
        let mut raw = Vec::new();
        let ok = flate2::read::ZlibDecoder::new(packed).read_to_end(&mut raw).is_ok();
        let mut out = Pack::new();
        if !ok || !raw.starts_with(b"CCLS1\n") {
            return out;
        }
        let u32_at = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let mut at = 6;
        let Some(ilen) = u32_at(at) else { return out };
        at += 4;
        let index = String::from_utf8_lossy(&raw[at..at + ilen]).into_owned();
        at += ilen;
        let Some(count) = u32_at(at) else { return out };
        at += 4;
        let mut blobs: Vec<Arc<[u8]>> = Vec::with_capacity(count);
        for _ in 0..count {
            let Some(len) = u32_at(at) else { return out };
            at += 4;
            blobs.push(Arc::from(&raw[at..at + len]));
            at += len;
        }
        let mut tag = String::new();
        for line in index.lines() {
            let Some((a, b)) = line.split_once('\t') else { continue };
            if a == "T" {
                tag = b.to_owned();
                out.entry(tag.clone()).or_default();
            } else if let (Ok(i), Some(list)) = (b.parse::<usize>(), out.get_mut(&tag))
                && let Some(blob) = blobs.get(i)
            {
                list.push((a.to_owned(), blob.clone()));
            }
        }
        out
    }
}

/// The scripts of release `tag`, or of the newest earlier release that
/// ships them (`version` orders the releases).
pub fn for_release(tag: &str, version: &[u16]) -> Vec<(String, Arc<[u8]>)> {
    for_binding(crate::profile::Binding::Lua, tag, version)
}

/// As `for_release`, from the pack of `binding` (JSB for jsb/html5).
pub fn for_binding(binding: crate::profile::Binding, tag: &str, version: &[u16]) -> Vec<(String, Arc<[u8]>)> {
    let p = pack(binding);
    if let Some(list) = p.get(tag) {
        return list.clone();
    }
    let parse = |t: &str| -> Vec<u16> {
        t.rsplit(['-', 'v']).next().unwrap_or("").split('.').filter_map(|x| x.parse().ok()).collect()
    };
    p.iter().filter(|(t, _)| parse(t).as_slice() <= version).max_by(|a, b| parse(a.0).cmp(&parse(b.0))).map(|(_, l)| l.clone()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn packed_scripts_cover_each_generation() {
        let s32 = super::for_release("cocos2d-x-3.2", &[3, 2]);
        assert!(s32.iter().any(|(p, _)| p == "Cocos2dConstants.lua"));
        let s226 = super::for_release("cocos2d-x-2.2.6", &[2, 2, 6]);
        assert!(s226.iter().any(|(p, _)| p == "Cocos2d.lua"));
        let s317 = super::for_release("cocos2d-x-3.17.2", &[3, 17, 2]);
        assert!(s317.iter().any(|(p, _)| p == "init.lua"));
        let j = super::for_binding(crate::profile::Binding::Jsb, "Cocos2d-JS-v3.6.1", &[3, 6, 1]);
        assert!(j.iter().any(|(p, _)| p == "script/jsb_boot.js") && j.iter().any(|(p, _)| p == "script/jsb.js"));
    }
}
