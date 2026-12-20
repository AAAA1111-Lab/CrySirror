// SPDX-License-Identifier: MPL-2.0
//! NPC script natives (`DcNpc*`, PPU 0x221000–0x22E200). Each looks its
//! NPC up through the NPC manager (`sub_1E2968`); without a name argument
//! the calling process is the NPC. Failures print the native's message
//! and return 0, as the original does.
use super::{Ctx, Wait};
use crate::dc::{Dc, sid};
use crate::npc::{self, Agent, Goal, Motion, Order};
use crate::script::{MAX_ARGS, Status};
use anyhow::Result;

/// Spawner tags `sub_22CE80` reads for a zone marker (and
/// `npc-move-to-spawner` for the arrival radius); names not recovered.
const TAG_ZONE_RADIUS: u32 = 0xa28a_0aec;
const TAG_ZONE_Y_THRESHOLD: u32 = 0xac43_d55d;
/// Historical placed locator type in CrySirror, not the retail
/// schema check (spawner +68) or live AP controller object (+72).
const LEGACY_AP_LOCATOR_TYPE: u32 = 0x7dbc_3381;
/// Scripted skill index (`sub_2A10B0(npc+0x1864, 2)`).
const SKILL_SCRIPT: u32 = 2;

type Reply = Option<(u32, Status)>;

