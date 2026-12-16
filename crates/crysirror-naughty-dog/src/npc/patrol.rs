// SPDX-License-Identifier: MPL-2.0
//! Navigation goals and knot events on authored skill-31 routes (BCAS20097).
//! Only the unparented +BC Walk, start -1 branches proven below.

use super::{EntryPatrol, Motion, follow};
use crate::nav::{Navigation, PatrolKnot, Spline, Terminal};
use glam::Vec3;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Cursor {
    fraction: f32,
    goal: Option<Vec3>,
    notified: bool,
    waiting: f32,
    /// None: one way; Some: open shuttle, true in reverse.
    reverse: Option<bool>,
    // For the verified ordinary Soldier Walk, 296524 completes the
    // skill while the final independently owned Stop may still move.
    completes_at_arrival: bool,
}

impl EntryPatrol {
    /// Eligible only for the terminal no-wait walk whose own notice
    /// fired. Do not redirect an unrelated route or its next segment.
    pub(crate) fn final_walk_notified(&self, spline: &Spline) -> bool {
        self.next + 1 == spline.points.len()
            && self.named.as_ref().is_some_and(|c| c.notified && c.reverse.is_none())
            && spline.patrol_knots.as_ref().and_then(|k| k.last())
                .is_some_and(|k| k.wait == 0. && k.notice().is_some())
    }


    fn walk_mode(route: &Spline) -> Option<u32> {
        // A missing column table is distinct from rejecting a present one.
        if route.has_point_properties && route.patrol_knots.as_ref()?.len() != route.points.len() {
            return None;
        }
        // 23DC90: Walk, no loop or parent transform.
        if route.flags != 0
            || route.parent.is_some()
            || route.points.len() < 2
            || route.properties.len() != 2
            || !route.properties.contains(&(0xc3a0_a758, 1, 0))
            || route.cumulative.len() != route.segments()
        {
            return None;
        }
        let mut start = 0.;
        for &end in &route.cumulative {
            if !(end.is_finite() && end > start) {
                return None;
            }
            start = end;
        }
        let mode = route.properties.iter().find_map(|&(k, t, v)| {
            (k == 0x47dd_87a8 && t == 1).then_some(v)
        })?;
        // 23D318: a mode-2 walk targets knot zero in reverse, not on
        // spawn. 23D9F0/23D940 then wait there just like the far end.
        // The two endpoint delays are independent: the far end of
        // C7733FBF has no delay. Do not admit a one-way start effect.
        if let Some(knots) = &route.patrol_knots
            && knots.first()?.wait > 0.
            && (mode != 2
                || knots.iter().any(|k| k.message.is_some())
                || knots.get(1..knots.len() - 1)?.iter().any(|k| k.wait != 0.))
        {
            return None;
        }
        Some(mode)
    }

    pub(crate) fn named(route: &Spline, position: [f32; 3]) -> Option<Self> {
        // 296610 -> 23DC90 -> 23D318. The placement's +BC path
        // requests movement even without a per-knot property table
        // (second yard #1, #5). Use the existing simple cursor for
        // short legs. Do not flatten malformed or unsupported arrays.
        if !route.has_point_properties {
            return Self::from_start(route, position);
        }
        let knots = route.patrol_knots.as_ref()?;
        let mode = Self::walk_mode(route)?;
        if route.closest_distance(position.into()) != 0. { return None; }
        // 296610 uses the same 23D318 cursor for a placed short
        // shuttle as for an order. A return-only wait is not a
        // request to stand at the spawn or wait before the first leg.
        if mode == 2 && knots.first()?.wait > 0. && knots.last()?.wait == 0. {
            return Self::short_shuttle(route, position);
        }
        if mode != 1 { return None; }
        // 23B068 → 23D9F0: the intermediate stop here is a whole
        // knot, never a fractional projection or an AP.
        for (i, knot) in knots.iter().enumerate().take(knots.len() - 1).skip(1) {
            let start = if i == 1 { 0. } else { route.cumulative[i - 2] };
            if knot.wait > 0. && route.cumulative[i - 1] - start >= 4. {
                return None;
            }
        }
        // A one-way walk need not signal (#2), nor does a final
        // notification require a third knot (#12). 23D9F0 posts it
        // on arrival. Keep unresolved terminal wait forms outside
        // this branch; #13 projects to the end, not a new start.
        if knots.last()?.wait != 0.
            && (knots.len() < 3 || knots.iter().all(|k| k.message.is_none()))
        {
            return None;
        }
        Some(Self {
            route: route.id,
            next: 1,
            path: Vec::new(),
            named: Some(Cursor::default()),
        })
    }

