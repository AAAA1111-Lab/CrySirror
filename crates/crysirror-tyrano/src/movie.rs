// SPDX-License-Identifier: MPL-2.0
//! Movies (`[movie]`, `[bgmovie]`, `[wait_bgmovie]`, `[stop_bgmovie]`).
//!
//! A movie is a `video` element on the base element (z-index 199999 for
//! `[movie]`, 0 for background movies) drawn from the host's media
//! surface. The host plays `data/video/<storage>`; when it reports the
//! end, `[movie]` removes the element and continues, a background movie
//! starts the queued one (`video_stack`) or ends `[wait_bgmovie]`.
//! `skip=true` lets a click on the movie end it.
use crate::anim::{Done, Easing, Prop};
use crate::dom::{Action, Id, Kind, Position};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use std::collections::BTreeMap;

/// Host media identities are below 1024; ids cycle within this range.
pub const MEDIA_BASE: u32 = 512;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Play { id: u32, asset: String, looping: bool, gain: f32 },
    Stop { id: u32 },
}

#[derive(Clone, Debug)]
pub struct Playing {
    pub node: Id,
    pub bg: bool,
    pub surface: Option<String>,
    /// `[layermode_movie]`: (wait, loop).
    pub blend: Option<(bool, bool)>,
}

#[derive(Debug, Default)]
pub struct Movies {
    pub out: Vec<Command>,
    pub playing: BTreeMap<u32, Playing>,
    next: u32,
    /// `stat.video_stack`: the background movie queued after this one.
    pub stack: Option<Pm>,
    pub wait_bg: bool,
}

impl Vm {
    /// The surface path a `media:<id>` source draws.
    pub fn media_surface(&self, src: &str) -> Option<String> {
        let id: u32 = src.strip_prefix("media:")?.parse().ok()?;
        self.movies.playing.get(&id)?.surface.clone()
    }

    /// The file the host can decode: a WebM must be VP8 (the shared
    /// decoders); another codec falls back to the game's same-name MP4
    /// (games ship both for browsers that differ), reported.
    pub(crate) fn decodable(&mut self, file: String) -> Option<String> {
        if !file.to_ascii_lowercase().ends_with(".webm") {
            return Some(file);
        }
        let head = self.files.read(&file).ok()?;
        let head = &head[..head.len().min(1 << 16)];
        let codec = ["V_VP8", "V_VP9", "V_AV1"].into_iter().find(|c| head.windows(c.len()).any(|w| w == c.as_bytes()) && !(*c == "V_VP8" && head.windows(5).any(|w| w == b"V_VP9")));
        if codec == Some("V_VP8") {
            return Some(file);
        }
        let twin = format!("{}.mp4", &file[..file.len() - 5]);
        if self.files.exists(&twin) {
            self.error(format!("movie {file}: {} is not decodable by the shared video decoders; playing {twin}", codec.unwrap_or("its codec")));
            return Some(twin);
        }
        self.error(format!("movie {file}: {} is not decodable by the shared video decoders", codec.unwrap_or("its codec")));
        None
    }

