// SPDX-License-Identifier: MPL-2.0
//! The cocos2d runtime: engine objects, the `Director` frame loop, node
//! lifecycle and the autorelease pool, independent of a script binding.
//!
//! Objects carry a binding-neutral class (`Sprite`, `MoveBy`, ...). Scripts
//! hold object ids; an id is never reused, so a released object is seen
//! as gone (`tolua.isnull`) instead of aliasing a newer one.
//!
//! Lifetime follows cocos2d reference counting with autorelease: an object
//! survives a frame only when reachable from the director (running, next,
//! stacked and transition scenes and their subtrees), retained by a script
//! (`retain`), held by a cache (textures, sprite frames, animations), a
//! running action or a registered listener. Objects created during the
//! frame stay in the pool until its end (`PoolManager::clear`).
//!
//! The frame (`Director::drawScene`, 3.x): input events, then the
//! scheduler (the `ActionManager` first at `PRIORITY_SYSTEM`), then
//! `setNextScene`, then the visit that produces CrySirror layers.
pub mod audio;
pub mod director;
pub mod draw;
pub mod events;
pub mod label;
pub mod particle;
pub mod physics;
pub mod quick;
pub mod quick2;
pub mod render;
pub mod sprite;
pub mod tmx;
pub mod transition;
pub mod user_default;

use crate::action::{Action, ActionManager, Effect};
use crate::files::Files;
use crate::math::{Rect, Size, Vec2};
use crate::node::{Color3B, Graph, NodeId};
use crate::scheduler::Scheduler;
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub type ObjId = u32;

/// The scheduler target of the action manager (`PRIORITY_SYSTEM`).
pub const ACTION_MANAGER: u64 = 0;

/// Calls from the runtime into the script binding.
pub trait Script {
    /// A registered script handler with runtime arguments.
    fn call(&mut self, rt: &mut Runtime, handler: u64, args: Vec<Arg>) -> Result<Vec<Arg>>;
    /// `sendNodeEventToLua`/JS: "enter", "exit", "enterTransitionFinish",
    /// "exitTransitionStart", "cleanup".
    fn node_event(&mut self, rt: &mut Runtime, node: ObjId, event: &str) -> Result<()>;
    /// Releases handler ids the runtime no longer references.
    fn release_handler(&mut self, handler: u64);
    /// An object was released: its script identity ends.
    fn released(&mut self, object: ObjId);
    /// `object:method(args...)` on the script side (quick's
    /// `Node:EventDispatcher`).
    fn call_method(&mut self, rt: &mut Runtime, object: ObjId, method: &str, args: Vec<Arg>) -> Result<Vec<Arg>>;
    /// JSB `ScriptingCore::handleNodeEvent`: when the script object
    /// overrides the lifecycle method (`onEnter`, `onExit`,
    /// `onEnterTransitionDidFinish`, `onExitTransitionDidStart`,
    /// `cleanup`), runs it and answers true; the native work then happens
    /// only when the script calls `_super`.
    fn lifecycle(&mut self, _rt: &mut Runtime, _node: ObjId, _method: &str) -> Result<bool> {
        Ok(false)
    }
}

/// Values passed to script handlers.
#[derive(Clone, Debug)]
pub enum Arg {
    Nil,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Obj(ObjId),
    Point(Vec2),
    List(Vec<Arg>),
    /// A script table with string keys.
    Map(Vec<(String, Arg)>),
}

impl Arg {
    pub fn truthy(&self) -> bool {
        !matches!(self, Arg::Nil | Arg::Bool(false))
    }
}

#[derive(Clone, Debug)]
pub enum Obj {
    Node(NodeId),
    /// An action as created by a script; running copies keep its id.
    Action(Box<Action>),
    Frame(sprite::Frame),
    Texture(sprite::TexId),
    Animation(sprite::Animation),
    Listener(events::ListenerId),
    Touch(events::Touch),
    Event(events::EventData),
    /// `PhysicsContact` between two shapes.
    Contact(ObjId, ObjId),
    /// `PhysicsBody`/`PhysicsShape` (state in `Runtime::physics`).
    Body,
    Shape,
    /// A scene's `PhysicsWorld`.
    World(NodeId),
    /// Singletons and stateless helpers (`Director`, `FileUtils`, ...).
    Static,
}

