// SPDX-License-Identifier: MPL-2.0
//! `TransitionScene` and its subclasses (3.x `2d/CCTransition.cpp`; MIT).
//!
//! The transition holds the incoming scene and the scene running when it
//! was created. Its lifecycle is upstream's: on enter it disables events,
//! sends `onExitTransitionDidStart` to the outgoing scene and `onEnter` to
//! the incoming one; when the effect ends (`finish`) it restores both
//! scenes and on the next scheduler pass replaces itself with the incoming
//! scene; its exit sends `onExit` to the outgoing scene and
//! `onEnterTransitionDidFinish` to the incoming one.
//!
//! Effects are evaluated from the elapsed fraction each frame with the
//! upstream easing: fades and cross-fades as group opacity and a colour
//! layer, move/slide/shrink/roto-zoom/jump-zoom as scene transforms. Tile,
//! page-turn, progress and 3D flip effects are drawn as a cross-fade.
use super::{Content, ObjId, Runtime, Script};
use crate::math::Vec2;
use crate::node::NodeId;
use crate::tween::Ease;
use anyhow::Result;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    None,
    Fade([u8; 3]),
    CrossFade,
    /// Incoming scene moves in from a side (0 left, 1 right, 2 top, 3 bottom).
    MoveIn(u8),
    /// Both scenes slide by one screen.
    SlideIn(u8),
    /// The outgoing scene pushes out (`TransitionSplit`-free variants).
    ShrinkGrow,
    RotoZoom,
    JumpZoom,
    /// Effects drawn as a cross-fade.
    Approximate,
}

#[derive(Clone, Debug)]
pub struct Transition {
    pub effect: Effect,
    pub duration: f32,
    pub elapsed: f32,
    pub in_scene: NodeId,
    pub out_scene: NodeId,
    pub in_on_top: bool,
    pub started: bool,
    pub finished: bool,
    pub send_cleanup: bool,
    /// Group opacity of the outgoing and incoming scenes and an overlay.
    pub out_alpha: u8,
    pub in_alpha: u8,
    pub overlay: Option<[u8; 4]>,
}

impl Transition {
    pub fn new(effect: Effect, duration: f32, in_scene: NodeId, out_scene: NodeId) -> Self {
        let in_on_top = !matches!(effect, Effect::CrossFade | Effect::Approximate | Effect::SlideIn(_));
        Transition { effect, duration: duration.max(0.), elapsed: 0., in_scene, out_scene, in_on_top, started: false, finished: false, send_cleanup: true, out_alpha: 255, in_alpha: 255, overlay: None }
    }
}

/// `TransitionScene::create(t, scene)`: the outgoing scene is the running
/// one, or a new empty scene.
pub fn create(rt: &mut Runtime, class: &'static str, effect: Effect, duration: f32, scene: NodeId) -> Result<ObjId> {
    let out = match rt.director.running {
        Some(r) => r,
        None => {
            let (_, n) = rt.new_node("Scene", Content::Plain);
            scene_defaults(rt, n)?;
            n
        }
    };
    anyhow::ensure!(out != scene, "Incoming scene must be different from the outgoing scene");
    let (obj, node) = rt.new_node(class, Content::Transition(Box::new(Transition::new(effect, duration, scene, out))));
    scene_defaults(rt, node)?;
    if matches!(effect, Effect::Approximate) {
        rt.warn_once(format!("{class} is drawn as a cross-fade"));
    }
    Ok(obj)
}

/// `Scene::init`: anchor (0.5, 0.5), ignore-anchor, window-sized.
pub fn scene_defaults(rt: &mut Runtime, n: NodeId) -> Result<()> {
    let size = rt.director.win_size();
    rt.graph.get_mut(n)?.ignore_anchor_for_position = true;
    rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
    rt.graph.set_content_size(n, size)
}

