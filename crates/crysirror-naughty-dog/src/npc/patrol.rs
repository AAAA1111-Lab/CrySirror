// SPDX-License-Identifier: MPL-2.0
//! Navigation goals and knot events on authored skill-31 routes (BCAS20097).
//! Only the unparented +BC Walk, start -1 branches proven below.

use super::{EntryPatrol, Motion, follow};
use crate::nav::{Navigation, Spline, Terminal};
use glam::Vec3;

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Cursor {
    fraction: f32,
    goal: Option<Vec3>,
    notified: bool,
    waiting: f32,
    /// None: one way; Some: open shuttle, true in reverse.
    reverse: Option<bool>,
}

impl EntryPatrol {
    fn walk_mode(route: &Spline) -> Option<u32> {
        let knots = route.patrol_knots.as_ref()?;
        // 23DC90: Walk, no loop or parent transform.
        if route.flags != 0
            || route.parent.is_some()
            || route.points.len() < 2
            || knots.len() != route.points.len()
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
        route.properties.iter().find_map(|&(k, t, v)| {
            (k == 0x47dd_87a8 && t == 1).then_some(v)
        })
    }

    pub(crate) fn named(route: &Spline, position: [f32; 3]) -> Option<Self> {
        let knots = route.patrol_knots.as_ref()?;
        if Self::walk_mode(route)? != 1 || route.closest_distance(position.into()) != 0.
            || knots[..knots.len() - 1].iter().any(|k| k.wait != 0.)
        {
            return None;
        }
        // +85BDC: the supported message-free one-way path is a simple
        // two-point walk. Other one-way paths need named notifications.
        let plain = knots.len() == 2 && knots.iter().all(|k| k.wait == 0. && k.message.is_none());
        if !plain && (knots.len() < 3 || knots.iter().all(|k| k.message.is_none())) {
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
            1 => return Self::named(route, position),
            0 | 2 => {}
            _ => return None,
        }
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
        let (Some(knots), Some(cursor)) = (&spline.patrol_knots, self.named.as_mut()) else {
            return (None, true);
        };
        let Some(&knot) = knots.get(self.next) else { return (None, true) };
        let event = knot.notice();
        let wait = knot.wait;
        let shuttle = cursor.reverse.is_some();
        // State 2: 23EB28 -> 23D940 advances only when elapsed > delay.
        if cursor.notified && self.path.is_empty() {
            *speed = 0.;
            cursor.waiting += dt;
            if cursor.waiting <= wait { return (None, false); }
            if shuttle { self.advance_shuttle(knots.len()); }
            return (None, !shuttle);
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
                    self.advance_shuttle(knots.len());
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
