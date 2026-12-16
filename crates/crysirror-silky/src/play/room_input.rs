use super::*;
use crate::room::Wait;

impl Play {
    pub(crate) fn room_panel(&self, id: u32) -> Option<Screen> {
        match id {
            0xf00 | 0xf01 => Some(Screen::Settings),
            0xf02 if self.log_len() != 0 => Some(Screen::Backlog),
            0xf03 => Some(Screen::Save),
            0xf04 if self.has_save() => Some(Screen::Load),
            0xf05
                if self
                    .room
                    .as_ref()
                    .is_some_and(|room| room.notebook_acquired()) =>
            {
                Some(Screen::Notebook)
            }
            _ => None,
        }
    }

    fn switch_room_panel(&mut self, id: u32, now: u64) {
        let Some(screen) = self.room_panel(id) else {
            return;
        };
        if self.screen == Screen::Investigation {
            self.parent = self.screen;
        }
        match screen {
            Screen::Backlog => self.log_end = self.log_len(),
            Screen::Settings => self.sound_tab = id == 0xf01,
            Screen::Notebook => self.notebook = Default::default(),
            _ => {}
        }
        self.goto(screen, now);
    }

    pub(super) fn open_notebook(&mut self, now: u64) {
        self.switch_room_panel(0xf05, now);
    }

    pub(super) fn notebook_input(
        &mut self,
        title: &Title,
        input: InputFrame,
        now: u64,
    ) -> Result<()> {
        let hit = title
            .room_maps
            .notebook_controls
            .iter()
            .find(|a| a.hit(input.pointer_x, input.pointer_y))
            .map(|a| a.id);
        self.dirty |= self.notebook.hover != hit;
        self.notebook.hover = hit;
        let pressed = input.buttons_pressed;
        let click = pressed & buttons::MOUSE_LEFT != 0;
        if pressed & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0 || click && hit == Some(0x200) {
            self.back(now);
            return Ok(());
        }
        if click && let Some(id @ 0xf00..=0xf04) = hit {
            self.switch_room_panel(id, now);
            return Ok(());
        }
        let wheel = pressed & (buttons::WHEEL_DOWN | buttons::WHEEL_UP);
        let down = wheel == buttons::WHEEL_DOWN;
        if click && let Some(row @ 0..14) = hit {
            self.notebook.select(
                self.room.as_mut().context("missing notebook state")?,
                row as usize,
            )?;
        } else if click && matches!(hit, Some(0x300 | 0x301)) || wheel != 0 && input.pointer_x < 336
        {
            self.notebook
                .list_scroll(if click { hit == Some(0x301) } else { down });
        } else if click && matches!(hit, Some(0x100 | 0x101)) || wheel != 0 {
            let down = if click { hit == Some(0x101) } else { down };
            let scroll = self.notebook.scroll;
            self.notebook.body_scroll(if down {
                scroll.saturating_add(10)
            } else {
                scroll.saturating_sub(10)
            });
        } else if hit == Some(0x102) && input.buttons_down & buttons::MOUSE_LEFT != 0 {
            self.notebook.track_scroll(input.pointer_y);
        } else {
            return Ok(());
        }
        self.dirty = true;
        Ok(())
    }

