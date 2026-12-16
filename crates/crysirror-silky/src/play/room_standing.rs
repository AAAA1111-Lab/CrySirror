use super::*;

impl Play {
    pub(super) fn prepare_room_standing(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
    ) -> Result<()> {
        let change = self
            .room
            .as_ref()
            .filter(|_| self.screen == Screen::Investigation)
            .and_then(|room| room.standing_change.as_ref());
        let pc = change.map(|change| change.pc);
        if self.room_pair_pc != pc {
            if self.room_pair_pc.is_some() {
                self.previous_portrait
                    .sync(host, client, pool, None, None, None, false, None, false)?;
                self.previous_portrait.set_player_gain(128);
                self.portrait.set_player_gain(128);
                if self.portrait.active().is_some() {
                    self.portrait.set_composition(host, client, 1, 255)?;
                }
            }
            if let Some(change) = change
                && self.portrait.active().is_some()
                && self.portrait.active() == change.source.portrait.as_deref()
            {
                std::mem::swap(&mut self.previous_portrait, &mut self.portrait);
            }
            self.room_pair_pc = pc;
        }
        if let Some(change) = change {
            self.previous_portrait
                .set_player_gain(change.channel(128, 255));
            self.portrait.set_player_gain(change.channel(255, 128));
            self.previous_portrait.sync(
                host,
                client,
                pool,
                Some(&change.source),
                None,
                None,
                self.settings.stand_animation,
                None,
                false,
            )?;
            if self.previous_portrait.active().is_some() {
                self.previous_portrait
                    .set_composition(host, client, 1, change.channel(255, 0))?;
            }
        }
        Ok(())
    }

    pub(super) fn present_room_standing(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        skip: bool,
    ) -> Result<bool> {
        let Some(room) = self.room.as_mut().filter(|_| self.room_pair_pc.is_some()) else {
            return Ok(true);
        };
        let change = room
            .standing_change
            .as_mut()
            .context("missing scheduled standing change")?;
        let incoming = self.portrait.active();
        if incoming.is_some() {
            self.portrait
                .set_composition(host, client, 2, change.channel(0, 255))?;
        }
        if incoming.is_none()
            || self.previous_portrait.active() != change.source.portrait.as_deref()
        {
            return Ok(false);
        }
        if change.step == change.steps {
            self.previous_portrait
                .sync(host, client, pool, None, None, None, false, None, false)?;
            self.previous_portrait.set_player_gain(128);
            self.portrait.set_composition(host, client, 1, 255)?;
            room.standing_change = None;
            self.room_pair_pc = None;
        } else {
            change.step = if skip { change.steps } else { change.step + 1 };
        }
        Ok(true)
    }
}
