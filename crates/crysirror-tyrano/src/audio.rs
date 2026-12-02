// SPDX-License-Identifier: MPL-2.0
//! Sound tags (`kag.tag_audio.js`): BGM and sound-effect slots (`buf`)
//! over the host's audio channels.
//!
//! Files come from `data/bgm` (BGM) and `data/sound` (effects). The gain
//! is the tag's `volume` (0–100, default 100) times the configured slot
//! volume (`[bgmopt]`/`[seopt]`, `sf._system_config_*_volume`,
//! `Config.tjs defaultBgmVolume`/`defaultSeVolume`). Fades run in the
//! host mixer. `[wbgm]`/`[wse]` wait for the slot to stop.
use crate::files::{Files, is_http};
use crate::vm::{Pm, Vm, g};
use anyhow::Result;
use std::collections::BTreeMap;

pub const SE_BASE: u32 = 100;

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Play { channel: u32, file: String, looping: bool, gain: f32, fade_ms: f32 },
    Stop { channel: u32, fade_ms: f32 },
    Pause { channel: u32, paused: bool },
    Gain { channel: u32, gain: f32, fade_ms: f32 },
    /// A positional sound (`THREE.PositionalAudio`): listener-frame position
    /// and the PannerNode distance law (refDistance, maxDistance, rolloff).
    PlaySpatial { channel: u32, file: String, looping: bool, gain: f32, position: [f32; 3], distance: [f32; 3] },
    /// Move a positional sound (listener frame).
    Spatial { channel: u32, position: [f32; 3] },
    /// Generated stereo frames at [`crate::popopo::RATE`].
    Pcm { channel: u32, frames: Vec<[f32; 2]> },
}

#[derive(Debug, Default)]
pub struct Audio {
    pub out: Vec<Command>,
    /// Slots playing (channel → file, looping).
    pub playing: BTreeMap<u32, (String, bool)>,
    /// Channels the host reported finished this frame.
    pub finished: Vec<u32>,
    /// `[wbgm]`/`[wse]` waiting on a channel.
    pub wait_channel: Option<u32>,
    pub bgm_volume: BTreeMap<String, f32>,
    pub se_volume: BTreeMap<String, f32>,
}

impl Vm {
    fn slot_volume(&mut self, se: bool, buf: &str) -> f32 {
        let (map, sfk, cfk) = if se { (&self.audio.se_volume, "_system_config_se_volume", "defaultSeVolume") } else { (&self.audio.bgm_volume, "_system_config_bgm_volume", "defaultBgmVolume") };
        if let Some(v) = map.get(buf).copied() {
            return v;
        }
        let sf = self.emb_string(&format!("sf.{sfk}"));
        let v = if sf != "undefined" { crate::dom::parse_float(&sf).unwrap_or(100.) as f32 } else { self.cfg_num(cfk, 100.) };
        v / 100.
    }

    fn channel(se: bool, buf: &str) -> u32 {
        let b = crate::dom::parse_int(buf).unwrap_or(0).clamp(0, 63) as u32;
        if se { SE_BASE + b } else { b }
    }

    fn play_audio(&mut self, pm: &Pm, se_default: bool) {
        let se = if pm.contains_key("target") { g(pm, "target") == "se" } else { se_default };
        let buf = g(pm, "buf").to_string();
        let ch = Self::channel(se, &buf);
        let storage = g(pm, "storage");
        if is_http(storage) {
            self.error(format!("remote audio {storage} is not played"));
            return;
        }
        let mut file = Files::data_path(if se { "sound" } else { "bgm" }, storage);
        if !self.files.exists(&file) {
            // Browsers on platforms without Ogg get the .m4a twin.
            let alt = file.replace(".ogg", ".m4a");
            if self.files.exists(&alt) {
                file = alt;
            } else {
                self.error(format!("audio file {file} does not exist"));
                return;
            }
        }
        let vol = crate::dom::parse_float(g(pm, "volume")).map_or(1., |v| v as f32 / 100.);
        let gain = (vol * self.slot_volume(se, &buf)).clamp(0., 1.);
        let looping = g(pm, "loop") == "true";
        let fade = if g(pm, "fadein") == "true" && !self.stat.is_skip { crate::dom::parse_float(g(pm, "time")).unwrap_or(2000.) as f32 } else { 0. };
        if !se {
            self.stat.current_bgm = storage.to_string();
        }
        self.audio.playing.insert(ch, (file.clone(), looping));
        self.audio.out.push(Command::Play { channel: ch, file, looping, gain, fade_ms: fade });
    }

