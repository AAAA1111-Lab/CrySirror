// SPDX-License-Identifier: MPL-2.0
//! Actions and the `ActionManager` of cocos2d-x 3.17.2 (`2d/CCAction*.cpp`,
//! MIT). Timing follows `ActionInterval::step`: the first step sets the
//! elapsed time to `MATH_EPSILON`, later steps add `dt`, and `update` gets
//! `clamp(elapsed / duration, 0, 1)`. Composites keep the upstream split,
//! skip and catch-up rules (`Sequence`, `Repeat`, `RepeatForever` jerk
//! prevention, `Spawn` padding with `DelayTime`). Position actions are
//! stackable (`CC_ENABLE_STACKABLE_ACTIONS`, on by default).
//!
//! Callbacks belong to the script host: `CallFunc` and the node removal of
//! `RemoveSelf` are queued as `Effect`s during the step and handed back by
//! `ActionManager::update`, which the host runs after the pass.
use crate::math::Vec2;
use crate::node::{Color3B, Graph, NodeId};
use crate::tween::{Ease, bezierat};
use anyhow::{Result, ensure};

/// `MATH_EPSILON` and `FLT_EPSILON`.
const MATH_EPSILON: f32 = 0.000_001;
const FLT_EPSILON: f32 = f32::EPSILON;

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// `CallFunc`/`CallFuncN`: the script handler and the action's target.
    Call { handler: u64, target: NodeId },
    /// `RemoveSelf`.
    Remove { target: NodeId, cleanup: bool },
    /// `FlipX`/`FlipY` on a sprite.
    Flip { target: NodeId, x: Option<bool>, y: Option<bool> },
    /// `Animate` displays a sprite frame (a script object id); `None`
    /// restores the frame shown when the animation started.
    Frame { target: NodeId, frame: Option<u32> },
}

#[derive(Clone, Debug)]
pub enum Kind {
    Delay,
    /// `MoveBy`, or `MoveTo` when `to` is set (the delta is taken at start).
    Move { to: Option<[f32; 3]>, delta: [f32; 3], start: [f32; 3], previous: [f32; 3] },
    Jump { to: Option<Vec2>, delta: Vec2, height: f32, jumps: u32, start: Vec2, previous: Vec2 },
    Bezier { to: bool, config: [Vec2; 3], original: [Vec2; 3], start: Vec2, previous: Vec2 },
    /// `ScaleTo` (`by == false`) or `ScaleBy`.
    Scale { by: bool, end: [f32; 3], start: [f32; 3], delta: [f32; 3] },
    RotateTo { is_3d: bool, dst: [f32; 3], start: [f32; 3], diff: [f32; 3] },
    RotateBy { is_3d: bool, delta: [f32; 3], start: [f32; 3] },
    Skew { by: bool, end: [f32; 2], start: [f32; 2], delta: [f32; 2] },
    /// `FadeTo`; FadeIn/FadeOut fix the destination at start.
    Fade { mode: FadeMode, to: f32, from: f32 },
    TintTo { to: Color3B, from: Color3B },
    TintBy { delta: [i16; 3], from: [i16; 3] },
    Blink { times: u32, original: bool },
    Sequence { actions: Box<[Action; 2]>, split: f32, last: i32 },
    Spawn { actions: Box<[Action; 2]> },
    Repeat { inner: Box<Action>, times: u32, total: u32, next_dt: f32 },
    RepeatForever { inner: Box<Action> },
    Speed { inner: Box<Action>, speed: f32 },
    Ease { inner: Box<Action>, ease: Ease },
    ReverseTime { inner: Box<Action> },
    // Instant actions.
    Show,
    Hide,
    ToggleVisibility,
    Place(Vec2),
    RemoveSelf { cleanup: bool },
    FlipX(bool),
    FlipY(bool),
    CallFunc { handler: u64 },
    /// `Animate`: frames with their accumulated split times (`splitTimes`).
    Animate { frames: Vec<(u32, f32)>, loops: u32, restore: bool, next: usize, executed: u32 },
    /// `TargetedAction`: runs `inner` on another node.
    Targeted { node: NodeId, inner: Box<Action> },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FadeMode {
    To,
    In,
    Out,
}

#[derive(Clone, Debug)]
pub struct Action {
    /// The script object the action was created as (0 for none): running
    /// copies keep it so `stopAction(action)` finds them.
    pub id: u32,
    pub tag: i32,
    pub duration: f32,
    elapsed: f32,
    first_tick: bool,
    done: bool,
    target: Option<NodeId>,
    /// `Animate::_origFrame`.
    original_frame: Option<u32>,
    pub kind: Kind,
}

struct Ctx<'a> {
    graph: &'a mut Graph,
    effects: &'a mut Vec<Effect>,
}

fn v3(p: Vec2, z: f32) -> [f32; 3] {
    [p.x, p.y, z]
}

