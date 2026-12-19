// SPDX-License-Identifier: MPL-2.0
//! Dialogue (`vox.bin`, the `say` natives): `vox-info` records name the
//! speech lines of `sound1/speech/<language>.psarc` (`<line>.xvag`).
//!
//! `vox-info` (0x30 bytes): +0x00 id, +0x18 the default speaker, +0x20
//! track count, +0x24 tracks. A track (16 bytes) is `{speaker character,
//! flags, line count, lines}`; its key is a character (`drake`,
//! `soldier-a`, …) or `any`. A line (24 bytes) is `{name, 0, 0, flags, id,
//! flags}`. The PPU resolves the record through the speaker's vox
//! controller (event 0x13011B9C, `sub_81FFC`).
use crate::dc::{Dc, sid};
use anyhow::{Result, ensure};
use std::collections::HashMap;

const TRACK_ANY: u32 = 0x80e0_56d1;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub speaker: u32,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vox {
    pub speaker: u32,
    pub tracks: Vec<Track>,
    /// The UC1 namespace IDs are kept distinct; neither the animation nor
    /// caption names are alternate spellings of the audio file.
    pub uc1_line: Option<Uc1LineIds>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uc1LineIds {
    pub audio: u32,
    pub animation: Option<u32>,
    pub subtitle: Option<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct VoxTable {
    pub vox: HashMap<u32, Vox>,
}

impl VoxTable {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        dc.load(sid("vox"), bytes)?;
        Self::from_module(&dc, sid("vox"))
    }

    /// Resolve the resident relocated entries; a sync replaces the previous
    /// snapshot, including removal of entries no longer present.
    pub fn from_module(dc: &Dc, module: u32) -> Result<Self> {
        let kind = sid("vox-info");
        let mut vox = HashMap::new();
        let Some(module)=dc.modules.iter().find(|m| m.name==module) else { return Ok(Self::default()); };
        for &(name, at) in &module.entries {
            if dc.mem.type_of(at).ok() != Some(kind) {
                continue;
            }
            if dc.uc1 {
                if let Some(voice) = uc1_single_line(dc, module, name, at)? {
                    ensure!(vox.insert(name, voice).is_none(), "duplicate UC1 voice");
                }
                continue;
            }
            let (count, tracks) = (dc.mem.u32(at + 0x20)?, dc.mem.u32(at + 0x24)?);
            ensure!(count <= 256, "vox track count");
            let mut out = Vec::with_capacity(count as usize);
            for t in 0..count {
                let r = tracks + 16 * t;
                let (n, lines) = (dc.mem.u32(r + 8)?, dc.mem.u32(r + 12)?);
                ensure!(n <= 4096, "vox line count");
                let mut names = Vec::with_capacity(n as usize);
                for l in 0..n {
                    let p = dc.mem.u32(lines + 24 * l)?;
                    if p != 0 {
                        let s = dc.mem.cstr(p)?;
                        if !s.is_empty() {
                            names.push(s);
                        }
                    }
                }
                out.push(Track { speaker: dc.mem.u32(r)?, lines: names });
            }
            vox.insert(name, Vox { speaker: dc.mem.u32(at + 0x18)?, tracks: out, uc1_line: None });
        }
        Ok(Self { vox })
    }

    /// UC1's admitted one-track/one-line profiles must have a mounted
    /// stream before speech can report success or bind an IGC receipt.
    pub(crate) fn retain_uc1_mounted_streams(&mut self, mut present: impl FnMut(&str) -> bool) {
        self.vox.retain(|_, voice| {
            matches!(voice.tracks.as_slice(), [track]
                if track.speaker == TRACK_ANY
                    && matches!(track.lines.as_slice(), [key] if present(key)))
        });
    }

    /// The line `speaker` says for `id`: the speaker's own track, else
    /// `any`, else the first; `pick` selects among its lines (the native
    /// selection rule is not decoded).
    pub fn line(&self, id: u32, speakers: &[u32], pick: u32) -> Option<&str> {
        let lines = self.track_lines(id, speakers)?;
        Some(&lines[pick as usize % lines.len()])
    }
    /// The variants available to one speaker, including the original
    /// character/default fallback. Preloading does not choose a variant.
    pub fn track_lines(&self, id: u32, speakers: &[u32]) -> Option<&[String]> {
        let v = self.vox.get(&id)?;
        let track = speakers.iter().find_map(|s| v.tracks.iter().find(|t| t.speaker == *s && !t.lines.is_empty()))
            .or_else(|| v.tracks.iter().find(|t| t.speaker == TRACK_ANY && !t.lines.is_empty()))
            .or_else(|| v.tracks.iter().find(|t| !t.lines.is_empty()))?;
        Some(&track.lines)
    }
}

/// UC1 uses a 24-byte track (speaker text/hash, style, gain, count,
/// pointer), not the UC2 16-byte track. Its 24-byte line carries three
/// name/hash pairs: the first keys audio (PPU 1E0348..1E0360),
/// the second names animation, the third keys the localized text table
/// (PPU 1E0798..1E08BC traces each in that order). These are independent.
/// This only admits a single line on a single `any` track; repeat rules,
/// mixing/variant choice, facial animation and caption display are separate.
fn uc1_single_line(dc: &Dc, module: &crate::dc::Module, id: u32, at: u32) -> Result<Option<Vox>> {
    let mem = &dc.mem;
    let within = |at: u32, bytes: u32| at.checked_sub(module.base)
        .and_then(|start| start.checked_add(bytes)).is_some_and(|end| end <= module.len);
    ensure!(within(at, 0x2c), "UC1 voice header outside module");
    if mem.u32(at + 4)? != id || mem.u32(at + 8)? != 7 || mem.u32(at + 0xc)? != 0
        || mem.u32(at + 0x10)? != 1f32.to_bits() || mem.u32(at + 0x1c)? != 0
        || mem.u32(at + 0x20)? != 1 {
        return Ok(None);
    }
    let track = mem.u32(at + 0x24)?;
    ensure!(within(track, 24), "UC1 voice track outside module");
    if mem.u32(track + 4)? != TRACK_ANY || mem.u32(track + 8)? != 4
        || mem.u32(track + 12)? != 1f32.to_bits() || mem.u32(track + 16)? != 1 {
        return Ok(None);
    }
    let speaker = mem.u32(track)?;
    ensure!(within(speaker, 4) && mem.cstr(speaker)? == "any", "invalid UC1 wildcard voice track");
    let line = mem.u32(track + 20)?;
    ensure!(within(line, 24), "UC1 voice line outside module");
    let mut ids = [None; 3];
    let mut audio = None;
    for (i, slot) in ids.iter_mut().enumerate() {
        let pair = line + 8 * i as u32;
        let (address, hash) = (mem.u32(pair)?, mem.u32(pair + 4)?);
        if address == 0 && hash == 0 { continue; }
        ensure!(within(address, 1), "UC1 voice name outside module");
        let name = mem.cstr(address)?;
        if name.is_empty() && hash == 0 { continue; }
        if name.is_empty() || name.len() > 256 || !within(address, name.len() as u32 + 1)
            || sid(&name) != hash || hash == 0 {
            return Ok(None);
        }
        *slot = Some(hash);
        if i == 0 {
            // Only the sound name is canonicalized into an archive key.
            if name.len() > 96 || !name.bytes().all(|byte|
                byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-') {
                return Ok(None);
            }
            audio = Some(name.to_ascii_lowercase().replace('_', "-"));
        }
    }
    let [Some(audio_id), animation, subtitle] = ids else { return Ok(None); };
    let Some(audio) = audio else { return Ok(None); };
    Ok(Some(Vox {
        speaker: mem.u32(at + 0x18)?,
        tracks: vec![Track { speaker: TRACK_ANY, lines: vec![audio] }],
        uc1_line: Some(Uc1LineIds { audio: audio_id, animation, subtitle }),
    }))
}

/// Result of a script wait-say submission. Non-NPC actors retain their
/// existing path until their own original voice controller is audited.
pub enum SpeechStart {
    Unavailable,
    Legacy,
    Receipt(SpeechReceipt),
}

/// One authored script track waits on one accepted delivery, not whichever
/// dialogue the role currently names. No ID registry survives the track.
#[derive(Clone, Debug)]
pub struct SpeechReceipt(std::sync::Arc<std::sync::atomic::AtomicU8>);

impl PartialEq for SpeechReceipt {
    fn eq(&self, other: &Self) -> bool { std::sync::Arc::ptr_eq(&self.0, &other.0) }
}

/// Owned only by the queue or actual transport. Dropping it retires the
/// original receipt (stop/replacement/EOF), never a newly issued wait.
pub(crate) struct SpeechDelivery(SpeechReceipt);

impl SpeechReceipt {
    const PENDING: u8 = 0;
    const RETIRED: u8 = 1;
    const NOT_ADMITTED: u8 = 2;
    pub(crate) fn pair() -> (Self, SpeechDelivery) {
        let receipt = Self(std::sync::Arc::new(std::sync::atomic::AtomicU8::new(Self::PENDING)));
        (receipt.clone(), SpeechDelivery(receipt))
    }
    pub(crate) fn done(&self, now: f64, not_played_until: f64) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        match self.0.load(Relaxed) {
            Self::RETIRED => true,
            Self::NOT_ADMITTED => now >= not_played_until,
            _ => false,
        }
    }
}

