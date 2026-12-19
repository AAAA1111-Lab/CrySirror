// SPDX-License-Identifier: MPL-2.0
//! The player's animation state machine, `dc1.psarc/anim-player.bin`.
//!
//! The module's `anim-actor` entry `anim-player` holds the state count at
//! +0x30, an inline state array at +0x34 and the initial state's
//! `StringId` at +0x38 (`idle`). A state is 0x48 bytes: name (string,
//! `StringId`) at +0, its blend tree at +0x10, the logical animation name
//! at +0x14 (`move` for `run`, `idle^move-b` for `idle-run-f`,
//! `move^idle2` for `run-idle`; each is also a clip of the player rig) and
//! its `anim-transition-group` at +0x30: `{count, array}` of 0x24-byte
//! transitions `{request, flags, blend record, target state, 0, 0, fade
//! seconds, motion fade (-1: shared), normalized entry}`. The request `auto` fires when the state's animation
//! ends (`idle-run-f` → `run` in 0.2 s, `run-idle` → `idle` in 2 s) and a
//! state whose `auto` targets itself loops (`run`).
//!
//! The blend trees at +0x10 are evaluated by [`crate::anim_tree`]; the
//! player's controller is [`crate::player`].
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};

#[derive(Clone, Debug, PartialEq)]
pub struct Transition {
    pub request: u32,
    pub target: u32,
    pub fade: f32,
    /// 2E6E68: destination's starting phase, independent of the predicate.
    pub(crate) entry: f32,
    // Goal routing uses original flags and the 2DFD50 normalized-time predicate.
    goal_flags:u32, goal_phase:Option<(f32,f32)>,
}

impl Transition {
    /// First phase at which a known, phase-only auto edge can fire.
    pub(crate) fn phase_start(&self) -> Option<f32> {
        self.goal_phase.map(|(lo, _)| lo)
    }

    /// The 0x04 bit follows 2E6C58 -> 2E6B20 -> 2E67C0 -> 2E3610
    /// into node +192 bit 61. 2E2A5C propagates it to the older
    /// nodes' bit 63: 2E2BB4 holds their phase, not their weights.
    pub(crate) fn holds_previous_phase(&self) -> bool {
        self.goal_flags & 4 != 0
    }

    /// 2E6C58 selects a curve from +4 in priority order. 2E291C and
    /// 2E29BC feed its elapsed fraction to 2EBCE0; zero-duration auto
    /// edges instead replace the existing node in place (2E6588).
    pub(crate) fn blend_weight(&self, elapsed: f32) -> f32 {
        if self.fade <= 0. { return 1.; }
        let t = (elapsed / self.fade).clamp(0., 1.);
        let ease_in = |v: f32| v * v * v * (2.5 - 1.5 * v * v);
        if self.goal_flags & 0x40 != 0 { t }
        else if self.goal_flags & 0x80 != 0 { t * t * (3. - 2. * t) }
        else if self.goal_flags & 0x100 != 0 { ease_in(t) }
        else if self.goal_flags & 0x200 != 0 { 1. - ease_in(1. - t) }
        else { t }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub name: String,
    pub id: u32,
    /// Logical animation `StringId`.
    pub animation: u32,
    /// Blend-tree node address in the module (see [`crate::anim_tree`]).
    pub tree: u32,
    pub transitions: Vec<Transition>,
    /// The lambda (state +0x3c) whose non-zero result plays the state
    /// mirrored (`ledge-shimmy-left` returns 1, `-right` 0); 0 for none.
    pub mirror: u32,
    pub(crate) address: u32,
    pub(crate) entry_phase: u32,
    pub(crate) update_phase: u32,
    pub(crate) phase_clips: Vec<u32>,
}

impl State {
    pub fn transition(&self, request: u32) -> Option<&Transition> {
        self.transitions.iter().find(|t| t.request == request)
    }
    /// The automatic transition taken when the animation ends.
    pub fn auto(&self) -> Option<&Transition> {
        self.transition(sid("auto"))
    }
}

#[derive(Clone, Debug, Default)]
pub struct StateTable {
    pub states: Vec<State>,
    pub initial: u32,
    // Native 21C3C0 sends the event "idle", not a state ID. Some NPC
    // transitions live in named shared groups (0x400). Values below are
    // restricted to unconditional walk → idle rows, not arbitrary predicates.
    guard_stop: std::collections::HashMap<(u32, u32), f32>,
    /// 2CF4C0/2CEFA8 admitted unconditional ordinary stop edges.
    move_stop: std::collections::HashMap<u32, crate::npc::MoveStop>,
    /// 21CDB8 requests "combat" via 21C154. Not a completed action ticket.
    pub(crate) armed_idle_combat: Option<Transition>,
    /// Verified slot-zero unarmed "aware" request, not contact authority.
    pub(crate) unarmed_idle_aware: Option<Transition>,
    /// The explicitly queued stock Slot19 leave pair, not auto-at-end.
    pub(crate) scripted_ap_exit: Option<(Transition, Transition)>,
    // Slot0's now verified ambient base-graph edges, after selecting
    // the real request 6A9F2CCD. These are not direct clip requests.
    ordinary_sprint: Option<Transition>,
    ordinary_sprint_reselect: Option<SprintReselect>,
    // 527EB8: live state +40, or the original 3534AA56 default row.
    player_hand_targets: std::collections::HashMap<u32, u32>,
    // BCAS20097 527EB8 -> 665C54: ordinary reach threshold on the
    // currently bound base state's motion-settings record.
    pickup_reach_frames: std::collections::HashMap<u32, f32>,
    /// UC3 `default-player-transition-set`: 18 role slots naming states
    /// (+0x20 run, +0x24 the run stop, +0x2c idle). UC3 locomotion states
    /// have no `auto` rows; the hand-over at the end of a start or stop
    /// clip goes to these roles (see `Machine::advance`).
    pub(crate) roles: Option<[u32; 18]>,
    /// UC3 `anim-npc` names its controller states without the stance
    /// (`s_idle`, `s_walk`); the stance is the NPC's anim set. The UC2
    /// names (`s_ambient-idle`, `s_combat-gunout-run`) resolve to them.
    aliases: std::collections::HashMap<u32, u32>,
}

/// 21E4C8 owns these three values *after* 21B868 has published the
/// two slot directions. Earlier NAV direction alone, and Agent yaw
/// in place of F39A8's actual body basis, are not valid producers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OrdinaryFacing {
    primary_degrees: f32,
    change_degrees: f32,
    secondary_degrees: f32,
}

