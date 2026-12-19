// SPDX-License-Identifier: MPL-2.0
//! D7FF98, the open wall-walk spline action. This is not a free handhold,
//! a push along a cover edge, or a request to enlarge the walkable floor.
//! Only static, unparented, unrestricted open paths are bound here.
use super::{Animator, ClipInfo, Frame, Layer, StateTable, ap_motion, sid};
use crate::{ground::Ground, nav::Spline};
use glam::{Quat, Vec3};
use std::collections::HashMap;

pub(super) const STATES: [&str; 8] = [
    "wall-shimmy-enter-left",
    "wall-shimmy-enter-right",
    "wall-shimmy-idle-left",
    "wall-shimmy-idle-right",
    "wall-shimmy-move-left",
    "wall-shimmy-move-right",
    "wall-shimmy-exit-left",
    "wall-shimmy-exit-right",
];
const ATTACH: [u32; 2] = [sid(STATES[0]), sid(STATES[1])];
const UC3_EXIT_STATES: [&str; 2] = [
    "wall-shimmy-exit-left-run",
    "wall-shimmy-exit-right-run",
];
const UC3_EXIT: [u32; 2] = [sid(UC3_EXIT_STATES[0]), sid(UC3_EXIT_STATES[1])];
const UC3_EXIT_CLIP: &str = "ledge-walk-r-exit^run";
const WALK: [u32; 2] = [sid(STATES[4]), sid(STATES[5])];
const RELEASE: [u32; 2] = [sid(STATES[6]), sid(STATES[7])];
const CLIPS: [&str; 4] = [
    "idle-enter^ledge-walk-r",
    "ledge-walk-idle-r",
    "ledge-walk-r",
    "ledge-walk-r-exit^idle",
];

pub(super) fn owns(id: u32) -> bool {
    UC3_EXIT.contains(&id) || matches!(
        id,
        0xef24673a
            | 0x011e0e0c
            | 0x1e414a8e
            | 0xe94a5ab2
            | 0xe88b21a7
            | 0xb01fc309
            | 0x9df2c03d
            | 0x3e8f2f85
    )
}
fn horizontal(direction: Vec3) -> Vec3 {
    direction.with_y(0.).normalize_or_zero()
}

#[derive(Clone, Debug)]
pub struct Target {
    path: Box<Spline>,
    distance: f32,
    normal: Vec3,
    enter: u32,
    uc3: bool,
}
impl Target {
    pub(crate) const UC3_EXIT_STATES: [&str; 2] = UC3_EXIT_STATES;

    /// 3ADE0 tests the polygonal hull first; 340C0 seeds the closest
    /// parameter on the nearest chord. 35DB8 refines it with four
    /// projected tangent steps (normalised over the whole curve).
    /// 37224 converts the result into arc distance for 6A7F14/35A20.
    fn project(path: &Spline, root: Vec3) -> Option<(Vec3, f32)> {
        let mut q = 0.;
        let mut best = 0.75 * 0.75;
        for (i, pair) in path.points.windows(2).enumerate() {
            let edge = pair[1] - pair[0];
            let len2 = edge.length_squared();
            if len2 == 0. {
                continue;
            }
            let u = ((root - pair[0]).dot(edge) / len2).clamp(0., 1.);
            let d = (pair[0] + u * edge).distance_squared(root);
            if d < best {
                best = d;
                q = i as f32 + u;
            }
        }
        if best >= 0.75 * 0.75 {
            return None;
        }
        let count = path.segments();
        let decode = |u: f32| {
            let i = (u as usize).min(count - 1);
            (i, u - i as f32)
        };
        for _ in 0..4 {
            let (i, u) = decode(q);
            let (position, tangent) = path.eval(i, u);
            if tangent.length_squared() == 0. {
                return None;
            }
            q += (root - position).dot(tangent) / tangent.length_squared();
            if !(0. ..=count as f32).contains(&q) {
                q = q.clamp(0., count as f32);
                break;
            }
        }
        let (i, u) = decode(q);
        let s = if u == 1. {
            path.cumulative[i]
        } else {
            let base = if i == 0 { 0. } else { path.cumulative[i - 1] };
            base + path.arc_length(i, u)
        };
        Some((path.eval(i, u).0, s))
    }

