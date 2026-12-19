//! Static recollections have no Group 48 stream. Run the same MES VM, library
//! and room services on the loading worker, keeping the timed commands between
//! messages for the presentation owner. Progress writes stay in the detached VM.
use super::*;
use crate::{dynamic_cg::Segment, motion::EffectClock, sound::Sound};
use crysirror_core::{service::HostServices, state::ClientId};
use std::collections::VecDeque;

#[derive(Debug)]
enum Cue {
    Music(MusicCommand),
    Play(u8, String),
    Stop(u8, u32),
    Cover {
        image: String,
        rgb: u32,
        reveal: bool,
        steps: u32,
    },
    Hold {
        image: String,
        rgb: Option<u32>,
        ms: u32,
    },
}

#[derive(Default)]
pub(crate) struct Stills {
    before: BTreeMap<usize, VecDeque<Cue>>,
    active: VecDeque<Cue>,
    clock: EffectClock,
    step: u32,
    start: Option<u64>,
}

pub(crate) fn project(script: &Module, library: &Library) -> Result<Segment> {
    let mut room = Room::new_at(
        script,
        &crate::story::Scene {
            background: "silky/layer/SCENEMODE_BG.AKB".into(),
            ..Default::default()
        },
        0,
    );
    room.detached_recall = true;
    room.drive(script, library)?;
    let mut pages = Vec::new();
    let mut stills = Stills::default();
    // Only admit a bounded linear collection of messages and interstitials.
    for _ in 0..8192 {
        let queue = stills.before.entry(pages.len()).or_default();
        queue.extend(room.music_commands.drain(..).map(Cue::Music));
        ensure!(
            room.background_voices.is_empty(),
            "unsupported ambient voice in static recall"
        );
        let mut answer = None;
        match &mut room.wait {
            Wait::Dispatch => {
                ensure!(
                    !pages.is_empty() && script.label(pages.len()).is_err(),
                    "incomplete static recollection"
                );
                return Ok(Segment {
                    pages,
                    stills,
                    boundary: None,
                    choices: Default::default(),
                    dismissals: Default::default(),
                });
            }
            Wait::Message => {
                ensure!(
                    room.label() == Some(pages.len() as i32),
                    "nonlinear static recall"
                );
                let mut page = room.page.take().context("missing static recall message")?;
                ensure!(
                    page.scene.portrait.is_none() && room.cover.is_none(),
                    "incomplete static scene"
                );
                page.pc = script.label(pages.len())?;
                pages.push(page);
            }
            Wait::Cover {
                rgb,
                reveal,
                steps,
                step,
                rule: None,
            } => {
                queue.push_back(Cue::Cover {
                    image: room.scene.background.clone(),
                    rgb: *rgb,
                    reveal: *reveal,
                    steps: *steps,
                });
                *step = *steps;
            }
            Wait::Delay(ms) => queue.push_back(Cue::Hold {
                image: room.scene.background.clone(),
                rgb: room.cover,
                ms: *ms,
            }),
            Wait::PlayEffect { lane, path } => queue.push_back(Cue::Play(*lane, path.clone())),
            Wait::StopEffect { lane, fade_steps } => {
                queue.push_back(Cue::Stop(*lane, fade_steps.unwrap_or(0)))
            }
            // SCMODE clears /Config/AutoRead before dispatch. The menu's own
            // skip and auto controls operate on the resulting pages.
            Wait::AutoRead => answer = Some(0),
            Wait::ClearStandingCache if room.scene.portrait.is_none() => {}
            Wait::Frame | Wait::InputFrame => queue.push_back(Cue::Hold {
                image: room.scene.background.clone(),
                rgb: room.cover,
                ms: 0,
            }),
            other => bail!(
                "unsupported static recall wait at {:#x}: {other:?}",
                room.vm.pc
            ),
        }
        room.reply(script, library, answer)?;
    }
    bail!("static recollection exceeds event budget")
}

impl Stills {
    pub(crate) fn begin(&mut self, index: usize) -> bool {
        self.active = self.before.remove(&index).unwrap_or_default();
        self.playing()
    }

    pub(crate) fn playing(&self) -> bool {
        !self.active.is_empty()
    }

    pub(crate) fn display(&self) -> Option<(&str, Option<[u8; 4]>)> {
        let (image, color, alpha) = match self.active.front()? {
            Cue::Cover {
                image,
                rgb,
                reveal,
                steps,
            } => {
                let level = (255 * u64::from(self.step) / u64::from(*steps)) as u8;
                (image, Some(*rgb), if *reveal { 255 - level } else { level })
            }
            Cue::Hold { image, rgb, .. } => (image, *rgb, 255),
            _ => return None,
        };
        Some((
            image,
            color.map(|rgb| {
                let [_, r, g, b] = rgb.to_be_bytes();
                [r, g, b, alpha]
            }),
        ))
    }