impl OrdinaryFacing {
    /// The verified horizontal lane. The two arguments are sampled
    /// slot+32/+48, already filtered by +B8. In the inactive 21B868
    /// case those come from +96/+112; active-slot smoothing is not
    /// reconstructed by this function. Prior angle is graph-info +0
    /// for the same Animator, before writing any of these values.
    #[allow(dead_code)] // the host active-slot and previous-instance producers are still separate
    pub(crate) fn from_pose_axes(body_forward: glam::Vec3, slot32: glam::Vec3,
        slot48: glam::Vec3, previous_primary: f32) -> Option<Self> {
        let planar_unit = |v: glam::Vec3|
            v.is_finite() && v.y == 0. && (v.length_squared()-1.).abs() < 2e-6;
        if !planar_unit(body_forward) || !planar_unit(slot32) || !planar_unit(slot48)
            || !(-180. ..=180.).contains(&previous_primary)
        { return None; }
        let right = glam::Vec3::Y.cross(body_forward);
        let angle = |dir: glam::Vec3| {
            let magnitude = body_forward.dot(dir).clamp(-1., 1.).acos().to_degrees();
            if right.dot(dir) >= 0. { -magnitude } else { magnitude }
        };
        let primary_degrees = angle(slot32);
        let r = (primary_degrees - previous_primary) % 360.;
        let change_degrees = if r < -180. { r + 360. } else if r > 180. { r - 360. } else { r };
        Some(Self { primary_degrees, change_degrees, secondary_degrees:angle(slot48) })
    }

    #[cfg(test)]
    pub(crate) fn info_words(self) -> [f32;3] {
        [self.primary_degrees,self.change_degrees,self.secondary_degrees]
    }
}

#[derive(Clone, Debug)]
struct SprintReselect {
    within_degrees: (f32, f32),
    retain: Transition,
    restart: Transition,
}

/// Flag 1 acknowledges this graph event while retaining the existing
/// node; flag 2 builds another node and inherits the outgoing phase.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum OrdinarySprintEdge {
    Retain(Transition),
    Bind { edge: Transition, inherit_phase: bool },
}

impl StateTable {
    /// UC3: the role a finished locomotion clip hands over to. A start
    /// (`idle-run-*`) continues into the run role, the run stop into idle.
    /// The 8 leading slots and the stop/idle variants of the other sets
    /// (`player-transition-set-desert`, ...) are not consulted yet.
    fn role_successor(&self, state: u32) -> Option<u32> {
        let roles = self.roles?;
        let name = &self.get(state)?.name;
        let next = if name.starts_with("idle-run-") { roles[8] } else if state == roles[9] { roles[11] } else { return None };
        self.get(next).map(|s| s.id)
    }

