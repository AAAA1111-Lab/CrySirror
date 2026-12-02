// SPDX-License-Identifier: MPL-2.0
//! Layers and the tags that place pictures (`kag.layer.js`, `[image]`,
//! `[bg]`, `[trans]`, `[layopt]`, `[position]`, `[free*]`, `[wait]`, …).
//!
//! `init_game` builds the tree: `root_layer_game` holds the base layer
//! and the character layers `0`…`numCharacterLayers-1` (z-index 10+i),
//! `root_layer_system` the message layers (each a `message_outer` frame
//! at z-index 100 and a `message_inner` text box), the click layer
//! (z-index 9999), the menu layer and the free layer; the menu button and
//! `fix` buttons sit on the base element itself. Every layer has a fore
//! and a back page; `[backlay]` copies fore to back, `[trans]` animates
//! the back page in over the fore page and then copies it to the fore
//! (`forelay`).
use crate::anim::{Done, Prop};
use crate::dom::{Id, Kind, Position, parse_color, parse_int};
use crate::files::{Files, is_http};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub struct Stage {
    pub game_root: Id,
    pub system_root: Id,
    /// Layer name → fore/back element, in `map_layer_fore` order.
    pub names: Vec<String>,
    pub fore: BTreeMap<String, Id>,
    pub back: BTreeMap<String, Id>,
    /// `l_visible` attribute per element.
    pub event: Id,
    pub menu: Id,
    pub free: Id,
    pub menu_button: Id,
    pub ready: bool,
}

/// `$.convertOpacity`: 0–255 to 0–1.
pub fn opacity(s: &str) -> f32 {
    (crate::dom::parse_float(s).unwrap_or(255.) as f32 / 255.).clamp(0., 1.)
}

impl Vm {
    fn layer_div(&mut self, classes: &str) -> Id {
        let d = self.dom.create(Kind::Div);
        self.dom.add_class(d, classes);
        let [w, h] = self.size;
        let s = self.dom.style(d);
        s.position = Some(Position::Absolute);
        s.width = Some(w);
        s.height = Some(h);
        d
    }

    /// `layer.addLayer`.
    fn add_layer(&mut self, name: &str) {
        let fore = self.layer_div(&format!("layer {name}_fore layer_fore"));
        let back = self.layer_div(&format!("layer {name}_back layer_back"));
        self.dom.style(back).display = false;
        let parent = if name.contains("message") {
            self.stage.system_root
        } else {
            self.dom.add_class(fore, "layer_camera");
            self.dom.add_class(back, "layer_camera");
            self.stage.game_root
        };
        for l in [fore, back] {
            self.dom.node_mut(l).attrs.insert("l_visible".into(), "true".into());
            self.dom.append(parent, l);
        }
        self.stage.names.push(name.to_string());
        self.stage.fore.insert(name.to_string(), fore);
        self.stage.back.insert(name.to_string(), back);
    }

