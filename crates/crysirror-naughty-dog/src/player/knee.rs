// SPDX-License-Identifier: MPL-2.0
//! Braced straight-back, static lip branch of FromEdgeGrabKneeJump.
//! The scripted spawner enables the audited case; it is not the landing
//! locator. 6E5578 retains the winning *feature point* and 6F1DF8
//! backs out the first transform of the contact clip from its AP.
use super::{Animator, ClipInfo, Frame, StateTable, bar_relative_pose, sid};
use glam::{Quat, Vec3};
use std::collections::HashMap;

pub(super) const STATES: [&str; 6] = [
    "from-edge-medium-back",
    "from-edge-jump-medium-back",
    "from-edge-jump-medium-2",
    "knee-grab",
    "knee-grab-run",
    "knee-grab-idle",
];

pub(super) fn phase_exit(id: u32) -> bool {
    id == sid(STATES[1]) || id == sid(STATES[4]) || id == sid(STATES[5])
}
pub(super) fn owns(id: u32) -> bool {
    const IDS: [u32; 6] = [
        sid(STATES[0]),
        sid(STATES[1]),
        sid(STATES[2]),
        sid(STATES[3]),
        sid(STATES[4]),
        sid(STATES[5]),
    ];
    IDS.contains(&id)
}

#[derive(Debug, Clone, Copy)]
pub struct KneeTarget {
    pub(crate) start: Vec3,
    pub(crate) source: Quat,
    pub(crate) point: Vec3,
    pub(crate) facing: Quat,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Action {
    target: KneeTarget,
    contact: Vec3,
    duration: f32,
    launch: Option<i64>,
    touch: Option<i64>,
    angle_velocity: f32,
}

impl Action {
    pub(super) fn new(
        target: KneeTarget,
        clips: &HashMap<u32, ClipInfo>,
        table: &StateTable,
    ) -> Option<Self> {
        // Do not consume Jump if the installed rig cannot produce this skill.
        if STATES.iter().any(|name| table.get(sid(name)).is_none()) {
            return None;
        }
        let at = bar_relative_pose(clips.get(&sid("ledge-land-knee-contact"))?, 0.)?.0;
        let contact = target.point + target.facing * at;
        Self::to_contact(target, contact)
    }

    fn to_contact(target: KneeTarget, contact: Vec3) -> Option<Self> {
        let delta = contact - target.start;
        // 6DFA84 → 6F2064 → D82DD8+0xc / 6F39DC. Unlike the wall
        // jump branch no extra minimum half-second is applied.
        let distance = delta.with_y(0.).length();
        let lift = 2.5 + 4.25 * (delta.y / 3.).clamp(0., 1.);
        let speed = 4.5 + ((distance - 1.) / 5.).clamp(0., 1.);
        let duration =
            (distance / speed).max((lift + (lift * lift - 20. * delta.y).max(0.).sqrt()) / 10.);
        (duration > 0.).then_some(Self {
            target,
            contact,
            duration,
            launch: None,
            touch: None,
            angle_velocity: 0.,
        })
    }

    fn elapsed(&self, tick: i64) -> f32 {
        (tick - self.launch.unwrap_or(tick)).max(0) as f32 / 300.
    }

    fn flight(&self, t: f32) -> Vec3 {
        let start = self.target.start;
        let d = self.duration;
        let mut at = start.lerp(self.contact, t / d);
        // 6F06AC clamps only the vertical parameter, even on the
        // first update beyond the duration, before 6DB060 hands off.
        let t = t.min(d);
        at.y = start.y + t * ((self.contact.y - start.y) / d + 5. * d - 5. * t);
        at
    }

