// SPDX-License-Identifier: MPL-2.0
//! Emitter translation and per-particle sprite animation. Device independent.
use crate::{MotionRange, Particle, random_f32};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct EmitterMotion {
    /// Particles per world unit over the normalized emission interval.
    pub per_unit: Option<MotionRange>,
    /// Fraction of world translation velocity inherited at birth.
    pub initial: Option<MotionRange>,
    /// Fraction of current world velocity added to displacement over life.
    pub current: Option<MotionRange>,
}

impl EmitterMotion {
    pub(crate) fn validate(&self) -> Result<()> {
        for c in [&self.per_unit, &self.initial, &self.current]
            .into_iter()
            .flatten()
        {
            c.validate()?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpriteSheet {
    pub phase: MotionRange,
    pub start: MotionRange,
    pub cycles: f32,
    /// None plays all rows. A negative index selects one row per particle.
    pub row: Option<i32>,
    pub flip: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillboardChannel {
    Position,
    Color,
    Normal,
    Uv,
    NextUvBlend,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BillboardProgram {
    /// Entity with the program draw in the same client.
    pub entity: u32,
    /// One float4 stream per program input.
    pub channels: Vec<BillboardChannel>,
    pub mirror_x: bool,
    /// Velocity cards only. Height multiplier and extra length per unit of world speed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub velocity_stretch: Option<[f32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimatedSprite {
    pub seed: u32,
    pub sheet: Option<SpriteSheet>,
    pub program: Option<BillboardProgram>,
}

#[derive(Clone, Copy, Debug)]
pub struct SpriteCells {
    pub first: u32,
    pub next: u32,
    pub blend: f32,
    pub flip: [bool; 2],
}

impl AnimatedSprite {
    pub(crate) fn validate(&self, rows: u32) -> Result<()> {
        if let Some(p) = &self.program {
            if let Some(stretch) = p.velocity_stretch {
                ensure!(stretch.into_iter().all(f32::is_finite), "non-finite velocity stretch");
            }
            ensure!(
                p.entity != 0
                    && (1..=8).contains(&p.channels.len())
                    && p.channels.contains(&BillboardChannel::Position),
                "invalid billboard program"
            );
        }
        if let Some(s) = &self.sheet {
            s.phase.validate()?;
            s.start.validate()?;
            ensure!(
                s.cycles.is_finite()
                    && s.cycles >= 0.
                    && s.flip.iter().all(|x| (0.0..=1.).contains(x))
                    && s.row.is_none_or(|r| r >= -1 && r < rows as i32),
                "invalid sprite sheet"
            );
        }
        Ok(())
    }
    pub fn cells(&self, p: &Particle, columns: u32, rows: u32) -> SpriteCells {
        let Some(sheet) = &self.sheet else {
            return SpriteCells {
                first: 0,
                next: 0,
                blend: 0.,
                flip: [false; 2],
            };
        };
        let roll = |i| random_f32(self.seed, p.id, i);
        let age = (p.age / p.lifetime.max(1e-6)).clamp(0., 1.);
        let row = sheet.row.map(|r| {
            if r < 0 {
                ((roll(51) * rows as f32) as u32).min(rows - 1)
            } else {
                r as u32
            }
        });
        let base = row.unwrap_or(0) * columns;
        let count = if row.is_some() {
            columns
        } else {
            columns * rows
        };
        let phase = sheet.start.sample(0., self.seed, p.id, 52)
            + sheet.cycles * sheet.phase.sample(age, self.seed, p.id, 53);
        let index = phase.rem_euclid(1.) * count as f32;
        let cell = index as u32 % count;
        SpriteCells {
            first: base + cell,
            next: base + (cell + 1) % count,
            blend: index.fract(),
            flip: [roll(54) < sheet.flip[0], roll(55) < sheet.flip[1]],
        }
    }
}