fn get(rt: &Runtime, node: NodeId) -> Option<Transition> {
    match &rt.ext.get(&node)?.content {
        Content::Transition(t) => Some((**t).clone()),
        _ => None,
    }
}
fn put(rt: &mut Runtime, node: NodeId, t: Transition) {
    if let Some(e) = rt.ext.get_mut(&node) {
        e.content = Content::Transition(Box::new(t));
    }
}

pub fn on_enter(rt: &mut Runtime, s: &mut dyn Script, node: NodeId, (in_scene, out_scene): (NodeId, NodeId)) -> Result<()> {
    rt.resume_node(node)?;
    rt.graph.get_mut(node)?.running = true;
    let obj = rt.obj_of(node);
    if rt.ext(node)?.handler.is_some() {
        s.node_event(rt, obj, "enter")?;
    }
    rt.events.enabled = false;
    rt.on_exit_transition_start(s, out_scene)?;
    rt.on_enter(s, in_scene)?;
    if let Some(mut t) = get(rt, node) {
        t.started = true;
        if matches!(t.effect, Effect::Fade(_)) {
            rt.graph.get_mut(in_scene)?.visible = false;
        }
        put(rt, node, t);
    }
    Ok(())
}

pub fn on_exit(rt: &mut Runtime, s: &mut dyn Script, node: NodeId, (in_scene, out_scene): (NodeId, NodeId)) -> Result<()> {
    rt.pause_node(node)?;
    rt.graph.get_mut(node)?.running = false;
    let obj = rt.obj_of(node);
    if rt.ext(node)?.handler.is_some() {
        s.node_event(rt, obj, "exit")?;
    }
    rt.events.enabled = true;
    rt.on_exit(s, out_scene)?;
    rt.on_enter_transition_finish(s, in_scene)
}

pub fn cleanup(rt: &mut Runtime, s: &mut dyn Script, node: NodeId, (_, out_scene): (NodeId, NodeId)) -> Result<()> {
    if get(rt, node).is_some_and(|t| t.send_cleanup) {
        rt.cleanup(s, out_scene)?;
    }
    Ok(())
}

fn ease_out_2(t: f32) -> f32 {
    Ease::RateOut(2.).apply(t)
}

/// Advances the running transition's effect.
pub fn update(rt: &mut Runtime, _s: &mut dyn Script, dt: f32) -> Result<()> {
    let Some(node) = rt.director.running else { return Ok(()) };
    let Some(mut t) = get(rt, node) else { return Ok(()) };
    if !t.started || t.finished {
        return Ok(());
    }
    t.elapsed += dt;
    let p = if t.duration > 0. { (t.elapsed / t.duration).clamp(0., 1.) } else { 1. };
    let size = rt.director.win_size();
    let (w, h) = (size.width, size.height);
    let (i, o) = (t.in_scene, t.out_scene);
    match t.effect {
        Effect::None => {}
        Effect::Fade(c) => {
            let (alpha, out_visible) = if p < 0.5 { (p * 2., true) } else { ((1. - p) * 2., false) };
            rt.graph.get_mut(o)?.visible = out_visible;
            rt.graph.get_mut(i)?.visible = !out_visible;
            t.overlay = Some([c[0], c[1], c[2], (alpha * 255.) as u8]);
        }
        Effect::CrossFade | Effect::Approximate => {
            t.out_alpha = ((1. - p) * 255.) as u8;
        }
        Effect::MoveIn(side) => {
            let e = ease_out_2(p);
            let from = side_offset(side, w, h);
            rt.graph.set_position(i, from * (1. - e))?;
        }
        Effect::SlideIn(side) => {
            let e = ease_out_2(p);
            let from = side_offset(side, w, h);
            rt.graph.set_position(i, from * (1. - e))?;
            rt.graph.set_position(o, from * -e)?;
        }
        Effect::ShrinkGrow => {
            let e = Ease::RateOut(2.).apply(p);
            for (n, sc, anchor) in [(i, e, Vec2::new(2. / 3., 0.5)), (o, 1. - e, Vec2::new(1. / 3., 0.5))] {
                rt.graph.set_anchor_point(n, anchor)?;
                let node = rt.graph.get_mut(n)?;
                node.scale_x = sc;
                node.scale_y = sc;
            }
        }
        Effect::RotoZoom => {
            // Out: scale 1 -> 0.001 with two turns in the first half; in: the
            // reverse in the second half.
            let (out_p, in_p) = ((p * 2.).min(1.), (p * 2. - 1.).clamp(0., 1.));
            for (n, q, vis) in [(o, out_p, p < 0.5), (i, 1. - in_p, p >= 0.5)] {
                rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
                let sc = 1. - q * 0.999;
                let node = rt.graph.get_mut(n)?;
                node.scale_x = sc;
                node.scale_y = sc;
                node.visible = vis;
                rt.graph.set_rotation(n, q * 720.)?;
            }
        }
        Effect::JumpZoom => {
            let (out_p, in_p) = ((p * 2.).min(1.), (p * 2. - 1.).clamp(0., 1.));
            let jump = |q: f32| (q * std::f32::consts::PI).sin() * h / 4.;
            rt.graph.get_mut(o)?.visible = p < 0.5;
            rt.graph.get_mut(i)?.visible = p >= 0.5;
            let os = 1. - out_p * 0.5;
            let node = rt.graph.get_mut(o)?;
            node.scale_x = os;
            node.scale_y = os;
            rt.graph.set_position(o, Vec2::new(-w * out_p, jump(out_p)))?;
            let is = 0.5 + in_p * 0.5;
            let node = rt.graph.get_mut(i)?;
            node.scale_x = is;
            node.scale_y = is;
            rt.graph.set_position(i, Vec2::new(w * (1. - in_p), jump(1. - in_p)))?;
        }
    }
    if p >= 1. {
        finish(rt, node, &mut t)?;
    }
    put(rt, node, t);
    Ok(())
}

