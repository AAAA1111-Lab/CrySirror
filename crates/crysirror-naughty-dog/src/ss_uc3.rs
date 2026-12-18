// SPDX-License-Identifier: MPL-2.0
//! Natives that only Uncharted 3 registers (`native_names::UC3_NATIVES`).
//! Entry points are in the UC3 EBOOT's `{opd, object, C name, script
//! name}` records; each arm names the `Dc…` function it follows.
//!
//! Values: a locator is the 32-byte heap frame `{x, y, z, 1, quaternion}`
//! ([`super::rail_natives::alloc_frame`]); a point, vector or quaternion is
//! a 16-byte heap value (the EBOOT allocates 16 bytes of type 13).
use super::Ctx;
use crate::dc::{Dc, sid};
use crate::script::{MAX_ARGS, Status};
use anyhow::Result;
use glam::Vec3;

type Reply = Option<(u32, Status)>;

fn alloc4(dc: &mut Dc, v: [f32; 4]) -> Result<u32> {
    let at = dc.mem.alloc(16)?;
    for (k, x) in v.iter().enumerate() {
        dc.mem.write_u32(at + 4 * k as u32, x.to_bits())?;
    }
    Ok(at)
}

fn vec3(dc: &Dc, at: u32) -> Result<Vec3> {
    Ok(Vec3::new(
        dc.mem.f32(at)?,
        dc.mem.f32(at + 4)?,
        dc.mem.f32(at + 8)?,
    ))
}

