// SPDX-License-Identifier: MPL-2.0
//! `SimpleAudioEngine` (all releases) and the 3.x `experimental::AudioEngine`
//! state, as channel commands the adapter plays through the host audio
//! service. Background music is channel 1; each effect gets its own
//! channel from a ring of 31 (`playEffect` returns its sound id).
use super::Runtime;
use anyhow::{Context, Result};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Play { channel: u32, file: String, looping: bool, gain: f32, pan: f32 },
    Stop { channel: u32 },
    Pause { channel: u32, paused: bool },
    Gain { channel: u32, gain: f32 },
}

pub const MUSIC: u32 = 1;
const EFFECTS: u32 = 31;

#[derive(Default)]
pub struct Audio {
    pub music: Option<String>,
    pub music_paused: bool,
    pub music_volume: f32,
    pub effects_volume: f32,
    next: u32,
    /// Effect sound id -> channel, with its own volume.
    pub effects: std::collections::BTreeMap<u32, (u32, f32)>,
    /// Channels the host reported as finished.
    pub finished: std::collections::BTreeSet<u32>,
    /// `AudioEngine::setFinishCallback` handlers by audio id.
    pub finish_handlers: std::collections::BTreeMap<u32, u64>,
    initialized: bool,
}

impl Audio {
    fn init(&mut self) {
        if !self.initialized {
            self.initialized = true;
            self.music_volume = 1.;
            self.effects_volume = 1.;
        }
    }
}

impl Runtime {
    fn audio_file(&mut self, name: &str) -> Result<String> {
        self.files.resolve(name).with_context(|| format!("cocos2d audio file not found: {name}"))
    }

    pub fn play_music(&mut self, name: &str, looping: bool) -> Result<()> {
        self.audio.init();
        let file = self.audio_file(name)?;
        self.audio.music = Some(file.clone());
        self.audio.music_paused = false;
        let gain = self.audio.music_volume;
        self.out.audio.push(Command::Play { channel: MUSIC, file, looping, gain, pan: 0.5 });
        Ok(())
    }
    pub fn stop_music(&mut self) {
        self.audio.music = None;
        self.out.audio.push(Command::Stop { channel: MUSIC });
    }
    pub fn pause_music(&mut self, paused: bool) {
        if self.audio.music.is_some() {
            self.audio.music_paused = paused;
            self.out.audio.push(Command::Pause { channel: MUSIC, paused });
        }
    }
    pub fn music_playing(&self) -> bool {
        self.audio.music.is_some() && !self.audio.music_paused && !self.audio.finished.contains(&MUSIC)
    }
    pub fn set_music_volume(&mut self, v: f32) {
        self.audio.init();
        self.audio.music_volume = v.clamp(0., 1.);
        self.out.audio.push(Command::Gain { channel: MUSIC, gain: self.audio.music_volume });
    }

    /// `playEffect(file, loop, pitch, pan, gain)`: the sound id.
    pub fn play_effect(&mut self, name: &str, looping: bool, pan: f32, gain: f32) -> Result<u32> {
        self.audio.init();
        let file = self.audio_file(name)?;
        self.audio.next = self.audio.next % EFFECTS + 1;
        let channel = 1 + self.audio.next;
        self.audio.effects.retain(|_, (c, _)| *c != channel);
        let id = self.audio.next + (self.frame_count as u32 % 1000) * 100;
        self.audio.effects.insert(id, (channel, gain));
        self.audio.finished.remove(&channel);
        let gain = gain * self.audio.effects_volume;
        self.out.audio.push(Command::Play { channel, file, looping, gain, pan: ((pan + 1.) / 2.).clamp(0., 1.) });
        Ok(id)
    }
    pub fn effect_command(&mut self, id: Option<u32>, op: &str) {
        let targets: Vec<u32> = match id {
            Some(i) => self.audio.effects.get(&i).map(|e| e.0).into_iter().collect(),
            None => self.audio.effects.values().map(|e| e.0).collect(),
        };
        for channel in targets {
            self.out.audio.push(match op {
                "stop" => Command::Stop { channel },
                "pause" => Command::Pause { channel, paused: true },
                _ => Command::Pause { channel, paused: false },
            });
        }
        if op == "stop" {
            match id {
                Some(i) => {
                    self.audio.effects.remove(&i);
                }
                None => self.audio.effects.clear(),
            }
        }
    }
    pub fn set_effects_volume(&mut self, v: f32) {
        self.audio.init();
        self.audio.effects_volume = v.clamp(0., 1.);
        let cmds: Vec<Command> = self.audio.effects.values().map(|(c, g)| Command::Gain { channel: *c, gain: g * self.audio.effects_volume }).collect();
        self.out.audio.extend(cmds);
    }
}