    /// 22DBC8 → 1CDFC0: a script may change the active route mid-walk.
    /// Open mode 0 becomes 2 in 23DC90. Short legs only: 23B1E8
    /// reaches the knot in a single parameter step in either direction.
    pub(crate) fn ordered(route: &Spline, position: [f32; 3]) -> Option<Self> {
        match Self::walk_mode(route)? {
            // 22DBC8 → 1CDFC0, then 23DC90. A one-way order may
            // have no knot data, but still needs the 23B1E8 projection
            // on long segments (#10 on the stairs in the second yard).
            1 if !route.has_point_properties => {
                if route.closest_distance(position.into()) != 0. { return None; }
                return Some(Self {
                    route: route.id,
                    next: 1,
                    path: Vec::new(),
                    named: Some(Cursor::default()),
                });
            }
            1 => Self::named(route, position),
            0 | 2 if route.has_point_properties => Self::short_shuttle(route, position),
            _ => None,
        }
    }

    /// Ordinary light Soldier's original start -1, one-way/no-wait
    /// profile. Restrict to verified short legs and start projection;
    /// a fresh interior/reverse/multi-step authoring case needs proof.
    pub(crate) fn ordinary_one_way_order(route: &Spline, position: [f32; 3]) -> Option<Self> {
        if Self::walk_mode(route)? != 1
            || route.closest_distance(position.into()) != 0.
            || route.patrol_knots.as_ref().is_some_and(|knots| knots.iter().any(|k| k.wait != 0.))
        { return None; }
        let mut start=0.;
        for &end in &route.cumulative {
            if end-start >= 4. { return None; }
            start=end;
        }
        Some(Self { route:route.id,next:1,path:Vec::new(),
            named:Some(Cursor { completes_at_arrival:true,..Cursor::default() }) })
    }

    pub(crate) fn assigned_skill(&self) -> bool {
        !self.named.as_ref().is_some_and(|c|c.completes_at_arrival && c.notified)
    }

    fn short_shuttle(route: &Spline, position: [f32; 3]) -> Option<Self> {
        let mut start = 0.;
        for &end in &route.cumulative {
            if end - start >= 4. {
                return None;
            }
            start = end;
        }
        // 23CFF0 → 35DB8, 35AE0: project the actor, do not move it
        // to the spline start. On a fresh cursor the +0.2 parameter
        // advance can carry into the next leg or reflect at the end.
        let distance = route.closest_distance(position.into());
        let (seg, t) = route.locate(distance);
        let next_leg = seg + usize::from(t >= 0.8);
        let reverse = next_leg == route.segments();
        Some(Self {
            route: route.id,
            next: if reverse { seg } else { next_leg + 1 },
            path: Vec::new(),
            named: Some(Cursor { reverse: Some(reverse), ..Cursor::default() }),
        })
    }

    fn advance_shuttle(&mut self, count: usize) {
        let cursor = self.named.as_mut().unwrap();
        let reverse = cursor.reverse.as_mut().unwrap();
        // 23D318: reflect at each endpoint, never wrap on these routes.
        if self.next + 1 == count { *reverse = true; }
        if self.next == 0 { *reverse = false; }
        self.next = if *reverse { self.next - 1 } else { self.next + 1 };
        cursor.notified = false;
        cursor.waiting = 0.;
        cursor.goal = None;
        self.path.clear();
    }

