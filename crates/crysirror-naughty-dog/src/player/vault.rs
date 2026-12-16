// SPDX-License-Identifier: MPL-2.0
//! BCAS20097 D836F8 / D838F8 and the D83798 / D83848 edge starts.
//! Static direct crossings only; no moving receivers or out-of-range inset corrections.

use super::{Animator, ClipInfo, LedgeSupport, sid};
use crate::{collision::Edge, ground::Ground};
use glam::{Quat, Vec3};
use std::collections::HashMap;

// 7004F8 copies +160 on the winning candidate. A deep landing from
// a grounded start (2) is *not* the opposite-edge transfer (1).
#[derive(Clone, Copy, Debug)]
enum Finish {
    Floor,
    Edge { index: usize, s: f32, support: LedgeSupport },
    Drop,
}

#[derive(Clone, Copy, Debug)]
pub struct VaultTarget {
    pub(crate) entry: Vec3,
    pub(crate) exit: Vec3,
    // 703380 saves a second entry AP in +288 only for the wider skill.
    wide_end: Option<Vec3>,
    finish: Finish,
    // 44998 selects the edge entry leaf by the grip's +36. The
    // incoming action still needs this after releasing the grip.
    pub(super) from_edge: Option<LedgeSupport>,
    pub(crate) facing: Quat,
}

fn flat(p: Vec3) -> Vec3 {
    p.with_y(0.)
}

// 4F6924 → 4F6848: the distance metric is horizontal, the point isn't.
fn closest(e: &Edge, foot: Vec3) -> Vec3 {
    let span = e.p1 - e.p0;
    let d = flat(span);
    let t = if d.length_squared() <= 1e-7 {
        1.
    } else {
        ((foot - e.p0).dot(d) / d.length_squared()).clamp(0., 1.)
    };
    e.p0 + span * t
}

// Only the direct 6C4344 crossing. The out-of-range branch can
// redirect the axis, and isn't equivalent to clamping each endpoint.
fn cross(edge: &Edge, foot: Vec3, axis: Vec3) -> Option<Vec3> {
    let normal = Vec3::Y.cross(axis);
    let span = edge.p1 - edge.p0;
    let t = normal.dot(foot - edge.p0) / normal.dot(span);
    (0. ..=1.).contains(&t).then(|| edge.p0 + t * span)
}

impl VaultTarget {
    pub(crate) fn entry_at(&self, phase: f32) -> Vec3 {
        self.wide_end
            .map_or(self.entry, |end| self.entry.lerp(end, phase))
    }