    /// The layers of `init_game` and `layer.init`.
    pub fn init_stage(&mut self) -> Result<()> {
        let root = self.dom.root;
        let [w, h] = self.size;
        {
            let s = self.dom.style(root);
            s.width = Some(w);
            s.height = Some(h);
            s.left = Some(0.);
            s.top = Some(0.);
            s.bg_color = Some([0, 0, 0, 255]);
        }
        let game = self.dom.create(Kind::Div);
        self.dom.add_class(game, "root_layer_game");
        let system = self.dom.create(Kind::Div);
        self.dom.add_class(system, "root_layer_system");
        self.dom.append(root, game);
        self.dom.append(root, system);
        self.stage.game_root = game;
        self.stage.system_root = system;
        let event = self.layer_div("layer layer_event_click");
        {
            let s = self.dom.style(event);
            s.z_index = Some(9999);
            s.display = false;
        }
        self.dom.append(system, event);
        self.stage.event = event;
        let menu = self.layer_div("layer layer_menu");
        {
            let s = self.dom.style(menu);
            s.z_index = Some(1_000_000_000);
            s.display = false;
        }
        self.dom.append(system, menu);
        self.stage.menu = menu;
        let free = self.layer_div("layer layer_free");
        {
            let s = self.dom.style(free);
            s.z_index = Some(9998);
            s.display = false;
        }
        self.dom.append(system, free);
        self.stage.free = free;

        // The menu button (configVisible) on the base element.
        let file = if self.profile.at_least(4, 0) { "button_menu.png" } else { "button_menu.png" };
        let mb = self.dom.create(Kind::Div);
        self.dom.add_class(mb, "button_menu");
        let img = self.dom.create(Kind::Img(format!("tyrano/images/system/{file}")));
        self.dom.append(mb, img);
        let (cl, ct) = (self.cfg("configLeft"), self.cfg("configTop"));
        {
            let s = self.dom.style(mb);
            s.z_index = Some(100_000_000);
            if cl != "-1" && ct != "-1" && !cl.is_empty() && !ct.is_empty() {
                s.left = parse_int(&cl).map(|v| v as f32);
                s.top = parse_int(&ct).map(|v| v as f32);
            } else {
                s.left = Some(w - 70.);
                s.top = Some(h - 70.);
            }
        }
        self.dom.node_mut(mb).action = Some(crate::dom::Action::System("menu".into()));
        if self.cfg("configVisible") == "false" {
            self.dom.style(mb).display = false;
            self.stat.visible_menu_button = false;
        } else {
            self.stat.visible_menu_button = true;
        }
        self.dom.append(root, mb);
        self.stage.menu_button = mb;

        self.add_layer("base");
        self.add_layer("message0");
        let frame_color = self.cfg("frameColor");
        let frame_opacity = self.cfg("frameOpacity");
        let ev = |vm: &mut Vm, k: &str| -> f32 {
            let src = vm.cfg(k);
            crate::dom::parse_float(&vm.js.emb_string(&src)).unwrap_or(0.) as f32
        };
        let (ml, mt, mw, mh) = (ev(self, "ml"), ev(self, "mt"), ev(self, "mw"), ev(self, "mh"));
        let outer = self.dom.create(Kind::Div);
        self.dom.add_class(outer, "message_outer");
        {
            let s = self.dom.style(outer);
            s.bg_color = parse_color(&frame_color);
            s.opacity = opacity(&frame_opacity);
            s.left = Some(ml);
            s.top = Some(mt);
            s.width = Some(mw);
            s.height = Some(mh);
            s.z_index = Some(100);
            s.position = Some(Position::Absolute);
        }
        let inner = self.dom.create(Kind::Div);
        self.dom.add_class(inner, "message_inner");
        self.dom.style(inner).z_index = Some(1001);
        self.dom.style(inner).position = Some(Position::Absolute);
        let m0 = self.stage.fore["message0"];
        self.dom.append(m0, outer);
        self.dom.append(m0, inner);
        let n_msg = crate::vm::num(&self.config, "numMessageLayers", 2.) as usize;
        for i in 1..n_msg {
            let name = format!("message{i}");
            self.add_layer(&name);
            let f = self.stage.fore[&name];
            self.dom.node_mut(f).attrs.insert("l_visible".into(), "false".into());
            self.dom.style(f).display = false;
            let o = self.dom.clone_tree(outer);
            let n = self.dom.clone_tree(inner);
            self.dom.append(f, o);
            self.dom.append(f, n);
        }
        self.ref_message_layer(None);
        let n_chara = crate::vm::num(&self.config, "numCharacterLayers", 3.) as usize;
        for i in 0..n_chara {
            let name = i.to_string();
            self.add_layer(&name);
            for l in [self.stage.fore[&name], self.stage.back[&name]] {
                let s = self.dom.style(l);
                s.display = false;
                s.z_index = Some(10 + i as i64);
            }
        }
        self.stage.ready = true;
        Ok(())
    }

    /// `layer.refMessageLayer`: the inner box at the outer's +10 offset.
    pub fn ref_message_layer(&mut self, target: Option<&str>) {
        let names: Vec<String> = self.stage.names.iter().filter(|n| n.starts_with("message") && target.is_none_or(|t| t == n.as_str())).cloned().collect();
        for n in names {
            let l = self.stage.fore[&n];
            let (Some(o), Some(i)) = (self.dom.find_first(l, "message_outer"), self.dom.find_first(l, "message_inner")) else { continue };
            let os = self.dom.node(o).style.clone();
            let s = self.dom.style(i);
            s.left = Some(os.left.unwrap_or(0.).trunc() + 10.);
            s.top = Some(os.top.unwrap_or(0.).trunc() + 10.);
            s.width = Some(os.width.unwrap_or(0.).trunc() - 10.);
            s.height = Some(os.height.unwrap_or(0.).trunc() - 10.);
        }
    }

