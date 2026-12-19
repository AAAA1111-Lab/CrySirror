// SPDX-License-Identifier: MPL-2.0
//! Movie cue sidecars and BCUS98103 voiced-caption receipts.
//! Movie rows index the actual decoded picture, not elapsed time.

use crate::{Strings, dc::sid, menu_font::MenuFont};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::HashMap;

pub(crate) const LAYER: u32 = 0x4e44_0006;
// BCUS98103 FBEC4..FBF50 uses the four authored intro quotation IDs.
const UC1_FORCED: [u32; 4] = [0x9090_0bfa, 0x9dd3_2d23, 0x9912_3094, 0xf0e7_b994];
const UC2_FORCED: [u32; 4] = [0x3b00_1698, 0x0e27_d595, 0x0ae6_c822, 0xfa36_f9f1];

/// Read-only observer of decoded UC1 VOX source publication. These
/// receipts neither own audio nor originate a mixer request.
#[derive(Default)]
pub(crate) struct Uc1VoiceCaptions {
    pending: HashMap<u32, (u64, Option<u32>)>,
    live: HashMap<u32, u32>,
    last: Option<(u32, i64)>,
}

impl Uc1VoiceCaptions {
    pub(crate) fn pending(&mut self, channel: u32, ticket: u64, id: Option<u32>) {
        self.pending.insert(channel, (ticket, id));
    }

    pub(crate) fn preparation(&mut self, channel: u32, ticket: u64, ready: bool) {
        let Some(&(expected, id)) = self.pending.get(&channel) else { return; };
        if expected != ticket { return; }
        self.pending.remove(&channel);
        if !ready { return; } // Failed replacement did not retire the old source.
        if let Some(id) = id {
            self.live.insert(channel, id);
        } else {
            self.live.remove(&channel);
        }
    }

    pub(crate) fn stop(&mut self, channel: u32) {
        self.pending.remove(&channel);
        self.live.remove(&channel);
    }

    pub(crate) fn observe(&mut self, mut playing: impl FnMut(u32) -> Option<bool>) {
        self.live.retain(|&channel, _| playing(channel) != Some(false));
    }

    pub(crate) fn selected(&mut self, tick: i64) -> Option<u32> {
        // 1E21C0 scans the native physical slots. The host channels are
        // scoped to actor owners, not those slot numbers. Admit only an
        // unambiguous selection until multi-slot mapping is decoded.
        let mut ids = self.live.values().copied();
        if let Some(id) = ids.next() {
            if ids.any(|other| id != other) { return None; }
            if self.last.is_none_or(|(previous, _)| previous != id) {
                self.last = Some((id, tick));
            }
        } else if self.last.is_some_and(|(_, chosen)| tick.saturating_sub(chosen) >= 1200) {
            // 1E1E94..1E1EB4 uses the original 300-Hz audio clock from
            // 4F078, measuring from choice time, not from source EOF.
            self.last = None;
        }
        self.last.map(|(id, _)| id)
    }
}

#[derive(Default)]
struct Uc1CaptionGate {
    now: i64,
    message: bool,
    blocked_at: Option<i64>,
}

impl Uc1CaptionGate {
    /// The original 4A6E0 callback (registered at 4F078 with 300 Hz)
    /// reads the identical audio tick +0x68 as 1C7D10/1C7F60.
    fn update(&mut self, message: bool, now: i64) -> bool {
        let before = self.now;
        self.now = now;
        let changed = std::mem::replace(&mut self.message, message) != message;
        changed || self.blocked_at.is_some_and(|blocked_at| {
            now < blocked_at
                || (before.saturating_sub(blocked_at) < 600 && now.saturating_sub(blocked_at) >= 600)
        })
    }

    fn choose(&mut self, id: Option<u32>) -> Option<u32> {
        let id = id?;
        if let Some(blocked_at) = self.blocked_at {
            if self.now < blocked_at {
                // Native 1C7D1C–1C7D28 clears a future receipt on rewind.
                self.blocked_at = None;
            } else if self.now.saturating_sub(blocked_at) < 600 {
                // The 1C7DA0 holdoff is checked BEFORE DrawMessage's
                // occupancy at 1C7DB0. A held overlay does not renew the
                // timestamp each frame, but can renew it at expiry.
                return None;
            }
        }
        if self.message {
            self.blocked_at = (self.now != 0).then_some(self.now);
            None
        } else {
            Some(id)
        }
    }
}