    pub(super) fn tick(&mut self, anim: &mut Animator, table: &StateTable, frame: &Frame) -> bool {
        let id = anim.machine.state;
        let phase = anim.machine.time / anim.duration.max(f32::EPSILON);
        if frame.death.is_some() || !owns(id) {
            return false;
        }
        // 6E0C98 → 6E09B0 reads pre-tick phase. The flight is on
        // the stage clock, not either of its two animation clocks.
        if id == sid(STATES[0]) && phase > 0.9 {
            self.launch = Some(frame.jump_tick);
            anim.machine.force(sid(STATES[1]), 0.);
        } else if (id == sid(STATES[1]) || id == sid(STATES[2]))
            && self.elapsed(frame.jump_tick) > self.duration
        {
            self.touch = Some(frame.jump_tick);
            anim.machine.force(sid(STATES[3]), 0.2);
        } else if id == sid(STATES[3]) && phase > 0.9 {
            // 6DB2C0 → 6EE594(1) releases to the ordinary goal.
            // +ADC3C/+ADC60 route it through the matching exit.
            let [x, y] = frame.jump_pad;
            anim.machine.request(
                table,
                sid(if x * x + y * y > 0.25 { "run" } else { "idle" }),
            );
        }
        true
    }

    pub(super) fn pose(
        &mut self,
        anim: &Animator,
        clips: &HashMap<u32, ClipInfo>,
        yaw: f32,
        frame: &Frame,
    ) -> Option<(Vec3, f32)> {
        let id = anim.machine.state;
        let a = self.target;
        let (at, turn) = if id == sid(STATES[0]) {
            let (key, time) = anim.main_sample()?;
            (a.start, a.source * clips.get(&key)?.align_at(time).1)
        } else if id == sid(STATES[1]) || id == sid(STATES[2]) {
            // 6DF684 → 6F1030 smooths the remaining half angle, not XYZ.
            let current = Quat::from_rotation_y(yaw);
            let angle = current.dot(a.facing).abs().min(1.).acos();
            let turn = if angle > f32::EPSILON {
                let left = crate::camera_rail::damp(
                    &mut self.angle_velocity,
                    angle,
                    0.,
                    frame.seconds,
                    10.,
                );
                current.slerp(a.facing, (1. - left / angle).clamp(0., 1.))
            } else {
                a.facing
            };
            (self.flight(self.elapsed(frame.jump_tick)), turn)
        } else if id == sid(STATES[3]) || id == sid(STATES[4]) || id == sid(STATES[5]) {
            if id == sid(STATES[3]) && self.touch == Some(frame.jump_tick) {
                (self.flight(self.elapsed(frame.jump_tick)), a.facing)
            } else {
                let (key, time) = anim.main_sample()?;
                let (at, turn) = bar_relative_pose(clips.get(&key)?, time)?;
                (a.point + a.facing * at, a.facing * turn)
            }
        } else {
            return None;
        };
        let fwd = turn * Vec3::Z;
        Some((at, fwd.x.atan2(fwd.z)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;

    #[test]
    fn installed_arc_clock_and_horizontal_overrun() {
        // Isolated 6E0C98 → 6F06AC → 6DB470. The actor is restored
        // to start per sample, so the returned deltas are absolute.
        let start = vec3(-185.12581, 24.569942, 68.3684);
        let target = KneeTarget {
            start,
            source: Quat::from_rotation_y(-std::f32::consts::PI),
            point: vec3(-185.12581, 22.789358, 73.79384),
            facing: Quat::IDENTITY,
        };
        let mut skill = Action::to_contact(target, vec3(-185.12581, 23.033802, 72.801651)).unwrap();
        assert!((skill.duration - 0.8580526).abs() < 1e-6);
        skill.launch = Some(527);
        for (tick, y, z) in [
            (5, 0.04027748, 0.08611298),
            (90, 0.29999924, 1.5499954),
            (257, -1.5277233, 4.4260864),
            (258, -1.5361404, 4.4433136),
        ] {
            let t = skill.elapsed(527 + tick);
            assert_eq!(t > skill.duration, tick == 258);
            let actual = skill.flight(t) - start;
            assert!(
                actual.distance(vec3(0., y, z)) < 0.00003,
                "tick {tick}: {actual:?}"
            );
        }
    }
}
