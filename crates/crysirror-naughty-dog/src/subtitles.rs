// SPDX-License-Identifier: MPL-2.0
//! Movie cue sidecars, distinct from the voiced gameplay publisher 329668.
//! Index by the actual decoded picture, never elapsed time or revision.

use crate::{Strings, dc::sid, menu_font::MenuFont};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::HashMap;

const LAYER: u32 = 0x4e44_0006;
const FORCED: [u32; 4] = [0x3b00_1698, 0x0e27_d595, 0x0ae6_c822, 0xfa36_f9f1];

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
    flags: u32,
    // 171A68 → 171A20 initializes the shared switch off, not demo-reset-defaults.
    enabled: bool,
    // A selected ID does not imply a layer: the source may intentionally
    // be whitespace in this locale, or the font may lack glyphs.
    selected_id: Option<u32>,
    layer_live: bool,
}

impl MovieCaptions {
    /// DB850: preserve authored order including overlaps and late early-frame rows.
    pub fn parse(sidecar: &[u8], catalog: &[u8]) -> Result<Self> {
        ensure!(sidecar.len() <= 1 << 20, "oversize movie cue sheet");
        let strings = Strings::parse(catalog)?;
        let mut result = Self::default();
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
                start >= 0 && start < end && fields.next().is_none(),
                "invalid movie cue"
            );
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
        Ok(result)
    }

    pub fn start(&mut self, name: &str, flags: u32) {
        self.active.clear();
        self.active.push_str(name);
        self.flags = flags;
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
    pub fn square_pressed(&mut self) {
        if self.flags & 4 == 0 && self.tracks.contains_key(&self.active) {
            self.enabled = !self.enabled;
        }
    }

    /// DB028..DB0EC calls 171678 for each qualifying row into a *single*
    /// slot. A later regular row can replace a mandatory one. The draw gate
    /// 171688 then checks the switch or forced bit again (not movie bit 2).
    fn selected(&self, picture: u64) -> Option<u32> {
        let rows = self.tracks.get(&self.active)?;
        rows.iter()
            .rev()
            .find(|cue| {
                (cue.start as u64..cue.end as u64).contains(&picture)
                    && (self.enabled || self.flags & 2 != 0 || FORCED.contains(&cue.id))
            })
            .map(|cue| cue.id)
    }

    fn visible(&self, picture: u64) -> Option<u32> {
        self.selected(picture)
            .filter(|id| self.enabled || FORCED.contains(id))
    }

    pub fn present(&mut self, picture: u64, font: &MenuFont) -> Option<Value> {
        let id = self.visible(picture);
        if id == self.selected_id {
            return None;
        }
        self.selected_id = id;
        // Whitespace is intentional (e.g. the English quotation already in
        // the opening film); never substitute an ID, another locale or prose.
        let layer = id
            .and_then(|i| self.text.get(&i))
            .filter(|s| !s.trim().is_empty())
            .and_then(|line| font.movie_caption(LAYER, line));
        if std::env::var_os("ND_TRACE_MOVIE_CAPTIONS").is_some() {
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
        if std::mem::take(&mut self.layer_live) {
            layers.push(json!({"op":"remove", "id":LAYER}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        for (i, id) in FORCED.into_iter().enumerate() {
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
                    0 | 9 => Some(FORCED[0]),
                    20 => Some(FORCED[1]),
                    40 => Some(FORCED[2]),
                    60 => Some(FORCED[3]),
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
