//! ACTSELECT and ITEMSELECT use the same eight footer commands. NOTEBOOK
//! has its own six-entry strip, where 0xf05 is the active notebook tab.
use super::*;
use slots::quick::Entry;

impl Play {
    pub(crate) fn room_footer_enabled(&self, command: u32) -> bool {
        match command {
            0xf05 => true,
            0xf06 => !self.quick.is_empty(),
            0xf07 => self.room_panel(0xf05).is_some(),
            _ => self.room_panel(command).is_some(),
        }
    }

    pub(super) fn save_quick(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
    ) -> Result<()> {
        let record = match self.screen {
            Screen::Investigation => self
                .room
                .as_ref()
                .context("missing Silky quick state")?
                .checkpoint()?,
            Screen::Story => slots::quick::opening(self.page)?,
            _ => anyhow::bail!("quick save outside a story"),
        };
        let storage = host.storage(client)?;
        self.io = Some(pool.spawn(move |cancel| {
            cancel.check()?;
            Ok(Completion::QuickSaved(slots::quick::save(
                storage.as_ref(),
                record,
            )))
        })?);
        Ok(())
    }

    pub(super) fn load_quick(
        &mut self,
        index: usize,
        now: u64,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
    ) -> Result<()> {
        match self.quick.get(index).cloned() {
            None => {}
            Some(Entry::Opening(page)) => self.restore_quick(page, now),
            Some(expected @ Entry::Room { .. }) => {
                let storage = host.storage(client)?;
                self.io = Some(pool.spawn(move |cancel| {
                    cancel.check()?;
                    Ok(Completion::QuickLoaded(slots::quick::restore(
                        storage.as_ref(),
                        index,
                        expected,
                    )))
                })?);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn footer_quick_actions_and_notebook_have_independent_gates() {
        let mut play = Play::default();
        assert!(play.room_footer_enabled(0xf05));
        assert!(!play.room_footer_enabled(0xf06));
        assert!(!play.room_footer_enabled(0xf07));
        assert_eq!(play.room_panel(0xf05), None);
        play.quick.push(Entry::Opening(1));
        assert!(play.room_footer_enabled(0xf06));
        assert_eq!(play.room_panel(0xf04), Some(Screen::Load));
        assert!(!play.room_footer_enabled(0xf07));
    }
}