    pub(super) fn room_input(
        &mut self,
        title: &Title,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        input: InputFrame,
        now: u64,
    ) -> Result<()> {
        let Some(room) = self.room.as_ref() else {
            return Ok(());
        };
        if let Wait::LoadModule(path) = &room.wait {
            let storage = host.storage(client)?;
            let path = path.clone();
            let location = format!(
                "room transfer at {:#x}, label {:?}",
                room.wait_pc(),
                room.label()
            );
            self.io = Some(pool.spawn(move |cancel| {
                cancel.check()?;
                Ok(Completion::RoomModule(
                    crate::room::Room::read_module(storage.as_ref(), &path)
                        .with_context(|| location)?,
                ))
            })?);
            return Ok(());
        }
        if let Wait::LoadVoice(member) = &room.wait {
            let storage = host.storage(client)?;
            let member = member.clone();
            let location = format!("room VO at {:#x}, label {:?}", room.wait_pc(), room.label());
            self.io = Some(pool.spawn(move |cancel| {
                cancel.check()?;
                Ok(Completion::RoomVoice(
                    crate::room::VoiceTrack::load(storage.as_ref(), member)
                        .with_context(|| location)?,
                ))
            })?);
            return Ok(());
        }
        let skip = self.forward == Forward::All
            || input.buttons_down & buttons::CTRL != 0 && !self.settings.read_only_skip;
        if room.wait == Wait::ShowNotices {
            self.room_notices
                .extend(crate::room::notebook::present_notices(&room.notices, now));
        }
        if room.wait == Wait::NotebookHint {
            let step = (now.saturating_sub(self.entered) / 400).min(5) as u8;
            self.dirty |= step != self.notebook_hint_step;
            self.notebook_hint_step = step;
            if step < 5 && !skip {
                return Ok(());
            }
        }
        if room.wait == Wait::Surface {
            let (incoming, tween) = room.surface_tween().context("missing surface rule")?;
            if self.room_rule.is_none() {
                let storage = host.storage(client)?;
                let incoming = incoming.to_owned();
                self.io = Some(pool.spawn(move |cancel| {
                    cancel.check()?;
                    Ok(Completion::RoomRule(
                        tween.rule,
                        crate::room::read_rule(storage.as_ref(), client, tween.rule, &incoming)?,
                    ))
                })?);
                return Ok(());
            }
            if !tween.done() {
                self.room.as_mut().unwrap().advance_surface(skip)?;
                self.dirty = true;
                return Ok(());
            }
            self.room
                .as_mut()
                .unwrap()
                .reply(&title.opening.script, &title.library, None)?;
            return self.room_presentation(host, client, pool, now);
        }
        match &room.wait {
            Wait::PlayEffect { lane, path } => self.sound.room_effect(host, client, *lane, path)?,
            Wait::StopEffect { lane, fade_steps } => {
                self.sound
                    .stop_room_effect(host, client, *lane, fade_steps.unwrap_or(0))?
            }
            _ => {}
        }
        match room.wait {
            Wait::Cover { step, steps, .. } if step < steps => {
                let Wait::Cover { step, .. } = &mut self.room.as_mut().unwrap().wait else {
                    unreachable!()
                };
                *step = if skip { steps } else { *step + 1 };
                self.dirty = true;
                return Ok(());
            }
            Wait::Delay(ms) if !skip && now.saturating_sub(self.entered) < u64::from(ms) => {
                return Ok(());
            }
            Wait::Cover { .. }
            | Wait::Delay(_)
            | Wait::PlayEffect { .. }
            | Wait::StopEffect { .. }
            | Wait::ShowNotices
            | Wait::NotebookHint
            | Wait::AutoRead => {
                let answer = (room.wait == Wait::AutoRead).then(|| i32::from(self.settings.auto));
                self.room
                    .as_mut()
                    .unwrap()
                    .reply(&title.opening.script, &title.library, answer)?;
                return self.room_presentation(host, client, pool, now);
            }
            _ => {}
        }
        let click = input.buttons_pressed & buttons::MOUSE_LEFT != 0;
        let (x, y) = (input.pointer_x, input.pointer_y);
        let action_menu = matches!(room.wait, Wait::Action(_) | Wait::Hotspot { .. });
        let command = if click && action_menu {
            title
                .room_maps
                .actions
                .iter()
                .find(|area| area.hit(x, y))
                .map(|area| area.id)
        } else {
            None
        };
        if !matches!(room.wait, Wait::Frame)
            && (input.buttons_pressed & buttons::F6 != 0 || command == Some(0xf03))
        {
            self.menu(Screen::Save, now);
            return Ok(());
        }
        if (input.buttons_pressed & buttons::F8 != 0 || command == Some(0xf04)) && self.has_save() {
            self.menu(Screen::Load, now);
            return Ok(());
        }
        if let Some(id @ 0xf00..=0xf05) = command {
            self.switch_room_panel(id, now);
            return Ok(());
        }
        if input.buttons_pressed & buttons::F2 != 0 {
            self.switch_room_panel(0xf00, now);
            return Ok(());
        }
        let answer = match &room.wait {
            Wait::Frame => None,
            Wait::Message => {
                if !self.room_message_input(title, host, client, pool, input, now)? {
                    return Ok(());
                }
                None
            }
            wait => {
                let hit = title.room_maps.at(wait, x, y);
                if room.hover != hit {
                    self.room.as_mut().unwrap().hover = hit;
                    self.dirty = true;
                }
                if matches!(self.room.as_ref().unwrap().wait, Wait::Hotspot { .. })
                    && input.buttons_pressed & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0
                {
                    Some(100)
                } else if click && hit.is_some() {
                    hit
                } else {
                    return Ok(());
                }
            }
        };
        let room = self.room.as_mut().unwrap();
        room.reply(&title.opening.script, &title.library, answer)?;
        self.room_presentation(host, client, pool, now)
    }

