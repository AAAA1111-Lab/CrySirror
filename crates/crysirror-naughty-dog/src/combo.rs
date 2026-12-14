// SPDX-License-Identifier: MPL-2.0
//! Player melee combos from `player-combos.bin`.
//!
//! A combo record (`player-default-combo`, type `0xb1419e72`) names its
//! stage arrays by `StringId`: +0x00 intro, +0x04 intro-close, +0x08
//! intro-reverse, +0x10 sync, +0x14 hard-hit, +0x18 hard-finish. Each stage
//! is a module entry `{count, entries*}` (`array-combo-entry`) of 108-byte
//! entries: +0x00 the hero clip, +0x04 the hero's following idle (finishers
//! only), +0x0c the NPC's paired clip.
//!
//! 5D2878 can advance intro → sync without another press. Only the
//! singleton receiver allow-list path below is decoded. Other entries,
//! press windows and later stages still use the adapter's approximation
//! (SATD-nd-retail-runtime).
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};

const ENTRY: u32 = 108;

/// A paired strike: the player's clip and the NPC's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub hero: u32,
    pub npc: u32,
}

/// The stages in press order: intro, sync, hard-hit, hard-finish.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Combo {
    pub stages: Vec<Vec<Strike>>,
    /// 5D3310 reads field +0x50 of the selected *intro* row. It is
    /// distinct from subsequent rows and the interval between presses.
    pub(crate) intro_seconds: Vec<f32>,
    intro_sync: Vec<Option<Strike>>,
    pub(crate) front_link: Option<FrontLink>,
}

/// Authored +30 cost and +3C random-side mode belong to a specific
/// row. +2C is a separate clock from button acceptance and transfer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FrontChoice {
    pub strike: Strike,
    pub cost: u32,
    random_side: bool,
    pub marker: Option<f32>,
}

/// Only the measured ordinary SP branch and its three-press finisher.
/// Other profiles and rows can select a different number of stages.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FrontLink {
    pub from: Strike,
    pub pool: Vec<FrontChoice>,
    pub finish: Option<Box<FrontLink>>,
    commit_after: f32,
    cutoff: f32,
    buffer_seconds: f32,
}

impl FrontLink {
    pub fn for_stage(&self, stage: usize) -> Option<&Self> {
        match stage {
            1 => Some(self),
            2 => self.finish.as_deref(),
            _ => None,
        }
    }

    /// 5CA984 invokes 5CE4A0 before 690A10. 5C7174: reject if
    /// 5C6F9C (too early) or 5C70C8 (closed, equality included).
    pub fn admits(&self, previous: f32, duration: f32) -> bool {
        previous < self.cutoff && (self.cutoff - previous) * duration <= self.buffer_seconds
    }

    pub fn ready(&self, updated: f32) -> bool {
        updated > self.commit_after
    }
}

/// 90A920(1, FFFF) / 90A730 initialize 90A65C. The isolated stream
/// is private to this selector; we don't know the other global draws.
#[derive(Clone, Debug)]
pub(crate) struct FrontHistory {
    seed: [u32; 5],
    uses: std::collections::HashMap<u32, u32>,
}

impl Default for FrontHistory {
    fn default() -> Self {
        let mut seed = 0u32;
        Self {
            seed: std::array::from_fn(|_| {
                seed = seed.wrapping_mul(29_943_829).wrapping_sub(1);
                seed
            }),
            uses: Default::default(),
        }
    }
}

impl FrontHistory {
    /// 5C903C..5C90EC: step once before considering a row, retain
    /// the first strict minimum and charge one or two to +30.
    pub fn choose(&mut self, link: &FrontLink) -> Option<FrontChoice> {
        let n = link.pool.len();
        if n == 0 { return None; }
        let first = crate::characters::actor_variant_random(&mut self.seed) as usize % n;
        let row = (1..=n).map(|j| link.pool[(first + j) % n])
            .min_by_key(|r| self.uses.get(&r.strike.hero).copied().unwrap_or(r.cost))?;
        let used = self.uses.entry(row.strike.hero).or_insert(row.cost);
        *used = used.wrapping_add(1 + (crate::characters::actor_variant_random(&mut self.seed) & 1));
        // 5C92DC copies row +3C to +452. 5C9230 consumes a further
        // draw for value 3 before the next 5C903C. This is NOT an
        // instruction to mirror the pose (+94 reads a different byte).
        if row.random_side { crate::characters::actor_variant_random(&mut self.seed); }
        Some(row)
    }
}

