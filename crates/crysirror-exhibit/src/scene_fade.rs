// SPDX-License-Identifier: MPL-2.0
//! V1 UxAdvSystem::sceneFadeOut (0x3e1d0): a colour cover on a native
//! layer fades in over 16 levels while flag bit 0 steps the music to
//! silence over the duration plus the extra time. At the end the scene
//! becomes a solid draw of that colour, every character is removed, the
//! 0x800 entry hook (0x560f0) closes the printer and local controls, and
//! the cover is released at once. Environment (bit 1) and loop (bit 2)
//! lanes fade out over the same span; bit 14 fades the text with the
//! cover instead of clearing it at the end.
use crate::sound::Audio;
use anyhow::Result;
use crysirror_core::{service::HostServices, state::ClientId};
use serde_json::json;

const STEP_MS: u64 = 100;

/// sceneFadeOut(duration, flags, extra, colour, layer).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Kind {
    pub duration: u64,
    pub flags: u32,
    pub extra: u64,
    pub color: [u8; 3],
    pub layer: u8,
}

impl Kind {
    pub fn parse(words: &[i32]) -> anyhow::Result<Self> {
        let [duration, flags, extra, color, layer] = words else {
            anyhow::bail!("unsupported ExHibit sceneFadeOut arity");
        };
        anyhow::ensure!(
            *duration > 0 && *extra >= 0 && (0..127).contains(layer)
                && (0..=0xff_ffff).contains(color)
                && *flags as u32 & !0x7_4f07 == 0,
            "unsupported ExHibit sceneFadeOut operands"
        );
        // COLORREF 0x00BBGGRR.
        let [r, g, b, _] = color.to_le_bytes();
        Ok(Self { duration: *duration as u64, flags: *flags as u32, extra: *extra as u64, color: [r, g, b], layer: *layer as u8 })
    }

    fn duration(self) -> u64 {
        self.duration
    }

    fn audio_steps(self) -> u64 {
        (self.duration + self.extra) / STEP_MS + 1
    }

    pub fn closes_printer(self) -> bool {
        self.flags & 0x800 != 0
    }
    pub fn fades_text(self) -> bool {
        self.flags & 0x4000 != 0
    }
    /// Bits 9, 16, 17 and 18 retire animation, handycam, clip and viewport
    /// zoom state before the solid draw.
    pub fn resets_viewport(self) -> bool {
        self.flags & 0x7_0200 != 0
    }
    pub fn environment(self) -> bool {
        self.flags & 2 != 0
    }
    pub fn loops(self) -> bool {
        self.flags & 4 != 0
    }
    pub fn audio_ms(self) -> u64 {
        self.duration + self.extra
    }
    fn layer_id(self) -> u32 {
        256 + u32::from(self.layer)
    }
}

pub(super) struct SceneFade {
    pub kind: Kind,
    start: u64,
    music: Option<[u32; 2]>,
    visual_level: u8,
    music_step: u64,
}

fn visual_level(elapsed: u64, duration: u64) -> u8 {
    (elapsed.min(duration) * 16 / duration) as u8
}

fn music_level(initial: [u32; 2], step: u64, steps: u64) -> [u32; 2] {
    initial.map(|from| {
        let delta = -(i64::from(from));
        (i64::from(from) + step.min(steps) as i64 * delta / steps as i64) as u32
    })
}

impl SceneFade {
    pub fn begin(
        h: &mut dyn HostServices,
        c: ClientId,
        [w, height]: [u32; 2],
        audio: &Audio,
        kind: Kind,
    ) -> Result<Self> {
        let music = if kind.flags & 1 != 0 { audio.scene_music_level(h, c)? } else { None };
        let [r, g, b] = kind.color;
        h.submit_engine(
            c,
            1,
            &serde_json::to_vec(&json!({"layers":[{"op":"put","layer":{
                "id":kind.layer_id(),"order":[2,kind.layer],"rect":[0,0,w,height],
                "paint":{"kind":"solid","color":[r,g,b,255]},"opacity":0
            }}]}))?,
        )?;
        Ok(Self {
            kind,
            start: h.now_ms(),
            music,
            visual_level: 0,
            music_step: 0,
        })
    }

    pub fn closes_printer(&self, now: u64) -> bool {
        self.kind.closes_printer()
            && self.visual_level < 16
            && now.saturating_sub(self.start) >= self.kind.duration()
    }

    pub fn present(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        [w, height]: [u32; 2],
        audio: &mut Audio,
        draw: &mut [i32; 19],
    ) -> Result<bool> {
        let elapsed = h.now_ms().saturating_sub(self.start);
        let new_level = visual_level(elapsed, self.kind.duration());
        if new_level != self.visual_level {
            if new_level == 16 {
                // The native fade-in is immediate: replace the scene draw
                // with a black solid first, then remove the temporary cover.
                let [r, g, b] = self.kind.color;
                h.submit_engine(
                    c,
                    1,
                    &serde_json::to_vec(&json!({"layers":[
                        {"op":"put","layer":{"id":1,"order":[0,0],"rect":[0,0,w,height],
                            "paint":{"kind":"solid","color":[r,g,b,255]}}},
                        {"op":"remove","id":self.kind.layer_id()}
                    ]}))?,
                )?;
                draw.fill(0);
                // draw(colour | 0x80000000): the high-bit solid colour id.
                draw[0] = i32::from_le_bytes([r, g, b, 0x80]);
                draw[8] = -1;
                draw[9] = -1;
                draw[11] = (w | (height << 16)) as i32;
            } else {
                h.submit_engine(
                    c,
                    1,
                    &serde_json::to_vec(&json!({"layers":[
                        {"op":"set_opacity","id":self.kind.layer_id(),"opacity":16 * new_level}
                    ]}))?,
                )?;
            }
            self.visual_level = new_level;
        }
        let steps = self.kind.audio_steps();
        if let Some(initial) = self.music {
            let step = (elapsed / STEP_MS).min(steps);
            if step != self.music_step {
                audio.set_scene_music_level(h, c, music_level(initial, step, steps))?;
                self.music_step = step;
            }
        }
        if self.visual_level == 16 && (self.music.is_none() || self.music_step == steps) {
            if self.kind.flags & 1 != 0 {
                audio.stop_scene_music(h, c)?;
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const TITLE: Kind = Kind { duration: 1200, flags: 0x30001, extra: 400, color: [0; 3], layer: 83 };
    const PROLOGUE: Kind = Kind { duration: 800, flags: 0x801, extra: 400, color: [0; 3], layer: 83 };

    #[test]
    fn native_shade_and_audio_steps_are_independent() {
        assert_eq!(
            [0, 74, 75, 600, 1199, 1200].map(|time| visual_level(time, TITLE.duration())),
            [0, 0, 1, 8, 15, 16]
        );
        let steps = TITLE.audio_steps();
        assert_eq!(music_level([140, 111], 1, steps), [132, 105]);
        assert_eq!(music_level([140, 111], 16, steps), [9, 7]);
        assert_eq!(music_level([140, 111], 17, steps), [0, 0]);
        assert_eq!(steps, 17);
        let prologue = SceneFade {
            kind: PROLOGUE,
            start: 40,
            music: Some([140, 111]),
            visual_level: 15,
            music_step: 7,
        };
        assert_eq!(visual_level(799, PROLOGUE.duration()), 15);
        assert!(!prologue.closes_printer(839));
        assert!(prologue.closes_printer(840));
        assert_eq!(PROLOGUE.audio_steps(), 13);
        assert_eq!(music_level([140, 111], 8, 13), [54, 43]);
    }
}