    pub(super) fn step_named(
        &mut self,
        dt: f32,
        spline: &Spline,
        nav: &Navigation,
        position: &mut [f32; 3],
        yaw: &mut f32,
        speed: &mut f32,
    ) -> (Option<Terminal>, bool) {
        let Some(cursor) = self.named.as_mut() else { return (None, true) };
        let knot = match &spline.patrol_knots {
            Some(knots) if self.next < knots.len() => knots[self.next],
            None if !spline.has_point_properties && self.next < spline.points.len() =>
                PatrolKnot { message: None, wait: 0. },
            _ => return (None, true),
        };
        let event = knot.notice();
        let wait = knot.wait;
        let shuttle = cursor.reverse.is_some();
        // State 2: 23EB28 -> 23D940 advances only when elapsed > delay.
        if cursor.notified && self.path.is_empty() {
            *speed = 0.;
            cursor.waiting += dt;
            if cursor.waiting <= wait { return (None, false); }
            if shuttle {
                self.advance_shuttle(spline.points.len());
            } else if self.next + 1 < spline.points.len() {
                // On a one-way route, resume the next leg. Only a
                // terminal stop consumes the route (23D940 → 23D318).
                self.next += 1;
                *cursor = Cursor::default();
            } else {
                return (None, true);
            }
            return (None, false);
        }
        let at = Vec3::from_array(*position);
        if shuttle && self.path.is_empty() {
            let goal = spline.points[self.next];
            let Some(path) = nav.path(at, goal) else {
                *speed = 0.;
                return (None, false);
            };
            self.path = path.into_iter().map(|p| p.to_array()).collect();
            cursor.goal = Some(goal);
        }
        if cursor.goal.is_none() {
            let seg = self.next - 1;
            let base = if seg == 0 {
                0.
            } else {
                spline.cumulative[seg - 1]
            };
            let length = spline.cumulative[seg] - base;
            // 23B1E8 advances the parameter, not arc distance.
            let count = (length * 0.5).floor().max(1.);
            let mut t = cursor.fraction + 1. / count;
            if t > 0.99 {
                t = 1.;
            }
            let mut goal = spline.eval(seg, t).0;
            // 23B6FC -> 2BE310: on a missed intermediate projection
            // issue the real knot instead. Use the registered host nav
            // polygons, never a free-flight fallback across islands.
            if t < 1.
                && !nav
                    .floor_point(goal)
                    .is_some_and(|p| (p.y - goal.y).abs() <= 0.5)
            {
                t = 1.;
            }
            if t == 1. {
                goal = spline.points[self.next];
            }
            let Some(path) = nav.path(at, goal) else {
                *speed = 0.;
                return (None, false);
            };
            self.path = path.into_iter().map(|p| p.to_array()).collect();
            cursor.fraction = t;
            cursor.goal = Some(goal);
        }
        let goal = cursor.goal.unwrap();
        let last = self.next + 1 == spline.points.len() && cursor.fraction == 1.;
        // 23B068 -> 23D9F0: a pending knot wait requires a stopped
        // movement. Without a wait the strict one-metre arrival can
        // precede locomotion stopping; keep the final path in that case.
        let near = at.distance_squared(goal) < 1.;
        let walk = Motion::Walk.speed();
        let stopped = follow(position, yaw, &mut self.path, walk * dt.clamp(0., 0.25), 0.);
        *speed = if stopped { 0. } else { walk };
        if shuttle {
            if stopped || (near && wait == 0.) {
                if wait > 0. {
                    cursor.notified = true;
                } else {
                    self.advance_shuttle(spline.points.len());
                }
                return (event, false);
            }
            return (None, false);
        }
        if last {
            let send = !cursor.notified && (stopped || (near && wait == 0.));
            cursor.notified |= send;
            return (if send { event } else { None }, stopped && wait == 0.);
        }
        if wait > 0. && cursor.fraction == 1. {
            cursor.notified = stopped;
            return (if stopped { event } else { None }, false);
        }
        if near || stopped {
            // 23D9F0 → 23BEA4 reads segment + 1 on forward arrival,
            // before 23D318 advances. Fractional subgoals skip this call.
            let arrived = cursor.fraction == 1.;
            if arrived {
                self.next += 1;
                cursor.fraction = 0.;
            }
            cursor.goal = None;
            self.path.clear();
            if arrived {
                return (event, false);
            }
        }
        (None, false)
    }
}