impl Action {
    fn new(duration: f32, kind: Kind) -> Self {
        // ActionInterval::initWithDuration: FLT_EPSILON avoids division by 0.
        let duration = if duration.abs() <= MATH_EPSILON { MATH_EPSILON } else { duration };
        Self { id: 0, tag: -1, duration, elapsed: 0., first_tick: true, done: false, target: None, original_frame: None, kind }
    }
    fn instant(kind: Kind) -> Self {
        Self { id: 0, tag: -1, duration: 0., elapsed: 0., first_tick: true, done: false, target: None, original_frame: None, kind }
    }

    pub fn delay(d: f32) -> Self {
        Self::new(d, Kind::Delay)
    }
    pub fn move_by(d: f32, delta: Vec2) -> Self {
        Self::new(d, Kind::Move { to: None, delta: v3(delta, 0.), start: [0.; 3], previous: [0.; 3] })
    }
    pub fn move_to(d: f32, to: Vec2) -> Self {
        Self::new(d, Kind::Move { to: Some(v3(to, 0.)), delta: [0.; 3], start: [0.; 3], previous: [0.; 3] })
    }
    pub fn jump_by(d: f32, delta: Vec2, height: f32, jumps: u32) -> Self {
        Self::new(d, Kind::Jump { to: None, delta, height, jumps, start: Vec2::ZERO, previous: Vec2::ZERO })
    }
    pub fn jump_to(d: f32, to: Vec2, height: f32, jumps: u32) -> Self {
        Self::new(d, Kind::Jump { to: Some(to), delta: Vec2::ZERO, height, jumps, start: Vec2::ZERO, previous: Vec2::ZERO })
    }
    /// `BezierBy`/`BezierTo` with control points 1, 2 and the end point.
    pub fn bezier(d: f32, to: bool, config: [Vec2; 3]) -> Self {
        Self::new(d, Kind::Bezier { to, config, original: config, start: Vec2::ZERO, previous: Vec2::ZERO })
    }
    pub fn scale_to(d: f32, x: f32, y: f32) -> Self {
        Self::new(d, Kind::Scale { by: false, end: [x, y, 1.], start: [1.; 3], delta: [0.; 3] })
    }
    pub fn scale_by(d: f32, x: f32, y: f32) -> Self {
        Self::new(d, Kind::Scale { by: true, end: [x, y, 1.], start: [1.; 3], delta: [0.; 3] })
    }
    pub fn rotate_to(d: f32, x: f32, y: f32) -> Self {
        Self::new(d, Kind::RotateTo { is_3d: false, dst: [x, y, 0.], start: [0.; 3], diff: [0.; 3] })
    }
    pub fn rotate_by(d: f32, x: f32, y: f32) -> Self {
        Self::new(d, Kind::RotateBy { is_3d: false, delta: [x, y, 0.], start: [0.; 3] })
    }
    pub fn skew_to(d: f32, x: f32, y: f32) -> Self {
        Self::new(d, Kind::Skew { by: false, end: [x, y], start: [0.; 2], delta: [0.; 2] })
    }
    pub fn skew_by(d: f32, x: f32, y: f32) -> Self {
        Self::new(d, Kind::Skew { by: true, end: [x, y], start: [0.; 2], delta: [x, y] })
    }
    pub fn fade(d: f32, mode: FadeMode, to: u8) -> Self {
        Self::new(d, Kind::Fade { mode, to: f32::from(to), from: 0. })
    }
    pub fn tint_to(d: f32, to: Color3B) -> Self {
        Self::new(d, Kind::TintTo { to, from: Color3B::WHITE })
    }
    pub fn tint_by(d: f32, delta: [i16; 3]) -> Self {
        Self::new(d, Kind::TintBy { delta, from: [0; 3] })
    }
    pub fn blink(d: f32, times: u32) -> Self {
        Self::new(d, Kind::Blink { times, original: true })
    }
    /// `Sequence::createWithTwoActions`; longer lists nest to the left.
    pub fn sequence(mut actions: Vec<Action>) -> Result<Self> {
        ensure!(!actions.is_empty(), "empty cocos2d Sequence");
        if actions.len() == 1 {
            // Sequence::create with one action pads with ExtraAction.
            actions.push(Action::instant(Kind::Delay));
        }
        let mut it = actions.into_iter();
        let mut acc = it.next().expect("first");
        for next in it {
            let d = acc.duration + next.duration;
            acc = Self::new(d, Kind::Sequence { actions: Box::new([acc, next]), split: 0., last: -1 });
        }
        Ok(acc)
    }
    pub fn spawn(actions: Vec<Action>) -> Result<Self> {
        ensure!(!actions.is_empty(), "empty cocos2d Spawn");
        let mut it = actions.into_iter();
        let mut acc = it.next().expect("first");
        for next in it {
            let (d1, d2) = (acc.duration, next.duration);
            let (mut one, mut two) = (acc, next);
            if d1 > d2 {
                two = Self::sequence(vec![two, Self::delay(d1 - d2)])?;
            } else if d1 < d2 {
                one = Self::sequence(vec![one, Self::delay(d2 - d1)])?;
            }
            acc = Self::new(d1.max(d2), Kind::Spawn { actions: Box::new([one, two]) });
        }
        Ok(acc)
    }
    pub fn repeat(inner: Action, times: u32) -> Self {
        let d = inner.duration * times as f32;
        Self::new(d, Kind::Repeat { inner: Box::new(inner), times, total: 0, next_dt: 0. })
    }
    pub fn repeat_forever(inner: Action) -> Self {
        Self::instant(Kind::RepeatForever { inner: Box::new(inner) })
    }
    pub fn speed(inner: Action, speed: f32) -> Self {
        Self::instant(Kind::Speed { inner: Box::new(inner), speed })
    }
    pub fn ease(inner: Action, ease: Ease) -> Self {
        let d = inner.duration;
        Self::new(d, Kind::Ease { inner: Box::new(inner), ease })
    }
    pub fn reverse_time(inner: Action) -> Self {
        let d = inner.duration;
        Self::new(d, Kind::ReverseTime { inner: Box::new(inner) })
    }
    pub fn call(handler: u64) -> Self {
        Self::instant(Kind::CallFunc { handler })
    }
    pub fn instant_kind(kind: Kind) -> Self {
        Self::instant(kind)
    }
    /// `Animate::initWithAnimation`: `frames` are (frame object, delay
    /// units); the duration is `units * delay_per_unit * loops`.
    pub fn animate(frames: &[(u32, f32)], delay_per_unit: f32, loops: u32, restore: bool) -> Self {
        let total: f32 = frames.iter().map(|f| f.1).sum();
        let single = total * delay_per_unit;
        let mut acc = 0.;
        let split = frames.iter().map(|&(id, units)| {
            let t = if single > 0. { acc * delay_per_unit / single } else { 0. };
            acc += units;
            (id, t)
        }).collect();
        Self::new(single * loops.max(1) as f32, Kind::Animate { frames: split, loops: loops.max(1), restore, next: 0, executed: 0 })
    }
    pub fn targeted(node: NodeId, inner: Action) -> Self {
        Self::new(inner.duration, Kind::Targeted { node, inner: Box::new(inner) })
    }

