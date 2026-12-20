// SPDX-License-Identifier: MPL-2.0
//! Natives that only Uncharted 3 registers (`native_names::UC3_NATIVES`).
//! Entry points are in the UC3 EBOOT's `{opd, object, C name, script
//! name}` records; each arm names the `Dc…` function it follows.
//!
//! Values: a locator is the 32-byte heap frame `{x, y, z, 1, quaternion}`
//! ([`super::rail_natives::alloc_frame`]); a point, vector or quaternion is
//! a 16-byte heap value (the EBOOT allocates 16 bytes of type 13).
use super::{Ctx, Setting, UC3_PLAYER_ATTACK_LIST, UC3_PLAYER_BRAWL, UC3_STEALTH_TRAINING_GATE};
use crate::dc::{Dc, sid};
use crate::script::{MAX_ARGS, Status};
use anyhow::Result;
use glam::Vec3;

type Reply = Option<(u32, Status)>;

/// BCAS25009 602414..6025FC flattens the two quaternion axes and
/// the object displacement *separately*. A tilted local right is not
/// the horizontal perpendicular of the flattened local forward.
fn retail_facing_angle(rotation: glam::Quat, delta: Vec3) -> f32 {
    fn flat_unit(v: Vec3, fallback: Vec3) -> Vec3 {
        let v = Vec3::new(v.x, 0., v.z);
        let sq = v.length_squared();
        if sq > f32::from_bits(0x0da2_4260) { v / sq.sqrt() } else { fallback }
    }
    let forward = flat_unit(rotation * Vec3::Z, Vec3::Z);
    let right = flat_unit(rotation * Vec3::X, Vec3::X);
    let delta = flat_unit(delta, Vec3::Z);
    right.dot(delta).atan2(forward.dot(delta)) * f32::from_bits(0x4265_2ee1)
}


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
            "player-move-to" if dc.uc3 => {
                // 51302C -> 57721C copies the locator and queues the
                // ordinary movement request; no process suspension.
                // Nonzero optional modes have separate native owners.
                if n != 4 || a[0] == 0 || a[1] != 0 || a[3] != 0 || dc.mem.bytes(a[0],32).is_err() {
                    return ok(0);
                }
                let speed = f32::from_bits(a[2]);
                let (target, rotation) = Self::frame(dc, a[0])?;
                if speed.is_finite() {
                    self.world.uc3_queue_directed_move(target, rotation, speed);
                }
                ok(0)
            }
            "joypad-command-active?" | "joypad-command-active-noblock?" if dc.uc3 => {
                // Regular 98D77C checks the Journal suppression byte.
                // 4A2D18/4A2DA0 refresh it while the registered Player
                // Journal action owns the frame (4A3F18–4A3F38). The
                // The 516810 noblock entry skips this outer gate.
                // Both pass r5=1 to 876A1C; 8767DC then skips the
                // ordinary skill's 8744E0 action-list filter. The
                // command still has to be active in the actual profile.
                let journal_allows = !self.inner.game.journal_open || name == "joypad-command-active-noblock?";
                let active = n >= 2 && a[0] == super::uc3_joypad::PRIMARY && journal_allows
                    && super::uc3_joypad::active(dc, a[1], self.world);
                ok(u32::from(active))
            }
            "joypad-any-button-pressed?" | "joypad-any-button-held?" if dc.uc3 => {
                ok(u32::from(n == 1 && a[0] == super::uc3_joypad::PRIMARY
                    && super::uc3_joypad::any_button(self.world, name.ends_with("held?"))))
            }
            "joypad-stick-pressed-towards?" if dc.uc3 => {
                if n != 3 || a[0] != super::uc3_joypad::PRIMARY || a[2] == 0 { return ok(0); }
                // The original third operand is a bound locator, not a SID.
                if dc.mem.bytes(a[2], 32).is_err() { return ok(0); }
                let Ok((target, _)) = Self::frame(dc, a[2]) else { return ok(0); };
                ok(u32::from(super::uc3_joypad::pressed_towards(dc, a[1], target, self.world)))
            }
            "joypad-disable-commands" | "joypad-disable-all-commands-except" if dc.uc3 => {
                let allow = name == "joypad-disable-all-commands-except";
                if n >= (if allow { 1 } else { 2 }) && a[0] == super::uc3_joypad::PRIMARY {
                    self.inner.uc3_joypad_filter.set(allow, &a[1..n.min(MAX_ARGS)]);
                }
                ok(0)
            }
            // 608c1c reads two Characters, the action SID and an
            // optional frame override. The exact London enter uses its
            // authored spawner frame. Escape reverses roles and passes
            // two zero optional words (ss-london +28050..+2806c).
            "start-melee-action" if dc.uc3 => {
                if n == 5 && a[2] == 0x992f_9353 && a[3] != 0 && a[4] == 0 {
                    let roles=[self.object(a[0]), self.object(a[1])];
                    let frame=Self::frame(dc,a[3])?;
                    if !self.world.uc3_start_direct_melee(roles,a[2],frame) {
                        self.inner.error("start-melee-action: no current London grapple pair".into());
                    }
                } else if n == 5 && a[2] == 0xa678_03e8 && a[3] == 0 && a[4] == 0 {
                    if !self.world.uc3_start_london_escape([self.object(a[0]), self.object(a[1])], a[2]) {
                        self.inner.error("start-melee-action: no live London pair at escape dispatch".into());
                    }
                } else {
                    self.inner.error(format!("start-melee-action: unresolved original request {:08x}",a[2]));
                }
                ok(0)
            }
            // 7cdd50 passes default 1 to the optional Boolean reader.
            // 83911c -> 7d1558 reads the current controller request (a
            // logical SID when an alias owner actually issued one). Do
            // not convert a physical source clip into a grapple phase.
            "get-object-anim" if dc.uc3 && n >= 1 && (n == 1 || a[1] != 0) => {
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
            // 6023C4 and 6023DC resolve actual object receipts, not
            // a locator authored on an unspawned template. 602604
            // returns the native zero result for an absent object.
            "get-facing-angle" if dc.uc3 => {
                let locate = |id| {
                    let object = self.object(id);
                    self.world.object_spawned(object).then(|| self.world.locator(object)).flatten()
                };
                let (Some((p, q)), Some((target, _))) = (locate(a[0]), locate(a[1])) else {
                    return ok(0);
                };
                let d = Vec3::from(target) - Vec3::from(p);
                ok(retail_facing_angle(glam::Quat::from_array(q), d).to_bits())
            }
            // 6081F0 resolves both live object roots and tests their
            // projected rear cone before a separate spine fallback.
            // Only the authored Victorian standing root branch is bound.
            "back-attack-check" if dc.uc3 && !dc.uc1 && n == 3 => {
                ok(u32::from(self.world.uc3_victorian_back_attack_root(
                    self.object(a[0]), self.object(a[1]), f32::from_bits(a[2]))))
            }
            // 602F70 publishes the keyed player selector, not the NPC slot.
            // 602FF0 -> 9B0DA4: weight 1, priority 100, extra ticks 0.
            // 9B0E18..24 stamps world clock +136 plus 9 ticks, inclusive
            // at 9B07AC..7C4. The tutorial renews this only while it owns it.
            "melee-force-player-attack-list" if dc.uc3 => {
                let list = if n > 0 { a[0] } else { 0 };
                self.inner.settings.insert(UC3_PLAYER_ATTACK_LIST,
                    Setting::uc3_through_tick(list, self.world.now(), 9));
                ok(0)
            }
            // 50B438 supplies a constant true; the authored native takes
            // no argument. 9B0EE4 publishes the Boolean override through
            // the same inclusive tick+9 setting clock, independently of
            // the player's attack-list selector.
            "player-enable-brawl-mode" if dc.uc3 => {
                self.inner.settings.insert(UC3_PLAYER_BRAWL,
                    Setting::uc3_through_tick(1, self.world.now(), 9));
                ok(0)
            }
            // 6016C4 -> 620DE8 reads the effective override, with the
            // fresh default at +606 initialized false (4EFF94). This
            // does not manufacture the missing brawl action controllers.
            "brawl-mode-active?" if dc.uc3 => {
                ok(u32::from(self.inner.settings.get(&UC3_PLAYER_BRAWL)
                    .is_some_and(|s|s.active(self.inner.frame, self.world.now()) && s.value != 0)))
            }
            // BCAS25009 601E8C sets the base byte to true then supplies
            // a short false override. Its setter has no arguments. Training
            // has to renew it, not permanently spoil later chapters.
            "melee-disable-neckbreak" if dc.uc3 => {
                self.inner.settings.insert(UC3_STEALTH_TRAINING_GATE,
                    Setting::uc3_through_tick(0, self.world.now(), 9));
                ok(0)
            }
            // 603A84 resolves the explicit Player and his +4C4 component.
            // 60CA94 takes its seconds from the installed melee symbol.
            // 623F90 stamps the 300 Hz game tick; 6240F4 truncates duration
            // to ticks and rejects on elapsed strictly below that value.
            "player-delay-air-punch" if dc.uc3 && !dc.uc1 => {
                if n > 0 && let Some(&t) = dc.symbols.get(&0xa084_d0d1)
                    && dc.mem.type_of(t)? == 0x0f18_2ec3 {
                    let seconds = dc.mem.f32(t)?;
                    if seconds.is_finite() && seconds >= 0. {
                        let owner = self.object(a[0]);
                        self.world.uc3_delay_air_punch(owner, (seconds*300.) as u64);
                    }
                }
                ok(0)
            }
            // 6016A0 reads 1284668+62, initially true (629D34 -> 6285F4).
            // The selector consumes this Boolean; no action is started here.
            "melee-neckbreak-enabled?" if dc.uc3 => {
                ok(u32::from(self.inner.settings.get(&UC3_STEALTH_TRAINING_GATE)
                    .filter(|s|s.active(self.inner.frame,self.world.now()))
                    .is_none_or(|s|s.value != 0)))
            }
            // 0x606b5c -> 0xa7088, component byte +153.
            "disable-melee-finisher" if dc.uc3 => {
                let who = self.arg_or_self(a, n, 0);
                if let Some(agent) = self.world.agents().and_then(|agents| agents.get_mut(who)) {
                    agent.finisher_disabled = true;
                }
                ok(0)
            }
            // 607E2C resolves this Character, then 62BA9C reads the
            // active melee owner's event-94 sample or action bit 8.
            "character-in-uninterruptible-melee-move?" if dc.uc3 => {
                let who = self.arg_or_self(a, n, 0);
                // Do not authorise an interrupt by inventing an answer
                // for a live owner whose timeline is not implemented.
                ok(u32::from(self.world.uc3_melee_interrupt_lock(who).unwrap_or(true)))
            }
            // The native predicates inspect the current base graph SID,
            // not horizontal speed, vertical velocity or the camera input.
            "player-is-running?" | "player-is-landing-from-fall?" if dc.uc3 => {
                let states = if name == "player-is-running?" {
                    &crate::player::UC3_MELEE_RUNNING
                } else {
                    &crate::player::UC3_MELEE_LANDING
                };
                ok(u32::from(self.world.uc3_live_melee_base_state().is_some_and(|s|states.contains(&s))))
            }
            // BCAS25009 603B44 -> 92C9FC matches action-class SIDs,
            // unlike the previous two queries, which read base graph SIDs.
            "player-is-hanging?" if dc.uc3 => {
                let current = self.world.player_state();
                let original_hang_class = matches!(current,
                    Some(0xd69d_cc37 | 0x3eaf_fc07 | 0x16b3_2ade)); // Edge, EdgeAimNew, PeekOver
                ok(u32::from(original_hang_class && self.world.uc3_live_melee_base_state().is_some()))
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
            // The original calls return zero regardless of admission.
            // Stage owns actor generation, the original typed config
            // library, and the separately selected finite slot.
            "npc-assign-demeanor" | "npc-force-demeanor" if dc.uc3 => {
                let who=self.arg_or_self(a,n,0);
                let assign=name=="npc-assign-demeanor";
                let slot=a.get(1).copied().filter(|_|n>=2).unwrap_or(0);
                let assigned=a.get(2).copied().filter(|_|n>=3);
                if (!assign || assigned.is_some())
                    && !self.world.uc3_npc_demeanor_request(who,slot,assigned.filter(|_|assign))
                {
                    self.inner.error(format!("{name}: unsupported UC3 demeanor owner {who:#010x}, slot {slot}"));
                }
                ok(0)
            }
            // 13B078 and 13B2F8 -> DA5F0: enable/disable the actor's
            // scripted AI binding, not the distinct Off controller.
            "npc-set-ai-mode-interrupt" | "npc-set-ai-mode-default-interrupt"
                if dc.uc3 && !dc.uc1 && n == 1
                    && self.object(a[0]) == sid("npc-first-pass-stealth-4") =>
            {
                self.world.uc3_victorian_ai_interrupt(
                    self.object(a[0]), name == "npc-set-ai-mode-interrupt");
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
                        "npc-set-ai-mode-off" | "npc-set-ai-mode-default" => {
                            agent.ai_off = name == "npc-set-ai-mode-off";
                            agent.uc3_ai_interrupt = false;
                        }
                        // 0x137258: two adjacent initiative bits at NPC+1400.
                        "npc-set-can-initiate-melee" => agent.melee_initiative = Some(crate::npc::RetailMeleeInitiative::from_setting(enabled)),
                        // 0x602250: the focusable's bit 58 is inverted.
                        _ => agent.melee_blocked = !enabled,
                    }
                }
                ok(0)
            }
            // 13B608 reads the current target-identity visibility byte
            // (156FFC), not the accumulated/confirmed contact rank.
            // Only the exact ordinary Chateau guard→Player sensor is served.
            "npc-can-see?" if dc.uc3 && !dc.uc1 && n == 2
                && self.arg_or_self(a, n, 0) == sid("npc-cha-grounds-north-4")
                && self.arg_or_self(a, n, 1) == sid("player") =>
            {
                ok(u32::from(self.world.uc3_current_visibility(
                    self.arg_or_self(a, n, 0), self.arg_or_self(a, n, 1))))
            }
            // 13B9B4: the real two-object visual *script* report,
            // not a sight ray, combat-mode override, or Vox request.
            "npc-add-visual-combat-contact" if dc.uc3 && !dc.uc1 && n==2
                && self.arg_or_self(a,n,1)==sid("player") =>
            {
                let player=sid("player");
                let who=self.arg_or_self(a,n,0);
                if !self.world.object_spawned(player) || self.world.player_focus_ignored() {
                    return ok(0);
                }
                let generation=self.world.binding_generation(player);
                let now=(self.world.now()*300.).round() as u64 as u32;
                if let Some(agents)=self.world.agents() {
                    agents.uc3_script_visual_player(who,generation,now);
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
                            // Retain the proof of the original class-5 script report separately.
                            agent.record_uc3_script_combat_contact(target);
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
        now: f64,
    }
    impl World for Probe {
        fn now(&self) -> f64 {
            self.now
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
        let mut w = Probe { now: 1., ..Probe::default() };
        for id in [7, 8] {
            w.actors
                .agents
                .insert(id, Agent::new([0.; 3], [0., 0., 0., 1.]));
        }
        (Runtime::new(dc), w)
    }
    #[test]
    fn uc3_player_attack_override_renews_on_game_ticks_only() -> Result<()> {
        let (mut rt, mut w) = setup();
        let key = UC3_PLAYER_ATTACK_LIST;
        rt.call_for_test(&mut w, "melee-force-player-attack-list", &[0xcac6_7fb8])?;
        assert_eq!(rt.setting_at(key, 1. + 9. / 300.), Some(0xcac6_7fb8));
        assert_eq!(rt.setting_at(key, 1. + 10. / 300.), None);
        // Repeated host frames while paused do not consume world time.
        for _ in 0..16 { rt.tick(&mut w)?; }
        assert_eq!(rt.setting_at(key, w.now()), Some(0xcac6_7fb8));
        w.now = 1. + 8. / 300.;
        rt.call_for_test(&mut w, "melee-force-player-attack-list", &[0xcac6_7fb8])?;
        assert_eq!(rt.setting_at(key, 1. + 17. / 300.), Some(0xcac6_7fb8));
        assert_eq!(rt.setting_at(key, 1. + 18. / 300.), None);
        rt.call_for_test(&mut w, "melee-force-player-attack-list", &[0])?;
        assert_eq!(rt.setting_at(key, w.now()), Some(0));
        Ok(())
    }
    #[test]
    fn uc3_script_factions_stay_separate_from_uc2_role_ids() -> Result<()> {
        use crate::npc::RetailUc3Faction as F;
        let (mut rt, mut w) = setup();
        w.actors.get_mut(7).unwrap().faction = Some(1);
        rt.call_for_test(&mut w, "set-object-faction", &[7, 3])?;
        assert_eq!(w.actors.get(7).unwrap().uc3_faction, Some(F::SOLDIER));
        assert!(w.actors.get(7).unwrap().can_oppose_player());
        rt.call_for_test(&mut w, "set-object-faction", &[7, 7])?;
        assert_eq!(w.actors.get(7).unwrap().uc3_faction, Some(F::CUTTER));
        assert!(!w.actors.get(7).unwrap().can_oppose_player());
        rt.call_for_test(&mut w, "set-object-faction", &[7, 17])?;
        assert_eq!(w.actors.get(7).unwrap().uc3_faction, F::new(17));
        assert_eq!(w.actors.get(7).unwrap().faction, Some(1));
        rt.call_for_test(&mut w, "set-object-faction", &[7, 18])?;
        assert_eq!(w.actors.get(7).unwrap().uc3_faction, F::new(17));
        rt.call_for_test(&mut w, "npc-set-to-player-faction", &[7])?;
        assert_eq!(w.actors.get(7).unwrap().uc3_faction, Some(F::PLAYER));
        assert!(w.actors.get(8).unwrap().uc3_faction.is_none());
        Ok(())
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
        assert_eq!(rt.setting_at(UC3_PLAYER_ATTACK_LIST, w.now()), Some(88));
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
        assert_eq!(actor.uc3_confirmed_contact_kind(player), Some(crate::npc::RetailContactKind::ScriptCombat));
        assert!(w.actors.get(8).unwrap().uc3_confirmed_contact_kind(player).is_none());
        assert!(w.actors.override_contact(8, player,3,None));
        assert!(w.actors.get(8).unwrap().has_confirmed_contact(player));
        assert!(w.actors.get(8).unwrap().uc3_confirmed_contact_kind(player).is_none(),
            "a common status-3 report is not an original class-5 script source");
        assert!(w.actors.override_contact(7, player,3,None));
        assert!(w.actors.get(7).unwrap().uc3_confirmed_contact_kind(player).is_none(),
            "an untyped refresh cannot preserve the exact class-5 witness");
        rt.call_for_test(&mut w, "npc-add-combat-contact", &[7, player])?;
        w.actors.on_defeat(7);
        assert!(w.actors.get(7).unwrap().uc3_confirmed_contact_kind(player).is_none());

        Ok(())
    }
}
