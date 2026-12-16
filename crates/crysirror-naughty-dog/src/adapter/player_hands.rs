// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 6215FC / 2D47D8: the player's priority-0 hands, below
//! priority-3 body. Only the verified ordinary braced ledge pose is
//! published, using the existing instance-local node pose submission.
use super::LevelSpawnPlayer;
use crate::{
    anim::{Clip, JointTrack},
    dc::sid,
    player::{Frame, LedgeSupport, Mode, Step},
    skeleton::Skeleton,
};
use crysirror_scene::components::NodePose;
use glam::{Quat, Vec3};
use std::collections::{BTreeMap, HashSet};

const FALLBACK: u32 = 0xfec2_db76;
const IDLE: u32 = sid("idle-hands");
const HANG: u32 = sid("ledge-grab-hands");
const FADE_SECONDS: f32 = 0.1;

#[derive(Clone, Copy)]
struct Head {
    target: u32,
    time: f32,
}

#[derive(Default)]
pub(super) struct Playback {
    owner: Option<LevelSpawnPlayer>,
    head: Option<Head>,
    tail: Option<Head>,
    age: f32,
    unknown_tail: bool,
}

impl Playback {
    /// The special first activation queues two copies of the same state
    /// (instant + ordinary); their clocks and pose are identical. Keep
    /// one sampled pose. In later non-first updates the controller does
    /// a distinct .1s transition, not the .2s acquisition ramp.
    pub(super) fn advance(
        &mut self,
        owner: Option<LevelSpawnPlayer>,
        target: Option<u32>,
        dt: f32,
    ) {
        if self.owner != owner {
            *self = Self {
                owner,
                ..Self::default()
            };
        }
        if owner.is_none() {
            return;
        }
        let target = target.filter(|id| matches!(*id, IDLE | FALLBACK | HANG));
        let Some(target) = target else {
            self.head = None;
            self.tail = None;
            self.unknown_tail = true;
            return;
        };
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        if self.head.is_none_or(|h| h.target != target) {
            // Do not approximate an unaudited source or a nested fade.
            // The original drops *all* older nodes at head weight 1.
            self.unknown_tail |= self.tail.is_some();
            self.tail = self.head;
            self.head = Some(Head { target, time: 0. });
            self.age = if self.tail.is_none() && !self.unknown_tail {
                FADE_SECONDS
            } else {
                0.
            };
        }
        self.age = (self.age + dt).min(FADE_SECONDS);
        for h in self.head.iter_mut().chain(self.tail.iter_mut()) {
            // Both original idle state IDs sample the *same* looping
            // 101-key @10 Hz leaf, but 2E6C58 restarts on an ID change.
            h.time = if h.target == HANG {
                0.
            } else {
                (h.time + dt).rem_euclid(10.)
            };
        }
        if self.age >= FADE_SECONDS {
            self.tail = None;
            self.unknown_tail = false;
        }
    }
}

pub(super) struct Rig {
    joints: Vec<(String, JointTrack, JointTrack)>,
}

impl Rig {
    pub(super) fn from_clips(skeleton: &Skeleton, clips: &[Clip]) -> Option<Self> {
        if (skeleton.animation_bank, skeleton.hash) != (0x27e5_7f43, 0xef94_465d) {
            return None;
        }
        let find = |name| {
            clips.iter().find(|c| {
                c.name == name
                    && c.hierarchy == skeleton.hash
                    && !c.additive
                    && c.unsupported.is_empty()
            })
        };
        let (idle, hang, base) = (
            find("idle-hands")?,
            find("ledge-grab-hands")?,
            find("ledge-grab-base")?,
        );
        if !(idle.looping
            && hang.looping
            && idle.frames == 101
            && idle.phase_frames == 101
            && idle.fps == 10.
            && idle.phase_per_frame == 0.01
            && hang.frames == 1
            && hang.phase_frames == 1
            && hang.fps == 10.)
        {
            return None;
        }
        let any =
            |j: &JointTrack| j.translation.is_some() || j.rotation.is_some() || j.scale.is_some();
        // 93245C original group-0 mask in proto.pak, corroborated by
        // the decoded channels. Neither wrist belongs to the lower
        // controller. Reject a different bank or overlapping body mask.
        let hand_joints = 27..63;
        for c in [idle, hang] {
            if !c
                .joints
                .iter()
                .enumerate()
                .filter(|(_, j)| any(j))
                .map(|(i, _)| i)
                .eq(hand_joints.clone())
            {
                return None;
            }
        }
        if ![25, 26]
            .into_iter()
            .all(|i| base.joints.get(i).is_some_and(any))
            || base.joints.get(hand_joints.clone())?.iter().any(any)
        {
            return None;
        }
        let mut names = HashSet::new();
        let mut joints = Vec::new();
        for i in hand_joints {
            let name = skeleton.names.get(i)?;
            if !names.insert(name) || skeleton.names.iter().filter(|n| *n == name).count() != 1 {
                return None;
            }
            for c in [idle, hang] {
                let j = &c.joints[i];
                if j.rotation.as_ref()?.len() != c.frames
                    || j.translation.as_ref()?.len() != c.frames
                    || j.scale.as_ref()?.len() != c.frames
                {
                    return None;
                }
            }
            joints.push((name.clone(), idle.joints[i].clone(), hang.joints[i].clone()));
        }
        Some(Self { joints })
    }

    pub(super) fn present(
        &self,
        p: &Playback,
        state: u32,
        frame: &Frame,
        step: &Step,
    ) -> Option<BTreeMap<String, NodePose>> {
        let [body] = step.layers.as_slice() else {
            return None;
        };
        if p.owner.is_none()
            || p.unknown_tail
            || state != sid("ledge-grab")
            || frame.movement != 0
            || frame.ledge_support != Some(LedgeSupport::Braced)
            || step.mode != Mode::Hang
            || body.clip != "ledge-grab-base"
            || body.weight != 1.
            || body.additive
            || body.partial
        {
            return None;
        }
        let head = p.head?;
        // During the main-head transition the prior lower state can still
        // be sampled. Weight is applied within the lower slot, not to the
        // player or to a global finger mask. The proven upper mask is disjoint.
        let w = p.age / FADE_SECONDS;
        self.joints
            .iter()
            .map(|(name, idle, hang)| {
                let eval = |h: Head| {
                    let t = if h.target == HANG { hang } else { idle };
                    let key = h.time * 10.;
                    let i = key.floor() as usize;
                    let a = key.fract();
                    let interp = |v: &[Vec3]| -> Option<Vec3> {
                        let x = *v.get(i)?;
                        Some(x.lerp(*v.get(i + 1).unwrap_or(&x), a))
                    };
                    let track = t.rotation.as_ref()?;
                    let q = *track.get(i)?;
                    Some((
                        interp(t.translation.as_ref()?)?,
                        q.slerp(*track.get(i + 1).unwrap_or(&q), a),
                        interp(t.scale.as_ref()?)?,
                    ))
                };
                let (t, r, s) = eval(head)?;
                let (t, r, s) = if let Some(old) = p.tail {
                    let (a, b, c) = eval(old)?;
                    (a.lerp(t, w), b.slerp(r, w), c.lerp(s, w))
                } else {
                    (t, r, s)
                };
                let node = NodePose {
                    translation: Some(t.to_array()),
                    rotation: Some(r.normalize().to_array()),
                    scale: Some(s.to_array()),
                };
                node.validate().ok()?;
                Some((name.clone(), node))
            })
            .collect()
    }
}
