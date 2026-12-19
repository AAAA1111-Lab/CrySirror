// SPDX-License-Identifier: MPL-2.0
//! Natives that only Uncharted 1 registers (`native_names::UC1_NATIVES`).
//! Each arm names the PPU entry of the owner-supplied UC1 `EBOOT.elf`
//! (native calling convention `fn(result*, argc, args*)`, as in UC2).
use super::Ctx;
use crate::dc::{Dc, sid};
use crate::script::{MAX_ARGS, Status};
use anyhow::Result;

type Reply = Option<(u32, Status)>;

/// `sid("debug")`: the optional second argument of the module loaders.
const DEBUG: u32 = 0xa4dd_ded4;

impl super::Inner {
    fn request_uc1_module(&mut self, file: &str, optional: bool) -> bool {
        let stem = file.strip_suffix(".bin").unwrap_or(file);
        let id = sid(stem);
        if !self
            .uc1_module_catalog
            .get(&id)
            .is_some_and(|name| name == stem)
        {
            if !optional {
                self.errors
                    .push(format!("UC1 module {file:?} is not installed"));
            }
            return false;
        }
        self.module_requests.push(id);
        true
    }
}

// The compact host path evaluates the attested message wrapper using the
// same task identity and real side status as the original region lambda.
// Exact callback opcodes avoid depending on a replacement global symbol.
pub(crate) fn jungle_cover_task_active(dc: &Dc, tasks: &crate::task::Graph) -> Result<bool> {
    uc1_authored_task_active(dc, tasks, sid("jungle-a-1"), sid("encounter-1"))
}

pub(crate) fn temple_climb_task_active(dc: &Dc, tasks: &crate::task::Graph) -> Result<bool> {
    uc1_authored_task_active(dc, tasks, sid("temple-0"), sid("temple-found"))
}

fn uc1_authored_task_active(dc: &Dc, tasks: &crate::task::Graph, chapter: u32, task: u32) -> Result<bool> {
    let Some(module) = dc.module(sid("region")) else { return Ok(false) };
    let Some((_, lambda)) = module.entries.iter().find(|(name, _)| *name == sid("task-active?")) else {
        return Ok(false);
    };
    let m = &dc.mem;
    if m.type_of(*lambda)? != crate::dc::TYPE_SCRIPT_LAMBDA { return Ok(false); }
    let (code, statics) = (m.u32(*lambda)?, m.u32(*lambda + 4)?);
    const CODE: [u32; 20] = [
        0x16004000, 0x16014100, 0x0c020000, 0x09020200, 0x15020200, 0x16030000,
        0x16040100, 0x16400300, 0x16410400, 0x1c020202, 0x18030200, 0x2f130300,
        0x0c030100, 0x09030300, 0x15030300, 0x18040200, 0x16400400, 0x1c030301,
        0x2d130000, 0x00020300,
    ];
    if CODE.into_iter().enumerate().any(|(i, word)| m.u32(code + 4 * i as u32).ok() != Some(word))
        || m.u32(statics)? != sid("task-find") || m.u32(statics+4)? != sid("task-subnode-active?") {
        return Ok(false);
    }
    let Some((node, sub)) = tasks.find_in_node(chapter, task) else {
        return Ok(false);
    };
    tasks.uc1_subnode_running(dc, tasks.nodes[node].subnodes[sub].address)
}