    /// `layer.getLayer(name, page)`; "fix" is the base element.
    pub fn layer(&self, name: &str, page: &str) -> Option<Id> {
        if name == "fix" {
            return Some(self.dom.root);
        }
        if page == "back" { self.stage.back.get(name).copied() } else { self.stage.fore.get(name).copied() }
    }

    /// `getMessageInnerLayer` of the current (or given) message layer.
    pub fn message_inner(&self, layer: Option<&str>) -> Option<Id> {
        let name = layer.unwrap_or(&self.stat.current_layer);
        let l = self.layer(name, &self.stat.current_page)?;
        self.dom.find_first(l, "message_inner")
    }

    pub fn message_outer(&self, layer: Option<&str>) -> Option<Id> {
        let name = layer.unwrap_or(&self.stat.current_layer);
        let l = self.layer(name, &self.stat.current_page)?;
        self.dom.find_first(l, "message_outer")
    }

    pub fn stage_show_event_layer(&mut self) {
        if self.stage.ready {
            let e = self.stage.event;
            self.dom.style(e).display = true;
        }
    }

    pub fn stage_hide_event_layer(&mut self) {
        if self.stage.ready {
            let e = self.stage.event;
            self.dom.style(e).display = false;
        }
    }

    pub fn event_layer_shown(&self) -> bool {
        self.stage.ready && self.dom.node(self.stage.event).style.display
    }

    /// `hideMessageLayers`.
    pub fn hide_message_layers(&mut self) {
        if self.stat.display_link {
            return;
        }
        self.stat.is_hide_message = true;
        for n in self.stage.names.clone().iter().filter(|n| n.starts_with("message")) {
            let l = self.stage.fore[n];
            self.dom.style(l).display = false;
        }
        for f in self.dom.select("fixlayer") {
            self.dom.style(f).display = false;
        }
    }

    /// `showMessageLayers`.
    pub fn show_message_layers(&mut self) {
        self.stat.is_hide_message = false;
        for n in self.stage.names.clone().iter().filter(|n| n.starts_with("message")) {
            let l = self.stage.fore[n];
            if self.dom.node(l).attrs.get("l_visible").is_some_and(|v| v == "true") {
                self.dom.style(l).display = true;
            }
        }
        for f in self.dom.select("fixlayer") {
            self.dom.style(f).display = true;
        }
    }

    fn show_layer(&mut self, l: Id) {
        self.dom.style(l).display = true;
        self.dom.node_mut(l).attrs.insert("l_visible".into(), "true".into());
    }

    fn hide_layer(&mut self, l: Id) {
        self.dom.style(l).display = false;
        self.dom.node_mut(l).attrs.insert("l_visible".into(), "false".into());
    }

    fn class_without(&self, id: Id, drop: &[String]) -> Vec<String> {
        self.dom.node(id).classes.iter().filter(|c| !drop.contains(c)).cloned().collect()
    }

    /// `layer.backlay`: fore copied to back.
    pub fn backlay(&mut self, layer: &str) {
        for key in self.stage.names.clone() {
            if !layer.is_empty() && layer != key {
                continue;
            }
            let fore = self.stage.fore[&key];
            let back = self.stage.back[&key];
            let fore_classes = self.dom.node(fore).classes.clone();
            let back_classes = self.dom.node(back).classes.clone();
            let copy = self.dom.clone_tree(fore);
            let mut cls = self.class_without(copy, &fore_classes);
            cls.extend(back_classes);
            self.dom.node_mut(copy).classes = cls;
            let parent = self.dom.node(back).parent;
            self.dom.remove(back);
            self.dom.style(copy).display = false;
            if let Some(p) = parent {
                self.dom.append(p, copy);
            }
            self.stage.back.insert(key, copy);
        }
    }

