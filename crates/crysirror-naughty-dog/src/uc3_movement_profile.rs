// SPDX-License-Identifier: MPL-2.0
//! BCAS25009 native player movement configuration. These are the authored
//! locomotion rows in player-anim-settings, not UC2's anim-player selector table.
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

const MODULE: u32 = sid("player-anim-settings");
const TABLE: u32 = sid("*player-movement-anim-list*");
const TABLE_TYPE: u32 = 0xec54_80ea;
const ROW_BYTES: u32 = 232;
const DEFAULT_MOVEMENT: u32 = sid("run");

// Original neutral mode-zero entries 10, 12–20 from the run/walk
// stealth overlays. Retain only locomotion here, not weapon/aim branches.
const GROUND_KEYS: [u32; 10] = [
    sid("relaxed-run"), sid("relaxed-run^idle"),
    sid("relaxed-idle^run-r"), sid("relaxed-idle^run-45-r"),
    sid("relaxed-idle^run-90-r"), sid("relaxed-idle^run-135-r"),
    sid("relaxed-idle^run-180-r"), sid("relaxed-idle^run-45-l"),
    sid("relaxed-idle^run-90-l"), sid("relaxed-idle^run-135-l"),
];

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StealthGround([u32; GROUND_KEYS.len()]);

impl StealthGround {
    pub(crate) fn clip(self, logical: u32) -> Option<u32> {
        GROUND_KEYS.iter().position(|&k| k == logical)
            .map(|i| self.0[i]).filter(|&id| id != 0)
    }
}

pub(crate) fn is_stealth_ground_transition(logical: u32) -> bool {
    GROUND_KEYS[1..].contains(&logical)
}

#[derive(Clone, Debug)]
pub(crate) struct Catalog {
    speed: HashMap<u32, f32>,
    stealth_ground: HashMap<u32, StealthGround>,
}

impl Catalog {
    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module = dc.load(MODULE, bytes)?.clone();
        ensure!(dc.uc3 && !dc.uc1, "UC3 movement table requires UC3 layout");
        let mem = &dc.mem;
        let within = |p: u32, n: u32| p.checked_sub(module.base)
            .and_then(|offset| offset.checked_add(n)).is_some_and(|end| end <= module.len);
        let &(key, table) = module.entries.iter().find(|&&(key, _)| key == TABLE)
            .context("missing native UC3 movement table")?;
        ensure!(dc.symbols.get(&key) == Some(&table) && within(table, 8)
            && mem.type_of(table)? == TABLE_TYPE, "invalid UC3 movement table");
        let (rows, count) = (mem.u32(table)?, mem.u32(table + 4)?);
        ensure!(count != 0 && count <= 256 && within(rows, ROW_BYTES * count),
            "invalid UC3 movement rows");
        let mut speed = HashMap::with_capacity(count as usize);
        let mut stealth_ground = HashMap::new();
        for row in (0..count).map(|i| rows + ROW_BYTES * i) {
            // 4B7D70/80 searches 232-byte rows by SID +100. 4BCDA8 /
            // 4BCDB0 read the selected rows' authored scalar at +56.
            let (id, source, value) = (mem.u32(row + 100)?, mem.u32(row + 116)?, mem.f32(row + 56)?);
            ensure!(within(source, 1), "UC3 movement name outside installed module");
            let name = mem.cstr(source)?;
            ensure!(!name.is_empty() && within(source, u32::try_from(name.len())? + 1)
                && id == sid(&name) && id != 0 && value.is_finite() && value > 0.,
                "invalid UC3 movement row {name:?}");
            ensure!(speed.insert(id, value).is_none(), "duplicate UC3 movement row {name:?}");
            if let Some(expected) = match id {
                k if k == sid("walk-stealth") => Some(sid("anim-overlay-move-walk-stealth")),
                k if k == sid("run-stealth") => Some(sid("anim-overlay-move-run-stealth")),
                _ => None,
            } {
                // 4B7E04 takes this overlay SID at +120 from the live
                // gait descriptor. It is not a selector index in anim-player.
                let overlay = mem.u32(row + 120)?;
                let record = dc.symbols.get(&overlay).copied()
                    .filter(|&at| overlay == expected && within(at, 16)
                        && mem.type_of(at).ok() == Some(0x65fa_07c0));
                if let Some(at) = record {
                    let (records, count) = (mem.u32(at)?, mem.u32(at + 4)?);
                    if mem.u32(at + 8)? == 0x0b7a_d9b2 && mem.u32(at + 12)? == overlay
                        && (1..=256).contains(&count) && within(records, 20 * count)
                    {
                        let mut mapping = StealthGround::default();
                        let mut first = [true; GROUND_KEYS.len()];
                        for i in 0..count {
                            let entry = records + 20 * i;
                            let logical = mem.u32(entry)?;
                            let Some(slot) = GROUND_KEYS.iter().position(|&k| k == logical) else { continue };
                            if !first[slot] { continue; }
                            // 7CBB10 skips modes 1/2 for this lookup.
                            // Mode 3 can append another selector, so keep
                            // that more general resolution out of this path.
                            match mem.u32(entry + 8)? >> 24 {
                                1 | 2 => continue,
                                0 if mem.u32(entry + 12)? == 0 && mem.u32(entry + 16)? == 0 => {
                                    mapping.0[slot] = mem.u32(entry + 4)?;
                                }
                                _ => {}
                            }
                            first[slot] = false;
                        }
                        stealth_ground.insert(id, mapping);
                    }
                }
            }
        }
        ensure!(speed.contains_key(&DEFAULT_MOVEMENT), "missing UC3 run fallback");
        Ok(Self { speed, stealth_ground })
    }

    /// 4B7DA4..DB8 restarts the lookup at authored run if a movement ID
    /// is absent. No host-derived speed is used.
    pub(crate) fn speed(&self, movement: u32) -> f32 {
        self.speed.get(&movement).copied().unwrap_or(self.speed[&DEFAULT_MOVEMENT])
    }

    pub(crate) fn stealth_ground(&self, gait: u32) -> Option<StealthGround> {
        self.stealth_ground.get(&gait).copied()
    }

    pub(crate) fn stealth_ground_bindings(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.stealth_ground.values().flat_map(|overlay| {
            GROUND_KEYS.into_iter().zip(overlay.0).filter(|&(_, id)| id != 0)
        })
    }

    pub(crate) fn contains_gait(&self, movement: u32) -> bool {
        self.speed.contains_key(&movement)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize { self.speed.len() }
}