    fn stop_audio(&mut self, pm: &Pm, se: bool, fade: bool) {
        let ch = Self::channel(se, g(pm, "buf"));
        let fade_ms = if fade && !self.stat.is_skip { crate::dom::parse_float(g(pm, "time")).unwrap_or(2000.) as f32 } else { 0. };
        if !se {
            self.stat.current_bgm.clear();
        }
        self.audio.playing.remove(&ch);
        self.audio.out.push(Command::Stop { channel: ch, fade_ms });
    }

    pub fn audio_finished(&mut self, channels: Vec<u32>) {
        for c in channels {
            self.audio.playing.remove(&c);
            if self.audio.wait_channel == Some(c) {
                self.audio.wait_channel = None;
                self.stat.is_stop = false;
                self.next();
            }
        }
    }

    pub fn exec_audio(&mut self, name: &str, pm: Pm) -> Result<bool> {
        let next = g(&pm, "stop") != "true";
        match name {
            "playbgm" | "fadeinbgm" => {
                let mut p = pm.clone();
                if name == "fadeinbgm" {
                    p.insert("fadein".into(), "true".into());
                }
                self.play_audio(&p, false);
                if next {
                    self.next();
                }
            }
            "playse" | "fadeinse" => {
                let mut p = pm.clone();
                if name == "fadeinse" {
                    p.insert("fadein".into(), "true".into());
                }
                if !self.stat.is_skip || g(&pm, "loop") == "true" {
                    self.play_audio(&p, true);
                }
                if next {
                    self.next();
                }
            }
            "stopbgm" | "fadeoutbgm" => {
                self.stop_audio(&pm, false, name == "fadeoutbgm" || g(&pm, "fadeout") == "true");
                if next {
                    self.next();
                }
            }
            "stopse" | "fadeoutse" => {
                self.stop_audio(&pm, true, name == "fadeoutse" || g(&pm, "fadeout") == "true");
                if next {
                    self.next();
                }
            }
            "xchgbgm" => {
                self.stop_audio(&pm, false, true);
                let mut p = pm.clone();
                p.insert("fadein".into(), "true".into());
                self.play_audio(&p, false);
                self.next();
            }
            "pausebgm" | "resumebgm" | "pausese" | "resumese" => {
                let se = name.ends_with("se");
                let ch = Self::channel(se, g(&pm, "buf"));
                self.audio.out.push(Command::Pause { channel: ch, paused: name.starts_with("pause") });
                self.next();
            }
            "bgmopt" | "seopt" => {
                let se = name == "seopt";
                if let Some(v) = crate::dom::parse_float(g(&pm, "volume")) {
                    let v = v as f32 / 100.;
                    let buf = g(&pm, "buf").to_string();
                    if buf.is_empty() {
                        let key = if se { "_system_config_se_volume" } else { "_system_config_bgm_volume" };
                        if g(&pm, "effect") != "false" {
                            self.eval_script(&format!("sf.{key} = {}", v * 100.));
                        }
                        if se { self.audio.se_volume.clear() } else { self.audio.bgm_volume.clear() }
                        let chans: Vec<u32> = self.audio.playing.keys().copied().filter(|c| (*c >= SE_BASE) == se).collect();
                        for c in chans {
                            self.audio.out.push(Command::Gain { channel: c, gain: v, fade_ms: 0. });
                        }
                    } else {
                        if se { self.audio.se_volume.insert(buf.clone(), v) } else { self.audio.bgm_volume.insert(buf.clone(), v) };
                        self.audio.out.push(Command::Gain { channel: Self::channel(se, &buf), gain: v, fade_ms: 0. });
                    }
                }
                self.next();
            }
            "changevol" => {
                let se = g(&pm, "target") == "se";
                let v = crate::dom::parse_float(g(&pm, "volume")).map_or(1., |v| v as f32 / 100.);
                let fade = crate::dom::parse_float(g(&pm, "time")).unwrap_or(0.) as f32;
                let gain = v * self.slot_volume(se, g(&pm, "buf"));
                self.audio.out.push(Command::Gain { channel: Self::channel(se, g(&pm, "buf")), gain, fade_ms: fade });
                self.next();
            }
            "popopo" => self.tag_popopo(&pm),
            "wbgm" | "wse" => {
                let ch = Self::channel(name == "wse", g(&pm, "buf"));
                if self.audio.playing.get(&ch).is_some_and(|(_, l)| !l) {
                    self.audio.wait_channel = Some(ch);
                    self.stat.is_stop = true;
                } else {
                    self.next();
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