fn side_offset(side: u8, w: f32, h: f32) -> Vec2 {
    match side {
        0 => Vec2::new(-w, 0.),
        1 => Vec2::new(w, 0.),
        2 => Vec2::new(0., h),
        _ => Vec2::new(0., -h),
    }
}

/// `TransitionScene::finish`: both scenes restored, then `setNewScene`
/// on the next scheduler pass.
fn finish(rt: &mut Runtime, node: NodeId, t: &mut Transition) -> Result<()> {
    t.finished = true;
    t.overlay = None;
    t.out_alpha = 255;
    t.in_alpha = 255;
    for (n, visible) in [(t.in_scene, true), (t.out_scene, false)] {
        if !rt.graph.contains(n) {
            continue;
        }
        rt.graph.set_position(n, Vec2::ZERO)?;
        rt.graph.set_rotation(n, 0.)?;
        rt.graph.set_anchor_point(n, Vec2::new(0.5, 0.5))?;
        let g = rt.graph.get_mut(n)?;
        g.visible = visible;
        g.scale_x = 1.;
        g.scale_y = 1.;
        g.additional = None;
    }
    let target = u64::from(rt.obj_of(node));
    rt.scheduler.schedule(target, "transition:finish", 0., crate::scheduler::REPEAT_FOREVER, 0., false);
    Ok(())
}

/// `TransitionScene::setNewScene`.
pub fn set_new_scene(rt: &mut Runtime, s: &mut dyn Script, obj: ObjId) -> Result<()> {
    rt.scheduler.unschedule(u64::from(obj), "transition:finish");
    let node = rt.node_of(obj)?;
    let Some(mut t) = get(rt, node) else { return Ok(()) };
    t.send_cleanup = rt.director.send_cleanup;
    let in_scene = t.in_scene;
    let out_scene = t.out_scene;
    put(rt, node, t);
    super::director::replace_scene(rt, s, in_scene)?;
    rt.events.enabled = true;
    if rt.graph.contains(out_scene) {
        rt.graph.get_mut(out_scene)?.visible = true;
    }
    Ok(())
}
