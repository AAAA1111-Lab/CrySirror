//! ACTSELECT mode 1: first-use tutorial followed by the native two-button
//! confirmation. The scenario still owns the branch taken on result 100.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionSkip {
    Tutorial(bool),
    Confirm(Option<bool>),
}

impl ActionSkip {
    fn hover(self, x: i32, y: i32) -> Self {
        match self {
            Self::Tutorial(_) => {
                Self::Tutorial((1028..1130).contains(&x) && (566..610).contains(&y))
            }
            Self::Confirm(_) => Self::Confirm(match (x, y) {
                (494..=587, 295..=345) => Some(true),
                (694..=787, 295..=345) => Some(false),
                _ => None,
            }),
        }
    }

    fn advance(self, click: bool, cancel: bool) -> (Option<Self>, bool) {
        match self {
            Self::Tutorial(true) if click => (Some(Self::Confirm(None)), false),
            Self::Confirm(_) if cancel => (None, false),
            Self::Confirm(Some(answer)) if click => (None, answer),
            other => (Some(other), false),
        }
    }
}

impl Play {
    pub(crate) fn action_skip_available(&self) -> bool {
        self.progress.byte(3007) != 0
            && self
                .room
                .as_ref()
                .is_some_and(crate::room::Room::can_skip_action)
    }

    pub(super) fn action_skip_input(
        &mut self,
        title: &Title,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        input: InputFrame,
        now: u64,
    ) -> Result<bool> {
        if !self.action_skip_available() {
            return Ok(false);
        }
        let (x, y) = (input.pointer_x, input.pointer_y);
        let click = input.buttons_pressed & buttons::MOUSE_LEFT != 0;
        if let Some(prompt) = self.action_skip {
            let cancel = input.buttons_pressed & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0;
            let (next, skip) = prompt.hover(x, y).advance(click, cancel);
            self.dirty |= self.action_skip != next;
            self.action_skip = next;
            if skip {
                self.room.as_mut().unwrap().reply(
                    &title.opening.script,
                    &title.library,
                    Some(100),
                )?;
                self.room_presentation(host, client, pool, now)?;
            }
            return Ok(true);
        }
        if !title
            .room_maps
            .actions
            .iter()
            .any(|a| a.id == 256 && a.hit(x, y))
        {
            return Ok(false);
        }
        let room = self.room.as_mut().unwrap();
        self.dirty |= room.hover != Some(100) || click;
        room.hover = Some(100);
        if click {
            self.action_skip = Some(if self.progress.byte(3008) == 0 {
                self.persist_progress(host, client, pool, vec![Fact::Grant(3008, 1)])?;
                ActionSkip::Tutorial(false)
            } else {
                ActionSkip::Confirm(None)
            });
        }
        // Other input, including F6/F8, still works while merely hovering.
        Ok(click || input.buttons_pressed == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::ActionSkip::*;

    #[test]
    fn tutorial_and_dialogue_do_not_reuse_a_click_or_accept_outside_hits() {
        let intro = Tutorial(false);
        assert_eq!(
            intro.hover(1130, 570).advance(true, false),
            (Some(intro), false)
        );
        let (dialog, skip) = intro.hover(1028, 566).advance(true, false);
        assert!(!skip);
        let dialog = dialog.unwrap();
        assert_eq!(
            dialog.hover(588, 295).advance(true, false),
            (Some(dialog), false)
        );
        assert_eq!(dialog.hover(587, 345).advance(true, false), (None, true));
        assert_eq!(dialog.hover(694, 295).advance(true, false), (None, false));
        assert_eq!(dialog.hover(494, 295).advance(true, true), (None, false));
    }
}