    pub(crate) fn pickup_reach_frames(&self, state: u32) -> Option<f32> {
        self.pickup_reach_frames.get(&state).copied()
    }

    pub(crate) fn player_hand_target(&self, state: u32) -> Option<u32> {
        self.player_hand_targets.get(&state).copied()
    }

    pub(crate) fn guard_stop_fade(&self, from:u32, to:u32)->Option<f32> {
        self.guard_stop.get(&(from,to)).copied()
    }

    pub(crate) fn move_stop(&self, from:u32) -> Option<crate::npc::MoveStop> {
        self.move_stop.get(&from).copied()
    }
    pub(crate) fn ordinary_sprint(&self, source: u32, facing: Option<OrdinaryFacing>) -> Option<OrdinarySprintEdge> {
        match source {
            0xfd49_6248 => Some(OrdinarySprintEdge::Bind {
                edge:self.ordinary_sprint.as_ref()?.clone(), inherit_phase:false,
            }),
            0x5a40_c6c2 => {
                let native = self.ordinary_sprint_reselect.as_ref()?;
                let angle = facing?.change_degrees;
                if (native.within_degrees.0 ..= native.within_degrees.1).contains(&angle) {
                    Some(OrdinarySprintEdge::Retain(native.retain.clone()))
                } else {
                    Some(OrdinarySprintEdge::Bind { edge:native.restart.clone(), inherit_phase:true })
                }
            }
            _ => None,
        }
    }
    pub fn get(&self, id: u32) -> Option<&State> {
        let id = self.canonical(id);
        self.states.iter().find(|s| s.id == id)
    }

    /// The state an alias names (see `aliases`), else `id`.
    pub fn canonical(&self, id: u32) -> u32 {
        self.aliases.get(&id).copied().unwrap_or(id)
    }
}

/// Parse `anim-player.bin`.
pub fn parse(bytes: &[u8]) -> Result<StateTable> {
    let mut dc = Dc::default();
    dc.load(sid("anim-player"), bytes)?;
    if dc.uc3 {
        crate::anim_tree::uc3_anim_actor(&mut dc, sid("anim-player"))?;
    }
    parse_loaded(&dc)
}

/// The states of an `anim-player` module already loaded into `dc`.
pub fn parse_loaded(dc: &Dc) -> Result<StateTable> {
    parse_module(dc, sid("anim-player"))
}

