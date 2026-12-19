// SPDX-License-Identifier: MPL-2.0
//! Dialogue script natives (`say`, `wait-say`, `stop-speaking`,
//! `is-speaking`, `say-pre-roll`); see `crate::vox`.
use super::{Ctx, Wait};
use crate::dc::{Dc, sid};
use crate::script::{MAX_ARGS, Status};
use crate::vox::SpeechStart;
use anyhow::Result;

type Reply = Option<(u32, Status)>;

impl Ctx<'_> {
    fn speaker(&self, name: u32) -> u32 {
        let name = if name == sid("self") { self.proc.map_or(name, |p| self.inner.procs[p].name) } else { name };
        self.inner.process(name).and_then(|p| self.inner.procs[p].spawner).unwrap_or(name)
    }

    pub(super) fn sound_native(&mut self, dc: &mut Dc, name: &str, a: &[u32; MAX_ARGS], n: usize) -> Result<Reply> {
        let ok = |v: u32| Ok(Some((v, Status::Continue)));
        match name {
            // (say object vox [distance] [distance] …): the object's vox
            // controller plays the line (`sub_14E790`, event 0x13011B9C);
            // 1 when it plays. (wait-say …) also waits for it to end, or one
            // second when nothing played (`sub_14EBD8`).
            "say" | "wait-say" => {
                let wait = name == "wait-say";
                if wait && self.proc.is_none() {
                    return ok(0);
                }
                let start = if n <= 1 {
                    self.inner.error("say: Expected at least two arguments (object-name vox-name).".into());
                    SpeechStart::Unavailable
                } else if a[0] == 0 {
                    self.inner.error("say: NULL or empty object name.".into());
                    SpeechStart::Unavailable
                } else if a[1] == 0 {
                    self.inner.error("say: NULL or empty vox name.".into());
                    SpeechStart::Unavailable
                } else {
                    let who = self.speaker(a[0]);
                    if self.world.locator(who).is_none() {
                        self.inner.error(format!("say: Could not find object {who:#010x}."));
                        SpeechStart::Unavailable
                    } else if self.inner.game.muted.iter().any(|(o, until)| *o == who && *until > self.world.now()) {
                        // Muted by `shut-up`.
                        SpeechStart::Unavailable
                    } else {
                        if wait {
                            self.world.start_wait_speech(who, a[1])
                        } else if self.world.say(who, a[1]) {
                            SpeechStart::Legacy
                        } else {
                            SpeechStart::Unavailable
                        }
                    }
                };
                if !wait {
                    return ok(u32::from(!matches!(start, SpeechStart::Unavailable)));
                }
                let deadline = self.world.now() + 1.;
                let did_submit = !matches!(start, SpeechStart::Unavailable);
                let w = match start {
                    SpeechStart::Unavailable => {
                        self.inner.error(format!("WARNING: Vox {:#010x} did not play -- waiting one second to simulate time passing...", if n > 1 { a[1] } else { 0 }));
                        Wait::Until(deadline)
                    }
                    SpeechStart::Legacy => Wait::Speech(self.speaker(a[0])),
                    SpeechStart::Receipt(receipt) => Wait::SpeechReceipt(receipt, deadline),
                };
                let (_, status) = self.suspend(w);
                Ok(Some((u32::from(did_submit), status)))
            }
            "stop-speaking" | "is-speaking" => {
                if n == 0 {
                    self.inner.error(format!("{name}: Expected one argument (object-name symbol)"));
                    return ok(0);
                }
                if a[0] == 0 {
                    self.inner.error(format!("{name}: NULL or empty object name"));
                    return ok(0);
                }
                let who = self.speaker(a[0]);
                if self.world.locator(who).is_none() {
                    self.inner.error(format!("{name}: Unable to find object {who:#010x}"));
                    return ok(0);
                }
                if name == "is-speaking" {
                    return ok(u32::from(self.world.script_is_speaking(who)));
                }
                self.world.stop_speaking(who);
                ok(1)
            }
            // (say-pre-roll spawner vox): request the line ahead (0x32B5A8),
            // without starting playback or changing the speaker's wait state.
            "say-pre-roll" => {
                if n != 2 {
                    self.inner.error("say-pre-roll: Expected two arguments (spawner vox-id)".into());
                    return ok(0);
                }
                self.world.preroll_speech(self.speaker(a[0]), a[1]);
                ok(1)
            }
            // UC1 0x186538 -> 0x186030 reads argv[0] as a C string
            // (0x1860b0..0x1860c8) and returns boolean 1 after dispatch
            // (0x186280), not a sequels-style sound process handle.
            // Mode zero passes its optional volume through the same
            // 186180/1861b4 "vol" property as the positioned modes.
            "play-sound" if dc.uc1 => {
                if n == 0 || a[0] == 0 { return ok(0); }
                let sample = dc.mem.cstr(a[0])?;
                if sample.is_empty() { return ok(0); }
                let db = if n > 1 { f32::from_bits(a[1]) } else { 0. };
                let pitch = if n > 2 { f32::from_bits(a[2]) } else { 0. };
                if db.is_finite() && pitch.is_finite() {
                    self.world.play_uc1_sound(&sample, uc1_volume(db), pitch);
                }
                ok(1)
            }
            // BCUS98103 1864a8 -> 186030(mode 2) passes three
            // literal strings. 186390/18639c add "joint" (not the
            // attached-mode property), and a1e20..a1fe0 converts
            // the optional "vol" from dB, not a signed linear gain.
            "play-sound-at-joint" if dc.uc1 => {
                if n < 3 || a[0] == 0 || a[1] == 0 { return ok(0); }
                let sample = dc.mem.cstr(a[0])?;
                let object = self.speaker(sid(&dc.mem.cstr(a[1])?));
                if sample.is_empty() || !self.world.object_spawned(object) { return ok(0); }
                let at = if a[2] == 0 { self.world.locator(object) } else {
                    let joint = dc.mem.cstr(a[2])?;
                    if joint.is_empty() { self.world.locator(object) }
                    else { self.world.joint_locator(object, sid(&joint)) }
                };
                let Some((position, _)) = at else { return ok(0); };
                let db = if n > 3 { f32::from_bits(a[3]) } else { 0. };
                let pitch = if n > 4 { f32::from_bits(a[4]) } else { 0. };
                if !db.is_finite() || !pitch.is_finite() { return ok(0); }
                self.world.play_uc1_positioned_sound(&sample, position, uc1_volume(db), pitch);
                ok(1)
            }
            // (play-sound name [volume 1] [pitch 0]),
            // (play-sound-at-position name point [volume] [pitch]),
            // (play-sound-at-joint name object joint [volume] [pitch]): a
            // sound process (`sub_138650`); its id, 0 when none started.
            "play-sound" | "play-sound-at-position" | "play-sound-at-joint" => {
                let (at, first) = match name {
                    "play-sound" => (Some(SoundAt::Listener), 1),
                    "play-sound-at-position" => {
                        let at = (n > 1 && a[1] != 0).then(|| -> Result<_> { Ok(SoundAt::Point([dc.mem.f32(a[1])?, dc.mem.f32(a[1] + 4)?, dc.mem.f32(a[1] + 8)?])) }).transpose()?;
                        (at, 2)
                    }
                    _ => {
                        let object = self.speaker(if n > 1 { a[1] } else { sid("self") });
                        let joint = if n > 2 { a[2] } else { 0 };
                        if n > 0 && self.world.locator(object).is_none() {
                            self.inner.error(format!("play-sound-at-joint: Object {object:#010x} was not found, or is not a ProcessGameObject."));
                            return ok(0);
                        }
                        (Some(SoundAt::Joint { object, joint }), 3)
                    }
                };
                let id = if n > 0 { a[0] } else { 0 };
                let (Some(at), true) = (at, id != 0) else {
                    self.inner.error(format!("{name}: Expected (sound-name string) …"));
                    return ok(0);
                };
                let volume = if n > first { f32::from_bits(a[first]) } else { 1. };
                let pitch = if n > first + 1 { f32::from_bits(a[first + 1]) } else { 0. };
                ok(self.world.play_sound(id, at, volume, pitch))
            }
            // (stop-sound id): the sound process ends (`sub_7092F0`,
            // `sub_7095F0`).
            "stop-sound" => {
                if n == 0 || a[0] == 0 {
                    self.inner.error("stop-sound: Invalid sound-id".into());
                    return ok(0);
                }
                self.world.stop_sound(a[0]);
                ok(0)
            }
            // (cache-sound-stream name slot): prefetch a stream
            // (`sub_2FA2E0`); streams are read when played here.
            "cache-sound-stream" => ok(0),
            // (sync-audio-meta-data) / (sync-vox-meta-data): reload the
            // audio and vox tables after a module load (`sub_3037B8`,
            // `sub_32FD08`); the tables load with the game here.
            "sync-audio-meta-data" | "sync-vox-meta-data" => ok(0),
            // (set-mixer-override mixer): the named mixer snapshot
            // (`sub_2F04B8`).
            "set-mixer-override" => {
                if n > 0 {
                    self.world.set_mixer(a[0]);
                }
                ok(0)
            }
            _ => Ok(None),
        }
    }
}

/// Native a1f84..a1fd0 emits silence at and below -120 dB and
/// evaluates powf(10, min(dB, 0) * 0.05) above it.
pub(crate) fn uc1_volume(db: f32) -> f32 {
    if db <= -120. { 0. } else { 10_f32.powf(db.min(0.) * 0.05) }
}

#[test]
fn uc1_sound_volume_distinguishes_signed_decibels_from_linear_gain() {
    assert!((uc1_volume(-1.) - 0.891_250_9).abs() < 1e-7);
    assert_eq!(uc1_volume(-120.), 0.);
    assert_eq!(uc1_volume(-121.), 0.);
    assert!(uc1_volume(-119.99) > 0.);
    assert_eq!(uc1_volume(1.), 1.);
}

/// Where a sound plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundAt {
    /// Unpositioned (stereo).
    Listener,
    Point([f32; 3]),
    Joint { object: u32, joint: u32 },
}
