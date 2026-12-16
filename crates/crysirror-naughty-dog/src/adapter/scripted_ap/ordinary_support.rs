// SPDX-License-Identifier: MPL-2.0
//! The ordinary Rescuer's previous support query, as observed by Stage.
//! BCAS20097 enqueues at 1B9514, submits at 1E2590/1DAC90, retrieves
//! at the next 1E0B70/1DA9C0, then 1B9418 reads the populated slot.
//! A completed hosted geometry query is not necessarily a complete
//! retail physics result for the whole collidable set.
use super::super::{Npc, Stage, npc_nav_controller};
use super::{ActorInstance, ClockSample, ordinary_support_sensor_root, ordinary_support_source};
use crate::ground::{NpcSupportRay, RayHit};
use glam::Vec3;
use std::collections::HashMap;

/// Sensor slot 0 of the concrete Actor. The NAV selection epoch is not
/// part of 1DA9C0's Actor+56 and request-index identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SensorOwner {
    pub(super) actor: ActorInstance,
    pub(super) drawable: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Owner {
    pub(super) actor: ActorInstance,
    pub(super) drawable: u32,
    pub(super) control: npc_nav_controller::Ticket,
}

impl Owner {
    fn sensor(self) -> SensorOwner { SensorOwner { actor: self.actor, drawable: self.drawable } }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ReturnedStaticRay {
    pub(super) owner: Owner,
    pub(super) submitted: ClockSample,
    pub(super) read: ClockSample,
    pub(super) index: u16,
    pub(super) start: Vec3,
    pub(super) end: Vec3,
    pub(super) metres: f32,
    pub(super) normal: Vec3,
    pub(super) pat: u32,
    pub(super) resolved_static_support: Option<StaticSupport>,
}

/// Positive static BG receipt from a unique admitted native shape.
/// 3A9A10 emitted no live weak owner. This is not the +441 reconcile
/// latch (1B961C checks +6232, +512 and the character's virtual).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StaticSupport {
    pub(super) material_slot: u16,
    pub(super) actor_tag: u32,
    pub(super) height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum ReturnStatus {
    /// No supported provider admitted this request (stock index -1).
    Pending,
    /// A submitted return no longer belongs to this actor/batch/clock.
    Discarded,
    /// The actual synchronous hosted provider completed. Don't infer
    /// native miss, +441 or a weak owner from this result.
    Miss,
    Hit { entity: Option<u32>, hit: RayHit, native_tag: Option<u16> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Receipt {
    pub(super) owner: SensorOwner,
    pub(super) submitted: ClockSample,
    pub(super) read: ClockSample,
    pub(super) index: Option<u16>,
    pub(super) status: ReturnStatus,
    start: Vec3,
    end: Vec3,
    /// Independent evidence required by the existing world-motion lane.
    motion: Option<Owner>,
}

struct Queued {
    sensor: SensorOwner,
    motion: Option<Owner>,
    ray: Option<(u16, NpcSupportRay)>,
}

#[derive(Default)]
pub(in crate::adapter) struct OrdinarySupportBatch {
    pending_frame: Option<(ClockSample, Option<usize>)>,
    pending: Vec<Queued>,
    returned_frame: Option<ClockSample>,
    returned: HashMap<u32, Receipt>,
}

impl OrdinarySupportBatch {
    pub(in crate::adapter) fn clear(&mut self) {
        self.pending_frame = None;
        self.pending.clear();
        self.returned_frame = None;
        self.returned.clear();
    }

    pub(in crate::adapter) fn retire(&mut self, owner: ActorInstance) {
        // Keep outstanding indices of later actors stable. The exact
        // generation is rejected at retrieval after the real retirement.
        self.returned.retain(|_, receipt| receipt.owner.actor != owner);
    }

    fn read_previous(
        &mut self, clock: ClockSample, palette: Option<usize>,
        live: impl Fn(SensorOwner) -> bool,
    ) {
        if self.returned_frame == Some(clock) { return; }
        self.returned_frame = Some(clock);
        self.returned.clear();
        let Some((submitted, prior_palette)) = self.pending_frame.take() else { return; };
        for row in self.pending.drain(..) {
            let current = live(row.sensor)
                && submitted.epoch.checked_add(1) == Some(clock.epoch)
                && (clock.frame - submitted.frame - f64::from(clock.seconds)).abs() <= 1e-7;
            let (index, start, end, status) = match row.ray {
                Some((i, ray)) => {
                    let status = if !current || palette != prior_palette || !ray.static_prepared
                        || !ray.from.is_finite() || !ray.to.is_finite() || ray.from == ray.to {
                        ReturnStatus::Discarded
                    } else if let Some((entity, hit)) = ray.hit {
                        if !Vec3::from_array(hit.normal).is_finite() || !(0. ..=1.).contains(&hit.t) {
                            ReturnStatus::Discarded
                        } else {
                            ReturnStatus::Hit { entity, hit, native_tag: ray.native_ordinary_tag }
                        }
                    } else {
                        ReturnStatus::Miss
                    };
                    (Some(i), ray.from, ray.to, status)
                }
                None => (None, Vec3::ZERO, Vec3::ZERO,
                    if current { ReturnStatus::Pending } else { ReturnStatus::Discarded }),
            };
            self.returned.insert(row.sensor.actor.object, Receipt { owner: row.sensor, submitted, read: clock,
                index, start, end, status, motion: row.motion });
        }
    }
}

fn clock(stage: &Stage, seconds: f32) -> Option<ClockSample> {
    stage.scripted_ap_clock.sample.filter(|s| s.frame == stage.now && s.seconds == seconds)
}

fn sensor_owner(stage: &Stage, npc: &Npc) -> Option<SensorOwner> {
    let object = npc.name;
    (!npc.guardian && stage.npc_spawners.contains(&object)
        && stage.spawners.get(&object).is_some_and(|s| s.process_type == super::sid("Rescuer"))
        && stage.entities.get(&object).is_some_and(|ids| ids.contains(&npc.entity)))
        .then(|| SensorOwner {
            actor: ActorInstance { object, generation: stage.binding_generations.get(&object)
                .copied().unwrap_or_default() },
            drawable: npc.entity,
        })
}

/// Consume only the immediately preceding actual physics batch. Script
/// ownership and private NAV resets don't invalidate an Actor's sensor;
/// a retired Actor, missing body, or nonmatching batch/clock still does.
pub(in crate::adapter) fn read_previous_support(stage: &mut Stage, npcs: &[Npc], seconds: f32) {
    let Some(clock) = clock(stage, seconds) else {
        stage.ordinary_support_batch.clear();
        return;
    };
    let mut batch = std::mem::take(&mut stage.ordinary_support_batch);
    let palette = stage.ground.prepared_npc_support_palette();
    batch.read_previous(clock, palette, |sensor| {
        npcs.iter().find(|npc| npc.name == sensor.actor.object && npc.entity == sensor.drawable)
            .and_then(|npc| sensor_owner(stage, npc)) == Some(sensor)
    });
    stage.ordinary_support_batch = batch;
}

/// Called after the existing prop/collision publication. A non-admitted
/// provider produces no result index; an actual query miss has one.
pub(super) fn queue_support_after_props(stage: &mut Stage, npcs: &[Npc], seconds: f32) {
    let Some(clock) = clock(stage, seconds) else {
        stage.ordinary_support_batch.clear();
        return;
    };
    let mut batch = std::mem::take(&mut stage.ordinary_support_batch);
    if batch.returned_frame == Some(clock) && batch.pending_frame.is_none() {
        let palette = stage.ground.prepared_npc_support_palette();
        batch.pending_frame = Some((clock, palette));
        let mut source = HashMap::<u32, Option<(SensorOwner, Option<Owner>, Vec3)>>::new();
        for npc in npcs {
            let Some(sensor) = sensor_owner(stage, npc) else { continue; };
            let body = ordinary_support_source(stage, npc).map(|(owner, root)| (Some(owner), root))
                .or_else(|| ordinary_support_sensor_root(stage, npc, sensor.actor).map(|root| (None, root)));
            let Some((motion, root)) = body else { continue; };
            let submitted = (sensor, motion, root);
            source.entry(sensor.actor.object)
                .and_modify(|old| if *old != Some(submitted) { *old = None; })
                .or_insert(Some(submitted));
        }
        // Stable submission order; ambiguous drawable ownership is not
        // silently decided by which mesh occurs first.
        for npc in npcs {
            if let Some(Some((sensor, motion, root))) = source.remove(&npc.name) {
                let ray = palette.and_then(|_| u16::try_from(batch.pending.len()).ok())
                    .filter(|i| *i <= i16::MAX as u16)
                    .map(|i| (i, stage.ground.npc_support_ray(root, Vec3::Y)));
                batch.pending.push(Queued { sensor, motion, ray });
            }
        }
    }
    stage.ordinary_support_batch = batch;
}

/// Retained raw receipt for the current live Actor; separate from
/// movement admission and immutable throughout one return phase.
pub(super) fn observed_receipt(stage: &Stage, npc: &Npc, seconds: f32) -> Option<Receipt> {
    receipt_for_owner(stage, sensor_owner(stage, npc)?, seconds)
}

pub(super) fn receipt_for_owner(stage: &Stage, owner: SensorOwner, seconds: f32) -> Option<Receipt> {
    let clock = clock(stage, seconds)?;
    let row = *stage.ordinary_support_batch.returned.get(&owner.actor.object)?;
    (row.owner == owner && row.read == clock).then_some(row)
}

pub(super) fn observed_previous_support(stage: &Stage, npc: &Npc, seconds: f32) -> Option<ReturnedStaticRay> {
    let (owner, _) = ordinary_support_source(stage, npc)?;
    let row = observed_receipt(stage, npc, seconds)?;
    let ReturnStatus::Hit { entity: None, hit, native_tag } = row.status else { return None; };
    if row.motion != Some(owner) || row.owner != owner.sensor() { return None; }
    let normal = Vec3::from_array(hit.normal);
    let metres = hit.t * row.start.distance(row.end);
    if !metres.is_finite() { return None; }
    Some(ReturnedStaticRay { owner, submitted: row.submitted, read: row.read,
        index: row.index?, start: row.start, end: row.end, metres, normal, pat: hit.pat,
        resolved_static_support: native_tag.map(|tag| StaticSupport {
            material_slot: tag,
            actor_tag: if tag == 0 { 256 } else { u32::from(tag) },
            height: row.start.y + ((row.end.y - row.start.y).signum() * metres),
        }),
    })
}