    fn play_movie(&mut self, pm: &Pm, bg: bool) -> Result<()> {
        let file = crate::files::Files::data_path("video", g(pm, "storage"));
        if !self.files.exists(&file) {
            self.error(format!("movie {file} does not exist"));
            self.next();
            return Ok(());
        }
        let vol = crate::dom::parse_float(g(pm, "volume")).map(|v| v as f32 / 100.).unwrap_or_else(|| self.cfg_num("defaultMovieVolume", 100.) / 100.);
        let gain = if g(pm, "mute") == "true" { 0. } else { vol };
        let id = self.media_id();
        let v = self.dom.create(Kind::Img(format!("media:{id}")));
        self.dom.node_mut(v).attrs.insert("tag".into(), "video".into());
        self.dom.node_mut(v).attrs.insert("id".into(), "bgmovie".into());
        let [w, h] = self.size;
        {
            let st = self.dom.style(v);
            st.position = Some(Position::Absolute);
            st.left = Some(0.);
            st.top = Some(0.);
            st.width = Some(w);
            st.height = Some(h);
            st.bg_color = Some([0, 0, 0, 255]);
            st.z_index = Some(if bg { 0 } else { 199_999 });
            st.opacity = 0.;
        }
        if !bg && g(pm, "skip") == "true" {
            self.dom.node_mut(v).action = Some(Action::System(format!("movie_skip:{id}")));
        }
        let root = self.dom.root;
        self.dom.append(root, v);
        let t = crate::dom::parse_int(g(pm, "time")).unwrap_or(400).max(0) as u64;
        self.animate(v, vec![(Prop::Opacity, 1.)], t, Easing::Swing, vec![]);
        let looping = bg && g(pm, "loop") == "true";
        self.movies.playing.insert(id, Playing { node: v, bg, surface: None, blend: None });
        match self.decodable(file) {
            Some(asset) => self.movies.out.push(Command::Play { id, asset, looping, gain }),
            None => self.end_movie(id),
        }
        Ok(())
    }

    /// `[layermode_movie]`: a blended video layer.
    fn blend_movie(&mut self, pm: &Pm) -> Result<()> {
        self.text_hide_next_img();
        let file = crate::files::Files::data_path("video", g(pm, "video"));
        if !self.files.exists(&file) {
            self.error(format!("movie {file} does not exist"));
            self.next();
            return Ok(());
        }
        let gain = if g(pm, "mute") == "true" { 0. } else { crate::dom::parse_float(g(pm, "volume")).map_or(0., |v| v as f32 / 100.) };
        let id = self.media_id();
        let v = self.dom.create(Kind::Img(format!("media:{id}")));
        self.dom.node_mut(v).attrs.insert("tag".into(), "video".into());
        self.dom.add_class(v, "layer_blend_mode blendlayer blendvideo");
        if !g(pm, "name").is_empty() {
            self.dom.add_class(v, &format!("layer_blend_{}", g(pm, "name")));
        }
        let [w, h] = self.size;
        let target = if g(pm, "opacity").is_empty() { 1. } else { crate::stage::opacity(g(pm, "opacity")) };
        {
            let f = |s: &str| crate::dom::parse_float(s).map(|v| v as f32);
            let st = self.dom.style(v);
            st.position = Some(Position::Absolute);
            st.left = f(g(pm, "left")).or(Some(0.));
            st.top = f(g(pm, "top")).or(Some(0.));
            st.width = f(g(pm, "width")).or(Some(w));
            st.height = f(g(pm, "height")).or(Some(h));
            st.z_index = Some(99);
            st.opacity = 0.;
            st.blend = Some(g(pm, "mode").to_string());
        }
        let root = self.dom.root;
        self.dom.append(root, v);
        let wait = g(pm, "wait") == "true";
        let looping = g(pm, "loop") == "true";
        let t = crate::dom::parse_int(g(pm, "time")).unwrap_or(500).max(0) as u64;
        let stop = g(pm, "stop") == "true";
        self.animate(v, vec![(Prop::Opacity, target)], t, Easing::Swing, if wait && looping && !stop { vec![Done::Next] } else { vec![] });
        self.movies.playing.insert(id, Playing { node: v, bg: false, surface: None, blend: Some((wait, looping)) });
        match self.decodable(file) {
            Some(asset) => self.movies.out.push(Command::Play { id, asset, looping, gain }),
            None => {
                self.movies.playing.remove(&id);
                self.dom.remove(v);
            }
        }
        if !wait && !stop {
            self.next();
        }
        Ok(())
    }

    /// A free host media identity in `MEDIA_BASE..1024`.
    pub(crate) fn media_id(&mut self) -> u32 {
        for _ in 0..512 {
            self.movies.next = (self.movies.next + 1) % 512;
            let id = MEDIA_BASE + self.movies.next;
            if !self.movies.playing.contains_key(&id) {
                return id;
            }
        }
        MEDIA_BASE
    }

