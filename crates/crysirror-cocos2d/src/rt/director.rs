// SPDX-License-Identifier: MPL-2.0
//! `Director` scene stack and `GLView` design resolution (3.x
//! `base/CCDirector.cpp`, `platform/CCGLViewProtocol.cpp`; the 2.x
//! `CCDirector`/`CCEGLViewProtocol` follow the same rules).
use super::{Runtime, Script};
use crate::math::{Rect, Size, Vec2};
use crate::node::NodeId;
use anyhow::{Result, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    ExactFit,
    NoBorder,
    ShowAll,
    FixedHeight,
    FixedWidth,
}

impl Policy {
    pub fn from_code(code: i64) -> Self {
        match code {
            1 => Policy::NoBorder,
            2 => Policy::ShowAll,
            3 => Policy::FixedHeight,
            4 => Policy::FixedWidth,
            _ => Policy::ExactFit,
        }
    }
}

pub struct Director {
    pub stack: Vec<NodeId>,
    pub running: Option<NodeId>,
    pub next: Option<NodeId>,
    pub send_cleanup: bool,
    pub paused: bool,
    pub frame_size: Size,
    pub design: Size,
    pub policy: Policy,
    pub scale: Vec2,
    pub viewport: Rect,
    pub content_scale: f32,
    pub animation_interval: f64,
    pub notification: Option<NodeId>,
    pub display_stats: bool,
    pub projection: i64,
    pub depth_test: bool,
}

impl Director {
    pub fn new(frame_size: Size) -> Self {
        let mut d = Director {
            stack: Vec::new(),
            running: None,
            next: None,
            send_cleanup: false,
            paused: false,
            frame_size,
            design: frame_size,
            policy: Policy::ExactFit,
            scale: Vec2::new(1., 1.),
            viewport: Rect::new(0., 0., frame_size.width, frame_size.height),
            content_scale: 1.,
            animation_interval: 1. / 60.,
            notification: None,
            display_stats: false,
            projection: 1,
            depth_test: false,
        };
        d.update_design();
        d
    }

    /// `setDesignResolutionSize`.
    pub fn set_design(&mut self, w: f32, h: f32, policy: Policy) {
        if w == 0. || h == 0. {
            return;
        }
        self.design = Size::new(w, h);
        self.policy = policy;
        self.update_design();
    }

    pub fn set_frame_size(&mut self, w: f32, h: f32) {
        self.frame_size = Size::new(w, h);
        if self.design.width == 0. {
            self.design = self.frame_size;
        }
        self.update_design();
    }

    /// `updateDesignResolutionSize`.
    fn update_design(&mut self) {
        let (sw, sh) = (self.frame_size.width, self.frame_size.height);
        if sw <= 0. || sh <= 0. || self.design.width <= 0. || self.design.height <= 0. {
            return;
        }
        let (mut x, mut y) = (sw / self.design.width, sh / self.design.height);
        match self.policy {
            Policy::NoBorder => {
                x = x.max(y);
                y = x;
            }
            Policy::ShowAll => {
                x = x.min(y);
                y = x;
            }
            Policy::FixedHeight => {
                x = y;
                self.design.width = (sw / x).ceil();
            }
            Policy::FixedWidth => {
                y = x;
                self.design.height = (sh / y).ceil();
            }
            Policy::ExactFit => {}
        }
        self.scale = Vec2::new(x, y);
        let (vw, vh) = (self.design.width * x, self.design.height * y);
        self.viewport = Rect::new((sw - vw) / 2., (sh - vh) / 2., vw, vh);
    }

    /// `getWinSize` (points).
    pub fn win_size(&self) -> Size {
        self.design
    }
    pub fn win_size_in_pixels(&self) -> Size {
        Size::new(self.design.width * self.content_scale, self.design.height * self.content_scale)
    }
    pub fn visible_size(&self) -> Size {
        if self.policy == Policy::NoBorder {
            Size::new(self.frame_size.width / self.scale.x, self.frame_size.height / self.scale.y)
        } else {
            self.design
        }
    }
    pub fn visible_origin(&self) -> Vec2 {
        if self.policy == Policy::NoBorder {
            Vec2::new(
                (self.design.width - self.frame_size.width / self.scale.x) / 2.,
                (self.design.height - self.frame_size.height / self.scale.y) / 2.,
            )
        } else {
            Vec2::ZERO
        }
    }