#[derive(Clone, Debug)]
pub struct Object {
    pub class: &'static str,
    pub obj: Obj,
    /// Script `retain` count above the autorelease reference.
    pub retained: u32,
}

/// Per-node runtime state beyond the shared `Node` fields.
#[derive(Clone, Debug, Default)]
pub struct NodeExt {
    pub obj: ObjId,
    pub content: Content,
    /// `registerScriptHandler` node event handler.
    pub handler: Option<u64>,
    /// `scheduleUpdateWithPriorityLua` handler.
    pub update: Option<u64>,
    pub transition_finished: bool,
    /// Listeners attached with scene-graph priority.
    pub listeners: Vec<events::ListenerId>,
    /// `Layer:registerScriptTouchHandler(fn, multi, priority, swallow)`.
    pub touch_script: Option<(u64, bool, i32, bool)>,
    /// The layer's touch listener while touch is enabled.
    pub touch_listener: Option<events::ListenerId>,
    /// `Layer::setTouchEnabled` state.
    pub touch_enabled: bool,
    /// quick-cocos2d-x 2.x `CCEventDispatcher::addScriptEventListener`:
    /// event number → listener id → handler.
    pub script_listeners: BTreeMap<i64, BTreeMap<i64, u64>>,
    /// quick 2.x: touch goes through the scene's touchable list (a
    /// non-layer node).
    pub quick2_touch: bool,
    /// `SpriteBatchNode::setBlendFunc` additive: the sprites it batches
    /// draw additively.
    pub batch_additive: bool,
}

/// quick-cocos2d-x 2.x node event numbers (`kCCNodeOnEnter`, …).
pub mod node_event {
    pub const ENTER: i64 = 1;
    pub const EXIT: i64 = 2;
    pub const ENTER_TRANSITION_FINISH: i64 = 3;
    pub const EXIT_TRANSITION_START: i64 = 4;
    pub const CLEANUP: i64 = 5;
    pub const ENTER_FRAME: i64 = 6;