    /// `layer.forelay`: back copied to fore (after a transition).
    pub fn forelay(&mut self, layer: &str) {
        for key in self.stage.names.clone() {
            if !layer.is_empty() && layer != key {
                continue;
            }
            let fore = self.stage.fore[&key];
            let back = self.stage.back[&key];
            if !self.dom.alive(fore) || !self.dom.alive(back) {
                continue;
            }
            let fore_classes = self.dom.node(fore).classes.clone();
            let back_classes = self.dom.node(back).classes.clone();
            let copy = self.dom.clone_tree(back);
            let mut cls = self.class_without(copy, &back_classes);
            cls.extend(fore_classes);
            self.dom.node_mut(copy).classes = cls;
            // The copy goes before the back page, where the fore page was.
            let parent = self.dom.node(back).parent.expect("layer parent");
            self.dom.remove(fore);
            let pos = self.dom.node(parent).children.iter().position(|c| *c == back).unwrap_or(0);
            self.dom.node_mut(copy).parent = Some(parent);
            self.dom.node_mut(parent).children.insert(pos, copy);
            self.dom.style(back).display = false;
            self.dom.remove_class(copy, "animated");
            self.anim.css.retain(|a| a.node != copy);
            if key.contains("message") {
                self.dom.style(copy).opacity = 1.;
            }
            self.stage.fore.insert(key, copy);
        }
    }

    /// `ftag.completeTrans`.
    pub fn complete_trans(&mut self) {
        self.stat.is_trans = false;
        if self.stat.is_stop {
            self.stat.is_stop = false;
            self.next();
        }
    }

    /// `$.trans(method, el, time, mode, cb)` over the game's animate.css.
    pub fn css_trans(&mut self, method: &str, el: Id, time: u64, show: bool, done: Vec<Done>) {
        // Before 2017-03 (4.50 and older) `$.trans` is a jQuery fade:
        // showing always fades the opacity in (linear); hiding fades out
        // for crossfade and runs a jQuery UI effect otherwise.
        if self.profile.date.as_str() < "2017-03-17" {
            let mut d = done;
            if !show {
                d.insert(0, Done::Remove(el));
                if method != "crossfade" {
                    self.note(format!("jQuery UI hide effect {method} runs as a fade"));
                }
            }
            self.dom.style(el).display = true;
            let target = if show { 1. } else { 0. };
            if show {
                self.dom.style(el).opacity = 0.;
            }
            if time == 0 {
                self.dom.style(el).opacity = target;
                for x in d {
                    self.done(x);
                }
            } else {
                self.animate(el, vec![(Prop::Opacity, target)], time, crate::anim::Easing::Linear, d);
            }
            return;
        }
        let mut m = match method {
            "crossfade" | "corssfade" | "fold" | "puff" | "shake" => "fadeIn".to_string(),
            "explode" | "scale" | "size" => "zoomIn".to_string(),
            "slide" | "drop" => "slideInLeft".to_string(),
            "blind" | "bounce" => "bounceIn".to_string(),
            "clip" => "flipInX".to_string(),
            m => m.to_string(),
        };
        self.dom.style(el).display = true;
        if !show {
            m = m.replace("In", "Out");
        }
        self.dom.add_class(el, &format!("animated {m}"));
        let mut d = done;
        if show {
            d.insert(0, Done::Unclass(el, format!("animated {m}")));
        } else {
            d.insert(0, Done::Remove(el));
        }
        if !self.css_animate(el, &m, time, d.clone()) {
            // No such keyframes: the end state at once.
            for x in d {
                self.done(x);
            }
        }
    }

    /// `kag.cutTimeWithSkip`.
    pub fn cut_time(&self, t: u64) -> u64 {
        if self.stat.is_skip { 0 } else { t }
    }

    pub fn image_path(folder: &str, storage: &str) -> String {
        if is_http(storage) { storage.to_string() } else { Files::data_path(folder, storage) }
    }

    /// Intrinsic size of an element's picture (img or background image).
    pub fn natural_size(&self, id: Id) -> [f32; 2] {
        let Some(n) = self.dom.get(id) else { return [0., 0.] };
        let src = match &n.kind {
            Kind::Img(s) => Some(s.clone()),
            _ => n.style.bg_image.clone(),
        };
        src.and_then(|s| self.images.size(&s)).unwrap_or([0., 0.])
    }

    /// `$.setName`: the `name` parameter's comma-separated classes.
    pub fn set_name(&mut self, id: Id, name: &str) {
        for n in name.split(',') {
            let n = n.trim();
            if !n.is_empty() {
                self.dom.add_class(id, n);
            }
        }
    }