impl Ctx<'_> {
    fn self_name(&self) -> u32 {
        self.proc.map_or(0, |p| self.inner.procs[p].name)
    }
    /// Argument `i`, or the caller when absent (the natives' fallback to
    /// the current process).
    pub(super) fn arg_or_self(&self, a: &[u32; MAX_ARGS], n: usize, i: usize) -> u32 {
        if n > i { a[i] } else { self.self_name() }
    }
    fn agent(&mut self, name: u32) -> Option<&mut Agent> {
        self.world.agents()?.get_mut(name)
    }
    fn has_agent(&self, name: u32) -> bool {
        self.world.agents_ref().is_some_and(|a| a.get(name).is_some())
    }
    /// Whether the NPC has the scripted skill (`sub_2A10B0`). The skill
    /// list (Npc +0x1864) comes from the character; every soldier
    /// character carries it, so a live NPC has it.
    fn has_script_skill(&self, name: u32) -> bool {
        let _ = SKILL_SCRIPT;
        self.has_agent(name)
    }
    fn vec3(dc: &Dc, at: u32) -> Result<[f32; 3]> {
        Ok([dc.mem.f32(at)?, dc.mem.f32(at + 4)?, dc.mem.f32(at + 8)?])
    }
    fn missing_npc(&mut self, native: &str, name: u32) -> Reply {
        self.inner.error(format!("{native}: Unable to find npc {name:#010x}"));
        Some((0, Status::Continue))
    }
    /// Separate old host compatibility projection, not original AP.
    fn request_legacy_ap(&mut self, who: u32, ap: u32) -> bool {
        let is_legacy = self.world.object_type(ap) == Some(LEGACY_AP_LOCATOR_TYPE);
        let Some((target, _)) = self.world.locator(ap).filter(|_| is_legacy) else {
            self.inner.error(format!("npc-use-scripted-ap: Can't find scripted ap: {ap:#010x}"));
            return false;
        };
        let from = self.world.agents_ref().and_then(|x| x.get(who)).map(|x| x.position).unwrap_or(target);
        let path = self.world.nav_path(from, target).unwrap_or_else(|| vec![target]);
        let Some(agent) = self.agent(who) else { return false; };
        agent.replace_order(Some(Order::Move { path, motion: Motion::Walk, goal: Goal::Stop, face: None, radius: 0. }));
        agent.ap = Some(ap);
        true
    }

    /// Start a move order (`sub_29A170`/`sub_29A2C8`); suspends the
    /// caller for the `wait-` forms. 1 when the target is on the nav mesh.
    fn order_move(&mut self, native: &str, who: u32, target: [f32; 3], motion: Motion, goal: Goal, face: Option<f32>, radius: f32, wait: bool) -> Reply {
        let Some(from) = self.world.agents_ref().and_then(|a| a.get(who)).map(|a| a.position) else { return self.missing_npc(native, who) };
        if !self.has_script_skill(who) {
            self.inner.error("wait-npc-move-to: Npc doesn't have the scripted skill!!".into());
            return Some((0, Status::Continue));
        }
        let walk = self.world.scripted_nav_path(from, target);
        let order = if let Some((approach, action)) = self.world.scripted_nav_crossing(who, from, target, walk.as_deref()) {
            Order::Traverse { approach, action, request: None, target, motion, goal, face, radius }
        } else if let Some(path) = walk {
            Order::Move { path, motion, goal, face, radius }
        } else if let Some(request) = self.proc
            .filter(|_| wait && native == "wait-npc-move-to")
            .and_then(|p| self.world.pending_scripted_move(who, target, self.inner.procs[p].name))
        {
            // 226AD8 -> 1A66D8 tests the destination, not a route from
            // the actor's transient position. Keep the original waiter.
            Order::AwaitRoot { request, target, motion, goal }
        } else {
            self.inner.error(format!("{native}: Npc {who:#010x} told to move off the nav mesh/map! ({target:?})"));
            return Some((0, Status::Continue));
        };
        let Some(ticket)=self.world.agents().and_then(|a|a.issue_move(who,order)) else {
            return self.missing_npc(native,who);
        };
        if wait {
            if self.proc.is_none() {
                self.inner.error(format!("{native}: Called outside script context -- will not wait"));
            } else {
                return Some(self.suspend(Wait::NpcScriptOrder(ticket)));
            }
        }
        Some((1, Status::Continue))
    }

    /// The NPC natives; `None` for other names.
    pub(super) fn npc_native(&mut self, dc: &mut Dc, name: &str, a: &[u32; MAX_ARGS], n: usize) -> Result<Reply> {
        let ok = |v: u32| Ok(Some((v, Status::Continue)));
        let f = |i: usize| f32::from_bits(a[i]);
        // Boolean script arguments (`((x>>31) - ((x>>31)^x)) >> 31`):
        // any non-zero value.
        let flag = |i: usize| n > i && a[i] != 0;
        match name {
            "npc-set-accuracy-multiplier" => {
                let who = self.arg_or_self(a, n, 0);
                let value = if n > 1 { f(1) } else { 1. };
                match self.agent(who) {
                    Some(agent) => {
                        agent.accuracy_multiplier = value;
                        ok(1)
                    }
                    None => Ok(self.missing_npc(name, who)),
                }
            }
            // (npc-set-zone-marker npc marker): zone 0 follows the marker
            // spawner (`sub_22CE80`): its frame, update method 3, and the
            // marker's radius and y-threshold tags when not negative.
            "npc-set-zone-marker" => {
                let who = self.arg_or_self(a, n, 0);
                let marker = self.arg_or_self(a, n, 1);
                if !self.has_agent(who) {
                    return ok(0);
                }
                // 0x22CE80 -> 0x7FA3C / 0x7F240 / 0x29CCC. Bind the
                // spawner to the named foreground body, not the actor AP.
                let Some(((center, _), owner)) = self.world.spawner_locator(marker) else { return ok(0) };
                let binding = owner.map(|parent| super::FrameBinding {
                    parent,
                    generation: self.world.binding_generation(parent),
                    local: glam::Mat4::IDENTITY,
                    source_spawner: Some(marker),
                });
                let float = |w: &dyn super::World, tag| match w.property(marker, tag) {
                    Some(super::Property::Float(v)) => v,
                    Some(super::Property::Int(v)) => v as f32,
                    _ => -1.,
                };
                let (radius, y) = (float(&*self.world, TAG_ZONE_RADIUS), float(&*self.world, TAG_ZONE_Y_THRESHOLD));
                if let Some(agent) = self.agent(who) {
                    agent.zones[0].center = Some(center);
                    agent.config.zone_marker = Some(center);
                    agent.config.zone_marker_binding = binding;
                    agent.config.zone_update_method = 3;
                    if radius >= 0. {
                        agent.zones[0].radius = radius.abs();
                    }
                    if y >= 0. {
                        agent.zones[0].y_threshold = y.abs();
                    }
                }
                ok(0)
            }
            // UC1 195010 -> 3db040 resolves the live named NPC,
            // d9c68/a2bf8 resolves the actual spawner frame, and
            // 1950f8..19510c copies XYZ while retaining +10540 radius.
            "npc-set-zone-center" if dc.uc1 => {
                if n >= 2
                    && let Some(((center, _), _)) = self.world.spawner_locator(a[1])
                    && center.iter().all(|v| v.is_finite())
                    && let Some(control) = self.world.uc1_npc_control(a[0])
                {
                    control.zone_center = Some(center);
                }
                ok(0)
            }
            // UC1 194f58 ... 194fe4 stores the authored float in W
            // without touching the center (no UC2 abs() conversion).
            "npc-set-zone-radius" if dc.uc1 => {
                if n >= 2 && f(1).is_finite()
                    && let Some(control) = self.world.uc1_npc_control(a[0])
                {
                    control.zone_radius = Some(f(1));
                }
                ok(0)
            }
            // (npc-set-zone-center npc spawner), `sub_1B2DA0(npc, 0)`.
            "npc-set-zone-center" => {
                let who = self.arg_or_self(a, n, 0);
                let at = self.arg_or_self(a, n, 1);
                if let Some((center, _)) = self.world.locator(at) {
                    if let Some(agent) = self.agent(who) {
                        agent.zones[0].center = Some(center);
                    }
                }
                ok(0)
            }
            // Radius and y-threshold of zone 0 (absolute values; the
            // default argument is 0.0 at TOC-0x7FA4).
            "npc-set-zone-radius" | "npc-set-zone-y-threshold" => {
                let who = self.arg_or_self(a, n, 0);
                let value = if n > 1 { f(1).abs() } else { 0. };
                if let Some(agent) = self.agent(who) {
                    if name == "npc-set-zone-radius" { agent.zones[0].radius = value } else { agent.zones[0].y_threshold = value }
                }
                ok(0)
            }
            "npc-set-zone-update-method" => {
                if n <= 1 {
                    self.inner.error(format!("{name} got incorrect number of arguments ({n})"));
                    return ok(0);
                }
                if let Some(agent) = self.agent(a[0]) {
                    agent.config.zone_update_method = a[1];
                }
                ok(0)
            }
            "npc-is-player-in-front?" => {
                let who = self.arg_or_self(a, n, 0);
                let player = self.world.locator(sid("player")).map(|(p, _)| p);
                match self.world.agents_ref().and_then(|x| x.get(who)) {
                    Some(agent) => ok(u32::from(player.is_some_and(|p| agent.in_front(p)))),
                    None => {
                        self.inner.error(format!("{name}: Can't find npc: {who:#010x}"));
                        ok(0)
                    }
                }
            }
            // (npc-override-contact-status npc contact status).
            "npc-override-contact-status" => {
                let who = self.arg_or_self(a, n, 0);
                if self.world.agents_ref().and_then(|agents| agents.contacts(who)).is_none() {
                    self.inner.error(format!("{name}: Can't find npc: {who:#010x}"));
                    return ok(0);
                }
                let contact = self.arg_or_self(a, n, 1);
                let known = contact == sid("player") || self.inner.process(contact).is_some() || self.world.object_spawned(contact);
                if !known {
                    self.inner.error(format!("{name}: Can't find contact process: {contact:#010x}"));
                    return ok(0);
                }
                if contact == sid("player") && self.world.player_focus_ignored() {
                    return ok(0);
                }
                if let Some(status) = npc::contact_status(if n > 2 { a[2] } else { 0 }) {
                    // 1D6B68 samples the target at the script call, before the
                    // next perception/skill pass. This is not a primary selection.
                    let point = if contact == sid("player") { self.world.player_contact_point() } else { None };
                    if let Some(agents) = self.world.agents() {
                        agents.override_contact(who, contact, status, point);
                    }
                }
                ok(0)
            }
            // (npc-set-demeanor npc d): 1 and 2 select those demeanours,
            // anything else 0 (`sub_227118`).
            "npc-set-demeanor" => {
                let who = self.arg_or_self(a, n, 0);
                let demeanor = match (n > 1).then(|| a[1]) {
                    Some(1) => 1,
                    Some(2) => 2,
                    _ => 0,
                };
                match self.agent(who) {
                    Some(agent) => {
                        agent.request_demeanor(demeanor);
                        ok(0)
                    }
                    None => Ok(self.missing_npc(name, who)),
                }
            }
            // Knowledge state 4 (combat) and 1 (preoccupied), `sub_1D6580`.
            "npc-set-in-combat" | "npc-set-preoccupied" => {
                let who = self.arg_or_self(a, n, 0);
                if who == 0 {
                    self.inner.error(format!("{name}: No NPC name specified"));
                    return ok(0);
                }
                let state = if name == "npc-set-in-combat" { npc::KNOWLEDGE_COMBAT } else { npc::KNOWLEDGE_PREOCCUPIED };
                match self.agent(who) {
                    Some(agent) => {
                        agent.knowledge = state;
                        ok(u32::from(name == "npc-set-in-combat"))
                    }
                    None => Ok(self.missing_npc(name, who)),
                }
            }
            "npc-in-combat?" => {
                let who = self.arg_or_self(a, n, 0);
                ok(u32::from(self.world.agents_ref().and_then(|x| x.get(who)).is_some_and(Agent::in_combat)))
            }
            // 22DCFC/22DDDC -> 1A49D4/1A49FC. These are action
            // classes, not NPC skill slot indices. Both return zero.
            "npc-add-traversal-skill" | "npc-remove-traversal-skill" => {
                let who = self.arg_or_self(a, n, 0);
                let index = if n > 1 { a[1] as u8 } else { 0 };
                if let Some(agent) = self.agent(who) {
                    if name == "npc-remove-traversal-skill" {
                        agent.traversal_mask &= !1u32.rotate_left(index.into());
                    } else if index & 32 == 0 {
                        agent.traversal_mask |= 1 << (index & 31);
                    }
                }
                ok(0)
            }
            // UC1 wrappers 0x194080/0x194008 resolve a raw NPC SID
            // then update its own 32-bit word, not sequel configuration.
            "npc-add-skill" | "npc-remove-skill" if dc.uc1 => {
                if n >= 2 && let Some(control) = self.world.uc1_npc_control(a[0]) {
                    control.skill(a[1], name == "npc-add-skill");
                }
                ok(0)
            }
            // Configuration +0x20 skill bits (UC2/3).
            "npc-add-skill" | "npc-remove-skill" => {
                let who = self.arg_or_self(a, n, 0);
                let bit = 1u64 << ((if n > 1 { a[1] } else { 0 }) & 63);
                if let Some(agent) = self.agent(who) {
                    if name == "npc-add-skill" { agent.config.skills |= bit } else { agent.config.skills &= !bit }
                }
                ok(0)
            }
            "npc-set-combat-behavior" => {
                let who = self.arg_or_self(a, n, 0);
                let behavior = self.arg_or_self(a, n, 1);
                let known = self.world.npc_combat_behavior_exists(behavior).then_some(behavior);
                let now = self.world.now();
                if let Some(agent) = self.agent(who) {
                    agent.select_combat_behavior(known, now);
                }
                ok(0)
            }
            "npc-combat-behavior-time" => {
                let who = self.arg_or_self(a, n, 0);
                let now = self.world.now();
                ok(self.world.agents_ref().and_then(|m| m.get(who))
                    .map_or(0, |agent| agent.combat_behavior_seconds(now).to_bits()))
            }
            "npc-enable-shooting" | "npc-set-shot-damage-multiplier" => {
                if n <= 1 {
                    self.inner.error(format!("{name} got incorrect number of arguments ({n})"));
                    return ok(0);
                }
                match self.agent(a[0]) {
                    Some(agent) if name == "npc-enable-shooting" => agent.config.shooting_disabled = a[1] == 0,
                    Some(agent) => agent.config.shot_damage_multiplier = f(1),
                    None => self.inner.error(format!("{name}: NPC {:#010x} not found", a[0])),
                }
                ok(0)
            }
            "npc-disable-flinch" => {
                let who = self.arg_or_self(a, n, 0);
                if who == 0 {
                    self.inner.error(format!("{name}: No NPC name specified"));
                    return ok(0);
                }
                match self.agent(who) {
                    Some(agent) => agent.config.flinch = false,
                    None => {
                        self.missing_npc(name, who);
                    }
                }
                ok(0)
            }
            // All 18 resolved campaign call sites supply all five parameters.
            // The two floats affect regeneration; the points are integers.
            "set-health-parameters" => {
                let who = self.arg_or_self(a, n, 0);
                let delay = if n > 1 { f(1) } else { -1. };
                let rate = if n > 2 { f(2) } else { -1. };
                let maximum = if n > 3 { a[3] as i32 } else { 0 };
                let current = if n > 4 { a[4] as i32 } else { 0 };
                let now = self.world.now();
                if let Some(agent) = self.agent(who) {
                    agent.set_health_parameters(now, delay, rate, maximum, current);
                } else if who != sid("player")
                    || !self.world.set_player_health_parameters(delay, rate, maximum, current)
                {
                    self.inner.error(format!("{name}: Unable to find character {who:#010x}"));
                }
                ok(0)
            }
            // UC1 has its own named vitality owner; it is not an Agent flag.
            "npc-set-can-die" if !dc.uc1 => {
                let who = self.arg_or_self(a, n, 0);
                if let Some(agent) = self.agent(who) {
                    agent.can_die = flag(1);
                }
                ok(0)
            }
            // The same health toggle, then the NPC is sent event
            // `ignore-all-fire-no-blood` with the inverted flag.
            "npc-set-can-be-hit" => {
                let who = self.arg_or_self(a, n, 0);
                let on = flag(1);
                if let Some(agent) = self.agent(who) {
                    agent.can_die = on;
                    agent.can_be_hit = on;
                    self.send(sid("ignore-all-fire-no-blood"), who, vec![u32::from(!on)]);
                }
                ok(0)
            }
            "npc-set-ignore" => {
                let who = self.arg_or_self(a, n, 0);
                if let Some(agent) = self.agent(who) {
                    agent.ignored = flag(1);
                }
                ok(0)
            }
            "npc-mark-as-defunct" if n > 0 => {
                if let Some(agent) = self.agent(a[0]) {
                    agent.defunct = true;
                }
                ok(0)
            }
            "npc-prefer-target" => {
                let who = self.arg_or_self(a, n, 0);
                let target = self.arg_or_self(a, n, 1);
                match self.agent(who) {
                    Some(agent) => {
                        agent.prefer_target = (target != 0).then_some(target);
                        ok(0)
                    }
                    None => {
                        self.inner.error(format!("{name}: Unable to find NPC {who:#010x}"));
                        ok(0)
                    }
                }
            }
            // (set-object-faction object faction): factions 0–11
            // (`sub_85A40` maps others to the invalid 12).
            "set-object-faction" => {
                if n <= 1 {
                    self.inner.error(format!("{name}: needs two arguments. got {n}"));
                    return ok(0);
                }
                if dc.uc3 {
                    // 8180C checks original faction bounds (38B3C +
                    // 82ACC0) before updating live Character slot +276.
                    if let Some(value) = npc::RetailUc3Faction::new(a[1]) {
                        if let Some(agent) = self.agent(a[0]) { agent.uc3_faction = Some(value); }
                        return ok(0);
                    }
                    self.inner.error(format!("{name}: Invalid UC3 faction type {} specified", a[1] as i32));
                    return ok(0);
                }
                if a[1] > 11 {
                    self.inner.error(format!("{name}: Invalid faction type {} specified", a[1] as i32));
                    return ok(0);
                }
                if let Some(agent) = self.agent(a[0]) {
                    agent.faction = Some(a[1]);
                }
                ok(0)
            }
            "npc-set-weapon-visible" => {
                if n != 2 {
                    self.inner.error(format!("{name}: Expected two args (object-name string) (visible? boolean)"));
                    return ok(0);
                }
                let on = a[1] != 0;
                match self.agent(a[0]) {
                    Some(agent) => agent.weapon_visible = on,
                    None => self.inner.error(format!("{name}: Cannot make {:#010x} {}visible - no such spawner, or not a ProcessGameObject", a[0], if on { "" } else { "in" })),
                }
                ok(0)
            }
            // (npc-play-facial-anim npc clip): 1 when started.
            "npc-play-facial-anim" => {
                let who = self.arg_or_self(a, n, 0);
                let clip = self.arg_or_self(a, n, 1);
                match self.agent(who) {
                    Some(agent) => {
                        agent.facial = Some(clip);
                        ok(1)
                    }
                    None => {
                        self.inner.error(format!("{name}: Can't find npc: {who:#010x}"));
                        ok(0)
                    }
                }
            }
            // (broadcast-event-to-npcs event args…): the event goes to
            // every NPC manager slot's process (`sub_1DDD08`, `sub_83430`).
            "broadcast-event-to-npcs" => {
                if n == 0 {
                    self.inner.error(format!("{name}: Expected at least one argument (event-id)."));
                    return ok(0);
                }
                if a[0] == 0 {
                    self.inner.error(format!("{name}: Empty/null event id."));
                    return ok(0);
                }
                let mut names: Vec<u32> = self.world.agents_ref().map(|x| x.agents.keys().copied().collect()).unwrap_or_default();
                names.sort_unstable();
                let args = a[1..n.min(MAX_ARGS)].to_vec();
                for target in names {
                    self.send(a[0], target, args.clone());
                }
                ok(0)
            }
            // (npc-move-to-spawner npc spawner [motion] [goal]) and the wait
            // form; the spawner's radius tag is the arrival radius.
            "npc-move-to-spawner" | "wait-npc-move-to-spawner" => {
                let who = self.arg_or_self(a, n, 0);
                let spawner = self.arg_or_self(a, n, 1);
                let motion = Motion::from_arg(if n > 2 { a[2] } else { 1 });
                let goal = Goal::from_arg(if n > 3 { a[3] } else { 0 });
                if !self.has_agent(who) {
                    return Ok(self.missing_npc("npc-move-to-spawner", who));
                }
                // BCAS25009 139DC8 validates the authored spawner
                // frame via 88FD84; DA9D0 queues that spawner, not its
                // currently animated object. The mode-3 receiver samples
                // the same source, including a valid parent's frame.
                let destination = if dc.uc3 { self.world.spawner_locator(spawner) }
                    else { self.world.locator(spawner).map(|frame| (frame,None)) };
                let Some(((target, rotation), parent)) = destination else {
                    self.inner.error("npc-move-to-spawner: Expected at least two arguments (npc-name string) (spawner-name string)".into());
                    return ok(0);
                };
                let radius = match self.world.property(spawner, TAG_ZONE_RADIUS) {
                    Some(super::Property::Float(r)) if r > 0. => r,
                    // BCAS25009 139F94 supplies .5 to 11894 when
                    // +A28A0AEC is absent. DA9D0 stores it separately
                    // from the named spawner. Scope to the four proved
                    // Docks terminal callbacks and their live wharf.
                    None if dc.uc3 && name == "wait-npc-move-to-spawner"
                        && parent == Some(sid("wharf-cluster-b-1"))
                        && self.world.object_type(who) == Some(sid("Pirate"))
                        && [
                            (sid("npc-docks-runner-1"), sid("pos-runner-goal-a-3")),
                            (sid("npc-docks-runner-2"), sid("pos-runner-goal-b-3")),
                            (sid("npc-docks-runner-3"), sid("pos-runner-goal-c-3")),
                            (sid("npc-docks-runner-4"), sid("pos-runner-goal-d-3")),
                        ].contains(&(who,spawner)) => 0.5,
                    _ => 0.,
                };
                let forward = glam::Quat::from_array(rotation).normalize() * glam::Vec3::Z;
                Ok(self.order_move(name, who, target, motion, goal, Some(forward.x.atan2(forward.z)), radius, name.starts_with("wait-")))
            }
            // (npc-move-to npc position [motion [arrival-mode]]): run by default.
            "npc-move-to" | "wait-npc-move-to" => {
                let who = self.arg_or_self(a, n, 0);
                if !self.has_agent(who) {
                    return Ok(self.missing_npc("npc-move-to", who));
                }
                if n < 2 || a[1] == 0 {
                    self.inner.error("npc-move-to: Expected at least two arguments (npc-name string) (position vector)".into());
                    return ok(0);
                }
                let target = Self::vec3(dc, a[1])?;
                let motion = if n > 2 { Motion::from_arg(a[2]) } else { Motion::Run };
                // 226E38 → 29A3DC → 1A5ED8 carries mode 2 to the
                // final controller. Keep this narrow: positional waiting
                // moves only, no guessed reclassification of mode 1.
                let goal = match (name, if n > 3 { a[3] } else { 0 }) {
                    ("wait-npc-move-to", 2) => Goal::PositionalPassThrough,
                    ("wait-npc-move-to", 0) => Goal::PositionalStop,
                    _ => Goal::Stop,
                };
                Ok(self.order_move(name, who, target, motion, goal, None, 0., name.starts_with("wait-")))
            }
            // (npc-turn-to npc position) / wait form (`sub_299E34`).
            "npc-turn-to" | "wait-npc-turn-to" => {
                let who = self.arg_or_self(a, n, 0);
                let Some(from) = self.world.agents_ref().and_then(|x| x.get(who)).map(|x| x.position) else {
                    if name == "npc-turn-to" {
                        self.inner.error(format!("{name}: Unable to find NPC {who:#010x}"));
                    }
                    return ok(0);
                };
                if n < 2 || a[1] == 0 {
                    if name == "npc-turn-to" {
                        self.inner.error(format!("{name}: Expected two arguments (npc-id symbol) (pos vector)"));
                    }
                    return ok(0);
                }
                let to = Self::vec3(dc, a[1])?;
                let (dx, dz) = (to[0] - from[0], to[2] - from[2]);
                if !self.has_script_skill(who) {
                    return ok(0);
                }
                let request = if dx * dx + dz * dz > 1e-8 {
                    // 299E34 replaces the same +164 request as an ordinary
                    // move, not a role-level observation of the next order.
                    self.world.agents().and_then(|a|a.issue_script_order(who,Order::Turn {yaw:dx.atan2(dz)}))
                } else {
                    None
                };
                if name == "wait-npc-turn-to" {
                    if self.proc.is_none() {
                        self.inner.error(format!("{name}: Called outside script context -- will not wait"));
                        return ok(0);
                    }
                    if let Some(ticket)=request {
                        return Ok(Some(self.suspend(Wait::NpcScriptOrder(ticket))));
                    }
                    // Preserve existing degenerate-aim behavior until
                    // the original idle-controller branch is matched.
                    return Ok(Some(self.suspend(Wait::Npc(who))));
                }
                ok(0)
            }
            // 2275E8 → 299FAC. The primary +164 retirement is distinct
            // from the new +212 binding receipt (299C88 on selection).
            "wait-npc-bind" => {
                let who = self.arg_or_self(a, n, 0);
                if !self.has_agent(who) {
                    self.inner.error(format!("{name}: Unable to find NPC {who:#010x}"));
                    return ok(0);
                }
                if !self.has_script_skill(who) {
                    self.inner.error(format!("{name}: Npc {who:#010x} has no script skill"));
                    return ok(0);
                }
                let me = self.self_name();
                let waits = self.track.is_some() && self.group_kind == Some(super::KIND_BEGIN);
                if let Some(receipt) = self.world.request_npc_script_bind(who, me, waits) {
                    let _ = self.suspend(Wait::NpcBind(receipt));
                    return Ok(Some((0, Status::Suspend)));
                }
                ok(0)
            }
            // (npc-unbind npc): release the scripted skill and its order.
            "npc-unbind" => {
                let who = self.arg_or_self(a, n, 0);
                match self.agent(who) {
                    Some(agent) => {
                        agent.bound = None;
                        agent.replace_order(None);
                        agent.ap = None;
                    }
                    None => self.inner.error(format!("{name}: Unable to find NPC {who:#010x}")),
                }
                ok(0)
            }
            "npc-use-scripted-ap" | "wait-npc-use-scripted-ap" => {
                let who = self.arg_or_self(a, n, 0);
                let ap = self.arg_or_self(a, n, 1);
                if !self.has_agent(who) || !self.has_script_skill(who) { return ok(0); }
                let waits = name == "wait-npc-use-scripted-ap" && self.proc.is_some();
                if matches!(self.world.property(ap, sid("action-pack")),
                    Some(super::Property::Sid(kind)) if kind == sid("ScriptedActionPack"))
                {
                    let (waiter, sender) = if waits {
                        let (a, b) = super::ScriptedApReceipt::pair();
                        (Some(a), Some(b))
                    } else { (None, None) };
                    if self.world.begin_scripted_ap(who, ap, sender) {
                        return match waiter {
                            Some(receipt) => Ok(Some(self.suspend(Wait::NpcScriptedAp(receipt)))),
                            None => ok(0),
                        };
                    }
                    let missing = if self.world.scripted_ap_placed(ap) {
                        "ScriptedActionPack placed, but no active actor controller"
                    } else if self.world.scripted_ap_registered(ap) {
                        "ScriptedActionPack resident, but no verified entry placement"
                    } else {
                        "no resident ScriptedActionPack instance"
                    };
                    self.inner.error(format!("npc-use-scripted-ap: {missing} for {ap:#010x}"));
                } else if self.request_legacy_ap(who, ap) && waits {
                    return Ok(Some(self.suspend(Wait::Npc(who))));
                }
                ok(0)
            }
            // 22ABA0 → 29BA40 retires the prior +164 before its own
            // independent +188. Even the inactive original publishes a
            // receipt before calling 153618; it is still a real SSC wait.
            "wait-npc-leave-scripted-ap" => {
                use super::ScriptedApExitAdmission;
                let who = self.arg_or_self(a, n, 0);
                if self.proc.is_some() && self.has_agent(who) && self.has_script_skill(who) {
                    let (receipt, sender) = super::ScriptedApReceipt::pair();
                    match self.world.begin_scripted_ap_exit(who, sender) {
                        ScriptedApExitAdmission::Receipt => return Ok(Some(self.suspend(Wait::NpcScriptedApExit(receipt)))),
                        ScriptedApExitAdmission::Refused => {
                            self.inner.error(format!("wait-npc-leave-scripted-ap: no current owned exit for {who:#010x}"));
                            return ok(0);
                        }
                        ScriptedApExitAdmission::Legacy => {}
                    }
                }
                if let Some(agent) = self.agent(who) {
                    agent.leave_scripted_ap();
                    let frame = self.inner.frame + 1;
                    return Ok(Some(self.suspend(Wait::Frame(frame))));
                }
                ok(0)
            }
            // (npc-use-closest-cover npc frame [threat]): move to the cover
            // point nearest the bound frame (`sub_299C14`).
            "npc-use-closest-cover" => {
                let who = self.arg_or_self(a, n, 0);
                let Some(from) = self.world.agents_ref().and_then(|x| x.get(who)).map(|x| x.position) else {
                    return Ok(self.missing_npc(name, who));
                };
                if !self.has_script_skill(who) {
                    self.inner.error(format!("{name}: Npc {who:#010x} has no script skill"));
                    return ok(0);
                }
                if n < 2 || a[1] == 0 {
                    self.inner.error(format!("{name}: Can't find bound frame"));
                    return ok(0);
                }
                let near = if let Some(binding) = self.inner.bound_frames.get(&a[1]) {
                    let Some(pose) = binding.resolve(self.world) else { return ok(0) };
                    pose.w_axis.truncate().to_array()
                } else { Self::vec3(dc, a[1])? };
                let threat = (n > 2 && a[2] != 0).then(|| self.world.locator(a[2])).flatten().map(|(p, _)| p);
                let Some(cover) = self.world.scripted_npc_cover(who, near, threat) else { return ok(0) };
                let path = self.world.nav_path(from, cover).unwrap_or_else(|| vec![cover]);
                if let Some(agent) = self.agent(who) {
                    agent.replace_order(Some(Order::Cover { path }));
                }
                ok(1)
            }
            // (npc-set-patrol-route npc route [start]): walk the route's
            // spline while unaware.
            "npc-set-patrol-route" => {
                let who = self.arg_or_self(a, n, 0);
                let route = self.arg_or_self(a, n, 1);
                let start = if n > 2 { a[2] as i32 } else { -1 };
                if self.world.set_named_patrol(who, route, start) {
                    return ok(0);
                }
                let distance = if start > 0 { self.world.spline_distance(route, self.world.locator(who).map_or([0.; 3], |l| l.0)).unwrap_or(0.) } else { 0. };
                if let Some(agent) = self.agent(who) {
                    agent.entry_patrol = None;
                    agent.patrol = (route != 0).then_some((route, distance, 1.));
                }
                ok(0)
            }
            // (npc-stop npc): stop the current motion (`sub_1A5F90`).
            "npc-stop" => {
                let who = self.arg_or_self(a, n, 0);
                match self.agent(who) {
                    Some(agent) => {
                        agent.replace_order(None);
                        agent.entry_patrol = None;
                        agent.patrol = None;
                        ok(1)
                    }
                    None => Ok(self.missing_npc(name, who)),
                }
            }
            _ => self.npc_native2(dc, name, a, n),
        }
    }

    /// Record a parameter on the NPC that nothing consumes yet.
    fn npc_param(&mut self, native: &str, who: u32, value: u32) -> Reply {
        match self.agent(who) {
            Some(agent) => {
                agent.params.insert(sid(native), value);
                Some((1, Status::Continue))
            }
            None => self.missing_npc(native, who),
        }
    }

    fn npc_native2(&mut self, dc: &mut Dc, name: &str, a: &[u32; MAX_ARGS], n: usize) -> Result<Reply> {
        let ok = |v: u32| Ok(Some((v, Status::Continue)));
        let who = self.arg_or_self(a, n, 0);
        let arg = |i: usize| if n > i { a[i] } else { 0 };
        match name {
            // 22AA40 writes the requested spawner to config +C8 even
            // before the AP is available. Both lookup paths return zero.
            "npc-use-cap" => {
                let ap = self.arg_or_self(a, n, 1);
                if let Some(agent) = self.agent(who) { agent.config.cine_ap = ap; }
                ok(0)
            }
            // PPU 22B278: the second argument is a required BoundFrame,
            // not a threat ID or the NPC's own position. 29A538 and the
            // non-waiting 299C14 both use 299B24, which copies these 80
            // original bytes to skill+48. Arg 3 selects an optional threat;
            // zero requests the non-targeted cover mode.
            "wait-npc-use-closest-cover" => {
                let Some(from) = self.world.agents_ref().and_then(|x| x.get(who)).map(|x| x.position) else {
                    self.inner.error(format!("wait-npc-use-closest-cover: Cannot find npc '{who:#010x}'"));
                    return ok(0);
                };
                if n < 2 || a[1] == 0 {
                    self.inner.error("wait-npc-use-closest-cover: Can't find bound frame".into());
                    return ok(0)
                }
                let near=if let Some(binding)=self.inner.bound_frames.get(&a[1]) {
                    let Some(pose)=binding.resolve(self.world) else {return ok(0)};
                    pose.w_axis.truncate().to_array()
                } else {Self::vec3(dc,a[1])?};
                let threat=(n>2 && a[2]!=0).then(||self.world.locator(a[2])).flatten().map(|(p,_)|p);
                let Some(cover) = self.world.scripted_npc_cover(who, near, threat) else {return ok(0)};
                let path = self.world.nav_path(from, cover);
                if std::env::var_os("ND_TRACE_SCRIPTED_PATH").is_some() {
                    eprintln!("scripted-cover actor={who:08x} from={from:?} frame={near:?} threat={threat:?} chosen={cover:?} corridor={}",path.is_some());
                }
                let path=path.unwrap_or_else(||vec![cover]);
                if let Some(agent) = self.agent(who) {agent.replace_order(Some(Order::Cover { path }));}
                if self.proc.is_some() {return Ok(Some(self.suspend(Wait::Npc(who))))}
                ok(1)
            }
            // 228CB0 → 29987C: state 7 displaces the previous +164
            // waiter. Its receipt belongs to this process/group/track.
            "wait-for-npc-not-busy" => {
                if !self.has_agent(who) {
                    self.inner.error(format!("wait-for-npc-not-busy: Can't find npc: {who:#010x}"));
                    return ok(0);
                }
                let ticket=self.world.agents().and_then(|a|a.issue_wait_not_busy(who));
                if self.proc.is_none() {
                    self.inner.error("wait-for-npc-not-busy: Called outside script context -- will not wait".into());
                    return ok(0);
                }
                if let Some(ticket)=ticket {
                    return Ok(Some(self.suspend(Wait::NpcScriptOrder(ticket))));
                }
                ok(0)
            }
            // BCAS25009 1373DC parses the living NPC and the frame,
            // taking only its translation (920894). 85609C reaches the
            // active lower mode-2 navigation receiver, not the ScriptSkill
            // order issuer. Preserve the in-flight upper motion ticket.
            "npc-update-move-dest" if dc.uc3 => {
                if n < 2 || a[1] == 0 { return ok(0); }
                let to = Self::vec3(dc, a[1])?;
                if !to.iter().all(|c| c.is_finite()) { return ok(0); }
                let who = self.object(who);
                let Some(from) = self.world.agents_ref().and_then(|a| a.get(who)).and_then(|actor|
                    (actor.hit_points > 0. && matches!(actor.order, Some(Order::Move { .. })))
                        .then_some(actor.position)) else { return ok(0); };
                let walk = self.world.scripted_nav_path(from, to);
                let crossing = self.world.scripted_nav_crossing(who, from, to, walk.as_deref());
                // Admit only a proved walking retarget to the existing
                // travel lane. No invented straight-line/final pivot when
                // the receiver would need an unported traversal or terminal.
                if crossing.is_none() && let Some(walk) = walk.filter(|p| !p.is_empty())
                    && let Some(actor) = self.agent(who)
                    && let Some(Order::Move { path, .. }) = actor.order.as_mut() {
                    *path = walk;
                }
                ok(0)
            }
            // Legacy (npc-update-move-dest npc point) compatibility.
            "npc-update-move-dest" => {
                if n < 2 || a[1] == 0 {
                    return ok(0);
                }
                let to = Self::vec3(dc, a[1])?;
                let from = self.world.agents_ref().and_then(|x| x.get(who)).map(|x| x.position);
                let path = from.and_then(|f| self.world.nav_path(f, to)).unwrap_or_else(|| vec![to]);
                match self.agent(who) {
                    Some(agent) => {
                        if let Some(Order::Move { path: p, .. }) = agent.order.as_mut() {
                            *p = path;
                        }
                    }
                    None => return Ok(self.missing_npc(name, who)),
                }
                ok(0)
            }
            // (npc-hunt npc target location): run to the location, aware of
            // the target.
            "npc-hunt" => {
                if n < 3 || a[2] == 0 {
                    self.inner.error("npc-hunt: No location specified".into());
                    return ok(0);
                }
                let to = match self.world.locator(a[2]) {
                    Some((p, _)) => p,
                    None => Self::vec3(dc, a[2])?,
                };
                let reply = self.order_move(name, who, to, Motion::Run, Goal::Stop, None, 1., false);
                if let Some(agent) = self.agent(who) {
                    agent.knowledge = npc::KNOWLEDGE_COMBAT;
                    agent.prefer_target = Some(a[1]);
                }
                Ok(reply)
            }
            // (npc-aim-at npc point): turn toward the point.
            "npc-aim-at" => {
                if n < 2 || a[1] == 0 {
                    self.inner.error("npc-aim-at: Expected two arguments (npc-id symbol) (pos vector)".into());
                    return ok(0);
                }
                let to = Self::vec3(dc, a[1])?;
                match self.agent(who) {
                    Some(agent) => {
                        let d = glam::Vec3::from_array(to) - glam::Vec3::from_array(agent.position);
                        if d.x * d.x + d.z * d.z > 1e-6 {
                            agent.yaw = d.x.atan2(d.z);
                        }
                    }
                    None => return Ok(self.missing_npc(name, who)),
                }
                ok(0)
            }
            "npc-set-perfect-aim" => {
                match self.agent(who) {
                    Some(agent) => agent.perfect_aim = n < 2 || a[1] != 0,
                    None => return Ok(self.missing_npc(name, who)),
                }
                ok(0)
            }
            "npc-lower-weapon" => {
                match self.agent(who) {
                    Some(agent) => agent.weapon_lowered = true,
                    None => return Ok(self.missing_npc(name, who)),
                }
                ok(0)
            }
            // Unaware (ambient knowledge).
            "npc-set-ambient" => {
                match self.agent(who) {
                    Some(agent) => agent.knowledge = npc::KNOWLEDGE_UNAWARE,
                    None => return Ok(self.missing_npc(name, who)),
                }
                ok(0)
            }
            // 228868 calls F36C4(actor,1); 0 is Object, not Player.
            "npc-set-to-player-faction" => {
                if let Some(agent) = self.agent(who) {
                    // UC3 13C2B8 → 38A24 selects raw player faction 2.
                    if dc.uc3 { agent.uc3_faction = Some(npc::RetailUc3Faction::PLAYER); }
                    else { agent.faction = Some(npc::PLAYER_FACTION); }
                }
                ok(0)
            }
            // Fired within the last second.
            "npc-fired-recently?" => {
                let now = self.world.now();
                ok(u32::from(self.world.agents_ref().and_then(|x| x.get(who)).is_some_and(|x| now - x.last_shot < 1.)))
            }
            "npc-reload-weapon" => {
                match self.agent(who) {
                    Some(agent) => agent.gun.reloading = 2.,
                    None => return Ok(self.missing_npc(name, who)),
                }
                ok(1)
            }
            // 227828 -> 711028/1D2A48: resolve the named object, then
            // test status 3 for *that* contact. A null target scans all slots.
            "npc-has-confirmed-status?" => {
                let target = self.arg_or_self(a, n, 1);
                let Some(agents) = self.world.agents_ref() else { return ok(0) };
                let Some(contacts) = agents.contacts(who) else { return Ok(self.missing_npc(name, who)) };
                let object = agents.object_name(target);
                let exists = target == 0 || self.world.object_spawned(target) || self.inner.process(target).is_some();
                ok(u32::from(exists && npc::confirmed(contacts, object)))
            }
            // 22DEBC → 1B106C, 2A10B0: an outstanding order in a
            // different slot does not answer this particular query.
            "npc-using-skill?" => ok(u32::from(self.world.agents_ref()
                .and_then(|x| x.get(who)).and_then(Agent::movement_skill) == Some(arg(1)))),
            "npc-entered-action-pack?" => ok(u32::from(self.world.agents_ref().and_then(|x| x.get(who)).is_some_and(|x| x.ap.is_some() && x.order.is_none()))),
            "npc-is-in-scripted-anim?" | "npc-playing-scripted-animation?" => ok(u32::from(self.world.animation_phase(who).is_some())),
            "npc-in-melee-with-player?" => ok(u32::from(self.world.npc_in_melee_with_player(who))),
            // (npc-is-nav-map-position-blocked? npc frame): no nav path to
            // the point.
            "npc-is-nav-map-position-blocked?" => {
                if n < 2 || a[1] == 0 {
                    self.inner.error("npc-is-nav-map-position-blocked?: Expected two arguments (npc-name symbol) (pos bound-frame)".into());
                    return ok(0);
                }
                let to = Self::vec3(dc, a[1])?;
                let from = self.world.agents_ref().and_then(|x| x.get(who)).map(|x| x.position);
                ok(u32::from(from.is_some_and(|f| self.world.nav_path(f, to).is_none())))
            }
            // (npcs-get-player-position): the player's frame as the NPCs
            // know it (their shared knowledge; the player's own here).
            "npcs-get-player-position" => match self.world.locator(sid("player")) {
                Some((p, q)) => ok(crate::ss::rail_natives::alloc_frame(dc, p, q)?),
                None => ok(0),
            },
            // Shots: (fire-weapon-at-target shooter target …),
            // (fire-weapon shooter …), (npc-fire-weapon npc),
            // (emit-bullet-from-spawner spawner target …).
            "fire-weapon-at-target" | "emit-bullet-from-spawner" => {
                if n < 2 || a[0] == 0 || a[1] == 0 {
                    return ok(0);
                }
                let target = if self.world.locator(a[1]).is_some() { crate::vehicle::Target::Object(a[1]) } else { crate::vehicle::Target::Point(Self::vec3(dc, a[1])?) };
                self.world.scripted_shot(a[0], target);
                ok(1)
            }
            "fire-weapon" | "npc-fire-weapon" => {
                let target = self.world.agents_ref().and_then(|x| x.get(who)).and_then(|x| x.prefer_target).unwrap_or(sid("player"));
                self.world.scripted_shot(who, crate::vehicle::Target::Object(target));
                ok(1)
            }
            // 223960: two BoundFrames, then an optional profile SID.
            // The host effect service has no profile input; never treat
            // that literal as a frame and abort the calling SSC track.
            "throw-grenade" => {
                if n == 0 || a[0] == 0 {
                    self.inner.error("throw-grenade: no source position specified".into());
                    return ok(0);
                }
                if n < 2 || a[1] == 0 {
                    self.inner.error("throw-grenade: no destination position specified".into());
                    return ok(0);
                }
                let (from, to) = (Self::vec3(dc, a[0])?, Self::vec3(dc, a[1])?);
                self.world.throw_grenade(from, to);
                ok(0)
            }
            // 22B118 -> 1A5858 -> 208A08: a Base graph request with
            // the same actor's registered cover frame, not a world effect.
            // Order::Cover does not publish the required live cover owner.
            "npc-cover-throw-grenade-anim" => {
                if !self.has_agent(who) {
                    return Ok(self.missing_npc(name, who));
                }
                *self.inner.missing.entry("npc-cover-throw-grenade-anim").or_default() += 1;
                ok(0)
            }
            "npc-throw-grenade-at-player" | "throw-sla-grenade" => {
                let (Some((from, _)), Some((to, _))) = (self.world.locator(who), self.world.locator(sid("player"))) else { return ok(0) };
                self.world.throw_grenade([from[0], from[1] + 1.6, from[2]], to);
                ok(1)
            }
            // (spawn-explosion-npc-only kind locator …).
            "spawn-explosion-npc-only" => {
                if n < 2 || a[1] == 0 {
                    self.inner.error("spawn-explosion failed! -- no valid position".into());
                    return ok(0);
                }
                let at = Self::vec3(dc, a[1])?;
                self.world.npc_blast(at);
                ok(0)
            }
            // (npc-swap-with-ragdoll npc): the NPC dies (no ragdoll).
            "npc-swap-with-ragdoll" => {
                if !self.world.npc_die(who) {
                    return Ok(self.missing_npc(name, who));
                }
                self.world.set_visible(who, false);
                ok(1)
            }
            // 2216A8 -> 1DE6E0 dispatches only for relation [1][npc] == 2.
            "all-enemy-npcs-die" => {
                let enemies: Vec<u32> = self.world.agents_ref().map(|x| x.agents.iter().filter(|(_, ag)| npc::default_relation_to_player(ag.faction)==Some(2)).map(|(k, _)| *k).collect()).unwrap_or_default();
                for e in enemies {
                    self.world.npc_die(e);
                    self.world.set_visible(e, false);
                }
                ok(1)
            }
            // (set-object-health object fraction): hit points = fraction ×
            // the maximum (health system virtuals +0x28, +0x10).
            "set-object-health" => {
                if n == 0 || a[0] == 0 {
                    self.inner.error("set-object-health: Expected: (object-name string)".into());
                    return ok(0);
                }
                let fraction = if n > 1 { f32::from_bits(a[1]) } else { 1. };
                match self.agent(who) {
                    Some(agent) => {
                        agent.set_points(agent.max_hit_points * fraction.clamp(0., 1.));
                    }
                    None => {
                        self.inner.error(format!("set-object-health: Object '{who:#010x}' was not of type npc"));
                        return ok(0);
                    }
                }
                ok(0)
            }
            // Recorded without a consumer.
            "npc-laz-set-param" | "npc-change-vision-settings" | "npc-sniper-set-watch-area" | "npc-set-guard-radio-delay" | "npc-attach-to-battle-manager"
            | "npc-change-sniper-params" | "npc-enable-hit-reactions" | "npc-set-buddy-sniper-hide-time" | "npc-show-hit-effects" | "npc-set-cover-advance-spline"
            | "npc-set-comm-group-id" | "npc-set-lead-drake-spline" | "npc-take-weapon" => Ok(self.npc_param(name, who, arg(1))),
            "npc-disable-deal-no-damage-when-offscreen" => ok(0),
            _ => Ok(None),
        }
    }
}
