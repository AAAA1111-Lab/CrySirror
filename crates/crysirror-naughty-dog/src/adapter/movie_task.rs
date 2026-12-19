// SPDX-License-Identifier: MPL-2.0
//! Ownership of a TaskManagerPlayMovie admission and its task completion.
//! BCAS20097 7EEAB8 waits for D9D88 to retire the underlying transport;
//! a decoder EOS, audio endpoint or request to stop is not that receipt.
use crate::{
    soundtrack::{Companion, CompanionId},
    task::{Graph, Manager},
};
use crysirror_core::vm::WorldVideoNotice;

/// A concrete subnode from the current task graph, not just its movie name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Task {
    at: (usize, usize),
    address: u32,
}

impl Task {
    pub(super) fn get(graph: &Graph, at: (usize, usize), name: Option<&str>) -> Option<Self> {
        let sub = graph.nodes.get(at.0)?.subnodes.get(at.1)?;
        let Manager::PlayMovie(movie) = &sub.manager else {
            return None;
        };
        if name.is_some_and(|name| name != movie) {
            return None;
        }
        Some(Self {
            at,
            address: sub.address,
        })
    }

    pub(super) fn address(self) -> (usize, usize) {
        self.at
    }

    #[cfg(all(test, feature = "runtime"))]
    fn manager_flags(self, dc: &crate::dc::Dc) -> anyhow::Result<u32> {
        dc.mem.u32(dc.mem.u32(self.address + 0x40)? + 8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Playback(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Terminal {
    Natural,
    Skipped,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum MoviePoll {
    Wait,
    Close(CompanionId),
    Done(Task, Terminal),
    Failed(String),
}

#[derive(Debug)]
struct Media {
    name: String,
    companion: CompanionId,
    first_picture: bool,
    decoder_eof: bool,
    video_retired: bool,
    audio_retired: bool,
    skipped: bool,
    closing: Option<Result<Terminal, String>>,
}

#[derive(Debug)]
struct Active {
    task: Task,
    id: Playback,
    /// The same playback can be admitted before a task's assets are ready.
    early: bool,
    media: Option<Media>,
    failure: Option<String>,
}

#[derive(Default)]
pub(super) struct Orders {
    serial: u64,
    active: Option<Active>,
}

impl Orders {
    pub(super) fn admit(&mut self, task: Task, early: bool) -> Option<Playback> {
        if self.active.is_some() {
            return None;
        }
        self.serial = self.serial.checked_add(1)?;
        let id = Playback(self.serial);
        self.active = Some(Active {
            task,
            id,
            early,
            media: None,
            failure: None,
        });
        Some(id)
    }

    pub(super) fn enter_early(&mut self, task: Task) -> bool {
        let Some(current) = self.active.as_mut().filter(|a| a.task == task && a.early) else {
            return false;
        };
        current.early = false;
        true
    }

    pub(super) fn current(&self) -> Option<Playback> {
        self.active.as_ref().map(|a| a.id)
    }

    pub(super) fn register(&mut self, id: Playback, companion: CompanionId) -> Option<&str> {
        let owner = self
            .active
            .as_mut()
            .filter(|a| a.id == id && a.media.is_none())?;
        let media = owner.media.insert(Media {
            name: format!("nd-movie/{}", id.0),
            companion,
            first_picture: false,
            decoder_eof: false,
            video_retired: false,
            audio_retired: false,
            skipped: false,
            closing: None,
        });
        Some(&media.name)
    }

    pub(super) fn companion(&self, id: Playback) -> Option<CompanionId> {
        let media = self
            .active
            .as_ref()
            .filter(|a| a.id == id)?
            .media
            .as_ref()?;
        media.closing.is_none().then_some(media.companion)
    }

    pub(super) fn video(&self) -> Option<&str> {
        Some(&self.active.as_ref()?.media.as_ref()?.name)
    }

    pub(super) fn can_pause(&self) -> bool {
        self.active.as_ref().filter(|owner| owner.failure.is_none())
            .and_then(|owner| owner.media.as_ref()).is_some_and(|media| {
                media.first_picture && !media.skipped && !media.decoder_eof
                    && !media.video_retired && media.closing.is_none()
            })
    }

    pub(super) fn video_retired(&self) -> bool {
        self.active
            .as_ref()
            .and_then(|a| a.media.as_ref())
            .is_some_and(|m| m.video_retired)
    }

    pub(super) fn notice(&mut self, request: &str, notice: WorldVideoNotice) {
        let Some(owner) = self.active.as_mut() else {
            return;
        };
        let Some(media) = owner
            .media
            .as_mut()
            .filter(|m| m.name == request && !m.video_retired)
        else {
            return;
        };
        match notice {
            WorldVideoNotice::FirstPicture if media.closing.is_none() => media.first_picture = true,
            WorldVideoNotice::DecoderEof if media.closing.is_none() => {
                media.decoder_eof = true;
                if !media.first_picture {
                    owner
                        .failure
                        .get_or_insert("decoder EOF before any picture".into());
                }
            }
            WorldVideoNotice::DecoderFailed(message) => {
                owner
                    .failure
                    .get_or_insert(format!("movie decoder: {message}"));
            }
            WorldVideoNotice::Retired => {
                media.video_retired = true;
                if media.closing.is_none() {
                    owner
                        .failure
                        .get_or_insert("movie descriptor unexpectedly retired".into());
                }
            }
            _ => {}
        }
    }

    pub(super) fn admission_failed(&mut self, id: Playback, message: String) {
        if let Some(owner) = self.active.as_mut().filter(|a| a.id == id) {
            owner.failure.get_or_insert(message);
        }
    }

    pub(super) fn request_skip(&mut self, id: Playback) -> bool {
        let Some(owner) = self
            .active
            .as_mut()
            .filter(|a| a.id == id && a.failure.is_none())
        else {
            return false;
        };
        let Some(media) = owner
            .media
            .as_mut()
            .filter(|m| m.first_picture && m.closing.is_none())
        else {
            // D9838 rejects an opening decoder. A published first picture
            // is the host's proved late-state boundary; don't queue an
            // asynchronous skip across a pending admission.
            return false;
        };
        media.skipped = true;
        true
    }

    /// A loading movie can be skipped before its script task enters.
    /// Retire playback now, but keep the receipt for the original owner.
    pub(super) fn close_skipped_preload(&mut self) -> Option<(Playback, CompanionId)> {
        let owner = self.active.as_mut().filter(|a| a.early && a.failure.is_none())?;
        let media = owner.media.as_mut().filter(|m| m.skipped && m.closing.is_none())?;
        media.closing = Some(Ok(Terminal::Skipped));
        Some((owner.id, media.companion))
    }

    pub(super) fn companion_retired(&mut self, id: Playback, companion: CompanionId) {
        if let Some(media) = self
            .active
            .as_mut()
            .filter(|a| a.id == id)
            .and_then(|a| a.media.as_mut())
            .filter(|m| m.companion == companion && m.closing.is_some())
        {
            media.audio_retired = true;
        }
    }

    /// 7EEAB8 invokes the owning manager and 7E6108 is once-only. No
    /// receipt can finish a task whose entry hasn't happened, another
    /// movie at the same address, or a task being replaced out of band.
    pub(super) fn poll(
        &mut self,
        id: Playback,
        current: Option<Task>,
        pending_task_change: bool,
        companion: Option<(CompanionId, Companion)>,
    ) -> MoviePoll {
        let Some(owner) = self
            .active
            .as_mut()
            .filter(|a| a.id == id && !a.early && Some(a.task) == current && !pending_task_change)
        else {
            return MoviePoll::Wait;
        };
        let Some(media) = owner.media.as_mut() else {
            if let Some(message) = owner.failure.take() {
                self.active = None;
                return MoviePoll::Failed(message);
            }
            return MoviePoll::Wait;
        };
        let audio_eof = match companion.filter(|(id, _)| *id == media.companion) {
            Some((_, Companion::Eof)) => true,
            Some((_, Companion::Failed(message))) => {
                owner.failure.get_or_insert(message);
                false
            }
            _ => false,
        };
        if media.closing.is_none() {
            let reason = if let Some(message) = owner.failure.take() {
                Err(message)
            } else if media.skipped {
                Ok(Terminal::Skipped)
            } else if media.first_picture && media.decoder_eof && audio_eof {
                Ok(Terminal::Natural)
            } else {
                return MoviePoll::Wait;
            };
            media.closing = Some(reason);
            return MoviePoll::Close(media.companion);
        }
        if !media.audio_retired || !media.video_retired {
            return MoviePoll::Wait;
        }
        let task = owner.task;
        let outcome = owner
            .failure
            .take()
            .map(Err)
            .or_else(|| media.closing.take())
            .expect("closing");
        self.active = None;
        match outcome {
            Ok(terminal) => MoviePoll::Done(task, terminal),
            Err(message) => MoviePoll::Failed(message),
        }
    }

    pub(super) fn retire(&mut self) {
        self.active = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(branch: usize) -> Task {
        Task {
            at: (1, branch),
            address: 0x1234 + branch as u32,
        }
    }

    #[test]
    fn uc3_preload_skip_retires_media_without_completing_an_unentered_task() {
        let mut orders = Orders::default();
        let task = task(3);
        let id = orders.admit(task, true).unwrap();
        let voice = CompanionId(6);
        let name = orders.register(id, voice).unwrap().to_owned();
        orders.notice(&name, WorldVideoNotice::FirstPicture);
        assert_eq!(orders.close_skipped_preload(), None);
        assert!(orders.request_skip(id));
        assert_eq!(orders.close_skipped_preload(), Some((id, voice)));
        assert_eq!(orders.close_skipped_preload(), None);
        orders.companion_retired(id, voice);
        orders.notice(&name, WorldVideoNotice::Retired);
        assert_eq!(orders.poll(id, Some(task), false, None), MoviePoll::Wait);
        assert!(orders.enter_early(task));
        assert_eq!(orders.poll(id, Some(task), false, None), MoviePoll::Done(task, Terminal::Skipped));
        assert_eq!(orders.poll(id, Some(task), false, None), MoviePoll::Wait);
    }

    #[test]
    fn movie_task_simultaneous_transports_retire_before_owning_completion() {
        let mut orders = Orders::default();
        let a = task(2);
        let b = task(3);
        let id = orders.admit(a, true).unwrap();
        let voice = CompanionId(7);
        let name = orders.register(id, voice).unwrap().to_owned();
        assert!(!orders.request_skip(id), "early open is not a late skip");
        orders.notice(&name, WorldVideoNotice::FirstPicture);
        orders.notice(&name, WorldVideoNotice::DecoderEof);
        assert_eq!(
            orders.poll(id, Some(a), false, Some((voice, Companion::Eof))),
            MoviePoll::Wait
        );
        assert!(!orders.enter_early(b));
        assert!(orders.enter_early(a));
        assert_eq!(orders.poll(id, Some(b), false, None), MoviePoll::Wait);
        assert_eq!(orders.poll(id, Some(a), true, None), MoviePoll::Wait);
        assert_eq!(
            orders.poll(id, Some(a), false, Some((CompanionId(6), Companion::Eof))),
            MoviePoll::Wait
        );
        assert_eq!(
            orders.poll(id, Some(a), false, Some((voice, Companion::Live))),
            MoviePoll::Wait
        );
        assert_eq!(
            orders.poll(id, Some(a), false, Some((voice, Companion::Eof))),
            MoviePoll::Close(voice)
        );
        assert_eq!(orders.poll(id, Some(a), false, None), MoviePoll::Wait);
        orders.notice("nd-movie/22", WorldVideoNotice::Retired);
        orders.companion_retired(id, voice);
        assert_eq!(orders.poll(id, Some(a), false, None), MoviePoll::Wait);
        orders.notice(&name, WorldVideoNotice::Retired);
        assert_eq!(
            orders.poll(id, Some(a), false, None),
            MoviePoll::Done(a, Terminal::Natural)
        );
        assert_eq!(orders.poll(id, Some(a), false, None), MoviePoll::Wait);
    }

    #[test]
    fn movie_task_missing_failed_cancelled_and_same_name_replacement_are_not_eof() {
        let mut orders = Orders::default();
        let a = task(2);
        let voice = CompanionId(8);
        let missing = orders.admit(a, false).unwrap();
        orders.admission_failed(missing, "asset missing".into());
        assert!(!orders.request_skip(missing));
        assert_eq!(
            orders.poll(missing, Some(a), false, None),
            MoviePoll::Failed("asset missing".into())
        );

        let old = orders.admit(a, false).unwrap();
        let old_name = orders.register(old, voice).unwrap().to_owned();
        orders.notice(&old_name, WorldVideoNotice::FirstPicture);
        assert!(orders.request_skip(old));
        assert_eq!(
            orders.poll(old, Some(a), false, None),
            MoviePoll::Close(voice)
        );
        orders.retire();
        let current = orders.admit(a, false).unwrap();
        let fresh = CompanionId(9);
        let name = orders.register(current, fresh).unwrap().to_owned();
        assert_ne!(name, old_name);
        orders.notice(&old_name, WorldVideoNotice::DecoderEof);
        orders.notice(&old_name, WorldVideoNotice::Retired);
        orders.companion_retired(old, voice);
        orders.notice(&name, WorldVideoNotice::FirstPicture);
        assert_eq!(
            orders.poll(current, Some(a), false, Some((fresh, Companion::Eof))),
            MoviePoll::Wait
        );
        orders.notice(&name, WorldVideoNotice::DecoderFailed("read failed".into()));
        assert!(!orders.request_skip(current));
        assert_eq!(
            orders.poll(current, Some(a), false, Some((fresh, Companion::Eof))),
            MoviePoll::Close(fresh)
        );
        orders.notice(&name, WorldVideoNotice::Retired);
        assert_eq!(orders.poll(current, Some(a), false, None), MoviePoll::Wait);
        orders.companion_retired(old, fresh);
        assert_eq!(orders.poll(current, Some(a), false, None), MoviePoll::Wait);
        orders.companion_retired(current, fresh);
        assert_eq!(
            orders.poll(current, Some(a), false, None),
            MoviePoll::Failed("movie decoder: read failed".into())
        );

        let id = orders.admit(a, false).unwrap();
        let name = orders.register(id, fresh).unwrap().to_owned();
        orders.notice(&name, WorldVideoNotice::FirstPicture);
        orders.notice(&name, WorldVideoNotice::DecoderEof);
        let failed = Some((fresh, Companion::Failed("no companion".into())));
        assert_eq!(
            orders.poll(id, Some(a), false, failed),
            MoviePoll::Close(fresh)
        );
        orders.companion_retired(id, fresh);
        orders.notice(&name, WorldVideoNotice::Retired);
        assert_eq!(
            orders.poll(id, Some(a), false, None),
            MoviePoll::Failed("no companion".into())
        );

        let id = orders.admit(a, false).unwrap();
        let name = orders.register(id, fresh).unwrap().to_owned();
        orders.notice(&name, WorldVideoNotice::FirstPicture);
        assert!(orders.request_skip(id));
        assert_eq!(
            orders.poll(id, Some(a), false, Some((fresh, Companion::Pending))),
            MoviePoll::Close(fresh)
        );
        orders.companion_retired(id, fresh);
        orders.notice(&name, WorldVideoNotice::Retired);
        assert_eq!(
            orders.poll(id, Some(a), false, None),
            MoviePoll::Done(a, Terminal::Skipped)
        );
    }
}

#[cfg(all(test, feature = "runtime"))]
#[test]
#[ignore = "requires installed BCAS20097 tasks.bin; transport receipts are offline controls, no media"]
fn installed_movie_task_orders_pin_original_intro_and_dagger_owners() -> anyhow::Result<()> {
    use crate::adapter::{Stage, tests::installed_archive};
    use crate::dc::sid;
    let installed = installed_archive("p604-movie-task", "dc1.psarc")?;
    let mut stage = Stage::default();
    let mut game = crate::game::Game::boot(&installed, &mut stage)?;
    let intro = game.select("movie-intro-cliffhanger")?;
    let dagger = game
        .rt
        .inner
        .tasks
        .find(sid("movie-wrk-find-dagger"))
        .unwrap();
    let i = Task::get(&game.rt.inner.tasks, intro, Some("intro-cliffhanger")).unwrap();
    let d = Task::get(&game.rt.inner.tasks, dagger, Some("wrk-find-dagger")).unwrap();
    let module = game.rt.dc.module(sid("tasks")).unwrap().base;
    assert_eq!((i.address - module, d.address - module), (0x7168, 0x71b4));
    assert_eq!(
        (i.manager_flags(&game.rt.dc)?, d.manager_flags(&game.rt.dc)?),
        (1, 1)
    );
    assert!(Task::get(&game.rt.inner.tasks, intro, Some("wrk-find-dagger")).is_none());
    assert!(
        game.rt.inner.tasks.nodes[dagger.0].subnodes[dagger.1]
            .on_end
            .is_some()
    );
    let mut owner = Orders::default();
    let status =
        |rt: &crate::ss::Runtime, task: Task| rt.dc.mem.u32(rt.dc.mem.u32(task.address + 0x1c)?);
    for (serial, (name, at, task)) in [
        ("movie-intro-cliffhanger", intro, i),
        ("movie-wrk-find-dagger", dagger, d),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(game.select(name)?, at);
        let id = owner.admit(task, serial == 0).unwrap();
        let voice = CompanionId(serial as u64 + 1);
        let label = owner.register(id, voice).unwrap().to_owned();
        owner.notice(&label, WorldVideoNotice::FirstPicture);
        owner.notice(&label, WorldVideoNotice::DecoderEof);
        let eof = || Some((voice, Companion::Eof));
        if serial == 0 {
            assert_eq!(owner.poll(id, Some(task), false, eof()), MoviePoll::Wait);
            assert!(owner.enter_early(task));
        }
        assert_ne!(status(&game.rt, task)?, 3);
        assert_eq!(owner.poll(id, Some(task), true, eof()), MoviePoll::Wait);
        assert_eq!(
            owner.poll(id, Some(task), false, eof()),
            MoviePoll::Close(voice)
        );
        owner.notice(&label, WorldVideoNotice::Retired);
        assert_eq!(owner.poll(id, Some(task), false, None), MoviePoll::Wait);
        owner.companion_retired(id, voice);
        assert_eq!(
            owner.poll(id, Some(task), false, None),
            MoviePoll::Done(task, Terminal::Natural)
        );
        game.rt.finish_task(&mut stage, at, true)?;
        assert_eq!(status(&game.rt, task)?, 3);
        assert_eq!(owner.poll(id, Some(task), false, None), MoviePoll::Wait);
    }
    Ok(())
}