    /// `reverse()` of the action classes that define one; `None` where the
    /// upstream class asserts (`MoveTo`, `ScaleTo`, ...).
    pub fn reverse(&self) -> Option<Action> {
        let d = self.duration;
        let neg3 = |v: [f32; 3]| [-v[0], -v[1], -v[2]];
        let k = match &self.kind {
            Kind::Delay => Kind::Delay,
            Kind::Move { to: None, delta, .. } => Kind::Move { to: None, delta: neg3(*delta), start: [0.; 3], previous: [0.; 3] },
            Kind::Jump { to: None, delta, height, jumps, .. } => Kind::Jump { to: None, delta: Vec2::new(-delta.x, -delta.y), height: *height, jumps: *jumps, start: Vec2::ZERO, previous: Vec2::ZERO },
            Kind::Bezier { to: false, config, .. } => {
                let r = [config[1] - config[2], config[0] - config[2], Vec2::new(-config[2].x, -config[2].y)];
                Kind::Bezier { to: false, config: r, original: r, start: Vec2::ZERO, previous: Vec2::ZERO }
            }
            Kind::Scale { by: true, end, .. } => Kind::Scale { by: true, end: end.map(|v| 1. / v), start: [0.; 3], delta: [0.; 3] },
            Kind::RotateBy { is_3d, delta, .. } => Kind::RotateBy { is_3d: *is_3d, delta: neg3(*delta), start: [0.; 3] },
            Kind::Skew { by: true, end, .. } => Kind::Skew { by: true, end: [-end[0], -end[1]], start: [0.; 2], delta: [0.; 2] },
            Kind::Fade { mode: FadeMode::In, .. } => Kind::Fade { mode: FadeMode::Out, to: 0., from: 0. },
            Kind::Fade { mode: FadeMode::Out, .. } => Kind::Fade { mode: FadeMode::In, to: 255., from: 0. },
            Kind::TintBy { delta, .. } => Kind::TintBy { delta: delta.map(|v| -v), from: [0; 3] },
            Kind::Blink { times, .. } => Kind::Blink { times: *times, original: true },
            Kind::Sequence { actions, .. } => return Action::sequence(vec![actions[1].reverse()?, actions[0].reverse()?]).ok(),
            Kind::Spawn { actions } => return Action::spawn(vec![actions[0].reverse()?, actions[1].reverse()?]).ok(),
            Kind::Repeat { inner, times, .. } => return Some(Action::repeat(inner.reverse()?, *times)),
            Kind::RepeatForever { inner } => return Some(Action::repeat_forever(inner.reverse()?)),
            Kind::Speed { inner, speed } => return Some(Action::speed(inner.reverse()?, *speed)),
            Kind::Ease { inner, ease } => return Some(Action::ease(inner.reverse()?, ease.reversed())),
            Kind::ReverseTime { inner } => return Some((**inner).clone()),
            Kind::Show => Kind::Hide,
            Kind::Hide => Kind::Show,
            Kind::ToggleVisibility => Kind::ToggleVisibility,
            Kind::FlipX(x) => Kind::FlipX(!x),
            Kind::FlipY(y) => Kind::FlipY(!y),
            Kind::CallFunc { handler } => Kind::CallFunc { handler: *handler },
            Kind::Animate { frames, loops, restore, .. } => {
                let mut rev: Vec<(u32, f32)> = frames.iter().map(|f| (f.0, 0.)).rev().collect();
                // Upstream reverses the frames with their delay units.
                let mut units: Vec<f32> = frames.windows(2).map(|w| w[1].1 - w[0].1).collect();
                units.push(1. - frames.last().map_or(0., |f| f.1));
                units.reverse();
                let mut acc = 0.;
                for (f, u) in rev.iter_mut().zip(units) {
                    f.1 = acc;
                    acc += u;
                }
                Kind::Animate { frames: rev, loops: *loops, restore: *restore, next: 0, executed: 0 }
            }
            Kind::Targeted { node, inner } => return Some(Action::targeted(*node, inner.reverse()?)),
            _ => return None,
        };
        Some(if self.is_instant() { Self::instant(k) } else { Self::new(d, k) })
    }