    /// 6A9668 → 3ADE0 uses the active manager, not all authored paths.
    pub(crate) fn acquire<'a>(
        ground: &Ground,
        paths: impl Iterator<Item = &'a Spline>,
        root: Vec3,
        stick: Vec3,
    ) -> anyhow::Result<Option<Self>> {
        if stick == Vec3::ZERO {
            return Ok(None);
        }
        let mut nearest = None;
        let mut best = f32::INFINITY;
        for path in paths {
            if !path.properties.contains(&(0x25666a68, 4, 0xedf79e36))
                || path.parent.is_some()
                || path.flags != 0
                || path.has_point_properties
                || path.segments() == 0
                || path.length() <= 0.
                || path
                    .properties
                    .iter()
                    .any(|&(k, _, v)| matches!(k, 0x8c9a8234 | 0x26b1c0dc | 0x57728c61) && v != 0)
            {
                continue;
            }
            let Some((point, s)) = Self::project(path, root) else {
                continue;
            };
            let offset = point - root;
            let d = offset.length_squared();
            if d >= best || horizontal(offset).dot(horizontal(stick)) <= 0.4 {
                continue;
            }
            let (ap, tangent) = path.at(s);
            let side = Vec3::Y.cross(tangent).normalize_or_zero();
            if side == Vec3::ZERO {
                continue;
            }
            best = d;
            nearest = Some((path, s, ap, side));
        }
        let Some((path, distance, point, side)) = nearest else {
            return Ok(None);
        };
        // 6A7C8C → 501CC8 compares two opposing radius-.1 probes.
        let sweep = |l: Vec3| -> anyhow::Result<f32> {
            Ok(ground
                .sphere_cast(point + Vec3::Y + l, -1.5 * l, 0.1)?
                .map_or(-1., |h| h.t))
        };
        let (a, b) = (sweep(side)?, sweep(-side)?);
        let normal = if a > b || b < 0. { -side } else { side };
        let enter = ATTACH[usize::from((point - root).dot(Vec3::Y.cross(normal)) >= 0.)];
        Ok(Some(Self {
            path: Box::new(path.clone()),
            distance,
            normal,
            enter,
            uc3: false,
        }))
    }
    /// Stock UC3 ordinary ground receiver: 559BAC -> 5592F0 -> 559854.
    /// This is not the 558B50 -> 559084 climb-up call. Limit this first
    /// path to open ordinary rows; ambiguous/unsupported candidates are
    /// not permission to choose a further rail.
    pub(crate) fn acquire_uc3<'a>(
        paths: impl Iterator<Item = &'a Spline>,
        root: Vec3,
        stick: Vec3,
        actor_z: Vec3,
    ) -> Option<Self> {
        let wish = horizontal(stick);
        if wish == Vec3::ZERO || !root.is_finite() || !actor_z.is_finite() {
            return None;
        }
        let mut winner = None;
        let mut best = f32::INFINITY;
        let mut ambiguous = false;
        let mut count = 0;
        for path in paths {
            if !path.properties.contains(&(0x2566_6a68, 4, 0xedf7_9e36)) || path.segments() == 0 {
                continue;
            }
            let Some((point, distance)) = Self::project(path, root) else { continue };
            count += 1;
            if count > 32 {
                return None;
            }
            // 556318 reads the inverted 8c9a and both other mode bytes;
            // 559584 can apply a different end preference/dot threshold.
            // The basic ground path never guesses those command semantics.
            if path.parent.is_some() || path.flags != 0 || !path.ordinary_wall_point_profile
                || path.properties.iter().any(|&(k, _, v)| {
                    matches!(k, 0x8c9a_8234 | 0x8861_55f6 | 0x26b1_c0dc | 0x5772_8c61) && v != 0
                })
            {
                return None;
            }
            let offset = point - root;
            // 55979C ordinary dot > .1, then lower full XYZ distance
            // score; the native finite candidate array controls ties.
            if horizontal(offset).dot(wish) <= 0.1 {
                continue;
            }
            let score = offset.length_squared();
            let forward = -Vec3::Y.cross(path.at(distance).1).normalize_or_zero();
            if forward == Vec3::ZERO || score > best {
                continue;
            }
            if score == best {
                ambiguous = true;
                continue;
            }
            let x = Vec3::Y.cross(forward);
            // 559940 / 559970: the original actor's +Z against the
            // advancing spline frame's +X chooses left for a negative dot,
            // not the offset from the actor to the path.
            let enter = ATTACH[usize::from(actor_z.dot(x) >= 0.)];
            winner = Some(Self {
                path: Box::new(path.clone()), distance, normal: forward, enter, uc3: true,
            });
            ambiguous = false;
            best = score;
        }
        (!ambiguous).then_some(winner).flatten()
    }

    fn right(&self) -> Vec3 {
        Vec3::Y.cross(self.normal)
    }
    // 6A84EC → 35A20/6A7F14. Keep the side selected at acquisition,
    // re-evaluating its normal in the tangent frame of the moving AP.
    fn advance(&mut self, distance: f32) {
        let tangent = self.path.at(self.distance).1;
        self.distance = (self.distance + distance * self.right().dot(tangent).signum())
            .clamp(0., self.path.length());
        let side = Vec3::Y
            .cross(self.path.at(self.distance).1)
            .normalize_or_zero();
        if side != Vec3::ZERO {
            self.normal = if side.dot(self.normal) < 0. {
                -side
            } else {
                side
            }
        }
    }
    // The stock UC3 channel tests use the live AP translation (7D6F70),
    // not the rendered pelvis offset. The cutoffs are squared distances.
    // 557A78 -> subclass +3c (5571F4) uses .05; 55756C fallback uses .025
    // and requests idle instead of the older title's forced exit-to-idle.
    fn uc3_outbound(&self, dir: Vec3, limit_squared: f32) -> bool {
        let point = self.path.at(self.distance).0;
        [0., self.path.length()].into_iter().any(|s| {
            let (end, tangent) = self.path.at(s);
            let out = if s == 0. { -tangent } else { tangent };
            point.distance_squared(end) < limit_squared && out.dot(dir) >= 0.
        })
    }
    // 6A8B28 is directional; simply arriving at either end isn't release.
    fn exiting(&self, dir: Vec3) -> bool {
        let point = self.path.at(self.distance).0;
        [0., self.path.length()].into_iter().any(|s| {
            let (end, tangent) = self.path.at(s);
            let out = if s == 0. { -tangent } else { tangent };
            point.distance_squared(end) < 0.05 * 0.05 && out.dot(dir) > 0.
        })
    }
}

