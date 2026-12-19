// SPDX-License-Identifier: MPL-2.0
//! Native script boot and task start.
//!
//! Boot loads `startup.bin` and runs its `top-level` lambda, whose
//! `add-import-module`/`add-load-module` calls name the global modules in
//! order; each is then loaded from `dc1.psarc` (`NAME.bin`). Starting a
//! task subnode selects it in the task graph, loads the node's `ss-…`
//! module and starts a process for every spawner of the loaded level
//! packages that carries a `state-script` property (process name = the
//! spawner name).
use crate::dc::{Dc, TYPE_SCRIPT_LAMBDA, sid};
use crate::scene::SpawnerRecord;
use crate::ss::{Property, Runtime, World};
use crate::task::Graph;
use anyhow::{Context, Result, ensure};
use std::{collections::HashMap, sync::Arc};

/// Reads a module file (`NAME.bin`) of `dc1.psarc`.
pub trait ModuleSource {
    /// All module names (file stems).
    fn names(&self) -> Vec<String>;
    fn read(&self, name: &str) -> Result<Vec<u8>>;
}

pub struct Game {
    pub rt: Runtime,
    /// Module stem by `StringId`.
    names: Arc<HashMap<u32, String>>,
    pub loaded: Vec<String>,
    /// UC3 `modules.bin`: the modules each module needs loaded first.
    modules: ModuleIndex,
    /// UC1 encounter table, loaded outside the normal DC startup lambda.
    pub uc1_encounters: Option<crate::uc1_encounter::EncounterCatalog>,
    uc1_encounter_runtime: Option<ActiveUc1Encounter>,
    uc1_igc: Option<crate::uc1_encounter::IgcCatalog>,
    uc1_timer: Option<ActiveUc1Timer>,
    uc1_jungle_intro_timer: Option<ActiveUc1Timer>,
    uc1_intro_voice: Option<ActiveUc1IntroVoice>,
    uc1_amazon_intro: Option<crate::uc1_amazon_intro::Active>,
    uc1_amazon_child: Option<Uc1BoardingDialogue>,
    uc1_ai: Option<ActiveUc1Ai>,
    uc1_state_objects: crate::uc1_state_object::Catalog,
    uc1_archetypes: crate::uc1_npc::Catalog,
}

struct ActiveUc1Ai {
    owner: crate::ss::TaskIncarnation,
    at: (usize, usize),
    callback: u32,
    blocked: bool,
}

/// These call sites and statics were walked in retail ai.bin. This exact
/// routine copies the process argument r65 to local r1 but never reads it.
/// Other task lambdas can dereference their native process; the managed
/// host has no compatible object for them.
const UC1_JUNGLE_AI: u32 = sid("*ai-jungle-a-1-encounter-1-update*");
const UC1_JUNGLE_WAVE: u32 = 0xfc7b_2e5b;
const UC1_JUNGLE_WAVE_ARMED: u32 = 0x1523_098f;
const UC1_AI_CONTINUE: u32 = 0xa06d_20cb;
const UC1_AI_COMPLETE: u32 = 0x2061_c32f;

