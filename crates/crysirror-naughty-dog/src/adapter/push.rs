// SPDX-License-Identifier: MPL-2.0
//! A movable low edge belongs to one live SimpleActor. It is not a
//! static cover point or a request to advance a script by task name.
use super::*;
use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Debug)]
pub(super) struct PushContact {
    pub(super) owner: u32,
    pub(super) generation: u64,
    pub(super) body: u32,
    pub(super) edge: usize,
    pub(super) rate: Option<f32>,
}

/// EdgeExitOver captures a *new* AP at the projected top edge. This is
/// not the foot-height frame used to carry the body while pushing.
#[derive(Clone, Copy, Debug)]
pub(super) struct EdgeClimb {
    pub(super) position: Vec3,
    pub(super) direction: Vec3,
    pub(super) rise: f32,
}

impl PushContact {
    /// Resting EdgeCover only. 55F844 first checks push eligibility,
    /// then 558168 + 55331C and 562A28. 56AAF8 result zero selects a
    /// climb. Two clear casts there need the separate landing/evade
    /// selector; do not turn that case into a climb.
    pub(super) fn climb(self, stage: &Stage, at: Vec3, movement: Vec3) -> Result<Option<EdgeClimb>> {
        let Some(e) = self.feature(stage) else { return Ok(None) };
        let axis = (e.p1 - e.p0).normalize_or_zero();
        let direction = -e.n1.with_y(0.).normalize_or_zero();
        if axis.y.abs() > 1e-3 || axis.length_squared() < 0.99 || direction.dot(movement) <= 0.7 {
            return Ok(None);
        }
        // 56B1E8 -> 4F6924 -> 29AF4, 378CBC -> 12350 -> 29A1C.
        let position = e.p0 + axis * ((at - e.p0).dot(axis).clamp(0., e.p1.distance(e.p0)));
        let rise = position.y - at.y;
        if !(0.0..=1.6).contains(&rise)
            || stage.ground.sphere_cast(position + Vec3::Y * 0.43 - direction * 0.5, direction, 0.2)?.is_some()
        {
            return Ok(None);
        }
        let start = at + Vec3::Y * 1.75;
        let forward = direction * 1.6;
        if stage.ground.sphere_cast(start, forward, 0.2)?.is_none()
            && stage.ground.sphere_cast(start + forward, -Vec3::Y * 0.75, 0.5)?.is_none()
        {
            return Ok(None);
        }
        Ok(Some(EdgeClimb { position, direction, rise }))
    }

    pub(super) fn feature(self, stage: &Stage) -> Option<crate::collision::Edge> {
        if !stage.object_spawned(self.owner)
            || self.generation != stage.binding_generation(self.owner)
            || !stage.entities.get(&self.owner)?.contains(&self.body)
        {
            return None;
        }
        let e = stage.ground.edge(Some(self.body), self.edge)?;
        (e.n0.y >= std::f32::consts::FRAC_1_SQRT_2).then_some(e)
    }

    // 56B9D8 → 500640/500A04. The provisional position is the AP
    // at the edge, not the visible player's centre. The wall sweep can
    // refine it even when the lower wall is not vertical.
    fn placement(self, stage: &Stage, near: Vec3) -> Result<Option<(Vec3, Vec3)>> {
        let Some(e) = self.feature(stage) else {
            return Ok(None);
        };
        let tangent = (e.p1 - e.p0).normalize_or_zero();
        let outward = e.n1.with_y(0.).normalize_or_zero();
        if tangent.y.abs() > 1e-3
            || tangent.length_squared() < 0.99
            || outward.length_squared() < 0.99
        {
            return Ok(None);
        }
        let at = (near - e.p0).dot(tangent).clamp(0., e.p0.distance(e.p1));
        let origin = e.p0 + tangent * at + outward * 0.5;
        let down = -2. * Vec3::Y;
        let Some(floor) = stage.ground.sphere_cast(origin, down, 0.1)? else {
            return Ok(None);
        };
        let y = (origin + down * floor.t).y - 0.1;
        let side = stage
            .ground
            .sphere_cast(origin - Vec3::Y * 0.35, -outward * 0.55, 0.2)?;
        let anchor = origin.with_y(y) - outward * side.map_or(0.5, |hit| 0.55 * hit.t + 0.2);
        Ok(Some((anchor, -outward)))
    }