/// Seconds after a strike before the next press counts, and after which
/// the combo lapses (not native).
pub const PRESS_AFTER: f64 = 0.35;
pub const LAPSE: f64 = 1.6;

impl Combo {
    /// Read `player-default-combo`.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        dc.load(sid("player-combos"), bytes)?;
        let m = dc.module(sid("player-combos")).context("player-combos module")?;
        let entry = |name: u32| m.entries.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        let record = entry(sid("player-default-combo")).context("player-default-combo")?;
        let mut stages = Vec::new();
        let mut intro_seconds = Vec::new();
        let mut allowed = Vec::new();
        let mut sync = Vec::new();
        let mut front_link = None;
        let mut exclude = None;
        let mut denied = Vec::new();
        let read_link = |row: u32, from| -> Result<FrontLink> {
            Ok(FrontLink {
                from, pool: Vec::new(), finish: None,
                commit_after: dc.mem.f32(row + 0x20)?,
                cutoff: dc.mem.f32(row + 0x34)?,
                buffer_seconds: dc.mem.f32(row + 0x38)?,
            })
        };
        let choice = |row: u32, strike| -> Result<FrontChoice> {
            let frame = dc.mem.f32(row + 0x2c)?;
            Ok(FrontChoice {
                strike, cost: dc.mem.u32(row + 0x30)?,
                random_side: dc.mem.u32(row + 0x3c)? == 3,
                marker: (frame >= 0. && frame.is_finite()).then_some(frame * (1. / 30.)),
            })
        };
        for field in [0x00, 0x10, 0x14, 0x18] {
            let Some(array) = entry(dc.mem.u32(record + field)?) else { continue };
            let (count, items) = (dc.mem.u32(array)?, dc.mem.u32(array + 4)?);
            ensure!(count < 64, "combo stage size");
            let strikes = (0..count).map(|k| Ok(Strike { hero: dc.mem.u32(items + ENTRY * k)?, npc: dc.mem.u32(items + ENTRY * k + 0xc)? })).collect::<Result<Vec<_>>>()?;
            if field == 0 {
                for k in 0..count {
                    let row = items + ENTRY * k;
                    intro_seconds.push(dc.mem.f32(row + 0x50)?);
                    // 5C92DC → 5C8A80 filters by the *receiver* clip, not
                    // the hero's clip or a fixed index into the next array.
                    let list = dc.mem.u32(row + 0x4c)?;
                    allowed.push(if list != 0 && dc.mem.u32(row + 0x48)? == 0
                        && dc.mem.u32(list)? == 1 && dc.mem.u32(row + 0x5c)? == 0
                    {
                        Some(dc.mem.u32(dc.mem.u32(list + 4)?)?)
                    } else { None });
                }
            } else if field == 0x10 {
                for (k, &strike) in strikes.iter().enumerate() {
                    let row = items + ENTRY * k as u32;
                    if dc.mem.u32(row + 0x14)? == 0 && dc.mem.u32(row + 0x5c)? == 0 {
                        sync.push(strike);
                        // 5C92DC → 5C8A80. Restrict the first release
                        // to the confirmed +A1C outgoing SP pair.
                        let list = dc.mem.u32(row + 0x48)?;
                        if strike.hero == sid("hero-open-fw-rnh-haymaker")
                            && strike.npc == sid("npc-open-fw-rnh-haymaker")
                            && list != 0 && dc.mem.u32(list)? == 1
                            && dc.mem.u32(row + 0x4c)? == 0
                        {
                            exclude = Some(dc.mem.u32(dc.mem.u32(list + 4)?)?);
                            front_link = Some(read_link(row, strike)?);
                        }
                    }
                }
            } else if field == 0x14 && let Some(link) = &mut front_link {
                for (i, &strike) in strikes.iter().enumerate() {
                    if Some(strike.npc) == exclude { continue; }
                    let row = items + ENTRY * i as u32;
                    if dc.mem.u32(row + 0x14)? != 0 || dc.mem.u32(row + 0x1c)? == 0
                        || dc.mem.u32(row + 0x5c)? != 0
                    {
                        link.pool.clear();
                        break;
                    }
                    link.pool.push(choice(row, strike)?);
                    // D750A8, +420=3 from 5CDD48. On the audited
                    // +2740 row, 5CE4A0 queues 3 when +464==2.
                    if strike.hero == sid("hero-open-fw-idhs-bent-punch-head")
                        && strike.npc == sid("npc-open-fw-idhs-bent-punch-head")
                        && dc.mem.u32(row + 0x4c)? == 0
                    {
                        let list = dc.mem.u32(row + 0x48)?;
                        if list != 0 && dc.mem.u32(list)? == 9 {
                            let refs = dc.mem.u32(list + 4)?;
                            for j in 0..9 { denied.push(dc.mem.u32(refs + j * 4)?); }
                            link.finish = Some(Box::new(read_link(row, strike)?));
                        }
                    }
                }
            } else if field == 0x18 && let Some(last) = front_link.as_mut().and_then(|l| l.finish.as_mut()) {
                for (i, &strike) in strikes.iter().enumerate() {
                    if denied.contains(&strike.npc) { continue; }
                    let row = items + ENTRY * i as u32;
                    let item = choice(row, strike)?;
                    if dc.mem.u32(row + 0x14)? != 0 || dc.mem.u32(row + 0x1c)? == 0
                        || dc.mem.u32(row + 0x5c)? != 0 || item.marker.is_none()
                    {
                        last.pool.clear();
                        break;
                    }
                    last.pool.push(item);
                }
            }
            if !strikes.is_empty() {
                stages.push(strikes);
            }
        }
        ensure!(!stages.is_empty(), "player-default-combo has no stages");
        let intro_sync = allowed.into_iter().map(|id| {
            let id = id.filter(|&id| id != 0)?;
            let mut choices = sync.iter().filter(|s| s.npc == id);
            let pick = *choices.next()?;
            choices.next().is_none().then_some(pick)
        }).collect();
        let mut front_link = front_link.filter(|link| link.pool.len() == 10);
        if let Some(link) = &mut front_link {
            link.finish = link.finish.take().filter(|last| last.pool.len() == 5);
        }
        Ok(Self { stages, intro_seconds, intro_sync, front_link })
    }

    pub(crate) fn following_intro(&self, intro: Strike) -> Option<Strike> {
        let row = self.stages.first()?.iter().position(|&s| s == intro)?;
        *self.intro_sync.get(row)?
    }

    /// The stage a press at `now` starts against `target`, given the
    /// running combo: the next stage within the window, else the intro;
    /// `None` when pressed too soon after the last strike.
    pub fn next_stage(&self, running: Option<&ComboState>, target: u32, now: f64) -> Option<usize> {
        match running {
            Some(s) if s.target == target && now - s.at < PRESS_AFTER => None,
            Some(s) if s.target == target && now - s.at <= LAPSE && s.stage + 1 < self.stages.len() => Some(s.stage + 1),
            _ => Some(0),
        }
    }

    pub fn is_finish(&self, stage: usize) -> bool {
        stage + 1 == self.stages.len()
    }
}

/// The running combo: its target, stage and the time of the last strike.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComboState {
    pub target: u32,
    pub stage: usize,
    pub at: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_advance_and_lapse() {
        let s = Strike { hero: 1, npc: 2 };
        let c = Combo { stages: vec![vec![s]; 4], ..Default::default() };
        assert_eq!(c.next_stage(None, 7, 0.), Some(0));
        let run = ComboState { target: 7, stage: 0, at: 0. };
        assert_eq!(c.next_stage(Some(&run), 7, 0.1), None);
        assert_eq!(c.next_stage(Some(&run), 7, 0.5), Some(1));
        assert_eq!(c.next_stage(Some(&run), 8, 0.5), Some(0));
        assert_eq!(c.next_stage(Some(&run), 7, 2.), Some(0));
        let last = ComboState { target: 7, stage: 3, at: 0. };
        assert_eq!(c.next_stage(Some(&last), 7, 0.5), Some(0));
        assert!(c.is_finish(3));
    }
}