    /// Movies whose element went away stop.
    pub fn prune_movies(&mut self) {
        let dead: Vec<u32> = self.movies.playing.iter().filter(|(_, p)| !self.dom.alive(p.node)).map(|(k, _)| *k).collect();
        for id in dead {
            self.movies.playing.remove(&id);
            self.movies.out.push(Command::Stop { id });
        }
    }

    fn end_movie(&mut self, id: u32) {
        let Some(p) = self.movies.playing.remove(&id) else { return };
        self.movies.out.push(Command::Stop { id });
        if let Some((wait, _)) = p.blend {
            self.dom.remove(p.node);
            if wait {
                self.next();
            }
            return;
        }
        if p.bg {
            if let Some(next) = self.movies.stack.take() {
                let _ = self.play_movie(&next, true);
                self.dom.remove(p.node);
                return;
            }
            if self.movies.wait_bg {
                self.movies.wait_bg = false;
                self.next();
            }
            // The last picture stays until [stop_bgmovie].
            return;
        }
        for (oid, o) in std::mem::take(&mut self.movies.playing) {
            self.movies.out.push(Command::Stop { id: oid });
            self.dom.remove(o.node);
        }
        self.dom.remove(p.node);
        self.next();
    }

    /// Host reports: surfaces of started movies, ended movies.
    pub fn movie_events(&mut self, surfaces: Vec<(u32, String)>, ended: Vec<u32>) {
        for (id, path) in surfaces {
            self.three_video_surface(id, &path);
            if let Some(p) = self.movies.playing.get_mut(&id) {
                p.surface = Some(path);
            }
        }
        for id in ended {
            self.three_video_ended(id);
            self.end_movie(id);
        }
    }

    pub fn movie_skip(&mut self, id: u32) {
        if self.movies.playing.contains_key(&id) {
            self.end_movie(id);
        }
    }

    fn bg_playing(&self) -> bool {
        self.movies.playing.values().any(|p| p.bg)
    }

    pub fn exec_movie(&mut self, name: &str, pm: Pm) -> Result<bool> {
        match name {
            "movie" => {
                let bg = g(&pm, "bgmode") == "true";
                self.play_movie(&pm, bg)?;
            }
            "bgmovie" => {
                self.stat.current_bgmovie = g(&pm, "storage").to_string();
                if self.bg_playing() {
                    self.movies.stack = Some(pm.clone());
                    // The playing one stops looping so the queued one follows.
                    self.next();
                    return Ok(true);
                }
                self.play_movie(&pm, true)?;
                if g(&pm, "stop") == "false" {
                    self.next();
                }
            }
            "wait_bgmovie" => {
                if self.bg_playing() {
                    self.movies.wait_bg = true;
                } else {
                    self.next();
                }
            }
            "stop_bgmovie" => {
                self.stat.current_bgmovie.clear();
                let videos: Vec<(u32, Id)> = self.movies.playing.iter().map(|(k, p)| (*k, p.node)).collect();
                let stray: Vec<Id> = self.dom.descendants(self.dom.root).into_iter().filter(|n| self.dom.node(*n).attrs.get("tag").is_some_and(|t| t == "video")).collect();
                if videos.is_empty() && stray.is_empty() {
                    self.next();
                    return Ok(true);
                }
                let wait = g(&pm, "wait") == "true";
                let t = crate::dom::parse_int(g(&pm, "time")).unwrap_or(300).max(0) as u64;
                let nodes: Vec<Id> = videos.iter().map(|v| v.1).chain(stray).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
                let c = self.anim.counter(nodes.len() as u32, if wait { vec![Done::Next] } else { vec![] });
                for (id, _) in videos {
                    self.movies.playing.remove(&id);
                    self.movies.out.push(Command::Stop { id });
                }
                for n in nodes {
                    self.animate(n, vec![(Prop::Opacity, 0.)], t, Easing::Swing, vec![Done::Remove(n), Done::Count(c)]);
                }
                if !wait {
                    self.next();
                }
            }
            "layermode_movie" => self.blend_movie(&pm)?,
            _ => return Ok(false),
        }
        Ok(true)
    }
}