// 4BC560, ordinary position move (flag +96 clear): measure the full
// authored displacement, not a point clamped onto the player's old plane.
pub(crate) const MOVE_ARRIVAL_DISTANCE: f32 = 0.5;

impl Catalog {
    pub(crate) fn directed_speed(&self, near: u32, far: u32, distance: f32, requested: f32) -> f32 {
        // Ordinary branch, 4BD08C..C4. The primary row is the near bound;
        // the far bound cannot be lower than it. Request caps each before
        // the original interpolation, rather than modifying raw stick input.
        let primary = self.speed(near);
        let maximum = primary.max(self.speed(far));
        let requested = if requested <= 0. { 4. } else { requested };
        let t = ((distance - 1.) * 0.5).clamp(0., 1.);
        let (near, far) = (primary.min(requested), maximum.min(requested));
        near * (1. - t) + far * t
    }
}

pub(crate) const KITCHEN_TARGET: u32 = sid("pos-drake-into-kitchen-1");

/// The admitted ordinary London route copies its target into the player
/// controller, separately from physical input and other script/AP owners.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Directed {
    target: glam::Vec3,
    speed: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DirectedSample {
    pub target: glam::Vec3,
    pub speed: f32,
    pub running: bool,
}

impl Directed {
    pub(crate) fn new(target: [f32; 3], speed: f32) -> Option<Self> {
        let target = glam::Vec3::from(target);
        (target.is_finite() && speed.is_finite()).then_some(Self { target, speed })
    }
    pub(crate) fn arrived(self, position: [f32; 3]) -> bool {
        self.target.distance_squared(position.into()) < MOVE_ARRIVAL_DISTANCE.powi(2)
    }
    pub(crate) fn sample(self, position: [f32;3], catalog: &Catalog, movement: [u32;2]) -> Option<DirectedSample> {
        if self.arrived(position) { return None; }
        let [walk, run] = [if movement[0] != 0 { movement[0] } else { sid("walk") },
            if movement[1] != 0 { movement[1] } else { sid("run") }];
        // Default competition is resolved by 4B7C5C/6C. Its mode
        // provider returns the run slot (4B83B0, 11B0054) for +144,
        // and the walk slot (4B6FB8, 11B0058) for +148. Alternate
        // carrying/shield modes are not admitted by this route.
        let distance = self.target.distance(position.into());
        if !distance.is_finite() { return None; }
        let speed = catalog.directed_speed(run,walk,distance,self.speed);
        Some(DirectedSample { target: self.target, speed, running: speed > catalog.speed(walk) })
    }
}

