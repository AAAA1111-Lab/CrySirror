// SPDX-License-Identifier: MPL-2.0
//! 48AE08 -> 29B6C: queue the standing player's root in the same
//! moving foreground pose used by the draw. This is a presentation
//! receipt, never a support test or a second locomotion update.
use super::{LevelSpawnPlayer, Player, Stage};
use crate::{dc::sid, ground::Support, ss::World};
use glam::{Mat4, Vec3};
use serde_json::{Value, json};

pub(super) struct CarrierDraw {
    player: LevelSpawnPlayer,
    parent: u32,
    parent_generation: u64,
    support: Support,
    before: Mat4,
    position: [f32; 3],
    local: Vec3,
    command: usize,
}

impl CarrierDraw {
    pub(super) fn capture(stage: &Stage, p: &Player, command: usize) -> Option<Self> {
        let player = stage
            .current_player_component()
            .filter(|r| Some(r.entity) == p.entity)?;
        let (support, before) = p.platform?;
        if !p.controls
            || p.air_top.is_some()
            || p.fall != 0.
            || p.grip.is_some()
            || !p
                .anim
                .as_ref()
                .is_some_and(|c| c.anim.machine.state == sid("idle"))
            || stage.player_stopped_ap.is_some()
            || stage.animations.contains_key(&sid("player"))
            || !stage.default_foreground_move(p, support.entity)
            || !stage.ground.registered_body(support)
            || stage.ground.support_transform(support)? != before
        {
            return None;
        }
        let mut parents = stage
            .entities
            .iter()
            .filter(|(_, ids)| ids.contains(&support.entity));
        let (&parent, _) = parents.next()?;
        if parents.next().is_some() {
            return None;
        }
        let parent_generation = stage.binding_generation(parent);
        let local = before.inverse().transform_point3(p.position.into());
        if !local.is_finite() {
            return None;
        }
        Some(Self {
            player,
            parent,
            parent_generation,
            support,
            before,
            position: p.position,
            local,
            command,
        })
    }

    pub(super) fn submit(self, stage: &Stage, p: &Player, world: &mut [Value]) -> Option<Vec3> {
        // Do not consume a track that replaced Drake's draw/physical
        // owner or publish a transform from a new same-named rigid.
        if stage.current_player_component() != Some(self.player)
            || p.position != self.position
            || p.platform != Some((self.support, self.before))
            || !p.controls
            || p.air_top.is_some()
            || p.fall != 0.
            || p.grip.is_some()
            || !p
                .anim
                .as_ref()
                .is_some_and(|c| c.anim.machine.state == sid("idle"))
            || stage.player_stopped_ap.is_some()
            || stage.animations.contains_key(&sid("player"))
            || stage.binding_generation(self.parent) != self.parent_generation
            || !stage
                .entities
                .get(&self.parent)
                .is_some_and(|v| v.contains(&self.support.entity))
            || !stage.default_foreground_move(p, self.support.entity)
            || !stage.ground.registered_body(self.support)
        {
            return None;
        }
        let now = stage.ground.support_transform(self.support)?;
        if now == self.before {
            return None;
        }
        let (base, later) = world.split_at_mut(self.command.checked_add(1)?.min(world.len()));
        let command = base.get_mut(self.command)?;
        if command["op"] != "set_transform"
            || command["id"] != self.player.entity
            || command["transform"]["translation"] != json!(self.position)
            || later.iter().chain(&stage.ops).any(|op| {
                op["id"] == self.player.entity
                    && matches!(op["op"].as_str(), Some("set_transform" | "despawn"))
            })
            || !later
                .iter()
                .any(|op| op["id"] == self.support.entity && op["op"] == "set_transform")
        {
            return None;
        }
        let position = now.transform_point3(self.local);
        if !position.is_finite() {
            return None;
        }
        command["transform"]["translation"] = json!(position.to_array());
        Some(position)
    }
}
