// SPDX-License-Identifier: MPL-2.0
//! Node touch of quick-cocos2d-x 2.x (`CCNode.cpp`, `CCScene.cpp`,
//! `CCLuaEngine::executeNodeTouchEvent`; MIT).
//!
//! Any node can take touches: `addTouchEventListener` (an alias of
//! `registerScriptTouchHandler`) and `setTouchEnabled(true)` add a running
//! node to its scene's touchable list; layers keep the stock 2.x touch
//! delegate instead. A scene with touchable nodes is itself a targeted,
//! swallowing touch delegate at priority 0. On "began" it sorts the list by
//! draw order (topmost first; a node's order is taken when `visit` enters
//! it, before its children), skips nodes hidden by themselves or an
//! ancestor, and offers the touch to each node whose cascade bounding box
//! contains it; the first handler answering true keeps the touch, which
//! then receives "moved", "ended" or "cancelled". Handlers are called with
//! `(event, x, y)`.
use super::events::{Kind, ListenerId};
use super::{Arg, Content, Obj, Runtime, Script};
use crate::math::{Rect, Vec2};
use crate::node::NodeId;
use anyhow::Result;
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
pub struct Quick2 {
    /// `CCNode::setCascadeBoundingBox`.
    pub cascade_box: BTreeMap<NodeId, Rect>,
    /// `CCScene::m_touchableNodes` per scene, in insertion order.
    touchables: BTreeMap<NodeId, Vec<NodeId>>,
    /// The scene's own touch delegate and its `m_touchNode`.
    scenes: BTreeMap<NodeId, (ListenerId, Option<NodeId>)>,
}

fn merge(a: Option<Rect>, b: Rect) -> Rect {
    match a {
        None => b,
        Some(a) => {
            let (x0, y0) = (a.min_x().min(b.min_x()), a.min_y().min(b.min_y()));
            let (x1, y1) = (a.max_x().max(b.max_x()), a.max_y().max(b.max_y()));
            Rect::new(x0, y0, x1 - x0, y1 - y0)
        }
    }
}

impl Runtime {
    /// `CCNode::getCascadeBoundingBox(convertToWorld)` of quick 2.x: the
    /// children's boxes (zero-sized ones skipped) and the node's own
    /// cascade box, else its texture size (sprites and labels), in the
    /// parent's space; in world space when asked.
    pub fn quick2_cascade_box(&self, n: NodeId, to_world: bool) -> Result<Rect> {
        let node = self.graph.get(n)?;
        let to_parent = node.node_to_parent();
        let mut bx: Option<Rect> = None;
        for c in self.graph.children(n)?.to_vec() {
            let r = self.quick2_cascade_box(c, false)?;
            if r.size.width == 0. || r.size.height == 0. {
                continue;
            }
            bx = Some(merge(bx, r.apply(&to_parent)));
        }
        let own = match self.quick2.cascade_box.get(&n) {
            Some(r) if r.size.width > 0. && r.size.height > 0. => Some(*r),
            _ => match self.ext.get(&n).map(|e| &e.content) {
                Some(Content::Sprite(_) | Content::Label(_)) => {
                    let s = node.content_size();
                    (s.width > 0. && s.height > 0.).then(|| Rect::new(0., 0., s.width, s.height))
                }
                _ => None,
            },
        };
        if let Some(r) = own {
            bx = Some(merge(bx, r.apply(&to_parent)));
        }
        let mut bx = bx.unwrap_or_default();
        if to_world && let Some(p) = node.parent {
            bx = bx.apply(&self.graph.node_to_world(p)?);
        }
        Ok(bx)
    }

    /// `CCNode::getScene`: the root above the node when it is a scene.
    fn quick2_scene(&self, n: NodeId) -> Option<NodeId> {
        let mut cur = n;
        while let Some(p) = self.graph.get(cur).ok()?.parent {
            cur = p;
        }
        self.class_of(self.obj_of(cur)).contains("Scene").then_some(cur)
    }

    /// `CCNode::setTouchEnabled` of a non-layer node.
    pub fn quick2_set_touch(&mut self, n: NodeId, enabled: bool) -> Result<()> {
        if self.ext(n)?.touch_enabled == enabled {
            return Ok(());
        }
        self.ext_mut(n)?.touch_enabled = enabled;
        if self.graph.get(n)?.running {
            if enabled { self.quick2_register(n)? } else { self.quick2_unregister(n) }
        }
        Ok(())
    }