    pub fn is_instant(&self) -> bool {
        matches!(self.kind, Kind::Show | Kind::Hide | Kind::ToggleVisibility | Kind::Place(_) | Kind::RemoveSelf { .. }
            | Kind::FlipX(_) | Kind::FlipY(_) | Kind::CallFunc { .. }) || (self.duration == 0. && matches!(self.kind, Kind::Delay))
    }

    pub fn is_done(&self) -> bool {
        match &self.kind {
            Kind::RepeatForever { .. } => false,
            Kind::Speed { inner, .. } => inner.is_done(),
            _ if self.is_instant() => true,
            _ => self.done,
        }
    }

    fn start(&mut self, target: NodeId, cx: &mut Ctx) -> Result<()> {
        self.target = Some(target);
        self.elapsed = 0.;
        self.first_tick = true;
        self.done = false;
        let duration = self.duration;
        let n = cx.graph.get(target)?;
        let pos = n.position;
        let pos3 = v3(pos, n.position_z);
        match &mut self.kind {
            Kind::Move { to, delta, start, previous } => {
                *start = pos3;
                *previous = pos3;
                if let Some(end) = to {
                    *delta = [end[0] - pos3[0], end[1] - pos3[1], end[2] - pos3[2]];
                }
            }
            Kind::Jump { to, delta, start, previous, .. } => {
                *start = pos;
                *previous = pos;
                if let Some(end) = to {
                    *delta = *end - pos;
                }
            }
            Kind::Bezier { to, config, original, start, previous } => {
                *start = pos;
                *previous = pos;
                if *to {
                    // BezierTo is a BezierBy relative to the start position.
                    *config = original.map(|p| p - pos);
                }
            }
            Kind::Scale { by, end, start, delta } => {
                *start = [n.scale_x, n.scale_y, n.scale_z];
                *delta = if *by {
                    [start[0] * end[0] - start[0], start[1] * end[1] - start[1], start[2] * end[2] - start[2]]
                } else {
                    [end[0] - start[0], end[1] - start[1], end[2] - start[2]]
                };
            }
            Kind::RotateTo { is_3d, dst, start, diff } => {
                *start = if *is_3d { [n.rotation_x, n.rotation_y, n.rotation()] } else {
                    let (x, y) = n.rotation_skew();
                    [x, y, 0.]
                };
                for k in 0..3 {
                    // calculateAngles
                    start[k] = if start[k] > 0. { start[k] % 360. } else { start[k] % -360. };
                    let mut d = dst[k] - start[k];
                    if d > 180. {
                        d -= 360.;
                    }
                    if d < -180. {
                        d += 360.;
                    }
                    diff[k] = d;
                }
            }
            Kind::RotateBy { is_3d, start, .. } => {
                *start = if *is_3d { [n.rotation_x, n.rotation_y, n.rotation()] } else {
                    let (x, y) = n.rotation_skew();
                    [x, y, 0.]
                };
            }
            Kind::Skew { by, end, start, delta } => {
                *start = [n.skew_x, n.skew_y];
                if !*by {
                    // SkewTo: X wraps at 180, Y at 360 (upstream asymmetry).
                    start[0] = if start[0] > 0. { start[0] % 180. } else { start[0] % -180. };
                    start[1] = if start[1] > 0. { start[1] % 360. } else { start[1] % -360. };
                    for k in 0..2 {
                        let mut d = end[k] - start[k];
                        if d > 180. {
                            d -= 360.;
                        }
                        if d < -180. {
                            d += 360.;
                        }
                        delta[k] = d;
                    }
                }
            }
            Kind::Fade { mode, to, from } => {
                *from = f32::from(n.opacity());
                match mode {
                    FadeMode::In => *to = 255.,
                    FadeMode::Out => *to = 0.,
                    FadeMode::To => {}
                }
            }
            Kind::TintTo { from, .. } => *from = n.color(),
            Kind::TintBy { from, .. } => {
                let c = n.color();
                *from = [c.r.into(), c.g.into(), c.b.into()];
            }
            Kind::Blink { original, .. } => *original = n.visible,
            Kind::Sequence { actions, split, last } => {
                if duration > FLT_EPSILON {
                    *split = if actions[0].duration > FLT_EPSILON { actions[0].duration / duration } else { 0. };
                }
                *last = -1;
            }
            Kind::Spawn { actions } => {
                for a in actions.iter_mut() {
                    a.start(target, cx)?;
                }
            }
            Kind::Repeat { inner, total, next_dt, .. } => {
                *total = 0;
                *next_dt = inner.duration / duration;
                inner.start(target, cx)?;
            }
            Kind::RepeatForever { inner } | Kind::Speed { inner, .. } | Kind::Ease { inner, .. } | Kind::ReverseTime { inner } => {
                inner.start(target, cx)?;
            }
            Kind::Animate { next, executed, .. } => {
                *next = 0;
                *executed = 0;
                let original = cx.graph.get(target)?.frame;
                self.original_frame = original;
            }
            Kind::Targeted { node, inner } => {
                let node = *node;
                inner.start(node, cx)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn stop(&mut self, cx: &mut Ctx) -> Result<()> {
        match &mut self.kind {
            Kind::Blink { original, .. } => {
                if let Some(t) = self.target {
                    cx.graph.get_mut(t)?.visible = *original;
                }
            }
            Kind::Sequence { actions, last, .. } => {
                if *last >= 0 {
                    actions[*last as usize].stop(cx)?;
                }
            }
            Kind::Spawn { actions } => {
                for a in actions.iter_mut() {
                    a.stop(cx)?;
                }
            }
            Kind::Repeat { inner, .. } | Kind::Ease { inner, .. } | Kind::ReverseTime { inner } | Kind::Speed { inner, .. }
            | Kind::RepeatForever { inner } | Kind::Targeted { inner, .. } => inner.stop(cx)?,
            Kind::Animate { restore: true, .. } => {
                if let Some(t) = self.target.filter(|t| cx.graph.contains(*t)) {
                    cx.graph.get_mut(t)?.frame = self.original_frame;
                    cx.effects.push(Effect::Frame { target: t, frame: None });
                }
            }
            _ => {}
        }
        self.target = None;
        Ok(())
    }

    fn step(&mut self, dt: f32, cx: &mut Ctx) -> Result<()> {
        match &mut self.kind {
            Kind::RepeatForever { inner } => {
                inner.step(dt, cx)?;
                if inner.is_done() && inner.duration > 0. {
                    let mut diff = inner.elapsed - inner.duration;
                    if diff > inner.duration {
                        diff %= inner.duration;
                    }
                    let target = self.target.expect("started action");
                    inner.start(target, cx)?;
                    inner.step(0., cx)?;
                    inner.step(diff, cx)?;
                }
                return Ok(());
            }
            Kind::Speed { inner, speed } => return inner.step(dt * *speed, cx),
            _ => {}
        }
        if self.is_instant() {
            return self.update(1., cx);
        }
        if self.first_tick {
            self.first_tick = false;
            self.elapsed = MATH_EPSILON;
        } else {
            self.elapsed += dt;
        }
        let t = (self.elapsed / self.duration).clamp(0., 1.);
        let t = if t.is_nan() { 0. } else { t };
        self.update(t, cx)?;
        self.done = self.elapsed >= self.duration;
        Ok(())
    }

    fn update(&mut self, t: f32, cx: &mut Ctx) -> Result<()> {
        let Some(target) = self.target else { return Ok(()) };
        match &mut self.kind {
            Kind::Delay => {}
            Kind::Move { delta, start, previous, .. } => {
                let n = cx.graph.get_mut(target)?;
                let current = [n.position.x, n.position.y, n.position_z];
                for k in 0..3 {
                    start[k] += current[k] - previous[k];
                }
                let new = [start[0] + delta[0] * t, start[1] + delta[1] * t, start[2] + delta[2] * t];
                n.position = Vec2::new(new[0], new[1]);
                n.position_z = new[2];
                *previous = new;
            }
            Kind::Jump { delta, height, jumps, start, previous, .. } => {
                let frac = (t * *jumps as f32) % 1.;
                let y = *height * 4. * frac * (1. - frac) + delta.y * t;
                let x = delta.x * t;
                let n = cx.graph.get_mut(target)?;
                *start = *start + (n.position - *previous);
                let new = *start + Vec2::new(x, y);
                n.position = new;
                *previous = new;
            }
            Kind::Bezier { config, start, previous, .. } => {
                let x = bezierat(0., config[0].x, config[1].x, config[2].x, t);
                let y = bezierat(0., config[0].y, config[1].y, config[2].y, t);
                let n = cx.graph.get_mut(target)?;
                *start = *start + (n.position - *previous);
                let new = *start + Vec2::new(x, y);
                n.position = new;
                *previous = new;
            }
            Kind::Scale { start, delta, .. } => {
                let n = cx.graph.get_mut(target)?;
                n.scale_x = start[0] + delta[0] * t;
                n.scale_y = start[1] + delta[1] * t;
                n.scale_z = start[2] + delta[2] * t;
            }
            Kind::RotateTo { is_3d, start, diff, .. } => {
                let v = [start[0] + diff[0] * t, start[1] + diff[1] * t, start[2] + diff[2] * t];
                if *is_3d {
                    cx.graph.set_rotation_3d(target, v)?;
                } else {
                    cx.graph.set_rotation_skew(target, v[0], v[1])?;
                }
            }
            Kind::RotateBy { is_3d, delta, start } => {
                let v = [start[0] + delta[0] * t, start[1] + delta[1] * t, start[2] + delta[2] * t];
                if *is_3d {
                    cx.graph.set_rotation_3d(target, v)?;
                } else {
                    cx.graph.set_rotation_skew(target, v[0], v[1])?;
                }
            }
            Kind::Skew { start, delta, .. } => {
                let n = cx.graph.get_mut(target)?;
                n.skew_x = start[0] + delta[0] * t;
                n.skew_y = start[1] + delta[1] * t;
            }
            Kind::Fade { to, from, .. } => {
                // (GLubyte) of the float result truncates.
                cx.graph.set_opacity(target, (*from + (*to - *from) * t) as u8)?;
            }
            Kind::TintTo { to, from } => {
                let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t) as u8;
                cx.graph.set_color(target, Color3B { r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b) })?;
            }
            Kind::TintBy { delta, from } => {
                let mix = |a: i16, d: i16| (f32::from(a) + f32::from(d) * t) as i32 as u8;
                cx.graph.set_color(target, Color3B { r: mix(from[0], delta[0]), g: mix(from[1], delta[1]), b: mix(from[2], delta[2]) })?;
            }
            Kind::Blink { times, .. } => {
                if !self.done {
                    let slice = 1. / *times as f32;
                    let m = t % slice;
                    cx.graph.get_mut(target)?.visible = m > slice / 2.;
                }
            }
            Kind::Sequence { actions, split, last } => {
                let (found, new_t) = if t < *split {
                    (0usize, if *split != 0. { t / *split } else { 1. })
                } else {
                    (1usize, if *split == 1. { 1. } else { (t - *split) / (1. - *split) })
                };
                if found == 1 {
                    if *last == -1 {
                        // action[0] was skipped: run it whole.
                        actions[0].start(target, cx)?;
                        actions[0].update(1., cx)?;
                        actions[0].stop(cx)?;
                    } else if *last == 0 {
                        actions[0].update(1., cx)?;
                        actions[0].stop(cx)?;
                    }
                } else if *last == 1 {
                    actions[1].update(0., cx)?;
                    actions[1].stop(cx)?;
                }
                if found as i32 == *last && actions[found].is_done() {
                    return Ok(());
                }
                if found as i32 != *last {
                    actions[found].start(target, cx)?;
                }
                actions[found].update(new_t, cx)?;
                *last = found as i32;
            }
            Kind::Spawn { actions } => {
                for a in actions.iter_mut() {
                    a.update(t, cx)?;
                }
            }
            Kind::Repeat { inner, times, total, next_dt } => {
                let duration = self.duration;
                let instant = inner.is_instant();
                if t >= *next_dt {
                    while t >= *next_dt && *total < *times {
                        inner.update(1., cx)?;
                        *total += 1;
                        inner.stop(cx)?;
                        inner.start(target, cx)?;
                        *next_dt = inner.duration / duration * (*total + 1) as f32;
                    }
                    if (t - 1.).abs() < FLT_EPSILON && *total < *times {
                        inner.update(1., cx)?;
                        *total += 1;
                    }
                    if !instant {
                        if *total == *times {
                            inner.stop(cx)?;
                        } else {
                            inner.update(t - (*next_dt - inner.duration / duration), cx)?;
                        }
                    }
                } else {
                    inner.update((t * *times as f32) % 1., cx)?;
                }
            }
            Kind::Ease { inner, ease } => inner.update(ease.apply(t), cx)?,
            Kind::ReverseTime { inner } => inner.update(1. - t, cx)?,
            Kind::RepeatForever { .. } | Kind::Speed { .. } => {}
            Kind::Show => cx.graph.get_mut(target)?.visible = true,
            Kind::Hide => cx.graph.get_mut(target)?.visible = false,
            Kind::ToggleVisibility => {
                let n = cx.graph.get_mut(target)?;
                n.visible = !n.visible;
            }
            Kind::Place(p) => cx.graph.set_position(target, *p)?,
            Kind::RemoveSelf { cleanup } => cx.effects.push(Effect::Remove { target, cleanup: *cleanup }),
            Kind::FlipX(x) => cx.effects.push(Effect::Flip { target, x: Some(*x), y: None }),
            Kind::FlipY(y) => cx.effects.push(Effect::Flip { target, x: None, y: Some(*y) }),
            Kind::CallFunc { handler } => cx.effects.push(Effect::Call { handler: *handler, target }),
            Kind::Animate { frames, loops, next, executed, .. } => {
                let mut t = t;
                if t < 1. {
                    t *= *loops as f32;
                    let n = t as u32;
                    if n > *executed {
                        *next = 0;
                        *executed += 1;
                    }
                    t %= 1.;
                }
                while let Some(&(frame, split)) = frames.get(*next) {
                    if split > t {
                        break;
                    }
                    cx.graph.get_mut(target)?.frame = Some(frame);
                    cx.effects.push(Effect::Frame { target, frame: Some(frame) });
                    *next += 1;
                }
            }
            Kind::Targeted { inner, .. } => inner.update(t, cx)?,
        }
        Ok(())
    }
}

struct TargetActions {
    target: NodeId,
    paused: bool,
    actions: Vec<Action>,
}

/// `ActionManager`: targets in first-run order, actions in insertion order.
#[derive(Default)]
pub struct ActionManager {
    targets: Vec<TargetActions>,
}

impl ActionManager {
    /// `addAction` (runAction): starts the action at once.
    pub fn add(&mut self, graph: &mut Graph, mut action: Action, target: NodeId, paused: bool) -> Result<Vec<Effect>> {
        let mut effects = Vec::new();
        action.start(target, &mut Ctx { graph, effects: &mut effects })?;
        match self.targets.iter_mut().find(|t| t.target == target) {
            Some(t) => t.actions.push(action),
            None => self.targets.push(TargetActions { target, paused, actions: vec![action] }),
        }
        Ok(effects)
    }

