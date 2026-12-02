// SPDX-License-Identifier: MPL-2.0
//! Screen effects and small message tags: `[layermode]`, `[filter]`,
//! `[camera]`, `[mask]`, `[mark]`, `[nolog]`/`[pushlog]`, `[wb]`, …
//!
//! Blend layers are full-screen `div.blendlayer`s with `mix-blend-mode`;
//! filters are the CSS `filter` of layers or named elements; the camera
//! animates the `transform` of the `layer_camera` layers (`translate`,
//! `scale`, `rotate` about the centre, the `jquery.a3d` keyframes); the
//! mask is a top `div.layer_mask` running an animate.css effect.
use crate::anim::{CssAnim, Done};
use crate::css::{Frame, FrameTransform, Len, Timing};
use crate::dom::{Id, Kind, Position, parse_color, parse_int};
use crate::stage::opacity;
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use std::sync::Arc;

/// `stat.current_camera[layer]`: x, y (px), scale, rotate (deg).
pub type Camera = [f32; 4];

impl Vm {
    fn camera_targets(&self, layer: &str) -> Vec<Id> {
        if layer == "layer_camera" { self.dom.select("layer_camera") } else { self.dom.select(&format!("{layer}_fore")) }
    }

    fn camera_frame(offset: f32, c: Camera) -> Frame {
        Frame {
            offset,
            opacity: None,
            transform: Some(FrameTransform { translate: Some((Len::Px(c[0]), Len::Px(c[1]))), scale: Some((c[2], c[2])), rotate: Some(c[3]), ..FrameTransform::default() }),
            visible: None,
            timing: None,
        }
    }

    /// `$(layers).a3d({0%: from, 100%: to})`.
    fn move_camera(&mut self, layer: &str, from: Camera, to: Camera, time: u64, ease: &str, done: Vec<Done>) {
        let frames = Arc::new(vec![Self::camera_frame(0., from), Self::camera_frame(1., to)]);
        let timing = Timing::parse(ease).unwrap_or(Timing::EASE);
        let targets = self.camera_targets(layer);
        let n = targets.len();
        for (i, t) in targets.into_iter().enumerate() {
            // The animation replaces the transform; its end state stays.
            self.dom.style(t).transform = crate::dom::Transform::default();
            self.anim.css.retain(|a| a.node != t || a.name != "camera");
            let mut d = vec![Done::Camera(t, to)];
            if i + 1 == n {
                d.extend(done.clone());
            }
            self.anim.css.push(CssAnim { node: t, frames: frames.clone(), start: self.now, duration: time, delay: 0, iterations: Some(1.), alternate: false, forwards: true, timing, done: d, name: "camera".into() });
        }
        if n == 0 {
            for d in done {
                self.done(d);
            }
        }
    }

    fn filter_css(pm: &Pm) -> String {
        let mut f = String::new();
        for (k, func, unit) in [("grayscale", "grayscale", "%"), ("sepia", "sepia", "%"), ("saturate", "saturate", "%"), ("hue", "hue-rotate", "deg"), ("invert", "invert", "%"), ("opacity", "opacity", "%"), ("brightness", "brightness", "%"), ("contrast", "contrast", "%"), ("blur", "blur", "px")] {
            if !g(pm, k).is_empty() {
                f.push_str(&format!("{func}({}{unit}) ", g(pm, k)));
            }
        }
        f
    }