    /// 59F398 → 5A2848 → 6F2D24, group 4. This is NOT a small
    /// grounded vault: 7037D8 measures from the actual hand AP,
    /// constructs a synthetic foot and checks the opposite face.
    /// Only direct, parallel static lips with a floor exit or a braced catch.
    pub(crate) fn from_grip(
        ground: &Ground,
        edge: &Edge,
        at: Vec3,
        input: Vec3,
        support: LedgeSupport,
    ) -> anyhow::Result<Option<Self>> {
        use crate::collision::{EDGE_CAN_HANG, EDGE_LADDER};
        if support == LedgeSupport::Ladder
            // 59F398 tests the ladder bit (378544 & 0x20), not
            // standability. The caller already gave a clear pull-up
            // precedence. A thin standable rail can still be vaulted.
            || edge.flags & (EDGE_CAN_HANG | EDGE_LADDER) != EDGE_CAN_HANG
            || input.dot(edge.n1) >= 0.05
        {
            return Ok(None);
        }
        let Some(axis) = flat(-edge.n1).try_normalize() else {
            return Ok(None);
        };
        let foot = at - axis * 0.5 - Vec3::Y * 1.4;
        let mut distance = f32::INFINITY;
        let mut best = None;
        // 700320: strict smallest passing distance, not the first
        // opposite normal. 701D14 delegates these checks to 701408.
        for (index, e, body) in ground.feature_edges_near(foot, 9., |_| true) {
            if !ground.query_edge(body, index, &e) || e.n1.dot(axis) < 0.8 {
                continue;
            }
            let candidate = closest(&e, foot);
            let offset = flat(candidate - at);
            let width = offset.dot(e.n1);
            if !(0. ..=0.7).contains(&width) || (candidate.y - at.y).abs() > 0.3 {
                continue;
            }
            let Some(n) = flat(e.n1).try_normalize() else {
                continue;
            };
            let Some(exit) = cross(&e, foot, n) else {
                // Do not promote the out-of-endpoint correction branch.
                continue;
            };
            // Only the interior portion, where 509B90 leaves the
            // projected point alone. Omit oblique / inset destinations.
            if n.dot(axis) < 1. - 1e-6
                || exit.distance(e.p0) < 0.1
                || exit.distance(e.p1) < 0.1
                || exit.distance_squared(at) >= distance
            {
                continue;
            }
            // 701930..701AA0: these are three independent sweeps
            // (mask 474); the last goes straight down, unlike 702D88.
            let approach = at - n * 0.25 + Vec3::Y * 0.3;
            let end = exit + n * 0.5 + Vec3::Y * 0.45;
            let over = exit + Vec3::Y * 0.6;
            if ground.sphere_cast(approach, end - approach, 0.2)?.is_some()
                || ground.sphere_cast(over, flat(at - over), 0.2)?.is_some()
            {
                continue;
            }
            let Some(hit) =
                ground.sphere_cast(exit + n * 0.4 + Vec3::Y * 0.5, -7. * Vec3::Y, 0.1)?
            else {
                continue;
            };
            let depth = hit.t * 7.;
            if hit.pat & 0x40 != 0 || !depth.is_finite() || depth < 0.9 {
                continue;
            }
            let finish = if depth <= 1.9 {
                if hit.normal[1] < 0.8 {
                    continue;
                }
                Finish::Floor
            } else {
                // 701C1C..701C7C: slot +98 (6FFAE8 vs 6FFACC) excludes
                // a hanging launch. Limit this path to tested static
                // hangable receivers; no ladder, void or PAT override.
                if support != LedgeSupport::Braced
                    || body.is_some()
                    || e.flags & (EDGE_CAN_HANG | EDGE_LADDER) != EDGE_CAN_HANG
                {
                    continue;
                }
                // 4F6BD8 -> 4F69D8. The trace uses the horizontal AP
                // normal, not the sloped n1 or the previous sweep.
                let down = ground.sphere_cast(exit + 0.30 * n, 2.68 * n - 10. * Vec3::Y, 0.15)?;
                if 0.25 + 10. * down.map_or(1., |h| h.t) < 2. {
                    continue;
                }
                let s = exit.distance(e.p0);
                let support = crate::adapter::grip_support(ground, &e, s, false)?;
                if support != LedgeSupport::Braced {
                    continue;
                }
                Finish::Edge { index, s, support }
            };
            distance = exit.distance_squared(at);
            // 703AD4 projects the exit back onto the current grip
            // plane. 703670 turns the entry AP inward on update.
            best = body.is_none().then(|| Self {
                entry: exit - n * (exit - at).dot(n),
                exit,
                facing: Quat::from_rotation_y(n.x.atan2(n.z)),
                from_edge: Some(support),
                finish,
                wide_end: None,
            });
        }
        Ok(best)
    }

    /// 701110 → 700210 / 7004F8. The bounds and three probes are
    /// applied in the skill's order. No obstacle-type, route or map key.
    /// Only non-parented, static, non-grab edges are implemented.
    pub(crate) fn acquire(ground: &Ground, foot: Vec3, aim: Vec3) -> anyhow::Result<Option<Self>> {
        let Some(aim) = flat(aim).try_normalize() else {
            return Ok(None);
        };
        let candidates = ground.feature_edges_near(foot, 9., |_| true);
        // 6F0D70: ordinary succeeds first, even when a closer pair
        // would satisfy only the wider limit. 702300 / 703270 exclude
        // bit 1 on both faces *before* ranking for the second skill.
        for wide in [false, true] {
            if let Some(target) = Self::pair(ground, foot, aim, &candidates, wide)? {
                return Ok(Some(target));
            }
        }
        Ok(None)
    }

