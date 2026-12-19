use super::soot::draw;
use anyhow::{Result, ensure};
use crysirror_core::random::Mt19937;
use crysirror_core::service::{
    HostServices, SessionSeedQuery, SessionSeedSource, SessionSeedState,
};
use crysirror_core::state::ClientId;
use crysirror_puppet::{PartBlend, PuppetFrame};
use crysirror_vfx::{
    screen::ScreenSpriteOptions,
    sprite_reveal::{self, RevealSprite},
};
use serde::{Deserialize, Serialize};

pub(crate) const BACKGROUND: &str = "silky/layer/BG005G.AKB";
const START: [[i32; 2]; 3] = [[597, 396], [663, 401], [633, 419]];
const ANCHOR: [[i32; 2]; 3] = [[512, 366], [768, 366], [640, 366]];
const SHIFT: [[i32; 2]; 3] = [[500, -100], [-700, -100], [0, -50]];
const ASSETS: [&str; 3] = [
    "silky/layer/BG005G_00.AKB",
    "silky/layer/BG005G_01.AKB",
    "silky/layer/BG005G_02.AKB",
];

struct Light {
    random: Mt19937,
    from: [i32; 2],
    target: [i32; 2],
    duration: u32,
    elapsed: u32,
    hold: u32,
    direction: i32,
    phase: u8,
}

impl Light {
    fn new(slot: usize, seed: u32) -> Self {
        Self {
            random: Mt19937::new(seed),
            from: START[slot],
            target: ANCHOR[slot],
            duration: 200,
            elapsed: 0,
            hold: 0,
            direction: 0,
            phase: 0,
        }
    }

    fn position(&self) -> [i32; 2] {
        let progress = self.elapsed as f32 / self.duration as f32;
        std::array::from_fn(|axis| {
            (self.from[axis] as f32 + (self.target[axis] - self.from[axis]) as f32 * progress)
                as i32
        })
    }