fn uc1_jungle_ai_matches(dc: &Dc, lambda: u32) -> Result<bool> {
    let (statics, words) = crate::script::lambda_code(dc, lambda)?;
    if words.len() != 296 { return Ok(false); }
    // Relocation-independent instruction fingerprint. Function names and
    // literal/atom operands are checked separately below.
    let fingerprint = words.iter().flat_map(|word| word.to_be_bytes()).fold(
        0xcbf2_9ce4_8422_2325u64, |state, byte|
            (state ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    if fingerprint != 0xa603_62fb_a8d4_5421 { return Ok(false); }
    let slots = [
        sid("print-string"), 0, sid("ai-atom-set!"), 0xb03b_f6ca, 0x0b64_598a,
        UC1_JUNGLE_WAVE_ARMED, 0x4ace_2e25, 0x7d46_5881, 0x4e0f_3392, 0xaf5f_995d,
        sid("ai-atom?"), sid("display-message-id"), 0xc658_b427, 0x5048_6397, 0x9890_e727,
        0xb3ef_13f8, 0x5489_7e20, 0x4a89_26fb, 0xe129_cd58, UC1_JUNGLE_WAVE,
        sid("spawn-entity"), 0, 0, sid("spawn-npc-in-combat"), 0, sid("npc-killed?"),
        sid("pirate-47"), sid("pirate-48"), sid("pirate-182"), UC1_AI_COMPLETE, UC1_AI_CONTINUE,
    ];
    for (slot, expected) in slots.into_iter().enumerate() {
        let value = dc.mem.u32(statics + slot as u32 * 4)?;
        let matches = match slot {
            1 => dc.mem.cstr(value)? == "jungle-a-1 encounter-1 initialized",
            21 => dc.mem.cstr(value)? == "pirate-47",
            22 => dc.mem.cstr(value)? == "pirate-48",
            24 => dc.mem.cstr(value)? == "pirate-182",
            _ => value == expected,
        };
        if !matches { return Ok(false); }
    }
    Ok(true)
}

struct ActiveUc1IntroVoice {
    owner: crate::ss::TaskIncarnation,
    at: (usize, usize),
    deadline: f64,
    voice: Option<crate::uc1_encounter::IntroVoice>,
}

struct ActiveUc1Timer {
    owner: crate::ss::TaskIncarnation,
    at: (usize, usize),
    deadline: f64,
}

struct ActiveUc1Encounter {
    owner: crate::ss::TaskIncarnation,
    at: (usize, usize),
    foreground: Uc1Lane,
    parallel: Vec<(usize, Uc1Lane)>,
}

struct Uc1Lane {
    id: u32,
    cursor: crate::uc1_encounter::Cursor,
    stop: Option<crate::uc1_encounter::Stop>,
    openings: Vec<Uc1BoatIgc>,
    rescue: Option<Uc1RescueIgc>,
    sinking_effects: Option<Uc1SinkingEffects>,
    sinking_retired: Option<(u32, u64)>,
    rescue_retired: Option<u32>,
    independent_voice_children: Vec<Uc1BoardingDialogue>,
}

/// The verified prefix of the first boat cue is owned by its encounter
/// incarnation, independent of what the parent command lane is waiting on.
struct Uc1BoatIgc {
    id: u32,
    name: String,
    motion: Option<crate::uc1_encounter::OpeningMotion>,
    follow_up: Option<crate::uc1_encounter::OpeningMotion>,
    finish_event: Option<u32>,
    receipt: Option<(u32, u64)>,
    timer: crate::uc1_encounter::ArmedIgcTimer,
    dialogue: Option<Uc1BoardingDialogue>,
}
/// Attested tracks of the rescue cue. A terminal is possible only from
/// the original self-deactivation row, not from the end of any one
/// fragment or from the first actor returning an animation receipt.
struct Uc1RescueIgc {
    cue: crate::uc1_encounter::RescueOpening,
    started: f64,
    hull_generation: u64,
    flyby_generation: u64,
    hull_next: usize,
    hull_wait: Option<(u32, u64)>,
    flyby_dispatched: bool,
    first_command: Option<crate::uc1_encounter::ArmedIgcTimer>,
    stinger: Option<crate::uc1_encounter::TimerEvent>,
    stinger_clock: Option<crate::uc1_encounter::ArmedIgcTimer>,
    timer_tail: Option<crate::uc1_encounter::RescueTimerTail>,
    tail_clock: Option<RescueTailClock>,
    plane_dialogue: Option<crate::uc1_encounter::RescuePlaneDialogue>,
    plane_voice_clock: Option<(f64, usize)>,
    plane_look_offer: Option<crate::uc1_encounter::RescuePlaneLook>,
    dof: Option<crate::uc1_encounter::RescueDof>,
    last_poll: f64,
    props: Option<RescuePropClock>,
    dialogues: Vec<Uc1BoardingDialogue>,
    release: Option<(u64, u32)>,
}
struct RescuePropClock {
    script: [(crate::uc1_encounter::RescuePropEvent, u64); 4],
    next: usize,
    started: f64,
}

impl RescuePropClock {
    fn new(started: f64, script: [crate::uc1_encounter::RescuePropEvent; 4], world: &dyn World) -> Self {
        Self { script: script.map(|cue| (cue, world.binding_generation(cue.actor))), next: 0, started }
    }

    fn poll(&mut self, world: &dyn World) -> Option<u32> {
        let &(cue, generation) = self.script.get(self.next)?;
        let now = world.now();
        if !crate::uc1_encounter::igc_wait_elapsed(self.started, now, cue.delay) { return None; }
        self.started = now;
        self.next += 1;
        (world.object_spawned(cue.actor) && world.binding_generation(cue.actor) == generation)
            .then_some(cue.lambda)
    }
}

struct RescueTailClock {
    script: crate::uc1_encounter::RescueTimerTail,
    next: usize,
    started: f64,
    player_generation: Option<u64>,
    observed_lock: bool,
    release: Option<(u64, u32)>,
}

impl RescueTailClock {
    fn poll(&mut self, world: &dyn World, hull_is_current: bool, rows: &mut Vec<u32>) -> bool {
        let Some(&delay) = self.script.waits.get(self.next) else { return true; };
        let now = world.now();
        if !crate::uc1_encounter::igc_wait_elapsed(self.started, now, delay) { return false; }
        let player = world.binding_generation(sid("player"));
        self.observed_lock |= self.player_generation == Some(player) && world.uc1_rescue_lock_observed();
        // The lock and two fixed view markers must have live compatible
        // receivers before entering this transaction. Once started the
        // releases are delivered even if the D1 hull retires.
        match self.next {
            0 if hull_is_current && world.uc1_rescue_tail_ready() => {
                self.player_generation = Some(player);
                rows.extend(self.script.lambdas[0..3].iter().copied());
            }
            0 => return true,
            1 if hull_is_current => rows.push(self.script.lambdas[3]),
            2 if self.player_generation == Some(player) => rows.push(self.script.lambdas[4]),
            3 => {
                rows.extend(self.script.lambdas[5..7].iter().copied());
                if self.player_generation == Some(player) {
                    rows.push(self.script.lambdas[7]);
                    if self.observed_lock && self.script.deactivate != 0 {
                        self.release = Some((player, self.script.deactivate));
                    }
                }
            }
            _ => {}
        }
        self.next += 1;
        self.started = now;
        self.next == self.script.waits.len()
    }
}

impl Uc1RescueIgc {
    fn new(cue: crate::uc1_encounter::RescueOpening, started: f64, world: &dyn World) -> Self {
        let hull_generation = world.binding_generation(cue.hull[0].actor);
        let flyby_generation = world.binding_generation(cue.flyby.actor);
        Self { cue, started, hull_generation, flyby_generation, hull_next: 0, hull_wait: None,
            flyby_dispatched: false, first_command: None, stinger: None, stinger_clock: None,
            timer_tail: None, tail_clock: None, plane_dialogue: None, plane_voice_clock: None,
            plane_look_offer: None, dof: None, last_poll: started, props: None,
            dialogues: Vec::new(), release: None }
    }

    fn poll(&mut self, world: &mut dyn World, rows: &mut Vec<u32>) -> Option<u32> {
        if let Some((player, deactivate)) = self.release {
            if player != world.binding_generation(sid("player")) {
                self.release = None;
            } else if world.uc1_rescue_releases_observed() {
                self.release = None;
                // The original lambda owns this cue and runs after the
                // three releases. Never send it without its IGC owner.
                return Some(deactivate);
            }
        }
        // A new clip must produce its own receipt: a later request cannot
        // accidentally complete this lane, even on the same actor.
        if let Some(wait) = self.hull_wait && world.uc1_igc_clip_finished(wait.0, wait.1) {
            self.hull_wait = None;
        }
        if self.hull_wait.is_none() && let Some(action) = self.cue.hull.get(self.hull_next)
            && world.binding_generation(action.actor) == self.hull_generation
        {
            let preceding = Uc1BoatIgc::capture_receipt(world, action.actor);
            if Uc1BoatIgc::submit(action, world) == Some(true) {
                if self.hull_next == 2 {
                    // The last boat row calls play-animation, not igc-play-animation.
                    self.hull_next += 1;
                } else if let Some(wait) = Uc1BoatIgc::capture_receipt(world, action.actor)
                    && Some(wait) != preceding
                {
                    self.hull_wait = Some(wait);
                    self.hull_next += 1;
                }
            }
        }
        if !self.flyby_dispatched
            && world.binding_generation(self.cue.flyby.actor) == self.flyby_generation
            && crate::uc1_encounter::igc_wait_elapsed(self.started, world.now(), self.cue.flyby_delay)
            && Uc1BoatIgc::submit(&self.cue.flyby, world) == Some(true)
        {
            self.flyby_dispatched = true;
            self.plane_voice_clock = Some((world.now(), 0));
        }
        // Stage numbers retirements from zero: generation 0 is the first
        // live prop, not a failed lookup when the process is also present.
        let same_aircraft = world.binding_generation(self.cue.flyby.actor) == self.flyby_generation
            && world.object_spawned(self.cue.flyby.actor);
        if !same_aircraft {
            self.plane_look_offer = None;
        }
        if let Some((started, index)) = self.plane_voice_clock
            && let Some(dialogue) = self.plane_dialogue
        {
            if crate::uc1_encounter::igc_wait_elapsed(started, world.now(), dialogue.prelude[index]) {
                if index == 0 {
                    if same_aircraft && dialogue.look.target == self.cue.flyby.actor {
                        // Authored rows 6/7 belong to this rescue director.
                        // The later VO wait starts regardless of look selection.
                        self.plane_look_offer = Some(dialogue.look);
                    }
                    // The SetDof row belongs to the IGC, not to the
                    // plane's weak handle. Losing the aircraft invalidates
                    // the context target, never this director contribution.
                    self.dof = Some(crate::uc1_encounter::RescueDof { words: dialogue.look.dof_arguments, weight: 0. });
                    self.plane_voice_clock = Some((world.now(), 1));
                } else {
                    self.plane_voice_clock = None;
                    self.dialogues.push(Uc1BoardingDialogue::plane(world.now(), dialogue));
                }
            }
        }
        let now = world.now();
        if let Some(dof) = &mut self.dof { dof.update((now - self.last_poll) as f32); }
        self.last_poll = now;
        if let Some(command) = self.first_command.as_mut().and_then(|timer| timer.poll(world.now()))
            && world.binding_generation(self.cue.hull[0].actor) == self.hull_generation
        {
            rows.push(command.lambda);
            if let Some(stinger) = self.stinger.take() {
                self.stinger_clock = Some(crate::uc1_encounter::ArmedIgcTimer::new(world.now(), stinger));
            }
        }
        if let Some(stinger) = self.stinger_clock.as_mut().and_then(|timer| timer.poll(world.now())) {
            rows.push(stinger.lambda);
            if let Some(script) = self.timer_tail.take() {
                self.tail_clock = Some(RescueTailClock { script, next: 0, started: world.now(),
                    player_generation: None, observed_lock: false, release: None });
            }
        }
        let hull_is_current = world.binding_generation(self.cue.hull[0].actor) == self.hull_generation;
        if let Some(tail) = &mut self.tail_clock && tail.poll(world, hull_is_current, rows) {
            self.release = tail.release;
            self.tail_clock = None;
        }
        if let Some(lambda) = self.props.as_mut().and_then(|clock| clock.poll(world)) {
            rows.push(lambda);
        }
        self.dialogues.retain_mut(|dialogue| !dialogue.poll(world));
        None
    }
}
/// The encounter owns this child. The original two waits start from
/// each observed track step, not from an absolute frame timestamp.
struct Uc1SinkingEffects {
    script: crate::uc1_encounter::SinkingEffectsLane,
    edge: usize,
    at: f64,
    player_generation: u64,
    dialogue: Option<Uc1BoardingDialogue>,
    repeat_reaction_at: Option<f64>,
    tail_at: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SinkingTrackStatus { Active, Retired, Stale }

impl Uc1SinkingEffects {
    fn poll(&mut self, world: &mut dyn World, rows: &mut Vec<u32>) -> SinkingTrackStatus {
        if self.player_generation != world.binding_generation(sid("player"))
            || !world.level_spawn_player_ready()
        {
            self.edge = self.script.waits.len();
            self.dialogue = None;
            self.repeat_reaction_at = None;
            self.tail_at = None;
            return SinkingTrackStatus::Stale;
        }
        let now = world.now();
        if self.repeat_reaction_at.is_some_and(|first| {
            crate::uc1_encounter::igc_wait_elapsed(first, now, self.script.reaction_interval)
        }) {
            self.repeat_reaction_at = None;
            rows.push(self.script.reactions[1]);
        }
        if let Some(&wait) = self.script.waits.get(self.edge)
            && crate::uc1_encounter::igc_wait_elapsed(self.at, now, wait)
        {
            self.at = now;
            self.edge += 1;
            if self.edge == 1 {
                // Source cue row 7 has no branch on the native's return.
                rows.extend([self.script.shake, self.script.sound]);
            } else {
                // The local camera-track row 9 signals the voice track,
                // never an encounter/IGC terminal receipt.
                self.dialogue = Some(Uc1BoardingDialogue::pair(now, self.script.dialogue));
                rows.push(self.script.reactions[0]);
                self.repeat_reaction_at = Some(now);
                self.tail_at = Some(now);
            }
        }
        if self.dialogue.as_mut().is_some_and(|dialogue| dialogue.poll(world)) {
            self.dialogue = None;
        }
        // Retail 0x4d6638 -> 0x4dc650 retires each track at its last
        // row; 0x4e34a4 -> 0x4db3e0 closes its own IGC once the active
        // track count is zero. The explicit child activate (0x4e65f0 ->
        // 0x4e6754 -> 0x1a3d00) spawns another instance; its VO receipt
        // does not hold the parent past the latter's own row 13 wait.
        if self.repeat_reaction_at.is_none()
            && self.tail_at.is_some_and(|at|
                crate::uc1_encounter::igc_wait_elapsed(at, now, self.script.camera_tail_wait)
                && crate::uc1_encounter::igc_wait_elapsed(at, now, self.script.voice_tail_wait))
        {
            return SinkingTrackStatus::Retired;
        }
        SinkingTrackStatus::Active
    }
}

enum DialogueStep {
    Voice(u32, u32),
    Pause(f32),
}
struct Uc1BoardingDialogue {
    timer: (f64, f32),
    steps: std::collections::VecDeque<DialogueStep>,
    wait: Option<crate::vox::SpeechReceipt>,
}
impl Uc1BoardingDialogue {
    fn lines<const N: usize>(now: f64, delay: f32, lines: [(u32, u32); N]) -> Self {
        Self { timer: (now, delay),
            steps: lines.map(|(actor, line)| DialogueStep::Voice(actor, line)).into(), wait: None }
    }

    fn pair(now: f64, dialogue: crate::uc1_encounter::BoardingDialogue) -> Self {
        Self::lines(now, dialogue.delay, dialogue.lines)
    }

    fn plane(now: f64, dialogue: crate::uc1_encounter::RescuePlaneDialogue) -> Self {
        let [(a, x), (b, y), (c, z)] = dialogue.voices;
        Self { timer: (now, 0.), steps: [DialogueStep::Voice(a, x), DialogueStep::Voice(b, y),
            DialogueStep::Pause(dialogue.pause), DialogueStep::Voice(c, z)].into(), wait: None }
    }

    fn poll(&mut self, world: &mut dyn World) -> bool {
        let now = world.now();
        if !crate::uc1_encounter::igc_wait_elapsed(self.timer.0, now, self.timer.1) { return false; }
        if self.wait.as_ref().is_some_and(|receipt| !receipt.done(now, now)) {
            return false;
        }
        self.wait = None;
        while let Some(step) = self.steps.pop_front() {
            let (speaker, line) = match step {
                DialogueStep::Voice(speaker, line) => (speaker, line),
                DialogueStep::Pause(delay) => { self.timer = (now, delay); return false; }
            };
            if !world.object_spawned(speaker) { continue; }
            // 0x4de450 binds this track's @~done only when the
            // original say returns a voice process, not for a missing line.
            if let Some(receipt) = world.start_uc1_igc_speech(speaker, line) {
                self.wait = Some(receipt);
                return false;
            }
        }
        true
    }
}
impl Uc1BoatIgc {
    fn start(cue: &crate::uc1_encounter::IgcDefinition, dc: &Dc,
        catalog: Option<&crate::uc1_encounter::IgcCatalog>, now: f64) -> Result<Option<Self>> {
        if !now.is_finite() { return Ok(None); }
        let (Some(motion), Some(trigger)) = (
            cue.verified_opening(dc)?, cue.verified_timer_event(dc)?
        ) else { return Ok(None); };
        let (follow_up, finish_event) = if let Some(idle) = cue.verified_idle(dc)? {
            (idle, None)
        } else if let Some((exit, event)) = cue.verified_boarding_departure(dc)? {
            (exit, Some(event))
        } else {
            return Ok(None);
        };
        let dialogue = if let Some(catalog) = catalog {
            if let Some((delay, lines)) = cue.verified_first_attack_dialogue(dc, catalog)? {
                Some(Uc1BoardingDialogue::lines(now, delay, lines))
            } else {
                cue.verified_boarding_dialogue(dc, catalog)?.map(|dialogue| Uc1BoardingDialogue::pair(now, dialogue))
            }
        } else { None };
        Ok(Some(Self { id: cue.id, name: cue.name.clone(), motion: Some(motion),
            follow_up: Some(follow_up), finish_event, receipt: None,
            timer: crate::uc1_encounter::ArmedIgcTimer::new(now, trigger), dialogue }))
    }

    fn submit(action: &crate::uc1_encounter::OpeningMotion, world: &mut dyn World) -> Option<bool> {
        if !world.object_spawned(action.actor) { return None; }
        let (position_rotation, _) = world.spawner_locator(action.locator)?;
        let animation = crate::ss::Animate {
            rate: Some(1.), locator: Some(position_rotation), ..Default::default()
        };
        Some(world.animate(action.actor, action.clip, &animation))
    }

    fn capture_receipt(world: &dyn World, actor: u32) -> Option<(u32, u64)> {
        let (owner, serial) = world.animation_wait_receipt(actor);
        (serial != 0).then_some((owner, serial))
    }

    fn poll(&mut self, world: &mut dyn World, rows: &mut Vec<u32>) {
        if let Some(action) = self.motion.as_ref()
            && let Some(accepted) = Self::submit(action, world)
        {
            let actor = action.actor;
            self.motion = None;
            if accepted {
                // 0x4de618 -> 0x4ddef8 binds @~done to the actual motion.
                self.receipt = Self::capture_receipt(world, actor);
            }
            world.print(&format!("UC1 IGC {}: first authored motion request accepted={accepted}; no track completion", self.name));
        }
        if let Some((owner, serial)) = self.receipt && world.uc1_igc_clip_finished(owner, serial) {
            self.receipt = None;
            if let Some(follow_up) = self.follow_up.take() {
                if let Some(accepted) = Self::submit(&follow_up, world) {
                    if self.finish_event.is_some() {
                        if accepted {
                            let next = Self::capture_receipt(world, follow_up.actor);
                            self.receipt = next.filter(|receipt| *receipt != (owner, serial));
                        }
                        world.print(&format!("UC1 IGC {}: authored exit after @~done accepted={accepted}", self.name));
                    } else {
                        world.print(&format!("UC1 IGC {}: authored idle after @~done accepted={accepted}; crew-killed unresolved", self.name));
                    }
                }
            } else if let Some(finish) = self.finish_event.take() {
                rows.push(finish);
            }
        }
        if let Some(event) = self.timer.poll(world.now()) {
            rows.push(event.lambda);
        }
        if self.dialogue.as_mut().is_some_and(|dialogue| dialogue.poll(world)) {
            self.dialogue = None;
        }
    }
}

#[cfg(test)]
#[test]
fn uc1_rescue_keeps_the_two_lanes_on_independent_clocks_and_owners() -> Result<()> {
    use crate::uc1_encounter::{OpeningMotion, RescueOpening};
    #[derive(Default)]
    struct Trace {
        now: f64,
        hull_generation: u64,
        plane_generation: u64,
        player_generation: u64,
        serial: u64,
        finished: u64,
        tail_ready: bool,
        locked: bool,
        released: bool,
        seen: Vec<u32>,
    }
    impl World for Trace {
        fn now(&self) -> f64 { self.now }
        fn print(&mut self, _: &str) {}
        fn level_spawned(&self, _: u32) -> bool { true }
        fn object_spawned(&self, actor: u32) -> bool { actor == 1 || actor == 2 }
        fn spawn(&mut self, _: u32) -> bool { false }
        fn kill(&mut self, _: u32) -> bool { false }
        fn locator(&self, _: u32) -> Option<([f32; 3], [f32; 4])> {
            Some(([0.; 3], [0., 0., 0., 1.]))
        }
        fn property(&self, _: u32, _: u32) -> Option<Property> { None }
        fn fade(&mut self, _: [f32; 3], _: f32, _: f32) {}
        fn camera(&mut self, _: u32, _: f32) {}
        fn player_controls(&mut self, _: bool) {}
        fn uc1_rescue_tail_ready(&self) -> bool { self.tail_ready }
        fn uc1_rescue_lock_observed(&self) -> bool { self.locked }
        fn uc1_rescue_releases_observed(&self) -> bool { self.released }
        fn sticks(&self, _: u32) -> [f32; 4] { [0.; 4] }
        fn binding_generation(&self, actor: u32) -> u64 {
            if actor == 1 { self.hull_generation }
            else if actor == sid("player") { self.player_generation }
            else { self.plane_generation }
        }
        fn animate(&mut self, actor: u32, clip: u32, _: &crate::ss::Animate) -> bool {
            if actor == 1 { self.serial += 1; }
            self.seen.push(clip);
            true
        }
        fn animation_wait_receipt(&self, actor: u32) -> (u32, u64) { (actor, self.serial) }
        fn uc1_igc_clip_finished(&self, actor: u32, serial: u64) -> bool {
            actor == 1 && serial == self.serial && serial == self.finished
        }
    }
    let mut trace = Trace { hull_generation: 3, plane_generation: 0, player_generation: 5, ..Default::default() };
    let cue = RescueOpening {
        hull: [11, 12, 13].map(|clip| OpeningMotion { actor: 1, clip, locator: 8 }),
        flyby: OpeningMotion { actor: 2, clip: 21, locator: 8 },
        flyby_delay: 6.7,
    };
    let mut runtime = Uc1RescueIgc::new(cue.clone(), 0., &trace);
    runtime.poll(&mut trace, &mut Vec::new());
    trace.now = 6.69;
    trace.finished = 2; // different clip, cannot release hull receipt 1
    runtime.poll(&mut trace, &mut Vec::new());
    assert_eq!(trace.seen, [11]);
    trace.now = 6.71;
    runtime.poll(&mut trace, &mut Vec::new());
    assert_eq!(trace.seen, [11, 21]);
    trace.finished = 1;
    runtime.poll(&mut trace, &mut Vec::new());
    assert_eq!(trace.seen, [11, 21, 12]);
    trace.hull_generation += 1;
    trace.finished = 2;
    runtime.poll(&mut trace, &mut Vec::new());
    assert_eq!(trace.seen, [11, 21, 12], "a replacement cannot inherit exit");
    let look = crate::uc1_encounter::RescuePlaneLook {
        target: 2, process_context_flag: true, dof_arguments: [0; 9],
    };
    runtime.plane_dialogue = Some(crate::uc1_encounter::RescuePlaneDialogue {
        prelude: [12., 1.], pause: 2., voices: [(1, 31), (2, 32), (1, 33)], look,
    });
    trace.now = 18.70;
    runtime.poll(&mut trace, &mut Vec::new());
    assert!(runtime.plane_look_offer.is_none(), "do not offer before the authored wait");
    trace.now = 18.72;
    runtime.poll(&mut trace, &mut Vec::new());
    assert_eq!(runtime.plane_look_offer, Some(look));
    let armed = runtime.dof.context("original SetDof independently written")?;
    assert_eq!(armed.words, [0; 9]);
    assert!((armed.weight - 0.9).abs() < 1e-5);
    trace.plane_generation += 1;
    trace.now = 18.73;
    runtime.poll(&mut trace, &mut Vec::new());
    assert!(runtime.plane_look_offer.is_none(), "same SID at a new birth cannot inherit the offer");
    assert!((runtime.dof.context("director does not lose DOF with its aircraft")?.weight - 0.995).abs() < 1e-5);
    assert_eq!(runtime.plane_voice_clock, Some((18.72, 1)), "the authored dialogue wait belongs to the IGC, not the aircraft");
    trace.now = 19.73;
    runtime.poll(&mut trace, &mut Vec::new());
    assert!(runtime.plane_voice_clock.is_none());
    assert!(runtime.plane_look_offer.is_none(), "the original receiver cannot silently bind again");
    let script = crate::uc1_encounter::RescueTimerTail {
        waits: [8., 1., 1.2, 0.6], lambdas: [17, 18, 19, 21, 23, 25, 26, 27], deactivate: 28,
    };
    let mut tail = RescueTailClock { script, next: 0, started: 26.5, player_generation: None, observed_lock: false, release: None };
    let mut rows = Vec::new();
    trace.now = 34.499;
    assert!(!tail.poll(&trace, true, &mut rows));
    assert!(rows.is_empty());
    trace.now = 34.51;
    assert!(tail.poll(&trace, true, &mut rows));
    assert!(rows.is_empty(), "no player lock without all live receivers");

    trace.tail_ready = true;
    let mut tail = RescueTailClock { script, next: 0, started: 26.5, player_generation: None, observed_lock: false, release: None };
    assert!(!tail.poll(&trace, true, &mut rows));
    assert_eq!(rows, [17, 18, 19]);
    trace.now = 35.52;
    assert!(!tail.poll(&trace, false, &mut rows));
    assert_eq!(rows, [17, 18, 19], "a retired hull cannot jump");
    trace.now = 36.73;
    assert!(!tail.poll(&trace, false, &mut rows));
    assert_eq!(rows, [17, 18, 19, 23]);
    trace.player_generation += 1;
    trace.now = 37.34;
    assert!(tail.poll(&trace, false, &mut rows));
    assert_eq!(rows, [17, 18, 19, 23, 25, 26],
        "always release the two named cameras, never unlock a replacement player");
    assert!(tail.release.is_none());

    let mut terminal = Uc1RescueIgc::new(cue, 0., &trace);
    terminal.hull_next = 3;
    terminal.flyby_dispatched = true;
    let owner = trace.player_generation;
    terminal.tail_clock = Some(RescueTailClock { script, next: 0, started: 26.5,
        player_generation: None, observed_lock: false, release: None });
    rows.clear();
    trace.now = 34.51;
    assert_eq!(terminal.poll(&mut trace, &mut rows), None);
    trace.locked = true;
    for now in [35.52, 36.73, 37.34] {
        trace.now = now;
        assert_eq!(terminal.poll(&mut trace, &mut rows), None,
            "emitting release operations is not their receipt");
    }
    assert_eq!(rows, script.lambdas);
    let receipt = terminal.release.context("owned pending terminal")?;
    assert_eq!(receipt, (owner, 28));
    assert_eq!(terminal.poll(&mut trace, &mut rows), None, "no observed release");
    assert_eq!(terminal.release, Some(receipt), "pending commands may be asynchronous");
    trace.player_generation += 1;
    trace.released = true;
    assert_eq!(terminal.poll(&mut trace, &mut rows), None, "stale player cannot retire a cue");
    assert!(terminal.release.is_none());
    terminal.release = Some(receipt);
    trace.player_generation = owner;
    assert_eq!(terminal.poll(&mut trace, &mut rows), Some(28));
    assert_eq!(terminal.poll(&mut trace, &mut rows), None, "terminal is consumed once");
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "uses the original UC1 sinking audio and dialogue cues"]
fn uc1_stock_sinking_effects_waits_for_its_own_signal_and_voice_receipt() -> Result<()> {
    use crate::uc1_encounter::{IgcCatalog, IgcRowKind};
    #[derive(Default)]
    struct Trace {
        time: f64,
        generation: u64,
        verses: Vec<(u32, u32)>,
        voice: Option<crate::vox::SpeechDelivery>,
    }
    impl World for Trace {
        fn now(&self) -> f64 { self.time }
        fn print(&mut self, _: &str) {}
        fn level_spawned(&self, _: u32) -> bool { true }
        fn level_spawn_player_ready(&self) -> bool { true }
        fn binding_generation(&self, _: u32) -> u64 { self.generation }
        fn object_spawned(&self, id: u32) -> bool { [sid("elena"), sid("player")].contains(&id) }
        fn spawn(&mut self, _: u32) -> bool { false }
        fn kill(&mut self, _: u32) -> bool { false }
        fn locator(&self, _: u32) -> Option<([f32; 3], [f32; 4])> { None }
        fn property(&self, _: u32, _: u32) -> Option<Property> { None }
        fn fade(&mut self, _: [f32; 3], _: f32, _: f32) {}
        fn camera(&mut self, _: u32, _: f32) {}
        fn player_controls(&mut self, _: bool) {}
        fn sticks(&self, _: u32) -> [f32; 4] { [0.; 4] }
        fn start_uc1_igc_speech(&mut self, actor: u32, line: u32) -> Option<crate::vox::SpeechReceipt> {
            let (receipt, delivery) = crate::vox::SpeechReceipt::pair();
            assert!(self.voice.replace(delivery).is_none());
            self.verses.push((actor, line));
            Some(receipt)
        }
    }
    let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
    let mut dc = Dc::default();
    let bytes = std::fs::read(std::path::PathBuf::from(root).join("dc1/igc-dive-boat.bin"))?;
    let module = dc.load(sid("igc-dive-boat"), &bytes)?.clone();
    let catalog = IgcCatalog::read(&module, &dc)?;
    let cue = catalog.get(sid("dive-boat-boat-sinking")).context("stock sinking cue")?;
    let script = cue.verified_sinking_effects(&dc, &catalog)?.context("stock sinking audio lanes")?;
    assert!(matches!(cue.rows[0].kind, IgcRowKind::Script(lambda) if lambda == script.walk));
    assert!(matches!(cue.rows[6].kind, IgcRowKind::Script(lambda) if lambda == script.shake));
    assert!(matches!(cue.rows[7].kind, IgcRowKind::Script(lambda) if lambda == script.sound));
    let mut copy = cue.clone();
    copy.rows.swap(9, 11);
    assert!(copy.verified_sinking_effects(&dc, &catalog)?.is_none(),
        "the matching string alone cannot authorize a different signal source");
    let make = || Uc1SinkingEffects { script, edge: 0, at: 0., player_generation: 7,
        dialogue: None, repeat_reaction_at: None, tail_at: None };
    let mut active = make();
    let mut w = Trace { generation: 7, ..Default::default() };
    let mut rows = Vec::new();
    w.time = 0.499;
    active.poll(&mut w, &mut rows);
    assert!(rows.is_empty() && w.verses.is_empty());
    // Late delivery must not eat the next wait.
    w.time = 0.7;
    active.poll(&mut w, &mut rows);
    assert_eq!(rows, [script.shake, script.sound]);
    w.time = 1.199;
    active.poll(&mut w, &mut rows);
    assert!(w.verses.is_empty());
    w.time = 1.21;
    active.poll(&mut w, &mut rows);
    assert_eq!(w.verses, [(sid("elena"), sid("vox-PAN14_ELN_01"))]);
    assert_eq!(rows, [script.shake, script.sound, script.reactions[0]]);
    w.time = 2.209;
    active.poll(&mut w, &mut rows);
    assert_eq!(rows, [script.shake, script.sound, script.reactions[0]]);
    w.time = 2.22;
    active.poll(&mut w, &mut rows);
    assert_eq!(rows, [script.shake, script.sound, script.reactions[0], script.reactions[1]]);
    w.time = 5.209;
    assert_eq!(active.poll(&mut w, &mut rows), SinkingTrackStatus::Active,
        "last local wait is not complete, even after the player/camera tracks finish");
    w.time = 5.21001;
    assert_eq!(active.poll(&mut w, &mut rows), SinkingTrackStatus::Retired,
        "held child voice does not contribute to the parent active count");
    assert_eq!(w.verses.len(), 1);
    drop(w.voice.take());
    active.dialogue.as_mut().context("independent child")?.poll(&mut w);
    assert_eq!(w.verses, [(sid("elena"), sid("vox-PAN14_ELN_01")), (sid("player"), sid("vox-PAN14_DRK_01"))]);
    let dispatched = [script.shake, script.sound, script.reactions[0], script.reactions[1]];
    assert_eq!(rows, dispatched);
    w.generation = 8;
    let mut stale = make();
    assert_eq!(stale.poll(&mut w, &mut rows), SinkingTrackStatus::Stale);
    assert_eq!(rows, dispatched);
    assert!(stale.dialogue.is_none() && stale.repeat_reaction_at.is_none());
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "uses the original UC1 C1 boat cue and directed controller receipts"]
fn uc1_stock_boarding_boat_requires_both_animation_receipts() -> Result<()> {
    use crate::uc1_encounter::{IgcCatalog, IgcRowKind};
    struct Sink {
        time: f64,
        live: bool,
        serial: u64,
        done: u64,
        clips: Vec<u32>,
        verses: Vec<(u32, u32)>,
        voice: Option<crate::vox::SpeechDelivery>,
    }
    impl World for Sink {
        fn now(&self) -> f64 { self.time }
        fn print(&mut self, _: &str) {}
        fn level_spawned(&self, _: u32) -> bool { true }
        fn object_spawned(&self, id: u32) -> bool {
            self.live && [sid("pirate-boat-c-1"), sid("elena"), sid("player")].contains(&id)
        }
        fn start_uc1_igc_speech(&mut self, speaker: u32, id: u32) -> Option<crate::vox::SpeechReceipt> {
            let (receipt, delivery) = crate::vox::SpeechReceipt::pair();
            assert!(self.voice.replace(delivery).is_none());
            self.verses.push((speaker, id));
            Some(receipt)
        }
        fn spawn(&mut self, _: u32) -> bool { false }
        fn kill(&mut self, _: u32) -> bool { false }
        fn locator(&self, id: u32) -> Option<([f32; 3], [f32; 4])> {
            (id == sid("position-dive-boat-1")).then_some(([1., 2., 3.], [0., 0., 0., 1.]))
        }
        fn property(&self, _: u32, _: u32) -> Option<Property> { None }
        fn fade(&mut self, _: [f32; 3], _: f32, _: f32) {}
        fn camera(&mut self, _: u32, _: f32) {}
        fn player_controls(&mut self, _: bool) {}
        fn sticks(&self, _: u32) -> [f32; 4] { [0.; 4] }
        fn animate(&mut self, actor: u32, clip: u32, options: &crate::ss::Animate) -> bool {
            assert!(self.object_spawned(actor));
            assert_eq!(options.locator, self.locator(sid("position-dive-boat-1")));
            self.clips.push(clip);
            self.serial += 1;
            true
        }
        fn animation_wait_receipt(&self, actor: u32) -> (u32, u64) { (actor, self.serial) }
        fn uc1_igc_clip_finished(&self, actor: u32, serial: u64) -> bool {
            self.object_spawned(actor) && self.serial == serial && self.done == serial
        }
    }
    let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
    let bytes = std::fs::read(std::path::PathBuf::from(root).join("dc1/igc-dive-boat.bin"))?;
    let mut dc = Dc::default();
    let module = dc.load(sid("igc-dive-boat"), &bytes)?.clone();
    let catalog = IgcCatalog::read(&module, &dc)?;
    let cue = catalog.get(sid("dive-boat-attack-c-1")).context("retail C1 cue")?;
    let lambda = |i: usize| match cue.rows[i].kind {
        IgcRowKind::Script(program) => program,
        _ => panic!("unexpected label for C1 row {i}"),
    };
    let mut active = Uc1BoatIgc::start(cue, &dc, Some(&catalog), 0.)?.context("C1 original two-receipt and timer tracks")?;
    let mut w = Sink { time: 0., live: true, serial: 10, done: 0, clips: Vec::new(),
        verses: Vec::new(), voice: None };
    let mut rows = Vec::new();
    active.poll(&mut w, &mut rows);
    assert_eq!(w.clips, [sid("pirate-boat-c-enter")]);
    assert!(rows.is_empty());
    w.time = 11.999;
    active.poll(&mut w, &mut rows);
    assert!(rows.is_empty());
    w.time = 12.;
    active.poll(&mut w, &mut rows);
    assert_eq!(rows, [lambda(4)]);
    assert_eq!(w.clips.len(), 1);
    w.done = 11;
    active.poll(&mut w, &mut rows);
    assert_eq!(w.clips, [sid("pirate-boat-c-enter"), sid("pirate-boat-c-exit")]);
    assert_eq!(rows, [lambda(4)]);
    w.live = false;
    w.done = 12;
    active.poll(&mut w, &mut rows);
    assert_eq!(rows, [lambda(4)], "absent owner cannot send finish");
    w.live = true;
    active.poll(&mut w, &mut rows);
    active.poll(&mut w, &mut rows);
    assert_eq!(rows, [lambda(4), lambda(2)]);
    assert_eq!(w.clips.len(), 2);
    w.time = 19.999;
    active.poll(&mut w, &mut rows);
    assert!(w.verses.is_empty());
    w.time = 20.;
    active.poll(&mut w, &mut rows);
    assert_eq!(w.verses, [(sid("elena"), sid("vox-PAN01_ELN_08"))]);
    w.time = 999.; // elapsed encounter time cannot substitute for the line receipt
    active.poll(&mut w, &mut rows);
    assert_eq!(w.verses.len(), 1);
    drop(w.voice.take());
    active.poll(&mut w, &mut rows);
    assert_eq!(w.verses[1], (sid("player"), sid("vox-PAN08_DRK_01")));
    drop(w.voice.take());
    active.poll(&mut w, &mut rows);
    assert!(active.dialogue.is_none());
    assert_eq!(w.verses.len(), 2);
    assert_eq!(rows, [lambda(4), lambda(2)]);
    Ok(())
}

impl Uc1Lane {
    fn new(id: u32) -> Self {
        Self { id, cursor: Default::default(), stop: None, openings: Vec::new(),
            rescue: None, sinking_effects: None, sinking_retired: None, rescue_retired: None, independent_voice_children: Vec::new() }
    }

    fn tick(&mut self, world: &mut dyn World, catalog: &crate::uc1_encounter::EncounterCatalog,
        igc: Option<&crate::uc1_encounter::IgcCatalog>, dc: &Dc, messages: &mut crate::hud::Uc1Messages,
    ) -> Result<Vec<u32>> {
        use crate::uc1_encounter::{Dispatch, Stop};
        let Some(definition) = catalog.get(self.id) else { return Ok(Vec::new()) };
        let mut failure = None;
        let mut synchronous = Vec::new();
        let stop = self.cursor.tick(definition, world, igc, |dispatch, world| match dispatch {
            Dispatch::Play(cue) if !self.openings.iter().any(|opening| opening.id == cue.id) => {
                match Uc1BoatIgc::start(cue, dc, igc, world.now()) {
                    Ok(Some(opening)) => { self.openings.push(opening); true }
                    Ok(None) => {
                        let extra = (|| -> Result<bool> {
                            if let Some(prefix) = cue.verified_rescue_opening(dc)? {
                                let now = world.now();
                                if self.rescue.is_some() || !now.is_finite()
                                    || !world.object_spawned(prefix.hull[0].actor)
                                    || !world.object_spawned(prefix.flyby.actor)
                                    || world.spawner_locator(prefix.hull[0].locator).is_none()
                                {
                                    return Ok(false);
                                }
                                let mut rescue = Uc1RescueIgc::new(prefix, now, world);
                                rescue.first_command = cue.verified_rescue_go_attack(dc)?
                                    .map(|command| crate::uc1_encounter::ArmedIgcTimer::new(now, command));
                                if let Some(igc) = igc {
                                    rescue.stinger = cue.verified_rescue_stinger(dc, igc)?;
                                    if rescue.stinger.is_some() {
                                        rescue.timer_tail = cue.verified_rescue_timer_tail(dc)?;
                                    }
                                    rescue.plane_dialogue = cue.verified_rescue_plane_dialogue(dc, igc)?;
                                    rescue.props = cue.verified_rescue_props(dc)?
                                        .map(|props| RescuePropClock::new(now, props, world));
                                    rescue.dialogues = cue.verified_rescue_dialogues(dc, igc)?.into_iter()
                                        .map(|row| Uc1BoardingDialogue::pair(now, row)).collect();
                                }
                                self.rescue_retired = None;
                                self.rescue = Some(rescue);
                                return Ok(true);
                            }
                            if let Some(igc) = igc
                                && let Some(script) = cue.verified_sinking_effects(dc, igc)?
                            {
                                if self.sinking_effects.is_some() || !world.level_spawn_player_ready()
                                    || !world.now().is_finite() { return Ok(false); }
                                world.print("original sinking cue: controller rumble and compound sound DSP are not mounted");
                                synchronous.push(script.walk);
                                self.sinking_retired = None;
                                self.sinking_effects = Some(Uc1SinkingEffects { script, edge: 0, at: world.now(),
                                    player_generation: world.binding_generation(sid("player")), dialogue: None,
                                    repeat_reaction_at: None, tail_at: None });
                                return Ok(true);
                            }
                            if world.uc1_npc_control_ready(sid("elena")) {
                                if let Some(rows) = cue.verified_elena_controls(dc)? {
                                    synchronous.extend(rows);
                                    return Ok(true);
                                }
                                if let Some(rows) = cue.verified_elena_restore(dc)?
                                    && world.spawner_locator(sid("position-rear-1")).is_some()
                                {
                                    synchronous.extend(rows);
                                    return Ok(true);
                                }
                            }
                            if let Some((speaker, line)) = cue.verified_drake_sully_question(dc)? {
                                if !world.level_spawn_player_ready() || !world.object_spawned(speaker) {
                                    return Ok(false);
                                }
                                // One original voice row. The encounter does not
                                // wait on this cue; the audio retains its own lease.
                                world.start_uc1_igc_speech(speaker, line);
                                return Ok(true);
                            }
                            Ok(false)
                        })();
                        match extra {
                            Ok(admitted) => admitted,
                            Err(err) => { failure = Some(err); false }
                        }
                    }
                    Err(err) => { failure = Some(err); false }
                }
            }
            Dispatch::Play(_) => false,
            Dispatch::RescueRetired(cue) => self.rescue_retired == Some(cue.id) && self.rescue.is_none(),
            Dispatch::SinkingRetired(cue) => self.sinking_effects.is_none() && world.level_spawn_player_ready()
                && self.sinking_retired == Some((cue.id, world.binding_generation(sid("player")))),
            Dispatch::Message(id) => messages.submit(id, world.now(), false),
        });
        if let Some(err) = failure { return Err(err); }
        if self.stop != Some(stop) {
            if let Stop::Blocked { index, reason } = stop {
                let command = &definition.commands[index];
                world.print(&format!(
                    "UC1 encounter {} blocked at row {index} ({}): {reason}",
                    definition.name.text, command.action.text
                ));
            }
            self.stop = Some(stop);
        }
        for opening in &mut self.openings {
            opening.poll(world, &mut synchronous);
        }
        if let Some(rescue) = &mut self.rescue
            && let Some(terminal) = rescue.poll(world, &mut synchronous)
            && let Some(cue) = igc.and_then(|catalog| catalog.get(sid("dive-boat-sullivan-rescue")))
            && cue.verified_rescue_timer_tail(dc)?.is_some_and(|tail| tail.deactivate == terminal)
        {
            self.independent_voice_children.append(&mut rescue.dialogues);
            self.rescue = None;
            self.rescue_retired = Some(cue.id);
            world.print("original rescue timer row 28 deactivated its own cue");
        }
        if let Some(sink) = &mut self.sinking_effects {
            match sink.poll(world, &mut synchronous) {
                SinkingTrackStatus::Active => {}
                SinkingTrackStatus::Stale => { self.sinking_effects = None; }
                SinkingTrackStatus::Retired => {
                    if let Some(child) = sink.dialogue.take() {
                        self.independent_voice_children.push(child);
                    }
                    self.sinking_retired = Some((sid("dive-boat-boat-sinking"), sink.player_generation));
                    self.sinking_effects = None;
                    world.print("original sinking cue: all three local tracks retired");
                }
            }
        }
        self.independent_voice_children.retain_mut(|child| !child.poll(world));
        Ok(synchronous)
    }
}

pub const PROP_STATE_SCRIPT: u32 = sid("state-script");

/// UC3 `startup` record flag (`sid("debug")`) of debug-build modules.
const STARTUP_DEBUG: u32 = 0xa4dd_ded4;

impl Game {
    /// Direct A1 Continue has no script/manager producer for IGC, turret,
    /// or manual NPC birth. Independently checked contact regions may still
    /// disqualify a live route after this task enters.
    pub(crate) fn uc1_direct_pickup_task_quiet(&self)->bool {
        (|| {
            if !self.rt.dc.uc1 || self.uc1_encounter_runtime.is_some()
                || self.uc1_amazon_intro.is_some() || self.uc1_amazon_child.is_some()
                || self.uc1_timer.is_some() || self.uc1_ai.is_some()
            { return None;}
            let at=self.rt.inner.task?;
            let owner=self.rt.inner.tasks.nodes.get(at.0)?;
            let row=owner.subnodes.get(at.1)?;
            if owner.id!=sid("jungle-a-1") || row.id!=sid("post-traversal")
                || row.state_script.is_some() || !row.continue_allies.is_empty()
                || row.continue_player.as_deref()!=Some("continue-player-ja1-post-traversal-1")
                || !matches!(row.manager,crate::task::Manager::Other(t) if t==sid("TaskManager"))
                || !self.rt.active_side_arms(at).is_empty()
            {return None;}
            // Read the original UC1 row, not its normalized UC2-layout
            // shadow: stock "none" is the exact base manager, not a
            // missing record or a class with the literal name "none".
            let mem=&self.rt.dc.mem;
            let manager=mem.u32(row.native+0x40).ok()?;
            for (i,expected) in [sid("none"),sid("TaskManager"),1,0,0].into_iter().enumerate(){
                if mem.u32(manager+4*i as u32).ok()?!=expected {return None;}
            }
            for callback in [row.on_start?,row.on_end?] {
                let (_,code)=crate::script::lambda_code(&self.rt.dc,callback).ok()?;
                if code!=[0x1600_4000,0x0c01_ffff,0x0001_0100]{return None;}
            }
            Some(())
        })().is_some()
    }
    /// Exact original ambient A0 direct-Continue manager only. The
    /// separate pre-start timer is required to have really completed;
    /// its world-1 camera load is a streaming producer, not an IGC.
    pub(crate) fn uc1_direct_a0_world_task_quiet(&self)->bool {
        (|| {
            if !self.rt.dc.uc1 || self.uc1_encounter_runtime.is_some()
                || self.uc1_amazon_intro.is_some() || self.uc1_amazon_child.is_some()
                || self.uc1_timer.is_some() || self.uc1_jungle_intro_timer.is_some()
                || self.uc1_ai.is_some() || self.uc1_intro_voice.is_some()
            {return None;}
            let at=self.rt.inner.task?;
            let owner=self.rt.inner.tasks.nodes.get(at.0)?;
            let row=owner.subnodes.get(at.1)?;
            if owner.id!=sid("jungle-a-0") || row.id!=sid("introduction")
                || row.state_script.is_some() || !row.continue_allies.is_empty()
                || row.continue_player.as_deref()!=Some("continue-player-statue-1")
                || !matches!(row.manager,crate::task::Manager::Other(t) if t==sid("TaskManager"))
                || !self.rt.active_side_arms(at).is_empty()
                || !self.rt.inner.tasks.uc1_named_task_complete(&self.rt.dc,"jungle-a-0-pre-start").ok()?
            {return None;}
            let mem=&self.rt.dc.mem;
            let manager=mem.u32(row.native+0x40).ok()?;
            for (i,expected) in [sid("none"),sid("TaskManager"),1,0,0].into_iter().enumerate(){
                if mem.u32(manager+4*i as u32).ok()?!=expected {return None;}
            }
            for callback in [row.on_start?,row.on_end?] {
                let (_,code)=crate::script::lambda_code(&self.rt.dc,callback).ok()?;
                if code!=[0x1600_4000,0x0c01_ffff,0x0001_0100]{return None;}
            }
            Some(())
        })().is_some()
    }

    pub fn boot(source: &dyn ModuleSource, world: &mut dyn World) -> Result<Self> {
        let names: Arc<HashMap<u32, String>> = Arc::new(
            source.names().into_iter().map(|n| (sid(&n), n)).collect(),
        );
        let modules = if names.contains_key(&sid("modules")) {
            ModuleIndex::read(&source.read("modules")?)?
        } else { ModuleIndex::default() };
        let mut game = Self { rt: Runtime::new(Dc::default()), names, loaded: Vec::new(), modules, uc1_encounters: None, uc1_encounter_runtime: None, uc1_igc: None, uc1_timer: None, uc1_jungle_intro_timer: None, uc1_intro_voice: None, uc1_amazon_intro:None, uc1_amazon_child:None, uc1_ai: None, uc1_state_objects: HashMap::new(), uc1_archetypes: HashMap::new() };
        game.rt.inner.uc1_module_catalog = Arc::clone(&game.names);
        game.load(source, world, "startup")?;
        // The DC family is determined only while loading startup.
        if game.rt.dc.uc1 {
            game.rt.inner.difficulty = crate::ss::DEFAULT_UC1_DIFFICULTY;
        }
        if let Some(&top) = game.rt.dc.symbols.get(&sid("top-level")) {
            ensure!(game.rt.dc.mem.type_of(top)? == TYPE_SCRIPT_LAMBDA, "startup top-level type");
            game.rt.run_lambda(world, top, &[])?;
        } else {
            // UC3: `startup` is one list of 24-byte module records `{name,
            // 0, debug, ...}`; the build loads them in order and skips the
            // debug and test modules (`ss-test`, `test-tasks`, ...).
            let module = game.rt.dc.module(sid("startup")).context("startup module")?.clone();
            let &(_, list) = module.entries.first().context("startup has no module list")?;
            let (count, records) = (game.rt.dc.mem.u32(list)?, game.rt.dc.mem.u32(list + 4)?);
            ensure!(count < 4096, "startup module count");
            let mut names = Vec::new();
            for i in 0..count {
                let at = records + 24 * i;
                if game.rt.dc.mem.u32(at + 8)? == STARTUP_DEBUG {
                    continue;
                }
                let id = game.rt.dc.mem.u32(at)?;
                match game.names.get(&id) {
                    Some(n) => names.push(n.clone()),
                    None => game.rt.inner.errors.push(format!("startup module {id:#010x} is not installed")),
                }
            }
            for name in names {
                game.load(source, world, &name)?;
            }
        }
        game.load_requested(source, world)?;
        game.rt.inner.tasks = Graph::read(&mut game.rt.dc)?;
        let encounter_module = crate::uc1_encounter::MODULE;
        if game.rt.dc.uc1 && game.names.contains_key(&sid(encounter_module)) {
            match source.read(encounter_module).and_then(|bytes| crate::uc1_encounter::EncounterCatalog::read(&bytes)) {
                Ok(catalog) => game.uc1_encounters = Some(catalog),
                Err(error) => game.rt.inner.errors.push(format!("UC1 encounter data: {error:#}")),
            }
        }
        let state_object_module = crate::uc1_state_object::MODULE;
        if game.rt.dc.uc1 && game.names.contains_key(&sid(state_object_module)) {
            game.load(source, world, state_object_module)?;
            game.load_requested(source, world)?;
        }
        if game.rt.dc.uc1 {
            game.rt.inner.uc1_messages.restore_native_use_limits();
        }
        if game.rt.dc.uc3 {
            // UC3 subnodes carry no status record; their +0x1c slot is zero
            // on disc. Give each one, in UC2's place, so task progression
            // (2 running, 3 complete) has somewhere to live.
            let subnodes: Vec<u32> = game.rt.inner.tasks.nodes.iter().flat_map(|n| n.subnodes.iter().map(|s| s.address)).collect();
            for address in subnodes {
                ensure!(game.rt.dc.mem.u32(address + 0x1c)? == 0, "UC3 task subnode +0x1c is in use");
                let record = game.rt.dc.mem.alloc(4)?;
                game.rt.dc.mem.write_u32(address + 0x1c, record)?;
            }
        }
        Ok(game)
    }

    /// Load modules requested by `add-load-module` since the last call.
    pub fn load_requested(&mut self, source: &dyn ModuleSource, world: &mut dyn World) -> Result<()> {
        while !self.rt.inner.module_requests.is_empty() {
            let requests = std::mem::take(&mut self.rt.inner.module_requests);
            for r in requests {
                match self.names.get(&r).cloned() {
                    Some(n) => self.load(source, world, &n)?,
                    None => self.rt.inner.errors.push(format!("module {r:#010x} is not installed")),
                }
            }
        }
        Ok(())
    }

    /// Load module `name` and run its `top-level` lambda when it defines a
    /// new one.
    pub fn load(&mut self, source: &dyn ModuleSource, world: &mut dyn World, name: &str) -> Result<()> {
        if self.loaded.iter().any(|n| n == name) {
            return Ok(());
        }
        // UC3 loads a module's (installed) requirements first: `tasks`
        // calls `task-play!` from `nd-script-funcs`. Compile-time define
        // modules have no binary and are skipped.
        let dependencies = self.modules.requires.remove(&sid(name)).unwrap_or_default();
        for dependency in dependencies {
            if let Some(n) = self.names.get(&dependency).cloned() {
                self.load(source, world, &n)?;
            }
        }
        // A back-edge may have loaded this module while resolving dependencies.
        if self.loaded.iter().any(|n| n == name) { return Ok(()); }
        let bytes = source.read(name)?;
        let module = self.rt.dc.load(sid(name), &bytes).with_context(|| format!("DC module {name}"))?.clone();
        if self.rt.dc.uc1 && name == crate::uc1_state_object::MODULE {
            match crate::uc1_state_object::read(&module, &self.rt.dc.mem) {
                Ok(objects) => self.uc1_state_objects = objects,
                Err(error) => self.rt.inner.errors.push(format!("UC1 StateObject data: {error:#}")),
            }
        }
        if self.rt.dc.uc1 && name == "ai" {
            match crate::uc1_npc::read(&module, &self.rt.dc.mem) {
                Ok(archetypes) => self.uc1_archetypes = archetypes,
                Err(error) => self.rt.inner.errors.push(format!("UC1 AI archetype data: {error:#}")),
            }
        }
        if self.rt.dc.uc1 && name == "message" {
            match crate::hud::uc1_message_defs(&module, &self.rt.dc.mem) {
                Ok(messages) => self.rt.inner.uc1_messages.defs = messages,
                Err(error) => self.rt.inner.errors.push(format!("UC1 message data: {error:#}")),
            }
        }
        if self.rt.dc.uc1 && name.starts_with("igc-") {
            match crate::uc1_encounter::IgcCatalog::read(&module, &self.rt.dc) {
                Ok(catalog) => self.uc1_igc.get_or_insert_with(Default::default).extend(catalog),
                Err(error) => self.rt.inner.errors.push(format!("UC1 {name} data: {error:#}")),
            }
        }
        self.loaded.push(name.to_owned());
        if name != "startup" {
            if let Some((_, top)) = module.entries.iter().find(|(n, _)| *n == sid("top-level")) {
                if self.rt.dc.mem.type_of(*top)? == TYPE_SCRIPT_LAMBDA {
                    self.rt.run_lambda(world, *top, &[])?;
                }
            }
        }
        Ok(())
    }

    /// Select a task subnode (by name) and return `(node, subnode)`.
    pub fn select(&mut self, subnode: &str) -> Result<(usize, usize)> {
        let at = self.rt.inner.tasks.find(sid(subnode)).with_context(|| format!("unknown task {subnode}"))?;
        self.rt.select_task(at)?;
        Ok(at)
    }

    /// Data addressed by the selected retail TaskManagerDiveBoat, not a
    /// guess based on the checkpoint name. This does not schedule commands.
    pub fn selected_uc1_encounter(&self) -> Option<&crate::uc1_encounter::Definition> {
        let (node, subnode) = self.rt.inner.task?;
        let task = self.rt.inner.tasks.nodes.get(node)?.subnodes.get(subnode)?;
        let crate::task::Manager::Uc1DiveBoatEncounter(id) = task.manager else {
            return None;
        };
        self.uc1_encounters.as_ref()?.get(id)
    }

    pub fn uc1_igc_definition(&self, id: u32) -> Option<&crate::uc1_encounter::IgcDefinition> {
        self.uc1_igc.as_ref()?.get(id)
    }

    /// Resolve from ai.bin's own export list, not the mutable global
    /// symbol table. Retail 0x52a2e8 checks the actual ScriptLambda tag
    /// before 0x52a370 installs it in the active manager.
    pub fn uc1_ai_callback(&self, id: u32) -> Option<u32> {
        if !self.rt.dc.uc1 { return None; }
        let module = self.rt.dc.module(sid("ai"))?;
        let address = module.entries.iter().find(|(name, _)| *name == id)?.1;
        (self.rt.dc.mem.type_of(address).ok()? == TYPE_SCRIPT_LAMBDA).then_some(address)
    }

    /// Retail UC1 title-independent HUD registration, not a display receipt.
    pub fn uc1_message(&self, id: u32) -> Option<&crate::hud::Uc1MessageDef> {
        self.rt.inner.uc1_messages.defs.get(&id)
    }

    /// Text IDs admitted by the plain UC1 timed-message lane this frame.
    /// Presence here does not assert original presentation or layout.
    pub fn uc1_eligible_timed_messages(&mut self, now: f64) -> Vec<(u32,u32)> {
        self.uc1_eligible_timed_messages_with_cover(now, false)
    }

    pub(crate) fn uc1_eligible_timed_messages_with_cover(&mut self, now: f64, player_in_cover: bool) -> Vec<(u32,u32)> {
        let active = self.rt.inner.uc1_messages.jungle_cover_pending()
            && crate::ss::uc1_natives::jungle_cover_task_active(&self.rt.dc, &self.rt.inner.tasks).unwrap_or(false);
        if self.rt.inner.uc1_messages.temple_climb_pending()
            && !crate::ss::uc1_natives::temple_climb_task_active(&self.rt.dc, &self.rt.inner.tasks).unwrap_or(false)
        {
            // F6958 drops a queued message when its original task
            // predicate becomes false before the next draw.
            self.rt.inner.uc1_messages.clear_temple_climb();
        }
        self.rt.inner.uc1_messages.eligible(now, active, player_in_cover, self.rt.inner.tutorial_hints)
    }

    pub fn uc1_archetype(&self, id: u32) -> Option<&crate::uc1_npc::Archetype> {
        self.uc1_archetypes.get(&id)
    }

    /// Resolve the exact UC1 script property, without mapping this
    /// original class to a shared UC2 SsProcess.
    pub fn uc1_state_object(&self, spawner: &SpawnerRecord) -> Option<&crate::uc1_state_object::Definition> {
        let value = &spawner.properties.iter().find(|(id, _)| *id == sid("script"))?.1;
        let Property::Str(name) = value else { return None; };
        self.uc1_state_objects.get(&sid(name))
    }

    /// From the original authored encounter rows only. UC1 explicit
    /// world objects can be prepared invisibly and born at their spawn
    /// row; this is not a general admission policy for all class records.
    pub(crate) fn uc1_direct_encounter_actor(&self, id: u32) -> bool {
        self.uc1_encounters.as_ref().is_some_and(|catalog| catalog.has_direct_actor(id))
    }

    /// Runtime state for the current task only; ending the lane is not
    /// evidence that the scene/task manager accepted completion.
    pub fn uc1_encounter_stop(&self) -> Option<crate::uc1_encounter::Stop> {
        let active = self.uc1_encounter_runtime.as_ref()?;
        (self.rt.task_incarnation() == Some(active.owner)).then_some(active.foreground.stop).flatten()
    }

    pub fn tick(&mut self, source: &dyn ModuleSource, world: &mut dyn World) -> Result<()> {
        self.rt.tick(world)?;
        self.load_requested(source, world)?;
        self.tick_uc1_encounter(world)?;
        self.tick_uc1_ai(world)?;
        self.tick_uc1_intro_voice(world)?;
        self.tick_uc1_amazon_intro(world)?;
        self.tick_uc1_jungle_intro_timer(world)?;
        self.tick_uc1_timer(world)
    }

    pub(crate) fn arm_uc1_amazon_intro(&mut self) -> Result<bool> {
        use crate::uc1_amazon_intro::{Active,Script,CHILD,INTRO};
        let Some((at, owner)) = self.rt.inner.task.zip(self.rt.task_incarnation()) else {return Ok(false)};
        let node=&self.rt.inner.tasks.nodes[at.0];
        let sub=&node.subnodes[at.1];
        if !self.rt.dc.uc1 || node.id!=sid("temple-0") || sub.id!=sid("amazon-entrance")
            || sub.manager!=crate::task::Manager::Uc1PlayIgc(INTRO){return Ok(false);}
        if self.uc1_amazon_intro.as_ref().is_some_and(|active|active.owner==owner){return Ok(true);}
        let (Some(intro),Some(child))=(self.uc1_igc_definition(INTRO),self.uc1_igc_definition(CHILD))
            else{return Ok(false);};
        let Some(script)=Script::read(&self.rt.dc,intro,child)? else{return Ok(false);};
        self.uc1_amazon_intro=Some(Active::new(owner,at,script));
        Ok(true)
    }

    pub(crate) fn uc1_amazon_intro_progress(&self) -> Option<([Option<usize>;3],Option<usize>)>{
        let active=self.uc1_amazon_intro.as_ref()?;
        Some((active.rows(),active.blocked))
    }

    fn tick_uc1_amazon_intro(&mut self,world:&mut dyn World)->Result<()>{
        use crate::{task::Activation,uc1_amazon_intro::Poll};
        if self.uc1_amazon_child.as_mut().is_some_and(|c|c.poll(world)){self.uc1_amazon_child=None;}
        let Some(active)=&mut self.uc1_amazon_intro else{return Ok(())};
        if self.rt.task_incarnation()!=Some(active.owner)
            || self.rt.inner.tasks.activation(&self.rt.dc,active.at)?!=Activation::Running{
            self.uc1_amazon_intro=None;return Ok(());
        }
        match active.tick(&mut self.rt,world)?{
            Poll::Running=>{}
            Poll::Stale=>self.uc1_amazon_intro=None,
            Poll::Retired(child)=>{
                let at=active.at;
                self.uc1_amazon_intro=None;
                if let Some(lines)=child{self.uc1_amazon_child=Some(Uc1BoardingDialogue::lines(world.now(),0.,lines));}
                // Retail manager update 0x528d08 queries the parent cue at
                // 0x4e6260 and uses virtual +0x48 once it is inactive.
                // Independent child VO does not hold the task open.
                self.rt.finish_task(world,at,true)?;
                if self.rt.inner.task_change.is_none()
                    && let Some(next)=self.rt.inner.tasks.next(at)
                    && self.rt.inner.tasks.activation(&self.rt.dc,next)?==Activation::Eligible{
                    self.rt.inner.task_change=Some(next);
                }
            }
        }
        Ok(())
    }

    /// Only the attested main speech row has a host transport here.
    /// In particular, do not fabricate an IGC completion while the
    /// original walk-mode track or its completion receiver is missing.
    pub(crate) fn arm_uc1_intro_voice(&mut self, world: &dyn World) -> Result<bool> {
        let Some((at, owner)) = self.rt.inner.task.zip(self.rt.task_incarnation()) else { return Ok(false) };
        if self.uc1_intro_voice.as_ref().is_some_and(|active| active.owner == owner) { return Ok(true); }
        self.uc1_intro_voice = None;
        let node = &self.rt.inner.tasks.nodes[at.0];
        let selected = &node.subnodes[at.1];
        if !self.rt.dc.uc1 || node.id != sid("jungle-a-0") || selected.id != sid("jungle-a-0-intro")
            || selected.manager != crate::task::Manager::Uc1PlayIgc(sid("jungle-a-0-intro"))
            || !world.now().is_finite() {
            return Ok(false);
        }
        let Some(cue) = self.uc1_igc_definition(sid("jungle-a-0-intro")) else { return Ok(false); };
        let Some(voice) = cue.verified_jungle_intro_voice(&self.rt.dc)? else { return Ok(false); };
        self.uc1_intro_voice = Some(ActiveUc1IntroVoice {
            owner, at, deadline: world.now() + f64::from(voice.delay), voice: Some(voice),
        });
        Ok(true)
    }

    fn tick_uc1_intro_voice(&mut self, world: &mut dyn World) -> Result<()> {
        let Some(active) = self.uc1_intro_voice.as_mut() else { return Ok(()) };
        if self.rt.task_incarnation() != Some(active.owner)
            || self.rt.inner.tasks.activation(&self.rt.dc, active.at)? != crate::task::Activation::Running {
            self.uc1_intro_voice = None;
            return Ok(());
        }
        if world.now().is_finite() && world.now() >= active.deadline && let Some(voice) = active.voice.take() {
            // Original `igc-say` resolves a live named object and the
            // original vox definition. No late replay if the receiver was gone.
            if world.level_spawn_player_ready() && world.object_spawned(voice.speaker) {
                let started = world.say(voice.speaker, voice.cue);
                world.print(&format!("UC1 jungle intro stock voice accepted={started}"));
            }
        }
        Ok(())
    }

    /// Called after the stock subnode entry lambda, including timer-only
    /// nodes with no scene to load. Restarting makes a new incarnation.
    pub(crate) fn arm_uc1_timer(&mut self, world: &dyn World) {
        let selected = self.rt.inner.task.zip(self.rt.task_incarnation());
        let Some((at, owner)) = selected else { self.uc1_timer = None; return; };
        if self.uc1_timer.as_ref().is_some_and(|timer| timer.owner == owner) { return; }
        let manager = &self.rt.inner.tasks.nodes[at.0].subnodes[at.1].manager;
        self.uc1_timer = match manager {
            crate::task::Manager::Uc1Timer(ticks) if world.now().is_finite() => Some(ActiveUc1Timer {
                owner, at, deadline: world.now() + f64::from(*ticks) / 300.0,
            }),
            _ => None,
        };
    }

    /// After the subnode entry lambda, admit only the exact retail AI
    /// callback whose unused process argument has been audited.
    pub(crate) fn arm_uc1_ai(&mut self, world: &mut dyn World) -> Result<bool> {
        let Some((foreground, owner)) = self.rt.inner.task.zip(self.rt.task_incarnation()) else { return Ok(false) };
        if self.uc1_ai.as_ref().is_some_and(|active| active.owner == owner) {
            return Ok(true);
        }
        self.uc1_ai = None;
        let graph = &self.rt.inner.tasks;
        let direct = matches!(graph.nodes[foreground.0].subnodes[foreground.1].manager,
            crate::task::Manager::Uc1Ai(UC1_JUNGLE_AI));
        let at = if direct { foreground } else {
            let Some(side) = graph.uc1_jungle_first_ai_side(foreground)
                .filter(|_| world.level_spawned(sid("jungle-a-1"))) else { return Ok(false) };
            side
        };
        let Some(callback) = self.uc1_ai_callback(UC1_JUNGLE_AI) else { return Ok(false) };
        if !uc1_jungle_ai_matches(&self.rt.dc, callback)? { return Ok(false); }
        if direct {
            if !matches!(graph.activation(&self.rt.dc, at)?, crate::task::Activation::Running) {
                return Ok(false);
            }
        } else {
            if !graph.start_uc1_side(&mut self.rt.dc, at)? { return Ok(false); }
            let sub = &graph.nodes[at.0].subnodes[at.1];
            if let Some(start) = sub.on_start {
                self.rt.run_lambda(world, start, &[sub.native])?;
            }
        }
        // EBOOT 0x52a370 caches the lambda in the native process; 0x54848
        // supplies [begin=1, native process]. The second argument here is
        // intentionally unavailable and isn't read by the audited lambda.
        self.rt.run_lambda(world, callback, &[1, 0])?;
        self.uc1_ai = Some(ActiveUc1Ai { owner, at, callback, blocked: false });
        Ok(true)
    }

    fn tick_uc1_ai(&mut self, world: &mut dyn World) -> Result<()> {
        let Some(active) = self.uc1_ai.as_mut() else { return Ok(()) };
        if self.rt.task_incarnation() != Some(active.owner)
            || !matches!(self.rt.inner.tasks.activation(&self.rt.dc, active.at)?, crate::task::Activation::Running)
        {
            self.uc1_ai = None;
            return Ok(());
        }
        if active.blocked { return Ok(()); }
        // The original callback consumes the one-shot before it asks
        // all three factories. Defer it until the actual stage can admit
        // each of those actor types, not merely locate their names.
        if self.rt.uc1_ai_atom(UC1_JUNGLE_WAVE) && self.rt.uc1_ai_atom(UC1_JUNGLE_WAVE_ARMED)
            && !world.uc1_jungle_wave_ready()
        {
            return Ok(());
        }
        // 0x528fc8 invokes the same lambda with begin=0. 0x2061c32f is
        // the +0x48 completion dispatch; 0xa06d20cb uses normal update.
        let at = active.at;
        let result = self.rt.run_lambda(world, active.callback, &[0, 0])?;
        match result {
            UC1_AI_CONTINUE => (),
            UC1_AI_COMPLETE => {
                self.uc1_ai = None;
                self.rt.finish_task(world, at, true)?;
                if self.rt.inner.task == Some(at) && self.rt.inner.task_change.is_none()
                    && let Some(next) = self.rt.inner.tasks.next(at)
                    && matches!(self.rt.inner.tasks.activation(&self.rt.dc, next)?, crate::task::Activation::Eligible)
                {
                    self.rt.inner.task_change = Some(next);
                }
            }
            other => {
                active.blocked = true;
                world.print(&format!("UC1 Jungle A-1 AI unsupported manager status {other:#010x}"));
            }
        }
        Ok(())
    }

    pub(crate) fn arm_uc1_jungle_intro_timer(&mut self,world:&mut dyn World) -> Result<()> {
        let Some((front,owner))=self.rt.inner.task.zip(self.rt.task_incarnation()).filter(|_|self.rt.dc.uc1)
        else{self.uc1_jungle_intro_timer=None;return Ok(());};
        let Some(at)=self.rt.inner.tasks.uc1_jungle_intro_timer_side(front)
            .filter(|_|world.level_spawned(sid("jungle-a-0")) && world.now().is_finite())
        else{self.uc1_jungle_intro_timer=None;return Ok(());};
        if self.uc1_jungle_intro_timer.as_ref().is_some_and(|s|s.owner==owner) {return Ok(());}
        if !self.rt.inner.tasks.start_uc1_side(&mut self.rt.dc,at)? {
            self.uc1_jungle_intro_timer=None;
            return Ok(());
        }
        let task=&self.rt.inner.tasks.nodes[at.0].subnodes[at.1];
        if let Some(start)=task.on_start {self.rt.run_lambda(world,start,&[task.native])?;}
        self.uc1_jungle_intro_timer=Some(ActiveUc1Timer {owner,at,deadline:world.now()+30./300.});
        Ok(())
    }

    fn tick_uc1_jungle_intro_timer(&mut self,world:&mut dyn World) -> Result<()> {
        let Some(side)=self.uc1_jungle_intro_timer.as_ref() else{return Ok(());};
        if self.rt.task_incarnation()!=Some(side.owner) {
            self.uc1_jungle_intro_timer=None;
            return Ok(());
        }
        if !world.now().is_finite() || world.now()<side.deadline {return Ok(());}
        let at=side.at;
        self.uc1_jungle_intro_timer=None;
        if self.rt.inner.tasks.activation(&self.rt.dc,at)?==crate::task::Activation::Running {
            // Original 528C60/528CF8 finishes this side only. It cannot
            // replace an active primary or inject the Jungle handoff.
            self.rt.finish_task(world,at,true)?;
        }
        Ok(())
    }

    fn tick_uc1_timer(&mut self, world: &mut dyn World) -> Result<()> {
        let Some(timer) = self.uc1_timer.as_ref() else { return Ok(()) };
        if self.rt.task_incarnation() != Some(timer.owner) {
            self.uc1_timer = None;
            return Ok(());
        }
        if !world.now().is_finite() || world.now() < timer.deadline { return Ok(()); }
        let at = timer.at;
        self.uc1_timer = None;
        if !matches!(self.rt.inner.tasks.activation(&self.rt.dc, at)?, crate::task::Activation::Running) {
            return Ok(());
        }
        // Retail update 0x528c60 completes at equality, then follows the
        // normal task completion callback path (0x528cf8 virtual +0x48).
        self.rt.finish_task(world, at, true)?;
        if self.rt.inner.task_change.is_none() && let Some(next) = self.rt.inner.tasks.next(at)
            && matches!(self.rt.inner.tasks.activation(&self.rt.dc, next)?, crate::task::Activation::Eligible) {
            self.rt.inner.task_change = Some(next);
        }
        Ok(())
    }

    fn tick_uc1_encounter(&mut self, world: &mut dyn World) -> Result<()> {
        let Some(active) = self.uc1_encounter_runtime.as_mut() else {
            world.uc1_sync_wheelhouse_task(false);
            world.uc1_ocean_camera_active(false);
            return Ok(());
        };
        let Some(catalog) = self.uc1_encounters.as_ref() else { return Ok(()) };
        if self.rt.task_incarnation() != Some(active.owner) {
            // Do not tick stale state before the selected level is ready.
            // start() can retain a still-active side across a real edge.
            world.uc1_ocean_camera_active(false);
            return Ok(());
        }
        let common = sid("*dive-boat-encounter-common*");
        let mut common_active = active.foreground.id == common;
        for (side, lane) in &active.parallel {
            if lane.id == common {
                common_active |= matches!(self.rt.inner.tasks.activation(&self.rt.dc, (active.at.0, *side))?,
                    crate::task::Activation::Running);
            }
        }
        world.uc1_sync_wheelhouse_task(common_active);
        let foreground = active.foreground.tick(world, catalog, self.uc1_igc.as_ref(), &self.rt.dc, &mut self.rt.inner.uc1_messages)?;
        for lambda in foreground {
            // Admitted stock rows ignore their IGC context registers.
            // Dispatching a timer's event does not prove the receiver ran it.
            self.rt.run_lambda(world, lambda, &[0; 3])?;
        }
        let mut ocean_bob = active.foreground.cursor.ocean_bob;
        for (sub, lane) in &mut active.parallel {
            if matches!(self.rt.inner.tasks.activation(&self.rt.dc, (active.at.0, *sub))?,
                crate::task::Activation::Running) {
                for lambda in lane.tick(world, catalog, self.uc1_igc.as_ref(), &self.rt.dc, &mut self.rt.inner.uc1_messages)? {
                    self.rt.run_lambda(world, lambda, &[0; 3])?;
                }
                ocean_bob |= lane.cursor.ocean_bob;
            }
        }
        world.uc1_ocean_camera_active(ocean_bob);
        if let Some(stop) = active.foreground.stop {
            self.rt.complete_uc1_dive_wave(world, active.owner, active.foreground.id, stop)?;
        }
        Ok(())
    }

    pub(crate) fn uc1_encounter_progress(&self) -> serde_json::Value {
        use crate::uc1_encounter::Stop;
        let Some(active) = self.uc1_encounter_runtime.as_ref().filter(|a|
            self.rt.task_incarnation() == Some(a.owner)) else { return serde_json::Value::Null; };
        let Some(catalog) = self.uc1_encounters.as_ref() else { return serde_json::Value::Null; };
        let position = |lane: &Uc1Lane| {
            let Some(definition) = catalog.get(lane.id) else { return serde_json::Value::Null; };
            let (phase, row, reason) = match lane.stop {
                Some(Stop::EndOfCommands) => ("end-of-commands", None, None),
                Some(Stop::Waiting { index }) => ("waiting", Some(index), None),
                Some(Stop::Blocked { index, reason }) => ("unmapped", Some(index), Some(reason)),
                None => ("pending", None, None),
            };
            let command = row.and_then(|i| definition.commands.get(i)).map(|c|
                std::iter::once(&c.action).chain(c.args.iter()).map(|w| &w.text).collect::<Vec<_>>());
            serde_json::json!({"name": definition.name.text, "phase": phase, "row": row,
                "command": command, "reason": reason})
        };
        let rescue = active.foreground.rescue.as_ref()
            .or_else(|| active.parallel.iter().filter(|(side, _)|
                matches!(self.rt.inner.tasks.activation(&self.rt.dc, (active.at.0, *side)),
                    Ok(crate::task::Activation::Running)))
                .find_map(|(_, lane)| lane.rescue.as_ref()));
        let plane_offer = rescue.and_then(|cue| cue.plane_look_offer);
        let dof = rescue.and_then(|cue| cue.dof).filter(|dof| dof.weight != 0.);
        serde_json::json!({"foreground": position(&active.foreground),
            "rescue_contextual_offer": plane_offer.map(|offer| serde_json::json!({
                "target": offer.target, "process_context_flag": offer.process_context_flag,
                "dof_arguments": offer.dof_arguments.map(f32::from_bits),
            })),
            "rescue_dof_contribution": dof.map(|dof| serde_json::json!({
                "priority": crate::uc1_encounter::RescueDof::PRIORITY,
                "weight": dof.weight, "arguments": dof.words.map(f32::from_bits),
            })),
            "parallel": active.parallel.iter().map(|(_, lane)| position(lane)).collect::<Vec<_>>()})
    }

    /// The first subnode of the boot sequence: the first node in task order
    /// (`pre-game`), followed by `main-menu`.
    pub fn default_task(&self) -> Option<String> {
        let g = &self.rt.inner.tasks;
        let node = g.order.iter().find_map(|id| g.nodes.iter().position(|n| n.id == *id && !n.subnodes.is_empty()))?;
        Some(g.nodes[node].subnodes[g.first(node)?].name.clone())
    }

    /// The first subnode of the story: the node that follows the menu
    /// nodes (`pre-game`, `main-menu`, `online`) in task order. UC1 has no
    /// `online` node; its story (`dive-boat`) follows `main-menu`.
    pub fn story_task_address(&self) -> Option<(usize, usize)> {
        let g = &self.rt.inner.tasks;
        let online = g.order.iter().position(|id| *id == sid("online"))
            .or_else(|| g.order.iter().position(|id| *id == sid("main-menu")))?;
        let next = *g.order.get(online + 1)?;
        let node = g.nodes.iter().position(|n| n.id == next)?;
        Some((node, g.first(node)?))
    }

    /// Display name for clients that do not use task identity.
    pub fn story_task(&self) -> Option<String> {
        let (i, j) = self.story_task_address()?;
        Some(self.rt.inner.tasks.nodes[i].subnodes[j].name.clone())
    }

    /// Gameplay zones reference an exported value. Its owner can cover
    /// several levels, so the level name cannot identify this module.
    pub(crate) fn load_region_lighting(
        &mut self, source: &dyn ModuleSource, world: &mut dyn World, symbol: u32,
    ) -> Result<()> {
        if self.rt.dc.uc3 && !self.rt.dc.symbols.contains_key(&symbol)
            && let Some(owner) = self.modules.exports.get(&symbol)
            && self.modules.lighting.contains(owner)
            && let Some(name) = self.names.get(owner).cloned()
        {
            self.load(source, world, &name)?;
        }
        Ok(())
    }

    /// UC3 menu levels reference their per-level data by exported value,
    /// before any spawner starts. Require an unambiguous module owner.
    pub(crate) fn load_level_data(
        &mut self, source: &dyn ModuleSource, world: &mut dyn World,
        level: &str, symbols: &[String],
    ) -> Result<()> {
        let owner = sid(level);
        if self.rt.dc.uc3 && self.names.contains_key(&owner) && symbols.iter().any(|s|
            s.starts_with('*') && self.modules.exports.get(&sid(s)) == Some(&owner))
        {
            self.load(source, world, level)?;
        }
        Ok(())
    }

    /// The group string in a UC3 ParticleSpawner names an export of
    /// a particle data module, which may be absent from the level manifest.
    pub(crate) fn particle_owner(&self, group: &str) -> Option<u32> {
        self.modules.exports.get(&sid(group)).copied()
    }

    /// Load a level's installed `symbol` modules (UC3 `pakNN.txt`
    /// directives such as `ss-dead-body`); `*name*` symbols name values of
    /// loaded modules, not modules.
    pub fn load_symbols(&mut self, source: &dyn ModuleSource, world: &mut dyn World, symbols: &[String]) -> Result<()> {
        for name in symbols.iter().filter(|s| !s.starts_with('*')) {
            let id = sid(name);
            if self.names.contains_key(&id) {
                self.load(source, world, name)?;
            } else if !self.rt.dc.symbols.contains_key(&id)
                && let Some(owner) = self.modules.exports.get(&id).and_then(|id| self.names.get(id)).cloned()
            {
                self.load(source, world, &owner)?;
            }
        }
        self.load_requested(source, world)
    }

    /// Load the current node's script module and start the processes of
    /// `spawners`.
    pub fn start(&mut self, source: &dyn ModuleSource, world: &mut dyn World, spawners: &[SpawnerRecord]) -> Result<usize> {
        let at = self.rt.inner.task.context("no task selected")?;
        let (node, sub) = at;
        let module = self.rt.inner.tasks.nodes[node].ss_module.clone();
        if !module.is_empty() && self.names.contains_key(&sid(&module)) {
            self.load(source, world, &module)?;
        }
        self.load_requested(source, world)?;
        let mut started = 0;
        for s in spawners {
            let Some((_, Property::Str(script))) = s.properties.iter().find(|(k, _)| *k == PROP_STATE_SCRIPT) else { continue };
            let name = sid(&s.name);
            if self.rt.process_by_name(name).is_some() {
                continue;
            }
            let symbol = sid(script);
            if !self.rt.dc.symbols.contains_key(&symbol)
                && let Some(owner) = self.modules.exports.get(&symbol).and_then(|id| self.names.get(id)).cloned()
            {
                self.load(source, world, &owner)?;
                self.load_requested(source, world)?;
            }
            match self.rt.spawn(name, symbol, Some(name)) {
                Ok(_) => started += 1,
                Err(e) => self.rt.inner.errors.push(format!("{}: {e:#}", s.name)),
            }
        }
        if let Some((owner, id)) = self.rt.task_incarnation().zip(
            self.selected_uc1_encounter().map(|definition| definition.name.id)
        ) {
            if self.uc1_encounter_runtime.as_ref().is_none_or(|active| active.owner != owner) {
                let graph = &self.rt.inner.tasks;
                let chapter = &graph.nodes[node];
                let mut previous_sides = self.uc1_encounter_runtime.take().filter(|active|
                    active.at.0 == node
                        && chapter.edges.contains(&(chapter.subnodes[active.at.1].id, chapter.subnodes[sub].id))
                ).map(|active| active.parallel).unwrap_or_default();
                let mut parallel = Vec::new();
                for (side, id) in graph.parallel_uc1_encounters(at) {
                    let arm=(node,side);
                    let eligible=graph.activation(&self.rt.dc,arm)?==crate::task::Activation::Eligible;
                    if !graph.start_uc1_side(&mut self.rt.dc,arm)? { continue; }
                    let keep=previous_sides.iter().position(|(index,lane)| *index==side && lane.id==id);
                    let task=&chapter.subnodes[side];
                    if eligible && keep.is_none() && chapter.id==sid("dive-boat")
                        && task.id==sid("encounter-common") && id==sid("*dive-boat-encounter-common*")
                    {
                        // The original real parallel manager uses the ordinary
                        // 51FCB8 task-entry path. Its authored +4/+0x10
                        // enable the shared Run blend through 51FFA8; the
                        // foreground +0x80 contributes no write. Do not
                        // replay this side start while carrying its live lane.
                        let flags=self.rt.dc.mem.u32(task.native+0x28)?;
                        let continuation=self.rt.dc.mem.u32(task.native+0x2c)?;
                        if flags==0x14 && continuation!=0
                            && self.rt.dc.mem.u32(continuation+0x48)?&2==0
                        {
                            world.uc1_dive_ground_task_blend_started(task.id,flags);
                        }
                    }
                    let lane=keep.map(|previous|previous_sides.swap_remove(previous).1)
                        .unwrap_or_else(|| Uc1Lane::new(id));
                    parallel.push((side,lane));
                }
                self.uc1_encounter_runtime = Some(ActiveUc1Encounter { owner, at, foreground: Uc1Lane::new(id), parallel });
                self.tick_uc1_encounter(world)?;
            }
        } else {
            self.uc1_encounter_runtime = None;
            world.uc1_ocean_camera_active(false);
        }
        Ok(started)
    }
}

/// UC2's `dc1.psarc` holds `NAME.bin` at its root; UC3's `bin.psarc`
/// nests them (`dc1/NAME.bin`, `dc1/ss-airport/NAME.bin`). Scripts name a
/// module by its base name either way.
impl ModuleSource for crysirror_resource::ArchiveMount {
    fn names(&self) -> Vec<String> {
        use crysirror_core::vfs::VfsProvider;
        self.list().unwrap_or_default().into_iter()
            .filter_map(|p| p.rsplit('/').next().and_then(|b| b.strip_suffix(".bin")).map(str::to_owned))
            .collect()
    }
    fn read(&self, name: &str) -> Result<Vec<u8>> {
        use crysirror_core::vfs::VfsProvider;
        let file = format!("{name}.bin");
        let path = if self.exists(&file) {
            file
        } else if self.exists(&format!("dc1/{file}")) {
            format!("dc1/{file}")
        } else {
            let nested = format!("/{file}");
            self.list()?.into_iter().find(|p| p.ends_with(&nested)).with_context(|| format!("DC module {name} is not installed"))?
        };
        Ok(crysirror_resource::read_all(self.open(&path)?.as_ref(), 32 << 20)?)
    }
}

/// A disc folder of DC modules or text catalogues: an archive (UC2
/// `dc1.psarc`, UC3 `bin.psarc`) or, on UC1, a plain directory read
/// through the client's asset storage.
pub enum Modules {
    Archive(crysirror_resource::ArchiveMount),
    Dir {
        storage: std::sync::Arc<dyn crysirror_core::service::ClientStorage>,
        /// Asset-mount directory, for example `PS3_GAME/USRDIR/build/main/dc1`.
        dir: String,
    },
}

impl Modules {
    fn dir_path(dir: &str, file: &str) -> Result<crysirror_core::path::VfsPath> {
        Ok(crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, &format!("{dir}/{file}"))?)
    }
    /// Open `file` (a path inside the folder).
    pub fn open(&self, file: &str) -> Result<std::sync::Arc<dyn crysirror_core::service::AssetReader>> {
        use crysirror_core::vfs::VfsProvider;
        match self {
            Modules::Archive(a) => Ok(a.open(file)?),
            Modules::Dir { storage, dir } => Ok(storage.open_asset(&Self::dir_path(dir, file)?)?),
        }
    }
    pub fn exists(&self, file: &str) -> bool {
        use crysirror_core::vfs::VfsProvider;
        match self {
            Modules::Archive(a) => a.exists(file),
            Modules::Dir { storage, dir } => Self::dir_path(dir, file).is_ok_and(|p| storage.exists(&p)),
        }
    }
}

impl ModuleSource for Modules {
    fn names(&self) -> Vec<String> {
        match self {
            Modules::Archive(a) => ModuleSource::names(a),
            Modules::Dir { storage, dir } => storage.list(crysirror_core::path::Mount::Asset, dir).unwrap_or_default()
                .into_iter()
                .filter_map(|p| p.rsplit('/').next().and_then(|b| b.strip_suffix(".bin")).map(str::to_owned))
                .collect(),
        }
    }
    fn read(&self, name: &str) -> Result<Vec<u8>> {
        match self {
            Modules::Archive(a) => ModuleSource::read(a, name),
            Modules::Dir { .. } => {
                let reader = self.open(&format!("{name}.bin")).with_context(|| format!("DC module {name} is not installed"))?;
                Ok(crysirror_resource::read_all(reader.as_ref(), 32 << 20)?)
            }
        }
    }
}

/// UC3 `modules.bin`: one `{count, records}` root of 20-byte records
/// `{path, StringId, size, requires {count, ids}, exports {count, ids}}`.
#[derive(Default)]
struct ModuleIndex {
    lighting: std::collections::HashSet<u32>,
    requires: HashMap<u32, Vec<u32>>,
    exports: HashMap<u32, u32>,
}
impl ModuleIndex {
    fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module = dc.load(sid("modules"), bytes)?.clone();
        let &(_, root) = module.entries.first().context("modules.bin without a module list")?;
        let m = &dc.mem;
        let (count, records) = (m.u32(root)?, m.u32(root + 4)?);
        ensure!(count < 16384, "modules.bin record count");
        let ids = |list: u32| -> Result<Vec<u32>> {
            if list == 0 { return Ok(Vec::new()); }
            let (n, data) = (m.u32(list)?, m.u32(list + 4)?);
            ensure!(n < 4096, "modules.bin symbol count");
            (0..n).map(|k| m.u32(data + 4 * k)).collect()
        };
        // DC dependencies use the hash of the entire path. ModuleSource
        // exposes stems. Only shorten paths with a unique stem. A root
        // module such as menu retains priority over a nested namesake.
        let mut stems = HashMap::new();
        let mut paths = HashMap::new();
        for i in 0..count {
            let at = records + 20 * i;
            let path = m.cstr(m.u32(at)?)?;
            let key = m.u32(at + 4)?;
            ensure!(sid(&path) == key, "modules.bin path hash mismatch");
            let stem = sid(path.rsplit('/').next().unwrap_or_default());
            paths.insert(key, stem);
            *stems.entry(stem).or_insert(0usize) += 1;
        }
        let resolve = |id: u32| -> Option<u32> {
            let &stem = paths.get(&id)?;
            (stem == id || stems[&stem] == 1).then_some(stem)
        };
        let mut out = Self::default();
        let mut owners = HashMap::new();
        for i in 0..count {
            let at = records + 20 * i;
            let id = m.u32(at + 4)?;
            if let Some(stem) = resolve(id) {
                if m.cstr(m.u32(at)?)?.starts_with("render-settings/") {
                    out.lighting.insert(stem);
                }
                let deps = ids(m.u32(at + 12)?)?.into_iter()
                    .filter_map(|d| if paths.contains_key(&d) { resolve(d) } else { Some(d) })
                    .collect();
                out.requires.insert(stem, deps);
            }
            for symbol in ids(m.u32(at + 16)?)? {
                // Exports shared by several modules require explicit level
                // context. Never let archive order choose the owner.
                owners.entry(symbol).and_modify(|old| {
                    if *old != Some(id) { *old = None; }
                }).or_insert(Some(id));
            }
        }
        out.exports = owners.into_iter().filter_map(|(symbol, id)| Some((symbol, resolve(id?)?))).collect();
        Ok(out)
    }
}