    pub fn running(&self, target: NodeId) -> usize {
        self.targets.iter().find(|t| t.target == target).map_or(0, |t| t.actions.len())
    }

    pub fn by_tag(&self, target: NodeId, tag: i32) -> Option<&Action> {
        self.targets.iter().find(|t| t.target == target)?.actions.iter().find(|a| a.tag == tag)
    }

    pub fn pause(&mut self, target: NodeId, paused: bool) {
        for t in self.targets.iter_mut().filter(|t| t.target == target) {
            t.paused = paused;
        }
    }

    /// `removeAllActionsFromTarget` (stopAllActions) stops each action.
    pub fn remove_all(&mut self, graph: &mut Graph, target: NodeId) -> Result<Vec<Effect>> {
        let mut effects = Vec::new();
        if let Some(i) = self.targets.iter().position(|t| t.target == target) {
            let entry = self.targets.remove(i);
            for mut a in entry.actions {
                a.stop(&mut Ctx { graph, effects: &mut effects })?;
            }
        }
        Ok(effects)
    }

    /// `removeAction(action)`: every running copy of script action `id`.
    pub fn remove_by_id(&mut self, graph: &mut Graph, id: u32) -> Result<Vec<Effect>> {
        let mut effects = Vec::new();
        for t in &mut self.targets {
            let mut i = 0;
            while i < t.actions.len() {
                if t.actions[i].id == id {
                    let mut a = t.actions.remove(i);
                    a.stop(&mut Ctx { graph, effects: &mut effects })?;
                } else {
                    i += 1;
                }
            }
        }
        Ok(effects)
    }