    fn advance(&mut self, anchor: [i32; 2], mut steps: u64) {
        while steps > 0 {
            let pause = steps.min(u64::from(self.hold));
            steps -= pause;
            self.hold -= pause as u32;
            let moving = steps.min(u64::from(self.duration - self.elapsed));
            self.elapsed += moving as u32;
            steps -= moving;
            if self.elapsed != self.duration {
                break;
            }
            self.from = self.target;
            self.target = anchor;
            match self.phase {
                0 => {
                    self.direction = if draw(&mut self.random) % 2 == 0 {
                        -1
                    } else {
                        1
                    };
                    self.target[1] += self.direction * 5;
                }
                2 => self.target[1] -= self.direction * 2,
                _ => self.hold = 5 + draw(&mut self.random) % 5,
            }
            self.phase = (self.phase + 1) % 4;
            self.duration = 32;
            self.elapsed = 0;
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct FloatingLights {
    #[serde(skip)]
    request: Option<Box<dyn SessionSeedQuery>>,
    #[serde(skip)]
    lights: Option<Box<[Light; 3]>>,
    #[serde(skip)]
    origin: u64,
    #[serde(skip)]
    ticks: u64,
    #[serde(skip)]
    pub(crate) departing: bool,
}

impl FloatingLights {
    fn start(&mut self, seeds: &[u32], now: u64) {
        self.lights = Some(Box::new(std::array::from_fn(|slot| {
            Light::new(slot, seeds[slot])
        })));
        self.origin = now;
        self.ticks = 0;
    }

    pub(crate) fn deadline(&self) -> Option<u64> {
        if self.departing {
            return None;
        }
        self.lights.as_ref().map(|_| {
            self.origin.saturating_add(
                self.ticks
                    .saturating_add(1)
                    .saturating_mul(1000)
                    .div_ceil(60),
            )
        })
    }

    pub(crate) fn update(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        now: u64,
    ) -> Result<bool> {
        if self.departing {
            return Ok(false);
        }
        if self.lights.is_some() {
            return Ok(self.advance(now));
        }
        if self.request.is_none() {
            self.request =
                Some(host.begin_session_seed(client, SessionSeedSource::Os { words: 3 })?);
        }
        match self.request.as_mut().unwrap().poll()? {
            SessionSeedState::Pending => Ok(false),
            SessionSeedState::Ready(material) => {
                ensure!(
                    material.client == client && material.words.len() == 3,
                    "invalid light seeds"
                );
                self.request = None;
                self.start(&material.words, now);
                Ok(true)
            }
            SessionSeedState::Failed(reason) => anyhow::bail!("light seeds: {reason}"),
            SessionSeedState::Cancelled => anyhow::bail!("light seeds cancelled"),
        }
    }

    fn advance(&mut self, now: u64) -> bool {
        let tick = now.saturating_sub(self.origin).saturating_mul(60) / 1000;
        if tick <= self.ticks {
            return false;
        }
        let Some(lights) = self.lights.as_mut() else {
            return false;
        };
        for (light, anchor) in lights.iter_mut().zip(ANCHOR) {
            light.advance(anchor, tick - self.ticks);
        }
        self.ticks = tick;
        true
    }

    pub(crate) fn positions(&self) -> [[i32; 2]; 3] {
        self.lights.as_ref().map_or(START, |lights| {
            std::array::from_fn(|slot| lights[slot].position())
        })
    }

    pub(crate) fn frame(&self, exit: u8) -> Result<PuppetFrame> {
        let options = ScreenSpriteOptions {
            canvas: [1280, 720],
            anchor: [0.5, 0.5],
        };
        let mut frame = PuppetFrame {
            size: [1280., 720.],
            stored_rgb: true,
            coverage_masks: false,
            layers: Vec::new(),
            textures: Vec::new(),
            parts: Vec::new(),
        };
        for (slot, [left, top]) in self.positions().into_iter().enumerate() {
            let delay = slot as i32 * 12;
            let local = (i32::from(exit) - delay).max(0);
            let step = local + i32::from(delay > 0 && local > 0);
            if step >= 24 {
                continue;
            }
            let [dx, dy] = SHIFT[slot];
            let sprite = RevealSprite {
                position: [
                    (left + 32 + dx * step / 24) as f32,
                    (top + 32 + dy * step / 24) as f32,
                ],
                scale: [1. + 47. * step as f32 / 24.; 2],
                radians: 0.,
                start_tick: 0,
                fade_ticks: 0,
            };
            let quad = sprite_reveal::pack(ASSETS[slot], [64, 64], &options, &[sprite], 0)?;
            for mut part in quad.parts {
                part.id = format!("light-{slot}");
                part.texture = frame.textures.len() as u32;
                part.blend = PartBlend::Add;
                frame.parts.push(part);
            }
            frame.textures.extend(quad.textures);
        }
        frame.validate()?;
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_motion_survives_long_frames_and_restarts_on_load() -> Result<()> {
        let mut regular = FloatingLights::default();
        let mut sparse = FloatingLights::default();
        regular.start(&[3, 5, 7], 200);
        sparse.start(&[3, 5, 7], 200);
        for tick in 1..=800_u64 {
            let now = 200 + (tick * 1000).div_ceil(60);
            assert!(regular.advance(now));
            assert!(!regular.advance(now));
            if tick == 200 {
                assert_eq!(regular.positions(), ANCHOR);
            }
            if tick % 40 == 0 {
                sparse.advance(now);
                assert_eq!(regular.positions(), sparse.positions());
            }
        }
        let cold: FloatingLights = serde_json::from_slice(&serde_json::to_vec(&regular)?)?;
        assert_eq!(cold.positions(), START);
        assert!(cold.deadline().is_none());
        Ok(())
    }

    #[test]
    fn departure_staggers_three_additive_quads_and_retires_each_texture() -> Result<()> {
        let lights = FloatingLights::default();
        let first = lights.frame(0)?;
        assert_eq!(first.parts[0].positions[0], [597., 396.]);
        assert_eq!(
            first.parts[1].positions,
            lights.frame(12)?.parts[1].positions
        );
        assert_ne!(
            first.parts[1].positions,
            lights.frame(13)?.parts[1].positions
        );
        for (tick, active) in [(23, 3), (24, 2), (35, 1), (47, 0)] {
            let frame = lights.frame(tick)?;
            assert_eq!(frame.parts.len(), active);
            assert_eq!(frame.textures.len(), active);
            assert!(
                frame
                    .parts
                    .iter()
                    .all(|part| matches!(part.blend, PartBlend::Add))
            );
        }
        Ok(())
    }
}