    pub fn number(event: &str) -> Option<i64> {
        Some(match event {
            "enter" => ENTER,
            "exit" => EXIT,
            "enterTransitionFinish" => ENTER_TRANSITION_FINISH,
            "exitTransitionStart" => EXIT_TRANSITION_START,
            "cleanup" => CLEANUP,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub enum Content {
    #[default]
    Plain,
    Sprite(sprite::Sprite),
    /// `LayerColor`/`LayerGradient`: colour from the node, gradient ends.
    Color(Option<Gradient>),
    Label(Box<label::Label>),
    Menu(events::Menu),
    MenuItem(Box<events::MenuItem>),
    Tiles(Box<tmx::TileLayer>),
    Particles(Box<particle::System>),
    Transition(Box<transition::Transition>),
    /// `DrawNode` primitives in node space.
    Draw(Vec<draw::Tri>),
    /// `ClippingNode`: the stencil node and its settings.
    Clip { stencil: Option<NodeId>, alpha_threshold: f32, inverted: bool },
    /// `ProgressTimer` over a sprite.
    Progress(Box<sprite::Progress>),
    /// `TMXTiledMap` (its data lives in `Runtime::maps`).
    Map,
}

#[derive(Clone, Copy, Debug)]
pub struct Gradient {
    pub start: [u8; 4],
    pub end: [u8; 4],
    pub vector: Vec2,
    pub compressed: bool,
}

/// What a script asked the host for during the frame.
#[derive(Default)]
pub struct Output {
    pub audio: Vec<audio::Command>,
    pub log: Vec<String>,
    pub end: bool,
    /// Writes to the save mount (`UserDefault`, writable-path files).
    pub saves: Vec<(String, Vec<u8>)>,
}

/// Engine version facts a binding fixes (affects defaults).
#[derive(Clone, Copy, Debug)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

pub struct Runtime {
    pub version: Version,
    pub graph: Graph,
    pub scheduler: Scheduler,
    pub actions: ActionManager,
    pub files: Files,
    pub objects: BTreeMap<ObjId, Object>,
    pub ext: HashMap<NodeId, NodeExt>,
    next_obj: ObjId,
    /// Objects created this frame (the autorelease pool).
    pool: Vec<ObjId>,
    pub director: director::Director,
    pub textures: sprite::Textures,
    pub frames: BTreeMap<String, ObjId>,
    pub frame_aliases: BTreeMap<String, String>,
    pub animations: BTreeMap<String, ObjId>,
    pub events: events::Dispatcher,
    pub user_default: user_default::UserDefault,
    pub fonts: label::Fonts,
    pub audio: audio::Audio,
    pub out: Output,
    pub singletons: BTreeMap<&'static str, ObjId>,
    /// Image sizes of game files (pixels).
    pub images: std::sync::Arc<dyn crysirror_core::service::ImageMetadata>,
    pub frame_count: u64,
    pub time: f64,
    /// Handlers released by the runtime, for the binding to drop.
    pub dropped_handlers: Vec<u64>,
    pub warned: BTreeSet<String>,
    /// Decoded images for the host to publish (texture, resource).
    pub publish: Vec<(sprite::TexId, std::sync::Arc<dyn crysirror_core::image_processing::ImageResource>)>,
    /// Particle systems that emptied with `autoRemoveOnFinish`.
    pub auto_remove: Vec<NodeId>,
    /// `TMXTiledMap` data by map node.
    pub maps: HashMap<NodeId, tmx::Map>,
    /// `addImageAsync` completions: (handler, texture object).
    pub async_textures: Vec<(u64, ObjId)>,
    /// `scheduleScriptFunc` entries and their handlers.
    pub script_entries: BTreeMap<u32, u64>,
    /// `Application::getTargetPlatform` (`cc.PLATFORM_OS_*`).
    pub platform: i64,
    /// quick-cocos2d-x `CCFileUtils::setCachePath` (empty: the writable path).
    pub cache_path: String,
    pub physics: physics::Physics,
    /// Files scripts wrote under the writable path.
    pub writable: BTreeMap<String, Vec<u8>>,
    /// Directories scripts created under the writable path (`lfs.mkdir`).
    pub writable_dirs: std::collections::BTreeSet<String>,
    /// quick-cocos2d-x node touch state.
    pub quick: quick::Quick,
    pub quick2: quick2::Quick2,
    /// `Image::setPVRImagesHavePremultipliedAlpha`.
    pub pvr_premultiplied: bool,
    /// JSB `setCalledFromScript`: the lifecycle call a script `_super`
    /// started, which runs natively instead of going back to the script.
    pub script_super: Option<(NodeId, &'static str)>,
    /// JSB `sys.localStorage`.
    pub local_storage: BTreeMap<String, String>,
    /// `MenuItemFont::setFontName/setFontSize` (class-wide).
    pub menu_font: (String, f32),
}

impl Runtime {
    pub fn new(
        version: Version,
        files: Files,
        images: std::sync::Arc<dyn crysirror_core::service::ImageMetadata>,
        fonts: Option<std::sync::Arc<dyn crysirror_core::service::FontLibrary>>,
        frame_size: Size,
    ) -> Self {
        let mut events = events::Dispatcher::default();
        events.enabled = true;
        let mut scheduler = Scheduler::default();
        scheduler.schedule_update(ACTION_MANAGER, i32::MIN, false);
        Runtime {
            version,
            graph: Graph::default(),
            scheduler,
            actions: ActionManager::default(),
            files,
            objects: BTreeMap::new(),
            ext: HashMap::new(),
            next_obj: 1,
            pool: Vec::new(),
            director: director::Director::new(frame_size),
            textures: sprite::Textures::default(),
            frames: BTreeMap::new(),
            frame_aliases: BTreeMap::new(),
            animations: BTreeMap::new(),
            events,
            user_default: user_default::UserDefault::default(),
            fonts: label::Fonts::new(fonts),
            audio: audio::Audio::default(),
            out: Output::default(),
            singletons: BTreeMap::new(),
            images,
            frame_count: 0,
            time: 0.,
            dropped_handlers: Vec::new(),
            warned: BTreeSet::new(),
            publish: Vec::new(),
            auto_remove: Vec::new(),
            maps: HashMap::new(),
            async_textures: Vec::new(),
            script_entries: BTreeMap::new(),
            platform: 0,
            cache_path: String::new(),
            physics: physics::Physics::default(),
            writable: BTreeMap::new(),
            writable_dirs: Default::default(),
            quick: quick::Quick::default(),
            quick2: quick2::Quick2::default(),
            pvr_premultiplied: false,
            script_super: None,
            local_storage: BTreeMap::new(),
            menu_font: ("Marker Felt".to_owned(), 32.),
        }
    }

    /// An empty runtime sharing the services: the placeholder left behind
    /// while a script call holds the real one (see `crate::js`).
    pub fn spare(&self) -> Self {
        Runtime::new(self.version, self.files.spare(), self.images.clone(), None, Size::new(1., 1.))
    }

    /// JSB `init*` on a constructed object: object `this` takes over the
    /// native state of the just-created `fresh` (which ends). A node keeps
    /// its place: the fresh node joins the old one's parent with its z,
    /// tag and name and adopts its children; the old node is freed.
    pub fn rebind_object(&mut self, this: ObjId, fresh: ObjId) -> Result<()> {
        let f = self.objects.remove(&fresh).context("released cocos2d object")?;
        let old = self.object(this)?.obj.clone();
        if let (Obj::Node(o), Obj::Node(n)) = (&old, &f.obj) {
            let (o, n) = (*o, *n);
            if self.graph.contains(o) {
                let node = self.graph.get(o)?;
                let (parent, z, tag, name, running) = (node.parent, node.local_z, node.tag, node.name.clone(), node.running);
                for c in self.graph.children(o)?.to_vec() {
                    let (cz, ct, cn) = {
                        let c = self.graph.get(c)?;
                        (c.local_z, c.tag, c.name.clone())
                    };
                    self.graph.detach(c)?;
                    self.graph.attach(n, c, cz, Some(ct), Some(&cn))?;
                }
                if let Some(p) = parent {
                    self.graph.detach(o)?;
                    self.graph.attach(p, n, z, Some(tag), Some(&name))?;
                }
                self.graph.get_mut(n)?.running = running;
                if let Some(ext) = self.ext.remove(&o) {
                    self.drop_ext(&ext);
                }
                self.events.node_released(o);
                self.graph.free(o)?;
            }
            if let Some(e) = self.ext.get_mut(&n) {
                e.obj = this;
            }
        }
        let o = self.object_mut(this)?;
        o.obj = f.obj;
        o.class = f.class;
        Ok(())
    }

    pub fn note(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        // Tracing prints at once, without the per-frame cap.
        if std::env::var_os("CRYSIRROR_COCOS2D_TRACE").is_some_and(|v| v == "2") {
            eprintln!("cocos2d: {msg}");
            return;
        }
        if self.out.log.len() < 512 {
            self.out.log.push(msg);
        }
    }

    /// Reports a degraded behaviour once.
    pub fn warn_once(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        if self.warned.insert(msg.clone()) {
            self.note(format!("warning: {msg}"));
        }
    }

    // ---- objects -----------------------------------------------------------

    pub fn new_object(&mut self, class: &'static str, obj: Obj) -> ObjId {
        let id = self.next_obj;
        self.next_obj = self.next_obj.checked_add(1).expect("cocos2d object ids exhausted");
        self.objects.insert(id, Object { class, obj, retained: 0 });
        self.pool.push(id);
        id
    }

    /// A singleton object of `class`, created once and never released.
    pub fn singleton(&mut self, class: &'static str) -> ObjId {
        if let Some(id) = self.singletons.get(class) {
            return *id;
        }
        let id = self.new_object(class, Obj::Static);
        self.singletons.insert(class, id);
        id
    }

    pub fn object(&self, id: ObjId) -> Result<&Object> {
        self.objects.get(&id).context("invalid 'cobj': the cocos2d object was released")
    }
    pub fn object_mut(&mut self, id: ObjId) -> Result<&mut Object> {
        self.objects.get_mut(&id).context("invalid 'cobj': the cocos2d object was released")
    }
    pub fn alive(&self, id: ObjId) -> bool {
        self.objects.contains_key(&id)
    }

    /// A node of `class`; its content starts as `content`.
    pub fn new_node(&mut self, class: &'static str, content: Content) -> (ObjId, NodeId) {
        let node = self.graph.create(class);
        let obj = self.new_object(class, Obj::Node(node));
        self.ext.insert(node, NodeExt { obj, content, ..Default::default() });
        (obj, node)
    }

    pub fn node_of(&self, id: ObjId) -> Result<NodeId> {
        match &self.object(id)?.obj {
            Obj::Node(n) => Ok(*n),
            _ => bail!("cocos2d object {} is not a node", self.object(id)?.class),
        }
    }
    pub fn obj_of(&self, node: NodeId) -> ObjId {
        self.ext.get(&node).map_or(0, |e| e.obj)
    }
    pub fn ext(&self, node: NodeId) -> Result<&NodeExt> {
        self.ext.get(&node).context("released cocos2d node")
    }
    pub fn ext_mut(&mut self, node: NodeId) -> Result<&mut NodeExt> {
        self.ext.get_mut(&node).context("released cocos2d node")
    }
    pub fn class_of(&self, id: ObjId) -> &'static str {
        self.objects.get(&id).map_or("", |o| o.class)
    }

    // ---- node lifecycle --------------------------------------------------

    /// The node's script handler, then (quick 2.x `executeNodeEvent`) its
    /// script event listeners in id order, each with the same argument.
    fn event(&mut self, s: &mut dyn Script, node: NodeId, event: &str) -> Result<()> {
        let obj = self.obj_of(node);
        if self.ext.get(&node).is_some_and(|e| e.handler.is_some()) {
            s.node_event(self, obj, event)?;
        }
        if let Some(num) = node_event::number(event) {
            self.script_listeners(s, node, num, Arg::Str(event.to_owned()))?;
        }
        Ok(())
    }

    pub fn script_listeners(&mut self, s: &mut dyn Script, node: NodeId, event: i64, arg: Arg) -> Result<()> {
        let handlers: Vec<u64> = match self.ext.get(&node).and_then(|e| e.script_listeners.get(&event)) {
            Some(m) => m.values().copied().collect(),
            None => return Ok(()),
        };
        for h in handlers {
            s.call(self, h, vec![arg.clone()])?;
        }
        Ok(())
    }

    /// Whether a script override handled the lifecycle `method` (see
    /// `Script::lifecycle`); a `_super` call from that override does not.
    fn overridden(&mut self, s: &mut dyn Script, node: NodeId, method: &'static str) -> Result<bool> {
        if self.script_super == Some((node, method)) {
            self.script_super = None;
            return Ok(false);
        }
        let obj = self.obj_of(node);
        s.lifecycle(self, obj, method)
    }

    fn children(&self, node: NodeId) -> Vec<NodeId> {
        self.graph.children(node).map(<[_]>::to_vec).unwrap_or_default()
    }

    /// `Node::onEnter`: children first, then `resume`, then the script event.
    pub fn on_enter(&mut self, s: &mut dyn Script, node: NodeId) -> Result<()> {
        if !self.graph.contains(node) {
            return Ok(());
        }
        if self.overridden(s, node, "onEnter")? {
            return self.resume_node(node);
        }
        self.ext_mut(node)?.transition_finished = false;
        if let Some(t) = self.transition_of(node) {
            return transition::on_enter(self, s, node, t);
        }
        for c in self.children(node) {
            self.on_enter(s, c)?;
        }
        self.resume_node(node)?;
        self.graph.get_mut(node)?.running = true;
        if self.ext(node)?.quick2_touch && self.ext(node)?.touch_enabled {
            self.quick2_register(node)?;
        }
        self.event(s, node, "enter")
    }

    pub fn on_enter_transition_finish(&mut self, s: &mut dyn Script, node: NodeId) -> Result<()> {
        if !self.graph.contains(node) || self.overridden(s, node, "onEnterTransitionDidFinish")? {
            return Ok(());
        }
        self.ext_mut(node)?.transition_finished = true;
        for c in self.children(node) {
            self.on_enter_transition_finish(s, c)?;
        }
        self.event(s, node, "enterTransitionFinish")
    }

    pub fn on_exit_transition_start(&mut self, s: &mut dyn Script, node: NodeId) -> Result<()> {
        if !self.graph.contains(node) || self.overridden(s, node, "onExitTransitionDidStart")? {
            return Ok(());
        }
        for c in self.children(node) {
            self.on_exit_transition_start(s, c)?;
        }
        self.event(s, node, "exitTransitionStart")
    }

    /// `Node::onExit`: `pause`, the children, then the script event.
    pub fn on_exit(&mut self, s: &mut dyn Script, node: NodeId) -> Result<()> {
        if !self.graph.contains(node) {
            return Ok(());
        }
        if self.overridden(s, node, "onExit")? {
            return self.pause_node(node);
        }
        if let Some(t) = self.transition_of(node) {
            return transition::on_exit(self, s, node, t);
        }
        self.pause_node(node)?;
        self.graph.get_mut(node)?.running = false;
        if self.ext(node)?.quick2_touch && self.ext(node)?.touch_enabled {
            self.quick2_unregister(node);
        }
        for c in self.children(node) {
            self.on_exit(s, c)?;
        }
        self.event(s, node, "exit")
    }

    /// `Node::cleanup`: stop actions and timers, the script event, then
    /// the children.
    pub fn cleanup(&mut self, s: &mut dyn Script, node: NodeId) -> Result<()> {
        if !self.graph.contains(node) || self.overridden(s, node, "cleanup")? {
            return Ok(());
        }
        let effects = self.actions.remove_all(&mut self.graph, node)?;
        self.apply_effects(s, effects)?;
        let target = u64::from(self.obj_of(node));
        self.scheduler.unschedule_all_for(target);
        self.scheduler.unschedule_update(target);
        if let Some(t) = self.transition_of(node) {
            transition::cleanup(self, s, node, t)?;
        }
        self.event(s, node, "cleanup")?;
        for c in self.children(node) {
            self.cleanup(s, c)?;
        }
        Ok(())
    }

    fn transition_of(&self, node: NodeId) -> Option<(NodeId, NodeId)> {
        match &self.ext.get(&node)?.content {
            Content::Transition(t) => Some((t.in_scene, t.out_scene)),
            _ => None,
        }
    }

    pub fn resume_node(&mut self, node: NodeId) -> Result<()> {
        let target = u64::from(self.obj_of(node));
        self.scheduler.pause_target(target, false);
        self.actions.pause(node, false);
        self.events.resume_node(node, true);
        Ok(())
    }
    pub fn pause_node(&mut self, node: NodeId) -> Result<()> {
        let target = u64::from(self.obj_of(node));
        self.scheduler.pause_target(target, true);
        self.actions.pause(node, true);
        self.events.resume_node(node, false);
        Ok(())
    }

    /// `addChild`: enters the child when the parent runs.
    pub fn add_child(&mut self, s: &mut dyn Script, parent: NodeId, child: NodeId, z: Option<i32>, tag: Option<i32>, name: Option<&str>) -> Result<()> {
        let z = z.unwrap_or(self.graph.get(child)?.local_z);
        self.graph.attach(parent, child, z, tag, name)?;
        if self.graph.get(parent)?.running {
            self.on_enter(s, child)?;
            if self.ext(parent)?.transition_finished {
                self.on_enter_transition_finish(s, child)?;
            }
        }
        Ok(())
    }

    /// `removeChild(child, cleanup)`.
    pub fn remove_child(&mut self, s: &mut dyn Script, child: NodeId, cleanup: bool) -> Result<()> {
        if self.graph.get(child)?.parent.is_none() {
            return Ok(());
        }
        if self.graph.get(child)?.running {
            self.on_exit_transition_start(s, child)?;
            self.on_exit(s, child)?;
        }
        if cleanup {
            self.cleanup(s, child)?;
        }
        if self.graph.contains(child) {
            self.graph.detach(child)?;
        }
        Ok(())
    }

    pub fn remove_all_children(&mut self, s: &mut dyn Script, parent: NodeId, cleanup: bool) -> Result<()> {
        for c in self.children(parent) {
            self.remove_child(s, c, cleanup)?;
        }
        Ok(())
    }

    // ---- actions ------------------------------------------------------------

    pub fn run_action(&mut self, s: &mut dyn Script, node: NodeId, action: ObjId) -> Result<()> {
        let mut a = match &self.object(action)?.obj {
            Obj::Action(a) => (**a).clone(),
            _ => bail!("runAction of a non-action {}", self.class_of(action)),
        };
        a.id = action;
        let paused = !self.graph.get(node)?.running;
        let effects = self.actions.add(&mut self.graph, a, node, paused)?;
        self.apply_effects(s, effects)
    }

    pub fn apply_effects(&mut self, s: &mut dyn Script, effects: Vec<Effect>) -> Result<()> {
        for e in effects {
            match e {
                Effect::Call { handler, target } => {
                    if self.graph.contains(target) {
                        let obj = self.obj_of(target);
                        s.call(self, handler, vec![Arg::Obj(obj)])?;
                    }
                }
                Effect::Remove { target, cleanup } => {
                    if self.graph.contains(target) {
                        self.remove_child(s, target, cleanup)?;
                    }
                }
                Effect::Flip { target, x, y } => {
                    if let Ok(Content::Sprite(sp)) = self.ext_mut(target).map(|e| &mut e.content) {
                        if let Some(x) = x {
                            sp.flip_x = x;
                        }
                        if let Some(y) = y {
                            sp.flip_y = y;
                        }
                    }
                }
                Effect::Frame { target, frame } => {
                    if !self.graph.contains(target) {
                        continue;
                    }
                    let frame = frame.or(self.graph.get(target)?.frame);
                    if let Some(f) = frame {
                        sprite::set_frame(self, target, f)?;
                    }
                }
            }
        }
        Ok(())
    }

    // ---- frame -----------------------------------------------------------

    /// One `Director::drawScene` step after input dispatch.
    pub fn step_frame(&mut self, s: &mut dyn Script, dt: f32) -> Result<()> {
        self.frame_count += 1;
        self.time += f64::from(dt);
        if !self.director.paused {
            self.scheduler.begin_frame(dt);
            while let Some(fire) = self.scheduler.next_fire() {
                self.fire(s, fire)?;
            }
            for (h, tex) in std::mem::take(&mut self.async_textures) {
                s.call(self, h, vec![Arg::Obj(tex)])?;
                self.dropped_handlers.push(h);
            }
            self.step_physics(s, dt)?;
            transition::update(self, s, dt)?;
            particle::update_all(self, dt)?;
            for n in std::mem::take(&mut self.auto_remove) {
                if self.graph.contains(n) {
                    self.remove_child(s, n, true)?;
                }
            }
        }
        if self.director.next.is_some() {
            director::set_next_scene(self, s)?;
        }
        Ok(())
    }

    fn fire(&mut self, s: &mut dyn Script, fire: crate::scheduler::Fire) -> Result<()> {
        use crate::scheduler::Fire;
        match fire {
            Fire::Update { target: ACTION_MANAGER, dt } => {
                let effects = self.actions.update(&mut self.graph, dt)?;
                self.apply_effects(s, effects)?;
            }
            Fire::Update { target, dt } => {
                let obj = target as ObjId;
                if let Ok(node) = self.node_of(obj) {
                    if let Some(h) = self.ext(node)?.update {
                        s.call(self, h, vec![Arg::Num(f64::from(dt))])?;
                    }
                    if self.graph.contains(node) {
                        self.script_listeners(s, node, node_event::ENTER_FRAME, Arg::Num(f64::from(dt)))?;
                    }
                }
            }
            Fire::Timer { target, key, dt } => {
                if let Some(h) = key.strip_prefix("script:").and_then(|k| k.parse().ok()) {
                    let _ = target;
                    s.call(self, h, vec![Arg::Num(f64::from(dt))])?;
                } else if key == "transition:finish" {
                    transition::set_new_scene(self, s, target as ObjId)?;
                }
            }
            Fire::Script { entry, handler, dt } => {
                let _ = entry;
                s.call(self, handler, vec![Arg::Num(f64::from(dt))])?;
            }
        }
        Ok(())
    }

    // ---- autorelease ---------------------------------------------------------

    /// `PoolManager::clear` at the end of a frame: releases every object
    /// nothing holds any more.
    pub fn release_pool(&mut self, s: &mut dyn Script) -> Result<usize> {
        self.pool.clear();
        let mut marked: BTreeSet<ObjId> = BTreeSet::new();
        let mut nodes: Vec<NodeId> = Vec::new();
        for n in self.director.roots() {
            nodes.push(n);
        }
        for (id, o) in &self.objects {
            if o.retained > 0 || matches!(o.obj, Obj::Static) {
                marked.insert(*id);
                if let Obj::Node(n) = o.obj {
                    nodes.push(n);
                }
            }
        }
        marked.extend(self.frames.values().copied());
        marked.extend(self.animations.values().copied());
        marked.extend(self.textures.objects());
        marked.extend(self.actions.running_ids());
        marked.extend(self.events.objects());
        marked.extend(self.physics.objects());
        for t in self.actions.targets() {
            nodes.push(t);
        }
        let mut seen = BTreeSet::new();
        while let Some(n) = nodes.pop() {
            if !self.graph.contains(n) || !seen.insert(n) {
                continue;
            }
            let Some(ext) = self.ext.get(&n) else { continue };
            marked.insert(ext.obj);
            if let Some(f) = self.graph.get(n)?.frame {
                marked.insert(f);
            }
            ext.content.references(&mut nodes, &mut marked);
            nodes.extend(self.graph.children(n)?.iter().copied());
        }
        // Objects referenced by marked objects (animation frames, ...).
        let mut extra = Vec::new();
        for id in &marked {
            if let Some(o) = self.objects.get(id) {
                match &o.obj {
                    Obj::Animation(a) => extra.extend(a.frames.iter().map(|f| f.0)),
                    Obj::Frame(f) => extra.extend(f.texture_obj),
                    Obj::Action(a) => action_objects(a, &mut extra),
                    _ => {}
                }
            }
        }
        marked.extend(extra);
        let dead: Vec<ObjId> = self.objects.keys().filter(|id| !marked.contains(id)).copied().collect();
        for id in &dead {
            let o = self.objects.remove(id).expect("listed object");
            if let Obj::Node(n) = o.obj
                && self.graph.contains(n)
            {
                let effects = self.actions.remove_all(&mut self.graph, n)?;
                let _ = effects;
                self.scheduler.unschedule_all_for(u64::from(*id));
                self.scheduler.unschedule_update(u64::from(*id));
                if let Some(ext) = self.ext.remove(&n) {
                    self.drop_ext(&ext);
                }
                self.events.node_released(n);
                self.physics.node_released(n);
                self.quick.nodes.remove(&n);
                self.quick2_node_released(n);
                self.graph.free(n)?;
            }
            if let Obj::Listener(l) = o.obj {
                self.events.remove(l);
            }
            self.physics.released(*id);
            s.released(*id);
        }
        for h in std::mem::take(&mut self.dropped_handlers) {
            s.release_handler(h);
        }
        Ok(dead.len())
    }

    fn drop_ext(&mut self, ext: &NodeExt) {
        self.dropped_handlers.extend(ext.handler);
        self.dropped_handlers.extend(ext.update);
        self.dropped_handlers.extend(ext.touch_script.map(|t| t.0));
        self.dropped_handlers.extend(ext.script_listeners.values().flat_map(|m| m.values().copied()));
        if let Content::MenuItem(item) = &ext.content {
            self.dropped_handlers.extend(item.handler);
        }
    }
}

fn action_objects(a: &Action, out: &mut Vec<ObjId>) {
    use crate::action::Kind;
    match &a.kind {
        Kind::Animate { frames, .. } => out.extend(frames.iter().map(|f| f.0)),
        Kind::Sequence { actions, .. } | Kind::Spawn { actions } => {
            action_objects(&actions[0], out);
            action_objects(&actions[1], out);
        }
        Kind::Repeat { inner, .. } | Kind::RepeatForever { inner } | Kind::Speed { inner, .. } | Kind::Ease { inner, .. }
        | Kind::ReverseTime { inner } | Kind::Targeted { inner, .. } => action_objects(inner, out),
        _ => {}
    }
}

impl Content {
    /// Nodes and objects this content keeps alive.
    fn references(&self, nodes: &mut Vec<NodeId>, objs: &mut BTreeSet<ObjId>) {
        match self {
            Content::Sprite(s) => objs.extend(s.texture_obj),
            Content::MenuItem(item) => {
                nodes.extend(item.images.iter().flatten().copied());
                nodes.extend(item.sub_items.iter().copied());
                nodes.extend(item.label);
            }
            Content::Transition(t) => {
                nodes.push(t.in_scene);
                nodes.push(t.out_scene);
            }
            Content::Clip { stencil, .. } => nodes.extend(*stencil),
            Content::Progress(p) => nodes.extend(p.sprite),
            _ => {}
        }
    }
}

/// `Color3B` from 0-255 components.
pub fn c3(r: f64, g: f64, b: f64) -> Color3B {
    Color3B { r: r.clamp(0., 255.) as u8, g: g.clamp(0., 255.) as u8, b: b.clamp(0., 255.) as u8 }
}

pub fn rect_contains(size: Size, p: Vec2) -> bool {
    Rect::new(0., 0., size.width, size.height).contains_point(p)
}