pub(crate) const LONDON_PICKUP_TARGET: u32 = sid("pos-drake-move-to-sully-pickup-1");

/// BCAS25009 512D68 -> 5771D0: an asynchronous full transform, unlike
/// BCAS20097's similarly-named suspending native. The two writer modes share
/// the actor destination but differ at packet +96; don't model this as the
/// kitchen animation command or as a StateScript receipt.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Precise {
    pub generation: u64,
    pub target: glam::Vec3,
    pub rotation: [f32; 4],
    progress: Option<(glam::Vec3, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PreciseUpdate {
    Approach,
    Arrived,
    Relocate,
}

impl Precise {
    pub(crate) fn new(generation: u64, point: [f32; 3], rotation: [f32; 4]) -> Option<Self> {
        let target = glam::Vec3::from(point);
        (target.is_finite() && rotation.into_iter().all(f32::is_finite))
            .then_some(Self { generation, target, rotation, progress: None })
    }

    pub(crate) fn arrived(self, position: [f32; 3]) -> bool {
        self.target.distance_squared(position.into()) < 0.25
    }

    pub(crate) fn update(&mut self, position: [f32; 3], tick: u64) -> PreciseUpdate {
        let position = glam::Vec3::from(position);
        // 4BCAAC updates the receipt's timer and world transform only if
        // actual displacement since its stored sample is strictly > 1m.
        // A new skill records the initial point and tick (4BC298..B8).
        let (origin, time) = self.progress.get_or_insert((position, tick));
        if origin.distance_squared(position) > 1. {
            (*origin, *time) = (position, tick);
        }
        // 4BCAEC compares elapsed native ticks before testing the locator
        // threshold. 8401DC relocates the actor's position only.
        if tick.saturating_sub(*time) > 1500 {
            return PreciseUpdate::Relocate;
        }
        // Packet +96 set: 4BC68C does not require the facing-dot/exit-idle
        // decision of ordinary movement. This is XYZ, not planar.
        if self.arrived(position.to_array()) { PreciseUpdate::Arrived } else { PreciseUpdate::Approach }
    }

    pub(crate) fn sample(self, catalog: &Catalog, movement: [u32; 2], base_idle: bool) -> DirectedSample {
        let [walk, run] = [if movement[0] != 0 { movement[0] } else { sid("walk") },
            if movement[1] != 0 { movement[1] } else { sid("run") }];
        // 4BCD04 first caps the larger of the two authored row speeds by
        // packet +100 (zero requested speed became 4 at 4BC944). In +96
        // mode 4BCDDC/DF8 admits that speed only for the native base idle.
        let speed = if base_idle { catalog.speed(run).max(catalog.speed(walk)).min(4.) } else { 0. };
        DirectedSample { target: self.target, speed, running: speed > catalog.speed(walk) }
    }
}

#[cfg(test)]
#[test]
fn precise_actor_alignment_uses_native_displacement_clock_and_full_locator_distance() {
    use PreciseUpdate::*;
    let rot = [0., 0., 0., 1.];
    let mut order = Precise::new(7, [8., 2., 0.], rot).unwrap();
    assert_eq!((order.generation, order.rotation), (7, rot));
    assert!(!order.arrived([8., 2.5, 0.]));
    assert!(!order.arrived([8., 2., 0.5]));
    assert!(order.arrived([8., 2.499, 0.]));
    assert!(order.arrived([8., 2., 0.499]));
    assert_eq!(order.update([0., 0., 0.], 300), Approach);
    assert_eq!(order.update([1., 0., 0.], 1800), Approach);
    assert_eq!(order.update([1., 0., 0.], 1801), Relocate);
    assert_eq!(order.update([1.001, 0., 0.], 1801), Approach);
    assert_eq!(order.update([1.001, 0., 0.], 3301), Approach);
    assert_eq!(order.update([1.001, 0., 0.], 3302), Relocate);
    assert_eq!(order.update([8., 2., 0.], 3302), Arrived);
}
