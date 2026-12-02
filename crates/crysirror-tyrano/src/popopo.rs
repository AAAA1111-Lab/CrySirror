// SPDX-License-Identifier: MPL-2.0
//! `[popopo]` (5.20+, `kag.tag_audio.js`): a blip per character as text
//! appears.
//!
//! Wave types (`sine`, `square`, `sawtooth`, `triangle`, `noise`) are the
//! Web Audio oscillator the page builds, detuned `frequency + octave×1200`
//! cents from 440 Hz, gated by its gain automation: ramp to the volume in
//! 5 ms, back to 0 by `time + tailtime`. In `everyone` mode each character
//! outside `noplaychars` sounds once the previous blip has ended
//! (monophonic); `interval` mode lays `ceil(length × ch_speed / interval)`
//! pulses out at the start. Type `file` plays `storage` on SE slot `buf`
//! instead; `none` is silent. `[popopo chara=…]` keeps settings per
//! speaker (`chara_ptext` name, then its `jname`, then `default`).
//! The noise source is white noise at the output rate (`samplerate` is
//! not resampled).
use crate::vm::{Pm, Vm, g};
use crysirror_core::service::{Oscillator, WaveShape};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const RATE: u32 = 48000;
pub const CHANNEL: u32 = 200;
const ATTACK: f64 = 0.005;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Popopo {
    pub volume: String,
    pub time: f64,
    pub tailtime: f64,
    pub frequency: f64,
    pub octave: f64,
    pub interval: f64,
    #[serde(rename = "type")]
    pub kind: String,
    pub mode: String,
    pub buf: String,
    pub storage: String,
    pub samplerate: f64,
    pub noplaychars: String,
    pub enable: bool,
}