#[derive(Clone, Copy)]
struct Cue {
    id: u32,
    start: i16,
    end: i16,
}

#[derive(Default)]
pub(crate) struct MovieCaptions {
    tracks: HashMap<String, Vec<Cue>>,
    text: HashMap<u32, String>,
    active: String,
    uc1: bool,
    flags: u32,
    // 171A68 → 171A20 initializes the shared switch off, not demo-reset-defaults.
    enabled: bool,
    // A selected ID does not imply a layer: the source may intentionally
    // be whitespace in this locale, or the font may lack glyphs.
    selected_id: Option<u32>,
    layer_live: bool,
    uc1_gate: Uc1CaptionGate,
    uc1_picture: Option<u64>,
    uc1_caption_center: Option<i32>,
    uc1_caption_japanese: bool,
}

impl MovieCaptions {
    /// DB850: preserve authored order including overlaps and late early-frame rows.
    pub fn parse(sidecar: &[u8], catalog: &[u8]) -> Result<Self> {
        Self::parse_title(sidecar, catalog, false)
    }

    pub(crate) fn parse_uc1(sidecar: &[u8], catalog: &[u8]) -> Result<Self> {
        Self::parse_title(sidecar, catalog, true)
    }

    fn parse_title(sidecar: &[u8], catalog: &[u8], uc1: bool) -> Result<Self> {
        ensure!(sidecar.len() <= 1 << 20, "oversize movie cue sheet");
        let strings = Strings::parse(catalog)?;
        let mut result = Self {
            uc1,
            ..Self::default()
        };
        let mut current: Option<&mut Vec<Cue>> = None;
        let mut text_bytes = 0;
        for line in std::str::from_utf8(sidecar)?.lines() {
            let mut fields = line.split_ascii_whitespace();
            let Some(key) = fields.next() else { continue };
            let second = fields.next().context("incomplete movie cue")?;
            if key == "movie" {
                ensure!(fields.next().is_none(), "bad movie name");
                current = Some(result.tracks.entry(second.into()).or_default());
                continue;
            }
            let id = sid(key);
            let start: i16 = second.parse()?;
            let end: i16 = fields.next().context("missing movie cue end")?.parse()?;
            ensure!(
                start >= 0 && end >= 0 && (uc1 || start < end) && fields.next().is_none(),
                "invalid movie cue"
            );
            // The retail UC1 sheet includes the inert row
            // 01C_01D_02A_SEQUENCE_55 (1694,1665). Keep its place in
            // authored order; the half-open interval can never select it.
            current
                .as_deref_mut()
                .context("cue without movie")?
                .push(Cue { id, start, end });
            if let std::collections::hash_map::Entry::Vacant(entry) = result.text.entry(id)
                && let Some(label) = strings.get(id)
            {
                text_bytes += label.len();
                ensure!(
                    text_bytes <= 8 << 20 && label.len() <= 4096,
                    "oversize movie text"
                );
                entry.insert(label.into());
            }
        }
        if uc1 {
            // Gameplay VOX labels come from this same stock catalog but
            // are not necessarily mentioned in the movie sidecar.
            for &(id, label) in strings.entries() {
                if let std::collections::hash_map::Entry::Vacant(entry) = result.text.entry(id) {
                    text_bytes += label.len();
                    ensure!(text_bytes <= 8 << 20 && label.len() <= 4096, "oversize UC1 subtitle text");
                    entry.insert(label.into());
                }
            }
        }
        Ok(result)
    }

    pub(crate) fn set_uc1_display(&mut self, config: &[u8], height: u32) {
        if self.uc1 {
            self.uc1_caption_center = uc1_caption_center(config, height);
        }
    }

    pub(crate) fn set_uc1_caption_locale(&mut self, language: u32) {
        // 1C7DE8 reads the original slot-3 selector index. Its ID 8
        // rotates to the 0.9 glyph scale at 1C7F94. Catalogue 11 maps to
        // that selector; 0.8 is the other region-independent draw path.
        self.uc1_caption_japanese = self.uc1 && language == 11;
    }