impl SpeechDelivery {
    pub(crate) fn not_admitted(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        self.0.0.store(SpeechReceipt::NOT_ADMITTED, Relaxed);
    }
}

impl Drop for SpeechDelivery {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        let _ = self.0.0.compare_exchange(SpeechReceipt::PENDING, SpeechReceipt::RETIRED, Relaxed, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A module with one `vox-info` whose `drake` and `any` tracks name
    /// lines.
    fn module() -> Vec<u8> {
        let mut d = vec![0u8; 0x200];
        let w = |d: &mut Vec<u8>, at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_be_bytes());
        let mut fix = Vec::new();
        w(&mut d, 0, u32::from_be_bytes(*b"DC00"));
        w(&mut d, 4, 1);
        w(&mut d, 8, 0x200);
        // Root script-file at 0x24 (type at 0x20): one entry.
        w(&mut d, 0x10, 0x24);
        fix.push(0x10);
        w(&mut d, 0x20, crate::dc::TYPE_SCRIPT_FILE);
        w(&mut d, 0x28, 1);
        w(&mut d, 0x2c, 0xabcd);
        w(&mut d, 0x30, 0x44);
        fix.push(0x30);
        // vox-info at 0x44.
        w(&mut d, 0x40, sid("vox-info"));
        w(&mut d, 0x44, 0xabcd);
        w(&mut d, 0x64, 2);
        w(&mut d, 0x68, 0x80);
        fix.push(0x68);
        // Tracks at 0x80: drake (1 line at 0xc0), any (2 lines at 0xe0).
        for (k, (who, n, lines)) in [(sid("drake"), 1, 0xc0), (TRACK_ANY, 2, 0xe0)].into_iter().enumerate() {
            w(&mut d, 0x80 + 16 * k, who);
            w(&mut d, 0x88 + 16 * k, n);
            w(&mut d, 0x8c + 16 * k, lines);
            fix.push(0x8c + 16 * k);
        }
        for (at, text) in [(0xc0, 0x140), (0xe0, 0x160), (0xf8, 0x180)] {
            w(&mut d, at, text);
            fix.push(at);
        }
        for (at, text) in [(0x140, "drk-line-001"), (0x160, "any-line-a"), (0x180, "any-line-b")] {
            d[at..at + text.len()].copy_from_slice(text.as_bytes());
        }
        d.extend((fix.len() as u32).to_be_bytes());
        for f in fix {
            d.extend((f as u32).to_be_bytes());
        }
        d
    }

    #[test]
    fn speaker_track_then_any() {
        let t = VoxTable::parse(&module()).unwrap();
        assert_eq!(t.line(0xabcd, &[sid("drake")], 0), Some("drk-line-001"));
        assert_eq!(t.line(0xabcd, &[sid("elena")], 0), Some("any-line-a"));
        assert_eq!(t.line(0xabcd, &[], 1), Some("any-line-b"));
        assert_eq!(t.line(0x1234, &[], 0), None);
    }
}