    /// A frame-buffer pixel (top-left origin) in GL points
    /// (`GLView::handleTouchesBegin` and `convertToGL`).
    pub fn to_gl(&self, x: f32, y: f32) -> Vec2 {
        Vec2::new((x - self.viewport.origin.x) / self.scale.x, (self.frame_size.height - y - self.viewport.origin.y) / self.scale.y)
    }
    /// `convertToUI`: GL points to a top-left origin in points.
    pub fn to_ui(&self, p: Vec2) -> Vec2 {
        Vec2::new(p.x, self.design.height - p.y)
    }

    /// Nodes the director holds.
    pub fn roots(&self) -> Vec<NodeId> {
        let mut out: Vec<NodeId> = self.stack.clone();
        out.extend(self.running);
        out.extend(self.next);
        out.extend(self.notification);
        out
    }

    pub fn run_with_scene(&mut self, scene: NodeId) -> Result<()> {
        ensure!(self.running.is_none(), "runWithScene: a scene is already running");
        self.push_scene(scene);
        Ok(())
    }

    pub fn push_scene(&mut self, scene: NodeId) {
        self.send_cleanup = false;
        self.stack.push(scene);
        self.next = Some(scene);
    }
}

pub fn replace_scene(rt: &mut Runtime, s: &mut dyn Script, scene: NodeId) -> Result<()> {
    if rt.director.running.is_none() && rt.director.stack.is_empty() {
        rt.director.push_scene(scene);
        return Ok(());
    }
    if rt.director.next == Some(scene) {
        return Ok(());
    }
    if let Some(next) = rt.director.next.take() {
        if rt.graph.contains(next) && rt.graph.get(next)?.running {
            rt.on_exit(s, next)?;
        }
        rt.cleanup(s, next)?;
    }
    rt.director.send_cleanup = true;
    match rt.director.stack.last_mut() {
        Some(top) => *top = scene,
        None => rt.director.stack.push(scene),
    }
    rt.director.next = Some(scene);
    Ok(())
}

pub fn pop_scene(rt: &mut Runtime) -> Result<()> {
    rt.director.stack.pop();
    match rt.director.stack.last() {
        None => rt.out.end = true,
        Some(top) => {
            rt.director.send_cleanup = true;
            rt.director.next = Some(*top);
        }
    }
    Ok(())
}

/// `popToSceneStackLevel`.
pub fn pop_to_level(rt: &mut Runtime, s: &mut dyn Script, level: usize) -> Result<()> {
    if level == 0 {
        rt.out.end = true;
        return Ok(());
    }
    let mut c = rt.director.stack.len();
    if level >= c {
        return Ok(());
    }
    if rt.director.stack.last().copied() == rt.director.running {
        rt.director.stack.pop();
        c -= 1;
    }
    while c > level {
        let Some(current) = rt.director.stack.pop() else { break };
        if rt.graph.contains(current) && rt.graph.get(current)?.running {
            rt.on_exit(s, current)?;
        }
        rt.cleanup(s, current)?;
        c -= 1;
    }
    rt.director.next = rt.director.stack.last().copied();
    rt.director.send_cleanup = true;
    Ok(())
}

fn is_transition(rt: &Runtime, n: Option<NodeId>) -> bool {
    n.is_some_and(|n| matches!(rt.ext.get(&n).map(|e| &e.content), Some(super::Content::Transition(_))))
}

/// `Director::setNextScene`.
pub fn set_next_scene(rt: &mut Runtime, s: &mut dyn Script) -> Result<()> {
    let running = rt.director.running;
    let next = rt.director.next;
    let running_is_transition = is_transition(rt, running);
    let new_is_transition = is_transition(rt, next);
    if !new_is_transition {
        if let Some(r) = running.filter(|r| rt.graph.contains(*r)) {
            rt.on_exit_transition_start(s, r)?;
            rt.on_exit(s, r)?;
        }
        if rt.director.send_cleanup
            && let Some(r) = running.filter(|r| rt.graph.contains(*r))
        {
            rt.cleanup(s, r)?;
        }
    }
    rt.director.running = next;
    rt.director.next = None;
    if !running_is_transition && let Some(r) = rt.director.running {
        rt.on_enter(s, r)?;
        rt.on_enter_transition_finish(s, r)?;
    }
    Ok(())
}