    /// `registerWithTouchDispatcher` → `CCScene::addTouchableNode`.
    pub fn quick2_register(&mut self, n: NodeId) -> Result<()> {
        let Some(scene) = self.quick2_scene(n) else { return Ok(()) };
        let list = self.quick2.touchables.entry(scene).or_default();
        if list.contains(&n) {
            return Ok(());
        }
        list.push(n);
        if !self.quick2.scenes.contains_key(&scene) {
            let obj = self.new_object("CCTouchDelegate", Obj::Static);
            let id = self.events.new_listener(obj, Kind::Quick2Scene);
            if let Some(l) = self.events.listeners.get_mut(&id) {
                l.swallow = true;
            }
            if let Some(o) = self.objects.get_mut(&obj) {
                o.obj = Obj::Listener(id);
            }
            self.add_listener(id, Some(scene), 0)?;
            self.quick2.scenes.insert(scene, (id, None));
        }
        Ok(())
    }

    /// `unregisterWithTouchDispatcher` → `CCScene::removeTouchableNode`.
    pub fn quick2_unregister(&mut self, n: NodeId) {
        let Some(scene) = self.quick2_scene(n) else { return };
        if let Some(list) = self.quick2.touchables.get_mut(&scene) {
            list.retain(|x| *x != n);
            if list.is_empty() {
                self.quick2.touchables.remove(&scene);
                if let Some((id, _)) = self.quick2.scenes.remove(&scene) {
                    self.events.unregister(id);
                }
            }
        }
    }

    pub fn quick2_node_released(&mut self, n: NodeId) {
        self.quick2.cascade_box.remove(&n);
        for list in self.quick2.touchables.values_mut() {
            list.retain(|x| *x != n);
        }
        for (_, touch) in self.quick2.scenes.values_mut() {
            if *touch == Some(n) {
                *touch = None;
            }
        }
    }

    /// `m_drawOrder` as `CCNode::visit` assigns it: pre-order over the
    /// sorted children; a hidden node's children are not visited.
    fn quick2_draw_order(&mut self, root: NodeId) -> Result<HashMap<NodeId, u32>> {
        let mut order = HashMap::new();
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            if !self.graph.contains(n) {
                continue;
            }
            order.insert(n, order.len() as u32 + 1);
            if !self.graph.get(n)?.visible {
                continue;
            }
            for c in self.graph.sort_children(n)?.to_vec().into_iter().rev() {
                stack.push(c);
            }
        }
        Ok(order)
    }

    fn quick2_handler_touch(&mut self, s: &mut dyn Script, n: NodeId, phase: &str, p: Vec2) -> Result<bool> {
        let Some((handler, ..)) = self.ext(n)?.touch_script else { return Ok(false) };
        let r = s.call(self, handler, vec![Arg::Str(phase.into()), Arg::Num(p.x.into()), Arg::Num(p.y.into())])?;
        Ok(match r.first() {
            Some(Arg::Bool(b)) => *b,
            Some(Arg::Int(i)) => *i != 0,
            Some(Arg::Num(f)) => *f as i64 != 0,
            _ => false,
        })
    }

    /// `CCScene::ccTouchBegan/Moved/Ended/Cancelled`.
    pub fn quick2_scene_touch(&mut self, s: &mut dyn Script, scene: NodeId, phase: &str, p: Vec2) -> Result<bool> {
        if phase != "began" {
            let Some(&(id, Some(n))) = self.quick2.scenes.get(&scene) else { return Ok(false) };
            // Moved goes to a running node only (and forgets a stopped
            // one); ended/cancelled always reach it and end the touch.
            let exists = self.graph.contains(n);
            let running = exists && self.graph.get(n)?.running;
            if (phase == "moved" && running) || (phase != "moved" && exists) {
                self.quick2_handler_touch(s, n, phase, p)?;
            }
            if phase != "moved" || !running {
                self.quick2.scenes.insert(scene, (id, None));
            }
            return Ok(true);
        }
        let Some(&(id, _)) = self.quick2.scenes.get(&scene) else { return Ok(false) };
        self.quick2.scenes.insert(scene, (id, None));
        let order = self.quick2_draw_order(scene)?;
        let mut list = self.quick2.touchables.get(&scene).cloned().unwrap_or_default();
        // sortAllTouchableNodes: a stable insertion sort, highest order first.
        list.sort_by(|a, b| order.get(b).unwrap_or(&0).cmp(order.get(a).unwrap_or(&0)));
        for n in list {
            if !self.graph.contains(n) {
                continue;
            }
            let mut visible = true;
            let mut cur = Some(n);
            while let Some(c) = cur {
                let node = self.graph.get(c)?;
                visible &= node.visible;
                cur = node.parent;
            }
            if !visible || !self.quick2_cascade_box(n, true)?.contains_point(p) {
                continue;
            }
            let ret = self.quick2_handler_touch(s, n, "began", p)?;
            if ret && self.graph.contains(n) && self.graph.get(n)?.running {
                self.quick2.scenes.insert(scene, (id, Some(n)));
            }
            if ret {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