/// The states of the `anim-actor` in loaded module `name` (`anim-player`,
/// `anim-npc`, which share the layout).
pub fn parse_module(dc: &Dc, name: u32) -> Result<StateTable> {
    let module = dc.module(name).context("animation module not loaded")?;
    let m = &dc.mem;
    let actor = module.entries.iter().map(|(_, a)| *a).find(|a| m.type_of(*a).ok() == Some(sid("anim-actor"))).context("animation module without anim-actor")?;
    let count = m.u32(actor + 0x30)?;
    ensure!(count <= 4096, "ND anim state count");
    let array = m.u32(actor + 0x34)?;
    let initial = m.u32(actor + 0x38)?;
    let mut states = Vec::with_capacity(count as usize);
    for i in 0..count {
        let s = array + 0x48 * i;
        let name = m.u32(s).ok().filter(|p| *p != 0).and_then(|p| m.cstr(p).ok()).unwrap_or_default();
        let mut transitions = Vec::new();
        let group = m.u32(s + 0x30)?;
        if group != 0 {
            let n = m.u32(group)?;
            ensure!(n <= 256, "ND anim transition count");
            let at = m.u32(group + 4)?;
            for k in 0..n {
                let e = at + 0x24 * k;
                let flags=m.u32(e+4)?;
                let goal_phase=if name.starts_with("edge-")
                    || (module.name == sid("anim-player") && (crate::player::ground_ledge_launch(m.u32(s + 4)?)
                        || crate::player::short_climb_exit(m.u32(s + 4)?)
                        || matches!(name.as_str(), "run-jump-long" | "idle-jump-long"
                            | "idle-run-b" | "from-edge-jump-medium-back" | "knee-grab" | "knee-grab-idle" | "knee-grab-run"
                            | "idle-pick-up" | "idle-pick-up-1m"
                            | "wall-shimmy-exit-right-run" | "wall-shimmy-exit-left-run")))
                    || matches!(name.as_str(),
                    "stiff-vine-idle" | "ledge-overhead-swing" | "ledge-jump-mid" | "1-hand-grab-hang" | "2-hand-grab" | "2-hand-grab-2") {
                    // Only supported predicates are a normalized phase interval.
                    // Don't accidentally turn an unknown physics/instance predicate into true.
                    let mut lo=0f32;let mut hi=1f32;let mut c=m.u32(e+8)?;let mut n=0;
                    while c!=0 && n<32 {
                        let bounds=m.u32(c)?;
                        if m.u32(c+4)?!=1 || flags&0x20!=0 || bounds==0 {hi= -1.;break}
                        let mask=m.u32(bounds)?;
                        if mask&!3!=0 {hi= -1.;break}
                        if mask&2!=0 {lo=lo.max(m.f32(bounds+4)?);}
                        if mask&1!=0 {hi=hi.min(m.f32(bounds+8)?);}
                        c=m.u32(c+8)?;n+=1;
                    }
                    (lo<=hi && c==0).then_some((lo,hi))
                }else{None};
                transitions.push(Transition { request: m.u32(e)?, target: m.u32(e + 0xc)?, fade: m.f32(e + 0x18)?, entry: m.f32(e + 0x20)?,goal_flags:flags,goal_phase });
            }
        }
        let mirror = m.u32(s + 0x3c).ok().filter(|p| *p != 0 && m.type_of(*p).ok() == Some(sid("script-lambda"))).unwrap_or(0);
        // Retail state callbacks at +34/+38. Select the paths which use
        // the locomotion phase natives; other callback families need their own inputs.
        let mut phase_clips = Vec::new();
        let mut phase_callback = |offset| -> Result<u32> {
            let f = m.u32(s + offset)?;
            if f == 0 || m.type_of(f)? != sid("script-lambda") { return Ok(0); }
            let (statics, code) = crate::script::lambda_code(dc, f)?;
            // anim-player.bin +494F8 / +496E4 are pure loads, without
            // a phase native. 5A91E0 writes info+132 for the swing,
            // 5AC10C..5AC15C writes info+128 for the long release.
            let phase_load = match name.as_str() {
                "ledge-overhead-swing" => Some(0x3b040438),
                "ledge-overhead-swing-jump-long" => Some(0x3b040434),
                _ => None,
            };
            if offset == 0x34 && let Some(load) = phase_load && code.as_slice() == [
                0x16001800, 0x16011900, 0x16021a00, 0x16031b00, 0x18040100,
                0x3b04044c, load, 0x0e040400, 0x00040400,
            ] {
                return Ok(f);
            }
            // +438B0 / +43B28 are direct six-argument reads of the
            // targeted flight child's clock (info+352), not rate kernels.
            if offset == 0x38 && crate::player::ground_ledge_air(m.u32(s + 4)?) && code.as_slice() == [
                0x16001800, 0x16011900, 0x16021a00, 0x16031b00, 0x16041c00, 0x16051d00,
                0x18060100, 0x0c076001, 0x01060607, 0x0e060600, 0x00060600,
            ] {
                return Ok(f);
            }
            let mut uses_phase = false;
            let mut constants = Vec::new();
            for w in code {
                let index = (w >> 8) & 255;
                match w >> 24 {
                    0x13..=0x15 => {
                        let native = m.u32(statics + 4 * index)?;
                        // These five +38 callbacks advance via from-ups on
                        // info+592 (0x617e58); other from-ups users have
                        // different, independently supplied input channels.
                        let free_swing = offset == 0x38 && native == sid("from-ups")
                            && matches!(name.as_str(), "jump^free-rope-swing"
                                | "free-rope-swing-mid^front" | "free-rope-swing-front^mid"
                                | "free-rope-swing-mid^back" | "free-rope-swing-back^mid");
                        // +2100C / +211A4 use a distinct, support-driven
                        // frequency at info+88. The presenter requires that
                        // input to be populated before running these.
                        let ledge_strafe = offset == 0x38 && native == sid("from-ups")
                            && matches!(name.as_str(), "ledge-shimmy-left" | "ledge-shimmy-right");
                        // +50698 / +50824 / +509A8 / +50B44:
                        // from-ups(rate, dt * info[92] * instance[288]).
                        // Supported corner +21EAC/+21F1C/+21F8C use
                        // from-ups(rate, dt * info[92]) instead.
                        let outside = offset == 0x38 && native == sid("from-ups")
                            && crate::player::outside_corner_state(m.u32(s + 4)?);
                        // +21D7C/+21DE4 depend on the four selector
                        // rows. Never call them for a single-clip fallback.
                        let jump = offset == 0x38 && native == sid("player-lerp-anim-update-rate")
                            && matches!(name.as_str(), "ledge-jump-begin" | "ledge-jump-mid");
                        // +42064/+42458: from-ups with lerp(instance +296/+300, phase).
                        let short_exit = offset == 0x38 && native == sid("from-ups")
                            && matches!(name.as_str(), "climb-short-run" | "climb-short-close-run");
                        uses_phase |= free_swing || ledge_strafe || outside || jump || short_exit || crate::player::phase_native(native).is_some();
                    }
                    0x3f => constants.push(m.u32(statics + 4 * index)?),
                    _ => {}
                }
            }
            if uses_phase { phase_clips.extend(constants); Ok(f) } else { Ok(0) }
        };
        let (entry_phase, update_phase) = if module.name == sid("anim-player") {
            (phase_callback(0x34)?, phase_callback(0x38)?)
        } else { (0, 0) };
        // +ABF8 has a fixed pose, but all of its +44 return paths read
        // constant primary IDs. Request their CD records as well as the
        // pose's. These are not candidate leaves or alternate poses.
        if module.name == sid("anim-player") && name == "wall-rope-idle" {
            phase_clips.push(m.u32(s + 0x14)?);
            let selector = m.u32(s + 0x44)?;
            if selector != 0 && m.type_of(selector)? == sid("script-lambda") {
                let (statics, code) = crate::script::lambda_code(dc, selector)?;
                for word in code.into_iter().filter(|w| *w >> 24 == 0x3f) {
                    phase_clips.push(m.u32(statics + 4 * ((word >> 8) & 255))?);
                }
                phase_clips.sort_unstable();
                phase_clips.dedup();
            }
        }
        states.push(State { address: s, entry_phase, update_phase, phase_clips, name, id: m.u32(s + 4)?, animation: m.u32(s + 0x14)?, tree: m.u32(s + 0x10)?, transitions, mirror });
    }
    let mut guard_stop=std::collections::HashMap::new();
    let mut move_stop=std::collections::HashMap::new();
    let mut armed_idle_combat = None;
    let mut unarmed_idle_aware = None;
    let mut scripted_ap_exit = None;
    let mut ordinary_sprint = None;
    let mut ordinary_sprint_reselect = None;
    if module.name==sid("anim-npc") {
        // Actor +0x3c maps the group ID stored in an include to its
        // transition group. The PS3 fixes entry+0x14 and 2DF508 follows it.
        let registry=m.u32(actor+0x3c)?;
        if registry!=0 {
            let n=m.u32(registry)?;ensure!(n<=4096,"NPC transition group count");
            let rows=m.u32(registry+4)?;
            let mut groups=std::collections::HashMap::new();
            for i in 0..n {groups.insert(m.u32(rows+8*i)?,m.u32(rows+8*i+4)?);}
            // 2300A8 -> 2CF4C0 queues both requests. The second
            // enters through 2DF508's named group, not state.auto().
            let stock_edge = |from, request, target, flags, bound_kind, motion: f32,
                              expected_fade: f32| -> Result<Option<Transition>> {
                let Some(src) = states.iter().find(|s| s.id == from) else { return Ok(None); };
                let mut todo = vec![m.u32(src.address+48)?];
                let mut seen = std::collections::HashSet::new();
                let mut found = None;
                while let Some(g) = todo.pop() {
                    if g == 0 || !seen.insert(g) { continue; }
                    let count = m.u32(g)?;
                    ensure!(count <= 256, "NPC AP transition entries");
                    let rows = m.u32(g+4)?;
                    for i in 0..count {
                        let e = rows+36*i;
                        let id = m.u32(e)?;
                        let row_flags = m.u32(e+4)?;
                        if row_flags & 0x400 != 0 {
                            if let Some(&child) = groups.get(&id) { todo.push(child); }
                        } else if id == request {
                            let p = m.u32(e+8)?;
                            if found.is_some() || row_flags != flags || m.u32(e+12)? != target ||
                                p == 0 || m.u32(p+4)? != 1 || m.u32(p+8)? != 0 ||
                                m.f32(e+28)? != motion || m.f32(e+32)? != 0.
                            { return Ok(None); }
                            let b = m.u32(p)?;
                            if b == 0 || m.u32(b)? != bound_kind { return Ok(None); }
                            let lo = if bound_kind == 0 { 0. } else { m.f32(b+4)? };
                            let fade = m.f32(e+24)?;
                            if lo != if bound_kind == 0 { 0. } else { 1. }
                                || fade != expected_fade
                            { return Ok(None); }
                            found = Some(Transition { request, target, fade, entry: 0.,
                                goal_flags: flags, goal_phase: Some((lo, 1.)) });
                        }
                    }
                }
                Ok(found)
            };
            scripted_ap_exit = stock_edge(0x8eba_66b0, 0x0f17_aea1, 0xd723_6305, 0x80, 0, -1., 0.3)?
                .zip(stock_edge(0xd723_6305, 0x84a0_a932, 0x5a40_c6c2, 0x220, 2, 0.5, 0.5)?);
            // 21C3C0@21CDA4 -> 21C154. The actor's named group
            // selects +1CDF8, not the armed +213B4 or the same-state
            // acknowledgement. Only accept the audited predicate/curve.
            unarmed_idle_aware = stock_edge(
                sid("s_ambient-idle"), sid("aware"), sid("s_aware-idle"), 0x80, 0, -1., 0.5)?;
            ordinary_sprint = stock_edge(0xfd49_6248, 0x6a9f_2ccd, 0x5a40_c6c2, 0x80, 0, -1., 0.8)?;
            // 2DFD50 walks the original order, including named group
            // links. First match is the kind-8 graph angle, then the
            // unconditional fallback found through that native link.
            if let Some(sprint) = states.iter().find(|s|s.id == 0x5a40_c6c2) {
                let mut work = vec![(m.u32(sprint.address+48)?,false)];
                let mut visited=std::collections::HashSet::new();
                let mut selected=Vec::new();
                while let Some((p,entry))=work.pop() {
                    if p==0 { continue; }
                    if !entry {
                        if !visited.insert(p) { continue; }
                        let count=m.u32(p)?;
                        ensure!(count<=256,"NPC sprint transition count");
                        let array=m.u32(p+4)?;
                        work.extend((0..count).rev().map(|i|(array+36*i,true)));
                        continue;
                    }
                    let id=m.u32(p)?;
                    let flags=m.u32(p+4)?;
                    if flags&0x400!=0 {
                        if let Some(&g)=groups.get(&id) { work.push((g,false)); }
                    } else if id==0x6a9f_2ccd {
                        selected.push(p);
                    }
                }
                if let [retain,restart] = selected[..] {
                    let parsed = |r, flags, fade| -> Result<Option<(Transition,u32,u32)>> {
                        let p=m.u32(r+8)?;
                        if p==0 || m.u32(r+4)?!=flags || m.u32(r+12)?!=sprint.id
                            || m.f32(r+24)?!=fade || m.f32(r+28)? != -1. || m.f32(r+32)?!=0.
                            || m.u32(p+8)?!=0
                        { return Ok(None); }
                        let bound=m.u32(p)?;
                        Ok((bound!=0).then_some((Transition { request:0x6a9f_2ccd,target:sprint.id,
                            fade, entry:0., goal_flags:flags, goal_phase:None },m.u32(p+4)?,bound)))
                    };
                    if let (Some((retain,8,angle)),Some((restart,1,any))) =
                        (parsed(retain,1,0.)?,parsed(restart,2,0.4)?)
                        && m.u32(angle)?==3 && m.u32(any)?==0
                    {
                        let lo=m.f32(angle+4)?;
                        let hi=m.f32(angle+8)?;
                        if (lo,hi)==(-5.,5.) {
                            ordinary_sprint_reselect=Some(SprintReselect {within_degrees:(lo,hi),retain,restart});
                        }
                    }
                }
            }
            for s in states.iter().filter(|s|s.name.ends_with("-walk") || s.name.ends_with("-run")
                || s.id == sid("s_ambient-gunout-idle")) {
                let armed = s.id == sid("s_ambient-gunout-idle");
                let request = sid(if armed { "combat" } else { "idle" });
                let mut todo=vec![m.u32(s.address+0x30)?];let mut seen=std::collections::HashSet::new();
                let mut matches=Vec::new();
                while let Some(g)=todo.pop(){
                    if g==0 || !seen.insert(g){continue}
                    let n=m.u32(g)?;ensure!(n<=256,"NPC transition entries");
                    let rows=m.u32(g+4)?;
                    for i in 0..n {
                        let e=rows+36*i;let id=m.u32(e)?;let flags=m.u32(e+4)?;
                        if flags&0x400!=0 {
                            if let Some(&child)=groups.get(&id){todo.push(child)}
                        } else if id == request {
                            let pred=m.u32(e+8)?;
                            // Single phase predicate, empty bound flags, no expressions,
                            // no linked sequel. Conditional/ambiguous rows stay unsupported.
                            let plain=flags==0x80 && pred!=0 && m.u32(pred+4)?==1 && m.u32(pred+8)?==0
                                && m.u32(pred)?!=0 && m.u32(m.u32(pred)?)?==0;
                            matches.push((plain,m.u32(e+12)?,m.f32(e+24)?,e));
                        }
                    }
                }
                if let [(true,target,fade,e)]=matches[..] && fade.is_finite() && fade>=0. {
                    if !armed {
                        if s.name.ends_with("-walk") { guard_stop.insert((s.id,target),fade); }
                        // Only the verified plain idle destination:
                        // shared motion fade, entry phase zero and no
                        // flag forcing the separate mode-1 end-phase check.
                        if m.f32(e+28)? == -1. && m.f32(e+32)? == 0.
                            && let Some(t) = states.iter().find(|t| t.id == target)
                            && t.name.ends_with("-idle") && m.u32(t.address+12)? & 2 == 0
                        {
                            move_stop.insert(s.id, crate::npc::MoveStop { from:s.id, to:target, fade });
                        }
                    } else if target == sid("s_combat-gunout-idle")
                        && m.f32(e+28)? == -1. && m.f32(e+32)? == 0. {
                        // 2E3A50 (+7E8, 465123BF) follows the named include
                        // to +213D8. 2E6C58 installs +1A30 with curve 2.
                        armed_idle_combat = Some(Transition {
                            request, target, fade, entry: m.f32(e+32)?, goal_flags: m.u32(e+4)?,
                            goal_phase: Some((0.,1.)),
                        });
                    }
                }
            }
        }
    }
    let mut player_hand_targets = std::collections::HashMap::new();
    let mut pickup_reach_frames = std::collections::HashMap::new();
    if module.name == sid("anim-player") {
        let default = module.entries.iter().find(|(key, _)| *key == 0x3534_aa56).map(|(_, at)| *at);
        let admitted: Vec<_> = [(sid("idle-hands"), sid("idle-hands")),
            (0xfec2_db76, sid("idle-hands")), (sid("ledge-grab-hands"), sid("ledge-grab-hands"))]
            .into_iter().filter_map(|(hand, clip)| {
                let s = states.iter().find(|s| s.id == hand)?;
                (m.type_of(s.tree).ok()? == crate::anim_tree::TYPE_ANIMATION
                    && m.u32(s.tree).ok()? == clip && m.u32(s.tree + 0x0c).ok()? == 0
                    && m.u32(s.tree + 0x14).ok()? == 0).then_some(hand)
            }).collect();
        for state in &states {
            let Some(row) = m.u32(state.address + 0x40).ok().filter(|&p| p != 0).or(default) else { continue };
            if !dc.uc1 && !dc.uc3
                && matches!(state.id, 0xbd34_a465 | 0x7ca2_0b13)
                && m.type_of(row).ok() == Some(0x5f32_c12e)
                && let Some(frames) = m.f32(row + 0xfc).ok().filter(|f| f.is_finite() && *f >= 0.)
            { pickup_reach_frames.insert(state.id, frames); }
            if m.type_of(row).ok() == Some(0x5f32_c12e)
                && let Some(hand) = m.u32(row + 0x0c).ok().filter(|v| admitted.contains(v))
            {
                player_hand_targets.insert(state.id, hand);
            }
        }
    }
    let roles = module.entries.iter().find(|(n, _)| *n == sid("default-player-transition-set"))
        .map(|&(_, at)| -> Result<[u32; 18]> {
            let mut r = [0; 18];
            for (i, w) in r.iter_mut().enumerate() {
                *w = m.u32(at + 4 * i as u32)?;
            }
            Ok(r)
        }).transpose()?;
    let mut aliases = std::collections::HashMap::new();
    if dc.uc3 && module.name == sid("anim-npc") {
        for stance in ["ambient", "aware", "combat", "ambient-gunout", "aware-gunout", "combat-gunout"] {
            for motion in ["idle", "walk", "run", "sprint"] {
                let (from, to) = (sid(&format!("s_{stance}-{motion}")), sid(&format!("s_{motion}")));
                if states.iter().any(|s| s.id == to) && !states.iter().any(|s| s.id == from) {
                    aliases.insert(from, to);
                }
            }
        }
    }
    Ok(StateTable { states, initial, guard_stop, move_stop, armed_idle_combat, unarmed_idle_aware, scripted_ap_exit, ordinary_sprint, ordinary_sprint_reselect, player_hand_targets, pickup_reach_frames, roles, aliases })
}