    /// Whether a copy of script action `id` is still running.
    pub fn is_running_id(&self, id: u32) -> bool {
        self.targets.iter().any(|t| t.actions.iter().any(|a| a.id == id))
    }

    /// Script action ids of running actions (kept alive by the manager).
    pub fn running_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.targets.iter().flat_map(|t| t.actions.iter().map(|a| a.id)).filter(|id| *id != 0)
    }

    /// Every target with running actions.
    pub fn targets(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.targets.iter().map(|t| t.target)
    }

    pub fn remove_by_tag(&mut self, graph: &mut Graph, target: NodeId, tag: i32) -> Result<Vec<Effect>> {
        let mut effects = Vec::new();
        if let Some(t) = self.targets.iter_mut().find(|t| t.target == target)
            && let Some(i) = t.actions.iter().position(|a| a.tag == tag)
        {
            let mut a = t.actions.remove(i);
            a.stop(&mut Ctx { graph, effects: &mut effects })?;
        }
        Ok(effects)
    }

    /// One frame: step every running action; finished ones stop and leave.
    pub fn update(&mut self, graph: &mut Graph, dt: f32) -> Result<Vec<Effect>> {
        let mut effects = Vec::new();
        for entry in &mut self.targets {
            if entry.paused || !graph.contains(entry.target) {
                continue;
            }
            let mut i = 0;
            while i < entry.actions.len() {
                let cx = &mut Ctx { graph, effects: &mut effects };
                entry.actions[i].step(dt, cx)?;
                if entry.actions[i].is_done() {
                    let mut a = entry.actions.remove(i);
                    a.stop(cx)?;
                } else {
                    i += 1;
                }
            }
        }
        self.targets.retain(|t| !t.actions.is_empty() && graph.contains(t.target));
        Ok(effects)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (Graph, NodeId, ActionManager) {
        let mut g = Graph::default();
        let n = g.create("cc.Node");
        (g, n, ActionManager::default())
    }

    fn run(m: &mut ActionManager, g: &mut Graph, frames: usize, dt: f32) -> Vec<Effect> {
        (0..frames).flat_map(|_| m.update(g, dt).unwrap()).collect()
    }

    #[test]
    fn move_to_reaches_its_end_and_stacks_with_move_by() -> Result<()> {
        let (mut g, n, mut m) = setup();
        m.add(&mut g, Action::move_to(1., Vec2::new(100., 0.)), n, false)?;
        m.add(&mut g, Action::move_by(1., Vec2::new(0., 50.)), n, false)?;
        run(&mut m, &mut g, 1, 0.);
        run(&mut m, &mut g, 10, 0.1);
        let p = g.get(n)?.position;
        assert!((p.x - 100.).abs() < 1e-3 && (p.y - 50.).abs() < 1e-3, "{p:?}");
        assert_eq!(m.running(n), 0);
        Ok(())
    }

    #[test]
    fn sequence_runs_instant_actions_and_callbacks_once() -> Result<()> {
        let (mut g, n, mut m) = setup();
        let seq = Action::sequence(vec![Action::call(1), Action::delay(0.5), Action::instant_kind(Kind::Hide), Action::call(2)])?;
        m.add(&mut g, seq, n, false)?;
        let effects = run(&mut m, &mut g, 20, 0.05);
        assert_eq!(effects, [Effect::Call { handler: 1, target: n }, Effect::Call { handler: 2, target: n }]);
        assert!(!g.get(n)?.visible);
        Ok(())
    }

    #[test]
    fn repeat_and_repeat_forever_loop_without_drift() -> Result<()> {
        let (mut g, n, mut m) = setup();
        m.add(&mut g, Action::repeat(Action::sequence(vec![Action::delay(0.1), Action::call(5)])?, 3), n, false)?;
        let calls = run(&mut m, &mut g, 40, 0.05).len();
        assert_eq!(calls, 3);
        let (mut g, n, mut m) = setup();
        m.add(&mut g, Action::repeat_forever(Action::rotate_by(1., 360., 360.)), n, false)?;
        run(&mut m, &mut g, 1, 0.);
        run(&mut m, &mut g, 25, 0.1); // 2.5 turns; RotateBy never wraps upstream
        assert!((g.get(n)?.rotation() - 900.).abs() < 0.5, "{}", g.get(n)?.rotation());
        Ok(())
    }

    #[test]
    fn rotate_to_takes_the_short_way_and_fades_truncate() -> Result<()> {
        let (mut g, n, mut m) = setup();
        g.set_rotation(n, 350.)?;
        m.add(&mut g, Action::rotate_to(1., 10., 10.), n, false)?;
        m.add(&mut g, Action::fade(1., FadeMode::Out, 0), n, false)?;
        run(&mut m, &mut g, 1, 0.);
        run(&mut m, &mut g, 5, 0.1);
        assert!((g.get(n)?.rotation() - 360.).abs() < 0.1);
        assert_eq!(g.get(n)?.opacity(), 127); // 255 * (1 - 0.500001) truncated
        let (mut g, n, mut m) = setup();
        let spawn = Action::spawn(vec![Action::scale_to(1., 2., 2.), Action::sequence(vec![Action::delay(0.2), Action::call(9)])?])?;
        assert!((spawn.duration - 1.).abs() < 1e-6);
        m.add(&mut g, Action::ease(spawn, Ease::QuadOut), n, false)?;
        let effects = run(&mut m, &mut g, 30, 0.05);
        assert_eq!(effects.len(), 1);
        assert!((g.get(n)?.scale_x - 2.).abs() < 1e-4);
        Ok(())
    }
}
