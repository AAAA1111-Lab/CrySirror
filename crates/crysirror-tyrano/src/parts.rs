// SPDX-License-Identifier: MPL-2.0
//! Layered characters (`[chara_layer]`, `[chara_layer_mod]`,
//! `[chara_part]`, `[chara_part_reset]`).
//!
//! A character's parts (eyes, mouth, …) are stacked `img.part.<part>`
//! over its base picture, each showing one state's picture. A state may
//! cycle `frame_image` pictures (blinking): the first frame stays a random
//! time inside its `min-max` range, the others their `frame_time`.
//! Lip sync (`lip_image`) follows voice volume, which the shared audio
//! service does not report; it is not run and says so.
use crate::anim::Done;
use crate::dom::{Id, Kind, Position};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PartState {
    pub storage: String,
    pub zindex: String,
    /// `frame_image` pictures and their times (ms; a range for frame 0).
    pub frames: Vec<String>,
    pub times: Vec<(u64, u64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Part {
    pub default_id: String,
    pub current_id: String,
    pub zindex: String,
    pub states: BTreeMap<String, PartState>,
}

/// A running frame animation of one part picture.
#[derive(Clone, Debug)]
pub struct FrameAnim {
    pub srcs: Vec<String>,
    pub times: Vec<(u64, u64)>,
    pub index: usize,
    pub due: u64,
}

impl Vm {
    fn rand_between(&mut self, a: u64, b: u64) -> u64 {
        self.ui.seed = self.ui.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        if b <= a { a } else { a + (self.ui.seed >> 33) % (b - a + 1) }
    }

    /// The part pictures of a shown character (from `[chara_show]`).
    pub fn part_images(&mut self, name: &str, root: Id) {
        let Some(c) = self.charas.defs.get(name).cloned() else { return };
        for (part, p) in &c.layers {
            let Some(st) = p.states.get(&p.current_id) else { continue };
            let img = self.dom.create(Kind::Img(self.part_src(&st.storage)));
            self.dom.add_class(img, &format!("part {part}"));
            let st2 = self.dom.style(img);
            st2.position = Some(Position::Absolute);
            st2.left = Some(0.);
            st2.top = Some(0.);
            st2.z_index = crate::dom::parse_int(&p.zindex);
            self.dom.append(root, img);
            self.start_frames(img, st);
        }
    }

    fn part_src(&self, storage: &str) -> String {
        if storage == "none" { "tyrano/images/system/transparent.png".into() } else { Self::image_path("fgimage", storage) }
    }

    fn start_frames(&mut self, img: Id, st: &PartState) {
        self.ui.frames.remove(&img);
        if st.frames.is_empty() {
            return;
        }
        let mut srcs = vec![self.part_src(&st.storage)];
        srcs.extend(st.frames.iter().map(|f| self.part_src(f)));
        let first = st.times.first().copied().unwrap_or((4000, 8000));
        let due = self.now + self.rand_between(first.0, first.1);
        let mut times = vec![first];
        times.extend(st.times.iter().skip(1).copied());
        self.ui.frames.insert(img, FrameAnim { srcs, times, index: 0, due });
    }

    /// Advance part frame animations.
    pub fn frame_step(&mut self) {
        let now = self.now;
        let ids: Vec<Id> = self.ui.frames.keys().copied().collect();
        for id in ids {
            if !self.dom.alive(id) {
                self.ui.frames.remove(&id);
                continue;
            }
            let Some(f) = self.ui.frames.get(&id).cloned() else { continue };
            if now < f.due {
                continue;
            }
            let next = (f.index + 1) % f.srcs.len();
            let t = f.times.get(next).copied().or_else(|| f.times.last().copied()).unwrap_or((40, 40));
            let wait = if next == 0 { self.rand_between(f.times[0].0, f.times[0].1) } else { t.0.max(1) };
            if let Kind::Img(s) = &mut self.dom.node_mut(id).kind {
                *s = f.srcs[next].clone();
            }
            if let Some(fm) = self.ui.frames.get_mut(&id) {
                fm.index = next;
                fm.due = now + wait;
            }
        }
    }

    fn parse_times(s: &str) -> Vec<(u64, u64)> {
        s.split(',')
            .filter(|t| !t.trim().is_empty())
            .map(|t| match t.trim().split_once('-') {
                Some((a, b)) => (a.trim().parse().unwrap_or(40), b.trim().parse().unwrap_or(40)),
                None => {
                    let v = t.trim().parse().unwrap_or(40);
                    (v, v)
                }
            })
            .collect()
    }

    pub fn exec_parts(&mut self, name: &str, pm: Pm) -> Result<bool> {
        match name {
            "chara_layer" => {
                let cname = g(&pm, "name").to_string();
                let Some(c) = self.charas.defs.get_mut(&cname) else {
                    self.error(format!("character {cname} is not defined"));
                    return Ok(true);
                };
                let (part, id) = (g(&pm, "part").to_string(), g(&pm, "id").to_string());
                let first = !c.layers.contains_key(&part);
                let p = c.layers.entry(part.clone()).or_insert_with(|| Part { default_id: id.clone(), current_id: id.clone(), zindex: g(&pm, "zindex").to_string(), states: BTreeMap::new() });
                let st = p.states.entry(id.clone()).or_default();
                if !g(&pm, "storage").is_empty() {
                    st.storage = g(&pm, "storage").to_string();
                }
                if !g(&pm, "zindex").is_empty() {
                    st.zindex = g(&pm, "zindex").to_string();
                }
                if !g(&pm, "frame_image").is_empty() {
                    st.frames = g(&pm, "frame_image").split(',').map(|s| s.trim().to_string()).collect();
                    let mut times = Self::parse_times(g(&pm, "frame_time"));
                    let mut prev = None;
                    for i in 0..st.frames.len() {
                        match times.get(i).copied() {
                            Some(t) => prev = Some(t),
                            None => times.push(prev.unwrap_or(if i == 0 { (4000, 8000) } else { (40, 40) })),
                        }
                    }
                    st.times = times;
                }
                let lip = !g(&pm, "lip_image").is_empty();
                let show = c.is_show && p.current_id == id;
                let _ = first;
                if lip {
                    self.error("[chara_layer lip_image]: lip sync needs voice volume, which the audio service does not report (not run)");
                }
                if show {
                    let mut p2 = self.defaults("chara_part");
                    p2.insert("name".into(), cname);
                    p2.insert(part, id);
                    p2.insert("force".into(), "true".into());
                    self.chara_part(p2)?;
                } else {
                    self.next();
                }
            }
            "chara_layer_mod" => {
                match self.charas.defs.get_mut(g(&pm, "name")).and_then(|c| c.layers.get_mut(g(&pm, "part"))) {
                    Some(p) => p.zindex = g(&pm, "zindex").to_string(),
                    None => self.error(format!("character {} has no part {}", g(&pm, "name"), g(&pm, "part"))),
                }
                self.next();
            }
            "chara_part" => self.chara_part(pm)?,
            "chara_part_reset" => {
                let cname = g(&pm, "name").to_string();
                let Some(c) = self.charas.defs.get(&cname).cloned() else {
                    self.error(format!("character {cname} is not defined"));
                    return Ok(true);
                };
                let mut p2 = self.defaults("chara_part");
                p2.insert("name".into(), cname);
                let wanted: Vec<String> = if g(&pm, "part").is_empty() { c.layers.keys().cloned().collect() } else { g(&pm, "part").split(',').map(|s| s.trim().to_string()).collect() };
                for k in wanted {
                    if let Some(p) = c.layers.get(&k) {
                        p2.insert(k, p.default_id.clone());
                    }
                }
                self.chara_part(p2)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn chara_part(&mut self, pm: Pm) -> Result<()> {
        let cname = g(&pm, "name").to_string();
        let Some(c) = self.charas.defs.get(&cname).cloned() else {
            self.error(format!("character {cname} is not defined"));
            return Ok(());
        };
        if c.layers.is_empty() {
            self.error(format!("character {cname} has no parts"));
            return Ok(());
        }
        let force = g(&pm, "force") == "true";
        let mut targets: Vec<(String, PartState)> = Vec::new();
        for (part, p) in &c.layers {
            let Some(state) = pm.get(part) else { continue };
            if let Some(st) = p.states.get(state) {
                if p.current_id != *state || force {
                    targets.push((part.clone(), st.clone()));
                    if let Some(pp) = self.charas.defs.get_mut(&cname).and_then(|c| c.layers.get_mut(part)) {
                        pp.current_id = state.clone();
                    }
                }
            } else if g(&pm, "allow_storage") == "true" {
                targets.push((part.clone(), PartState { storage: state.clone(), ..PartState::default() }));
            }
        }
        if targets.is_empty() {
            self.next();
            return Ok(());
        }
        let roots: Vec<Id> = self.dom.select("tyrano_chara").into_iter().filter(|r| self.dom.node(*r).has_class(&cname)).collect();
        let time = crate::dom::parse_int(g(&pm, "time")).unwrap_or(0).max(0) as u64;
        let time = self.cut_time(time);
        let wait = g(&pm, "wait") == "true";
        let mut fades = Vec::new();
        for root in &roots {
            for (part, st) in &targets {
                let Some(img) = self.dom.find_class(*root, part).into_iter().find(|n| self.dom.node(*n).has_class("part")) else { continue };
                let src = self.part_src(&st.storage);
                let z = pm.get(&format!("{part}_zindex")).cloned().unwrap_or_else(|| c.layers[part].zindex.clone());
                if time > 0 {
                    let new = self.dom.clone_tree(img);
                    self.dom.node_mut(new).kind = Kind::Img(src);
                    self.dom.style(new).opacity = 0.;
                    let pos = self.dom.node(*root).children.iter().position(|x| *x == img).map_or(0, |p| p + 1);
                    self.dom.node_mut(new).parent = Some(*root);
                    self.dom.node_mut(*root).children.insert(pos, new);
                    self.dom.style(new).z_index = crate::dom::parse_int(&z);
                    self.start_frames(new, st);
                    self.ui.frames.remove(&img);
                    fades.push((img, new));
                } else {
                    self.dom.node_mut(img).kind = Kind::Img(src);
                    self.dom.style(img).z_index = crate::dom::parse_int(&z);
                    self.start_frames(img, st);
                }
            }
        }
        if time > 0 && !fades.is_empty() {
            let cnt = self.anim.counter(fades.len() as u32, if wait { vec![Done::Next] } else { vec![] });
            for (old, new) in fades {
                self.animate(new, vec![(crate::anim::Prop::Opacity, 1.)], time, crate::anim::Easing::Swing, vec![Done::Remove(old), Done::Count(cnt)]);
            }
            if !wait {
                self.next();
            }
        } else {
            self.next();
        }
        Ok(())
    }
}