    fn pair(
        ground: &Ground,
        foot: Vec3,
        aim: Vec3,
        candidates: &[(usize, Edge, Option<u32>)],
        wide: bool,
    ) -> anyhow::Result<Option<Self>> {
        let edges = || {
            candidates.iter().filter_map(|(i, e, body)| {
                if (wide && e.flags & 2 != 0) || !ground.query_edge(*body, *i, e) {
                    return None;
                }
                let q = closest(e, foot);
                let n = flat(e.n1).try_normalize().unwrap_or(Vec3::Z);
                Some((e, *body, q, n, *i))
            })
        };
        // 7020D0: first select the nearest admissible face, not
        // the nearest pair for which a later clearance test succeeds.
        let Some((a, body, near, axis, index)) = edges()
            .filter(|(_, _, p, n, _)| {
                let d = flat(*p - foot);
                (0.7..=1.6).contains(&(p.y - foot.y))
                    && d.normalize_or_zero().dot(aim) >= 0.7
                    && n.dot(aim) >= 0.6
                    && d.length() <= 3.
            })
            .min_by(|a, b| {
                flat(a.2 - foot)
                    .length_squared()
                    .total_cmp(&flat(b.2 - foot).length_squared())
            })
        else {
            return Ok(None);
        };
        if body.is_some() {
            return Ok(None);
        }
        // 702790..7F8: inside the cone the crossing stays normal to
        // the face. Beyond it 702ED0..2F84 turns that normal 25 degrees
        // toward the aim, it does not reject the candidate. Keep the
        // unturned normal for the opposing-face filter at 7024BC..2504.
        let angle = axis.dot(aim).clamp(-1., 1.).acos();
        let travel = if angle.to_degrees() > 25. {
            let t = 25. / angle.to_degrees();
            let a = (angle * t).sin() / angle.sin();
            let b = (angle * (1. - t)).sin() / angle.sin();
            (aim * a + axis * b).normalize()
        } else {
            axis
        };
        let Some(exit) = cross(a, foot, travel) else {
            return Ok(None);
        };
        // Vtable +132, 6FFAB4 / 6FFAF8 (DC2820 / DC2830).
        let width_limit = if wide { 1.02 } else { 0.7 };
        let mut best = None;
        let mut closest_distance = f32::INFINITY;
        // 7023A8: the second selector ranks in 3D. Both world APs
        // come from the first edge. The other face determines width.
        for (b, other, p, n, _) in edges() {
            let distance = p.distance_squared(foot);
            let d = flat(p - foot);
            let width = flat(p - near).dot(n).abs();
            if distance >= closest_distance
                || axis.dot(n) > -0.8
                || (p.y - near.y).abs() > 0.3
                || d.dot(n) > 0.
                || width > width_limit
                || d.length() > 1.5
                || cross(b, foot, travel).is_none()
            {
                continue;
            }
            closest_distance = distance;
            let w = ((width - 0.1) * 1.5384616).clamp(0., 1.);
            let anchor = exit - travel * (0.3 * (1. - w) + 0.6 * w);
            // 703380: copy +48 before translating along local Z
            // (AED190, -.5). +288 is raised on world Y (AEA4D0, .1).
            best = other.is_none().then(|| Self {
                entry: if wide { anchor - travel * 0.5 } else { anchor },
                from_edge: None,
                finish: Finish::Floor,
                wide_end: wide.then_some(anchor + Vec3::Y * 0.1),
                exit,
                facing: Quat::from_rotation_y(travel.x.atan2(travel.z)),
            });
        }
        // Every second face shares the first edge's crossing
        // and axis. None of these three casts uses the width.
        let Some(mut best) = best else {
            return Ok(None);
        };
        let from = foot.with_y(exit.y + 0.43);
        if ground
            .sphere_cast(from, exit + 0.9 * travel + 0.43 * Vec3::Y - from, 0.2)?
            .is_some()
        {
            return Ok(None);
        }
        let back = exit + 0.6 * Vec3::Y;
        if ground.sphere_cast(back, flat(foot - back), 0.2)?.is_some() {
            return Ok(None);
        }
        let Some(hit) = ground.sphere_cast(
            exit + 0.45 * travel + 0.5 * Vec3::Y,
            travel - 7. * Vec3::Y,
            0.1,
        )?
        else {
            // 6C3CA0 returns -1 on a miss. For a static, hangable far lip,
            // 70307C and 7030C8 take 703124 instead of rejecting the pair:
            // +160 = 1, +164 = the first face. Preserve the entry AP and
            // let the regular vault^edge controller turn back to this lip.
            // Wide, ladder and unbraced handoffs are not verified here.
            use crate::collision::{EDGE_CAN_HANG, EDGE_LADDER};
            if wide || a.flags & (EDGE_CAN_HANG | EDGE_LADDER) != EDGE_CAN_HANG {
                return Ok(None);
            }
            let s = exit.distance(a.p0);
            let support = crate::adapter::grip_support(ground, a, s, false)?;
            if support != LedgeSupport::Braced {
                return Ok(None);
            }
            best.finish = Finish::Edge { index, s, support };
            return Ok(Some(best));
        };
        // Ordinary single-player settings only: 70307C..3120 tests
        // 0x24 to enter a second decision, not to reject vaulting.
        // With a valid floor, clear PAT bit 6 and no force-to-edge or
        // local-space override, 58DE3C asks specifically for bit 5.
        // Its +160=1 hand catch is not a floor or a high-drop exit.
        if a.flags & crate::collision::EDGE_LADDER != 0 {
            return Ok(None);
        }
        // 702E04..34: clear PAT bit 6 and a hit at least .9 down.
        // Above 1.9, 7031CC..6C still returns a valid pair and selects
        // +160 = 2, not the ordinary movement-dependent exit.
        let depth = hit.t * 7.;
        if hit.pat & 0x40 != 0 || !depth.is_finite() || depth < 0.9 {
            return Ok(None);
        }
        if depth > 1.9 { best.finish = Finish::Drop; }
        Ok(Some(best))
    }
}