/// A running instance: the current state, the time in it and the state
/// being faded out.
#[derive(Clone, Debug)]
pub struct Machine {
    pub state: u32,
    pub time: f32,
    pub previous: Option<(u32, f32)>,
    /// Fade duration of the last change, seconds.
    pub fade: f32,
}

impl Machine {
    /// For the audited pipe group the previous/current pair and duration
    /// identify a single edge. Never borrow a different route's blend.
    pub(crate) fn unique_edge<'a>(&self, table: &'a StateTable) -> Option<&'a Transition> {
        let (from, _) = self.previous?;
        let mut matches = table.get(from)?.transitions.iter()
            .filter(|t| t.target == self.state && t.fade == self.fade);
        let edge = matches.next()?;
        matches.next().is_none().then_some(edge)
    }

    pub fn new(table: &StateTable) -> Self {
        Self { state: table.initial, time: 0., previous: None, fade: 0. }
    }

    /// Enter `target` directly (no transition of the current state names
    /// it), fading over `fade` seconds.
    pub fn force(&mut self, target: u32, fade: f32) {
        self.enter(target, fade);
    }

    fn enter(&mut self, target: u32, fade: f32) {
        self.previous = Some((self.state, self.time));
        self.state = target;
        self.time = 0.;
        self.fade = fade.max(0.);
    }

    /// Request a transition by name; true when the current state has it.
    pub fn request(&mut self, table: &StateTable, request: u32) -> bool {
        let Some(t) = table.get(self.state).and_then(|s| s.transition(request)).cloned() else { return false };
        if table.get(t.target).is_none() {
            return false;
        }
        self.enter(t.target, t.fade);
        true
    }

    /// 4FD03C -> 2E7A30 -> 2DFC40 searches for a TARGET state. The
    /// route's first transition, not the target SID, is submitted to the
    /// animator if the current phase permits it (2DFD50). Constrain the
    /// first hop to the caller's audited group; don't bypass a condition.
    fn phased_goal(&mut self, table:&StateTable, target:u32, phase:f32, accepts:fn(&str)->bool)->bool {
        use std::collections::{VecDeque,HashSet};
        if self.state==target {return false}
        let mut todo=VecDeque::from([(self.state,None)]);let mut seen=HashSet::from([self.state]);
        while let Some((id,first))=todo.pop_front() {
            let Some(s)=table.get(id) else{continue};
            for t in &s.transitions {
                if t.goal_flags&0xc00!=0 || !seen.insert(t.target){continue}
                let initial=first.unwrap_or(t);
                if t.target==target {
                    if initial.goal_phase.is_some_and(|(lo,hi)|phase>=lo&&phase<=hi)
                        && table.get(initial.target).is_some_and(|s|accepts(&s.name)) {
                        self.enter(initial.target,initial.fade);return true
                    }
                    return false
                }
                todo.push_back((t.target,Some(initial)));
            }
        }
        false
    }

    pub(crate) fn edge_climb_goal(&mut self, table: &StateTable, run: bool, phase: f32) -> bool {
        self.phased_goal(table, sid(if run { "run" } else { "idle" }), phase,
            |name| crate::player::climb_edge(sid(name)))
    }

    pub(crate) fn cover_goal(&mut self, table:&StateTable, target:u32, phase:f32)->bool {
        self.phased_goal(table, target, phase, crate::player::low_edge_travel_state)
    }

    /// Stiff-vine owner 686BA8 requests the climb goal (686D3C/686D44),
    /// not an unconditional cut to the intermediate animation. The
    /// first edge at +6FCAC and the slide edge +6FCD0 in anim-player.bin
    /// both test the phase of the currently playing idle.
    pub(crate) fn pipe_request(&mut self, table: &StateTable, request: u32, phase: f32) -> bool {
        if self.state == sid("stiff-vine-idle") {
            let target = match request {
                0xfbc9_d5e6 => sid("stiff-vine-climb"),
                0x3e0d_0961 => sid("stiff-vine-slide"),
                _ => return false,
            };
            return self.phased_goal(table, target, phase, |s| matches!(s, "stiff-vine-idle^climb" | "stiff-vine-slide"));
        }
        self.request(table, request)
    }

    /// 4FD03C -> 2E7A30 -> 2E398C, +B517C tests the outgoing
    /// normalized phase (>= .2) before admitting the long jump.
    pub(crate) fn bar_jump_goal(&mut self, table: &StateTable, phase: f32) -> bool {
        self.state == sid("ledge-overhead-swing")
            && self.phased_goal(table, sid("ledge-overhead-swing-jump-long"), phase,
                |s| s == "ledge-overhead-swing-jump-long")
    }

    /// Advance; `duration` is the current animation's length. At the end
    /// the `auto` transition is taken (a self-loop restarts the clip).
    /// Returns true when the state changed or restarted.
    pub fn advance(&mut self, table: &StateTable, seconds: f32, duration: f32) -> bool {
        self.time += seconds;
        if duration <= 0. || self.time < duration {
            return false;
        }
        match table.get(self.state).and_then(State::auto).cloned() {
            Some(t) if t.target == self.state => {
                self.time %= duration.max(1e-3);
                false
            }
            Some(t) if table.get(t.target).is_some() => {
                self.enter(t.target, t.fade);
                true
            }
            None if let Some(next) = table.role_successor(self.state) => {
                self.enter(next, 0.2);
                true
            }
            _ => {
                self.time = duration;
                false
            }
        }
    }
}