    pub fn start(&mut self, name: &str, flags: u32) {
        self.active.clear();
        self.active.push_str(name);
        self.flags = flags;
        self.uc1_picture = None;
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// 430AC8 provides the same switch for PAGE_PAUSE_MOVIE and playback.
    pub fn set_enabled(&mut self, value: bool) {
        self.enabled = value;
    }

    /// DB004..DB024, DB6DC..DB710: rising physical 0x40 (Square, not
    /// the internal adapter mask 0x40), unless the movie blocks the change.
    pub fn square_pressed(&mut self) -> bool {
        if self.flags & 4 != 0 || !self.tracks.contains_key(&self.active) {
            return false;
        }
        self.enabled = !self.enabled;
        true
    }

    fn forced(&self, id: u32) -> bool {
        let list = if self.uc1 { &UC1_FORCED } else { &UC2_FORCED };
        list.contains(&id)
    }

    /// DB028..DB0EC calls 171678 for each qualifying row into a *single*
    /// slot. A later regular row can replace a mandatory one. The draw gate
    /// 171688 then checks the switch or forced bit again (not movie bit 2).
    fn selected(&self, picture: u64) -> Option<u32> {
        let rows = self.tracks.get(&self.active)?;
        // Unlike UC2, BCUS98103 FBE90..FBEAC gates the entire row
        // scan, even for a forced quote. The later draw gate 1C7CD0
        // consults the switch and the selected row's forced bit.
        let scan_enabled = self.enabled || self.flags & 2 != 0;
        if self.uc1 && !scan_enabled {
            return None;
        }
        rows.iter()
            .rev()
            .find(|cue| {
                (cue.start as u64..cue.end as u64).contains(&picture)
                    && (scan_enabled || self.forced(cue.id))
            })
            .map(|cue| cue.id)
    }

    fn visible(&self, picture: u64) -> Option<u32> {
        self.selected(picture)
            .filter(|id| self.enabled || self.forced(*id))
    }

    /// BCUS98103 1C7DB0 consults F4500 before caption composition.
    /// DrawMessage F4F14 sets this latch only after admitting its own
    /// row. Clear our existing layer on admission, including when the
    /// picture transport has not published a new frame yet.
    pub(crate) fn message_drawn(&mut self, blocked: bool, tick: i64, font: &MenuFont, layers: &mut Vec<Value>) {
        if self.uc1 && self.uc1_gate.update(blocked, tick)
            && let Some(picture) = self.uc1_picture
            && let Some(op) = self.present(picture, font)
        {
            // No need to wait for the video transport to publish another
            // picture when the composed frame itself changed eligibility.
            layers.push(op);
        }
    }

    pub(crate) fn present_at(&mut self, picture: u64, tick: i64, font: &MenuFont) -> Option<Value> {
        if self.uc1 {
            // While an early movie covers package loading, video can
            // publish before the simulation/HUD step. The audio clock
            // still reaches this real presentation boundary.
            let blocked = self.uc1_gate.message;
            self.uc1_gate.update(blocked, tick);
        }
        self.present(picture, font)
    }

    pub fn present(&mut self, picture: u64, font: &MenuFont) -> Option<Value> {
        let mut id = self.visible(picture);
        if self.uc1 {
            self.uc1_picture = Some(picture);
            id = self.uc1_gate.choose(id);
        }
        self.compose(id, Some(picture), font)
    }

    pub(crate) fn present_uc1_voice(
        &mut self, id: Option<u32>, movie_sound_owned: bool, font: &MenuFont,
    ) -> Option<Value> {
        if !self.uc1 || !self.active.is_empty() { return None; }
        // 1E2040..1E205C suppresses VOX submission while the movie
        // owns its companion handle, and never sets the force bit.
        let id = id.filter(|_| self.enabled && !movie_sound_owned);
        let id = self.uc1_gate.choose(id);
        self.compose(id, None, font)
    }

    fn compose(&mut self, id: Option<u32>, picture: Option<u64>, font: &MenuFont) -> Option<Value> {
        if id == self.selected_id {
            return None;
        }
        self.selected_id = id;
        // Whitespace is intentional (e.g. the English quotation already in
        // the opening film); never substitute an ID, another locale or prose.
        let layer = id
            .and_then(|i| self.text.get(&i))
            .filter(|s| !s.trim().is_empty())
            .and_then(|line| {
                if self.uc1 {
                    let scale = if self.uc1_caption_japanese { 0.9 } else { 0.8 };
                    font.movie_caption_at(LAYER, line, self.uc1_caption_center.unwrap_or(620), scale)
                } else {
                    font.movie_caption(LAYER, line)
                }
            });
        if let Some(picture) = picture
            && std::env::var_os("ND_TRACE_MOVIE_CAPTIONS").is_some() {
            eprintln!(
                "nd-caption movie={} picture={picture} enabled={} selected={:08x} ink={}",
                self.active,
                self.enabled,
                id.unwrap_or(0),
                layer.is_some()
            );
        }
        let before = std::mem::replace(&mut self.layer_live, layer.is_some());
        layer.or_else(|| before.then(|| json!({"op":"remove", "id":LAYER})))
    }

    pub fn stop(&mut self, layers: &mut Vec<Value>) {
        self.active.clear();
        self.flags = 0;
        self.selected_id = None;
        self.uc1_picture = None;
        self.uc1_gate.message = false;
        if std::mem::take(&mut self.layer_live) {
            layers.push(json!({"op":"remove", "id":LAYER}));
        }
    }
}

/// BCUS98103 5BE3C→5D2D8 stores the inclusive safe bottom:
/// display height minus the configured border minus one. 1C7F18..1C7F48
/// places the caption center 100 units above that edge. This is a text
/// placement rule, not a viewport or movie-rectangle crop.
fn uc1_caption_center(config: &[u8], height: u32) -> Option<i32> {
    let mut bottom = None;
    for line in std::str::from_utf8(config).ok()?.lines() {
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "borderbottom"
        {
            if bottom.is_some() { return None; }
            bottom = Some(value.trim().parse::<u32>().ok()?);
        }
    }
    i32::try_from(height.checked_sub(bottom?)?.checked_sub(101)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uc1_caption_holdoff_checks_before_renewal_and_resets_on_rewind() {
        let mut gate = Uc1CaptionGate::default();
        let cue = Some(7);
        assert!(gate.update(true, 300));
        assert_eq!(gate.choose(None), None);
        assert_eq!(gate.blocked_at, None, "an overlay by itself does not set the caption latch");
        assert_eq!(gate.choose(cue), None);
        assert_eq!(gate.blocked_at, Some(300));
        assert!(!gate.update(true, 899));
        assert_eq!(gate.choose(cue), None);
        assert_eq!(gate.blocked_at, Some(300), "do not renew during holdoff");
        assert!(gate.update(true, 900));
        assert_eq!(gate.choose(cue), None);
        assert_eq!(gate.blocked_at, Some(900), "an eligible cue with a still-live Message renews");
        assert!(gate.update(false, 901));
        assert_eq!(gate.choose(cue), None);
        assert!(!gate.update(false, 1499));
        assert_eq!(gate.choose(cue), None);
        assert!(gate.update(false, 1500));
        assert_eq!(gate.choose(cue), cue);
        assert!(gate.update(false, 800));
        assert_eq!(gate.choose(cue), cue);
        assert_eq!(gate.blocked_at, None);
    }

    #[test]
    fn uc1_caption_anchor_uses_inclusive_display_safe_bottom() {
        let stock = b"borderleft = 62\r\nbordertop = 20\r\nborderright = 64\r\nborderbottom = 14";
        assert_eq!(uc1_caption_center(stock, 720), Some(605));
        assert_eq!(uc1_caption_center(stock, 1080), Some(965));
        for invalid in [b"" as &[u8], b"borderbottom = -1", b"borderbottom = 720",
            b"borderbottom = 14\nborderbottom = 14"] {
            assert_eq!(uc1_caption_center(invalid, 720), None);
        }
    }

    #[test]
    fn uc1_vox_capture_waits_for_live_publication_and_keeps_original_choice_time() {
        let mut voice = Uc1VoiceCaptions::default();
        let caption = sid("JNG02_DRK_01_G");
        voice.pending(1, 100, Some(caption));
        assert_eq!(voice.selected(0), None);
        voice.preparation(1, 99, true);
        assert_eq!(voice.selected(1), None);
        voice.preparation(1, 100, true);
        assert_eq!(voice.selected(10), Some(caption));
        voice.pending(1, 101, None);
        voice.preparation(1, 101, false);
        voice.observe(|_| Some(true));
        assert_eq!(voice.selected(200), Some(caption), "failed successor leaves previous source");
        voice.observe(|_| Some(false));
        assert_eq!(voice.selected(1209), Some(caption));
        assert_eq!(voice.selected(1210), None, "four seconds since choice, not source EOF");
        voice.pending(1, 103, Some(caption));
        voice.stop(1);
        voice.preparation(1, 103, true);
        assert_eq!(voice.selected(1300), None, "late completion cannot resurrect a stopped receipt");
        voice.pending(1, 104, Some(caption));
        voice.pending(2, 105, Some(0x4321));
        voice.preparation(1, 104, true);
        voice.preparation(2, 105, true);
        assert_eq!(voice.selected(1330), None, "native physical ordering not assumed for distinct overlapping captions");
        voice.pending(2, 106, None);
        voice.preparation(2, 106, true);
        assert_eq!(voice.selected(1340), Some(caption), "uncaptioned successor clears its channel's stale label");
    }

    #[test]
    #[ignore = "requires the retail UC1 BCUS98103 fixture at ND_UC1_MAIN"]
    fn retail_uc1_movie_quote_ids_and_outer_gate_are_title_specific() -> Result<()> {
        let root =
            std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let sheet = std::fs::read(root.join("movie1/subtitles.txt"))?;
        let german = std::fs::read(root.join("text1/5.subtitles"))?;
        let mut c = MovieCaptions::parse_uc1(&sheet, &german)?;
        c.start("00a-01a-sequence", 0);
        for (idx, (begin, end)) in [(306, 390), (391, 476), (477, 563), (564, 641)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(c.selected(begin), None, "gate off even for a forced quote");
            c.flags = 2;
            let expected = Some(UC1_FORCED[idx]);
            assert_eq!(c.visible(begin), expected);
            assert_eq!(c.visible(end - 1), expected);
            assert_eq!(c.visible(end), None, "retail end is exclusive");
            assert!(
                !c.text[&UC1_FORCED[idx]].trim().is_empty(),
                "real localized ink"
            );
            c.flags = 0;
        }
        let picture = 941;
        assert_eq!(c.selected(picture), None);
        c.flags = 2;
        assert!(c.selected(picture).is_some());
        assert!(
            c.visible(picture).is_none(),
            "ordinary dialogue is not forced"
        );
        c.square_pressed();
        assert!(
            c.visible(picture).is_some(),
            "physical toggle admits standard dialogue"
        );
        c.flags = 4;
        c.square_pressed();
        assert!(c.enabled(), "retail movie flag 4 blocks the toggle");
        Ok(())
    }

    #[test]
    fn movie_slot_matches_bcas20097_input_and_display_gates() {
        // Same 105 isolated cases as tools/replay_nd_movie_subtitles.py.
        let normal = sid("SUB_INTRO_CLIFFHANGER_01");
        let nested = 0xabc1_0002;
        let mut c = MovieCaptions::default();
        let mut rows = vec![
            Cue {
                id: normal,
                start: 739,
                end: 810,
            },
            Cue {
                id: nested,
                start: 760,
                end: 775,
            },
        ];
        for (i, id) in UC2_FORCED.into_iter().enumerate() {
            let start = 20 * i as i16;
            rows.push(Cue {
                id,
                start,
                end: start + 10,
            });
        }
        c.tracks.insert("clip".into(), rows);
        for t in [
            738, 739, 759, 760, 774, 775, 809, 810, 0, 9, 10, 20, 40, 60, 70,
        ] {
            for (enabled, flags, key, after) in [
                (true, 0, 0, true),
                (false, 0, 0, false),
                (false, 2, 0, false),
                (false, 0, 64, true),
                (true, 0, 64, false),
                (false, 4, 64, false),
                (false, 0, 32, false),
            ] {
                c.start("clip", flags);
                c.enabled = enabled;
                if key == 64 {
                    c.square_pressed();
                }
                assert_eq!(c.enabled, after);
                let expected = match t {
                    0 | 9 => Some(UC2_FORCED[0]),
                    20 => Some(UC2_FORCED[1]),
                    40 => Some(UC2_FORCED[2]),
                    60 => Some(UC2_FORCED[3]),
                    760 | 774 if after || flags == 2 => Some(nested),
                    739 | 759 | 775 | 809 if after || flags == 2 => Some(normal),
                    _ => None,
                };
                assert_eq!(c.selected(t), expected);
                assert_eq!(c.visible(t), if t < 71 || after { expected } else { None });
            }
        }
    }
}