pub(super) fn entry(id: u32) -> bool {
    id == sid("idle^vault") || id == sid("run^vault") || id == sid("edge^vault")
}
pub(super) fn exit(id: u32) -> bool {
    id == sid("vault^idle") || id == sid("vault^run") || id == sid("vault^fall") || id == sid("vault^edge")
}

// 6FFBB0 / 700028..7001C0. Query only while the result can still
// change ownership. +128 on D836F8 and D838F8 is 6FFA28 (.1).
pub(super) fn floor_probe(ground: &Ground, foot: Vec3, phase: f32) -> anyhow::Result<bool> {
    if phase <= 0.5 || phase > 0.7 {
        return Ok(false);
    }
    let from = foot + 0.1 * Vec3::Y;
    Ok(ground.sphere_cast(from, foot - from, 0.1)?.is_some())
}

#[derive(Clone, Copy)]
pub(super) struct Action {
    target: VaultTarget,
    bound_entry: Vec3,
    // 2D6408 keeps the outgoing motion even after the pose has faded.
    outgoing: Option<(u32, f32)>,
}

impl Action {
    pub(super) fn support(&self) -> Option<LedgeSupport> {
        self.receiver().map(|(_, _, support)| support).or(self.target.from_edge)
    }
    pub(super) fn receiver(&self) -> Option<(usize, f32, LedgeSupport)> {
        match self.target.finish {
            Finish::Edge { index, s, support } => Some((index, s, support)),
            _ => None,
        }
    }