impl Default for Popopo {
    fn default() -> Self {
        Popopo {
            volume: "default".into(),
            time: 0.02,
            tailtime: 0.03,
            frequency: 0.,
            octave: 0.,
            interval: 80.,
            kind: "sine".into(),
            mode: "everyone".into(),
            buf: "0".into(),
            storage: "none".into(),
            samplerate: 44000.,
            noplaychars: "…・、。「」（）　 ".into(),
            enable: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PopopoState {
    pub current: Popopo,
    pub chara: BTreeMap<String, Popopo>,
    /// The player chosen for the text now appearing.
    #[serde(skip)]
    pub active: Option<Popopo>,
    #[serde(skip)]
    pub busy_until: f64,
    #[serde(skip)]
    pub ch_speed: u64,
}

fn frequency_cents(key: &str) -> Option<f64> {
    Some(match key {
        "A" => 0.,
        "A+" => 100.,
        "B" => 200.,
        "B+" | "C" => 300.,
        "C+" => 400.,
        "D" => 500.,
        "D+" => 600.,
        "E" => 700.,
        "E+" | "F" => 800.,
        "F+" => 900.,
        "G" => 1000.,
        "G+" => 1100.,
        _ => return None,
    })
}

impl Vm {
    /// `[popopo]`.
    pub fn tag_popopo(&mut self, pm: &Pm) {
        let chara = g(pm, "chara").to_string();
        let mut p = if !chara.is_empty() { self.popopo.chara.get(&chara).cloned() } else { None }.unwrap_or_else(|| self.popopo.current.clone());
        let num = |k: &str| crate::dom::parse_float(g(pm, k));
        if !g(pm, "volume").is_empty() {
            p.volume = g(pm, "volume").into();
        }
        if let Some(v) = num("time") {
            p.time = v.trunc() / 1000.;
        }
        if let Some(v) = num("tailtime") {
            p.tailtime = v.trunc() / 1000.;
        }
        if !g(pm, "frequency").is_empty() {
            p.frequency = frequency_cents(g(pm, "frequency")).unwrap_or(f64::NAN);
        }
        if let Some(v) = num("octave") {
            p.octave = v.trunc();
        }
        for (k, field) in [("type", &mut p.kind), ("mode", &mut p.mode), ("buf", &mut p.buf), ("storage", &mut p.storage)] {
            if !g(pm, k).is_empty() {
                *field = g(pm, k).into();
            }
        }
        if let Some(v) = num("samplerate") {
            p.samplerate = v.trunc();
        }
        if let Some(v) = num("interval") {
            p.interval = v;
        }
        if pm.contains_key("noplaychars") {
            p.noplaychars = g(pm, "noplaychars").into();
        }
        p.enable = true;
        self.popopo.current.enable = true;
        self.popopo.chara.insert(chara, p);
        self.next();
    }

    fn popopo_gain(&mut self, p: &Popopo) -> f32 {
        let v = if p.volume == "default" { self.cfg_num("defaultSeVolume", 100.) } else { crate::dom::parse_float(&p.volume).unwrap_or(100.) as f32 };
        (v / 100.).clamp(0., 1.)
    }

    fn popopo_osc(&self, p: &Popopo) -> Option<Oscillator> {
        let freq = (440. * 2f64.powf((p.frequency + p.octave * 1200.) / 1200.)) as f32;
        let shape = match p.kind.as_str() {
            "sine" => WaveShape::Sine,
            "square" => WaveShape::Square,
            "sawtooth" => WaveShape::Sawtooth,
            "triangle" => WaveShape::Triangle,
            "noise" => return Some(Oscillator::Noise { gain: 1., seed: None }),
            _ => return None,
        };
        (freq.is_finite() && freq > 0.).then_some(Oscillator::Periodic { gain: 1., freq, shape })
    }

    fn popopo_pulses(&mut self, p: &Popopo, starts: &[f64]) {
        let Some(osc) = self.popopo_osc(p) else {
            self.error(format!("[popopo] type {} frequency {} has no waveform", p.kind, p.frequency));
            return;
        };
        let vol = self.popopo_gain(p);
        let mut points = Vec::new();
        for &t in starts {
            points.push((t, 0.));
            points.push((t + ATTACK, vol));
            points.push((t + ATTACK + p.time + p.tailtime, 0.));
        }
        let len = starts.last().map_or(0., |t| t + ATTACK + p.time + p.tailtime + 0.01);
        match crysirror_audio::carriers::shaped(&osc, RATE, len, &points, &crysirror_tasks::Cancellation::default()) {
            Ok(mono) => self.audio.out.push(crate::audio::Command::Pcm { channel: CHANNEL, frames: mono.into_iter().map(|s| [s, s]).collect() }),
            Err(e) => self.error(format!("[popopo] waveform: {e}")),
        }
    }

    fn popopo_file(&mut self, p: &Popopo) {
        let mut pm = Pm::new();
        let vol = if p.volume == "default" { String::new() } else { p.volume.clone() };
        pm.insert("volume".into(), vol);
        pm.insert("buf".into(), p.buf.clone());
        pm.insert("storage".into(), p.storage.clone());
        pm.insert("stop".into(), "true".into());
        let _ = self.exec_audio("playse", pm);
    }

    /// The text `message` starts appearing every `ch_speed` ms.
    pub fn popopo_start(&mut self, message: &str, ch_speed: u64) {
        self.popopo.active = None;
        if !self.popopo.current.enable || self.stat.is_skip || self.stat.is_nowait || ch_speed < 3 {
            return;
        }
        let name = self.charas.speaker.clone();
        let name = if name.is_empty() { "default".to_string() } else { name };
        let jname = self.charas.defs.get(&name).map(|c| c.jname.clone()).filter(|j| !j.is_empty());
        let p = self.popopo.chara.get(&name).or_else(|| jname.and_then(|j| self.popopo.chara.get(&j))).or_else(|| self.popopo.chara.get("default")).cloned().unwrap_or_else(|| self.popopo.current.clone());
        if p.kind == "none" {
            return;
        }
        self.popopo.ch_speed = ch_speed;
        if p.mode == "interval" {
            let interval = if p.interval > 0. { p.interval } else { 100. };
            let count = (message.chars().count() as f64 * ch_speed as f64 / interval).ceil() as usize;
            if p.kind == "file" {
                // `setInterval(playse)`: the first now, then every interval.
                self.popopo_file(&p);
                for i in 1..count {
                    self.popopo_timer((i as f64 * interval) as u64, p.clone());
                }
            } else {
                let starts: Vec<f64> = (0..count).map(|i| i as f64 * interval / 1000.).collect();
                self.popopo_pulses(&p, &starts);
            }
            self.popopo.active = None;
            return;
        }
        self.popopo.busy_until = 0.;
        self.popopo.active = Some(p);
    }

    /// A character became visible (`everyone` mode).
    pub fn popopo_char(&mut self, ch: char) {
        let Some(p) = self.popopo.active.clone() else { return };
        if p.noplaychars.contains(ch) {
            return;
        }
        if p.kind == "file" {
            self.popopo_file(&p);
            return;
        }
        let now = self.now as f64 / 1000.;
        if now < self.popopo.busy_until - 0.0005 {
            return;
        }
        self.popopo.busy_until = now + ATTACK + p.time + p.tailtime.max(0.01);
        self.popopo_pulses(&p, &[0.]);
    }

    /// The last character appeared.
    pub fn popopo_stop(&mut self) {
        self.popopo.active = None;
    }

    fn popopo_timer(&mut self, ms: u64, p: Popopo) {
        self.timer(ms, "popopo", vec![crate::anim::Done::Popopo(Box::new(p))]);
    }

    pub fn popopo_timer_done(&mut self, p: &Popopo) {
        self.popopo_file(p);
    }
}
