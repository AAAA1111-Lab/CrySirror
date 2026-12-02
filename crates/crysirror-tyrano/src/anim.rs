// SPDX-License-Identifier: MPL-2.0
//! Time: jQuery `animate` tweens, CSS animations and `setTimeout`s.
//!
//! Tweens change an element's inline style like jQuery's `animate`: one
//! queue per element (`fx`), `swing` by default, and `stop(true, true)`
//! jumps the running tween to its end and runs its completion. CSS
//! animations (`$.trans`, `animated <name>`) do not touch the inline
//! style: the renderer samples them on top of it, from the game's
//! `animate.css` keyframes, with `animation-fill-mode: both`. Completion
//! work is a [`Done`] the VM runs.
use crate::css::{Frame, Timing};
use crate::dom::Id;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prop {
    Left,
    Top,
    Width,
    Height,
    Opacity,
    /// `transform` parts set through the jQuery a3d/transform plugins.
    ScaleX,
    ScaleY,
    Rotate,
    TranslateX,
    TranslateY,
    FontSize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Easing {
    Swing,
    Linear,
    /// jQuery Easing plugin curves by name.
    Named(&'static str),
    Css(Timing),
}

impl Easing {
    pub fn parse(s: &str) -> Easing {
        match s.trim() {
            "" | "swing" => Easing::Swing,
            "linear" => Easing::Linear,
            n => match crate::css::PENNER.iter().find(|x| **x == n) {
                Some(x) => Easing::Named(x),
                None => Timing::parse(n).map_or(Easing::Swing, Easing::Css),
            },
        }
    }

    pub fn at(&self, p: f32) -> f32 {
        let p = p.clamp(0., 1.);
        use std::f32::consts::PI;
        match *self {
            Easing::Linear => p,
            Easing::Swing => 0.5 - (p * PI).cos() / 2.,
            Easing::Css(t) => t.at(p),
            Easing::Named(n) => crate::css::penner(n, p).unwrap_or_else(|| 0.5 - (p * PI).cos() / 2.),
        }
    }
}

/// Work to run when a tween, CSS animation or timer ends.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    /// `nextOrder()`.
    Next,
    /// A `[popopo]` interval sound (`type=file`).
    Popopo(Box<crate::popopo::Popopo>),
    /// `[trans]`: forelay the layer, then `completeTrans`.
    Trans(String),
    /// Remove the element.
    Remove(Id),
    /// Remove a CSS animation's classes (`animated <name>`).
    Unclass(Id, String),
    /// Empty an element's children.
    Empty(Id),
    /// `[bg]` finished: drop the old base layer; continue if waited.
    Bg { old: Id, wait: bool, cross: bool },
    /// `[anim]`/`[chara_*]`: one animation fewer (`kag.popAnimStack`).
    PopAnim,
    /// Decrement a shared counter; at zero run its work.
    Count(u32),
    /// `[wait]` elapsed.
    WaitEnd,
    /// Auto mode: the click wait elapsed.
    AutoNext,
    /// Set the inline opacity (end of a fade the style keeps).
    Opacity(Id, f32),
    /// Hide the element (`display: none`).
    Hide(Id),
    /// A quake ended.
    QuakeEnd,
    /// Play the next keyframe animation step (`[kanim]` loops).
    Kanim(u32),
    /// Set style properties.
    Style(Vec<(Id, Prop, f32)>),
    /// Start a tween (chained jQuery animations).
    Animate(Id, Vec<(Prop, f32)>, u64, Vec<Done>),
    /// `cancelWeakStop` and, when set, `nextOrder`.
    Resume(bool),
    /// `[chara_hide]`: spread the remaining characters.
    CharaRelayout(bool, u64),
    /// A script callback (`animate` completion).
    Js(u64),
    /// A script timer fired.
    JsTimer(u64),
    /// A camera move ended on an element: keep its end transform.
    Camera(Id, crate::fx::Camera),
    /// All camera moves ended (`wait` of the tag).
    CameraEnd(bool),
    /// `[mask]` covered the screen (`behind`: a picture mask).
    MaskOn(bool),
}

#[derive(Clone, Debug)]
pub struct Tween {
    pub node: Id,
    pub props: Vec<(Prop, Option<f32>, f32)>,
    pub start: Option<u64>,
    pub duration: u64,
    pub easing: Easing,
    pub done: Vec<Done>,
    /// Upstream animations counted by `[wa]`.
    pub counted: bool,
}

#[derive(Clone, Debug)]
pub struct CssAnim {
    pub node: Id,
    pub frames: Arc<Vec<Frame>>,
    pub start: u64,
    pub duration: u64,
    pub delay: u64,
    /// `None` is infinite.
    pub iterations: Option<f32>,
    pub alternate: bool,
    /// `animation-fill-mode` forwards (keep the last frame after the end).
    pub forwards: bool,
    pub timing: Timing,
    pub done: Vec<Done>,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub due: u64,
    pub done: Vec<Done>,
    pub tag: &'static str,
}

#[derive(Debug, Default)]
pub struct Anims {
    pub tweens: Vec<Tween>,
    pub css: Vec<CssAnim>,
    pub timers: Vec<Timer>,
    pub counters: BTreeMap<u32, (u32, Vec<Done>)>,
    next_counter: u32,
    /// `kag.tmp.num_anim`.
    pub count: i64,
    /// `[wa]` waiting.
    pub wait_anim: bool,
    /// Quake offset of the base element.
    pub quake: Option<Quake>,
    pub sheet: crate::css::Sheet,
}

#[derive(Clone, Debug)]
pub struct Quake {
    pub start: u64,
    pub end: u64,
    pub hmax: f32,
    pub vmax: f32,
    pub offset: [f32; 2],
    pub done: Vec<Done>,
}

impl Anims {
    pub fn counter(&mut self, n: u32, then: Vec<Done>) -> u32 {
        self.next_counter += 1;
        self.counters.insert(self.next_counter, (n, then));
        self.next_counter
    }

    pub fn busy(&self, node: Id) -> bool {
        self.tweens.iter().any(|t| t.node == node)
    }

    pub fn css_on(&self, node: Id) -> impl Iterator<Item = &CssAnim> {
        self.css.iter().filter(move |a| a.node == node)
    }
}

impl crate::vm::Vm {
    /// `$(el).animate(props, duration, easing, complete)`.
    pub fn animate(&mut self, node: Id, props: Vec<(Prop, f32)>, duration: u64, easing: Easing, done: Vec<Done>) {
        self.anim.tweens.push(Tween { node, props: props.into_iter().map(|(p, v)| (p, None, v)).collect(), start: None, duration, easing, done, counted: false });
    }

    /// `.stop(true, true)`: finish the running tween (completion runs),
    /// drop the queued ones.
    pub fn stop_anim(&mut self, node: Id, jump_to_end: bool) {
        let mut finished = Vec::new();
        let mut first = true;
        self.anim.tweens.retain(|t| {
            if t.node != node {
                return true;
            }
            if first && jump_to_end {
                finished.push(t.clone());
            }
            first = false;
            false
        });
        for mut t in finished {
            for (p, from, to) in t.props.iter_mut() {
                if from.is_none() {
                    *from = Some(*to);
                }
                self.set_prop(t.node, *p, *to);
            }
            for d in t.done {
                self.done(d);
            }
        }
    }

    pub fn css_animate(&mut self, node: Id, name: &str, duration: u64, done: Vec<Done>) -> bool {
        let Some(frames) = self.anim.sheet.keyframes.get(name).cloned() else {
            self.note(format!("CSS animation {name} is not in the game's style sheets"));
            return false;
        };
        self.anim.css.retain(|a| a.node != node || a.name != name);
        self.anim.css.push(CssAnim { node, frames, start: self.now, duration, delay: 0, iterations: Some(1.), alternate: false, forwards: true, timing: Timing::EASE, done, name: name.to_string() });
        true
    }

    pub fn timer(&mut self, ms: u64, tag: &'static str, done: Vec<Done>) {
        self.anim.timers.push(Timer { due: self.now + ms, done, tag });
    }

    fn prop(&self, node: Id, p: Prop) -> f32 {
        let Some(n) = self.dom.get(node) else { return 0. };
        let s = &n.style;
        match p {
            Prop::Left => s.left.unwrap_or(0.),
            Prop::Top => s.top.unwrap_or(0.),
            Prop::Width => s.width.unwrap_or_else(|| self.natural_size(node)[0]),
            Prop::Height => s.height.unwrap_or_else(|| self.natural_size(node)[1]),
            Prop::Opacity => s.opacity,
            Prop::ScaleX => s.transform.scale[0],
            Prop::ScaleY => s.transform.scale[1],
            Prop::Rotate => s.transform.rotate,
            Prop::TranslateX => s.transform.translate[0],
            Prop::TranslateY => s.transform.translate[1],
            Prop::FontSize => s.font.size.unwrap_or(16.),
        }
    }

    pub fn set_prop(&mut self, node: Id, p: Prop, v: f32) {
        let Some(n) = self.dom.get_mut(node) else { return };
        let s = &mut n.style;
        match p {
            Prop::Left => s.left = Some(v),
            Prop::Top => s.top = Some(v),
            Prop::Width => s.width = Some(v),
            Prop::Height => s.height = Some(v),
            Prop::Opacity => s.opacity = v.clamp(0., 1.),
            Prop::ScaleX => s.transform.scale[0] = v,
            Prop::ScaleY => s.transform.scale[1] = v,
            Prop::Rotate => s.transform.rotate = v,
            Prop::TranslateX => s.transform.translate[0] = v,
            Prop::TranslateY => s.transform.translate[1] = v,
            Prop::FontSize => s.font.size = Some(v),
        }
    }

    pub fn anim_step(&mut self, _dt: u64) -> anyhow::Result<()> {
        let now = self.now;
        // Tweens: the first of each element's queue runs.
        let mut started = std::collections::BTreeSet::new();
        let mut finished = Vec::new();
        let mut i = 0;
        while i < self.anim.tweens.len() {
            let node = self.anim.tweens[i].node;
            if !self.dom.alive(node) {
                let t = self.anim.tweens.remove(i);
                finished.extend(t.done);
                continue;
            }
            if !started.insert(node) {
                i += 1;
                continue;
            }
            if self.anim.tweens[i].start.is_none() {
                let props: Vec<(Prop, f32)> = self.anim.tweens[i].props.iter().map(|(p, _, _)| (*p, self.prop(node, *p))).collect();
                let t = &mut self.anim.tweens[i];
                t.start = Some(now);
                for ((_, from, _), (_, v)) in t.props.iter_mut().zip(props) {
                    *from = Some(v);
                }
            }
            let t = self.anim.tweens[i].clone();
            let p = if t.duration == 0 { 1. } else { (now - t.start.unwrap_or(now)) as f32 / t.duration as f32 };
            let e = t.easing.at(p.min(1.));
            for (prop, from, to) in &t.props {
                let f = from.unwrap_or(*to);
                self.set_prop(node, *prop, f + (to - f) * e);
            }
            if p >= 1. {
                let t = self.anim.tweens.remove(i);
                finished.extend(t.done);
                // The next queued tween of this element starts next frame.
                continue;
            }
            i += 1;
        }
        // CSS animations.
        let mut j = 0;
        while j < self.anim.css.len() {
            let a = &self.anim.css[j];
            let total = a.iterations.map(|n| (a.duration as f32 * n) as u64 + a.delay);
            if !self.dom.alive(a.node) || total.is_some_and(|t| now >= a.start + t) {
                // `[kanim]`/`[xanim]` keep their last frame (`animation-fill-mode:
                // forwards`) until stopped or replaced.
                if self.dom.alive(a.node) && a.forwards && matches!(a.name.as_str(), "kanim" | "xanim") {
                    finished.extend(std::mem::take(&mut self.anim.css[j].done));
                    j += 1;
                    continue;
                }
                let a = self.anim.css.remove(j);
                finished.extend(a.done);
                continue;
            }
            j += 1;
        }
        // Timers.
        let mut due: Vec<Timer> = Vec::new();
        self.anim.timers.retain(|t| {
            if t.due <= now {
                due.push(t.clone());
                false
            } else {
                true
            }
        });
        due.sort_by_key(|t| t.due);
        for t in due {
            finished.extend(t.done);
        }
        if let Some(q) = &mut self.anim.quake {
            if now >= q.end {
                let q = self.anim.quake.take().expect("quake");
                finished.extend(q.done);
            } else {
                // jQuery-based quake: a random offset each step.
                let r = |seed: u64| ((seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) >> 33) % 2001) as f32 / 1000. - 1.;
                q.offset = [r(now) * q.hmax, r(now ^ 0x9e37) * q.vmax];
            }
        }
        for d in finished {
            self.done(d);
        }
        Ok(())
    }

    /// Run completion work.
    pub fn done(&mut self, d: Done) {
        match d {
            Done::Next => self.next(),
            Done::Trans(layer) => {
                self.forelay(&layer);
                self.complete_trans();
                self.text_hide_next_img();
            }
            Done::Remove(id) => self.dom.remove(id),
            Done::Unclass(id, c) => {
                if self.dom.alive(id) {
                    self.dom.remove_class(id, &c);
                }
                self.anim.css.retain(|a| a.node != id || !c.split_whitespace().any(|x| x == a.name));
            }
            Done::Empty(id) => {
                if self.dom.alive(id) {
                    self.dom.clear_children(id);
                }
            }
            Done::Bg { old, wait, cross } => {
                if !cross {
                    self.dom.remove(old);
                }
                if wait {
                    self.stat.is_stop = false;
                    self.next();
                }
            }
            Done::PopAnim => {
                self.anim.count -= 1;
                if self.anim.count <= 0 {
                    self.anim.count = 0;
                    if self.anim.wait_anim {
                        self.anim.wait_anim = false;
                        self.stat.is_stop = false;
                        self.next();
                    }
                }
            }
            Done::Count(c) => {
                let fire = match self.anim.counters.get_mut(&c) {
                    Some((n, _)) => {
                        *n = n.saturating_sub(1);
                        *n == 0
                    }
                    None => false,
                };
                if fire && let Some((_, then)) = self.anim.counters.remove(&c) {
                    for d in then {
                        self.done(d);
                    }
                }
            }
            Done::WaitEnd => {
                self.stat.is_strong_stop = false;
                self.stat.is_stop = false;
                self.text.is_wait = false;
                self.next();
            }
            Done::AutoNext => self.auto_next(),
            Done::Opacity(id, v) => {
                if let Some(n) = self.dom.get_mut(id) {
                    n.style.opacity = v;
                }
            }
            Done::Hide(id) => {
                if let Some(n) = self.dom.get_mut(id) {
                    n.style.display = false;
                }
            }
            Done::QuakeEnd => {
                self.text.is_quake = false;
                if self.text.wait_quake {
                    self.text.wait_quake = false;
                    self.stat.is_stop = false;
                    self.next();
                }
            }
            Done::Kanim(id) => self.kanim_step(id),
            Done::Style(sets) => {
                for (id, p, v) in sets {
                    self.set_prop(id, p, v);
                }
            }
            Done::Animate(id, props, ms, then) => {
                if self.dom.alive(id) {
                    self.animate(id, props, ms, Easing::Swing, then);
                } else {
                    for d in then {
                        self.done(d);
                    }
                }
            }
            Done::Resume(next) => {
                self.stat.is_stop = false;
                if next {
                    self.next();
                }
            }
            Done::CharaRelayout(wait, time) => self.chara_relayout(wait, time),
            Done::Camera(id, c) => {
                if let Some(n) = self.dom.get_mut(id) {
                    n.style.transform = crate::dom::Transform { translate: [c[0], c[1]], scale: [c[2], c[2]], rotate: c[3], origin: [0.5, 0.5] };
                }
            }
            Done::CameraEnd(wait) => {
                self.stat.is_move_camera = false;
                if wait {
                    // `setTimeout(nextOrder, 300)`.
                    self.timer(300, "camera", vec![Done::Next]);
                } else if self.stat.is_wait_camera {
                    self.stat.is_wait_camera = false;
                    self.next();
                }
            }
            Done::MaskOn(behind) => {
                if !behind {
                    let g = self.stage.game_root;
                    self.dom.style(g).opacity = 0.;
                }
                self.next();
            }
            Done::Js(cb) => {
                if let Err(e) = self.lend(|js| js.callback(cb)) {
                    self.error(format!("script callback: {e}"));
                }
                let _ = self.requests();
            }
            Done::Popopo(p) => self.popopo_timer_done(&p),
            Done::JsTimer(tid) => {
                if let Some((cb, repeat)) = self.js_timers.get(&tid).copied() {
                    match repeat {
                        Some(ms) => self.timer(ms, "js", vec![Done::JsTimer(tid)]),
                        None => {
                            self.js_timers.remove(&tid);
                        }
                    }
                    if let Err(e) = self.lend(|js| js.callback(cb)) {
                        self.error(format!("script timer: {e}"));
                    }
                    let _ = self.requests();
                }
            }
        }
    }
}