    pub(super) fn new(target: VaultTarget, anim: &Animator) -> Self {
        Self {
            target,
            bound_entry: target.entry,
            outgoing: anim.main,
        }
    }
    // 700D20 runs before 6FFBB0. Read the existing +232 phase;
    // rebind both the active node and the pending association. Freeze
    // the final entry AP when it becomes the outgoing motion.
    pub(super) fn bind_entry(&mut self, phase: f32) {
        self.bound_entry = self.target.entry_at(phase);
    }
    pub(super) fn switch(&mut self, anim: &Animator, moving: bool) -> u32 {
        self.outgoing = anim.main;
        sid(match self.target.finish {
            Finish::Edge { .. } => "vault^edge",
            Finish::Drop => "vault^fall",
            Finish::Floor if moving => "vault^run",
            Finish::Floor => "vault^idle",
        })
    }

    pub(super) fn owns_exit(&self, phase: f32, floor_contact: bool) -> bool {
        match self.target.finish {
            Finish::Edge { .. } => phase <= 0.6,
            Finish::Drop => phase <= 0.7 && !(phase > 0.5 && floor_contact),
            Finish::Floor => phase <= 0.3,
        }
    }

    /// 2D5C80 / 2D6408: in the bound states the AP inverse gives
    /// an absolute goal, not a root delta to sum on top of walking.
    pub(super) fn pose(
        &self,
        anim: &Animator,
        clips: &HashMap<u32, ClipInfo>,
        at: Vec3,
        yaw: f32,
        dt: f32,
    ) -> Option<(Vec3, Quat)> {
        let is_entry = entry(anim.machine.state);
        if !is_entry && !exit(anim.machine.state) {
            return None;
        }
        let goal = |key, t, anchor, facing: Quat| {
            let clip: &ClipInfo = clips.get(&key)?;
            let (local, rotation) = clip.grip_goal_at(t)?;
            Some((anchor + facing * local, facing * rotation))
        };
        let (key, t) = anim.main?;
        let (p, r) = goal(
            key,
            t,
            if is_entry {
                self.bound_entry
            } else {
                self.target.exit
            },
            // 703670 turns only the entry inward. The opposite AP at
            // +192 faces back towards the wall for vault^edge.
            if !is_entry && self.receiver().is_some() {
                self.target.facing * Quat::from_rotation_y(std::f32::consts::PI)
            } else {
                self.target.facing
            },
        )?;
        // 700EC0 requests both fades at .2 s. The .4 motion
        // request belongs only to the ground starts (701DC4).
        let ground_entry = is_entry && self.target.from_edge.is_none();
        let fade = if ground_entry { 0.4 } else { 0.2 };
        if t >= fade {
            return Some((p, r));
        }
        let q = Quat::from_rotation_y(yaw);
        let (a, b) = match self.outgoing {
            Some((prev, start)) if !is_entry => goal(prev, start + t, self.bound_entry, self.target.facing)?,
            Some((prev, start)) if !ground_entry => {
                let c = clips.get(&prev)?;
                goal(prev, c.grip_time(start + t), self.bound_entry, self.target.facing).unwrap_or((at, q))
            }
            Some((prev, start)) => {
                let c = clips.get(&prev)?;
                let end = start + t;
                let delta = |s: f32| {
                    let span = c.phase_period();
                    let (d, _) = c.align_at(c.grip_time(s));
                    if c.looping && span > 0. {
                        d + (s / span).floor() * (c.align_at(span).0 - c.align_at(0.).0)
                    } else {
                        d
                    }
                };
                (at + q * (delta(end) - delta(end - dt)), q)
            }
            None => (at, q),
        };
        Some((a.lerp(p, t / fade), b.slerp(r, t / fade)))
    }
}
