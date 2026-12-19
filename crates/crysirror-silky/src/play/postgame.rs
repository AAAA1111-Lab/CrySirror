//! Return to the reviewed MAIN title controller after the final story grants
//! and read markers have been acknowledged by client-scoped storage.
use super::*;
use crate::room::Wait;

impl Play {
    pub(super) fn persist_progress(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        facts: Vec<Fact>,
    ) -> Result<()> {
        ensure!(self.io.is_none(), "overlapping Silky progress write");
        let storage = host.storage(client)?;
        self.io = Some(pool.spawn(move |cancel| {
            for &fact in &facts {
                cancel.check()?;
                fact.store(storage.as_ref())?;
            }
            Ok(Completion::Progress(facts))
        })?);
        Ok(())
    }

    pub(super) fn commit_ending(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        article: usize,
    ) -> Result<()> {
        if self.read_task.is_some() || self.read_dirty {
            return Ok(());
        }
        ensure!(self.io.is_none(), "overlapping Silky title handoff");
        let storage = host.storage(client)?;
        self.io = Some(pool.spawn(move |cancel| {
            cancel.check()?;
            Fact::Ending(article).store(storage.as_ref())?;
            Ok(Completion::ReturnTitle(article))
        })?);
        Ok(())
    }

    pub(super) fn finish_ending(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        article: usize,
        now: u64,
    ) -> Result<()> {
        ensure!(
            self.screen == Screen::Investigation
                && self
                    .room
                    .as_ref()
                    .is_some_and(|room| room.wait == Wait::ReturnTitle(article)),
            "stale Silky ending acknowledgement"
        );
        self.progress.accept(Fact::Ending(article));
        if self.movie_surface.is_some() {
            host.media_request(
                client,
                crysirror_core::service::MediaRequest::Remove { id: room_movie::ID },
            )?;
            self.movie_surface = None;
        }
        self.movie_visible = false;
        self.portrait.release(host, client)?;
        self.previous_portrait.release(host, client)?;
        self.portrait = Default::default();
        self.previous_portrait = crate::portrait::Portrait::alternate_plane();
        // The regular end-of-tick update removes both sets of Puppet layers,
        // replaces the display list, then retires rule masks and image leases.
        self.message_faces.invalidate();
        self.room_cg.invalidate();
        self.soot_overlay.clear();
        self.soot_seeds = Default::default();
        self.reset_story(now);
        Ok(())
    }

    fn reset_story(&mut self, now: u64) {
        self.room = None;
        self.room_pair_pc = None;
        self.notebook = Default::default();
        self.notebook_hint_step = 0;
        self.room_notices.clear();
        self.recall_menu = None;
        self.recall_pages.clear();
        self.recall_choices.clear();
        self.recall_dismissals.clear();
        self.recall_ramp = None;
        self.recall_at = 0;
        self.recall_boundary = None;
        self.previous_recall_page = None;
        self.new_speech = None;
        self.message_clock = Default::default();
        self.voice_repeat = false;
        self.history.clear();
        self.room_history.truncate(0);
        self.log_end = 0;
        self.page = 0;
        self.visible = 0;
        self.parent = Screen::Title;
        self.goto(Screen::Title, now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_handoff_retires_story_state_and_keeps_permanent_progress() {
        let mut play = Play {
            screen: Screen::Investigation,
            parent: Screen::Investigation,
            page: 82,
            visible: 20,
            history: vec![81, 82],
            quick: vec![slots::quick::Entry::Opening(3)],
            forward: Forward::All,
            voice_repeat: true,
            message_press_pending: true,
            new_speech: Some(SpeechStart::Restored),
            room_pair_pc: Some(10),
            ..Default::default()
        };
        play.progress.accept(Fact::Ending(1932));
        play.reset_story(1000);
        assert_eq!(play.screen, Screen::Title);
        assert!(
            play.history.is_empty() && play.new_speech.is_none() && play.room_pair_pc.is_none()
        );
        assert!(!play.voice_repeat && !play.message_press_pending);
        assert_eq!(play.forward, Forward::Manual);
        assert_eq!((play.page, play.visible), (0, 0));
        play.start(1100);
        assert_eq!(play.screen, Screen::Card(0));
        assert_eq!(play.quick, [slots::quick::Entry::Opening(3)]);
        assert_eq!([3007, 1932, 1935].map(|i| play.progress.byte(i)), [1, 2, 0]);
    }
}
