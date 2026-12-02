// SPDX-License-Identifier: MPL-2.0
//! Node touch events of the quick-cocos2d-x fork (Cocos2d-Lua 3.x and its
//! community edition, `external/lua/quick/LuaTouchEventManager.cpp`,
//! `LuaEventNode.cpp`; MIT).
//!
//! Any node can be made touchable (`Node:setTouchEnabled`). The manager is
//! an all-at-once listener at fixed priority -1. A new touch tries the
//! touchable nodes from the topmost in visit order: a node is eligible
//! when it and every touchable ancestor run, are visible and allow
//! capture, and the touch lies in its cascade bounding box. The capture
//! phase then runs from the outermost touchable ancestor down to the
//! target (any `false` stops it), and the target gets the targeting phase;
//! the target keeps receiving the touch, and a swallowing
//! target ends the search. Events reach scripts as
//! `node:EventDispatcher(type, event)`.
use super::{Arg, ObjId, Runtime, Script};
use crate::math::{Rect, Vec2};
use crate::node::NodeId;
use anyhow::Result;
use std::collections::BTreeMap;

/// `cc.NODE_TOUCH_EVENT`, `cc.NODE_TOUCH_CAPTURE_EVENT`.
pub const NODE_TOUCH_EVENT: i64 = 2;
pub const NODE_TOUCH_CAPTURE_EVENT: i64 = 3;
/// `Touch::DispatchMode`.
pub const ALL_AT_ONCE: i64 = 0;
pub const ONE_BY_ONE: i64 = 1;

#[derive(Clone, Copy, Debug)]
pub struct TouchNode {
    pub enabled: bool,
    pub capture: bool,
    pub swallow: bool,
    pub mode: i64,
}

impl Default for TouchNode {
    fn default() -> Self {
        TouchNode { enabled: false, capture: true, swallow: true, mode: ONE_BY_ONE }
    }
}

#[derive(Default)]
pub struct Quick {
    pub nodes: BTreeMap<NodeId, TouchNode>,
    /// Targets that accepted the current touch.
    targets: Vec<NodeId>,
    previous: Vec2,
    /// `CCEventDispatcher::s_nextid` (quick 2.x script event listeners).
    pub next_listener: i64,
}

impl Runtime {
    /// `utils::getCascadeBoundingBox`: the world box of the node's content
    /// merged with its visible children's.
    pub fn cascade_bounding_box(&self, n: NodeId) -> Result<Rect> {
        let mut cbb: Option<Rect> = None;
        let merge = |a: Option<Rect>, b: Rect| -> Rect {
            match a {
                None => b,
                Some(a) => {
                    let (x0, y0) = (a.min_x().min(b.min_x()), a.min_y().min(b.min_y()));
                    let (x1, y1) = (a.max_x().max(b.max_x()), a.max_y().max(b.max_y()));
                    Rect::new(x0, y0, x1 - x0, y1 - y0)
                }
            }
        };
        for c in self.graph.children(n)?.to_vec() {
            if !self.graph.get(c)?.visible {
                continue;
            }
            let b = self.cascade_bounding_box(c)?;
            if b.size.width <= 0. || b.size.height <= 0. {
                continue;
            }
            cbb = Some(merge(cbb, b));
        }
        let size = self.graph.get(n)?.content_size();
        if size.width > 0. && size.height > 0. {
            let b = Rect::new(0., 0., size.width, size.height).apply(&self.graph.node_to_world(n)?);
            cbb = Some(merge(cbb, b));
        }
        Ok(cbb.unwrap_or_default())
    }

    fn quick_parent(&self, n: NodeId) -> Option<NodeId> {
        let mut cur = self.graph.get(n).ok()?.parent;
        while let Some(p) = cur {
            if self.quick.nodes.get(&p).is_some_and(|t| t.enabled) {
                return Some(p);
            }
            cur = self.graph.get(p).ok()?.parent;
        }
        None
    }

    fn quick_eligible(&self, n: NodeId) -> bool {
        let mut cur = Some(n);
        while let Some(c) = cur {
            let Some(t) = self.quick.nodes.get(&c) else { return false };
            let visible = {
                let mut v = true;
                let mut x = Some(c);
                while let Some(y) = x {
                    match self.graph.get(y) {
                        Ok(node) => {
                            v &= node.visible;
                            x = node.parent;
                        }
                        Err(_) => break,
                    }
                }
                v
            };
            if !(self.graph.get(c).is_ok_and(|x| x.running) && visible && t.capture) {
                return false;
            }
            cur = self.quick_parent(c);
        }
        true
    }