    pub fn exec_stage(&mut self, name: &str, pm: Pm) -> Result<()> {
        match name {
            "layopt" => self.tag_layopt(pm),
            "position" => self.tag_position(pm),
            "image" => self.tag_image(pm),
            "freeimage" | "freelayer" => self.tag_freeimage(pm),
            "free" => self.tag_free(pm),
            "backlay" => {
                self.backlay(g(&pm, "layer"));
                self.next();
            }
            "wt" => {
                if !self.stat.is_trans {
                    self.stat.is_stop = false;
                    self.next();
                } else {
                    self.stat.is_stop = true;
                }
            }
            "trans" => self.tag_trans(pm),
            "bg" => self.tag_bg(pm),
            "wait" => {
                self.stat.is_stop = true;
                self.stat.is_strong_stop = true;
                self.text.is_wait = true;
                let t = crate::dom::parse_float(g(&pm, "time")).unwrap_or(0.).max(0.) as u64;
                self.timer(t, "wait", vec![Done::WaitEnd]);
            }
            "wait_cancel" => {
                if self.text.is_wait {
                    self.anim.timers.retain(|t| t.tag != "wait");
                    self.text.is_wait = false;
                    self.stat.is_strong_stop = false;
                    self.stat.is_stop = false;
                }
                self.next();
            }
            "locate" => {
                if !g(&pm, "x").is_empty() {
                    self.stat.locate.0 = crate::dom::parse_float(g(&pm, "x")).unwrap_or(0.) as f32;
                }
                if !g(&pm, "y").is_empty() {
                    self.stat.locate.1 = crate::dom::parse_float(g(&pm, "y")).unwrap_or(0.) as f32;
                }
                self.next();
            }
            "clearfix" => {
                let sel = if g(&pm, "name").is_empty() { None } else { Some(g(&pm, "name").to_string()) };
                for f in self.dom.select("fixlayer") {
                    if sel.as_ref().is_none_or(|n| self.dom.node(f).has_class(n)) {
                        self.dom.remove(f);
                    }
                }
                self.next();
            }
            "hidemenubutton" => {
                let mb = self.stage.menu_button;
                self.dom.style(mb).display = false;
                self.stat.visible_menu_button = false;
                self.next();
            }
            "showmenubutton" => {
                let mb = self.stage.menu_button;
                self.dom.style(mb).display = true;
                self.stat.visible_menu_button = true;
                self.next();
            }
            "quake" | "quake2" => self.tag_quake(pm),
            "wq" => {
                if self.text.is_quake {
                    self.text.wait_quake = true;
                    self.stat.is_stop = true;
                } else {
                    self.next();
                }
            }
            "hidemessage" => {
                self.hide_message_layers();
                self.stat.is_hide_message = true;
                self.stage_show_event_layer();
                self.text.hidemessage_wait = true;
            }
            _ => self.exec_text(name, pm)?,
        }
        Ok(())
    }

    fn tag_layopt(&mut self, mut pm: Pm) {
        if g(&pm, "layer") == "message" {
            pm.insert("layer".into(), self.stat.current_layer.clone());
            pm.insert("page".into(), self.stat.current_page.clone());
        }
        let layer = g(&pm, "layer").to_string();
        let page = g(&pm, "page").to_string();
        let targets: Vec<Id> = if layer == "fix" || layer == "fixlayer" { self.dom.select("fixlayer") } else { self.layer(&layer, &page).into_iter().collect() };
        if targets.is_empty() {
            self.error(format!("[layopt] layer {layer} does not exist"));
        }
        for l in targets {
            match g(&pm, "visible") {
                "true" => {
                    if page == "fore" {
                        self.dom.style(l).display = true;
                    }
                    self.dom.node_mut(l).attrs.insert("l_visible".into(), "true".into());
                }
                "false" => {
                    self.dom.style(l).display = false;
                    self.dom.node_mut(l).attrs.insert("l_visible".into(), "false".into());
                }
                _ => {}
            }
            if let Some(v) = parse_int(g(&pm, "left")) {
                self.dom.style(l).left = Some(v as f32);
            }
            if let Some(v) = parse_int(g(&pm, "top")) {
                self.dom.style(l).top = Some(v as f32);
            }
            if !g(&pm, "opacity").is_empty() {
                self.dom.style(l).opacity = opacity(g(&pm, "opacity"));
            }
        }
        self.next();
    }