    pub(super) fn acquire(
        stage: &Stage,
        here: Vec3,
        facing: Vec3,
    ) -> Result<Option<(Self, crate::nav::Cover)>> {
        let candidates = stage.ground.edges_near(here, 3.5);
        let mut best = None;
        for (index, e, entity) in candidates {
            let Some(id) = entity else { continue };
            if e.flags & 0x10 == 0 || !stage.ground.query_edge(entity, index, &e) {
                continue;
            }
            let Some(&owner) = stage
                .entities
                .iter()
                .find_map(|(owner, ids)| ids.contains(&id).then_some(owner))
            else {
                continue;
            };
            if !matches!(stage.property(owner, 0x0198_61c9), Some(Property::Int(x)) if x!=0)
                || !stage
                    .spawners
                    .get(&owner)
                    .is_some_and(|s| s.process_type == sid("SimpleActor"))
            {
                continue;
            }
            let contact = Self {
                owner,
                generation: stage.binding_generation(owner),
                body: id,
                edge: index,
                rate: None,
            };
            let Some((dist, mut target)) = low_edge_candidate(&stage.ground, &e, here, facing)?
            else {
                continue;
            };
            let Some((pos, dir)) = contact.placement(stage, target.position)? else {
                continue;
            };
            target.position = pos;
            target.direction = dir;
            if best.as_ref().is_none_or(|&(d, _, _)| dist < d) {
                best = Some((dist, contact, target))
            }
        }
        Ok(best.map(|(_, c, p)| (c, p)))
    }

    pub(super) fn permits(
        self,
        stage: &Stage,
        movement: [f32; 2],
        rt: &mut crate::ss::Runtime,
    ) -> Result<bool> {
        let Some(c) = &stage.player_cover_point else {
            return Ok(false);
        };
        // 558168/5580A4 compare the (unnormalized) input with AP +Z.
        if c.direction.dot(Vec3::new(movement[0], 0., movement[1])) <= 0.7
            || self.feature(stage).is_none()
            || !matches!(stage.property(self.owner, 0x0198_61c9), Some(Property::Int(x)) if x!=0)
        {
            return Ok(false);
        }
        Ok(!rt.edge_push_veto(self.owner)?)
    }

    // 55D1C0 → F4B5C → 2B8F8 translates the feature OWNER by the
    // length of 2EDBA0, along the live AP's horizontal forward. The
    // object's own clip can animate its wheels, not its world placement.
    pub(super) fn advance(
        self,
        stage: &mut Stage,
        distance: f32,
        world: &mut Vec<serde_json::Value>,
    ) -> Result<Option<Vec3>> {
        let Some(c) = &stage.player_cover_point else {
            return Ok(None);
        };
        let Some((at, dir)) = self.placement(stage, c.position)? else {
            return Ok(None);
        };
        let step = dir * distance;
        if distance > 0. {
            let Some(current) = stage.ground.body_transform(self.body) else {
                return Ok(None);
            };
            let delta = Mat4::from_translation(step);
            let next = delta * current;
            // Persist the owner translation into the current SimpleActor
            // clip's base; subsequent joint sampling must not undo it.
            if let Some(a) = stage.animations.get_mut(&self.owner) {
                if a.support_base.is_some()
                    || a.options.binding.is_some()
                    || a.options.locator.is_some()
                {
                    return Ok(None);
                }
                if let Some((_, _, base)) = &mut a.root {
                    *base = delta * *base;
                }
            }
            stage.poses.insert(self.owner, next);
            let (_, r, pos) = next.to_scale_rotation_translation();
            let (x, y, z) = r.to_euler(glam::EulerRot::XYZ);
            for &id in stage.entities[&self.owner].iter() {
                stage.ground.move_body(id, next.to_cols_array());
                world.push(json!({"op":"set_transform", "id":id, "transform":{
                    "translation":pos.to_array(), "rotation_degrees":[x.to_degrees(), y.to_degrees(), z.to_degrees()]
                }}));
            }
        }
        let point = stage.player_cover_point.as_mut().unwrap();
        point.direction = dir;
        point.position = at + step;
        Ok(Some(point.position))
    }
}