#[derive(Debug)]
pub(super) struct Action {
    target: Target,
    exit_clip: Option<u32>,
    exit_run_available: bool,
}
impl Action {
    pub(super) fn start(
        target: &Target,
        anim: &mut Animator,
        table: &StateTable,
        clips: &HashMap<u32, ClipInfo>,
    ) -> Option<Self> {
        if STATES.iter().any(|s| table.get(sid(s)).is_none()) {
            return None;
        }
        for name in CLIPS {
            for key in [
                sid(name),
                sid(&format!("{name}{}", crate::anim::MIRROR_SUFFIX)),
            ] {
                let c = clips.get(&key)?;
                if c.phase_period() <= 0. || c.grip_goal_at(0.).is_none() {
                    return None;
                }
            }
        }
        let exit_run_available = target.uc3
            && UC3_EXIT.into_iter().all(|s| table.get(s).is_some())
            && [sid(UC3_EXIT_CLIP), sid("ledge-walk-r-exit^run@mirror")]
                .into_iter().all(|s| clips.get(&s).is_some_and(|c| c.phase_period() > 0.
                    && c.grip_goal_at(0.).is_some()));
        // 6A81D4: first request owns channel 0 until it hands off to idle.
        anim.machine.force(target.enter, 0.2);
        Some(Self {
            target: target.clone(),
            exit_clip: None,
            exit_run_available,
        })
    }
    pub(super) fn tick(&mut self, anim: &mut Animator, table: &StateTable, frame: &Frame) -> bool {
        let id = anim.machine.state;
        if frame.death.is_some() || !owns(id) {
            return false;
        }
        if self.target.uc3 && UC3_EXIT.contains(&id) {
            // Installed +86B00/+86B30 target the run role at the
            // authored pre-tick phase (.8); do not wait for clip end.
            let duration = anim.clock_duration();
            if duration > 0. && table.get(id).and_then(|s| s.auto())
                .filter(|e| e.target == sid("run")).and_then(|e| e.phase_start())
                .is_some_and(|at| anim.machine.time / duration >= at) {
                anim.machine.request(table, sid("auto"));
            }
            return true;
        }
        if ATTACH.contains(&id) || RELEASE.contains(&id) {
            return true;
        }
        // 6A9188 submits request names, not direct state IDs. A direction
        // change must take the authored idle edge(s) on the way across.
        let side = self.target.right();
        let lateral = frame
            .heading
            .map_or(0., |h| Vec3::new(h.sin(), 0., h.cos()).dot(side));
        if lateral.abs() < 0.5 {
            anim.machine.request(table, 0x4d45adc7);
        } else if lateral.abs() > 0.5 {
            let right = lateral > 0.;
            let direction = side * lateral.signum();
            if self.target.uc3 {
                let sign = usize::from(right);
                if self.exit_run_available && self.target.uc3_outbound(direction, 0.05) {
                    self.exit_clip = Some(if right {
                        sid(UC3_EXIT_CLIP)
                    } else {
                        sid("ledge-walk-r-exit^run@mirror")
                    });
                    anim.machine.force(UC3_EXIT[sign], 0.2);
                } else if self.target.uc3_outbound(direction, 0.025) {
                    anim.machine.request(table, 0x4d45adc7);
                } else {
                    anim.machine.request(table, if right { 0xe2d1872c } else { 0x8e6fcc68 });
                }
            } else if self.target.exiting(direction) {
                let sign = usize::from(right);
                self.exit_clip = Some(if right {
                    sid(CLIPS[3])
                } else {
                    sid("ledge-walk-r-exit^idle@mirror")
                });
                anim.machine.force(RELEASE[sign], 0.2);
            } else {
                anim.machine
                    .request(table, if right { 0xe2d1872c } else { 0x8e6fcc68 });
            }
        }
        true
    }
    pub(super) fn pose(
        &mut self,
        anim: &Animator,
        clips: &HashMap<u32, ClipInfo>,
        layers: &[Layer],
        root: Vec3,
        yaw: f32,
        dt: f32,
    ) -> Option<(Vec3, f32)> {
        let state = anim.machine.state;
        let live = owns(state);
        // 6A8734 samples only the two walk states. The asset's align
        // AND its time-varying AP reference contribute to the increment.
        let (key, time) = if live {
            anim.main_sample()?
        } else {
            let key = self.exit_clip?;
            let time = anim.machine.previous.filter(|(from, _)| self.target.uc3 && UC3_EXIT.contains(from))
                .map_or_else(|| clips.get(&key).map(|c| c.phase_period()), |(_, time)| Some(time))?;
            (key, time)
        };
        if WALK.contains(&state) {
            let l = layers.iter().find(|l| sid(&l.clip) == key)?;
            let offset = ap_motion(clips.get(&key)?, l, dt).unwrap_or_default();
            self.target
                .advance(if state == WALK[0] { -offset } else { offset });
        }
        let (local, turn) = clips.get(&key)?.grip_goal_at(time)?;
        let f = self.target.normal;
        let face = Quat::from_rotation_y(f.x.atan2(f.z));
        let pos = self.target.path.at(self.target.distance).0 + face * local;
        let rot = face * turn;
        // The acquire and release contracts use the ordinary D720B8
        // AP owner with a .2 s transition, not a snap to the first key.
        let weight = if ATTACH.contains(&state) || RELEASE.contains(&state) || UC3_EXIT.contains(&state) {
            layers
                .iter()
                .find(|l| sid(&l.clip) == key)?
                .weight
                .clamp(0., 1.)
        } else {
            1.
        };
        let dir = Quat::from_rotation_y(yaw).slerp(rot, weight) * Vec3::Z;
        Some((root.lerp(pos, weight), dir.x.atan2(dir.z)))
    }
}