    fn tag_position(&mut self, mut pm: Pm) {
        let layer = g(&pm, "layer").to_string();
        let Some(l) = self.layer(&layer, g(&pm, "page")) else {
            self.error(format!("[position] layer {layer} does not exist"));
            self.next();
            return;
        };
        let (Some(outer), Some(inner)) = (self.dom.find_first(l, "message_outer"), self.dom.find_first(l, "message_inner")) else {
            self.error(format!("[position] {layer} is not a message layer"));
            self.next();
            return;
        };
        match g(&pm, "visible") {
            "true" => self.show_layer(l),
            "false" => self.hide_layer(l),
            _ => {}
        }
        let px = |s: &str| crate::dom::parse_float(s).map(|v| v as f32);
        {
            let frame_color = self.cfg("frameColor");
            let st = self.dom.style(outer);
            if let Some(v) = px(g(&pm, "left")) {
                st.left = Some(v);
            }
            if let Some(v) = px(g(&pm, "top")) {
                st.top = Some(v);
            }
            if let Some(v) = px(g(&pm, "width")) {
                st.width = Some(v);
            }
            if let Some(v) = px(g(&pm, "height")) {
                st.height = Some(v);
            }
            if let Some(v) = parse_int(g(&pm, "radius")) {
                st.border_radius = v as f32;
            }
            if let Some(v) = parse_int(g(&pm, "border_size")) {
                let c = st.border.map_or([0, 0, 0, 255], |b| b.1);
                st.border = Some((v as f32, c));
            }
            if let Some(c) = parse_color(g(&pm, "border_color")) {
                let w = st.border.map_or(0., |b| b.0);
                st.border = Some((w, c));
            }
            if !g(&pm, "opacity").is_empty() {
                st.opacity = opacity(g(&pm, "opacity"));
            }
            if !g(&pm, "color").is_empty() {
                st.bg_color = parse_color(g(&pm, "color"));
                st.bg_image = None;
            }
            if !g(&pm, "gradient").is_empty() {
                st.extra.insert("background-image".into(), g(&pm, "gradient").to_string());
            }
            match g(&pm, "frame") {
                "" => {}
                "none" => {
                    st.bg_image = None;
                    st.bg_color = parse_color(&frame_color);
                }
                f => {
                    st.bg_image = Some(Self::image_path("image", f));
                    st.bg_repeat = false;
                    st.bg_size = crate::dom::BgSize::Auto;
                    st.bg_color = None;
                }
            }
        }
        self.ref_message_layer(Some(&layer));
        match g(&pm, "vertical") {
            "true" => self.text.vertical = true,
            "false" => self.text.vertical = false,
            _ => {}
        }
        if !g(&pm, "margin").is_empty() {
            let h: Vec<String> = g(&pm, "margin").split(',').map(str::to_string).collect();
            let (t, r, b, l2) = match h.len() {
                2 => (h[0].clone(), h[1].clone(), h[0].clone(), h[1].clone()),
                3 => (h[0].clone(), h[1].clone(), h[2].clone(), h[1].clone()),
                4 => (h[0].clone(), h[1].clone(), h[2].clone(), h[3].clone()),
                _ => (h[0].clone(), h[0].clone(), h[0].clone(), h[0].clone()),
            };
            pm.insert("margint".into(), t);
            pm.insert("marginr".into(), r);
            pm.insert("marginb".into(), b);
            pm.insert("marginl".into(), l2);
        }
        let fuki = self.fuki.active;
        let st = self.dom.style(inner);
        st.extra.insert("box-sizing".into(), if fuki { "content-box" } else { "border-box" }.into());
        for (k, i) in [("margint", 0), ("marginr", 1), ("marginb", 2), ("marginl", 3)] {
            if let Some(v) = parse_int(g(&pm, k)) {
                st.padding[i] = v as f32;
            }
        }
        if let Some(v) = parse_int(g(&pm, "marginr")) {
            self.fuki.marginr = v as f32;
        }
        if let Some(v) = parse_int(g(&pm, "marginb")) {
            self.fuki.marginb = v as f32;
        }
        if g(&pm, "next") != "false" {
            self.next();
        }
    }

