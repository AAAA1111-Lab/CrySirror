// SPDX-License-Identifier: MPL-2.0
//! *Ever17* as its own program presents it: the machine runs `startup.scr` with the
//! program's routines ([`Machine::program`]), a [`Compositor`] keeps the surfaces'
//! pixels, and every frame is the program's 800x600 back buffer.
//!
//! A frame follows `0x40de50`: the buttons go to the machine ([`Machine::input_frame`]),
//! the threads run one tick, and `0x4282e0` draws the thread pictures. Sound and movies
//! go out as the [`Request`]s of [`crate::player`].

use crate::{
    compose::Compositor,
    machine::{Event, Machine, Stop},
    player::{Library, Request},
    profile::Profile,
};
use anyhow::{Result, bail};

/// The program's frames per second.
const FRAMES_PER_SECOND: u64 = 60;
/// Instructions the thread in front may run in one go.
const BUDGET: usize = 10_000;

pub struct ProgramPlayer<L> {
    pub machine: Machine,
    pub library: L,
    compositor: Compositor,
    requests: Vec<Request>,
    /// Milliseconds of the last update, and the frames run up to then.
    now: u64,
    frames: u64,
    /// Ticks the thread in front still waits.
    wait: i32,
    movie: bool,
    ended: bool,
    /// Whether the picture changed since [`ProgramPlayer::take_picture`].
    changed: bool,
}

impl<L: Library> ProgramPlayer<L> {
    pub fn new(profile: &'static Profile, library: L, seed: u64) -> Result<Self> {
        let machine = Machine::program(profile, &library, seed)?;
        let mut compositor = Compositor::default();
        compositor.start(&library)?;
        Ok(Self {
            machine,
            library,
            compositor,
            requests: Vec::new(),
            now: 0,
            frames: 0,
            wait: 0,
            movie: false,
            ended: false,
            changed: true,
        })
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// What the compositor could not draw so far.
    pub fn left_out(&self) -> &[String] {
        &self.compositor.left_out
    }

    pub fn movie_done(&mut self) {
        self.movie = false;
    }

    /// The screen as opaque RGBA when it changed since the last call.
    pub fn take_picture(&mut self) -> Option<Vec<u8>> {
        std::mem::take(&mut self.changed).then(|| self.compositor.rgba())
    }

    /// The screen as `0x00RRGGBB` words.
    pub fn screen(&self) -> &[u32] {
        self.compositor.screen()
    }

    /// Runs the frames due by `now` (milliseconds from any start); after a long gap at
    /// most a second of them. `keys` are the buttons held in the program's bits (see
    /// [`Machine::input_frame`]) and `mouse` the pointer on the 800x600 screen.
    pub fn update(&mut self, now: u64, keys: u32, mouse: Option<[i32; 2]>) -> Result<()> {
        let due = |now: u64| now * FRAMES_PER_SECOND / 1000;
        let passed = due(now.max(self.now)) - due(self.now);
        self.now = self.now.max(now);
        for _ in 0..passed.min(FRAMES_PER_SECOND) {
            if self.movie || self.ended {
                break;
            }
            self.frame(keys, mouse)?;
        }
        Ok(())
    }

    /// One frame of `0x40de50`.
    pub fn frame(&mut self, keys: u32, mouse: Option<[i32; 2]>) -> Result<()> {
        self.frames += 1;
        self.machine.now = self.frames * 1000 / FRAMES_PER_SECOND;
        self.machine.input_frame(keys, mouse);
        if self.machine.tick(&self.library)? {
            self.wait = 0;
        }
        self.wait -= 1;
        for _ in 0..100 {
            if self.wait > 0 || self.movie {
                break;
            }
            match self.machine.run(&self.library, BUDGET)? {
                Stop::Delay(ticks) => self.wait = ticks,
                Stop::Budget => self.wait = 1,
                Stop::Movie(name) => {
                    self.movie = true;
                    self.requests.push(Request::Movie(name));
                }
                Stop::End => {
                    self.ended = true;
                    self.requests.push(Request::Quit);
                    break;
                }
                stop @ (Stop::Text | Stop::Pause(_) | Stop::Choice) => {
                    // The program shows text and choices with its own routines.
                    bail!("KID program stopped for {stop:?}, which it draws itself")
                }
                Stop::Scene { .. } | Stop::Pan { .. } => {}
            }
        }
        self.events()?;
        let sprites = self.machine.sprites(false);
        self.compositor.compose(&sprites)?;
        self.changed = true;
        Ok(())
    }

    fn events(&mut self) -> Result<()> {
        for event in self.machine.take_events() {
            let gain = |volume: i32| volume.clamp(0, 100) as f32 / 100.0;
            self.requests.push(match event {
                Event::Surface(op) => {
                    self.compositor.apply(&op, &self.library)?;
                    continue;
                }
                Event::Music { track, volume } => Request::Music {
                    track,
                    gain: gain(volume),
                },
                Event::MusicStop => Request::StopMusic,
                Event::Sound {
                    name,
                    volume,
                    looping,
                } => Request::Sound {
                    name,
                    gain: gain(volume),
                    looping,
                },
                Event::SoundStop => Request::StopSound,
                Event::Voice(name) => Request::Voice { name, gain: 1.0 },
                Event::VoiceStop => Request::StopVoice,
                // The program draws its effects through thread pictures, and its
                // wallpaper menu reads the unlocks itself.
                Event::Effect(_) | Event::EffectStop | Event::Wallpaper(_) => continue,
            });
        }
        Ok(())
    }
}