impl Ctx<'_> {
    pub(super) fn uc1_native(
        &mut self,
        dc: &mut Dc,
        name: &str,
        a: &[u32; MAX_ARGS],
        n: usize,
    ) -> Result<Reply> {
        let ok = |v: u32| Ok(Some((v, Status::Continue)));
        match name {
            // BCUS98103 18c638 submits the first raw mode StringId
            // to the current player's property owner (19b0f0). The
            // stock one-arg branch clears that owner's speed override
            // (19a478); the sequel's "no longer supported" is unrelated.
            // 18c700 routes the second float via 19a8e0. Original
            // Amazon walk-before-movie enters/exits with the unchanged
            // unit multiplier. Other scaling remains unsupported.
            "set-walk-mode" if dc.uc1 => {
                if (n==1 || n==2 && a[1]==1f32.to_bits()) && (a[0] == sid("walk") || a[0] == sid("run")) {
                    self.world.uc1_request_walk_mode(a[0]);
                } else {
                    self.inner.error("UC1 set-walk-mode: unsupported property arguments".into());
                }
                ok(0)
            }
            // 18a1f8/18a238 post to the live OldPlayer receiver;
            // SurfaceSwimController 2f8918/2f8928 writes its +72 byte.
            "swim-disable" | "swim-enable" if dc.uc1 => {
                self.world.uc1_set_swim_enabled(name == "swim-enable");
                ok(0)
            }
            // Raw StringId, not a pointer. The original wrapper at
            // 0x1884b0 returns zero regardless of scheduler admission.
            "display-message-id" if dc.uc1 => {
                if n >= 1 {
                    let conditional_active = match a[0] {
                        crate::hud::UC1_JUNGLE_COVER_HINT => jungle_cover_task_active(dc, &self.inner.tasks)?,
                        crate::hud::UC1_TEMPLE_CLIMB_HINT => temple_climb_task_active(dc, &self.inner.tasks)?,
                        _ => false,
                    };
                    self.inner.uc1_messages.submit(a[0], self.world.now(), conditional_active);
                }
                ok(0)
            }
            // These wrappers pass raw StringIds and always return zero.
            // Do not route them to the sequel's modal/tutorial manager.
            "kill-message-id" | "hide-message-id" | "unhide-message-id" if dc.uc1 => {
                if n >= 1 {
                    match name {
                        "kill-message-id" => self.inner.uc1_messages.kill(a[0]), // 0x1883f0 -> 0xf59a0
                        "hide-message-id" => self.inner.uc1_messages.hide(a[0], true), // 0x188470 -> 0xf5918
                        _ => self.inner.uc1_messages.hide(a[0], false), // 0x188430 -> 0xf5f80
                    }
                }
                ok(0)
            }
            // The original 0x18b800/0x1925e0 key initializer
            // 0x3ebb88 copies the raw StringId (not a string pointer).
            // Both operations address the same global atom table. Missing
            // reads are false; any nonzero setting becomes a boolean true.
            "ai-atom?" if dc.uc1 => {
                ok(u32::from(n >= 1 && self.inner.uc1_ai_atoms.contains(&a[0])))
            }
            "ai-atom-set!" if dc.uc1 => {
                if n >= 2 {
                    if a[1] != 0 {
                        self.inner.uc1_ai_atoms.insert(a[0]);
                    } else {
                        self.inner.uc1_ai_atoms.remove(&a[0]);
                    }
                }
                ok(0)
            }
            // 0x189830 -> 0x3a5da8 -> 0x3a5be0. The set_atom
            // event (0x26b20e77) hashes two literal C strings; exactly
            // "true" (0xbef71bac) sets, and the other branch clears.
            // Both this and ai-atom-set! address 0x1067e7b0 via the native
            // lookup table at 0x407368. No other AI events are inferred.
            "send-ai-event" if dc.uc1 && n == 3 && a[..3].iter().all(|v| *v != 0)
                && sid(&dc.mem.cstr(a[0])?) == sid("set_atom") => {
                let key = sid(&dc.mem.cstr(a[1])?);
                if sid(&dc.mem.cstr(a[2])?) == sid("true") {
                    self.inner.uc1_ai_atoms.insert(key);
                } else {
                    self.inner.uc1_ai_atoms.remove(&key);
                }
                ok(0)
            }
            // 0x18f198 -> 0xd9470 resolves a C string, not the
            // shared UC2 raw SID. 0x18f230 rejects a live weak handle;
            // 0x18f2c8 asks the factory and returns its actual result.
            // The argument-dependent extra form isn't used by the
            // proved Jungle bytecode and is outside this binding.
            "spawn-entity" if dc.uc1 => {
                if n != 1 || a[0] == 0 { return ok(0); }
                let name = dc.mem.cstr(a[0])?;
                if name.is_empty() { return ok(0); }
                let id = sid(&name);
                ok(u32::from(!self.world.object_spawned(id)
                    && self.world.spawn(id) && self.world.object_spawned(id)))
            }
            // 18f000 resolves a literal unspawned spawner. After its
            // real factory succeeds 18f164 submits ae21cbbf, then returns
            // one independently of that event's downstream outcome.
            "spawn-npc-in-combat" if dc.uc1 => {
                if n != 1 || a[0] == 0 { return ok(0); }
                let name = dc.mem.cstr(a[0])?;
                ok(u32::from(!name.is_empty() && self.world.uc1_jungle_combat_birth(sid(&name))))
            }
            // 0x195148 -> 0x3db040 resolves the literal named NPC;
            // its script argument is a Boolean word (any nonzero true).
            // +0x1db0 is the original vitality component's lethal toggle,
            // not the sequel AI parameter or a renderer's visibility bit.
            "npc-set-can-die" if dc.uc1 => {
                if n >= 2 && let Some(control) = self.world.uc1_npc_control(a[0]) {
                    control.vitality.can_die = a[1] != 0;
                }
                ok(0)
            }
            // 0x194a70 -> 0x3db040; if the named live NPC exists,
            // 0x194abc stores the literal fighting mode at +0x2bf0.
            "npc-set-fighting-mode" if dc.uc1 => {
                if n >= 2 && let Some(control) = self.world.uc1_npc_control(a[0]) {
                    control.fighting_mode = Some(a[1]);
                }
                ok(0)
            }
            // UC1 0x18b780 -> 0xd9c68 tests the looked-up resident NPC's
            // +0x68 bit 21. Failed lookup returns false, unlike the shared
            // UC2 branch which can additionally read a killed spawner flag.
            // 0xa2530 compares the raw StringId against the NPC name table.
            "npc-killed?" if dc.uc1 => {
                ok(u32::from(n >= 1 && self.world.uc1_npc_killed(a[0])))
            }
            // 0x192400 takes a literal C string (not the later title's
            // StringId or implicit caller). Success means it found the
            // live NC; the native itself returns 1 after dispatch even
            // when the vitality component vetoes death.
            "npc-die" if dc.uc1 => {
                let literal = if n == 0 || a[0] == 0 { None }
                    else { Some(dc.mem.cstr(a[0])?) };
                let accepted = literal.as_deref().is_some_and(|s| !s.is_empty()
                    && self.world.uc1_scripted_npc_die(sid(s), n > 1 && a[1] != 0));
                ok(u32::from(accepted))
            }
            // 0x1888c0 reports whether the call had both arguments. The
            // manager (0x396c68) only changes matching resident units.
            "set-water-state" if dc.uc1 => {
                if n < 2 {
                    return ok(0);
                }
                self.world.set_water_enabled(a[0], a[1] != 0)?;
                ok(1)
            }
            // 0x188828 / 0x397448: missing units read as disabled.
            "get-water-state" if dc.uc1 => ok(u32::from(n > 0 && self.world.water_enabled(a[0]))),
            // 190cc0 -> 395d68: exactly the original numeric unit
            // address, plus a 12-byte offset, not a scene entity. A valid
            // invocation returns true even when the ID does not exist.
            "set-water-offset" if dc.uc1 => {
                if n < 2 || a[1] == 0 { return ok(0); }
                let offset = [dc.mem.f32(a[1])?, dc.mem.f32(a[1] + 4)?, dc.mem.f32(a[1] + 8)?];
                self.world.uc1_set_water_offset(a[0], offset);
                ok(1)
            }
            // 18cd80 -> 397070 returns a newly allocated 12-byte vector,
            // initialized to zero on a missing ID, not a null result.
            "get-water-offset" if dc.uc1 => {
                if n == 0 { return ok(0); }
                let at = dc.mem.alloc(12)?;
                for (index, component) in self.world.uc1_water_offset(a[0]).into_iter().enumerate() {
                    dc.mem.write_u32(at + 4 * index as u32, component.to_bits())?;
                }
                ok(at)
            }
            // 0x18f618/0x18f640..0x18f6e0 passes the literal region
            // name with the player query event; null/empty returns 0.
            // OldPlayer's recipient 0x2c6ea8 queries 0x151ef0: this
            // looks up the region ID in the live contact list, not in a
            // newly sampled shape. UC2 instead passes a raw StringId.
            "player-in-region?" if dc.uc1 => {
                if n == 0 || a[0] == 0 { return ok(0); }
                let region = dc.mem.cstr(a[0])?;
                ok(u32::from(!region.is_empty() && self.world.uc1_player_in_region(sid(&region))))
            }
            // 0x18b8a8 -> 0x51c130 only accepts the active status,
            // not UC2's earlier eligible/running predicate.
            "task-subnode-active?" if dc.uc1 => {
                ok(u32::from(n > 0 && self.inner.tasks.uc1_subnode_running(dc, a[0])?))
            }
            // These UC1 wrappers address an authored spawner, not an
            // actor alias. 0x198828 sends mode as literal C string,
            // duration as f32, signed priority and boolean separately.
            "camera-disable-all" if dc.uc1 => {
                // 0x18b4b0 -> OldPlayer 0x2c6280 -> 0x2db7c8.
                self.world.uc1_camera_command(crate::uc1_camera::Command::DisableAll, None);
                ok(0)
            }
            "camera-enable" | "camera-disable" | "camera-abandon" | "camera-fade-out" if dc.uc1 => {
                use crate::uc1_camera::{Command, Request};
                if n == 0 || a[0] == 0 { return ok(0); }
                let name_arg = dc.mem.cstr(a[0])?;
                if name_arg.is_empty() { return ok(0); }
                let spawner = sid(&name_arg);
                let command = match name {
                    "camera-enable" => {
                        let mode = if n > 1 && a[1] != 0 { sid(&dc.mem.cstr(a[1])?) } else { 0 };
                        let seconds = if n > 2 { f32::from_bits(a[2]) } else { 0.5 };
                        if !seconds.is_finite() { return ok(0); }
                        Command::Enable(Request {
                            spawner, mode, seconds,
                            priority: if n > 3 { a[3] as i32 } else { 0 },
                            fallback: n > 4 && a[4] != 0,
                        })
                    }
                    "camera-disable" | "camera-fade-out" => {
                        let seconds = if n > 1 { f32::from_bits(a[1]) } else { 0.5 };
                        if !seconds.is_finite() { return ok(0); }
                        if name == "camera-disable" { Command::Disable { spawner, seconds } }
                        else { Command::FadeOut { spawner, seconds } }
                    }
                    _ => Command::Abandon { spawner },
                };
                let fixed_default = match command {
                    Command::Enable(request) if request.mode == sid("fixed") => crate::uc1_camera::fixed_default(dc),
                    _ => None,
                };
                self.world.uc1_camera_command(command, fixed_default);
                ok(0)
            }
            // 0x18ff70 -> 0xd51a0 resolves a literal name, then
            // virtual +0x30 returns the live object's current state SID.
            // An unloaded spawner (or a same-name UC2 process) is not one.
            "get-object-state" if dc.uc1 => {
                if n == 0 || a[0] == 0 { return ok(0); }
                let name = dc.mem.cstr(a[0])?;
                if name.is_empty() { return ok(0); }
                ok(self.world.uc1_object_state(&name).unwrap_or(0))
            }
            // UC1 retail 0x18d200 -> 0xd9470 takes the literal C string
            // and snapshots its world frame (0xa2bf8 computes the matrix;
            // 0x6ad3c0 produces the 32-byte rigid transform).
            // The shared UC2 arm instead accepts a StringId and can
            // retain a binding. Do not interpret a UC1 string pointer as an id.
            "get-spawner-locator" if dc.uc1 => {
                if n == 0 || a[0] == 0 {
                    self.inner
                        .error("UC1 get-spawner-locator: missing spawner name".into());
                    return ok(0);
                }
                let spawner = dc.mem.cstr(a[0])?;
                let Some(((position, rotation), _)) = self.world.spawner_locator(sid(&spawner))
                else {
                    self.inner
                        .error(format!("UC1 get-spawner-locator: no spawner {spawner:?}"));
                    return ok(0);
                };
                ok(super::rail_natives::alloc_frame(dc, position, rotation)?)
            }
            // 18cfa8 -> 89000 -> 373e58: resolve a live object, then
            // look up its named animation's authored apReference at phase
            // zero. This is not a spawner transform or generic object pose.
            "get-ap-ref-locator" if dc.uc1 => {
                if n < 2 || a[0] == 0 || a[1] == 0 { return ok(0); }
                let object = dc.mem.cstr(a[0])?;
                let clip = dc.mem.cstr(a[1])?;
                let Some((position, rotation)) = self.world.uc1_action_pack_reference(sid(&object), sid(&clip))
                else { return ok(0); };
                ok(super::rail_natives::alloc_frame(dc, position, rotation)?)
            }
            // UC1 direct play-animation 0x187b90 -> 0x186e60:
            // literal object/clip, optional rate, default secondary float,
            // zero flags and optional frame. Independently mapped form from
            // dive-boat attack-a's idle row. The IGC-owned variant also
            // installs a current-track binding and is deliberately separate.
            "play-animation" if dc.uc1 => {
                if !(2..=6).contains(&n)
                    || a[0] == 0
                    || a[1] == 0
                    || (n >= 5 && a[4] != 0)
                {
                    self.inner
                        .error("UC1 play-animation: unsupported arguments".into());
                    return ok(0);
                }
                let object = dc.mem.cstr(a[0])?;
                let clip = dc.mem.cstr(a[1])?;
                let rate = if n >= 3 { f32::from_bits(a[2]) } else { 1. };
                if object.is_empty() || clip.is_empty() || !rate.is_finite() {
                    return ok(0);
                }
                let fade = if n >= 4 { f32::from_bits(a[3]) } else { 0. };
                // Player +0x16c is CutsceneController (0x2c2034,
                // 0x223968), not the sequel's primary ScriptController.
                // It initializes LocoBlendNode's "fader" +100 with this
                // native field (0x22562c, 0x382aec, 0x37dddc).
                let sinking_reaction = n == 5 && object == "player"
                    && clip == crate::uc1_encounter::SINKING_HERO_CLIP
                    && rate == 1. && fade == 0.2;
                if (fade != 0. && !sinking_reaction)
                    || (sinking_reaction && (!self.world.level_spawned(sid("dive-boat"))
                        || !self.world.level_spawn_player_ready()))
                {
                    self.inner.error("UC1 play-animation: unsupported arguments or missing owner".into());
                    return ok(0);
                }
                let locator = if n < 6 || a[5] == 0 {
                    None
                } else {
                    dc.mem.bytes(a[5], 32)?;
                    Some(Self::frame(dc, a[5])?)
                };
                let options = crate::ss::Animate {
                    rate: Some(rate),
                    blend_in: sinking_reaction.then_some(fade),
                    // No explicit end-fade field in the admitted literal.
                    blend_out: sinking_reaction.then_some(0.),
                    locator,
                    ..Default::default()
                };
                ok(u32::from(self.world.animate(
                    sid(&object),
                    sid(&clip),
                    &options,
                )))
            }
            // UC1 send-event 0x198018 consumes two literal strings in
            // order (event, receiver), not two StringIds. 0x1980f0 looks
            // up the live receiver before 0x198128 hashes the event name.
            // The marshaller 0x1979c8 case 4 (0x197ca8) copies one
            // C-string as a type-7 record. Admit the exact Temple
            // hanging-lamp flag; do not reinterpret other payloads.
            "send-event" if dc.uc1 => {
                let string_payload=n==4 && a[2]==4 && a[3]!=0;
                if (n!=2&&!string_payload) || a[0] == 0 || a[1] == 0 {
                    self.inner
                        .error("UC1 send-event: unsupported arguments".into());
                    return ok(0);
                }
                let event = dc.mem.cstr(a[0])?;
                let receiver = dc.mem.cstr(a[1])?;
                if event.is_empty() || receiver.is_empty() {
                    return ok(0);
                }
                let target = sid(&receiver);
                if self.inner.process(target).is_none() && !self.world.object_spawned(target) {
                    return ok(0);
                }
                if string_payload {
                    let payload=dc.mem.cstr(a[3])?;
                    if event!="set-flag" || payload!="on-fire"
                        || !crate::uc1_amazon_intro::BRAZIERS_LAMPS.contains(&receiver.as_str())
                    {
                        self.inner.error("UC1 send-event: unsupported string payload".into());
                        return ok(0);
                    }
                    // The mounted native receivers use the normalized
                    // StringId of the type-7 value. There is no second
                    // argument encoding true on the actual IGC ABI.
                    return ok(self.send(sid(&event),target,vec![sid(&payload)]));
                }
                ok(self.send(sid(&event), target, Vec::new()))
            }
            // Retail script-load 0x18b5b8 calls 0x553d8; script-try-load
            // 0x18b550 calls 0x553b0. Both return the loader's success
            // byte, but only the required entry emits a failure diagnostic.
            // Particle variants similarly use separate entry points
            // (0x52a20 and 0x529d8). The optional debug allocator remains
            // one shared heap in CrySirror. Present files are still mapped
            // at the existing Game boundary, not synchronously in the VM.
            "script-load"
            | "script-try-load"
            | "particle-load"
            | "particle-try-load"
            | "script-load-render-settings"
                if dc.uc1 =>
            {
                if n == 0 || a[0] == 0 {
                    return ok(0);
                }
                let file = dc.mem.cstr(a[0])?;
                let _debug = n > 1 && a[1] == DEBUG;
                let installed = self.inner.request_uc1_module(
                    &file,
                    matches!(name, "script-try-load" | "particle-try-load"),
                );
                ok(u32::from(installed))
            }
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ss::Runtime;

    #[derive(Default)]
    struct LocatorProbe {
        calls: Vec<(u32, u32, crate::ss::Animate)>,
        lock_state: Option<u32>,
    }

    impl crate::ss::World for LocatorProbe {
        fn now(&self) -> f64 {
            0.
        }
        fn print(&mut self, _: &str) {}
        fn level_spawned(&self, _: u32) -> bool {
            false
        }
        fn object_spawned(&self, name: u32) -> bool {
            name == sid("pirate-boat-a-1")
        }
        fn spawn(&mut self, _: u32) -> bool {
            false
        }
        fn kill(&mut self, _: u32) -> bool {
            false
        }
        fn locator(&self, _: u32) -> Option<([f32; 3], [f32; 4])> {
            None
        }
        fn spawner_locator(&self, name: u32) -> Option<(([f32; 3], [f32; 4]), Option<u32>)> {
            (name == sid("position-dive-boat-1"))
                .then_some((([1., 2., 3.], [0., 0., 0., 1.]), Some(0x100)))
        }
        fn property(&self, _: u32, _: u32) -> Option<crate::ss::Property> {
            None
        }
        fn fade(&mut self, _: [f32; 3], _: f32, _: f32) {}
        fn camera(&mut self, _: u32, _: f32) {}
        fn player_controls(&mut self, _: bool) {}
        fn sticks(&self, _: u32) -> [f32; 4] {
            [0.; 4]
        }
        fn npc(&self, id: u32) -> Option<bool> {
            match id {
                n if n == sid("resident-dead") => Some(true),
                n if n == sid("resident-alive") => Some(false),
                _ => None,
            }
        }
        fn npc_killed(&self, id: u32) -> bool { id == sid("historical-dead") }
        fn uc1_object_state(&self, name: &str) -> Option<u32> {
            (name == "doorlock-1").then_some(self.lock_state).flatten()
        }
        fn animate(&mut self, object: u32, clip: u32, options: &crate::ss::Animate) -> bool {
            self.calls.push((object, clip, options.clone()));
            true
        }
    }

    #[test]
    fn uc1_get_object_state_requires_a_live_literal_and_returns_the_state_sid() -> Result<()> {
        let mut vm = Runtime::new(Dc::default());
        vm.dc.uc1 = true;
        let mut world = LocatorProbe::default();
        let lock = vm.dc.mem.alloc_str("doorlock-1")?;
        let other = vm.dc.mem.alloc_str("missing")?;
        let empty = vm.dc.mem.alloc_str("")?;
        let query = |vm: &mut Runtime, world: &mut LocatorProbe, args: &[u32]|
            vm.call_for_test(world, "get-object-state", args);
        assert_eq!(query(&mut vm, &mut world, &[lock])?, 0);
        for state in [sid("idle"), sid("fall"), sid("done")] {
            world.lock_state = Some(state);
            assert_eq!(query(&mut vm, &mut world, &[lock])?, state);
            for input in [&[][..], &[0][..], &[empty][..], &[other][..]] {
                assert_eq!(query(&mut vm, &mut world, input)?, 0);
            }
        }
        world.lock_state = None;
        assert_eq!(query(&mut vm, &mut world, &[lock])?, 0);
        Ok(())
    }

    #[test]
    fn uc1_get_spawner_locator_resolves_a_literal_and_snapshots_the_frame() -> Result<()> {
        let mut vm = Runtime::new(Dc::default());
        vm.dc.uc1 = true;
        let mut world = LocatorProbe::default();
        let mut ctx = Ctx {
            inner: &mut vm.inner,
            world: &mut world,
            proc: None,
            wait: crate::ss::Wait::None,
            track: None,
            group_kind: None,
            camera_handoff: None,
            jump: None,
        };
        let mut args = [0; MAX_ARGS];
        args[0] = vm.dc.mem.alloc_str("position-dive-boat-1")?;
        let (at, status) = ctx
            .uc1_native(&mut vm.dc, "get-spawner-locator", &args, 1)?
            .unwrap();
        assert_eq!(status, Status::Continue);
        assert_eq!(
            (0..8)
                .map(|i| vm.dc.mem.f32(at + 4 * i))
                .collect::<Result<Vec<_>>>()?,
            [1., 2., 3., 1., 0., 0., 0., 1.]
        );
        assert!(ctx.inner.bound_frames.is_empty());
        args[0] = vm.dc.mem.alloc_str("missing")?;
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "get-spawner-locator", &args, 1)?,
            Some((0, Status::Continue))
        );
        assert_eq!(ctx.inner.errors.len(), 1);
        Ok(())
    }

    #[test]
    fn uc1_direct_play_animation_submits_a_literal_clip_and_snapshot() -> Result<()> {
        let mut vm = Runtime::new(Dc::default());
        vm.dc.uc1 = true;
        let mut world = LocatorProbe::default();
        let mut ctx = Ctx {
            inner: &mut vm.inner,
            world: &mut world,
            proc: None,
            wait: crate::ss::Wait::None,
            track: None,
            group_kind: None,
            camera_handoff: None,
            jump: None,
        };
        let frame =
            super::super::rail_natives::alloc_frame(&mut vm.dc, [1., 2., 3.], [0., 0., 0., 1.])?;
        let mut args = [0; MAX_ARGS];
        args[0] = vm.dc.mem.alloc_str("pirate-boat-a-1")?;
        args[1] = vm.dc.mem.alloc_str("pirate-boat-a-idle")?;
        args[2] = 1_f32.to_bits();
        args[5] = frame;
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "play-animation", &args, 6)?,
            Some((1, Status::Continue))
        );
        args[4] = 0xff;
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "play-animation", &args, 6)?,
            Some((0, Status::Continue))
        );
        assert_eq!(
            world.calls,
            [(
                sid("pirate-boat-a-1"),
                sid("pirate-boat-a-idle"),
                crate::ss::Animate {
                    rate: Some(1.),
                    locator: Some(([1., 2., 3.], [0., 0., 0., 1.])),
                    ..Default::default()
                }
            )]
        );
        Ok(())
    }

    #[test]
    fn uc1_send_event_hashes_literals_and_only_routes_to_live_receivers() -> Result<()> {
        let mut vm = Runtime::new(Dc::default());
        vm.dc.uc1 = true;
        let mut world = LocatorProbe::default();
        let mut ctx = Ctx {
            inner: &mut vm.inner,
            world: &mut world,
            proc: None,
            wait: crate::ss::Wait::None,
            track: None,
            group_kind: None,
            camera_handoff: None,
            jump: None,
        };
        let mut args = [0; MAX_ARGS];
        args[0] = vm.dc.mem.alloc_str("attack-cmd")?;
        args[1] = vm.dc.mem.alloc_str("pirate-boat-a-1")?;
        // The host queues an unclaimed native event, not a false success.
        ctx.uc1_native(&mut vm.dc, "send-event", &args, 2)?;
        args[1] = vm.dc.mem.alloc_str("missing-boat")?;
        ctx.uc1_native(&mut vm.dc, "send-event", &args, 2)?;
        assert_eq!(
            ctx.inner.native_events,
            [(sid("pirate-boat-a-1"), sid("attack-cmd"), Vec::new())]
        );
        Ok(())
    }

    #[test]
    fn uc1_npc_killed_queries_resident_actor_not_historical_spawner() -> Result<()> {
        let mut vm = Runtime::new(Dc::default());
        vm.dc.uc1 = true;
        let mut ctx = Ctx {
            inner: &mut vm.inner,
            world: &mut LocatorProbe::default(),
            proc: None,
            wait: crate::ss::Wait::None,
            track: None,
            group_kind: None,
            camera_handoff: None,
            jump: None,
        };
        for (name, v) in [("resident-dead", 1), ("resident-alive", 0), ("historical-dead", 0), ("unknown", 0)] {
            let mut args = [0; MAX_ARGS];
            args[0] = sid(name);
            assert_eq!(ctx.uc1_native(&mut vm.dc, "npc-killed?", &args, 1)?, Some((v, Status::Continue)));
        }
        Ok(())
    }

    #[test]
    fn uc1_ai_atoms_store_boolean_state_by_raw_id() -> Result<()> {
        let mut vm = Runtime::new(Dc::default());
        vm.dc.uc1 = true;
        let mut world = LocatorProbe::default();
        let mut ctx = Ctx {
            inner: &mut vm.inner,
            world: &mut world,
            proc: None,
            wait: crate::ss::Wait::None,
            track: None,
            group_kind: None,
            camera_handoff: None,
            jump: None,
        };
        let mut args = [0; MAX_ARGS];
        args[0] = sid("first-flag");
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "ai-atom?", &args, 1)?,
            Some((0, Status::Continue))
        );
        args[1] = 37;
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "ai-atom-set!", &args, 2)?,
            Some((0, Status::Continue))
        );
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "ai-atom?", &args, 1)?,
            Some((1, Status::Continue))
        );
        args[0] = sid("independent-flag");
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "ai-atom?", &args, 1)?,
            Some((0, Status::Continue))
        );
        args[0] = sid("first-flag");
        args[1] = 0;
        ctx.uc1_native(&mut vm.dc, "ai-atom-set!", &args, 2)?;
        assert_eq!(
            ctx.uc1_native(&mut vm.dc, "ai-atom?", &args, 1)?,
            Some((0, Status::Continue))
        );
        Ok(())
    }

    #[test]
    fn uc1_module_presence_and_optional_failure_follow_stock_contract() {
        let mut vm = Runtime::new(Dc::default());
        vm.inner.uc1_module_catalog = [(sid("dc-types"), "dc-types".into())]
            .into_iter()
            .collect::<std::collections::HashMap<_, _>>()
            .into();
        assert!(vm.inner.request_uc1_module("dc-types.bin", false));
        assert!(!vm.inner.request_uc1_module("anim-viewer.bin", true));
        assert!(vm.inner.errors.is_empty());
        assert!(!vm.inner.request_uc1_module("anim-debug.bin", false));
        assert_eq!(vm.inner.module_requests, [sid("dc-types")]);
        assert_eq!(
            vm.inner.errors,
            ["UC1 module \"anim-debug.bin\" is not installed"]
        );
    }
}