    fn tag_image(&mut self, mut pm: Pm) {
        let layer = g(&pm, "layer").to_string();
        let page = g(&pm, "page").to_string();
        let storage = g(&pm, "storage").to_string();
        let Some(l) = self.layer(&layer, &page) else {
            self.error(format!("[image] layer {layer} does not exist"));
            self.next();
            return;
        };
        if layer != "base" {
            if g(&pm, "visible") == "true" && page == "fore" {
                self.dom.style(l).display = true;
            }
            let pos = match g(&pm, "pos") {
                "left" | "l" => Some("scPositionX.left"),
                "left_center" | "lc" => Some("scPositionX.left_center"),
                "center" | "c" => Some("scPositionX.center"),
                "right_center" | "rc" => Some("scPositionX.right_center"),
                "right" | "r" => Some("scPositionX.right"),
                _ => None,
            };
            if let Some(k) = pos {
                let v = self.cfg(k);
                pm.insert("left".into(), v);
            }
            let folder = if g(&pm, "folder").is_empty() { "fgimage".to_string() } else { g(&pm, "folder").to_string() };
            let img = self.dom.create(Kind::Img(Self::image_path(&folder, &storage)));
            let px = |s: &str| crate::dom::parse_float(s).map(|v| v as f32);
            {
                let st = self.dom.style(img);
                st.position = Some(Position::Absolute);
                st.top = px(g(&pm, "top"));
                st.left = px(g(&pm, "left"));
                if let Some(v) = px(g(&pm, "width")) {
                    st.width = Some(v);
                }
                if let Some(v) = px(g(&pm, "height")) {
                    st.height = Some(v);
                }
                if let Some(v) = px(g(&pm, "x")) {
                    st.left = Some(v);
                }
                if let Some(v) = px(g(&pm, "y")) {
                    st.top = Some(v);
                }
                if !g(&pm, "zindex").is_empty() {
                    st.z_index = parse_int(g(&pm, "zindex"));
                }
            }
            if g(&pm, "reflect") == "true" {
                self.dom.add_class(img, "reflect");
            }
            self.set_name(img, g(&pm, "name"));
            let time = if g(&pm, "time") == "0" { "" } else { g(&pm, "time") };
            if g(&pm, "depth") == "back" {
                self.dom.prepend(l, img);
            } else {
                self.dom.append(l, img);
            }
            if !time.is_empty() {
                self.dom.style(img).opacity = 0.;
                let t = parse_int(time).unwrap_or(0).max(0) as u64;
                let wait = g(&pm, "wait") == "true";
                self.animate(img, vec![(Prop::Opacity, 1.)], t, crate::anim::Easing::Swing, if wait { vec![Done::Next] } else { vec![] });
                if !wait {
                    self.next();
                }
            } else {
                self.next();
            }
        } else {
            let folder = if g(&pm, "folder").is_empty() { "bgimage".to_string() } else { g(&pm, "folder").to_string() };
            let st = self.dom.style(l);
            st.bg_image = Some(Self::image_path(&folder, &storage));
            st.bg_size = crate::dom::BgSize::Stretch;
            st.display = page == "fore";
            self.next();
        }
    }

    fn tag_freeimage(&mut self, pm: Pm) {
        let layer = g(&pm, "layer").to_string();
        let Some(l) = self.layer(&layer, g(&pm, "page")) else {
            self.error(format!("[freeimage] layer {layer} does not exist"));
            self.next();
            return;
        };
        let wait = g(&pm, "wait") == "true";
        if layer != "base" {
            let time = parse_int(g(&pm, "time")).unwrap_or(0);
            if time > 0 {
                let kids = self.dom.node(l).children.clone();
                if kids.is_empty() && wait {
                    self.next();
                    return;
                }
                let c = self.anim.counter(kids.len() as u32, if wait { vec![Done::Next] } else { vec![] });
                for k in kids {
                    self.stop_anim(k, true);
                    self.animate(k, vec![(Prop::Opacity, 0.)], time as u64, crate::anim::Easing::Swing, vec![Done::Empty(l), Done::Count(c)]);
                }
            } else {
                self.dom.clear_children(l);
                self.next();
            }
        } else {
            self.dom.style(l).bg_image = None;
            self.next();
        }
        if !wait {
            self.next();
        }
    }

    fn tag_free(&mut self, pm: Pm) {
        let layer = g(&pm, "layer").to_string();
        let Some(l) = self.layer(&layer, g(&pm, "page")) else {
            self.error(format!("[free] layer {layer} does not exist"));
            self.next();
            return;
        };
        let targets = self.dom.find_class(l, g(&pm, "name"));
        let time = parse_int(g(&pm, "time")).unwrap_or(0);
        let wait = g(&pm, "wait") == "true";
        if layer != "base" && time > 0 {
            if targets.is_empty() {
                if wait {
                    self.next();
                }
                return;
            }
            let c = self.anim.counter(targets.len() as u32, if wait { vec![Done::Next] } else { vec![] });
            for t in targets {
                self.stop_anim(t, true);
                self.animate(t, vec![(Prop::Opacity, 0.)], time as u64, crate::anim::Easing::Swing, vec![Done::Remove(t), Done::Count(c)]);
            }
            if !wait {
                self.next();
            }
        } else {
            for t in targets {
                self.dom.remove(t);
            }
            self.next();
        }
    }

