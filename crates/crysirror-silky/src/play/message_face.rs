use super::*;
use crate::portrait::Portrait;
use crate::room::{MessageFace, Room, Wait};

struct Pair {
    banks: [Portrait; 2],
    generation: Option<u64>,
    drawn: Option<(usize, bool, u8)>,
}

impl Pair {
    fn new(base: u8) -> Self {
        Self {
            banks: [
                Portrait::message_plane(base),
                Portrait::message_plane(base + 1),
            ],
            generation: None,
            drawn: None,
        }
    }

    fn clear(&mut self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        if self.generation.is_some() {
            for bank in &mut self.banks {
                bank.release(host, client)?;
            }
            self.generation = None;
        }
        self.drawn = None;
        Ok(())
    }

    fn update(
        &mut self,
        face: Option<&MessageFace>,
        page: Option<&crate::story::Page>,
        visible: bool,
        outgoing: bool,
        alpha: u8,
        animate: bool,
        speech: bool,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
    ) -> Result<()> {
        let Some(face) = face else {
            return self.clear(host, client);
        };
        if self.generation != Some(face.generation) {
            self.clear(host, client)?;
            self.generation = Some(face.generation);
        }
        let active = face.models.active_bank();
        let mut drawn = None;
        for (index, bank) in self.banks.iter_mut().enumerate() {
            let scene = face.bank_scene(index);
            let display = index == active && visible && face.visible;
            bank.set_sampling_only(!display);
            bank.sync(
                host,
                client,
                pool,
                Some(&scene),
                page,
                None,
                animate,
                None,
                speech,
            )?;
            if display && bank.active() == scene.portrait.as_deref() {
                drawn = Some((index, outgoing, alpha));
                if drawn != self.drawn {
                    bank.message_composition(host, client, outgoing, alpha)?;
                }
            }
        }
        self.drawn = drawn;
        Ok(())
    }
}

pub(super) struct Players {
    current: Pair,
    outgoing: Pair,
    restore_pending: bool,
}

impl Default for Players {
    fn default() -> Self {
        Self {
            current: Pair::new(0),
            outgoing: Pair::new(2),
            restore_pending: false,
        }
    }
}

impl Players {
    pub(super) fn invalidate(&mut self) {
        self.restore_pending = true;
    }

    pub(super) fn ready(&self, face: &MessageFace) -> bool {
        !self.restore_pending
            && self.current.generation == Some(face.generation)
            && self
                .current
                .banks
                .iter()
                .zip(face.models.banks())
                .all(|(player, name)| player.contains(name))
    }

    pub(super) fn presented(&self, face: &MessageFace) -> bool {
        self.ready(face)
            && self
                .current
                .drawn
                .is_some_and(|(i, _, _)| i == face.models.active_bank())
    }

    pub(super) fn update(
        &mut self,
        room: Option<&Room>,
        visible: bool,
        animate: bool,
        speech: bool,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
    ) -> Result<()> {
        if self.restore_pending {
            self.current.clear(host, client)?;
            self.outgoing.clear(host, client)?;
            self.restore_pending = false;
        }
        let current = room.and_then(|room| room.message_face.as_ref());
        let outgoing = room.and_then(|room| room.outgoing_face.as_ref());
        if outgoing.is_some_and(|face| self.current.generation == Some(face.generation)) {
            std::mem::swap(&mut self.current, &mut self.outgoing);
        }
        let alpha = match room.map(|r| &r.wait) {
            Some(Wait::MessageFaceFade { show, step, steps }) => {
                let a = (255 * u16::from(*step) / u16::from(*steps)) as u8;
                if *show { a } else { 255 - a }
            }
            _ => room.and_then(|r| r.voice_track.as_ref()?.message_alpha())
                .unwrap_or(if outgoing.is_some() { 0 } else { 255 }),
        };
        let page = room.and_then(|r| r.page.as_ref());
        self.outgoing.update(
            outgoing,
            None,
            visible,
            true,
            255 - alpha,
            animate,
            false,
            host,
            client,
            pool,
        )?;
        self.current.update(
            current, page, visible, false, alpha, animate, speech, host, client, pool,
        )
    }
}
