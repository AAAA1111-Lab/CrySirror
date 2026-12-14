// SPDX-License-Identifier: MPL-2.0
//! Resolve a mixed primary query only where the result is independent of
//! overlapping-body order. Native 5DB9E0 -> 6C5258 casts radius 2 from
//! locator + Y along one metre of forward. 6C3CA0 calls 3ACB28 first:
//! order the records by +1C, retaining only the minimum + .0001 window.
//! When one actor alone overlaps and is entering, no later swept actor
//! can win. Do NOT filter allies before arbitration. No inference for
//! touching/ties, two starting actors, absent shapes or scripted poses.

use super::{Npc, Stage};
use crate::character_physics::Rig;
use glam::{Mat4, Vec3};

const KEEP: f32 = 0.0001;

#[derive(Default, Debug)]
struct Separation {
    minimum: Option<f32>,
    entering: bool,
}

impl Separation {
    fn add(&mut self, ends: [Vec3; 2], radius: f32, center: Vec3, forward: Vec3) -> Option<()> {
        let [a, b] = ends;
        if !a.is_finite() || !b.is_finite() || !radius.is_finite() || radius <= 0.0 {
            return None;
        }
        let axis = b - a;
        let length = axis.length_squared();
        let t = if length > 0.0 {
            ((center - a).dot(axis) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let normal = center - (a + t * axis);
        let gap = normal.length() - (2.0 + radius);
        if !gap.is_finite() {
            return None;
        }
        self.minimum = Some(self.minimum.map_or(gap, |old| old.min(gap)));
        // The moving collector (HavokWwsSpherecast 4244..4284)
        // needs an inward delta for a penetrating start.
        if gap < 0.0 && forward.dot(normal.try_normalize()?) < -f32::EPSILON {
            self.entering = true;
        }
        Some(())
    }

    fn initial(&self) -> Option<bool> {
        // Cast length = 1, so an outside gap greater than KEEP cannot
        // possibly be reached inside the result tie window, at any angle.
        match self.minimum? {
            gap if gap > KEEP => Some(false),
            gap if gap < 0.0 && self.entering => Some(true),
            _ => None,
        }
    }
}

fn separation(rig: &Rig, palette: &[Mat4], center: Vec3, forward: Vec3) -> Option<Separation> {
    if palette.len() != rig.bodies.len() {
        return None;
    }
    let mut result = Separation::default();
    for (body, matrix) in rig.bodies.iter().zip(palette) {
        result.add(
            body.ends.map(|end| matrix.transform_point3(end)),
            body.radius,
            center,
            forward,
        )?;
    }
    Some(result)
}

fn classify(
    stage: &Stage,
    npcs: &[Npc],
    actor: u32,
    center: Vec3,
    forward: Vec3,
) -> Option<Separation> {
    // Use the last submitted ordinary controller layers, once per
    // multipart actor. The separate ragdoll/death controller is not run.
    let npc = npcs
        .iter()
        .find(|n| n.name == actor && !n.pair_pose.is_empty())?;
    let library = stage
        .physical_rigs
        .get(&npc.rig)
        .or_else(|| stage.pair_rigs.get(&npc.rig))?;
    let model = &library.animation.base;
    let layers = npc
        .pair_pose
        .iter()
        .map(|l| {
            let clip = model.animations.iter().find(|c| c.name == l.clip)?;
            Some(crysirror_asset::anim::PoseLayer {
                clip,
                time: l.time,
                weight: l.weight,
                looping: true,
                layer: u32::from(l.partial),
                additive: l.additive,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let joints = crysirror_asset::anim::global_pose(
        model,
        &crysirror_asset::anim::local_pose_layered(model, &layers),
    );
    let frame = *stage.poses.get(&actor)?;
    let palette = library.rig.seed(frame, &joints).ok()?;
    separation(&library.rig, &palette, center, forward)
}

fn unique(samples: impl Iterator<Item = (u32, Option<Separation>)>) -> Option<u32> {
    let mut first = None;
    for (actor, sample) in samples {
        if sample?.initial()? && first.replace(actor).is_some() {
            return None;
        }
    }
    first
}

pub(super) fn first(
    stage: &Stage,
    npcs: &[Npc],
    actors: impl Iterator<Item = u32>,
    hero: Vec3,
    forward: Vec3,
) -> Option<u32> {
    let trace = std::env::var_os("ND_TRACE_COVER_PAIR").is_some();
    unique(actors.map(|id| {
        let test = classify(stage, npcs, id, hero + Vec3::Y, forward);
        if trace {
            let controller = npcs.iter().find(|n|n.name==id).map(|n| (&n.rig, n.pair_pose.iter().map(|l| (&l.clip,l.time,l.weight,l.partial,l.additive)).collect::<Vec<_>>()));
            eprintln!("nd-paired-contact now={:.3} actor={id:08x} {test:?} controller={controller:?} pose={:?} script={:?}", stage.now, stage.poses.get(&id), stage.animations.get(&id).map(|a|a.serial));
        }
        (id, test)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(z: f32) -> Option<Separation> {
        let mut test = Separation::default();
        test.add(
            [Vec3::new(0., -1., z), Vec3::new(0., 1., z)],
            0.125,
            Vec3::ZERO,
            Vec3::Z,
        )?;
        Some(test)
    }

    #[test]
    fn only_one_inward_start_can_exclude_later_hits() {
        for (first, late) in [(8, 3), (3, 8)] {
            assert_eq!(
                unique([(first, at(1.5)), (late, at(2.25))].into_iter()),
                Some(first)
            );
            assert_eq!(
                unique([(late, at(2.25)), (first, at(1.5))].into_iter()),
                Some(first)
            );
        }
        for unclear in [
            None,
            at(1.4),
            at(-1.4),
            at(2.125),
            at(2.12505),
            at(f32::NAN),
        ] {
            assert_eq!(unique([(8, at(1.5)), (3, unclear)].into_iter()), None);
        }
        assert_eq!(unique([(8, at(2.5)), (3, at(2.75))].into_iter()), None);
    }
}