    fn tag_trans(&mut self, pm: Pm) {
        self.text_hide_next_img();
        self.stat.is_trans = true;
        let children = g(&pm, "children");
        let all = children == "true";
        let time = parse_int(g(&pm, "time")).unwrap_or(0).max(0) as u64;
        let method = g(&pm, "method").to_string();
        let target = g(&pm, "layer").to_string();
        let mut any = false;
        for key in self.stage.names.clone() {
            if !(all || key == target) {
                continue;
            }
            let back = self.stage.back[&key];
            if key.contains("message") && self.dom.node(back).attrs.get("l_visible").is_some_and(|v| v == "false") {
                self.forelay(&key);
                continue;
            }
            any = true;
            self.css_trans(&method, back, time, true, vec![Done::Trans(key.clone())]);
        }
        if !any {
            self.stat.is_trans = false;
        }
        self.next();
    }

    fn tag_bg(&mut self, mut pm: Pm) {
        self.text_hide_next_img();
        if g(&pm, "time") == "0" {
            pm.insert("wait".into(), "false".into());
        }
        let storage = Self::image_path("bgimage", g(&pm, "storage"));
        let old = self.stage.fore["base"];
        let new = self.dom.clone_tree(old);
        {
            let st = self.dom.style(new);
            st.bg_image = Some(storage);
            st.bg_size = crate::dom::BgSize::Stretch;
            st.display = false;
            if !g(&pm, "position").is_empty() {
                st.bg_size = crate::dom::BgSize::Cover;
                st.extra.insert("background-position".into(), g(&pm, "position").to_string());
            }
        }
        // `j_old_bg.after(j_new_bg)`.
        let parent = self.dom.node(old).parent.expect("base parent");
        let pos = self.dom.node(parent).children.iter().position(|c| *c == old).map_or(0, |p| p + 1);
        self.dom.node_mut(new).parent = Some(parent);
        self.dom.node_mut(parent).children.insert(pos, new);
        self.stage.fore.insert("base".into(), new);
        let wait = g(&pm, "wait") == "true";
        if wait {
            self.stat.is_stop = true;
        }
        let time = self.cut_time(parse_int(g(&pm, "time")).unwrap_or(0).max(0) as u64);
        let cross = g(&pm, "cross") == "true";
        let method = g(&pm, "method").to_string();
        if cross {
            self.css_trans(&method, old, time, false, vec![]);
        }
        self.css_trans(&method, new, time, true, vec![Done::Opacity(new, 1.), Done::Bg { old, wait, cross }]);
        if !wait {
            self.next();
        }
    }

    fn tag_quake(&mut self, pm: Pm) {
        let time = self.cut_time(parse_int(g(&pm, "time")).unwrap_or(300).max(0) as u64);
        let hmax = crate::dom::parse_float(g(&pm, "hmax")).unwrap_or(10.) as f32;
        let vmax = crate::dom::parse_float(g(&pm, "vmax")).unwrap_or(10.) as f32;
        let wait = g(&pm, "wait") != "false";
        self.text.is_quake = true;
        self.anim.quake = Some(crate::anim::Quake { start: self.now, end: self.now + time, hmax, vmax, offset: [0., 0.], done: vec![Done::QuakeEnd] });
        if wait {
            self.text.wait_quake = true;
            self.stat.is_stop = true;
        } else {
            self.next();
        }
    }

    /// `[endhtml]`: the HTML block on the free layer.
    pub fn html_layer(&mut self, pm: &Pm, html: &str) {
        let d = self.dom.create(Kind::Div);
        {
            let st = self.dom.style(d);
            st.position = Some(Position::Absolute);
            st.left = crate::dom::parse_float(g(pm, "left")).map(|v| v as f32).or(Some(0.));
            st.top = crate::dom::parse_float(g(pm, "top")).map(|v| v as f32).or(Some(0.));
        }
        self.set_name(d, g(pm, "name"));
        self.append_html(d, html);
        let free = self.stage.free;
        self.dom.style(free).z_index = Some(9_999_999);
        self.dom.style(free).display = true;
        self.dom.append(free, d);
    }
}