    fn quick_event(&mut self, s: &mut dyn Script, n: NodeId, name: &str, capture: bool, mode: i64, p: Vec2) -> Result<bool> {
        let obj: ObjId = self.obj_of(n);
        let prev = self.quick.previous;
        let mut fields = vec![
            ("name".to_owned(), Arg::Str(name.into())),
            ("mode".to_owned(), Arg::Int(mode)),
            ("phase".to_owned(), Arg::Str(if capture { "capturing" } else { "targeting" }.into())),
        ];
        if mode == ALL_AT_ONCE {
            let point = Arg::Map(vec![("x".into(), Arg::Num(p.x.into())), ("y".into(), Arg::Num(p.y.into())), ("prevX".into(), Arg::Num(prev.x.into())), ("prevY".into(), Arg::Num(prev.y.into())), ("id".into(), Arg::Str("0".into()))]);
            fields.push(("points".into(), Arg::Map(vec![("0".into(), point)])));
        } else {
            fields.extend([("x".into(), Arg::Num(p.x.into())), ("y".into(), Arg::Num(p.y.into())), ("prevX".into(), Arg::Num(prev.x.into())), ("prevY".into(), Arg::Num(prev.y.into()))]);
        }
        let kind = if capture { NODE_TOUCH_CAPTURE_EVENT } else { NODE_TOUCH_EVENT };
        let r = s.call_method(self, obj, "EventDispatcher", vec![Arg::Int(kind), Arg::Map(fields)])?;
        Ok(r.first().is_some_and(Arg::truthy))
    }

    /// The manager's all-at-once callback for touch 0.
    pub fn quick_touch(&mut self, s: &mut dyn Script, phase: &str, p: Vec2) -> Result<()> {
        if !self.quick.nodes.values().any(|t| t.enabled) {
            return Ok(());
        }
        if phase == "began" {
            self.quick.previous = p;
            self.quick.targets.clear();
            // Topmost first, in visit order.
            let mut order: Vec<NodeId> = Vec::new();
            if let Some(scene) = self.director.running {
                for n in self.visit_targets_pub(scene)? {
                    if self.quick.nodes.get(&n).is_some_and(|t| t.enabled) {
                        order.push(n);
                    }
                }
            }
            order.reverse();
            for n in order {
                if !self.graph.contains(n) || !self.quick_eligible(n) {
                    continue;
                }
                if !self.cascade_bounding_box(n)?.contains_point(p) {
                    continue;
                }
                let t = self.quick.nodes[&n];
                let mut path = vec![n];
                let mut cur = self.quick_parent(n);
                while let Some(c) = cur {
                    path.push(c);
                    cur = self.quick_parent(c);
                }
                let mut go = true;
                for c in path.iter().rev() {
                    let r = self.quick_event(s, *c, "began", true, t.mode, p)?;
                    if t.mode == ONE_BY_ONE && !r {
                        go = false;
                        break;
                    }
                }
                if !go {
                    continue;
                }
                // LuaEventNode::ccTouchBegan keeps the target whatever the
                // script returns.
                self.quick_event(s, n, "began", false, t.mode, p)?;
                self.quick.targets.push(n);
                if self.quick.nodes.get(&n).is_some_and(|x| x.swallow) {
                    break;
                }
            }
            return Ok(());
        }
        for n in self.quick.targets.clone() {
            if !self.graph.contains(n) || !self.graph.get(n)?.running {
                continue;
            }
            let mode = self.quick.nodes.get(&n).map_or(ONE_BY_ONE, |t| t.mode);
            let mut path = vec![n];
            let mut cur = self.quick_parent(n);
            while let Some(c) = cur {
                path.push(c);
                cur = self.quick_parent(c);
            }
            for c in path.iter().rev() {
                self.quick_event(s, *c, phase, true, mode, p)?;
            }
            self.quick_event(s, n, phase, false, mode, p)?;
        }
        self.quick.previous = p;
        if phase == "ended" || phase == "cancelled" {
            self.quick.targets.clear();
        }
        self.quick.nodes.retain(|n, t| t.enabled && self.graph.contains(*n));
        Ok(())
    }
}
