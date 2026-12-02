// SPDX-License-Identifier: MPL-2.0
//! `EventDispatcher` (3.x `base/CCEventDispatcher.cpp`), touch and keyboard
//! listeners, and `Menu`/`MenuItem*` touch tracking (`2d/CCMenu.cpp`,
//! `2d/CCMenuItem.cpp`; MIT).
//!
//! Listeners run fixed priorities below zero first, then scene-graph
//! listeners from the topmost node in visit order, then fixed priorities
//! above zero. A listener is skipped while disabled, unregistered or paused
//! (its node is not running). One-by-one touch listeners claim a touch by
//! returning true from "began"; a claimed touch with swallowing stops at
//! that listener. The pointer is touch 0.
use super::{Arg, Content, ObjId, Obj, Runtime, Script};
use crate::math::Vec2;
use crate::node::NodeId;
use anyhow::Result;
use std::collections::BTreeMap;

pub type ListenerId = u32;

/// `Handler` event numbers of the Lua binding (`ScriptHandlerMgr`).
pub mod handler {
    pub const TOUCH_BEGAN: i64 = 40;
    pub const TOUCH_MOVED: i64 = 41;
    pub const TOUCH_ENDED: i64 = 42;
    pub const TOUCH_CANCELLED: i64 = 43;
    pub const TOUCHES_BEGAN: i64 = 44;
    pub const TOUCHES_MOVED: i64 = 45;
    pub const TOUCHES_ENDED: i64 = 46;
    pub const TOUCHES_CANCELLED: i64 = 47;
    pub const MOUSE_DOWN: i64 = 48;
    pub const MOUSE_UP: i64 = 49;
    pub const MOUSE_MOVE: i64 = 50;
    pub const MOUSE_SCROLL: i64 = 51;
    pub const KEYBOARD_PRESSED: i64 = 52;
    pub const KEYBOARD_RELEASED: i64 = 53;
    pub const ACC: i64 = 54;
    pub const CUSTOM: i64 = 55;
    pub const PHYSICS_CONTACT_BEGIN: i64 = 56;
    pub const PHYSICS_CONTACT_PRESOLVE: i64 = 57;
    pub const PHYSICS_CONTACT_POSTSOLVE: i64 = 58;
    pub const PHYSICS_CONTACT_SEPERATE: i64 = 59;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    TouchOne,
    TouchAll,
    Mouse,
    Keyboard,
    Acceleration,
    Custom(String),
    PhysicsContact,
    /// 2.x `CCLayer:registerScriptTouchHandler(fn, multi, priority, swallow)`.
    LegacyTouch { multi: bool },
    /// quick-cocos2d-x 2.x scene dispatching to its touchable nodes.
    Quick2Scene,
}

#[derive(Clone, Debug)]
pub struct Listener {
    pub obj: ObjId,
    pub kind: Kind,
    pub node: Option<NodeId>,
    /// Fixed priority; 0 means scene-graph priority.
    pub priority: i32,
    pub enabled: bool,
    pub registered: bool,
    pub paused: bool,
    pub swallow: bool,
    pub handlers: BTreeMap<i64, u64>,
    pub claimed: Vec<i32>,
    /// A menu's own listener.
    pub menu: Option<NodeId>,
}

#[derive(Clone, Debug, Default)]
pub struct Touch {
    pub id: i32,
    pub point: Vec2,
    pub previous: Vec2,
    pub start: Vec2,
    /// Screen location (top-left origin, points).
    pub view: Vec2,
}

#[derive(Clone, Debug, Default)]
pub struct EventData {
    pub kind: &'static str,
    pub code: i64,
    pub target: Option<ObjId>,
    pub stopped: bool,
    pub touches: Vec<ObjId>,
    pub name: String,
    pub user: Option<u64>,
    pub key: i64,
}

#[derive(Default)]
pub struct Dispatcher {
    pub listeners: BTreeMap<ListenerId, Listener>,
    next: ListenerId,
    pub enabled: bool,
    pointer_down: bool,
    pointer: Vec2,
    touch: Option<ObjId>,
    keys: u64,
    in_dispatch: u32,
}

