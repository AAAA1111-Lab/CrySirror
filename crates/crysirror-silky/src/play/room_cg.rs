//! Two group-48 planes, separate from standing and message-window players.
use super::*;
use crate::{dynamic_cg::CgController, portrait::Portrait, room::Room};

pub(super) struct Players {
    planes: [Portrait; 2],
    owners: [Option<u64>; 2],
    composition: [Option<(i32, u8)>; 2],
    reset: bool,
}

impl Default for Players {
    fn default() -> Self {
        Self {
            planes: std::array::from_fn(Portrait::cg_plane),
            owners: Default::default(),
            composition: [None; 2],
            reset: false,
        }
    }
}

impl Players {
    pub(super) fn invalidate(&mut self) {
        self.reset = true;
    }

    pub(super) fn ready(&self, cg: &CgController, enabled: bool) -> bool {
        if self.reset {
            return false;
        }
        cg.planes.iter().enumerate().all(|(i, scene)| {
            let Some(scene) = scene else { return true };
            let Some(member) = scene.portrait.as_deref() else {
                return false;
            };
            self.owners[i] == Some(cg.generations[i])
                && self.planes[i].contains(member)
                && (!enabled || i != cg.front || self.planes[i].active() == Some(member))
        })
    }

    pub(super) fn update(
        &mut self,
        room: Option<&Room>,
        visible: bool,
        enabled: bool,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
    ) -> Result<bool> {
        // Capture only resident resources before either outgoing player is retired.
        // Restoring a session or loading a new member follows the regular storage path.
        let reuse: [_; 2] = std::array::from_fn(|i| {
            let cg = &room?.cg;
            if self.reset || self.owners[i] == Some(cg.generations[i]) { return None; }
            let member = cg.planes[i].as_ref()?.portrait.as_ref()?;
            let model = self.planes.iter().find_map(|p| p.resident_model(member))?;
            Some((member.clone(), model))
        });
        for (i, (player, resident)) in self.planes.iter_mut().zip(reuse).enumerate() {
            let state = room.map(|room| &room.cg);
            let scene = state.and_then(|cg| cg.planes[i].as_ref());
            let generation = state
                .filter(|_| scene.is_some())
                .map(|cg| cg.generations[i]);
            if self.reset || self.owners[i] != generation {
                player.release(host, client)?;
                self.owners[i] = generation;
                self.composition[i] = None;
                if let Some((member, model)) = resident {
                    player.prepare_instance(member, model, pool)?;
                }
            }
            let (Some(scene), Some(cg)) = (scene, state) else {
                continue;
            };
            // Preparing textures must not start either authored track. Present
            // owns the first SDK update and puts the incoming layer above the old.
            if i != cg.front && cg.pending {
                player.sync(
                    host,
                    client,
                    pool,
                    None,
                    None,
                    None,
                    false,
                    scene.portrait.as_deref(),
                    false,
                )?;
            } else {
                player.set_sampling_only(!visible || !enabled);
                player.sync(
                    host,
                    client,
                    pool,
                    Some(scene),
                    None,
                    None,
                    visible && enabled,
                    None,
                    false,
                )?;
                if visible && enabled && player.active().is_some() {
                    let opacity = if i == cg.front {
                        cg.ramp.map_or(255, |r| r.opacity())
                    } else {
                        255
                    };
                    let depth = if i == cg.front { 3 } else { 2 };
                    if self.composition[i] != Some((depth, opacity)) {
                        player.set_composition(host, client, depth, opacity)?;
                        self.composition[i] = Some((depth, opacity));
                    }
                } else {
                    self.composition[i] = None;
                }
            }
        }
        self.reset = false;
        Ok(!visible || room.is_none_or(|r| self.ready(&r.cg, enabled)))
    }
}