    pub fn exec_fx(&mut self, name: &str, pm: Pm) -> Result<bool> {
        match name {
            "layermode" => {
                self.text_hide_next_img();
                let d = self.dom.create(Kind::Div);
                self.dom.add_class(d, "layer_blend_mode blendlayer");
                if !g(&pm, "name").is_empty() {
                    self.dom.add_class(d, &format!("layer_blend_{}", g(&pm, "name")));
                }
                let [w, h] = self.size;
                {
                    let st = self.dom.style(d);
                    st.position = Some(Position::Absolute);
                    st.width = Some(w);
                    st.height = Some(h);
                    st.z_index = Some(99);
                    st.bg_color = parse_color(g(&pm, "color"));
                    if !g(&pm, "opacity").is_empty() {
                        st.opacity = opacity(g(&pm, "opacity"));
                    }
                    st.blend = Some(g(&pm, "mode").to_string());
                }
                if !g(&pm, "graphic").is_empty() {
                    let folder = if g(&pm, "folder").is_empty() { "image" } else { g(&pm, "folder") };
                    let src = Self::image_path(folder, g(&pm, "graphic"));
                    let st = self.dom.style(d);
                    st.bg_image = Some(src);
                    st.bg_size = crate::dom::BgSize::Stretch;
                }
                let root = self.dom.root;
                self.dom.append(root, d);
                let wait = g(&pm, "wait") == "true";
                let target = self.dom.node(d).style.opacity;
                self.dom.style(d).opacity = 0.;
                let t = parse_int(g(&pm, "time")).unwrap_or(500).max(0) as u64;
                self.animate(d, vec![(crate::anim::Prop::Opacity, target)], t, crate::anim::Easing::Swing, if wait { vec![Done::Next] } else { vec![] });
                if !wait {
                    self.next();
                }
            }
            "free_layermode" => {
                self.text_hide_next_img();
                let targets = if g(&pm, "name").is_empty() { self.dom.select("blendlayer") } else { self.dom.select(&format!("layer_blend_{}", g(&pm, "name"))) };
                let wait = g(&pm, "wait") == "true";
                if targets.is_empty() {
                    self.next();
                    return Ok(true);
                }
                let t = parse_int(g(&pm, "time")).unwrap_or(500).max(0) as u64;
                let c = self.anim.counter(targets.len() as u32, if wait { vec![Done::Next] } else { vec![] });
                for d in targets {
                    self.stop_anim(d, true);
                    self.animate(d, vec![(crate::anim::Prop::Opacity, 0.)], t, crate::anim::Easing::Swing, vec![Done::Remove(d), Done::Count(c)]);
                }
                if !wait {
                    self.next();
                }
            }
            "filter" => {
                let mut targets = if g(&pm, "layer") == "all" { self.dom.select("layer_camera") } else { self.layer(g(&pm, "layer"), g(&pm, "page")).into_iter().collect() };
                if !g(&pm, "name").is_empty() {
                    targets = targets.into_iter().flat_map(|t| self.dom.find_class(t, g(&pm, "name"))).collect();
                }
                let f = Self::filter_css(&pm);
                for t in targets {
                    self.dom.style(t).filter = Some(f.clone());
                    self.dom.add_class(t, "tyrano_filter_effect");
                }
                self.next();
            }
            "free_filter" => {
                let mut targets = if g(&pm, "layer").is_empty() || g(&pm, "layer") == "all" { self.dom.select("tyrano_filter_effect") } else { self.layer(g(&pm, "layer"), g(&pm, "page")).into_iter().collect() };
                if !g(&pm, "name").is_empty() {
                    targets = targets.into_iter().flat_map(|t| self.dom.find_class(t, g(&pm, "name"))).collect();
                }
                for t in targets {
                    self.dom.style(t).filter = None;
                    self.dom.remove_class(t, "tyrano_filter_effect");
                }
                self.next();
            }
            "position_filter" => {
                // `backdrop-filter` behind the message window.
                if let Some(l) = self.layer(g(&pm, "layer"), g(&pm, "page")) {
                    for f in self.dom.find_class(l, "message_filter") {
                        self.dom.remove(f);
                    }
                    if g(&pm, "remove") != "true" {
                        self.error("[position_filter]: backdrop filters are not expressible by the renderer");
                    }
                }
                self.next();
            }
            "camera" => {
                let mut time = parse_int(g(&pm, "time")).unwrap_or(1000);
                if time < 10 {
                    time = 10;
                }
                let layer = g(&pm, "layer").to_string();
                let cur = self.stat.camera.get(&layer).copied().unwrap_or([0., 0., 1., 0.]);
                let mut to = cur;
                let f = |s: &str| crate::dom::parse_float(s).map(|v| v as f32);
                if let Some(x) = parse_int(g(&pm, "x")) {
                    to[0] = -(x as f32);
                }
                if let Some(y) = parse_int(g(&pm, "y")) {
                    to[1] = y as f32;
                }
                if let Some(z) = f(g(&pm, "zoom")) {
                    to[2] = z;
                }
                if let Some(r) = f(g(&pm, "rotate")) {
                    to[3] = r;
                }
                let mut from = cur;
                if [g(&pm, "from_x"), g(&pm, "from_y"), g(&pm, "from_zoom"), g(&pm, "from_rotate")].iter().any(|v| !v.is_empty()) {
                    from = [-(parse_int(g(&pm, "from_x")).unwrap_or(0) as f32), parse_int(g(&pm, "from_y")).unwrap_or(0) as f32, f(g(&pm, "from_zoom")).unwrap_or(1.), f(g(&pm, "from_rotate")).unwrap_or(0.)];
                }
                self.stat.is_move_camera = true;
                self.stat.camera.insert(layer.clone(), to);
                let wait = g(&pm, "wait") == "true";
                self.move_camera(&layer, from, to, time as u64, g(&pm, "ease_type"), vec![Done::CameraEnd(wait)]);
                if !wait {
                    self.next();
                }
            }
            "reset_camera" => {
                let mut time = parse_int(g(&pm, "time")).unwrap_or(1000);
                if time < 10 {
                    time = 10;
                }
                let layer = g(&pm, "layer").to_string();
                let from = self.stat.camera.get(&layer).copied().unwrap_or([0., 0., 1., 0.]);
                if layer == "layer_camera" {
                    self.stat.camera.clear();
                } else {
                    self.stat.camera.remove(&layer);
                }
                self.stat.is_move_camera = true;
                let wait = g(&pm, "wait") == "true";
                self.move_camera(&layer, from, [0., 0., 1., 0.], time as u64, g(&pm, "ease_type"), vec![Done::CameraEnd(wait)]);
                if !wait {
                    self.next();
                }
            }
            "wait_camera" => {
                if self.stat.is_move_camera {
                    self.stat.is_wait_camera = true;
                } else {
                    self.next();
                }
            }
            "mask" => {
                self.stat.is_stop = true;
                let time = match parse_int(g(&pm, "time")).unwrap_or(1000) {
                    0 => 1,
                    t => t.max(1),
                } as u64;
                if !self.dom.select("layer_mask").is_empty() {
                    self.next();
                    return Ok(true);
                }
                let d = self.dom.create(Kind::Div);
                self.dom.add_class(d, "layer layer_mask");
                self.dom.node_mut(d).attrs.insert("data-effect".into(), g(&pm, "effect").to_string());
                let [w, h] = self.size;
                let behind = !g(&pm, "graphic").is_empty();
                {
                    let st = self.dom.style(d);
                    st.position = Some(Position::Absolute);
                    st.z_index = Some(100_000_000);
                    st.width = Some(w);
                    st.height = Some(h);
                    st.bg_color = if g(&pm, "color") == "none" { None } else { parse_color(g(&pm, "color")) };
                    if !behind {
                        st.transform = crate::dom::parse_transform("scale(1.02)", [0.5, 0.5]);
                    }
                }
                if behind {
                    let folder = if g(&pm, "folder").is_empty() { "image" } else { g(&pm, "folder") };
                    let src = Self::image_path(folder, g(&pm, "graphic"));
                    self.dom.style(d).bg_image = Some(src);
                }
                let root = self.dom.root;
                self.dom.append(root, d);
                let effect = g(&pm, "effect").to_string();
                self.dom.add_class(d, &format!("animated {effect}"));
                if !self.css_animate(d, &effect, time, vec![Done::MaskOn(behind)]) {
                    self.done(Done::MaskOn(behind));
                }
            }
            "mask_off" => {
                let time = match parse_int(g(&pm, "time")).unwrap_or(1000) {
                    0 => 1,
                    t => t.max(1),
                } as u64;
                let game = self.stage.game_root;
                self.dom.style(game).opacity = 1.;
                match self.dom.select("layer_mask").first().copied() {
                    Some(d) => {
                        let old = self.dom.node(d).attrs.get("data-effect").cloned().unwrap_or_default();
                        self.dom.remove_class(d, &format!("animated {old}"));
                        self.anim.css.retain(|a| a.node != d);
                        let effect = g(&pm, "effect").to_string();
                        self.dom.add_class(d, &format!("animated {effect}"));
                        let done = vec![Done::Remove(d), Done::Resume(true)];
                        if !self.css_animate(d, &effect, time, done.clone()) {
                            for x in done {
                                self.done(x);
                            }
                        }
                    }
                    None => {
                        self.stat.is_stop = false;
                        self.next();
                    }
                }
            }
            "mark" => {
                self.stat.mark = 1;
                let mut style = format!("margin-right:-1px;background-color:{};", crate::text::css_color(g(&pm, "color")));
                style.push_str(&format!("color:{};", if g(&pm, "font_color").is_empty() { self.text.font.color.clone() } else { crate::text::css_color(g(&pm, "font_color")) }));
                self.stat.style_mark = style;
                self.stat.mark_size = g(&pm, "size").to_string();
                self.next();
            }
            "endmark" => {
                if self.stat.mark == 1 {
                    self.stat.mark = 2;
                }
                self.next();
            }
            "nolog" => {
                self.stat.no_log = true;
                self.next();
            }
            "endnolog" => {
                self.stat.no_log = false;
                self.next();
            }
            "pushlog" => {
                let t = g(&pm, "text").to_string();
                let join = g(&pm, "join") == "true";
                self.push_log(&t, join);
                self.next();
            }
            "config_record_label" => {
                if !g(&pm, "color").is_empty() {
                    let c = g(&pm, "color").to_string();
                    self.set_cfg("alreadyReadTextColor", &c);
                    self.eval_script(&format!("sf._system_config_already_read_text_color = {c}"));
                }
                match g(&pm, "skip") {
                    "true" | "false" => {
                        let v = g(&pm, "skip").to_string();
                        self.set_cfg("unReadTextSkip", &v);
                        self.eval_script(&format!("sf._system_config_unread_text_skip = '{v}'"));
                    }
                    _ => {}
                }
                self.next();
            }
            "save_img" => {
                let s = if g(&pm, "storage").is_empty() || g(&pm, "storage") == "default" {
                    String::new()
                } else {
                    let folder = if g(&pm, "folder").is_empty() { "bgimage" } else { g(&pm, "folder") };
                    Self::image_path(folder, g(&pm, "storage"))
                };
                self.stat.save_img = s;
                self.next();
            }
            // `[wb]`, and 2.x–4.00 `[wc]`: the click layer hides and the scenario halts.
            "wb" | "wc" => {
                self.stage_hide_event_layer();
                self.stat.is_stop = true;
            }
            "mtext" => self.tag_mtext(pm)?,
            "glyph_skip" | "glyph_auto" => {
                let mode = if name == "glyph_skip" { "skip" } else { "auto" };
                let id = format!("mode_glyph_{mode}");
                let existing: Vec<Id> = self.dom.descendants(self.dom.root).into_iter().filter(|n| self.dom.node(*n).attrs.get("id") == Some(&id)).collect();
                if g(&pm, "delete") == "true" {
                    for e in existing {
                        self.dom.remove(e);
                    }
                    self.next();
                    return Ok(true);
                }
                for e in existing {
                    self.dom.remove(e);
                }
                if !g(&pm, "use").is_empty() {
                    if let Some(e) = self.dom.select(g(&pm, "use")).first().copied() {
                        self.dom.node_mut(e).attrs.insert("id".into(), id);
                    }
                    self.next();
                    return Ok(true);
                }
                let folder = if g(&pm, "folder").is_empty() { "../tyrano/images/system" } else { g(&pm, "folder") };
                let line = if g(&pm, "line").is_empty() { "nextpage.gif" } else { g(&pm, "line") };
                let img = self.dom.create(Kind::Img(crate::files::Files::data_path(folder, line)));
                self.dom.node_mut(img).attrs.insert("id".into(), id);
                {
                    let st = self.dom.style(img);
                    st.position = Some(Position::Absolute);
                    st.left = crate::dom::parse_float(g(&pm, "left")).map(|v| v as f32);
                    st.top = crate::dom::parse_float(g(&pm, "top")).map(|v| v as f32);
                    st.width = crate::dom::parse_float(g(&pm, "width")).map(|v| v as f32);
                    st.height = crate::dom::parse_float(g(&pm, "height")).map(|v| v as f32);
                    st.z_index = Some(999_999_999);
                    st.display = false;
                }
                let root = self.dom.root;
                self.dom.append(root, img);
                if g(&pm, "next") != "false" {
                    self.next();
                }
            }
            "bg2" => self.tag_bg2(pm),
            "voconfig" => {
                let buf = g(&pm, "sebuf").to_string();
                if !buf.is_empty() {
                    self.stat.vobuf.insert(buf.clone());
                }
                if !g(&pm, "name").is_empty() {
                    let e = self.stat.vochara.entry(g(&pm, "name").to_string()).or_insert_with(|| (String::new(), if buf.is_empty() { "0".into() } else { buf.clone() }, 0));
                    if !buf.is_empty() {
                        e.1 = buf.clone();
                    }
                    if !g(&pm, "vostorage").is_empty() {
                        e.0 = g(&pm, "vostorage").to_string();
                    }
                    if let Some(n) = parse_int(g(&pm, "number")) {
                        e.2 = n;
                    }
                }
                self.next();
            }
            "vostart" => {
                self.stat.vostart = true;
                self.next();
            }
            "vostop" => {
                self.stat.vostart = false;
                self.next();
            }
            "edit" => {
                self.tag_edit(&pm);
                self.next();
            }
            "commit" => {
                let free = self.stage.free;
                for f in self.dom.find_class(free, "form") {
                    let n = self.dom.node(f).attrs.get("name").cloned().unwrap_or_default();
                    let v = self.dom.node(f).attrs.get("value").cloned().unwrap_or_default();
                    if !n.is_empty() {
                        self.eval_script(&format!("{n} = {}", serde_json::to_string(&v)?));
                    }
                }
                self.next();
            }
            "vibrate" | "vibrate_stop" => {
                self.note(format!("[{name}]: the host has no vibration (skipped)"));
                self.next();
            }
            "close" => {
                if g(&pm, "ask") == "true" {
                    self.ask_close();
                } else {
                    self.note("[close]: the game asked to close; the session ends");
                    self.halted = Some(String::new());
                }
            }
            "dialog" => self.tag_dialog(pm),
            // Web Speech synthesis: without it upstream logs an error and goes on.
            "speak_on" => {
                self.error("[speak_on]: the host has no speech synthesis; text is not read aloud");
                self.next();
            }
            "speak_off" => self.next(),
            "bgcamera" | "stop_bgcamera" | "qr_config" | "qr_define" => {
                self.error(format!("[{name}]: the device camera (AR/QR, kag.tag_ar.js) is not available to the host"));
                self.next();
            }
            // Visual chat (`vchat` page config) lays its log out beside the game
            // frame; without it these tags only continue, as upstream does.
            "vchat_config" | "vchat_chara" | "vchat_in" => {
                if self.cfg("vchat") == "true" {
                    self.error(format!("[{name}]: the visual chat page layout is not implemented"));
                }
                self.next();
            }
            "web" => {
                self.note(format!("[web]: opening {} is left to the user (not performed)", g(&pm, "url")));
                self.next();
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// `[mtext]` (textillate): each character runs the in-effect after
    /// `i · delay · delayScale` ms, stays `time` ms, then (with `fadeout`)
    /// runs the out-effect and the text is removed.
    fn tag_mtext(&mut self, pm: Pm) -> Result<()> {
        let Some(l) = self.layer(g(&pm, "layer"), g(&pm, "page")) else {
            self.error(format!("[mtext] layer {} does not exist", g(&pm, "layer")));
            self.next();
            return Ok(());
        };
        let font = self.text.font.clone();
        let p = self.dom.create(Kind::Div);
        self.dom.node_mut(p).attrs.insert("tag".into(), "p".into());
        {
            let st = self.dom.style(p);
            st.position = Some(Position::Absolute);
            st.top = crate::dom::parse_float(g(&pm, "y")).map(|v| v as f32);
            st.left = crate::dom::parse_float(g(&pm, "x")).map(|v| v as f32);
            st.width = crate::dom::parse_float(g(&pm, "width")).map(|v| v as f32);
            st.text_align = Some(match g(&pm, "align") {
                "center" => crate::dom::Align::Center,
                "right" => crate::dom::Align::Right,
                _ => crate::dom::Align::Left,
            });
            st.font.color = parse_color(if g(&pm, "color").is_empty() { &font.color } else { g(&pm, "color") });
            st.font.size = crate::dom::parse_float(g(&pm, "size")).map(|v| v as f32);
            st.font.face = Some(if g(&pm, "face").is_empty() { font.face.clone() } else { g(&pm, "face").to_string() });
            st.font.bold = Some(g(&pm, "bold") == "true" || g(&pm, "bold") == "bold");
            st.z_index = Some(999);
            if !g(&pm, "edge").is_empty() {
                st.font.edge = parse_color(g(&pm, "edge")).map(|c| (c, 1.));
            } else if !g(&pm, "shadow").is_empty() {
                st.font.shadow = parse_color(g(&pm, "shadow"));
            }
        }
        self.set_name(p, g(&pm, "name"));
        if g(&pm, "layer") == "fix" {
            self.dom.add_class(p, "fixlayer");
        }
        self.dom.append(l, p);
        let delay = crate::dom::parse_float(g(&pm, "in_delay")).unwrap_or(50.) as f32;
        let scale = crate::dom::parse_float(g(&pm, "in_delay_scale")).unwrap_or(1.5) as f32;
        let sync = g(&pm, "in_sync") == "true";
        let in_effect = g(&pm, "in_effect").to_string();
        let mut chars = Vec::new();
        for (i, c) in g(&pm, "text").chars().enumerate() {
            let s = self.dom.create(Kind::Span);
            self.dom.style(s).display_kind = Some(crate::dom::Display::InlineBlock);
            let t = self.dom.create(Kind::Text { text: c.to_string(), shown: 1 });
            self.dom.append(s, t);
            self.dom.append(p, s);
            let d = if sync { delay } else { delay * i as f32 * scale };
            chars.push((s, d as u64));
        }
        let wait = g(&pm, "wait") == "true";
        let fadeout = g(&pm, "fadeout") == "true";
        let show_ms = crate::dom::parse_int(g(&pm, "time")).unwrap_or(2000).max(0) as u64;
        let total = chars.iter().map(|c| c.1).max().unwrap_or(0) + 1000;
        for (s, d) in &chars {
            self.dom.add_class(*s, &format!("animated {in_effect}"));
            if let Some(frames) = self.anim.sheet.keyframes.get(&in_effect).cloned() {
                self.anim.css.push(CssAnim { node: *s, frames, start: self.now, duration: 1000, delay: *d, iterations: Some(1.), alternate: false, forwards: true, timing: Timing::EASE, done: vec![], name: in_effect.clone() });
            }
        }
        if fadeout {
            let out_effect = g(&pm, "out_effect").to_string();
            let od = crate::dom::parse_float(g(&pm, "out_delay")).unwrap_or(50.) as f32;
            let out_sync = g(&pm, "out_sync") == "true";
            let start = self.now + total + show_ms;
            let n = chars.len();
            for (i, (s, _)) in chars.iter().enumerate() {
                let d = if out_sync { 0. } else { od * i as f32 };
                if let Some(frames) = self.anim.sheet.keyframes.get(&out_effect).cloned() {
                    let last = i + 1 == n;
                    self.anim.css.push(CssAnim { node: *s, frames, start, duration: 1000, delay: d as u64, iterations: Some(1.), alternate: false, forwards: true, timing: Timing::EASE, done: if last { vec![Done::Remove(p)] } else { vec![] }, name: format!("{out_effect}-out") });
                }
            }
            let end = total + show_ms + od as u64 * n as u64 + 1000;
            self.timer(end, "mtext", if wait { vec![Done::Remove(p), Done::Next] } else { vec![Done::Remove(p)] });
        } else if wait {
            self.timer(total, "mtext", vec![Done::Next]);
        }
        if !wait {
            self.next();
        }
        Ok(())
    }

    fn tag_bg2(&mut self, mut pm: Pm) {
        self.text_hide_next_img();
        if g(&pm, "time") == "0" {
            pm.insert("wait".into(), "false".into());
        }
        let src = Self::image_path("bgimage", g(&pm, "storage"));
        let old = self.stage.fore["base"];
        let new = self.dom.clone_tree(old);
        self.set_name(new, g(&pm, "name"));
        for i in self.dom.node(new).children.clone() {
            if matches!(self.dom.node(i).kind, Kind::Img(_)) {
                self.dom.remove(i);
            }
        }
        let img = self.dom.create(Kind::Img(src));
        {
            let f = |s: &str| crate::dom::parse_int(s).map(|v| v as f32);
            let [w, h] = self.size;
            let st = self.dom.style(img);
            st.position = Some(Position::Absolute);
            st.width = f(g(&pm, "width")).or(Some(w));
            st.height = f(g(&pm, "height")).or(Some(h));
            st.left = f(g(&pm, "left")).or(Some(0.));
            st.top = f(g(&pm, "top")).or(Some(0.));
        }
        self.dom.append(new, img);
        self.dom.style(new).display = false;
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

    /// The fixed skip/auto mode glyphs follow the modes.
    pub fn mode_glyphs(&mut self) {
        for (id, on) in [("mode_glyph_skip", self.stat.is_skip), ("mode_glyph_auto", self.stat.is_auto)] {
            for n in self.dom.descendants(self.dom.root) {
                if self.dom.node(n).attrs.get("id").is_some_and(|i| i == id) {
                    self.dom.style(n).display = on;
                }
            }
        }
    }

    /// `kag.pushBackLog`.
    pub fn push_log(&mut self, s: &str, join: bool) {
        if self.stat.no_log {
            return;
        }
        if join && let Some(last) = self.text.backlog.last_mut() {
            last.push_str(s);
        } else {
            self.text.backlog.push(s.to_string());
        }
        let _ = self.js.set_json("TYRANO.kag.variable.tf.system.backlog", &serde_json::json!(self.text.backlog));
    }
}

impl Vm {
    /// `[edit]`: a text box on the free layer; `[commit]` stores its value.
    fn tag_edit(&mut self, pm: &Pm) {
        let free = self.stage.free;
        let name = g(pm, "name").replace(['\'', '"'], "");
        self.append_html(free, &format!("<input class='text_box form' name='{name}' type='text' value='' />"));
        let Some(&id) = self.dom.node(free).children.last() else { return };
        let face = if g(pm, "face").is_empty() { self.text.default_font.face.clone() } else { g(pm, "face").to_string() };
        let px = |v: &str| crate::dom::parse_int(v).unwrap_or(0).to_string() + "px";
        for (k, v) in [
            ("color", g(pm, "color").to_string()),
            ("left", px(g(pm, "left"))),
            ("top", px(g(pm, "top"))),
            ("width", px(g(pm, "width"))),
            ("height", px(g(pm, "height"))),
            ("font-size", px(g(pm, "size"))),
            ("font-family", face),
            ("position", "absolute".into()),
        ] {
            let v = if k == "color" { crate::text::css_color(&v) } else { v };
            self.dom.set_css(id, k, &v);
        }
        let n = self.dom.node_mut(id);
        n.attrs.insert("maxlength".into(), g(pm, "maxchars").to_string());
        n.attrs.insert("placeholder".into(), g(pm, "placeholder").to_string());
        n.attrs.insert("autocomplete".into(), if g(pm, "autocomplete") == "true" { "on" } else { "off" }.into());
        self.dom.set_value(id, g(pm, "initial"));
        self.dom.style(free).display = true;
    }

    /// Typed text and Backspace for the focused text box, within its
    /// `maxlength`.
    pub fn text_input(&mut self, text: &str, backspace: bool) {
        let Some(id) = self.ui.focus.filter(|f| self.dom.alive(*f)) else {
            self.ui.focus = None;
            return;
        };
        let mut v = self.dom.node(id).attrs.get("value").cloned().unwrap_or_default();
        if backspace {
            v.pop();
        }
        let max = self.dom.node(id).attrs.get("maxlength").and_then(|m| m.parse::<usize>().ok()).unwrap_or(usize::MAX);
        for c in text.chars().filter(|c| !c.is_control()) {
            if v.chars().count() < max {
                v.push(c);
            }
        }
        self.dom.set_value(id, &v);
    }

    /// The focused text box on the canvas, for the host's composition UI.
    pub fn text_area(&self) -> Option<[i32; 4]> {
        let id = self.ui.focus.filter(|f| self.dom.alive(*f))?;
        let hits = self.hits.borrow();
        let r = hits.iter().rev().find(|h| h.node == id)?.rect;
        Some([r[0] as i32, r[1] as i32, r[2].max(1.) as i32, r[3].max(1.) as i32])
    }
}