    pub(super) fn room_presentation(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        now: u64,
    ) -> Result<()> {
        let room = self.room.as_mut().context("missing room presentation")?;
        self.entered = now;
        self.next_skip = now.saturating_add(220 - 2 * u64::from(self.settings.skip_speed));
        self.message_press_pending = false;
        self.voice_repeat = false;
        self.hover = None;
        self.visible = 0;
        if let Some(page) = &mut room.page {
            if let Some(path) = page.lip_curve.take() {
                let storage = host.storage(client)?;
                self.io = Some(pool.spawn(move |cancel| {
                    cancel.check()?;
                    let bytes = crate::profile::read(storage.as_ref(), &path, 128 << 10)?;
                    Ok(Completion::RoomMouth(crate::story::parse_mouth_curve(
                        &bytes,
                    )?))
                })?);
            } else {
                self.new_speech = Some(false);
            }
        }
        self.dirty = true;
        Ok(())
    }

    fn room_message_input(
        &mut self,
        title: &Title,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        input: InputFrame,
        now: u64,
    ) -> Result<bool> {
        let click = input.buttons_pressed & buttons::MOUSE_LEFT != 0;
        let enter = input.buttons_pressed & (buttons::ENTER | buttons::SPACE) != 0;
        let right = input.buttons_pressed & buttons::MOUSE_RIGHT != 0;
        let (x, y) = (input.pointer_x, input.pointer_y);
        if right || self.message_hidden && (click || enter) || click && ui::hide_message_at(x, y) {
            self.message_hidden = !self.message_hidden;
            self.message_press_pending = false;
            self.forward = Forward::Manual;
            self.dirty = true;
            return Ok(false);
        }
        if self.message_hidden {
            return Ok(false);
        }
        if input.buttons_pressed & buttons::WHEEL_UP != 0 && self.log_len() > 0 {
            self.switch_room_panel(0xf02, now);
            return Ok(false);
        }
        let hover = ui::button_at(x, y, self.collapsed);
        if hover != self.hover {
            self.hover = hover;
            self.dirty = true;
        }
        if click && let Some(button) = hover {
            if button.enabled(self, title) {
                self.toolbar(button, title, host, client, pool, now)?;
            }
            return Ok(false);
        }
        let room = self.room.as_ref().context("missing room")?;
        let page = room.page.as_ref().context("message wait without a page")?;
        let total = page.text.chars().count();
        let elapsed = now.saturating_sub(self.entered);
        let visible = self.settings.visible(&page.text, elapsed);
        if visible > self.visible {
            self.visible = visible;
            self.dirty = true;
        }
        let ctrl = input.buttons_down & buttons::CTRL != 0;
        let read = room.current_line_read();
        if ctrl && (!self.settings.read_only_skip || read)
            || self.forward == Forward::All
            || self.forward == Forward::Read && read
        {
            return Ok(now >= self.next_skip);
        }
        if self.forward == Forward::Auto && self.visible == total {
            let interval = 1 + (100 - self.settings.speed) as u64 / 2;
            if elapsed >= total as u64 * interval + 2000 - u64::from(self.settings.auto_speed) * 20
                && !self.sound.voice_busy(host, client)?
            {
                return Ok(true);
            }
        }
        Ok(self.message_acknowledged(
            total,
            enter,
            click,
            input.buttons_down & buttons::MOUSE_LEFT != 0,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn investigation_panels_return_to_the_running_interpreter() {
        let mut play = Play::default();
        play.screen = Screen::Investigation;
        play.history.push(4);
        play.switch_room_panel(0xf01, 10);
        assert_eq!(play.screen, Screen::Settings);
        assert!(play.sound_tab);
        play.back(11);
        assert_eq!(play.screen, Screen::Investigation);
        play.menu(Screen::Notebook, 12);
        play.switch_room_panel(0xf03, 13);
        assert_eq!(play.screen, Screen::Save);
        play.back(14);
        assert_eq!(play.screen, Screen::Investigation);
        play.switch_room_panel(0xf02, 15);
        assert_eq!(play.log_end, 1);
        play.back(16);
        assert_eq!(play.screen, Screen::Investigation);
        play.switch_room_panel(0xf05, 17);
        assert_eq!(play.screen, Screen::Investigation);
    }
}