impl Dispatcher {
    pub fn new_listener(&mut self, obj: ObjId, kind: Kind) -> ListenerId {
        self.next += 1;
        self.listeners.insert(self.next, Listener {
            obj,
            kind,
            node: None,
            priority: 0,
            enabled: true,
            registered: false,
            paused: false,
            swallow: false,
            handlers: BTreeMap::new(),
            claimed: Vec::new(),
            menu: None,
        });
        self.next
    }
    /// Listener objects alive because they are registered.
    pub fn objects(&self) -> impl Iterator<Item = ObjId> + '_ {
        self.listeners.values().filter(|l| l.registered).map(|l| l.obj).chain(self.touch)
    }
    pub fn resume_node(&mut self, node: NodeId, running: bool) {
        for l in self.listeners.values_mut().filter(|l| l.node == Some(node)) {
            l.paused = !running;
        }
    }
    pub fn node_released(&mut self, node: NodeId) {
        for l in self.listeners.values_mut().filter(|l| l.node == Some(node)) {
            l.registered = false;
            l.node = None;
        }
    }
    pub fn remove(&mut self, id: ListenerId) {
        self.listeners.remove(&id);
    }
    pub fn unregister(&mut self, id: ListenerId) {
        if let Some(l) = self.listeners.get_mut(&id) {
            l.registered = false;
            l.claimed.clear();
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Menu {
    pub enabled: bool,
    pub tracking: bool,
    pub selected: Option<NodeId>,
    pub listener: Option<ListenerId>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ItemKind {
    Base,
    Sprite,
    Label,
    Toggle,
}

#[derive(Clone, Debug)]
pub struct MenuItem {
    pub kind: ItemKind,
    pub handler: Option<u64>,
    pub enabled: bool,
    pub selected: bool,
    /// Normal, selected and disabled images (`MenuItemSprite`).
    pub images: [Option<NodeId>; 3],
    pub label: Option<NodeId>,
    pub original_scale: f32,
    pub disabled_color: crate::node::Color3B,
    pub color_backup: crate::node::Color3B,
    pub sub_items: Vec<NodeId>,
    pub selected_index: usize,
}

impl Default for MenuItem {
    fn default() -> Self {
        MenuItem {
            kind: ItemKind::Base,
            handler: None,
            enabled: true,
            selected: false,
            images: [None; 3],
            label: None,
            original_scale: 1.,
            disabled_color: crate::node::Color3B { r: 126, g: 126, b: 126 },
            color_backup: crate::node::Color3B::WHITE,
            sub_items: Vec::new(),
            selected_index: 0,
        }
    }
}

/// `MenuItemLabel` zoom action tag.
const ZOOM_TAG: i32 = 0xc0c0_5002u32 as i32;

impl Runtime {
    pub fn item(&self, node: NodeId) -> Result<&MenuItem> {
        match &self.ext(node)?.content {
            Content::MenuItem(i) => Ok(i),
            _ => anyhow::bail!("the node is not a menu item"),
        }
    }
    pub fn item_mut(&mut self, node: NodeId) -> Result<&mut MenuItem> {
        match &mut self.ext_mut(node)?.content {
            Content::MenuItem(i) => Ok(i),
            _ => anyhow::bail!("the node is not a menu item"),
        }
    }

    /// `MenuItemSprite::updateImagesVisibility` and friends.
    pub fn update_item_images(&mut self, node: NodeId) -> Result<()> {
        let item = self.item(node)?.clone();
        let [n, s, d] = item.images;
        let set = |rt: &mut Runtime, id: Option<NodeId>, v: bool| -> Result<()> {
            if let Some(id) = id.filter(|i| rt.graph.contains(*i)) {
                rt.graph.get_mut(id)?.visible = v;
            }
            Ok(())
        };
        if item.enabled {
            if item.selected && s.is_some() {
                set(self, n, false)?;
                set(self, s, true)?;
            } else {
                set(self, n, true)?;
                set(self, s, false)?;
            }
            set(self, d, false)?;
        } else if d.is_some() {
            set(self, n, false)?;
            set(self, s, false)?;
            set(self, d, true)?;
        } else {
            set(self, n, true)?;
            set(self, s, false)?;
            set(self, d, false)?;
        }
        Ok(())
    }

    pub fn item_selected(&mut self, node: NodeId, on: bool) -> Result<()> {
        let item = self.item_mut(node)?;
        if !item.enabled {
            return Ok(());
        }
        item.selected = on;
        match item.kind.clone() {
            ItemKind::Sprite => self.update_item_images(node)?,
            ItemKind::Label => {
                let effects = self.actions.remove_by_tag(&mut self.graph, node, ZOOM_TAG)?;
                let _ = effects;
                let original = self.item(node)?.original_scale;
                if on {
                    let n = self.graph.get(node)?;
                    let start = n.scale_x;
                    if self.actions.by_tag(node, ZOOM_TAG).is_none() {
                        self.item_mut(node)?.original_scale = start;
                    }
                    let mut zoom = crate::action::Action::scale_to(0.1, start.max(original) * 1.2, start.max(original) * 1.2);
                    zoom.tag = ZOOM_TAG;
                    let paused = !self.graph.get(node)?.running;
                    self.actions.add(&mut self.graph, zoom, node, paused)?;
                } else {
                    let mut back = crate::action::Action::scale_to(0.1, original, original);
                    back.tag = ZOOM_TAG;
                    let paused = !self.graph.get(node)?.running;
                    self.actions.add(&mut self.graph, back, node, paused)?;
                }
            }
            ItemKind::Toggle => {
                let item = self.item(node)?.clone();
                if let Some(sub) = item.sub_items.get(item.selected_index).copied() {
                    self.item_selected(sub, on)?;
                }
            }
            ItemKind::Base => {}
        }
        Ok(())
    }

    /// `MenuItemToggle::setSelectedIndex`: the selected sub-item is the
    /// single child, sized like the toggle.
    pub fn toggle_select(&mut self, node: NodeId, index: usize) -> Result<()> {
        let item = self.item(node)?.clone();
        if index >= item.sub_items.len() {
            return Ok(());
        }
        if let Some(old) = item.sub_items.get(item.selected_index).copied()
            && self.graph.get(old)?.parent == Some(node)
        {
            self.graph.detach(old)?;
            if self.graph.get(old)?.running {
                self.graph.set_running(old, false)?;
            }
        }
        self.item_mut(node)?.selected_index = index;
        let sub = item.sub_items[index];
        if self.graph.get(sub)?.parent.is_none() {
            self.graph.attach(node, sub, 0, Some(0xc0c0_5001u32 as i32), None)?;
            if self.graph.get(node)?.running {
                self.graph.set_running(sub, true)?;
            }
        }
        let size = self.graph.get(sub)?.content_size();
        self.graph.set_content_size(node, size)?;
        self.graph.set_position(sub, Vec2::new(size.width / 2., size.height / 2.))?;
        Ok(())
    }

    /// `MenuItem::activate`: toggles advance first; the script tap handler
    /// gets (tag, item).
    pub fn item_activate(&mut self, s: &mut dyn Script, node: NodeId) -> Result<()> {
        let item = self.item(node)?.clone();
        if !item.enabled {
            return Ok(());
        }
        if item.kind == ItemKind::Toggle && !item.sub_items.is_empty() {
            let next = (item.selected_index + 1) % item.sub_items.len();
            self.toggle_select(node, next)?;
        }
        if item.kind == ItemKind::Label {
            let original = item.original_scale;
            self.actions.remove_by_tag(&mut self.graph, node, ZOOM_TAG)?;
            let n = self.graph.get_mut(node)?;
            n.scale_x = original;
            n.scale_y = original;
        }
        if let Some(h) = item.handler {
            let tag = self.graph.get(node)?.tag;
            let obj = self.obj_of(node);
            s.call(self, h, vec![Arg::Int(tag.into()), Arg::Obj(obj)])?;
        }
        Ok(())
    }

    fn item_for_touch(&mut self, menu: NodeId, p: Vec2) -> Result<Option<NodeId>> {
        let children = self.graph.children(menu)?.to_vec();
        for c in children.into_iter().rev() {
            let Ok(item) = self.item(c) else { continue };
            if !item.enabled || !self.graph.get(c)?.visible {
                continue;
            }
            let local = self.graph.convert_to_node_space(c, p)?;
            if super::rect_contains(self.graph.get(c)?.content_size(), local) {
                return Ok(Some(c));
            }
        }
        Ok(None)
    }

    fn menu_mut(&mut self, node: NodeId) -> Result<&mut Menu> {
        match &mut self.ext_mut(node)?.content {
            Content::Menu(m) => Ok(m),
            _ => anyhow::bail!("the node is not a menu"),
        }
    }

    fn menu_touch(&mut self, s: &mut dyn Script, menu: NodeId, phase: i64, p: Vec2) -> Result<bool> {
        let m = match &self.ext(menu)?.content {
            Content::Menu(m) => m.clone(),
            _ => return Ok(false),
        };
        match phase {
            handler::TOUCH_BEGAN => {
                if m.tracking || !m.enabled || !self.graph.get(menu)?.visible {
                    return Ok(false);
                }
                let mut up = self.graph.get(menu)?.parent;
                while let Some(u) = up {
                    if !self.graph.get(u)?.visible {
                        return Ok(false);
                    }
                    up = self.graph.get(u)?.parent;
                }
                let hit = self.item_for_touch(menu, p)?;
                if let Some(item) = hit {
                    let mm = self.menu_mut(menu)?;
                    mm.selected = Some(item);
                    mm.tracking = true;
                    self.item_selected(item, true)?;
                    return Ok(true);
                }
                Ok(false)
            }
            handler::TOUCH_MOVED => {
                let hit = self.item_for_touch(menu, p)?;
                if hit != m.selected {
                    if let Some(old) = m.selected.filter(|n| self.graph.contains(*n)) {
                        self.item_selected(old, false)?;
                    }
                    self.menu_mut(menu)?.selected = hit;
                    if let Some(new) = hit {
                        self.item_selected(new, true)?;
                    }
                }
                Ok(true)
            }
            _ => {
                if let Some(item) = m.selected.filter(|n| self.graph.contains(*n)) {
                    self.item_selected(item, false)?;
                    if phase == handler::TOUCH_ENDED {
                        self.item_activate(s, item)?;
                    }
                }
                if self.graph.contains(menu) {
                    let mm = self.menu_mut(menu)?;
                    mm.tracking = false;
                }
                Ok(true)
            }
        }
    }

    /// Scene-graph priority listeners in dispatch order: topmost first.
    fn ordered_listeners(&mut self, kinds: &[Kind]) -> Result<Vec<ListenerId>> {
        let mut rank: BTreeMap<NodeId, usize> = BTreeMap::new();
        let roots: Vec<NodeId> = self.director.running.into_iter().chain(self.director.notification).collect();
        for root in roots {
            for n in self.visit_targets(root)? {
                let next = rank.len();
                rank.insert(n, next);
            }
        }
        let mut fixed_neg = Vec::new();
        let mut graph = Vec::new();
        let mut fixed_pos = Vec::new();
        for (id, l) in &self.events.listeners {
            if !kinds.contains(&l.kind) || !l.registered {
                continue;
            }
            if l.priority < 0 {
                fixed_neg.push((l.priority, *id));
            } else if l.priority > 0 {
                fixed_pos.push((l.priority, *id));
            } else if let Some(r) = l.node.and_then(|n| rank.get(&n)) {
                graph.push((*r, *id));
            }
        }
        fixed_neg.sort();
        fixed_pos.sort();
        graph.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        Ok(fixed_neg.into_iter().map(|p| p.1).chain(graph.into_iter().map(|p| p.1)).chain(fixed_pos.into_iter().map(|p| p.1)).collect())
    }

    /// Visit order including invisible nodes (`visitTarget`) and the
    /// in/out scenes of a transition.
    fn visit_targets(&mut self, root: NodeId) -> Result<Vec<NodeId>> {
        let mut out = Vec::new();
        let mut stack = vec![(root, false)];
        while let Some((n, emitted)) = stack.pop() {
            if !self.graph.contains(n) {
                continue;
            }
            if emitted {
                out.push(n);
                continue;
            }
            if let Some((i, o)) = self.transition_of_pub(n) {
                stack.push((i, false));
                stack.push((o, false));
                out.push(n);
                continue;
            }
            let children = self.graph.sort_children(n)?.to_vec();
            let split = children.iter().position(|c| self.graph.get(*c).is_ok_and(|x| x.local_z >= 0)).unwrap_or(children.len());
            for c in children[split..].iter().rev() {
                stack.push((*c, false));
            }
            stack.push((n, true));
            for c in children[..split].iter().rev() {
                stack.push((*c, false));
            }
        }
        Ok(out)
    }

    pub fn visit_targets_pub(&mut self, root: NodeId) -> Result<Vec<NodeId>> {
        self.visit_targets(root)
    }

    pub fn transition_of_pub(&self, node: NodeId) -> Option<(NodeId, NodeId)> {
        match &self.ext.get(&node)?.content {
            Content::Transition(t) => Some((t.in_scene, t.out_scene)),
            _ => None,
        }
    }

    fn touch_object(&mut self, p: Vec2, phase: i64) -> ObjId {
        let view = self.director.to_ui(p);
        let id = match self.events.touch.filter(|t| self.objects.contains_key(t)) {
            Some(t) if phase != handler::TOUCH_BEGAN => t,
            _ => {
                let t = self.new_object("Touch", Obj::Touch(Touch { id: 0, point: p, previous: p, start: p, view }));
                self.events.touch = Some(t);
                t
            }
        };
        if let Some(o) = self.objects.get_mut(&id)
            && let Obj::Touch(t) = &mut o.obj
        {
            t.previous = t.point;
            t.point = p;
            t.view = view;
        }
        id
    }

    /// Feeds the pointer state of one host frame (canvas pixels).
    pub fn pointer(&mut self, s: &mut dyn Script, x: f32, y: f32, down: bool) -> Result<()> {
        let p = self.director.to_gl(x, y);
        let was = self.events.pointer_down;
        let moved = p != self.events.pointer;
        self.events.pointer = p;
        self.events.pointer_down = down;
        let phase = match (was, down) {
            (false, true) => handler::TOUCH_BEGAN,
            (true, true) if moved => handler::TOUCH_MOVED,
            (true, false) => handler::TOUCH_ENDED,
            _ => return Ok(()),
        };
        if !self.events.enabled {
            return Ok(());
        }
        let touch = self.touch_object(p, phase);
        self.dispatch_touch(s, touch, phase, p)?;
        if phase == handler::TOUCH_ENDED {
            self.events.touch = None;
        }
        Ok(())
    }

    fn dispatch_touch(&mut self, s: &mut dyn Script, touch: ObjId, phase: i64, p: Vec2) -> Result<()> {
        self.events.in_dispatch += 1;
        let event = self.new_object("EventTouch", Obj::Event(EventData { kind: "touch", code: phase - handler::TOUCH_BEGAN, touches: vec![touch], ..Default::default() }));
        let order = self.ordered_listeners(&[Kind::TouchOne, Kind::LegacyTouch { multi: false }, Kind::Quick2Scene])?;
        let mut swallowed = false;
        for id in order {
            let Some(l) = self.events.listeners.get(&id).cloned() else { continue };
            if !l.enabled || l.paused || !l.registered {
                continue;
            }
            let target = l.node.map(|n| self.obj_of(n));
            if let Some(Obj::Event(e)) = self.objects.get_mut(&event).map(|o| &mut o.obj) {
                e.target = target;
            }
            let claimed = if phase == handler::TOUCH_BEGAN {
                let c = self.listener_touch(s, &l, phase, touch, event, p)?;
                if c && let Some(l) = self.events.listeners.get_mut(&id).filter(|l| l.registered) {
                    l.claimed.push(0);
                }
                c
            } else if l.claimed.contains(&0) {
                self.listener_touch(s, &l, phase, touch, event, p)?;
                if phase != handler::TOUCH_MOVED && let Some(l) = self.events.listeners.get_mut(&id) {
                    l.claimed.retain(|t| *t != 0);
                }
                true
            } else {
                false
            };
            if self.event_stopped(event) {
                self.events.in_dispatch -= 1;
                return Ok(());
            }
            let swallow = self.events.listeners.get(&id).is_some_and(|l| l.registered && l.swallow);
            if claimed && swallow {
                swallowed = true;
                break;
            }
        }
        if !swallowed {
            // quick's touch manager: all-at-once at fixed priority -1.
            let name = ["began", "moved", "ended", "cancelled"][(phase - handler::TOUCH_BEGAN) as usize];
            self.quick_touch(s, name, p)?;
            let order = self.ordered_listeners(&[Kind::TouchAll, Kind::LegacyTouch { multi: true }])?;
            for id in order {
                let Some(l) = self.events.listeners.get(&id).cloned() else { continue };
                if !l.enabled || l.paused || !l.registered {
                    continue;
                }
                let code = phase - handler::TOUCH_BEGAN + handler::TOUCHES_BEGAN;
                if let Kind::LegacyTouch { .. } = l.kind {
                    if let Some(h) = l.handlers.get(&0).copied() {
                        let name = ["began", "moved", "ended", "cancelled"][(phase - handler::TOUCH_BEGAN) as usize];
                        s.call(self, h, vec![Arg::Str(name.into()), Arg::List(vec![Arg::Num(p.x.into()), Arg::Num(p.y.into()), Arg::Int(0)])])?;
                    }
                } else if let Some(h) = l.handlers.get(&code).copied() {
                    s.call(self, h, vec![Arg::List(vec![Arg::Obj(touch)]), Arg::Obj(event)])?;
                }
                if self.event_stopped(event) {
                    break;
                }
            }
        }
        self.events.in_dispatch -= 1;
        Ok(())
    }

    fn event_stopped(&self, event: ObjId) -> bool {
        matches!(self.objects.get(&event).map(|o| &o.obj), Some(Obj::Event(e)) if e.stopped)
    }

    fn listener_touch(&mut self, s: &mut dyn Script, l: &Listener, phase: i64, touch: ObjId, event: ObjId, p: Vec2) -> Result<bool> {
        if let Some(menu) = l.menu {
            return self.menu_touch(s, menu, phase, p);
        }
        if let (Kind::Quick2Scene, Some(scene)) = (&l.kind, l.node) {
            let name = ["began", "moved", "ended", "cancelled"][(phase - handler::TOUCH_BEGAN) as usize];
            return self.quick2_scene_touch(s, scene, name, p);
        }
        if let Kind::LegacyTouch { .. } = l.kind {
            let Some(h) = l.handlers.get(&0).copied() else { return Ok(false) };
            let name = ["began", "moved", "ended", "cancelled"][(phase - handler::TOUCH_BEGAN) as usize];
            let r = s.call(self, h, vec![Arg::Str(name.into()), Arg::Num(p.x.into()), Arg::Num(p.y.into())])?;
            return Ok(r.first().is_some_and(Arg::truthy));
        }
        let Some(h) = l.handlers.get(&phase).copied() else { return Ok(false) };
        let r = s.call(self, h, vec![Arg::Obj(touch), Arg::Obj(event)])?;
        Ok(r.first().is_some_and(Arg::truthy))
    }

    /// Keyboard press/release edges (`EventListenerKeyboard`); `code` is the
    /// `EventKeyboard::KeyCode` of this binding generation.
    pub fn key(&mut self, s: &mut dyn Script, code: i64, pressed: bool) -> Result<()> {
        if !self.events.enabled {
            return Ok(());
        }
        let event = self.new_object("EventKeyboard", Obj::Event(EventData { kind: "keyboard", key: code, code: i64::from(pressed), ..Default::default() }));
        let phase = if pressed { handler::KEYBOARD_PRESSED } else { handler::KEYBOARD_RELEASED };
        for id in self.ordered_listeners(&[Kind::Keyboard])? {
            let Some(l) = self.events.listeners.get(&id).cloned() else { continue };
            if !l.enabled || l.paused || !l.registered {
                continue;
            }
            if let Some(h) = l.handlers.get(&phase).copied() {
                s.call(self, h, vec![Arg::Int(code), Arg::Obj(event)])?;
            }
            if self.event_stopped(event) {
                break;
            }
        }
        Ok(())
    }

    /// Edges of the host key bits since the previous frame.
    pub fn keys(&mut self, s: &mut dyn Script, down: u64, map: &dyn Fn(u64) -> Option<i64>) -> Result<()> {
        let old = self.events.keys;
        self.events.keys = down;
        let changed = old ^ down;
        for bit in 0..64 {
            let mask = 1u64 << bit;
            if changed & mask == 0 {
                continue;
            }
            if let Some(code) = map(mask) {
                self.key(s, code, down & mask != 0)?;
            }
        }
        Ok(())
    }

    /// `EventDispatcher::dispatchCustomEvent`.
    pub fn custom_event(&mut self, s: &mut dyn Script, name: &str, user: Option<u64>) -> Result<()> {
        let event = self.new_object("EventCustom", Obj::Event(EventData { kind: "custom", name: name.to_owned(), user, ..Default::default() }));
        let order: Vec<ListenerId> = self.events.listeners.iter().filter(|(_, l)| l.kind == Kind::Custom(name.to_owned()) && l.registered).map(|(i, _)| *i).collect();
        for id in order {
            let Some(l) = self.events.listeners.get(&id).cloned() else { continue };
            if !l.enabled || l.paused {
                continue;
            }
            if let Some(h) = l.handlers.get(&handler::CUSTOM).copied() {
                s.call(self, h, vec![Arg::Obj(event)])?;
            }
            if self.event_stopped(event) {
                break;
            }
        }
        Ok(())
    }

    /// `addEventListenerWithSceneGraphPriority`.
    pub fn add_listener(&mut self, id: ListenerId, node: Option<NodeId>, priority: i32) -> Result<()> {
        let running = match node {
            Some(n) => self.graph.get(n)?.running,
            None => true,
        };
        let l = self.events.listeners.get_mut(&id).ok_or_else(|| anyhow::anyhow!("released event listener"))?;
        anyhow::ensure!(!l.registered, "the listener has been registered, please don't register it again");
        l.node = node;
        l.priority = priority;
        if priority != 0 && node.is_none() {
            l.paused = false;
        }
        l.registered = true;
        l.paused = !running;
        if let Some(n) = node {
            self.ext_mut(n)?.listeners.push(id);
        }
        Ok(())
    }

    /// `Layer::setTouchEnabled`: registers (or drops) the layer's script
    /// touch delegate. A non-zero 2.x delegate priority is a fixed priority;
    /// zero follows the scene graph.
    pub fn layer_touch(&mut self, layer: NodeId, enabled: bool) -> Result<()> {
        if let Some(old) = self.ext_mut(layer)?.touch_listener.take() {
            self.events.unregister(old);
        }
        self.ext_mut(layer)?.touch_enabled = enabled;
        if !enabled {
            return Ok(());
        }
        let Some((handler, multi, priority, swallow)) = self.ext(layer)?.touch_script else { return Ok(()) };
        let obj = self.new_object("EventListenerTouchOneByOne", Obj::Static);
        let id = self.events.new_listener(obj, Kind::LegacyTouch { multi });
        if let Some(l) = self.events.listeners.get_mut(&id) {
            l.swallow = swallow;
            l.handlers.insert(0, handler);
        }
        if let Some(o) = self.objects.get_mut(&obj) {
            o.obj = Obj::Listener(id);
        }
        self.add_listener(id, Some(layer), priority)?;
        self.ext_mut(layer)?.touch_listener = Some(id);
        Ok(())
    }

    /// The menu's own touch listener (`Menu::initWithArray`).
    pub fn menu_listener(&mut self, menu: NodeId) -> Result<()> {
        let obj = self.new_object("EventListenerTouchOneByOne", Obj::Static);
        let id = self.events.new_listener(obj, Kind::TouchOne);
        if let Some(l) = self.events.listeners.get_mut(&id) {
            l.swallow = true;
            l.menu = Some(menu);
        }
        if let Some(o) = self.objects.get_mut(&obj) {
            o.obj = Obj::Listener(id);
        }
        // 2.x menus are targeted delegates at kCCMenuHandlerPriority.
        let priority = if self.version.major < 3 { -128 } else { 0 };
        self.add_listener(id, Some(menu), priority)?;
        self.menu_mut(menu)?.listener = Some(id);
        Ok(())
    }
}

impl Default for Kind {
    fn default() -> Self {
        Kind::TouchOne
    }
}
