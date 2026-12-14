//! MES surface animation 29/1001. The native save record stores the style.
//! Its presentation sequence is created anew when loading at a waiting page.
use crysirror_puppet::PuppetFrame;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct CanvasEffect {
    pub(crate) waves: bool,
    #[serde(skip)]
    last: Option<u64>,
    #[serde(skip)]
    index: u8,
    #[serde(skip)]
    peak: u8,
    #[serde(skip)]
    draws: u64,
}

impl CanvasEffect {
    pub(crate) fn deadline(&self) -> Option<u64> {
        self.last.map(|last| last.saturating_add(16))
    }

    pub(crate) fn tick(&mut self, now: u64) -> bool {
        if self.last.is_some_and(|last| now >= last && now - last < 16) {
            return false;
        }
        self.last = Some(now);
        // The live sequence presents callbacks 1..=135. Initialization clears
        // opacity and selects one of three levels from the millisecond clock.
        self.index = self.index % 135 + 1;
        if self.index == 1 {
            self.peak = [128, 64, 24][((now as u32) % 3) as usize];
        }
        if self.waves {
            self.draws = self.draws.saturating_add(1);
        }
        true
    }

    pub(crate) fn pulse(&self) -> u8 {
        let peak = u16::from(self.peak);
        let t = u16::from(self.index);
        match t {
            0..64 => (peak * t / 64) as u8,
            64..72 => self.peak,
            _ => (peak - peak * (t - 72) / 64) as u8,
        }
    }

    pub(crate) fn wave_alpha(&self) -> u8 {
        self.draws.saturating_sub(1).min(64) as u8
    }

    pub(crate) fn rows(&self, texture: &str, second: bool) -> anyhow::Result<PuppetFrame> {
        let phase = self.draws.saturating_sub(1) as f64 * 2.;
        let step = if second { 2. } else { 1. };
        let amplitude = if second { 24. } else { -24. };
        let offsets = std::array::from_fn::<_, 720, _>(|row| {
            // Both passes increment the object's phase before their first row.
            // The original uses this truncated constant and truncates toward zero.
            #[allow(clippy::approx_constant)]
            let angle = (phase + step + (row + 1) as f64 * step) * 3.141592 / 180.;
            (amplitude * angle.sin()).trunc() as i32
        });
        crysirror_vfx::scanline_copy::pack_rows(texture, [1280, 720], &offsets)
    }

    pub(crate) fn state(&self) -> serde_json::Value {
        serde_json::json!({"style": if self.waves { 3 } else { 2 },
            "index": self.index, "peak": self.peak, "pulse": self.pulse(),
            "wave_draws": self.draws, "wave_alpha": self.wave_alpha()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn both_submitted_meshes_match_every_native_row_on_three_draws() -> anyhow::Result<()> {
        // SHA-256 of the signed little-endian i16 destination displacement for
        // all 720 rows. Obtained from ordered copies onto synthetic canvases.
        let expected = [
            [
                "cfc4c2bbcd523e7a1221a3f93bddc8f94fa1625797aeb9ad4586090fd840fef7",
                "a3287c3c30e477f4512bc37fc2c226b5521802ea9d8c29cf2fe135ccf6ec019a",
            ],
            [
                "ad8bc1629c0f72746810a708a4d2cb18970eb80ad206c02792de47d605d4c336",
                "473d09be7b3a48fe8b3f4ec864e9c5644e687b6d75bcbd7c9a1330516720d524",
            ],
            [
                "b42cbee435819eb622fc5e6a8c840237b9bde1ede3cbe5d147a58eea2fd94ba9",
                "42b11631280a48bbff2d2bc69e1bf636a77334c39db1db85dee5c46359990cd6",
            ],
        ];
        let mut effect = CanvasEffect {
            waves: true,
            ..Default::default()
        };
        for (draw, pair) in expected.iter().enumerate() {
            effect.tick(draw as u64 * 16);
            for (pass, reference) in pair.iter().enumerate() {
                let mesh = effect.rows("synthetic", pass == 1)?;
                let part = &mesh.parts[0];
                let mut hash = Sha256::new();
                let mut next_y = 0;
                for (quad, uv) in part.positions.chunks_exact(4).zip(part.uvs.chunks_exact(4)) {
                    assert_eq!(quad[0][1] as u32, next_y);
                    let end = quad[2][1] as u32;
                    let dx = (quad[0][0] - 1280. * uv[0][0]).round() as i16;
                    for _ in next_y..end {
                        hash.update(dx.to_le_bytes());
                    }
                    next_y = end;
                }
                assert_eq!(next_y, 720);
                assert_eq!(format!("{:x}", hash.finalize()), *reference);
            }
        }
        Ok(())
    }

    #[test]
    fn pulse_repeats_and_upgrade_keeps_the_running_sequence() {
        let mut effect = CanvasEffect::default();
        for frame in 1..=135 {
            let now = (frame - 1) * 16;
            assert!(effect.tick(now));
            assert!(!effect.tick(now));
            let expected = match frame {
                1..64 => 2 * frame,
                64..72 => 128,
                _ => 128 - 2 * (frame - 72),
            };
            assert_eq!(u64::from(effect.pulse()), expected);
            if frame == 50 {
                effect.waves = true;
            }
        }
        assert_eq!((effect.draws, effect.wave_alpha()), (85, 64));
        assert!(effect.tick(9997));
        assert_eq!((effect.index, effect.peak, effect.draws), (1, 64, 86));
        let saved = serde_json::to_vec(&effect).unwrap();
        let resumed: CanvasEffect = serde_json::from_slice(&saved).unwrap();
        assert!(resumed.waves);
        assert_eq!(
            (resumed.index, resumed.draws, resumed.wave_alpha()),
            (0, 0, 0)
        );
    }

    #[test]
    fn presentation_rate_does_not_create_extra_callbacks() {
        for refresh_hz in [30u64, 60, 144] {
            let mut effect = CanvasEffect {
                waves: true,
                ..Default::default()
            };
            let redraws = (0..=refresh_hz).map(|i| i * 1000 / refresh_hz);
            let mut calls = Vec::new();
            // The window wakes on the earlier of the next input/presentation
            // and the effect task's own deadline.
            for redraw in redraws {
                while let Some(due) = effect.deadline().filter(|due| *due < redraw) {
                    assert!(effect.tick(due));
                    calls.push(due);
                }
                if effect.tick(redraw) {
                    calls.push(redraw);
                }
                assert!(!effect.tick(redraw));
            }
            assert_eq!(calls, (0..=1000).step_by(16).collect::<Vec<_>>());
            let prior = effect.draws;
            assert!(effect.tick(1500));
            assert_eq!(effect.draws, prior + 1);
            assert_eq!(effect.deadline(), Some(1516));
        }
    }
}