#[cfg(all(test, feature = "runtime"))]
impl Target {
    pub(crate) fn verify_projection(&self, d: f32, entry: u32) {
        assert!((self.distance - d).abs() < 0.0003);
        assert_eq!(self.enter, entry);
        // 6A84EC → 6A7F14 on the same AP, six 1 m rightward
        // deltas in the changing local contact frame.
        if entry == 0x011e0e0c && (d - 0.84752655).abs() < 0.0001 {
            let mut ap = self.clone();
            for _ in 0..6 {
                ap.advance(1.);
            }
            let position = ap.path.at(ap.distance).0;
            assert!(
                position.distance(Vec3::new(-175.49268, 22.87860, 70.25903)) < 0.001,
                "{position:?}"
            );
        }
    }
    pub(crate) fn assert_ppu(&self) {
        assert_eq!(self.enter, 0xef24673a);
        assert_eq!(self.path.id, 0xe9fbdfb3);
        let mut ap = self.clone();
        assert!(
            ap.normal.distance(Vec3::new(-0.99211586, 0., -0.12532431)) < 0.0001,
            "normal={:?}",
            ap.normal
        );
        assert!(!ap.exiting(-ap.right()));
        assert!(ap.exiting(ap.right()));
        ap.advance(-1.);
        assert!(
            ap.path
                .at(ap.distance)
                .0
                .distance(Vec3::new(-179.91107, 22.923437, 73.27585))
                < 0.001
        );
        for _ in 1..13 {
            ap.advance(-1.)
        }
        assert!(
            ap.path
                .at(ap.distance)
                .0
                .distance(Vec3::new(-171.90112, 23.02585, 74.19798))
                < 0.001
        );
        assert!(ap.exiting(-ap.right()));
        assert!(!ap.exiting(ap.right()));
    }
}