    pub(crate) fn advance(
        &mut self,
        sound: &mut Sound,
        host: &mut dyn HostServices,
        client: ClientId,
        skip: bool,
    ) -> Result<()> {
        while let Some(cue) = self.active.front() {
            match cue {
                Cue::Music(command) => sound.room_music(host, client, *command)?,
                Cue::Play(lane, path) => sound.room_effect(host, client, *lane, path)?,
                Cue::Stop(lane, steps) => sound.stop_room_effect(host, client, *lane, *steps)?,
                Cue::Cover { steps, .. } if !skip && self.step < *steps => {
                    self.step =
                        self.clock
                            .advance(host.presentation_time_ms(), self.step, *steps, false);
                    return Ok(());
                }
                Cue::Hold { ms, .. } if !skip => {
                    let now = host.now_ms();
                    if self
                        .start
                        .is_none_or(|start| now.saturating_sub(start) < u64::from(*ms))
                    {
                        self.start.get_or_insert(now);
                        return Ok(());
                    }
                }
                Cue::Cover { .. } | Cue::Hold { .. } => {}
            }
            self.active.pop_front();
            self.step = 0;
            self.start = None;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn check_installed(&self) {
        let mut hits = Vec::new();
        for (&index, queue) in &self.before {
            for cue in queue {
                if let Cue::Hold {
                    ms: 30,
                    rgb: Some(0xffffff),
                    ..
                } = cue
                {
                    hits.push(index);
                }
            }
        }
        assert_eq!(hits, [34, 66, 90, 100, 105, 109]);
        assert!(
            self.before[&132]
                .iter()
                .any(|cue| matches!(cue, Cue::Music(MusicCommand::FadeOut(60))))
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::room::tests::message_services::call;
    use crysirror_core::{
        Result as HostResult, path::VfsPath, service::FileSystem, state::Command,
    };

    struct Host(u64);

    impl FileSystem for Host {
        fn read(&mut self, _: ClientId, _: &VfsPath) -> HostResult<Vec<u8>> {
            unreachable!()
        }
        fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> HostResult<()> {
            unreachable!()
        }
    }

    impl HostServices for Host {
        fn now_ms(&self) -> u64 {
            self.0
        }
        fn submit(&mut self, _: ClientId, _: &[Command]) -> HostResult<()> {
            unreachable!()
        }
    }

    pub(crate) fn fixture() -> Result<(Module, Library)> {
        let mut body = Vec::new();
        body.extend(b"\x33first.akb\0");
        call(&mut body, &[0, 12, 29]);
        call(&mut body, &[2, 12, 29]);
        let first = body.len() as u32;
        body.extend(b"\x19\0\0\0\0\x0bFirst\0");
        call(&mut body, &[3, 22]);
        call(&mut body, &[0, 0xabcdef, 0, 20]);
        call(&mut body, &[30, 0, 26]);
        body.extend(b"\x33second.akb\0");
        call(&mut body, &[0, 12, 29]);
        call(&mut body, &[2, 12, 29]);
        call(&mut body, &[16, 1, 20]);
        let second = body.len() as u32;
        body.extend(b"\x19\0\0\0\x01\x0bSecond\0");
        call(&mut body, &[3, 22]);
        call(&mut body, &[16, 0, 0, 20]);
        body.push(0);
        let mut script: Vec<_> = [2, 0, first, second]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        script.extend(body);
        Ok((
            Module::parse("TEST.MES", script)?,
            Library::load(Module::parse("EMPTY.LIB", vec![0; 9])?)?,
        ))
    }

    #[test]
    fn static_recall_keeps_the_covered_hold_separate_from_the_reveal_and_outro() -> Result<()> {
        let (script, library) = fixture()?;
        let mut segment = project(&script, &library)?;
        assert_eq!(segment.pages.len(), 2);
        assert_eq!(segment.pages[0].scene.background, "silky/layer/FIRST.AKB");
        assert_eq!(segment.pages[1].scene.background, "silky/layer/SECOND.AKB");
        let mut sound = Sound::default();
        let track = &mut segment.stills;
        let id = ClientId(1);
        assert!(!track.begin(0));
        assert!(track.begin(1));
        for time in [100, 128, 129] {
            track.advance(&mut sound, &mut Host(time), id, false)?;
            assert_eq!(
                track.display(),
                Some(("silky/layer/FIRST.AKB", Some([171, 205, 239, 255])))
            );
        }
        for (time, alpha) in [(130, 240), (131, 240), (380, 0)] {
            track.advance(&mut sound, &mut Host(time), id, false)?;
            assert_eq!(
                track.display(),
                Some(("silky/layer/SECOND.AKB", Some([171, 205, 239, alpha])))
            );
        }
        track.advance(&mut sound, &mut Host(381), id, false)?;
        assert!(!track.playing());
        assert!(track.begin(2));
        track.advance(&mut sound, &mut Host(400), id, true)?;
        assert!(!track.playing() && !track.begin(2));
        Ok(())
    }
}
