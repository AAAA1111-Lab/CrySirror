//! Service 29/1001 sprite parameters from the installed 32-bit profile.
//! Child initialization and the parent burst use separately seeded MT streams.
use anyhow::{Result, ensure};
use crysirror_core::random::Mt19937;
use crysirror_vfx::rising_sprites::{RisingSprite, RisingSpritePool};
use serde::{Deserialize, Serialize};

const CAPACITY: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SootStyle {
    StillAir,
    Draft,
    Pale,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Soot {
    pub(crate) style: SootStyle,
    pool: RisingSpritePool,
    pub(crate) ticks: u64,
    #[serde(default)]
    overlay_progress: f32,
}

pub(super) fn draw(stream: &mut Mt19937) -> u32 {
    const RANGE: u32 = 0x0b70_a7c3;
    let ceiling = (1_u64 << 32) / u64::from(RANGE) * u64::from(RANGE);
    loop {
        let x = stream.next_u32();
        if u64::from(x) < ceiling {
            return x % RANGE;
        }
    }
}

impl Soot {
    pub(super) fn start(style: SootStyle) -> Result<Self> {
        Ok(Self {
            style,
            pool: RisingSpritePool::new(CAPACITY)?,
            ticks: 0,
            overlay_progress: 0.0,
        })
    }

    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            (0.0..=512.0).contains(&self.overlay_progress),
            "invalid sprite overlay phase"
        );
        self.pool.validate(CAPACITY)
    }

    fn batch(&self) -> usize {
        if self.style == SootStyle::Draft {
            40
        } else {
            4
        }
    }

    pub(crate) fn overlay_phases(&self) -> Option<[u16; 2]> {
        (self.style == SootStyle::Draft).then(|| {
            let next = (self.overlay_progress + 512.0 / 254.0).min(512.0);
            let ahead = (next + 512.0 / 254.0).min(512.0);
            [
                if self.ticks >= 254 { 512 } else { next as u16 },
                if self.ticks >= 253 { 512 } else { ahead as u16 },
            ]
        })
    }

    pub(crate) fn seed_count(&self) -> usize {
        1 + 2 * self.pool.burst_size(self.batch())
    }

    pub(crate) fn tick(&mut self, seeds: &[u32]) -> Result<()> {
        ensure!(
            seeds.len() == self.seed_count(),
            "incorrect surface effect seed batch"
        );
        let mut frame = Mt19937::new(seeds[0]);
        let mut births = Vec::new();
        let mut live = self.pool.sprites().count();
        for pair in seeds[1..].chunks_exact(2) {
            // The base sprite ctor takes one unused entropy word before its
            // own initialization routine samples a new random_device seed.
            let mut child = Mt19937::new(pair[1]);
            let x = 1280 - draw(&mut frame) % 1280;
            let y = 570 + draw(&mut frame) % 100;
            let delay = draw(&mut frame) % 100;
            let amplitude = 11 + draw(&mut child) % 20;
            let phase = 101 + draw(&mut child) % 100;
            let speed = ((1 + draw(&mut child) % 100) as f32 / 100.0 * 2.0).max(1.0);
            let dx = if self.style == SootStyle::StillAir {
                0.0
            } else {
                0.5
            };
            births.push(RisingSprite::new(
                [x as f32, y as f32],
                [dx, -speed],
                f64::from(amplitude),
                f64::from(phase),
                if live == 0 { 0 } else { delay },
            ));
            live += 1;
        }
        let mut births = births.into_iter();
        self.pool.tick(
            self.batch(),
            -8.0,
            1288.0,
            |_| births.next().expect("one seed pair per free birth slot"),
            |count| 16 + draw(&mut frame) % (4 * (count as u32 / 100).max(1)),
        );
        if self.style == SootStyle::Draft {
            self.overlay_progress = (self.overlay_progress + 512.0 / 254.0).min(512.);
        }
        self.ticks = self.ticks.saturating_add(1);
        Ok(())
    }

    pub(crate) fn sprites(&self) -> impl Iterator<Item = (usize, [i32; 2], u8)> {
        self.pool.sprites().map(|(i, p)| {
            // The native double constant is 3.141592, not the platform PI.
            let (xy, alpha) = p.sample(3_141_592.0 / 1_000_000.0 / 180.0, 32, 128);
            (i, xy, alpha)
        })
    }
}

#[cfg(test)]
#[path = "soot_tests.rs"]
mod tests;
