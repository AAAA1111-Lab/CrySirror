use super::*;
use std::collections::VecDeque;
use std::sync::Arc;

const MAX_LINES: usize = 256;
const MAX_BYTES: usize = 8 << 20;

struct RoomLine {
    speaker: String,
    text: String,
    voice: Option<String>,
    checkpoint: Arc<[u8]>,
}

#[derive(Default)]
pub(super) struct RoomHistory {
    lines: VecDeque<RoomLine>,
    bytes: usize,
}

impl RoomHistory {
    pub(super) fn publish(&mut self, room: &crate::room::Room) -> Result<()> {
        let page = room.page.as_ref().context("missing published room line")?;
        let checkpoint = room.checkpoint()?;
        while self.lines.len() >= MAX_LINES || self.bytes + checkpoint.len() > MAX_BYTES {
            let Some(first) = self.lines.pop_front() else {
                break;
            };
            self.bytes -= first.checkpoint.len();
        }
        self.bytes += checkpoint.len();
        self.lines.push_back(RoomLine {
            speaker: page.speaker.clone().unwrap_or_default(),
            text: page.text.clone(),
            voice: page.voice.clone(),
            checkpoint: checkpoint.into(),
        });
        Ok(())
    }

    pub(super) fn truncate(&mut self, keep: usize) {
        while self.lines.len() > keep {
            self.bytes -= self.lines.pop_back().unwrap().checkpoint.len();
        }
    }
}

impl Play {
    fn has_room_log(&self) -> bool {
        self.screen == Screen::Investigation
            || self.parent == Screen::Investigation
                && matches!(
                    self.screen,
                    Screen::Notebook
                        | Screen::Settings
                        | Screen::Save
                        | Screen::Load
                        | Screen::Backlog
                )
    }

    pub(crate) fn log_len(&self) -> usize {
        self.history.len()
            + if self.has_room_log() {
                self.room_history.lines.len()
            } else {
                0
            }
    }

    pub(crate) fn log_line<'a>(
        &'a self,
        title: &'a Title,
        index: usize,
    ) -> Option<(&'a str, &'a str, Option<&'a str>)> {
        if let Some(&id) = self.history.get(index) {
            let p = title.opening.pages.get(id)?;
            return Some((
                p.speaker.as_deref().unwrap_or(""),
                &p.text,
                p.voice.as_deref(),
            ));
        }
        let p = self
            .room_history
            .lines
            .get(index.checked_sub(self.history.len())?)?;
        Some((&p.speaker, &p.text, p.voice.as_deref()))
    }

    pub(super) fn restore_log_line(
        &mut self,
        index: usize,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
    ) -> Result<()> {
        let entry = self
            .room_history
            .lines
            .get(index)
            .context("missing investigation history line")?;
        let bytes = Arc::clone(&entry.checkpoint);
        let storage = host.storage(client)?;
        self.io = Some(pool.spawn(move |cancel| {
            cancel.check()?;
            let mut room = crate::room::Room::decode_checkpoint(&bytes)?;
            room.restore_assets(storage.as_ref())?;
            Ok(Completion::RoomHistory(index, Box::new(room)))
        })?);
        Ok(())
    }
}
