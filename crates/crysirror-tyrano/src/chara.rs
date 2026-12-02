// SPDX-License-Identifier: MPL-2.0
//! Characters (`kag.tag_ext.js` `[chara_*]`, `kag.chara`).
//!
//! A shown character is `div.tyrano_chara.<name>` holding `img.chara_img`
//! on a character layer. With `chara_config pos_mode=true` (the default)
//! and no `left`, characters spread evenly: the new one at
//! `scWidth / (n + 2)` and the existing ones (in reverse document order)
//! at the following multiples, each centred on its width; hiding one
//! spreads the rest over `scWidth / (n + 1)`.
use crate::anim::{Done, Easing, Prop};
use crate::dom::{Id, Kind, parse_int};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct CharaDef {
    pub name: String,
    pub storage: String,
    pub width: String,
    pub height: String,
    pub reflect: String,
    pub jname: String,
    pub color: String,
    pub faces: BTreeMap<String, String>,
    pub is_show: bool,
    pub layer: Option<String>,
    /// `[chara_layer]` parts.
    #[serde(default)]
    pub layers: BTreeMap<String, crate::parts::Part>,
    /// `[fuki_chara]` settings (`enable` false until set).
    #[serde(default)]
    pub fuki: crate::vm::Pm,
    /// The default image's natural size (`origin_width`/`origin_height`).
    #[serde(default)]
    pub origin: Option<[f32; 2]>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Charas {
    pub defs: BTreeMap<String, CharaDef>,
    pub jnames: BTreeMap<String, String>,
    pub pos_mode: String,
    pub effect: String,
    pub ptext: String,
    pub time: String,
    pub memory: String,
    pub anim: String,
    pub pos_change_time: String,
    pub talk_focus: String,
    pub speaker: String,
}

impl Default for Charas {
    fn default() -> Self {
        Charas {
            defs: BTreeMap::new(),
            jnames: BTreeMap::new(),
            pos_mode: "true".into(),
            effect: "swing".into(),
            ptext: String::new(),
            time: "600".into(),
            memory: "false".into(),
            anim: "true".into(),
            pos_change_time: "600".into(),
            talk_focus: "none".into(),
            speaker: String::new(),
        }
    }
}

impl Vm {
    /// `chara.getCharaContainer(name, layer)`.
    fn chara_containers(&self, name: Option<&str>, layer: Option<Id>) -> Vec<Id> {
        let scope = layer.unwrap_or(self.dom.root);
        self.dom.find_class(scope, "tyrano_chara").into_iter().filter(|c| name.is_none_or(|n| self.dom.node(*c).has_class(n))).collect()
    }

    fn el_width(&self, id: Id) -> f32 {
        let n = self.dom.node(id);
        if let Some(w) = n.style.width {
            return w;
        }
        n.children.iter().find(|c| self.dom.node(**c).has_class("chara_img")).map_or(0., |c| self.dom.node(*c).style.width.unwrap_or_else(|| self.natural_size(*c)[0]))
    }

    fn sync_charas(&mut self) {
        let v: serde_json::Map<String, serde_json::Value> = self
            .charas
            .defs
            .iter()
            .map(|(k, c)| {
                let faces: serde_json::Map<String, serde_json::Value> = c.faces.iter().map(|(f, s)| (f.clone(), s.clone().into())).collect();
                (k.clone(), serde_json::json!({"name": c.name, "storage": c.storage, "jname": c.jname, "color": c.color, "map_face": faces, "is_show": if c.is_show {"true"} else {"false"}}))
            })
            .collect();
        let _ = self.js.set_json("TYRANO.kag.stat.charas", &serde_json::Value::Object(v));
    }

    pub fn exec_chara(&mut self, name: &str, pm: Pm) -> Result<bool> {
        match name {
            "chara_config" => {
                let c = &mut self.charas;
                for (k, f) in [("pos_mode", &mut c.pos_mode), ("effect", &mut c.effect), ("ptext", &mut c.ptext), ("time", &mut c.time), ("memory", &mut c.memory), ("anim", &mut c.anim), ("pos_change_time", &mut c.pos_change_time), ("talk_focus", &mut c.talk_focus)] {
                    if !g(&pm, k).is_empty() {
                        *f = g(&pm, k).to_string();
                    }
                }
                self.next();
            }
            "chara_new" => {
                let mut d = CharaDef {
                    name: g(&pm, "name").into(),
                    storage: g(&pm, "storage").into(),
                    width: g(&pm, "width").into(),
                    height: g(&pm, "height").into(),
                    reflect: g(&pm, "reflect").into(),
                    jname: g(&pm, "jname").into(),
                    color: g(&pm, "color").into(),
                    ..CharaDef::default()
                };
                d.faces.insert("default".into(), d.storage.clone());
                d.fuki.insert("enable".into(), "false".into());
                for (k, v) in [("sippo", "top"), ("sippo_left", "40"), ("sippo_top", "40"), ("sippo_width", "12"), ("sippo_height", "20"), ("max_width", "300"), ("fix_width", "")] {
                    d.fuki.insert(k.into(), v.into());
                }
                if let Some(sz) = self.images.size(&crate::files::Files::data_path("fgimage", &d.storage)) {
                    d.origin = Some(sz);
                    d.fuki.insert("left".into(), (sz[0] / 2.).round().to_string());
                    d.fuki.insert("top".into(), (sz[1] / 3.).round().to_string());
                }
                if !d.jname.is_empty() {
                    self.charas.jnames.insert(d.jname.clone(), d.name.clone());
                }
                self.charas.defs.insert(d.name.clone(), d);
                self.sync_charas();
                self.next();
            }
            "chara_face" => {
                match self.charas.defs.get_mut(g(&pm, "name")) {
                    Some(c) => {
                        c.faces.insert(g(&pm, "face").into(), g(&pm, "storage").into());
                    }
                    None => self.error(format!("character {} is not defined", g(&pm, "name"))),
                }
                self.sync_charas();
                self.next();
            }
            "chara_delete" => {
                self.charas.defs.remove(g(&pm, "name"));
                self.sync_charas();
                self.next();
            }
            "chara_show" => self.chara_show(pm),
            "chara_hide" => self.chara_hide(pm),
            "chara_hide_all" => self.chara_hide_all(pm),
            "chara_mod" => self.chara_mod(pm),
            "chara_move" => self.chara_move(pm),
            _ => return self.exec_parts(name, pm),
        }
        Ok(true)
    }

    fn chara_show(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        let Some(mut cpm) = self.charas.defs.get(&name).cloned() else {
            self.error(format!("character {name} is not defined"));
            return;
        };
        let existing = self.chara_containers(Some(&name), None);
        if let Some(&e) = existing.first() {
            self.stop_anim(e, true);
            if self.dom.node(e).style.display {
                self.next();
                return;
            }
        } else {
            cpm.is_show = false;
        }
        if cpm.is_show {
            self.next();
            return;
        }
        let mut storage = cpm.storage.clone();
        if !g(&pm, "face").is_empty() {
            match cpm.faces.get(g(&pm, "face")) {
                Some(s) => storage = s.clone(),
                None => {
                    self.error(format!("face {} of {name} is not defined", g(&pm, "face")));
                    return;
                }
            }
        } else if !g(&pm, "storage").is_empty() {
            storage = g(&pm, "storage").to_string();
            cpm.storage = storage.clone();
        }
        let root = self.dom.create(Kind::Div);
        self.dom.style(root).display = false;
        self.dom.style(root).position = Some(crate::dom::Position::Absolute);
        let img = self.dom.create(Kind::Img(Self::image_path("fgimage", &storage)));
        self.dom.add_class(img, "chara_img");
        self.dom.append(root, img);
        self.part_images(&name, root);
        if let Some(w) = parse_int(g(&pm, "width")) {
            cpm.width = w.to_string();
        }
        if let Some(h) = parse_int(g(&pm, "height")) {
            cpm.height = h.to_string();
        }
        if let Some(w) = parse_int(&cpm.width) {
            self.dom.style(root).width = Some(w as f32);
            self.dom.style(img).width = Some(w as f32);
        }
        if let Some(h) = parse_int(&cpm.height) {
            self.dom.style(root).height = Some(h as f32);
            self.dom.style(img).height = Some(h as f32);
        }
        if let Some(z) = parse_int(g(&pm, "zindex")) {
            self.dom.style(root).z_index = Some(z);
        }
        match g(&pm, "reflect") {
            "true" => cpm.reflect = "true".into(),
            "false" => cpm.reflect = "false".into(),
            _ => {}
        }
        cpm.is_show = true;
        let layer = g(&pm, "layer").to_string();
        cpm.layer = Some(layer.clone());
        self.charas.defs.insert(name.clone(), cpm.clone());
        self.stat.is_stop = true;
        let Some(target) = self.layer(&layer, g(&pm, "page")) else {
            self.error(format!("[chara_show] layer {layer} does not exist"));
            self.stat.is_stop = false;
            self.next();
            return;
        };
        let existing: Vec<Id> = self.chara_containers(None, Some(target));
        if g(&pm, "depth") == "back" {
            self.dom.prepend(target, root);
        } else {
            self.dom.append(target, root);
        }
        self.dom.style(target).display = true;
        let wait = g(&pm, "wait") == "true";
        let time = self.cut_time(parse_int(g(&pm, "time")).unwrap_or(1000).max(0) as u64);
        let pos_time = self.cut_time(parse_int(&self.charas.pos_change_time.clone()).unwrap_or(600).max(0) as u64);
        let effect = Easing::parse(&self.charas.effect.clone());
        let auto = self.charas.pos_mode == "true" && g(&pm, "left").is_empty();
        let mut animating = 1u32;
        let mut moves: Vec<(Id, f32)> = Vec::new();
        if !auto {
            self.dom.style(root).top = crate::dom::parse_float(g(&pm, "top")).map(|v| v as f32);
            self.dom.style(root).left = crate::dom::parse_float(g(&pm, "left")).map(|v| v as f32);
        } else {
            if let Some(t) = parse_int(g(&pm, "top")) {
                self.dom.style(root).top = Some(t as f32);
            } else {
                self.dom.style(root).bottom = Some(0.);
            }
            let sc_w = self.size[0];
            let half = (self.el_width(root) / 2.).floor();
            let space = (sc_w / (existing.len() as f32 + 2.)).floor();
            let mut cur = space;
            self.dom.style(root).left = Some(space - half);
            for e in existing.iter().rev() {
                animating += 1;
                cur += space;
                let half = (self.el_width(*e) / 2.).floor();
                moves.push((*e, cur - half));
            }
        }
        let mut done = vec![Done::Opacity(root, 1.)];
        let c = self.anim.counter(animating, vec![Done::Resume(wait)]);
        for (e, left) in moves {
            self.stop_anim(e, true);
            if self.charas.anim == "false" {
                self.animate(e, vec![(Prop::Opacity, 0.)], time, Easing::Swing, vec![Done::Style(vec![(e, Prop::Left, left)]), Done::Animate(e, vec![(Prop::Opacity, 1.)], pos_time, vec![Done::Count(c)])]);
            } else {
                self.animate(e, vec![(Prop::Left, left)], pos_time, effect, vec![Done::Count(c)]);
            }
        }
        self.dom.add_class(root, "tyrano_chara");
        self.set_name(root, &name);
        if cpm.reflect == "true" {
            self.dom.add_class(root, "reflect");
        }
        // `setTimeout(…, 1)`: the container takes the picture's size.
        let nat = self.natural_size(img);
        let (w, h) = (self.dom.node(img).style.width.unwrap_or(nat[0]), self.dom.node(img).style.height.unwrap_or(nat[1]));
        self.dom.style(root).width = Some(w);
        self.dom.style(root).height = Some(h);
        // Parts cover the container (`width/height: 100%`).
        for p in self.dom.find_class(root, "part") {
            self.dom.style(p).width = Some(w);
            self.dom.style(p).height = Some(h);
        }
        // `fadeIn`.
        self.dom.style(root).display = true;
        self.dom.style(root).opacity = 0.;
        done.push(Done::Count(c));
        self.animate(root, vec![(Prop::Opacity, 1.)], time, effect, done);
        if !wait {
            self.next();
        }
        self.sync_charas();
    }

    /// Spread the remaining characters (after `[chara_hide]`).
    pub fn chara_relayout(&mut self, wait: bool, time: u64) {
        let all = self.chara_containers(None, None);
        if all.is_empty() {
            self.stat.is_stop = false;
            if wait {
                self.next();
            }
            return;
        }
        let base = (self.size[0] / (all.len() as f32 + 1.)).floor();
        let pos_time = self.cut_time(parse_int(&self.charas.pos_change_time.clone()).unwrap_or(600).max(0) as u64);
        let effect = Easing::parse(&self.charas.effect.clone());
        let c = self.anim.counter(all.len() as u32, vec![Done::Resume(wait)]);
        let mut tmp = 0.;
        for e in all.into_iter().rev() {
            tmp += base;
            let left = tmp - (self.el_width(e) / 2.).floor();
            self.stop_anim(e, true);
            if self.charas.anim == "false" {
                self.animate(e, vec![(Prop::Opacity, 0.)], time, Easing::Swing, vec![Done::Style(vec![(e, Prop::Left, left)]), Done::Animate(e, vec![(Prop::Opacity, 1.)], pos_time, vec![Done::Count(c)])]);
            } else {
                self.animate(e, vec![(Prop::Left, left)], pos_time, effect, vec![Done::Count(c)]);
            }
        }
    }

    fn chara_hide(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        let layer = self.layer(g(&pm, "layer"), g(&pm, "page"));
        let found = self.chara_containers(Some(&name), layer);
        if let Some(c) = self.charas.defs.get_mut(&name) {
            c.is_show = false;
            if self.charas.memory == "false" {
                c.storage = c.faces.get("default").cloned().unwrap_or_default();
            }
        }
        let wait = g(&pm, "wait") == "true";
        if found.is_empty() {
            self.next();
            return;
        }
        self.stat.is_stop = true;
        let time = self.cut_time(parse_int(g(&pm, "time")).unwrap_or(1000).max(0) as u64);
        let relayout = self.charas.pos_mode == "true" && g(&pm, "pos_mode") == "true";
        for (i, el) in found.iter().enumerate() {
            self.stop_anim(*el, true);
            let mut done = vec![Done::Remove(*el)];
            if i == 0 {
                done.push(if relayout { Done::CharaRelayout(wait, time) } else { Done::Resume(wait) });
            }
            self.animate(*el, vec![(Prop::Opacity, 0.)], time, Easing::Linear, done);
        }
        if !wait {
            self.next();
        }
        self.sync_charas();
    }

    fn chara_hide_all(&mut self, pm: Pm) {
        let layer_name = g(&pm, "layer").to_string();
        let layer = self.layer(&layer_name, g(&pm, "page"));
        let found = self.chara_containers(None, layer);
        for c in self.charas.defs.values_mut() {
            if c.layer.as_deref().is_none_or(|l| l == layer_name) {
                c.is_show = false;
            }
            if self.charas.memory == "false" {
                c.storage = c.faces.get("default").cloned().unwrap_or_default();
            }
        }
        let wait = g(&pm, "wait") == "true";
        if found.is_empty() {
            self.next();
            return;
        }
        self.stat.is_stop = true;
        let time = self.cut_time(parse_int(g(&pm, "time")).unwrap_or(1000).max(0) as u64);
        let c = self.anim.counter(found.len() as u32, vec![Done::Resume(wait)]);
        for el in found {
            self.stop_anim(el, true);
            self.animate(el, vec![(Prop::Opacity, 0.)], time, Easing::Linear, vec![Done::Remove(el), Done::Count(c)]);
        }
        if !wait {
            self.stat.is_stop = false;
            self.next();
        }
        self.sync_charas();
    }

    fn chara_mod(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        self.stat.is_stop = true;
        let wait = g(&pm, "wait") != "false";
        let cross = g(&pm, "cross") != "false";
        let next = g(&pm, "next") != "false";
        let storage = if !g(&pm, "face").is_empty() {
            let Some(c) = self.charas.defs.get(&name) else {
                self.error(format!("character {name} is not defined"));
                return;
            };
            match c.faces.get(g(&pm, "face")) {
                Some(s) => s.clone(),
                None => {
                    self.error(format!("face {} of {name} is not defined", g(&pm, "face")));
                    return;
                }
            }
        } else {
            g(&pm, "storage").to_string()
        };
        let containers = self.chara_containers(Some(&name), None);
        let finish = |vm: &mut Vm| {
            vm.stat.is_stop = false;
            if next {
                vm.next();
            }
        };
        let Some(&root) = containers.first() else {
            if let Some(c) = self.charas.defs.get_mut(&name) {
                c.storage = storage;
                c.reflect = g(&pm, "reflect").to_string();
            }
            finish(self);
            return;
        };
        let Some(img) = self.dom.find_first(root, "chara_img") else {
            finish(self);
            return;
        };
        let mut time = if g(&pm, "time").is_empty() { self.charas.time.clone() } else { g(&pm, "time").to_string() };
        let url = Self::image_path("fgimage", &storage);
        if matches!(&self.dom.node(img).kind, Kind::Img(s) if *s == url) {
            time = "0".into();
        }
        match g(&pm, "reflect") {
            "true" => self.dom.add_class(root, "reflect"),
            "false" => self.dom.remove_class(root, "reflect"),
            _ => {}
        }
        if storage.is_empty() {
            finish(self);
            return;
        }
        for old in self.dom.select(&format!("chara-mod-animation_{name}")) {
            self.dom.remove(old);
        }
        let t = self.cut_time(parse_int(&time).unwrap_or(0).max(0) as u64);
        let end = if wait { vec![Done::Resume(next)] } else { vec![] };
        if time != "0" {
            self.stop_anim(img, true);
            let new = self.dom.clone_tree(img);
            self.dom.node_mut(new).kind = Kind::Img(url);
            self.dom.style(new).opacity = 0.;
            self.dom.add_class(img, &format!("chara-mod-animation chara-mod-animation_{name}"));
            let pos = self.dom.node(root).children.iter().position(|c| *c == img).map_or(0, |p| p + 1);
            self.dom.node_mut(new).parent = Some(root);
            self.dom.node_mut(root).children.insert(pos, new);
            if cross {
                self.animate(img, vec![(Prop::Opacity, 0.)], t, Easing::Swing, vec![]);
                let mut d = vec![Done::Remove(img)];
                d.extend(end);
                self.animate(new, vec![(Prop::Opacity, 1.)], t, Easing::Swing, d);
            } else {
                let mut d = vec![Done::Remove(img)];
                d.extend(end);
                self.animate(new, vec![(Prop::Opacity, 1.)], t, Easing::Swing, vec![Done::Animate(img, vec![(Prop::Opacity, 0.)], t, d)]);
            }
        } else {
            self.stop_anim(img, true);
            self.dom.node_mut(img).kind = Kind::Img(url);
            for d in end {
                self.done(d);
            }
        }
        if let Some(c) = self.charas.defs.get_mut(&name) {
            c.storage = storage;
        }
        if !wait {
            finish(self);
        }
        self.sync_charas();
    }

    fn chara_move(&mut self, pm: Pm) {
        let name = g(&pm, "name").to_string();
        let Some(&root) = self.chara_containers(Some(&name), None).first() else {
            self.next();
            return;
        };
        let imgs: Vec<Id> = self.dom.descendants(root).into_iter().filter(|n| matches!(self.dom.node(*n).kind, Kind::Img(_))).collect();
        let f = |s: &str| crate::dom::parse_float(s).map(|v| v as f32);
        let mut style = Vec::new();
        let mut img_style = Vec::new();
        if let Some(v) = f(g(&pm, "left")) {
            style.push((Prop::Left, v));
        }
        if let Some(v) = f(g(&pm, "top")) {
            style.push((Prop::Top, v));
        }
        if let Some(v) = f(g(&pm, "width")) {
            style.push((Prop::Width, v));
            img_style.push((Prop::Width, v));
        }
        if let Some(v) = f(g(&pm, "height")) {
            style.push((Prop::Height, v));
            img_style.push((Prop::Height, v));
        }
        let wait = g(&pm, "wait") == "true";
        let time = parse_int(g(&pm, "time")).unwrap_or(600).max(0) as u64;
        if g(&pm, "anim") == "true" {
            let e = Easing::parse(g(&pm, "effect"));
            self.stop_anim(root, true);
            self.animate(root, style, time, e, if wait { vec![Done::Next] } else { vec![] });
            for i in imgs {
                self.stop_anim(i, true);
                self.animate(i, img_style.clone(), time, e, vec![]);
            }
        } else {
            let half = self.cut_time(time) / 2;
            let mut sets: Vec<(Id, Prop, f32)> = style.iter().map(|(p, v)| (root, *p, *v)).collect();
            for i in imgs {
                sets.extend(img_style.iter().map(|(p, v)| (i, *p, *v)));
            }
            self.stop_anim(root, true);
            self.animate(root, vec![(Prop::Opacity, 0.)], half, Easing::Swing, vec![Done::Style(sets), Done::Animate(root, vec![(Prop::Opacity, 1.)], half, if wait { vec![Done::Next] } else { vec![] })]);
        }
        if !wait {
            self.next();
        }
    }

    /// `[chara_ptext]` (`#name:face` lines).
    pub fn tag_chara_ptext(&mut self, pm: Pm) -> Result<()> {
        let mut name = g(&pm, "name").to_string();
        let area = self.charas.ptext.clone();
        let targets = if area.is_empty() { Vec::new() } else { self.dom.select(&area) };
        if name.is_empty() {
            for t in &targets {
                self.set_ptext(*t, "");
            }
        } else {
            if let Some(n) = self.charas.jnames.get(&name) {
                name = n.clone();
            }
            match self.charas.defs.get(&name).cloned() {
                Some(c) => {
                    for t in &targets {
                        self.set_ptext(*t, &c.jname);
                        if !c.color.is_empty() {
                            self.dom.style(*t).font.color = crate::dom::parse_color(&c.color);
                        }
                    }
                }
                None => {
                    for t in &targets {
                        self.set_ptext(*t, &name);
                    }
                }
            }
        }
        if targets.is_empty() && !name.is_empty() && area.is_empty() {
            self.error("[chara_ptext]: no name area ([chara_config ptext=…])");
        }
        self.charas.speaker = name.clone();
        // `[vostart]`: the speaker's next numbered voice.
        if self.stat.vostart
            && let Some((storage, buf, number)) = self.stat.vochara.get(&name).cloned()
        {
            let file = storage.replace("{number}", &number.to_string());
            let mut p = self.defaults("playse");
            p.insert("storage".into(), file);
            p.insert("buf".into(), buf);
            p.insert("loop".into(), "false".into());
            p.insert("stop".into(), "true".into());
            self.exec_audio("playse", p)?;
            if let Some(v) = self.stat.vochara.get_mut(&name) {
                v.2 += 1;
            }
        }
        self.stat.f_chara_ptext = true;
        self.stat.is_stop = false;
        if !g(&pm, "face").is_empty() {
            let mut p = self.defaults("chara_mod");
            p.insert("name".into(), name);
            p.insert("face".into(), g(&pm, "face").into());
            self.exec_chara("chara_mod", p)?;
        } else {
            self.next();
        }
        Ok(())
    }
}