impl Ctx<'_> {
    pub(super) fn uc3_native(
        &mut self,
        dc: &mut Dc,
        name: &str,
        a: &[u32; MAX_ARGS],
        n: usize,
    ) -> Result<Reply> {
        let ok = |v: u32| Ok(Some((v, Status::Continue)));
        let f = |i: usize, default: f32| if n > i { f32::from_bits(a[i]) } else { default };
        match name {
            // 0x7cdcf4 -> 0x83908c. With the second argument set, read
            // the current controller's clip SID, including pending clips.
            "get-object-anim" if dc.uc3 && n >= 2 && a[1] != 0 => {
                ok(self.world.foreground_animation(self.object(a[0])).unwrap_or(0))
            }
            // 0x60b4c0 reads integer points through character +588, slot 56.
            "get-character-health" if dc.uc3 => {
                let who = self.arg_or_self(a, n, 0);
                let points = if who == sid("player") { self.world.player_hit_points() }
                    else { self.world.agents_ref().and_then(|agents| agents.get(who))
                        .map_or(0, |agent| agent.hit_points as i32) };
                ok(points as u32)
            }
            // 0x602320 projects both directions onto the horizontal plane.
            // The melee script compares the signed angle against +/-90 degrees.
            "get-facing-angle" if dc.uc3 => {
                let locate = |id| self.world.locator(self.object(id));
                let (Some((p,q)),Some((target,_))) = (locate(a[0]), locate(a[1])) else {
                    self.inner.error(format!("{name}: missing locator"));
                    return ok(0);
                };
                let forward = glam::Quat::from_array(q) * Vec3::Z;
                let d = Vec3::from(target) - Vec3::from(p);
                let angle = (forward.z*d.x - forward.x*d.z).atan2(forward.z*d.z + forward.x*d.x);
                ok(angle.to_degrees().to_bits())
            }
            // 0x602f70 publishes the selector for the player, separately
            // from the NPC slot. A zero SID releases the script override.
            "melee-force-player-attack-list" if dc.uc3 => {
                self.inner.player_attack_list = if n > 0 { a[0] } else { 0 };
                ok(0)
            }
            // 0x606b5c -> 0xa7088, component byte +153.
            "disable-melee-finisher" if dc.uc3 => {
                let who = self.arg_or_self(a, n, 0);
                if let Some(agent) = self.world.agents().and_then(|agents| agents.get_mut(who)) {
                    agent.finisher_disabled = true;
                }
                ok(0)
            }
            // 0x607170 resolves a Character and tests virtual +572.
            "character-in-melee?" if dc.uc3 => {
                let who = self.arg_or_self(a, n, 0);
                ok(u32::from(self.world.character_in_melee(who)))
            }
            // 0x604a0c takes an NPC and a list SID, storing it at +2360.
            // This request does not itself start an attack.
            "melee-force-npc-attack-list" if dc.uc3 => {
                let who = self.arg_or_self(a, n, 0);
                if let Some(npc) = self.world.agents().and_then(|agents| agents.get_mut(who)) {
                    npc.forced_melee_list = a.get(1).copied().filter(|_| n > 1).unwrap_or(0);
                } else {
                    self.inner.error(format!("{name}: no NPC {who:#010x}"));
                }
                ok(0)
            }
            // 0x13ac94 / 0x13add0 -> 0xde300, mode 0 / 1. The
            // scripted skill stays bound while autonomous decisions stop.
            "npc-set-ai-mode-off"
            | "npc-set-ai-mode-default"
            | "npc-set-can-initiate-melee"
            | "npc-set-meleeable-state"
                if dc.uc3 =>
            {
                let who = self.arg_or_self(a, n, 0);
                let enabled = n > 1 && a[1] != 0;
                if let Some(agent) = self.world.agents().and_then(|agents| agents.get_mut(who)) {
                    match name {
                        "npc-set-ai-mode-off" => agent.ai_off = true,
                        "npc-set-ai-mode-default" => agent.ai_off = false,
                        // 0x137258: two adjacent initiative bits at NPC+1400.
                        "npc-set-can-initiate-melee" => agent.melee_initiative = Some(enabled),
                        // 0x602250: the focusable's bit 58 is inverted.
                        _ => agent.melee_blocked = !enabled,
                    }
                }
                ok(0)
            }
            // 0x13bb28 resolves an NPC and a process separately. Contact
            // class 5 (combat), source 6 (script), not a visual ray hit.
            "npc-add-combat-contact" if dc.uc3 => {
                let who = self.arg_or_self(a, n, 0);
                let other = self.arg_or_self(a, n, 1);
                let player = other == sid("player");
                if other == 0
                    || (player && self.world.player_focus_ignored())
                    || (!player
                        && !self.world.object_spawned(other)
                        && self.inner.process(other).is_none())
                {
                    return ok(0);
                }
                let point = if player {
                    self.world.player_contact_point()
                } else {
                    None
                };
                if let Some(agents) = self.world.agents() {
                    let id = agents.object_name(who);
                    let target = agents.object_name(other);
                    if id != target && agents.get(id).is_some() {
                        // Project a combat contact to the common confirmed
                        // state. Reuse target focus and faction admission.
                        if agents.override_contact(id, target, 3, point)
                            && let Some(agent) = agents.get_mut(id)
                        {
                            agent.knowledge = crate::npc::KNOWLEDGE_COMBAT;
                        }
                    }
                }
                ok(0)
            }
            // DcBeginForeachInGroup / DcEndForeachInGroup: take and release
            // the group lock around a `group-count`/`group-at` loop and
            // return 0. Script execution here is single-threaded.
            "begin-foreach-in-group" | "end-foreach-in-group" => ok(0),
            // DcMakeVector / DcMakeVector3: UC2's `make-vector(3)`.
            "alloc-vector" => ok(alloc4(dc, [f(0, 0.), f(1, 0.), f(2, 0.), f(3, 1.)])?),
            "alloc-vector3" => {
                let at = dc.mem.alloc(12)?;
                for k in 0..3 {
                    dc.mem
                        .write_u32(at + 4 * k as u32, if n > k { a[k] } else { 0 })?;
                }
                ok(at)
            }
            // DcAllocPoint (x y z): a point, w = 1.
            "alloc-point" => ok(alloc4(dc, [f(0, 0.), f(1, 0.), f(2, 0.), 1.])?),
            // DcAllocQuat (x y z w), identity by default.
            "alloc-quat" => ok(alloc4(dc, [f(0, 0.), f(1, 0.), f(2, 0.), f(3, 1.)])?),
            // DcGetLocatorPosition / DcGetLocatorRotation: a new point or
            // quaternion from a locator; 0 without one.
            "get-locator-position" | "get-locator-rotation" => {
                if n == 0 || a[0] == 0 {
                    return ok(0);
                }
                let (p, q) = Self::frame(dc, a[0])?;
                ok(if name == "get-locator-position" {
                    alloc4(dc, [p[0], p[1], p[2], 1.])?
                } else {
                    alloc4(dc, q)?
                })
            }
            // DcSetLocatorPosition (locator point): in place; returns the
            // locator.
            "set-locator-position" => {
                if n < 2 || a[0] == 0 || a[1] == 0 {
                    return ok(0);
                }
                let p = vec3(dc, a[1])?;
                for (k, v) in p.to_array().iter().enumerate() {
                    dc.mem.write_u32(a[0] + 4 * k as u32, v.to_bits())?;
                }
                ok(a[0])
            }
            // DcVectorMagnitude: |v| of x, y, z.
            "vector-magnitude" => ok(if n > 0 && a[0] != 0 {
                vec3(dc, a[0])?.length()
            } else {
                0.
            }
            .to_bits()),
            // DcGetLocatorDistanceXz: horizontal distance of two locators.
            "get-locator-distance-xz" => {
                if n < 2 || a[0] == 0 || a[1] == 0 {
                    return ok(0f32.to_bits());
                }
                let d = vec3(dc, a[0])? - vec3(dc, a[1])?;
                ok(d.x.hypot(d.z).to_bits())
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        npc::{Agent, Agents},
        ss::{Property, Runtime, World},
    };

    #[derive(Default)]
    struct Probe {
        actors: Agents,
        hidden: bool,
    }
    impl World for Probe {
        fn now(&self) -> f64 {
            1.0
        }
        fn print(&mut self, _: &str) {}
        fn level_spawned(&self, _: u32) -> bool {
            false
        }
        fn object_spawned(&self, id: u32) -> bool {
            self.actors.get(id).is_some()
        }
        fn spawn(&mut self, _: u32) -> bool {
            false
        }
        fn kill(&mut self, _: u32) -> bool {
            false
        }
        fn locator(&self, id: u32) -> Option<([f32; 3], [f32; 4])> {
            self.actors.get(id).map(|a| (a.position, a.rotation()))
        }
        fn property(&self, _: u32, _: u32) -> Option<Property> {
            None
        }
        fn fade(&mut self, _: [f32; 3], _: f32, _: f32) {}
        fn camera(&mut self, _: u32, _: f32) {}
        fn player_controls(&mut self, _: bool) {}
        fn sticks(&self, _: u32) -> [f32; 4] {
            [0.; 4]
        }
        fn agents(&mut self) -> Option<&mut Agents> {
            Some(&mut self.actors)
        }
        fn agents_ref(&self) -> Option<&Agents> {
            Some(&self.actors)
        }
        fn player_contact_point(&self) -> Option<[f32; 3]> {
            Some([1., 2., 3.])
        }
        fn player_focus_ignored(&self) -> bool {
            self.hidden
        }
    }
    fn setup() -> (Runtime, Probe) {
        let mut dc = Dc::default();
        dc.uc3 = true;
        let mut w = Probe::default();
        for id in [7, 8] {
            w.actors
                .agents
                .insert(id, Agent::new([0.; 3], [0., 0., 0., 1.]));
        }
        (Runtime::new(dc), w)
    }
    #[test]
    fn uc3_melee_lists_and_health_are_per_actor() -> Result<()> {
        let (mut rt, mut w) = setup();
        w.actors.get_mut(7).unwrap().hit_points = 30.;
        assert_eq!(rt.call_for_test(&mut w, "get-character-health", &[7])?, 30);
        rt.call_for_test(&mut w, "melee-force-npc-attack-list", &[7, 47])?;
        rt.call_for_test(&mut w, "melee-force-player-attack-list", &[88])?;
        rt.call_for_test(&mut w, "disable-melee-finisher", &[7])?;
        assert!(w.actors.get(7).unwrap().finisher_disabled);
        assert!(!w.actors.get(8).unwrap().finisher_disabled);
        assert_eq!(w.actors.get(7).unwrap().forced_melee_list, 47);
        assert_eq!(w.actors.get(8).unwrap().forced_melee_list, 0);
        rt.call_for_test(&mut w, "melee-force-npc-attack-list", &[7, 0])?;
        assert_eq!(w.actors.get(7).unwrap().forced_melee_list, 0);
        assert_eq!(rt.inner.player_attack_list, 88);
        let actor = w.actors.get_mut(8).unwrap();
        assert!(actor.can_oppose_player());
        actor.faction = Some(crate::npc::PLAYER_FACTION);
        assert!(!actor.can_oppose_player());
        actor.faction = Some(2);
        assert!(actor.can_oppose_player());
        Ok(())
    }
    #[test]
    fn uc3_independent_actor_permissions() -> Result<()> {
        let (mut rt, mut w) = setup();
        for (op, arg) in [
            ("npc-set-can-initiate-melee", 1),
            ("npc-set-meleeable-state", 0),
        ] {
            assert_eq!(rt.call_for_test(&mut w, op, &[7, arg])?, 0);
        }
        let actor = w.actors.get(7).unwrap();
        assert!(!actor.melee_targetable());
        assert!(actor.scripted_melee_allowed() && actor.can_be_hit);
        assert!(w.actors.get(8).unwrap().melee_targetable());
        rt.call_for_test(&mut w, "npc-set-ai-mode-off", &[7])?;
        assert!(!w.actors.get(7).unwrap().scripted_melee_allowed());
        rt.call_for_test(&mut w, "npc-set-ai-mode-default", &[7])?;
        assert!(w.actors.get(7).unwrap().scripted_melee_allowed());
        rt.call_for_test(&mut w, "npc-set-meleeable-state", &[7, 1])?;
        rt.call_for_test(&mut w, "npc-set-can-initiate-melee", &[7, 0])?;
        let actor = w.actors.get(7).unwrap();
        assert!(actor.melee_targetable() && !actor.scripted_melee_allowed());
        rt.call_for_test(&mut w, "npc-set-ai-mode-off", &[99])?;
        assert!(w.actors.get(99).is_none());
        Ok(())
    }

    #[test]
    fn uc3_contact_reaches_combat_query_and_preserves_target() -> Result<()> {
        let (mut rt, mut w) = setup();
        let player = sid("player");
        for target in [0, 7, 99] {
            assert_eq!(
                rt.call_for_test(&mut w, "npc-add-combat-contact", &[7, target])?,
                0
            );
        }
        w.hidden = true;
        rt.call_for_test(&mut w, "npc-add-combat-contact", &[7, player])?;
        assert_eq!(rt.call_for_test(&mut w, "npc-in-combat?", &[7])?, 0);
        w.hidden = false;
        for _ in 0..2 {
            rt.call_for_test(&mut w, "npc-add-combat-contact", &[7, player])?;
        }
        assert_eq!(rt.call_for_test(&mut w, "npc-in-combat?", &[7])?, 1);
        assert_eq!(rt.call_for_test(&mut w, "npc-in-combat?", &[8])?, 0);
        let actor = w.actors.get(7).unwrap();
        assert_eq!(actor.contacts.len(), 1);
        assert!(actor.has_confirmed_contact(player));
        assert_eq!(actor.player_sight_point, Some([1., 2., 3.]));
        Ok(())
    }
}
