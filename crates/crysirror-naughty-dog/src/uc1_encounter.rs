// SPDX-License-Identifier: MPL-2.0
//! Retail UC1 encounter declarations, separate from ordinary state scripts.
//!
//! The original executable requests `encounter-defines.bin` outside the DC
//! startup list and its TakeAction dispatcher expects argument counts and
//! named actions. Reading these records must not execute the module's lambda;
//! the cursor executes only operations with a verified host mapping.
use crate::dc::{Dc, Memory, Module, TYPE_SCRIPT_LAMBDA, sid};
use anyhow::{Context, Result, ensure};
use std::collections::HashSet;

pub(crate) const MODULE: &str = "encounter-defines";
pub(crate) const SINKING_HERO_CLIP: &str = "hero-gets-scared";
pub(crate) const SINKING_HERO_BANK: &str = "anim-dive-boat.pak";
pub(crate) const SWIM_CUE_BANK: &str = "pirate-anim-dive-boat.pak";
pub(crate) const SWIM_HERO_CLIP: &str = "hero-drown-pirate-boat";
pub(crate) const SWIM_PIRATE_CLIP: &str = "pirate-drown-hero";
const ENCOUNTER_TYPE: u32 = 0xbab2_fd8f;
const ENCOUNTER_CLASS: u32 = 0x672b_06bc;
const MAX_COMMANDS: u32 = 4096;
const MAX_WORDS: u32 = 64;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    pub text: String,
    pub id: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Command {
    pub action: Token,
    pub args: Vec<Token>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Definition {
    pub name: Token,
    pub commands: Vec<Command>,
}

#[derive(Clone, Debug, Default)]
pub struct EncounterCatalog {
    definitions: Vec<Definition>,
    direct_actors: HashSet<u32>,
}

impl EncounterCatalog {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module = dc.load(sid(MODULE), bytes)?.clone();
        ensure!(dc.uc1, "encounter definitions require UC1 ScriptFile");
        let mem = &dc.mem;
        let mut definitions = Vec::new();
        let mut names = HashSet::new();
        let mut direct_actors = HashSet::new();
        for (name, value) in module.entries {
            let ty = mem.type_of(value)?;
            if name == sid("top-level") && ty == TYPE_SCRIPT_LAMBDA {
                continue;
            }
            ensure!(
                ty == ENCOUNTER_TYPE
                    && mem.u32(value.checked_sub(4).context("encounter class address")?)?
                        == ENCOUNTER_CLASS,
                "unexpected UC1 encounter record type"
            );
            mem.bytes(value, 16)?;
            let header = token(mem, value)?;
            ensure!(header.id == name, "UC1 encounter export name mismatch");
            ensure!(names.insert(name), "duplicate UC1 encounter export");
            let count = mem.u32(value + 8)?;
            ensure!(count <= MAX_COMMANDS, "UC1 encounter command count");
            let table = mem.u32(value + 12)?;
            let mut commands = Vec::with_capacity(count as usize);
            if count > 0 {
                mem.bytes(table, (count * 12) as usize)?;
            }
            for i in 0..count {
                let row = table + i * 12;
                let word_count = mem.u32(row)?;
                ensure!(
                    (1..=MAX_WORDS).contains(&word_count),
                    "UC1 encounter command {i}: invalid word count"
                );
                let words = mem.u32(row + 4)?;
                ensure!(
                    mem.u32(row + 8)? == 0,
                    "unsupported UC1 encounter command flags"
                );
                mem.bytes(words, (word_count * 8) as usize)?;
                let action = token(mem, words)?;
                let args = (1..word_count)
                    .map(|arg| token(mem, words + 8 * arg))
                    .collect::<Result<Vec<_>>>()?;
                if action.id == sid("spawn")
                    && let [actor] = args.as_slice()
                    && actor.id != sid("from-group")
                {
                    direct_actors.insert(actor.id);
                }
                commands.push(Command { action, args });
            }
            definitions.push(Definition {
                name: header,
                commands,
            });
        }
        Ok(Self { definitions, direct_actors })
    }

    pub fn definitions(&self) -> &[Definition] {
        &self.definitions
    }

    pub(crate) fn has_direct_actor(&self, id: u32) -> bool {
        self.direct_actors.contains(&id)
    }

    pub fn get(&self, id: u32) -> Option<&Definition> {
        self.definitions
            .iter()
            .find(|definition| definition.name.id == id)
    }
}

/// The dive-boat IGC export is separate from the encounter DSL.
/// 0x51b4f4 looks up the single selected IGC, and 0x51b50c activates it.
/// These records retain track/row order without substituting a movie or
/// treating discovery as a playback receipt.
#[cfg(test)]
const IGC_MODULE: &str = "igc-dive-boat";
const IGC_TYPE: u32 = sid("igc");
const IGC_CLASS: u32 = sid("Igc");

#[derive(Clone, Debug)]
pub struct IgcDefinition {
    pub id: u32,
    pub name: String,
    pub scene: String,
    pub flags: u32,
    pub tracks: Vec<Token>,
    pub rows: Vec<IgcRow>,
    /// A cue-level callback, evaluated before its track walkers on the
    /// original 0x4e35ec -> 0x4e3fac path. Only separately attested
    /// gate callbacks are admitted; track rows do not substitute for one.
    pub(crate) gate_update: Option<GateUpdate>,
    swim_failure_verified: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GateUpdate {
    pub definition: u32,
    pub code: u32,
}

fn stock_gate_update(dc: &Dc, definition: u32, name: &str) -> Result<Option<GateUpdate>> {
    let (size, fingerprint, slots) = match name {
        "jungle-a-0-gate-kick" => (60, 0xe21c_e022_173b_a229u64,
            &[(0, sid("task-active?")), (1, sid("jungle-a-0")), (2, sid("pre-gate")),
              (3, sid("igc-signal-raised?")), (5, sid("player-in-region?")),
              (7, sid("display-button-hud")), (8, sid("*hud-triangle*")),
              (9, sid("pad-button-pressed?")), (10, sid("igc-lock-region-exit")), (11, sid("igc-signal"))][..]),
        "temple-door-1" => (48, 0x5b88_5005_8253_8efdu64,
            &[(0, sid("display-button-hud")), (1, sid("*hud-triangle-up-down*")),
              (2, sid("pad-get-button-press-interval")), (3, 0x3e99_999a),
              (4, sid("igc-signal")), (6, sid("igc-lock-region-exit"))][..]),
        "temple-door-1drop" => (22, 0xd6dd_f52c_70bf_6edau64,
            &[(0, sid("get-animation-phase")), (2, 0x3f33_3333), (3, sid("igc-signal"))][..]),
        "temple-door-sullivan-1" => (62, 0x9426_1ef2_9f58_a1dau64,
            &[(0,sid("player-in-region?")),(2,sid("igc-signal-raised?")),(5,sid("igc-activate")),
              (6,sid("journal-look-brazier")),(7,sid("pad-button-pressed?")),(9,sid("igc-signal"))][..]),
        "journal-look-brazier" => (106, 0xe541_3659_426a_b7e7u64,
            &[(0,sid("igc-signal-raised?")),(2,sid("player-in-state?")),(5,sid("display-button-hud")),
              (6,0xb2994803),(7,sid("pad-button-pressed?")),(8,sid("igc-signal")),
              (10,sid("temple-door-sullivan-1")),(12,sid("print-string"))][..]),
        "temple-sully-climbs-down-ladder" => (21,0x7fdf_1618_ab6e_e87au64,
            &[(0,sid("player-in-region?")),(2,sid("igc-signal"))][..]),
        "temple-sullivan-ladder-hints" => (39,0x292e_4690_f65f_a64cu64,
            &[(0,sid("task-active?")),(1,sid("temple-1")),(2,sid("forward-trip")),
              (3,sid("igc-deactivate")),(4,sid("temple-sullivan-barrel-hints")),
              (5,sid("igc-signal-raised?")),(7,sid("temple-sullivan-ladder-hints"))][..]),
        "jungle-a-0-gate-kick-fail" => (135, 0xf689_5df3_0870_8f39u64,
            &[(0, sid("get-object-state")), (2, sid("fall")), (3, sid("done")),
              (4, sid("igc-activate")), (5, sid("jungle-a-0-gate-kick")),
              (6, sid("igc-deactivate")), (7, sid("jungle-a-0-gate-kick-fail")),
              (8, sid("igc-signal-raised?")), (10, sid("player-is-aiming?")),
              (11, sid("display-button-hud")), (12, sid("*hud-triangle*")),
              (13, sid("pad-button-pressed?")), (14, sid("igc-lock-region-exit")), (15, sid("igc-signal"))][..]),
        _ => return Ok(None),
    };
    if dc.mem.u32(definition + 0x20)? != 1 { return Ok(None); }
    let table = dc.mem.u32(definition + 0x24)?;
    let code = dc.mem.u32(table)?;
    if dc.mem.type_of(code)? != TYPE_SCRIPT_LAMBDA
        || dc.mem.u32(table + 4)? != sid("Array") {
        return Ok(None);
    }
    let (values, words) = crate::script::lambda_code(dc, code)?;
    if words.len() != size { return Ok(None); }
    let observed = words.iter().flat_map(|word| word.to_be_bytes()).fold(
        0xcbf2_9ce4_8422_2325u64, |state, byte|
            (state ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    if observed != fingerprint { return Ok(None); }
    for &(slot, id) in slots {
        if dc.mem.u32(values + slot * 4)? != id { return Ok(None); }
    }
    let literal = |slot| dc.mem.cstr(dc.mem.u32(values + slot * 4u32)?);
    let literals = match name {
        "temple-door-1" => literal(5)?=="drop" && literal(7)?=="open",
        "temple-door-1drop" => literal(1)?=="temple-door-1" && literal(4)?=="ok-to-stop",
        "temple-door-sullivan-1" => literal(1)?=="brazier-journal-region-1"
            && literal(3)?=="ready-for-journal" && literal(4)?=="stopped-reading-journal"
            && literal(8)?=="waiting-for-l2" && literal(10)?=="l2-pressed",
        "journal-look-brazier" => literal(1)?=="look" && literal(3)?=="Move" && literal(4)?=="IdleAmbient"
            && literal(9)?=="reading-journal" && literal(11)?=="allow-exit"
            && literal(14)?=="end",
        "temple-sully-climbs-down-ladder" => literal(1)?=="drake-near-brazier-3"
            && literal(3)?=="drake-near-brazier",
        "temple-sullivan-ladder-hints" => literal(6)?=="terminate-sully-hints",
        "jungle-a-0-gate-kick-fail" =>
            literal(1)?=="doorlock-1" && literal(9)?=="kicking" && literal(16)?=="button-pressed",
        _ => literal(4)?=="button-pressed" && literal(6)?=="gate-kick-2",
    };
    Ok(literals.then_some(GateUpdate { definition, code }))
}

/// Owner-scoped initial action, not completion of a cinematic track.
#[derive(Clone, Debug)]
pub(crate) struct OpeningMotion {
    pub actor: u32,
    pub clip: u32,
    pub locator: u32,
}

/// The independently scheduled D1 approach and delayed seaplane
/// prefix of the original rescue. This description has no cue-terminal
/// receipt and says nothing about effects or the remaining tracks.
#[derive(Clone, Debug)]
pub(crate) struct RescueOpening {
    pub(crate) hull: [OpeningMotion; 3],
    pub(crate) flyby: OpeningMotion,
    pub(crate) flyby_delay: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TimerEvent {
    delay: f32,
    pub lambda: u32,
}

/// A single relative wait on the cue's clock. No retries after a native
/// callback (including a dropped event), and never an IGC completion.
pub(crate) struct ArmedIgcTimer {
    started: f64,
    trigger: Option<TimerEvent>,
}

impl ArmedIgcTimer {
    pub(crate) fn new(now: f64, trigger: TimerEvent) -> Self {
        Self { started: now, trigger: Some(trigger) }
    }

    pub(crate) fn poll(&mut self, now: f64) -> Option<TimerEvent> {
        let trigger = self.trigger?;
        if !igc_wait_elapsed(self.started, now, trigger.delay) { return None; }
        self.trigger.take()
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RescuePropEvent {
    pub(crate) delay: f32,
    pub(crate) actor: u32,
    pub(crate) lambda: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RescuePlaneDialogue {
    pub(crate) prelude: [f32; 2],
    pub(crate) pause: f32,
    pub(crate) voices: [(u32, u32); 3],
    pub(crate) look: RescuePlaneLook,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct RescuePlaneLook {
    pub(crate) target: u32,
    pub(crate) process_context_flag: bool,
    pub(crate) dof_arguments: [u32; 9],
}

/// Owned contribution of IGC SetDof, before the renderer's nine
/// priority trackers. 4dda60 stores the goal, not the current weight.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RescueDof {
    pub(crate) words: [u32; 9],
    pub(crate) weight: f32,
}

impl RescueDof {
    pub(crate) const PRIORITY: u32 = 102;

    /// 4e34c0..4e34e8. In the native update the OLD weight is multiplied
    /// by frame_seconds*5; do not reverse old and goal into a slow lerp.
    /// The subsequent callbacks submit only when the weight is nonzero.
    pub(crate) fn update(&mut self, frame_seconds: f32) {
        if !frame_seconds.is_finite() || frame_seconds < 0. { return; }
        let retained = frame_seconds * 5.;
        self.weight = (1. - retained).mul_add(1., self.weight * retained);
    }
}

#[test]
fn uc1_dof_native_keeps_old_weight_on_the_dt_side() {
    let mut field = RescueDof { words:[0;9], weight: 0. };
    field.update(0.03125);
    assert_eq!(field.weight, 0.84375);
    field.update(0.03125);
    assert_eq!(field.weight, 0.9755859375);
    let mut boundary = RescueDof { words:[0;9], weight:0. };
    boundary.update(0.2);
    assert_eq!(boundary.weight, 0.);
    field.update(f32::NAN);
    assert_eq!(field.weight, 0.9755859375);
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RescueTimerTail {
    pub(crate) waits: [f32; 4],
    pub(crate) lambdas: [u32; 8],
    pub(crate) deactivate: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct SinkingEffectsLane {
    pub(crate) walk: u32,
    pub(crate) shake: u32,
    pub(crate) sound: u32,
    pub(crate) waits: [f32; 2],
    pub(crate) dialogue: BoardingDialogue,
    pub(crate) reactions: [u32; 2],
    pub(crate) reaction_interval: f32,
    pub(crate) camera_tail_wait: f32,
    pub(crate) voice_tail_wait: f32,
}

pub(crate) fn igc_wait_elapsed(started: f64, now: f64, delay: f32) -> bool {
    let elapsed = now - started;
    // Stock 0x4e0f00 compares a float computed from elapsed 300-Hz ticks.
    elapsed.is_finite() && elapsed >= 0.
        && (elapsed * 300.).trunc() as f32 * f32::from_bits(0x3b5a_740e) >= delay
}

/// A requested native operation, not confirmation that the actor,
/// animation packet, controller vibration or task manager accepted it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwimFailureOp {
    BirthPuppet,
    CancelCue,
    PairAnimations,
    StartRumble,
    FailActiveTask,
}

/// Scheduler for the attested four tracks. Its caller must have a live
/// owner and an actual swim-entry receipt (OldPlayer 2faf00..2faf30).
/// Actor binding and host operations are separate from the native clock.
pub(crate) struct SwimFailureCue {
    origin_tick: u64,
    last_tick: u64,
    signal_at: Option<f32>,
    birthed: bool,
    player_and_pirate_bound: bool,
    rumbled: bool,
    finished: bool,
}

impl SwimFailureCue {
    pub(crate) fn start(cue: &IgcDefinition, dc: &Dc, now: u64) -> Result<Option<Self>> {
        // A graph can be replaced or read from an altered disc. Recheck
        // the actual row/operand proof, not just the displayed cue name.
        Ok(cue.verified_swim_failure(dc)?.then_some(Self {
            origin_tick: now, last_tick: now, signal_at: None, birthed: false,
            player_and_pirate_bound: false, rumbled: false, finished: false,
        }))
    }

    pub(crate) fn poll(&mut self, now: u64, owner_alive: bool, already_dead: bool,
                       player_bound: bool, pirate_bound: bool) -> Vec<SwimFailureOp> {
        use SwimFailureOp::*;
        if self.finished || now < self.last_tick { return Vec::new(); }
        self.last_tick = now;
        if !owner_alive {
            self.finished = true;
            return vec![CancelCue];
        }

        let mut ops = Vec::with_capacity(4);
        if !self.birthed {
            // Pirate row 9 runs before this track waits for the signal.
            self.birthed = true;
            ops.push(BirthPuppet);
        }
        // 4e09a8 -> 4e01c8 forms a suspended relative wait with the
        // current cue time; 4e0f00 compares that absolute deadline.
        let time = (now - self.origin_tick) as f32 * f32::from_bits(0x3b5a_740e);
        let signal_at = if let Some(when) = self.signal_at { when } else {
            if time < 1. { return ops; }
            if already_dead {
                self.finished = true;
                ops.push(CancelCue);
                return ops;
            }
            self.signal_at = Some(time);
            time
        };
        if player_bound && pirate_bound && !self.player_and_pirate_bound {
            self.player_and_pirate_bound = true;
            ops.push(PairAnimations);
        }
        // These track timers are independent of the pair binding. A
        // dormant/missing pirate must not invent @~done or delay Fail.
        if time >= signal_at + 1.2 && !self.rumbled {
            self.rumbled = true;
            ops.push(StartRumble);
        }
        if time >= signal_at + 1.5 {
            self.finished = true;
            ops.push(FailActiveTask);
        }
        ops
    }
}

impl IgcDefinition {
    /// Validate the original cue before the player component arms it.
    /// Arming does not activate any of the four script lanes. At entry the
    /// control lane waits 1 s and cancels if the player is already in Death.
    /// The two live bind receipts gate the paired animation, and only its
    /// separate control/timer lane requests death and task failure.
    pub(crate) fn verified_swim_failure(&self, dc: &Dc) -> Result<bool> {
        if self.id != sid("dive-boat-swim-death") || self.name != "dive-boat-swim-death"
            || self.scene != "dive-boat" || self.flags != 1 || self.gate_update.is_some()
            || self.rows.len() != 22 || !self.tracks.iter().map(|t| t.id)
                .eq(["player", "pirate1", "ctrl", "rumble"].map(sid))
        { return Ok(false); }
        #[derive(Clone, Copy)]
        enum Arg { Symbol(&'static str), Text(&'static str), Bits(u32) }
        use Arg::{Bits, Symbol, Text};
        const TEXT1: u64 = 0x2f01_084d_6628_7823;
        const TIME1: u64 = 0x4ea6_ccb0_92ec_89c6;
        const EMPTY: u64 = 0x9467_054b_4ca8_4c40;
        let rows: [(&str, u64, &[Arg]); 22] = [
            ("ctrl", TIME1, &[Symbol("igc-wait"), Bits(1f32.to_bits())]),
            ("ctrl", 0xefa3_dd3e_3d12_e22c, &[Symbol("player-in-state?"), Text("Death"),
                Symbol("igc-deactivate"), Symbol("dive-boat-swim-death")]),
            ("ctrl", TEXT1, &[Symbol("igc-signal"), Text("time-to-drown")]),
            ("player", EMPTY, &[Symbol("igc-continue-on-player-death")]),
            ("player", TEXT1, &[Symbol("igc-wait-for"), Text("time-to-drown")]),
            ("player", TEXT1, &[Symbol("igc-bind"), Text("player")]),
            ("player", TEXT1, &[Symbol("igc-signal"), Text("player-bound")]),
            ("player", TEXT1, &[Symbol("igc-wait-for"), Text("pirate-bound")]),
            ("player", 0x7381_7c33_f1e7_605d, &[Symbol("igc-play-animation"), Text("player"),
                Text("hero-drown-pirate-boat"), Bits(1f32.to_bits()), Bits(0)]),
            ("pirate1", TEXT1, &[Symbol("spawn-entity"), Text("pirate-swimmer-drowning-1")]),
            ("pirate1", TEXT1, &[Symbol("igc-wait-for"), Text("time-to-drown")]),
            ("pirate1", TEXT1, &[Symbol("igc-bind"), Text("pirate-swimmer-drowning-1")]),
            ("pirate1", TEXT1, &[Symbol("igc-signal"), Text("pirate-bound")]),
            ("pirate1", TEXT1, &[Symbol("igc-wait-for"), Text("player-bound")]),
            ("pirate1", 0xe98e_5c9f_3fa0_dcb8, &[Symbol("igc-play-animation"), Text("pirate-swimmer-drowning-1"),
                Text("pirate-drown-hero"), Bits(1f32.to_bits()), Bits(0), Symbol("get-ap-ref-locator"),
                Text("player"), Text("hero-drown-pirate-boat")]),
            ("ctrl", TIME1, &[Symbol("igc-wait"), Bits(1.5f32.to_bits())]),
            ("ctrl", 0x30cf_7b5d_332b_024a, &[Symbol("send-event"), Text("disable-death-sound"), Text("player")]),
            ("ctrl", 0xa410_d741_3b50_174d, &[Symbol("kill-player-no-anim")]),
            ("ctrl", EMPTY, &[Symbol("task-failed!")]),
            ("rumble", TEXT1, &[Symbol("igc-wait-for"), Text("time-to-drown")]),
            ("rumble", TIME1, &[Symbol("igc-wait"), Bits(1.2f32.to_bits())]),
            ("rumble", 0x08d4_ff39_e19d_0154, &[Symbol("start-rumble"), Bits(0x229f_e119)]),
        ];
        for (row, (track, expected, args)) in self.rows.iter().zip(rows) {
            if row.track.id != sid(track) || !row.declared_locally { return Ok(false); }
            let IgcRowKind::Script(lambda) = row.kind else { return Ok(false); };
            let (statics, code) = crate::script::lambda_code(dc, lambda)?;
            let hash = code.iter().flat_map(|word| word.to_be_bytes()).fold(
                0xcbf2_9ce4_8422_2325u64, |state, byte| (state ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
            if hash != expected { return Ok(false); }
            for (idx, expected) in args.iter().enumerate() {
                let value = dc.mem.u32(statics + idx as u32 * 4)?;
                let matches = match expected {
                    Symbol(name) => value == sid(name), Text(text) => dc.mem.cstr(value)? == *text,
                    Bits(bits) => value == *bits,
                };
                if !matches { return Ok(false); }
            }
        }
        Ok(true)
    }

    fn attack_boat(&self) -> Option<(&'static str, &'static str)> {
        if self.scene != "dive-boat" || self.id != sid(&self.name) { return None; }
        match self.name.as_str() {
            "dive-boat-attack-a-1" => Some(("a", "pirate-boat-a-1")),
            "dive-boat-attack-b-1" => Some(("b", "pirate-boat-b-1")),
            "dive-boat-attack-c-1" if self.flags == 1 && self.rows.len() == 7
                && self.tracks.iter().map(|t| t.id)
                    .eq(["pirate-boat", "timer", "vox-1", "vox-2"].map(sid)) =>
                Some(("c", "pirate-boat-c-1")),
            name if self.flags == 1 && self.rows.len() == 5 && self.gate_update.is_none()
                && self.tracks.iter().map(|t| t.id).eq(["pirate-boat", "timer"].map(sid)) =>
            {
                match name {
                    "dive-boat-attack-e-1" => Some(("e", "pirate-boat-e-1")),
                    "dive-boat-attack-e-2" => Some(("e", "pirate-boat-e-2")),
                    "dive-boat-attack-f-1" => Some(("f", "pirate-boat-f-1")),
                    _ => None,
                }
            }
            _ => None,
        }
    }
    /// Original stock first-wave track 0 first lambda. This subset
    /// authorizes exactly the literal two calls to 0x18d200 (snapshot a
    /// frame) and 0x4de618 -> 0x186e60 (start the animation). If a local
    /// game variant changes the program or any operands, do not guess.
    pub(crate) fn verified_opening(&self, dc: &Dc) -> Result<Option<OpeningMotion>> {
        self.verified_boat_motion(dc, 0, "igc-play-animation", "enter")
    }

    /// Next row of the same original track after its @~done callback.
    pub(crate) fn verified_idle(&self, dc: &Dc) -> Result<Option<OpeningMotion>> {
        match self.attack_boat() {
            Some(("a", _)) => self.verified_boat_motion(dc, 3, "play-animation", "idle"),
            Some(("b", _)) => self.verified_boat_motion(dc, 2, "play-animation", "idle"),
            _ => Ok(None),
        }
    }

    /// Boarding boats do not share the A/B idle or crew-killed receipt. The exit
    /// has its own @~done; only then does the third row send kill-me.
    pub(crate) fn verified_boarding_departure(&self, dc: &Dc) -> Result<Option<(OpeningMotion, u32)>> {
        let Some(("c" | "e" | "f", actor)) = self.attack_boat() else { return Ok(None); };
        let Some(exit) = self.verified_boat_motion(dc, 1, "igc-play-animation", "exit")? else { return Ok(None); };
        let row = &self.rows[2];
        if !row.declared_locally || row.track != self.tracks[0] { return Ok(None); }
        let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
        Ok(verified_event_row(dc, lambda, "kill-me", actor)?.then_some((exit, lambda)))
    }

    /// A1's row 7 activates a distinct four-line voice cue immediately;
    /// its later pair is behind the crew-killed signal, not this clock.
    pub(crate) fn verified_first_attack_dialogue(&self, dc: &Dc, catalog: &IgcCatalog)
        -> Result<Option<(f32, [(u32, u32); 4])>>
    {
        if self.attack_boat() != Some(("a", "pirate-boat-a-1")) { return Ok(None); }
        let Some(child) = catalog.get(sid("howd-they-find-us")) else { return Ok(None); };
        let vox = sid("vox");
        if child.name != "howd-they-find-us" || child.scene != self.scene || child.flags != 3
            || child.gate_update.is_some() || child.rows.len() != 5
            || !child.tracks.iter().map(|track| track.id).eq([vox]) { return Ok(None); }
        let (Some(start), Some(delay)) = (
            self.rows.get(7).map(|row| igc_literal(dc, row, vox, sid("igc-activate"),
                &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301])).transpose()?.flatten(),
            igc_literal(dc, &child.rows[0], vox, sid("igc-wait"),
                &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301])?,
        ) else { return Ok(None); };
        if dc.mem.u32(start + 4)? != child.id || dc.mem.u32(delay + 4)? != 0.75_f32.to_bits() {
            return Ok(None);
        }
        let voices = [("elena", "vox-PAN05_ELN_01"), ("player", "vox-PAN05_DRK_01"),
            ("elena", "vox-PAN05_ELN_03"), ("player", "vox-PAN05_DRK_02")];
        for (row, (speaker, line)) in child.rows[1..].iter().zip(voices) {
            let Some(args) = igc_literal(dc, row, vox, sid("igc-say"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500,
                  0x16400400, 0x16410500, 0x1c030302])? else { return Ok(None); };
            if dc.mem.cstr(dc.mem.u32(args + 4)?)? != speaker
                || dc.mem.cstr(dc.mem.u32(args + 8)?)? != line { return Ok(None); }
        }
        Ok(Some((0.75, voices.map(|(actor, line)| (sid(actor), sid(line))))))
    }

    /// C1's vox-2 lane is independent of the hull and the board timer.
    /// Its stock activation launches a distinct two-line cue, not a
    /// request to restart one of the parent tracks.
    pub(crate) fn verified_boarding_dialogue(
        &self, dc: &Dc, catalog: &IgcCatalog,
    ) -> Result<Option<BoardingDialogue>> {
        if self.attack_boat() != Some(("c", "pirate-boat-c-1")) { return Ok(None); }
        let Some(child) = catalog.get(sid("dive-boat-climbing-on-board")) else { return Ok(None); };
        if child.name != "dive-boat-climbing-on-board" || child.scene != self.scene
            || child.flags != 3 || child.gate_update.is_some() || child.rows.len() != 2
            || !child.tracks.iter().map(|x| x.id).eq([sid("vox")])
        { return Ok(None); }
        let (Some(delay), Some(activate)) = (
            igc_literal(dc, &self.rows[5], sid("vox-2"), sid("igc-wait"),
                &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301])?,
            igc_literal(dc, &self.rows[6], sid("vox-2"), sid("igc-activate"),
                &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301])?,
        ) else { return Ok(None); };
        if dc.mem.u32(delay + 4)? != 20f32.to_bits() || dc.mem.u32(activate + 4)? != child.id {
            return Ok(None);
        }
        let voices = [("elena", "vox-PAN01_ELN_08"), ("player", "vox-PAN08_DRK_01")];
        for (row, (speaker, cue)) in child.rows.iter().zip(voices) {
            let Some(statics) = igc_literal(dc, row, sid("vox"), sid("igc-say"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500,
                    0x16400400, 0x16410500, 0x1c030302])?
            else { return Ok(None); };
            if dc.mem.cstr(dc.mem.u32(statics + 4)?)? != speaker
                || dc.mem.cstr(dc.mem.u32(statics + 8)?)? != cue
            { return Ok(None); }
        }
        Ok(Some(BoardingDialogue { delay: 20., lines: voices.map(|(a,b)| (sid(a),sid(b))) }))
    }

    /// The two independently activated voice-only children use their
    /// own stock track clocks and names. This admits no ownership of the
    /// separately sequenced seaplane dialogue or timer stinger.
    pub(crate) fn verified_rescue_dialogues(
        &self, dc: &Dc, catalog: &IgcCatalog,
    ) -> Result<Vec<BoardingDialogue>> {
        if self.verified_rescue_opening(dc)?.is_none() { return Ok(Vec::new()); }
        let mut result = Vec::new();
        for (index, track, seconds, name, voices) in [
            (43, "vox-2", 7_f32, "dive-boat-some-kind-of-rocket-launcher",
                [("elena", "vox-PAN02_ELN_05"), ("player", "vox-PAN10_DRK_01")]),
            (45, "vox-3", 32_f32, "dive-boat-cavalrys-here",
                [("player", "vox-PAN02_DRK_02"), ("elena", "vox-PAN04_ELN_02")]),
        ] {
            let Some(child) = catalog.get(sid(name)) else { continue; };
            if child.name != name || child.scene != self.scene || child.flags != 3
                || child.gate_update.is_some() || child.rows.len() != 2
                || !child.tracks.iter().map(|t| t.id).eq([sid("vox")]) { continue; }
            let (Some(wait), Some(activation)) = (
                igc_literal(dc, &self.rows[index], sid(track), sid("igc-wait"),
                    &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301])?,
                igc_literal(dc, &self.rows[index + 1], sid(track), sid("igc-activate"),
                    &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301])?,
            ) else { continue; };
            if dc.mem.u32(wait + 4)? != seconds.to_bits() || dc.mem.u32(activation + 4)? != child.id {
                continue;
            }
            let valid = child.rows.iter().zip(voices).try_fold(true, |valid, (row, (speaker, line))| {
                let Some(args) = igc_literal(dc, row, sid("vox"), sid("igc-say"),
                    &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500,
                        0x16400400, 0x16410500, 0x1c030302])?
                else { return Ok::<_, anyhow::Error>(false); };
                Ok(valid && dc.mem.cstr(dc.mem.u32(args + 4)?)? == speaker
                    && dc.mem.cstr(dc.mem.u32(args + 8)?)? == line)
            })?;
            if valid {
                result.push(BoardingDialogue { delay: seconds, lines: voices.map(|(a, b)| (sid(a), sid(b))) });
            }
        }
        Ok(result)
    }

    /// The voice-only flyby child is unconditionally activated after
    /// two authored waits. The two intervening native calls are synchronous
    /// (4ddbf8 and 4dda60); they do not wait for a press or reply. Preserve
    /// the look target and nine float operands separately from narration.
    pub(crate) fn verified_rescue_plane_dialogue(&self, dc: &Dc, catalog: &IgcCatalog)
        -> Result<Option<RescuePlaneDialogue>>
    {
        if self.verified_rescue_opening(dc)?.is_none() { return Ok(None); }
        let plane = sid("seaplane");
        let Some(child) = catalog.get(sid("dive-boat-whats-that")) else { return Ok(None); };
        if child.scene != self.scene || child.flags != 3 || child.gate_update.is_some() || child.rows.len() != 4
            || !child.tracks.iter().map(|t| t.id).eq([sid("vox")])
        { return Ok(None); }
        const WAIT: &[u32] = &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301];
        let (Some(first), Some(next), Some(activate), Some(pause), Some(offer)) = (
            igc_literal(dc, &self.rows[5], plane, sid("igc-wait"), WAIT)?,
            igc_literal(dc, &self.rows[8], plane, sid("igc-wait"), WAIT)?,
            igc_literal(dc, &self.rows[9], plane, sid("igc-activate"),
                &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301])?,
            igc_literal(dc, &child.rows[2], sid("vox"), sid("igc-wait"), WAIT)?,
            igc_literal(dc, &self.rows[6], plane, sid("igc-offer-contextual-process"),
                &[0x0c040100, 0x09040400, 0x0c050200, 0x09050500, 0x16400400, 0x16410500, 0x1c030302])?,
        ) else { return Ok(None); };
        if dc.mem.u32(first + 4)? != 12_f32.to_bits() || dc.mem.u32(next + 4)? != 1_f32.to_bits()
            || dc.mem.u32(activate + 4)? != child.id || dc.mem.u32(pause + 4)? != 2_f32.to_bits()
            || dc.mem.u32(offer + 4)? != sid("seaplane-1") || dc.mem.u32(offer + 8)? != sid("true")
        { return Ok(None); }
        let mut dof_words = Vec::with_capacity(28);
        for reg in 4..=12_u32 {
            dof_words.extend([0x0c000100 | (reg << 16), 0x0a000000 | (reg << 16) | (reg << 8)]);
        }
        dof_words.extend((4..=12_u32).enumerate().map(|(a, reg)| 0x16400000 | ((a as u32) << 16) | (reg << 8)));
        dof_words.push(0x1c030309);
        let Some(dof) = igc_literal(dc, &self.rows[7], plane, sid("igc-set-dof"), &dof_words)? else { return Ok(None); };
        // Every LDI uses the same static index 1. LDF reads that word
        // nine times; code following this two-word statics section is not
        // a further operand. Retail 4dda60 copies the nine floats to its
        // current IGC; 4ddbf8 separately keeps the raw process ID / flag.
        let dof_word = dc.mem.u32(dof + 4)?;
        if dof_word != 0 { return Ok(None); }
        let look = RescuePlaneLook { target: dc.mem.u32(offer + 4)?,
            process_context_flag: dc.mem.u32(offer + 8)? == sid("true"), dof_arguments: [dof_word; 9] };
        let voices = [("elena", "vox-PAN03_ELN_01"), ("player", "vox-PAN02_DRK_01"),
            ("elena", "vox-PAN12_ELN_01")];
        for (row, (speaker, line)) in [0, 1, 3].into_iter().zip(voices) {
            let Some(args) = igc_literal(dc, &child.rows[row], sid("vox"), sid("igc-say"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500, 0x16400400, 0x16410500, 0x1c030302])?
            else { return Ok(None); };
            if dc.mem.cstr(dc.mem.u32(args + 4)?)? != speaker || dc.mem.cstr(dc.mem.u32(args + 8)?)? != line {
                return Ok(None);
            }
        }
        Ok(Some(RescuePlaneDialogue { prelude: [12., 1.], pause: 2.,
            voices: voices.map(|(a,b)| (sid(a), sid(b))), look }))
    }

    /// Exact camera and audio lane and the two independent listeners of
    /// the local explosion signal: the original hero AP track and VO.
    pub(crate) fn verified_sinking_effects(
        &self, dc: &Dc, catalog: &IgcCatalog,
    ) -> Result<Option<SinkingEffectsLane>> {
        if self.id != sid("dive-boat-boat-sinking") || self.scene != "dive-boat"
            || self.flags != 1 || self.gate_update.is_some() || self.rows.len() != 14
            || !self.tracks.iter().map(|t| t.id).eq(["cam", "vox", "player"].map(sid))
        { return Ok(None); }
        let player = sid("player");
        let cam = sid("cam");
        let vox = sid("vox");
        const TEXT1: &[u32] = &[0x0c040100, 0x0b040400, 0x16400400, 0x1c030301];
        const FLOAT1: &[u32] = &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301];
        const SID1: &[u32] = &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301];
        let (Some(mode), Some(before), Some(shake), Some(sound), Some(after), Some(signal), Some(guard), Some(start)) = (
            igc_literal(dc, &self.rows[0], player, sid("set-walk-mode"), SID1)?,
            igc_literal(dc, &self.rows[5], cam, sid("igc-wait"), FLOAT1)?,
            igc_literal(dc, &self.rows[6], cam, sid("camera-shake"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0a050500,
                  0x16400400, 0x16410500, 0x1c030302])?,
            igc_literal(dc, &self.rows[7], cam, sid("play-sound-at-joint"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500, 0x0c060300,
                  0x0b060600, 0x0c070400, 0x0a070700, 0x16400400, 0x16410500,
                  0x16420600, 0x16430700, 0x1c030304])?,
            igc_literal(dc, &self.rows[8], cam, sid("igc-wait"), FLOAT1)?,
            igc_literal(dc, &self.rows[9], cam, sid("igc-signal"), TEXT1)?,
            igc_literal(dc, &self.rows[11], vox, sid("igc-wait-for"), TEXT1)?,
            igc_literal(dc, &self.rows[12], vox, sid("igc-activate"), SID1)?,
        ) else { return Ok(None); };
        let (Some(player_guard), Some(replay), Some(camera_tail), Some(voice_tail)) = (
            igc_literal(dc, &self.rows[1], player, sid("igc-wait-for"), TEXT1)?,
            igc_literal(dc, &self.rows[3], player, sid("igc-wait"), FLOAT1)?,
            igc_literal(dc, &self.rows[10], cam, sid("igc-wait"), FLOAT1)?,
            igc_literal(dc, &self.rows[13], vox, sid("igc-wait"), FLOAT1)?,
        ) else { return Ok(None); };
        let token = |at| dc.mem.cstr(dc.mem.u32(at)?);
        if token(player_guard + 4)? != "explosion-under-deck"
            || dc.mem.u32(replay + 4)? != 1.0f32.to_bits()
            || dc.mem.u32(camera_tail + 4)? != 2.0f32.to_bits()
            || dc.mem.u32(voice_tail + 4)? != 4.0f32.to_bits()
        { return Ok(None); }
        let mut reactions = [0; 2];
        for (i, row) in [2, 4].into_iter().enumerate() {
            let Some(args) = igc_literal(dc, &self.rows[row], player, sid("play-animation"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500, 0x0c060300,
                  0x0a060600, 0x0c070400, 0x0a070700, 0x0c080000, 0x16400400,
                  0x16410500, 0x16420600, 0x16430700, 0x16440800, 0x1c030305])?
                else { return Ok(None); };
            if token(args + 4)? != "player" || token(args + 8)? != SINKING_HERO_CLIP
                || dc.mem.u32(args + 12)? != 1.0f32.to_bits()
                || dc.mem.u32(args + 16)? != 0.2f32.to_bits()
            { return Ok(None); }
            let IgcRowKind::Script(lambda) = self.rows[row].kind else { return Ok(None); };
            reactions[i] = lambda;
        }
        if dc.mem.u32(mode + 4)? != sid("walk")
            || dc.mem.u32(before + 4)? != 0.5f32.to_bits()
            || dc.mem.u32(after + 4)? != 0.5f32.to_bits()
            || token(shake + 4)? != "grenade-shake" || dc.mem.u32(shake + 8)? != 1.0f32.to_bits()
            || token(sound + 4)? != "explo-undr-deck"
            || token(sound + 8)? != "dive-boat-wheelhouse-particle-rig-1"
            || token(sound + 12)? != "root" || dc.mem.u32(sound + 16)? != (-1.0f32).to_bits()
            || token(signal + 4)? != "explosion-under-deck" || token(guard + 4)? != "explosion-under-deck"
            || dc.mem.u32(start + 4)? != sid("dive-boat-oh-no")
        { return Ok(None); }
        let Some(child) = catalog.get(sid("dive-boat-oh-no")) else { return Ok(None); };
        if child.flags != 3 || child.scene != self.scene || child.gate_update.is_some()
            || child.rows.len() != 2 || !child.tracks.iter().map(|t| t.id).eq([vox])
        { return Ok(None); }
        let voices = [("elena", "vox-PAN14_ELN_01"), ("player", "vox-PAN14_DRK_01")];
        for (row, (speaker, clip)) in child.rows.iter().zip(voices) {
            let Some(args) = igc_literal(dc, row, vox, sid("igc-say"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500,
                  0x16400400, 0x16410500, 0x1c030302])? else { return Ok(None); };
            if token(args + 4)? != speaker || token(args + 8)? != clip { return Ok(None); }
        }
        let (IgcRowKind::Script(walk), IgcRowKind::Script(shake), IgcRowKind::Script(sound)) =
            (self.rows[0].kind.clone(), self.rows[6].kind.clone(), self.rows[7].kind.clone())
            else { return Ok(None); };
        Ok(Some(SinkingEffectsLane { walk, shake, sound, waits: [0.5, 0.5], reactions, reaction_interval: 1.,
            dialogue: BoardingDialogue { delay: 0., lines: voices.map(|(a,b)| (sid(a), sid(b))) },
            camera_tail_wait: 2., voice_tail_wait: 4., }))
    }

    /// The environmental prop responses are a separate original lane.
    /// Attest the neighbouring requests, but do not dispatch its unavailable
    /// haptic output or cover-graph mutation as fake animation operations.
    pub(crate) fn verified_rescue_props(&self, dc: &Dc) -> Result<Option<[RescuePropEvent; 4]>> {
        if self.verified_rescue_opening(dc)?.is_none() { return Ok(None); }
        let track = sid("rpg");
        let mut cues = [RescuePropEvent { delay: 0., actor: 0, lambda: 0 }; 4];
        for (i, (wait, event_row, delay, actor, event)) in [
            (29, 31, 7.25_f32, "crane-1", "rpg-hit-collapse"),
            (33, 34, 2., "dive-boat-cratestack-1", "trigger-break"),
            (36, 37, 8.5, "dive-boat-cratestack-2", "trigger-break"),
            (39, 41, 0.5, "crane-2", "rpg-hit-damaged"),
        ].into_iter().enumerate() {
            let Some(args) = igc_literal(dc, &self.rows[wait], track, sid("igc-wait"),
                &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301])? else { return Ok(None); };
            if dc.mem.u32(args + 4)? != delay.to_bits() { return Ok(None); }
            if [0, 3].contains(&i) {
                let Some(rumble) = igc_literal(dc, &self.rows[event_row - 1], track, sid("start-rumble"),
                    &[0x0c040100, 0x09040400, 0x15040400, 0x16400400, 0x1c030301])?
                else { return Ok(None); };
                if dc.mem.u32(rumble + 4)? != 0xf40d_57de { return Ok(None); }
            }
            let row = &self.rows[event_row];
            let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
            if !row.declared_locally || row.track.id != track || !verified_event_row(dc, lambda, event, actor)? {
                return Ok(None);
            }
            let Some(notify) = igc_literal(dc, &self.rows[event_row + 1], track, sid("notfiy-moved-cover-edges"),
                &[0x0c040100, 0x0b040400, 0x16400400, 0x1c030301])? else { return Ok(None); };
            if dc.mem.cstr(dc.mem.u32(notify + 4)?)? != actor { return Ok(None); }
            cues[i] = RescuePropEvent { delay, actor: sid(actor), lambda };
        }
        Ok(Some(cues))
    }

    fn verified_boat_motion(&self, dc: &Dc, index: usize, native: &str, motion: &str) -> Result<Option<OpeningMotion>> {
        let Some((boat, receiver)) = self.attack_boat() else { return Ok(None); };
        let Some(row) = self.rows.get(index) else { return Ok(None) };
        if !row.declared_locally || row.track.id != sid("pirate-boat") || self.tracks.first() != Some(&row.track) {
            return Ok(None);
        }
        Self::verified_located_motion(dc, row, native, receiver, &format!("pirate-boat-{boat}-{motion}"))
    }

    /// Attest the actual ordered, locally declared original rows. The
    /// two prefixes are separate and there are seven declared track
    /// names (six directly scheduled here, vox-1 reached elsewhere).
    pub(crate) fn verified_rescue_opening(&self, dc: &Dc) -> Result<Option<RescueOpening>> {
        if self.id != sid("dive-boat-sullivan-rescue") || self.scene != "dive-boat"
            || self.flags != 1 || self.rows.len() != 47 || self.gate_update.is_some()
            || !self.tracks.iter().map(|t| t.id).eq(["boat-30cal", "seaplane", "timer", "rpg",
                "vox-1", "vox-2", "vox-3"].map(sid))
            || !self.rows[0..5].iter().zip(["boat-30cal", "boat-30cal", "boat-30cal", "seaplane", "seaplane"])
                .all(|(row, name)| row.declared_locally && row.track.id == sid(name))
        {
            return Ok(None);
        }
        let motion = |index, native, actor, clip| Self::verified_located_motion(
            dc, &self.rows[index], native, actor, clip,
        );
        let (Some(enter), Some(idle), Some(exit), Some(flyby)) = (
            motion(0, "igc-play-animation", "pirate-boat-d-1", "pirate-boat-d-enter")?,
            motion(1, "igc-play-animation", "pirate-boat-d-1", "pirate-boat-d-idle")?,
            motion(2, "play-animation", "pirate-boat-d-1", "pirate-boat-d-exit")?,
            motion(4, "play-animation", "seaplane-1", "seaplane-flyby")?,
        ) else { return Ok(None); };
        let IgcRowKind::Script(wait) = self.rows[3].kind else { return Ok(None); };
        let (args, words) = crate::script::lambda_code(dc, wait)?;
        if words != [0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300, 0x15030300,
            0x0c040100, 0x0a040400, 0x16400400, 0x1c030301, 0x00030300]
            || dc.mem.u32(args)? != sid("igc-wait")
        {
            return Ok(None);
        }
        let flyby_delay = f32::from_bits(dc.mem.u32(args + 4)?);
        if flyby_delay != 6.7 { return Ok(None); }
        Ok(Some(RescueOpening { hull: [enter, idle, exit], flyby, flyby_delay }))
    }

    /// The first command of the independent rescue timer lane. This
    /// authorizes its directed event, not any later rescue command.
    pub(crate) fn verified_rescue_go_attack(&self, dc: &Dc) -> Result<Option<TimerEvent>> {
        if self.verified_rescue_opening(dc)?.is_none() { return Ok(None); }
        let [wait, event] = &self.rows[12..14] else { return Ok(None); };
        if ![wait, event].into_iter().all(|row| row.declared_locally && row.track.id == sid("timer")) {
            return Ok(None);
        }
        let Some(args) = igc_literal(dc, wait, sid("timer"), sid("igc-wait"),
            &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301])?
        else { return Ok(None); };
        let IgcRowKind::Script(lambda) = event.kind else { return Ok(None); };
        if dc.mem.u32(args + 4)? != 3_f32.to_bits()
            || !verified_event_row(dc, lambda, "go-attack", "pirate-boat-d-1")?
        { return Ok(None); }
        Ok(Some(TimerEvent { delay: 3., lambda }))
    }

    /// The one-action child at the next timer receipt. Its own original
    /// lambda enters the voice/music service; no cue-complete receipt is
    /// consumed by the parent at this point.
    pub(crate) fn verified_rescue_stinger(&self, dc: &Dc, catalogue: &IgcCatalog) -> Result<Option<TimerEvent>> {
        if self.verified_rescue_go_attack(dc)?.is_none() { return Ok(None); }
        let Some(child) = catalogue.get(sid("dive-boat-rescue-music-stinger")) else { return Ok(None); };
        let [row] = child.rows.as_slice() else { return Ok(None); };
        if child.scene != self.scene || child.flags != 1 || child.gate_update.is_some()
            || !child.tracks.iter().map(|track| track.id).eq([sid("music")])
        { return Ok(None); }
        let (Some(wait), Some(activation), Some(arguments)) = (
            igc_literal(dc, &self.rows[14], sid("timer"), sid("igc-wait"),
                &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301])?,
            igc_literal(dc, &self.rows[15], sid("timer"), sid("igc-activate"),
                &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301])?,
            igc_literal(dc, row, sid("music"), sid("play-music-stinger"),
                &[0x0c040100, 0x0b040400, 0x16400400, 0x1c030301])?,
        ) else { return Ok(None); };
        let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
        if dc.mem.u32(wait + 4)? != 23.5_f32.to_bits()
            || dc.mem.u32(activation + 4)? != child.id
            || dc.mem.cstr(dc.mem.u32(arguments + 4)?)? != "*music-playlist-dive-boat-plane*"
        { return Ok(None); }
        Ok(Some(TimerEvent { delay: 23.5, lambda }))
    }

    /// Read the independent late timer rows and its own terminal
    /// igc-deactivate. This does not authorize generic cue completion.
    pub(crate) fn verified_rescue_timer_tail(&self, dc: &Dc) -> Result<Option<RescueTimerTail>> {
        if self.verified_rescue_go_attack(dc)?.is_none() { return Ok(None); }
        let timer = sid("timer");
        let mut tail = RescueTimerTail { waits: [0.; 4], lambdas: [0; 8], deactivate: 0 };
        for (i, (row, delay)) in [(16, 8_f32), (20, 1.), (22, 1.2), (24, 0.6)].into_iter().enumerate() {
            let Some(args) = igc_literal(dc, &self.rows[row], timer, sid("igc-wait"),
                &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301])?
            else { return Ok(None); };
            if dc.mem.u32(args + 4)? != delay.to_bits() { return Ok(None); }
            tail.waits[i] = delay;
        }
        let Some(args) = igc_literal(dc, &self.rows[17], timer, sid("set-walk-mode"),
            &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301])?
        else { return Ok(None); };
        if dc.mem.u32(args + 4)? != sid("walk") { return Ok(None); }
        for (row, event, receiver) in [(18, "disable-all-controls", "player"),
            (21, "jump-off", "pirate-boat-d-1"), (27, "enable-all-controls", "player")]
        {
            let row = &self.rows[row];
            let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
            if !row.declared_locally || row.track.id != timer || !verified_event_row(dc, lambda, event, receiver)? {
                return Ok(None);
            }
        }
        for (row, marker, blend) in [(19, "cam_igc_plane-1", 0_f32), (23, "cam_igc_plane-3", 1.)] {
            let Some(args) = igc_literal(dc, &self.rows[row], timer, sid("camera-enable"),
                &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500, 0x0c060300, 0x0a060600, 0x0c070900,
                    0x16400400, 0x16410500, 0x16420600, 0x16430700, 0x1c030304])?
            else { return Ok(None); };
            if dc.mem.cstr(dc.mem.u32(args + 4)?)? != marker
                || dc.mem.cstr(dc.mem.u32(args + 8)?)? != "fixed" || dc.mem.u32(args + 12)? != blend.to_bits()
            { return Ok(None); }
        }
        for (row, marker) in [(25, "cam_igc_plane-1"), (26, "cam_igc_plane-3")] {
            let Some(args) = igc_literal(dc, &self.rows[row], timer, sid("camera-disable"),
                &[0x0c040100, 0x0b040400, 0x16400400, 0x1c030301])?
            else { return Ok(None); };
            if dc.mem.cstr(dc.mem.u32(args + 4)?)? != marker { return Ok(None); }
        }
        for (i, row) in [17, 18, 19, 21, 23, 25, 26, 27].into_iter().enumerate() {
            let IgcRowKind::Script(lambda) = self.rows[row].kind else { return Ok(None); };
            tail.lambdas[i] = lambda;
        }
        let Some(terminal) = igc_literal(dc, &self.rows[28], timer, sid("igc-deactivate"),
            &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301])?
        else { return Ok(None); };
        if dc.mem.u32(terminal + 4)? != self.id { return Ok(None); }
        let IgcRowKind::Script(lambda) = self.rows[28].kind else { return Ok(None); };
        tail.deactivate = lambda;
        Ok(Some(tail))
    }

    fn verified_located_motion(dc: &Dc, row: &IgcRow, native: &str, receiver: &str,
        expected_clip: &str) -> Result<Option<OpeningMotion>>
    {
        let IgcRowKind::Script(lambda) = row.kind else { return Ok(None) };
        let code = dc.mem.u32(lambda)?;
        let static_data = dc.mem.u32(lambda + 4)?;
        const SHAPE: [u32; 28] = [
            0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300, 0x15030300,
            0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500, 0x0c060300, 0x0a060600,
            0x0c070400, 0x0a070700, 0x0c080000, 0x0c090500, 0x09090900, 0x15090900,
            0x0c0a0600, 0x0b0a0a00, 0x16400a00, 0x1c090901, 0x16400400, 0x16410500,
            0x16420600, 0x16430700, 0x16440800, 0x16450900,
        ];
        for (i, word) in SHAPE.into_iter().chain([0x1c030306, 0x00030300]).enumerate() {
            if dc.mem.u32(code + i as u32 * 4)? != word { return Ok(None); }
        }
        let word = |index: u32| dc.mem.u32(static_data + 4 * index);
        if word(0)? != sid(native) || word(3)? != 1_f32.to_bits()
            || word(4)? != 0 || word(5)? != sid("get-spawner-locator") {
            return Ok(None);
        }
        let (actor, clip, locator) = (
            dc.mem.cstr(word(1)?)?, dc.mem.cstr(word(2)?)?, dc.mem.cstr(word(6)?)?,
        );
        if actor != receiver || clip != expected_clip
            || locator != "position-dive-boat-1" {
            return Ok(None);
        }
        Ok(Some(OpeningMotion { actor: sid(&actor), clip: sid(&clip), locator: sid(&locator) }))
    }

    /// The three stock Dive Boat covers are one locally declared lane and
    /// three immediate native calls, no wait or animation request. The
    /// separate restore cue has additional operations and is not admitted.
    pub(crate) fn verified_elena_controls(&self, dc: &Dc) -> Result<Option<[u32; 3]>> {
        if !matches!(self.name.as_str(), "dive-boat-elena-takes-cover-1"
            | "dive-boat-elena-takes-cover-2" | "dive-boat-elena-takes-cover-3")
            || self.id != sid(&self.name) || self.scene != "dive-boat"
            || self.flags != 1 || self.tracks.len() != 1 || self.rows.len() != 3
            || self.tracks[0].id != sid("elena") || self.gate_update.is_some()
        {
            return Ok(None);
        }
        const BODY: [u32; 13] = [
            0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300,
            0x15030300, 0x0c040100, 0x09040400, 0x0c050000,
            0x16400400, 0x16410500, 0x1c030302, 0x00030300,
        ];
        let mut result = [0; 3];
        for ((row, slot), (native, value)) in self.rows.iter().zip(&mut result)
            .zip([("npc-remove-skill", 17), ("npc-remove-skill", 18), ("npc-set-fighting-mode", 0)])
        {
            if !row.declared_locally || row.track != self.tracks[0] { return Ok(None); }
            let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
            let (statics, words) = crate::script::lambda_code(dc, lambda)?;
            let mut expected = BODY;
            expected[8] |= value << 8;
            if words.as_slice() != expected || dc.mem.u32(statics)? != sid(native)
                || dc.mem.u32(statics + 4)? != sid("elena") {
                return Ok(None);
            }
            *slot = lambda;
        }
        Ok(Some(result))
    }

    /// Original independent restore lane: skill 19, the native rear
    /// marker's XYZ and radius 4.0. Never replace it with a "takes cover"
    /// branch or pretend granting a skill computed a navigation path.
    pub(crate) fn verified_elena_restore(&self, dc: &Dc) -> Result<Option<[u32; 3]>> {
        if self.name != "dive-boat-elena-skills-restored" || self.id != sid(&self.name)
            || self.scene != "dive-boat" || self.flags != 1 || self.rows.len() != 3
            || self.gate_update.is_some() || !self.tracks.iter().map(|t| t.id).eq([sid("elena")])
        { return Ok(None); }
        const HEAD: [u32; 8] = [0x16004000, 0x16014100, 0x16024200, 0x0c030000,
            0x09030300, 0x15030300, 0x0c040100, 0x09040400];
        const END: [u32; 4] = [0x16400400, 0x16410500, 0x1c030302, 0x00030300];
        let mut result = [0; 3];
        for (index, (row, out)) in self.rows.iter().zip(&mut result).enumerate() {
            if !row.declared_locally || row.track != self.tracks[0] { return Ok(None); }
            let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
            let (statics, code) = crate::script::lambda_code(dc, lambda)?;
            let (native, middle, stat3): (&str, &[u32], Option<u32>) = match index {
                0 => ("npc-add-skill", &[0x0c051300], None),
                1 => ("npc-set-zone-center", &[0x0c050200, 0x09050500], Some(sid("position-rear-1"))),
                _ => ("npc-set-zone-radius", &[0x0c050200, 0x0a050500], Some(4f32.to_bits())),
            };
            if !code.iter().eq(HEAD.iter().chain(middle).chain(&END))
                || dc.mem.u32(statics)? != sid(native) || dc.mem.u32(statics + 4)? != sid("elena")
                || (stat3.is_some() && Some(dc.mem.u32(statics + 8)?) != stat3)
            { return Ok(None); }
            *out = lambda;
        }
        Ok(Some(result))
    }

    pub(crate) fn verified_drake_sully_question(&self, dc: &Dc) -> Result<Option<(u32, u32)>> {
        if self.name != "dive-boat-drake-where-is-sully" || self.id != sid(&self.name)
            || self.scene != "dive-boat" || self.rows.len() != 1 || self.gate_update.is_some()
            || !self.tracks.iter().map(|t| t.id).eq([sid("vox")])
        { return Ok(None); }
        let row = &self.rows[0];
        if !row.declared_locally || row.track != self.tracks[0] { return Ok(None); }
        let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
        let (statics, code) = crate::script::lambda_code(dc, lambda)?;
        if code != [0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300, 0x15030300,
            0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500,
            0x16400400, 0x16410500, 0x1c030302, 0x00030300]
            || dc.mem.u32(statics)? != sid("igc-say")
            || dc.mem.cstr(dc.mem.u32(statics + 4)?)? != "player"
            || dc.mem.cstr(dc.mem.u32(statics + 8)?)? != "vox-PAN07_DRK_01"
        { return Ok(None); }
        Ok(Some((sid("player"), sid("vox-PAN07_DRK_01"))))
    }

    /// Main track from the first Jungle task-manager IGC. Walk/running
    /// control is a different track; a voice request cannot complete it.
    pub(crate) fn verified_jungle_intro_voice(&self, dc: &Dc) -> Result<Option<IntroVoice>> {
        if self.name != "jungle-a-0-intro" || self.id != sid("jungle-a-0-intro")
            || self.scene != "jungle" || self.flags != 1 || self.rows.len() != 5
            || !self.tracks.iter().map(|t| t.id).eq([sid("main"), sid("walk")]) {
            return Ok(None);
        }
        const PREFIX: [u32; 6] = [0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300, 0x15030300];
        let exact = |index: usize, tail: &[u32], native: &str| -> Result<Option<u32>> {
            let row = &self.rows[index];
            let track = usize::from(index < 3);
            if !row.declared_locally || self.tracks[track] != row.track { return Ok(None); }
            let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
            let (statics, words) = crate::script::lambda_code(dc, lambda)?;
            Ok((words.iter().eq(PREFIX.iter().chain(tail).chain(&[0x00030300]))
                && dc.mem.u32(statics)? == sid(native)).then_some(statics))
        };
        let wait = &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301];
        let mode = &[0x0c040100, 0x09040400, 0x16400400, 0x1c030301];
        let speak = &[0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500, 0x16400400, 0x16410500, 0x1c030302];
        let (Some(walk), Some(walk_wait), Some(run), Some(voice_wait), Some(voice)) =
            (exact(0, mode, "set-walk-mode")?, exact(1, wait, "igc-wait")?,
             exact(2, mode, "set-walk-mode")?, exact(3, wait, "igc-wait")?, exact(4, speak, "igc-say")?)
        else { return Ok(None); };
        let delay = f32::from_bits(dc.mem.u32(voice_wait + 4)?);
        let speaker = dc.mem.cstr(dc.mem.u32(voice + 4)?)?;
        let cue = dc.mem.cstr(dc.mem.u32(voice + 8)?)?;
        if dc.mem.u32(walk + 4)? != sid("walk") || dc.mem.u32(run + 4)? != sid("run")
            || dc.mem.u32(walk_wait + 4)? != 5f32.to_bits() || delay != 0.3
            || speaker != "player" || cue != "vox-JNG02_DRK_01" {
            return Ok(None);
        }
        Ok(Some(IntroVoice { delay, speaker: sid(&speaker), cue: sid(&cue) }))
    }

    /// Retail hull timer lane, separate from the animation lane.
    /// igc-wait (0x4e09a8 -> 0x4e01c8) queues a wakeup at cue time plus
    /// the argument; 0x4e0f90 resumes at equality. The next original
    /// lambda sends the literal event/receiver pair, not a completion.
    pub(crate) fn verified_timer_event(&self, dc: &Dc) -> Result<Option<TimerEvent>> {
        let Some((boat, receiver)) = self.attack_boat() else { return Ok(None); };
        if self.tracks.get(1).is_none_or(|track| track.id != sid("timer")) { return Ok(None); }
        let mut rows = self.rows.iter().filter(|row| row.track.id == sid("timer"));
        let (wait, send) = if boat == "b" { (None, rows.next()) } else { (rows.next(), rows.next()) };
        let Some(send) = send.filter(|_| rows.next().is_none()) else { return Ok(None); };
        const PREFIX: [u32; 6] = [0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300, 0x15030300];
        let exact = |row: &IgcRow, tail: &[u32], native: u32| -> Result<Option<u32>> {
            if !row.declared_locally { return Ok(None); }
            let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
            let code = dc.mem.u32(lambda)?;
            let args = dc.mem.u32(lambda + 4)?;
            for (i, word) in PREFIX.iter().chain(tail).chain(&[0x00030300]).enumerate() {
                if dc.mem.u32(code + 4 * i as u32)? != *word { return Ok(None); }
            }
            Ok((dc.mem.u32(args)? == native).then_some(args))
        };
        let delay = if let Some(wait) = wait {
            let Some(w) = exact(wait, &[0x0c040100, 0x0a040400, 0x16400400, 0x1c030301], sid("igc-wait"))?
            else { return Ok(None); };
            f32::from_bits(dc.mem.u32(w + 4)?)
        } else {
            // B1's timer track starts immediately with send-event,
            // it does not inherit the A1 cue's separate 6-second wait.
            0.
        };
        let IgcRowKind::Script(lambda) = send.kind else { return Ok(None); };
        if !send.declared_locally { return Ok(None); }
        let (seconds, event) = match boat {
            "a" => (6., "attack-cmd"),
            "b" => (0., "attack-cmd"),
            "c" => (12., "board-cmd"),
            "e" => (10.5, "board-cmd"),
            "f" => (11., "board-cmd"),
            _ => return Ok(None),
        };
        if delay != seconds || !verified_event_row(dc, lambda, event, receiver)? {
            return Ok(None);
        }
        Ok(Some(TimerEvent { delay, lambda }))
    }

}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BoardingDialogue {
    pub delay: f32,
    pub lines: [(u32, u32); 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IntroVoice {
    pub delay: f32,
    pub speaker: u32,
    pub cue: u32,
}

fn igc_literal(dc: &Dc, row: &IgcRow, track: u32, native: u32, tail: &[u32]) -> Result<Option<u32>> {
    const HEAD: [u32; 6] = [
        0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300, 0x15030300,
    ];
    if !row.declared_locally || row.track.id != track { return Ok(None); }
    let IgcRowKind::Script(lambda) = row.kind else { return Ok(None); };
    let (statics, code) = crate::script::lambda_code(dc, lambda)?;
    Ok((code.iter().eq(HEAD.iter().chain(tail).chain(&[0x00030300]))
        && dc.mem.u32(statics)? == native).then_some(statics))
}

fn verified_event_row(dc: &Dc, lambda: u32, event: &str, receiver: &str) -> Result<bool> {
    const CODE: [u32; 14] = [
        0x16004000, 0x16014100, 0x16024200, 0x0c030000, 0x09030300, 0x15030300,
        0x0c040100, 0x0b040400, 0x0c050200, 0x0b050500,
        0x16400400, 0x16410500, 0x1c030302, 0x00030300,
    ];
    let (args, words) = crate::script::lambda_code(dc, lambda)?;
    Ok(words.as_slice() == CODE && dc.mem.u32(args)? == sid("send-event")
        && dc.mem.cstr(dc.mem.u32(args + 4)?)? == event
        && dc.mem.cstr(dc.mem.u32(args + 8)?)? == receiver)
}

#[derive(Clone, Debug)]
pub struct IgcRow {
    pub track: Token,
    pub declared_locally: bool,
    pub kind: IgcRowKind,
}

#[derive(Clone, Debug)]
pub enum IgcRowKind {
    Script(u32),
    Label(Token),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct IgcCatalog(Vec<IgcDefinition>);

impl IgcCatalog {
    pub(crate) fn read(module: &Module, dc: &Dc) -> Result<Self> {
        let mem = &dc.mem;
        let within = |address: u32, size: u32| -> Result<()> {
            ensure!(
                address
                    .checked_sub(module.base)
                    .and_then(|off| off.checked_add(size))
                    .is_some_and(|end| end <= module.len),
                "UC1 IGC address outside its source module"
            );
            Ok(())
        };
        let mut definitions = Vec::with_capacity(module.entries.len());
        let mut names = HashSet::new();
        for &(id, address) in &module.entries {
            if mem.type_of(address)? != IGC_TYPE {
                // Several files also export non-cue controller data.
                continue;
            }
            let tag = address.checked_sub(4).context("missing UC1 IGC tag")?;
            within(tag, 36)?;
            ensure!(
                mem.u32(tag)? == IGC_CLASS,
                "unexpected UC1 IGC export class"
            );
            ensure!(
                names.insert(id) && mem.u32(address)? == id,
                "invalid UC1 IGC export id"
            );
            let name_pointer = mem.u32(address + 4)?;
            let scene_pointer = mem.u32(address + 8)?;
            within(name_pointer, 1)?;
            within(scene_pointer, 1)?;
            let name = mem.cstr(name_pointer)?;
            let scene = mem.cstr(scene_pointer)?;
            ensure!(sid(&name) == id, "invalid UC1 IGC export name");
            let flags = mem.u32(address + 12)?;
            let track_count = mem.u32(address + 16)?;
            let track_table = mem.u32(address + 20)?;
            let row_count = mem.u32(address + 24)?;
            let row_table = mem.u32(address + 28)?;
            ensure!(
                track_count <= MAX_WORDS && row_count <= MAX_COMMANDS,
                "UC1 IGC track/row count"
            );
            let track_token = |at: u32| -> Result<Token> {
                let id = mem.u32(at)?;
                let pointer = mem.u32(at + 4)?;
                within(pointer, 1)?;
                let text = mem.cstr(pointer)?;
                ensure!(sid(&text) == id, "UC1 IGC track identifier mismatch");
                Ok(Token { id, text })
            };
            if track_count > 0 {
                within(track_table, track_count * 8)?;
            }
            let tracks = (0..track_count)
                .map(|i| track_token(track_table + i * 8))
                .collect::<Result<Vec<_>>>()?;
            if row_count > 0 {
                within(row_table, row_count * 20)?;
            }
            let mut rows = Vec::with_capacity(row_count as usize);
            for i in 0..row_count {
                let at = row_table + i * 20;
                let track = track_token(at)?;
                let declared_locally = tracks.iter().any(|decl| decl.id == track.id);
                let program = mem.u32(at + 8)?;
                let kind = if program != 0 {
                    let tag = program.checked_sub(4).context("missing UC1 IGC program")?;
                    within(tag, 16)?;
                    ensure!(
                        mem.type_of(program)? == TYPE_SCRIPT_LAMBDA
                            && mem.u32(at + 12)? == 0
                            && mem.u32(at + 16)? == 0,
                        "unrecognized UC1 IGC script row layout"
                    );
                    within(mem.u32(program)?, 4)?;
                    within(mem.u32(program + 4)?, 4)?;
                    IgcRowKind::Script(program)
                } else {
                    // UC1 named track entry (e.g. "begin" or "loop").
                    // igc-play-track 0x4df630 can request a label rather
                    // than starting the track at its first program.
                    IgcRowKind::Label(track_token(at + 12)?)
                };
                rows.push(IgcRow {
                    track,
                    declared_locally,
                    kind,
                });
            }
            let gate_update = stock_gate_update(dc, address, &name)?;
            let mut definition = IgcDefinition {
                id,
                name,
                scene,
                flags,
                tracks,
                rows,
                gate_update,
                swim_failure_verified: false,
            };
            definition.swim_failure_verified = definition.verified_swim_failure(dc).unwrap_or(false);
            definitions.push(definition);
        }
        Ok(Self(definitions))
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    pub(crate) fn get(&self, id: u32) -> Option<&IgcDefinition> {
        let mut matches = self.0.iter().filter(|definition| definition.id == id);
        let first = matches.next()?;
        // Stock contains one duplicated cue id. Without its level owner,
        // do not arbitrarily pick whichever module loaded last.
        matches.next().is_none().then_some(first)
    }
}

/// 0x519990..0x519a6c reads these flags from the original
/// 0x70-byte spawner, separately from its generation-checked actor.
pub(crate) const GROUP_SPAWN_BLOCKED: u32 = 0x003c_0000;

/// Original two multiply-with-carry halves at 0x6add40, initialized
/// by the game at 0x4e8e8. Only reconstructed encounter paths consume
/// this stream; it does not imply a bit-identical whole-game RNG trace.
#[derive(Clone, Copy)]
pub(crate) struct GroupRandom(u32, u32, u64);

impl Default for GroupRandom {
    fn default() -> Self { Self(0x159a_55e5, 0x1f12_3bb5, 1) }
}

impl GroupRandom {
    pub fn draw(&mut self) -> u32 {
        self.0 = (self.0 & 0xffff) * 0x9069 + (self.0 >> 16);
        self.1 = (self.1 & 0xffff) * 18_000 + (self.1 >> 16);
        (self.0 << 16) | (self.1 & 0xffff)
    }

    /// The adjacent native float entry 6adca0 advances the same MWC
    /// words as draw(), plus its own 64-bit accumulator. Do not give
    /// projectile spread a private RNG or use a 24-bit u32 shortcut.
    pub(crate) fn unit_float(&mut self) -> f32 {
        let word=u64::from(self.draw());
        let mixed=self.2.wrapping_add(word).wrapping_mul(0x2e91_daf6_598a_c4a5);
        self.2=mixed % 0xffff_ffff_ffff_fc01;
        self.2 as u32 as f32 * f32::from_bits(0x2f80_0000)
    }
}

#[test]
fn uc1_shared_mwc_and_float_words_match_native_sequence() {
    let mut mixed=GroupRandom::default();
    assert_eq!(mixed.unit_float().to_bits(),0x3f3d_5eae);
    assert_eq!(mixed.unit_float().to_bits(),0x3e88_de85);
    assert_eq!(mixed.unit_float().to_bits(),0x3f3a_1c73);
    let mut integer=GroupRandom::default();
    assert_eq!([integer.draw(),integer.draw(),integer.draw()],
        [0x2087_45a2,0x77d3_1f06,0xe7e4_6900]);
    assert_eq!(mixed.draw(),integer.draw(),"both native entries advance one MWC source");
}

/// A task-owned command lane. Unsupported actions block at their retail
/// position rather than silently skipping a gate or completing the task.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cursor {
    next: usize,
    timer_start: Option<f64>,
    pub(crate) ocean_bob: bool,
    groups: Vec<(u32, Vec<u32>)>,
    limiter_regions: Vec<(u32, Vec<u32>)>,
    blocked: Option<Stop>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    EndOfCommands,
    Waiting { index: usize },
    Blocked { index: usize, reason: &'static str },
}

/// Native 0xf28caf36 on the current boat's GameObject, not a count
/// of rendered children. An unimplemented receiver is not a missing one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CrewReply {
    /// The resident weak hull independently resolved as empty/retired.
    NoReceiver,
    /// Native crew slot offsets 2844, 2856, 2868, 2880 (0x1bb1e8).
    /// None is a verified empty/stale native slot or missing component,
    /// never an unimplemented health or AI peer.
    Slots([Option<u32>; 4]),
}

impl CrewReply {
    pub fn crew_dead(self) -> bool {
        match self {
            // 519750 treats an unhandled native post as no receiver.
            Self::NoReceiver => true,
            // 1bbde0/1bc8e8/1bc92c/1bc8a8 AND the four valid
            // component+0xc bit-31 values, with empty slots contributing
            // true. 1bb318 and 519760 negate twice before the wait gate.
            Self::Slots(slots) => slots.iter().all(|bit|
                bit.is_none_or(|flags| flags & 0x8000_0000 != 0)),
        }
    }
}

pub(crate) fn uc1_first_wave_boat(actor: u32) -> bool {
    actor == sid("pirate-boat-a-1") || actor == sid("pirate-boat-b-1")
}

pub(crate) enum Dispatch<'a> {
    Play(&'a IgcDefinition),
    RescueRetired(&'a IgcDefinition),
    SinkingRetired(&'a IgcDefinition),
    Message(u32),
}

impl Cursor {
    pub(crate) fn tick(
        &mut self,
        definition: &Definition,
        world: &mut dyn crate::ss::World,
        igc: Option<&IgcCatalog>,
        mut dispatch: impl FnMut(Dispatch<'_>, &mut dyn crate::ss::World) -> bool,
    ) -> Stop {
        if let Some(stop) = self.blocked {
            return stop;
        }
        // Original start and update (0x51bedc / 0x51bdcc) repeat until
        // TakeAction returns false, then persist that same row index.
        while let Some(command) = definition.commands.get(self.next) {
            match self.action(definition.name.id, command, world, igc, &mut dispatch) {
                Ok(true) => self.next += 1,
                Ok(false) => return Stop::Waiting { index: self.next },
                Err(reason) => {
                    let stop = Stop::Blocked {
                        index: self.next,
                        reason,
                    };
                    self.blocked = Some(stop);
                    return stop;
                }
            }
        }
        Stop::EndOfCommands
    }

    fn action(
        &mut self,
        encounter: u32,
        command: &Command,
        world: &mut dyn crate::ss::World,
        igc: Option<&IgcCatalog>,
        dispatch: &mut impl FnMut(Dispatch<'_>, &mut dyn crate::ss::World) -> bool,
    ) -> Result<bool, &'static str> {
        match (command.action.text.as_str(), command.args.as_slice()) {
            // TakeAction 0x51b18c appends a named group. Member lookup
            // selects the first matching group, preserves registration order
            // and returns success without inserting an already present id.
            ("create-group", [name]) => self.groups.push((name.id, Vec::new())),
            ("add-to-group", [group, actor]) => {
                let Some((_, members)) = self.groups.iter_mut().find(|(id, _)| *id == group.id)
                else {
                    return Err("unknown encounter group");
                };
                if !members.contains(&actor.id) {
                    // Original capacity check at 0x51b908.
                    if members.len() == 64 {
                        return Err("encounter group is full");
                    }
                    members.push(actor.id);
                }
            }
            // 0x51ad94 -> 0x51b520 / 0x51b748 stores an ordered
            // type-1 exclusion under this spawner (64 actors, 8 each).
            // It is a deferred eligibility predicate, not an NPC boundary:
            // 0x519920 reads it only when selecting a member from a group.
            ("spawner-control", [actor, operation, region])
                if operation.text == "add-limiter-region" =>
            {
                if let Some((_, regions)) = self
                    .limiter_regions
                    .iter_mut()
                    .find(|(id, _)| *id == actor.id)
                {
                    if regions.len() == 8 {
                        return Err("encounter spawner exclusion table is full");
                    }
                    regions.push(region.id);
                } else {
                    if self.limiter_regions.len() == 64 {
                        return Err("encounter spawner table is full");
                    }
                    self.limiter_regions.push((actor.id, vec![region.id]));
                }
            }
            // 0x51b68c removes only the first matching type-1 exclusion
            // and moves the last entry to its slot.
            ("spawner-control", [actor, operation, region])
                if operation.text == "remove-limiter-region" =>
            {
                if let Some((_, regions)) = self
                    .limiter_regions
                    .iter_mut()
                    .find(|(id, _)| *id == actor.id)
                    && let Some(i) = regions.iter().position(|&id| id == region.id)
                {
                    regions.swap_remove(i);
                }
            }
            // 0x51a718..0x51a934: build the candidate table in
            // registration order and take one modulo draw. The no-member
            // path logs then consumes the authored row without a draw.
            ("spawn", [from, group, count, one])
                if from.text == "from-group" && count.text == "exactly" && one.text == "1"
                    && (matches!(group.text.as_str(), "swimmers-boat-c-a" | "swimmers-boat-c-b")
                        || (encounter == sid("*dive-boat-encounter-second-wave*")
                            && matches!(group.text.as_str(), "swimmers-boat-e-a" | "swimmers-boat-e-b"
                                | "swimmers-boat-f-a" | "swimmers-boat-f-b"))) =>
            {
                let Some((_, members)) = self.groups.iter().find(|(id, _)| *id == group.id)
                else { return Err("unknown encounter spawn group"); };
                if members.len() != 3 { return Err("unsupported UC1 swimmer group layout"); }
                let mut eligible = [0; 3];
                let mut count = 0usize;
                for &member in members {
                    let regions = self.limiter_regions.iter().find(|(id, _)| *id == member)
                        .map_or(&[][..], |(_, regions)| regions.as_slice());
                    let Some(can_spawn) = world.uc1_encounter_spawnable(member, regions) else {
                        // Assets/regions can become ready later. Do not
                        // silently select from a partially resolved table.
                        return Ok(false);
                    };
                    if can_spawn {
                        eligible[count] = member;
                        count += 1;
                    }
                }
                if count != 0 {
                    let Some(roll) = world.uc1_encounter_draw() else {
                        return Err("UC1 encounter random stream unavailable");
                    };
                    let actor = eligible[roll as usize % count];
                    let _ = world.spawn(actor);
                }
            }
            // 51bacc leases the camera byte to this encounter's process.
            // It is unrelated to water movement and has no effect on
            // unsupported camera instructions or other encounter definitions.
            ("camera", [mode, flag]) if encounter == crate::dc::sid("*dive-boat-encounter-common*")
                && mode.text == "ocean-bob" && flag.text == "enable" =>
            {
                if !world.uc1_ocean_camera_supported() { return Err("retail camera ocean-bob host unavailable"); }
                self.ocean_bob = true;
            }
            ("spawn", [actor]) if matches!(actor.text.as_str(), "pirate-boat-mist-1" | "pirate-boat-mist-2") => {
                return world.uc1_spawn_mist_boat(actor.id);
            }
            // The common lane and turret continuation both send this exact
            // event to OldPlayer: 2c37a8 -> 2c48b8 -> vtable+76 -> 2f8948
            // stores the StringId and sets a flag without starting playback.
            ("send-event", [actor, event, cue]) if (encounter == sid("*dive-boat-encounter-common*")
                || encounter == sid("*dive-boat-encounter-turret-boat*"))
                && actor.text == "player" && event.text == "enable-swim-igc"
                && cue.text == "dive-boat-swim-death" =>
            {
                let Some(def) = igc.and_then(|catalog| catalog.get(cue.id))

                else { return Err("original Dive Boat swim-failure IGC not loaded"); };
                if !def.swim_failure_verified {
                    return Err("unsupported stock swim-failure cue layout");
                }
                return Ok(world.uc1_arm_swim_igc(def.id));
            }
            // Native child receiver 61bb00 parses one textual float as a
            // virtual scene scalar and writes its live field at +908. A
            // dormant template is not the event recipient. This only
            // restores that dispatch; the choreography is independent.
            ("send-event", [object, event, value])
                if encounter == sid("*dive-boat-encounter-turret-boat*")
                    && object.id == sid("dive-turret-1") && event.id == sid("set-effective-shot-damage") =>
            {
                let value = value.text.parse::<f32>().map_err(|_| "invalid UC1 deck attachment scalar")?;
                if !value.is_finite() { return Err("invalid UC1 deck attachment scalar"); }
                return Ok(world.uc1_apply_dive_scene_scalar(object.id, event.id, value));
            }
            ("send-event", [object, event])
                if encounter == sid("*dive-boat-encounter-turret-boat*")
                    && object.id == crate::uc1_state_object::DIVE_WHEELHOUSE_ID
                    && matches!(event.text.as_str(), "smoke" | "fire1" | "fire2" | "fire3") =>
            {
                return Ok(world.uc1_wheelhouse_event(object.id, event.id));
            }
            // 51ab68 -> 51af88 resolves the live, generation-checked
            // recipient before posting the original zero-payload event.
            // Missing recipients are logged and the row is still consumed
            // (51aff4..51b00c); never carry the event into a future birth.
            ("send-event", [object, event])
                if encounter == sid("*dive-boat-encounter-turret-boat*") && event.id == sid("trigger-explode")
                    && matches!(object.text.as_str(), "dive-boat-groundplate-round-1"
                        | "dive-boat-groundplate-round-3" | "dive-boat-groundplate-1"
                        | "dive-boat-groundplate-5" | "dive-boat-groundplate-2"
                        | "dive-boat-groundplate-4" | "dive-boat-groundplate-6") =>
            {
                if !world.uc1_dive_prop_event(object.id, event.id) {
                    world.print(&format!("original sinking-deck event: unavailable receiver {}", object.text));
                }
            }
            // Retail direct spawn: 0x51a628 -> 0x519c20. The
            // 'from-group' route has additional selection/eligibility logic.
            ("spawn", [actor]) if actor.text != "from-group" => {
                let _ = world.spawn(actor.id);
                // TakeAction consumes the row even if the original spawn
                // reports failure. CrySirror has no equivalent diagnostic yet.
            }
            // 0x51b4f4 -> 0x4e65f0 activates the cue; it does not
            // wait for the clip, timer or cue to finish. A known but not
            // executable cue still blocks rather than faking activation.
            ("play-igc", [name]) => {
                let Some(cue) = igc.and_then(|catalog| catalog.get(name.id)) else {
                    return Err("retail IGC definition unavailable");
                };
                if !dispatch(Dispatch::Play(cue), world) {
                    return Err("retail IGC found; track activation is not implemented");
                }
            }
            // Retail TakeAction 0x51abc8 -> 0x51aeb4 posts a debug
            // string and always returns success; never a script wait or HUD
            // prompt. Preserve the text in the host diagnostics sink.
            ("print-debug-string", [text]) => world.print(&text.text),
            // 0x51abac uses the same raw-StringId HUD submit at 0xf5a20
            // as display-message-id. A rejected message does not stall
            // the encounter (duplicate, gating, or exhausted uses).
            ("message", [name]) => { dispatch(Dispatch::Message(name.id), world); }
            // 0x5195c8 resolves the member's resident weak link.
            // The alive branch itself tests that link plus spawner
            // flags; it does not equate a rendered actor to native AI.
            ("wait", [count, group, state])
                if count.text == "zero" && group.text == "swimmers" && state.text == "alive" =>
            {
                return self.swimmers_alive(group.id, world).map(|alive| alive == Some(0));
            }
            ("wait", [comparison, limit, group, state])
                if encounter == sid("*dive-boat-encounter-second-wave*")
                    && comparison.text == "less-than" && limit.text == "2"
                    && group.text == "swimmers" && state.text == "alive" =>
            {
                // 51a40c reads the threshold as base 10. 51a4b0
                // runs the same predicate as zero, then 51a5a8
                // accepts strictly fewer (not fewer-or-equal).
                return self.swimmers_alive(group.id, world)
                    .map(|alive| alive.is_some_and(|live| live < 2));
            }
            ("wait", [boat, condition]) if encounter == sid("*dive-boat-encounter-first-wave*")
                && condition.text == "crew-dead" && uc1_first_wave_boat(boat.id) =>
            {
                return Ok(world.uc1_encounter_crew_reply(boat.id).is_some_and(CrewReply::crew_dead));
            }
            ("wait", [kind, name]) if kind.text == "igc-complete"
                && encounter == sid("*dive-boat-encounter-turret-boat*")
                && name.id == sid("dive-boat-sullivan-rescue") =>
            {
                // 51a060 → 51a260 → 51a320 consults the definition and
                // live instance index, not elapsed time or a rendered asset.
                let Some(cue) = igc.and_then(|catalog| catalog.get(name.id)) else { return Ok(false); };
                return Ok(dispatch(Dispatch::RescueRetired(cue), world));
            }
            ("wait", [kind, name]) if kind.text == "igc-complete"
                && encounter == sid("*dive-boat-encounter-turret-boat*")
                && name.id == sid("dive-boat-boat-sinking") => {
                // A rescue receipt cannot satisfy the distinct sinking join.
                let Some(cue) = igc.and_then(|catalog| catalog.get(name.id)) else { return Ok(false); };
                return Ok(dispatch(Dispatch::SinkingRetired(cue), world));
            }
            ("wait", [kind]) if kind.text == "forever" => return Ok(false),
            ("wait", [kind, duration]) if kind.text == "timer" => {
                // 0x51a1d8 records the clock once, compares elapsed with the
                // parsed single-precision duration, and clears it on success.
                // The portable world clock is in seconds, not guest ticks.
                let seconds = duration
                    .text
                    .parse::<f32>()
                    .map_err(|_| "invalid encounter timer")?;
                if !seconds.is_finite() {
                    return Err("invalid encounter timer");
                }
                let now = world.now();
                if !now.is_finite() {
                    return Err("invalid encounter clock");
                }
                let start = *self.timer_start.get_or_insert(now);
                if now - start < f64::from(seconds) {
                    return Ok(false);
                }
                self.timer_start = None;
            }
            _ => return Err("encounter action not mapped to a host operation"),
        }
        Ok(true)
    }

    fn swimmers_alive(&self, group: u32, world: &dyn crate::ss::World)
        -> Result<Option<usize>, &'static str>
    {
        let Some((_, members)) = self.groups.iter().find(|(id, _)| *id == group)
        else { return Err("unknown encounter census group"); };
        if members.len() != 18 { return Err("unsupported UC1 swimmer census layout"); }
        let mut living = 0usize;
        for &actor in members {
            let Some(alive) = world.uc1_encounter_actor_alive(actor) else { return Ok(None); };
            living += usize::from(alive);
        }
        Ok(Some(living))
    }

}

fn token(mem: &Memory, address: u32) -> Result<Token> {
    let pointer = mem.u32(address)?;
    let id = mem.u32(address + 4)?;
    let text = mem.cstr(pointer)?;
    ensure!(sid(&text) == id, "UC1 encounter token id mismatch");
    Ok(Token { text, id })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Probe {
        time: f64,
        spawns: Vec<u32>,
        prints: Vec<String>,
        admit_opening: bool,
        motions: Vec<(u32, u32, crate::ss::Animate)>,
        player_live: bool,
        speech: Vec<(u32, u32)>,
        group_ready: bool,
        excluded: HashSet<u32>,
        group_rng: GroupRandom,
        draws: usize,
        group_alive: std::collections::HashMap<u32, bool>,
        ocean_supported: bool,
        ocean_active: bool,
        armed_swim: Vec<u32>,
        boat_crew: std::collections::HashMap<u32, CrewReply>,
        deck_live: bool,
        deck_scalar: Option<f32>,
    }

    impl crate::ss::World for Probe {
        fn now(&self) -> f64 {
            self.time
        }
        fn print(&mut self, text: &str) {
            self.prints.push(text.into());
        }
        fn level_spawned(&self, _: u32) -> bool {
            false
        }
        fn object_spawned(&self, object: u32) -> bool {
            (object == sid("player") && self.player_live) || (self.admit_opening && self.spawns.contains(&object))
        }
        fn uc1_encounter_spawnable(&self, actor: u32, limits: &[u32]) -> Option<bool> {
            self.group_ready.then(|| !self.spawns.contains(&actor)
                && !limits.iter().any(|region| self.excluded.contains(region)))
        }
        fn uc1_encounter_draw(&mut self) -> Option<u32> {
            self.draws += 1;
            Some(self.group_rng.draw())
        }
        fn uc1_encounter_crew_reply(&self, actor: u32) -> Option<CrewReply> {
            self.boat_crew.get(&actor).copied()
        }
        fn uc1_apply_dive_scene_scalar(&mut self, object: u32, event: u32, value: f32) -> bool {
            assert_eq!(object, sid("dive-turret-1"));
            assert_eq!(event, sid("set-effective-shot-damage"));
            if !self.deck_live { return false; }
            self.deck_scalar = Some(value);
            true
        }
        fn uc1_arm_swim_igc(&mut self, id: u32) -> bool {
            if !self.player_live { return false; }
            self.armed_swim.push(id);
            true
        }
        fn uc1_ocean_camera_supported(&self) -> bool { self.ocean_supported }
        fn uc1_ocean_camera_active(&mut self, active: bool) { self.ocean_active = active; }
        fn uc1_encounter_actor_alive(&self, actor: u32) -> Option<bool> {
            self.group_alive.get(&actor).copied()
        }
        fn level_spawn_player_ready(&self) -> bool { self.player_live }
        fn say(&mut self, actor: u32, voice: u32) -> bool {
            self.speech.push((actor, voice));
            true
        }
        fn spawn(&mut self, name: u32) -> bool {
            self.spawns.push(name);
            true
        }
        fn kill(&mut self, _: u32) -> bool {
            false
        }
        fn locator(&self, object: u32) -> Option<([f32; 3], [f32; 4])> {
            (self.admit_opening && object == sid("position-dive-boat-1"))
                .then_some(([1., 2., 3.], [0., 0., 0., 1.]))
        }
        fn animate(&mut self, actor: u32, clip: u32, options: &crate::ss::Animate) -> bool {
            if !self.admit_opening { return false; }
            self.motions.push((actor, clip, options.clone()));
            true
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
    }

    struct Modules(std::path::PathBuf);
    impl crate::game::ModuleSource for Modules {
        fn names(&self) -> Vec<String> {
            std::fs::read_dir(&self.0)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|file| {
                    file.file_name()
                        .to_str()?
                        .strip_suffix(".bin")
                        .map(str::to_owned)
                })
                .collect()
        }
        fn read(&self, name: &str) -> Result<Vec<u8>> {
            Ok(std::fs::read(self.0.join(format!("{name}.bin")))?)
        }
    }

    fn word(text: &str) -> Token {
        Token {
            text: text.into(),
            id: sid(text),
        }
    }

    fn row(action: &str, args: &[&str]) -> Command {
        Command {
            action: word(action),
            args: args.iter().map(|arg| word(arg)).collect(),
        }
    }

    #[test]
    fn uc1_encounter_cursor_preserves_groups_and_waits_without_replaying() {
        let definition = Definition {
            name: word("test"),
            commands: vec![
                row("create-group", &["crew"]),
                row("add-to-group", &["crew", "first"]),
                row("add-to-group", &["crew", "first"]),
                row("add-to-group", &["crew", "second"]),
                row("spawn", &["first"]),
                row("wait", &["timer", "1.5"]),
                row("spawn", &["second"]),
                row("wait", &["forever"]),
                row("spawn", &["unreachable"]),
            ],
        };
        let mut cursor = Cursor::default();
        let mut world = Probe {
            time: 2.,
            ..Default::default()
        };
        assert_eq!(
            cursor.tick(&definition, &mut world, None, |_, _| false),
            Stop::Waiting { index: 5 }
        );
        assert_eq!(
            cursor.groups,
            [(sid("crew"), vec![sid("first"), sid("second")])]
        );
        world.time = 3.499;
        assert_eq!(
            cursor.tick(&definition, &mut world, None, |_, _| false),
            Stop::Waiting { index: 5 }
        );
        assert_eq!(world.spawns, [sid("first")]);
        world.time = 3.5;
        assert_eq!(
            cursor.tick(&definition, &mut world, None, |_, _| false),
            Stop::Waiting { index: 7 }
        );
        world.time = 4.;
        assert_eq!(
            cursor.tick(&definition, &mut world, None, |_, _| false),
            Stop::Waiting { index: 7 }
        );
        assert_eq!(world.spawns, [sid("first"), sid("second")]);
    }

    #[test]
    fn uc1_exact_group_uses_one_draw_after_limiter_filtering() {
        let mut rng = GroupRandom::default();
        assert_eq!([rng.draw(), rng.draw(), rng.draw(), rng.draw()],
            [0x2087_45a2, 0x77d3_1f06, 0xe7e4_6900, 0xa01b_d885]);
        let g = "swimmers-boat-c-a";
        let definition = Definition {
            name: word("test"),
            commands: vec![
                row("create-group", &[g]),
                row("add-to-group", &[g, "first"]),
                row("add-to-group", &[g, "second"]),
                row("add-to-group", &[g, "third"]),
                row("spawner-control", &["first", "add-limiter-region", "right"]),
                row("spawner-control", &["second", "add-limiter-region", "back"]),
                row("spawner-control", &["third", "add-limiter-region", "front"]),
                row("spawn", &["from-group", g, "exactly", "1"]),
            ],
        };
        let mut cursor = Cursor::default();
        let mut world = Probe { excluded: HashSet::from([sid("right")]), ..Default::default() };
        assert_eq!(cursor.tick(&definition, &mut world, None, |_, _| false), Stop::Waiting { index: 7 });
        assert!(world.spawns.is_empty() && world.draws == 0);
        world.group_ready = true;
        assert_eq!(cursor.tick(&definition, &mut world, None, |_, _| false), Stop::EndOfCommands);
        assert_eq!(world.spawns, [sid("second")]); // even roll selects first eligible, not group slot zero
        assert_eq!(cursor.tick(&definition, &mut world, None, |_, _| false), Stop::EndOfCommands);
        assert_eq!(world.draws, 1);
        let mut blocked = Probe { group_ready: true,
            excluded: HashSet::from([sid("right"), sid("back"), sid("front")]), ..Default::default() };
        assert_eq!(Cursor::default().tick(&definition, &mut blocked, None, |_, _| false), Stop::EndOfCommands);
        assert!(blocked.spawns.is_empty() && blocked.draws == 0);
    }

    #[test]
    fn uc1_zero_alive_gate_requires_every_resident_result() {
        let swimmers = (0..18).map(|i| format!("swimmer-{i}")).collect::<Vec<_>>();
        let mut commands = vec![row("create-group", &["swimmers"])];
        commands.extend(swimmers.iter().map(|name| row("add-to-group", &["swimmers", name])));
        commands.extend([row("wait", &["zero", "swimmers", "alive"]), row("spawn", &["following"])]);
        let definition = Definition { name: word("test-census"), commands };
        let mut cursor = Cursor::default();
        let mut world = Probe::default();
        for name in &swimmers[0..17] { world.group_alive.insert(sid(name), false); }
        assert_eq!(cursor.tick(&definition, &mut world, None, |_, _| false), Stop::Waiting { index: 19 });
        assert!(world.spawns.is_empty(), "unavailable ownership must not count as dead");
        world.group_alive.insert(sid(&swimmers[17]), true);
        assert_eq!(cursor.tick(&definition, &mut world, None, |_, _| false), Stop::Waiting { index: 19 });
        assert!(world.spawns.is_empty());
        world.group_alive.insert(sid(&swimmers[17]), false);
        assert_eq!(cursor.tick(&definition, &mut world, None, |_, _| false), Stop::EndOfCommands);
        assert_eq!(world.spawns, [sid("following")]);
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail DC folder"]
    fn uc1_second_wave_uses_its_own_groups_and_strict_threshold() -> Result<()> {
        let root = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
        let catalog = EncounterCatalog::read(&std::fs::read(root.join("dc1/encounter-defines.bin"))?)?;
        let def = catalog.get(sid("*dive-boat-encounter-second-wave*")).context("original second wave")?;
        // Execute unchanged registration, limiter and selection rows,
        // independently of the preceding not-yet-mapped E hull IGC.
        let mut cursor = Cursor::default();
        let mut probe = Probe { group_ready: true,
            excluded: HashSet::from([sid("ai-exclusion-left-1")]), ..Default::default() };
        for idx in 1..62 {
            assert!(cursor.action(def.name.id, &def.commands[idx], &mut probe, None, &mut |_, _| false)
                .map_err(anyhow::Error::msg)?, "native second-wave group setup row {idx}");
        }
        for idx in [68, 69] {
            assert!(cursor.action(def.name.id, &def.commands[idx], &mut probe, None, &mut |_, _| false)
                .map_err(anyhow::Error::msg)?);
        }
        assert_eq!(probe.spawns, [sid("pirate-swimmer-e-a-2"), sid("pirate-swimmer-e-b-2")]);
        assert_eq!(probe.draws, 2);
        let mut census = |probe: &mut Probe| cursor.action(def.name.id, &def.commands[72], probe, None,
            &mut |_, _| false).map_err(anyhow::Error::msg);
        assert!(!census(&mut probe)?, "no loaded processes is not a known count");
        for boat in ['c', 'e', 'f'] {
            for side in ['a', 'b'] {
                for slot in 1..=3 {
                    probe.group_alive.insert(sid(&format!("pirate-swimmer-{boat}-{side}-{slot}")), false);
                }
            }
        }
        probe.group_alive.insert(sid("pirate-swimmer-e-a-2"), true);
        probe.group_alive.insert(sid("pirate-swimmer-e-b-2"), true);
        assert!(!census(&mut probe)?, "exactly 2 live actors still blocks");
        probe.group_alive.insert(sid("pirate-swimmer-e-a-2"), false);
        assert!(census(&mut probe)?, "one live actor is below 2");
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail DC folder"]
    fn uc1_stock_igc_catalog_preserves_named_track_labels_and_ambiguity() -> Result<()> {
        let root =
            std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let dir = std::path::Path::new(&root).join("dc1");
        let mut dc = Dc::default();
        let mut catalog = IgcCatalog::default();
        for file in std::fs::read_dir(dir)? {
            let path = file?.path();
            let Some(name) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .filter(|name| name.starts_with("igc-"))
            else {
                continue;
            };
            let bytes = std::fs::read(&path)?;
            let module = dc.load(sid(name), &bytes)?.clone();
            catalog.extend(IgcCatalog::read(&module, &dc).with_context(|| name.to_owned())?);
        }
        assert_eq!(catalog.0.len(), 742);
        let mut labels = 0;
        let mut scripts = 0;
        let mut external = 0;
        for row in catalog.0.iter().flat_map(|cue| &cue.rows) {
            match &row.kind {
                IgcRowKind::Label(_) => labels += 1,
                IgcRowKind::Script(_) => scripts += 1,
            }
            external += usize::from(!row.declared_locally);
        }
        assert_eq!((scripts, labels, external), (7970, 101, 7));
        let mut ids = HashSet::new();
        let ambiguous = catalog
            .0
            .iter()
            .filter(|cue| !ids.insert(cue.id))
            .collect::<Vec<_>>();
        assert_eq!(ambiguous.len(), 1);
        assert!(catalog.get(ambiguous[0].id).is_none());
        let kick = catalog.get(sid("jungle-a-0-gate-kick-fail")).unwrap();
        assert!(kick.gate_update.is_some(), "the original failed kick has a separate per-frame driver");
        let success = catalog.get(sid("jungle-a-0-gate-kick")).unwrap();
        assert!(success.gate_update.is_some(), "the original successful kick has a separate per-frame driver");
        let other = catalog.get(sid("jungle-a-2-gate-kick")).unwrap();
        assert!(other.gate_update.is_none(), "do not conflate similarly named cues");
        let IgcRowKind::Label(label) = &kick.rows[2].kind else {
            panic!("stock begin label missing");
        };
        assert_eq!(
            (kick.rows[2].track.text.as_str(), label.text.as_str()),
            ("gate", "begin")
        );
        Ok(())
    }

    #[test]
    #[ignore = "executes the installed A-0 gate cue driver through the DC interpreter with a recording host"]
    fn uc1_stock_gate_driver_selects_retail_switch_and_prompt() -> Result<()> {
        use crate::script::{Natives, Thread, Status, Outcome, MAX_ARGS};
        const NAMES: [&str; 9] = ["get-object-state", "igc-activate", "igc-deactivate",
            "igc-signal-raised?", "player-is-aiming?", "display-button-hud",
            "igc-lock-region-exit", "igc-signal", "pad-get-info"];
        #[derive(Default)]
        struct Calls {
            state: u32,
            aiming: bool,
            kicked: bool,
            pressed: u32,
            held: u32,
            locked: usize,
            raised: Vec<(String, Option<u32>)>,
            switch: Vec<(bool, u32)>,
            prompt: Vec<u32>,
            errors: Vec<String>,
        }
        impl Natives for Calls {
            fn lookup(&self, request: u32) -> Option<u32> {
                NAMES.iter().position(|name| sid(name) == request).map(|i| i as u32)
            }
            fn error(&mut self, message: String) { self.errors.push(message); }
            fn call(&mut self, dc: &mut Dc, id: u32, a: &[u32; MAX_ARGS], argc: u32) -> Result<(u32, Status)> {
                let name = NAMES[id as usize];
                let value = match name {
                    "get-object-state" => {
                        ensure!(argc == 1 && dc.mem.cstr(a[0])? == "doorlock-1");
                        self.state
                    }
                    "igc-activate" | "igc-deactivate" => {
                        ensure!(argc == 1);
                        self.switch.push((name == "igc-activate", a[0]));
                        0
                    }
                    "igc-signal-raised?" => {
                        ensure!(argc == 1 && dc.mem.cstr(a[0])? == "kicking");
                        u32::from(self.kicked)
                    }
                    "player-is-aiming?" => {
                        ensure!(argc == 0);
                        u32::from(self.aiming)
                    }
                    "display-button-hud" => {
                        ensure!(argc == 1);
                        self.prompt.push(a[0]); 0
                    }
                    "pad-get-info" => {
                        ensure!(argc == 1 && a[0] == 1);
                        let pad = dc.mem.alloc(28)?;
                        dc.mem.write_u32(pad, self.pressed)?;
                        dc.mem.write_u32(pad + 8, self.held)?;
                        pad
                    }
                    "igc-lock-region-exit" => {
                        ensure!(argc == 0);
                        self.locked += 1;
                        0
                    }
                    "igc-signal" => {
                        ensure!(argc == 1 || (argc == 2 && a[1] == 1));
                        self.raised.push((dc.mem.cstr(a[0])?, (argc == 2).then_some(a[1])));
                        0
                    }
                    _ => anyhow::bail!("unexpected {name}"),
                };
                Ok((value, Status::Continue))
            }
        }
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let path = std::path::Path::new(&root).join("dc1");
        let mut dc = Dc::default();
        dc.load(sid("region"), &std::fs::read(path.join("region.bin"))?)?;
        let module = dc.load(sid("igc-jungle"), &std::fs::read(path.join("igc-jungle.bin"))?)?.clone();
        let catalog = IgcCatalog::read(&module, &dc)?;
        let failed = sid("jungle-a-0-gate-kick-fail");
        let success = sid("jungle-a-0-gate-kick");
        let update = catalog.get(failed).context("stock failed-kick cue")?.gate_update.context("stock driver")?;
        for (state, aiming, kicked) in [("fall", false, false), ("done", false, false),
            ("idle", true, false), ("idle", false, true)] {
            let mut calls = Calls { state: sid(state), aiming, kicked, ..Default::default() };
            let mut vm = Thread::new(&dc, update.code, &[update.definition, 1f32.to_bits()])?;
            assert!(matches!(vm.run_immediate(&mut dc, &mut calls)?, Outcome::Returned(_)), "{state}");
            assert!(calls.errors.is_empty(), "{state}: {:?}", calls.errors);
            match state {
                "fall" => assert_eq!(calls.switch, [(true, success), (false, failed), (true, success), (false, failed)]),
                "done" => assert_eq!(calls.switch, [(false, failed)]),
                _ => assert!(calls.switch.is_empty(), "{state}"),
            }
            // The driver continues to evaluate the prompt after requesting
            // its own deactivation on `done`. These are VM call receipts;
            // the native cue owner decides whether the prompt remains visible.
            if state == "done" {
                assert_eq!(calls.prompt, [sid("*hud-triangle*")]);
            } else {
                assert!(calls.prompt.is_empty(), "{state}: {:?}", calls.prompt);
            }
        }
        for (pressed, held, submit) in [(0, 0, false), (0, 1, false), (1, 1, true), (2, 2, false)] {
            let mut calls = Calls { state: sid("idle"), pressed, held, ..Default::default() };
            let mut vm = Thread::new(&dc, update.code, &[update.definition, 1f32.to_bits()])?;
            assert!(matches!(vm.run_immediate(&mut dc, &mut calls)?, Outcome::Returned(_)));
            assert!(calls.errors.is_empty(), "{:?}", calls.errors);
            assert_eq!(calls.prompt, [sid("*hud-triangle*")]);
            assert_eq!(calls.locked, usize::from(submit));
            if submit {
                assert_eq!(calls.raised, [("button-pressed".into(), Some(1)), ("kicking".into(), None)]);
            } else {
                assert!(calls.raised.is_empty());
            }
            assert!(calls.switch.is_empty());
        }
        Ok(())
    }

    #[test]
    #[ignore = "uses the original UC1 task and IGC scripts"]
    fn uc1_stock_jungle_intro_main_timer_waits_and_never_replays_or_finishes_the_task() -> Result<()> {
        use crate::task::Activation;
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let source = Modules(std::path::Path::new(&root).join("dc1"));
        let mut world = Probe { player_live: true, time: 10., ..Default::default() };
        let mut game = crate::game::Game::boot(&source, &mut world)?;
        let at = game.rt.inner.tasks.find_in_node(sid("jungle-a-0"), sid("jungle-a-0-intro")).context("stock intro")?;
        game.rt.select_task(at)?;
        assert!(game.arm_uc1_intro_voice(&world)?);
        world.time = 10.299;
        game.tick(&source, &mut world)?;
        assert!(world.speech.is_empty());
        assert!(game.arm_uc1_intro_voice(&world)?, "re-entering same incarnation cannot restart timer");
        world.time = 10. + f64::from(0.3f32);
        game.tick(&source, &mut world)?;
        assert_eq!(world.speech, [(sid("player"), sid("vox-JNG02_DRK_01"))]);
        world.time += 100.;
        game.tick(&source, &mut world)?;
        assert_eq!(world.speech.len(), 1);
        assert!(game.rt.inner.task_change.is_none());
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, at)?, Activation::Running);
        game.rt.select_task(at)?;
        assert!(game.arm_uc1_intro_voice(&world)?);
        let other = game.rt.inner.tasks.find_in_node(sid("jungle-a-0"), sid("pre-gate")).context("stock next task")?;
        game.rt.select_task(other)?;
        world.time += 1.;
        game.tick(&source, &mut world)?;
        assert_eq!(world.speech.len(), 1, "previous owner cannot submit voice in the new task");
        game.rt.select_task(at)?;
        assert!(game.arm_uc1_intro_voice(&world)?);
        world.player_live = false;
        world.time += 1.;
        game.tick(&source, &mut world)?;
        world.player_live = true;
        world.time += 1.;
        game.tick(&source, &mut world)?;
        assert_eq!(world.speech.len(), 1, "lost player at wake does not cause a delayed replay");
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail DC folder"]
    fn uc1_stock_ai_and_igc_managers_bind_their_own_dictionaries() -> Result<()> {
        use crate::task::Manager;
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let modules = Modules(std::path::Path::new(&root).join("dc1"));
        let mut world = Probe::default();
        let mut game = crate::game::Game::boot(&modules, &mut world)?;
        let managers = game.rt.inner.tasks.nodes.iter().flat_map(|node| &node.subnodes)
            .map(|sub| sub.manager.clone()).collect::<Vec<_>>();
        assert_eq!(managers.len(), 348);
        assert_eq!(managers.iter().filter(|m| matches!(m, Manager::Uc1Ai(_))).count(), 85);
        assert_eq!(managers.iter().filter(|m| matches!(m, Manager::Uc1PlayIgc(_))).count(), 13);
        let mut callbacks = HashSet::new();
        for manager in managers {
            match manager {
                Manager::Uc1Ai(id) => {
                    let existing = game.uc1_ai_callback(id).context("retail AI callback missing")?;
                    callbacks.insert((id, existing));
                    // A top-level definition from another module cannot
                    // silently replace the original AI-owned function.
                    game.rt.dc.symbols.insert(id, 0);
                    assert_eq!(game.uc1_ai_callback(id), Some(existing));
                }
                Manager::Uc1PlayIgc(id) => {
                    assert!(game.uc1_igc_definition(id).is_some(), "unresolved cue {id:#x}");
                }
                _ => {}
            }
        }
        assert_eq!(callbacks.len(), 82);
        assert_eq!(game.uc1_ai_callback(sid("*ai-scenario-jungle-a-1*")), None);
        assert_eq!(game.uc1_ai_callback(sid("*not-installed-ai-callback*")), None);
        let message = game.uc1_message(sid("hint-circle-cover-jungle-a-1")).context("original UC1 HUD unavailable during boot")?;
        assert_eq!((message.name.as_str(), message.flags), ("hint-circle-cover-jungle-a-1", 0x4008));
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail DC folder"]
    fn uc1_stock_task_timers_wait_and_never_complete_a_stale_owner() -> Result<()> {
        use crate::task::{Activation, Manager};
        let root =
            std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let modules = Modules(std::path::Path::new(&root).join("dc1"));
        let mut world = Probe::default();
        let mut game = crate::game::Game::boot(&modules, &mut world)?;
        let mut ticks = game
            .rt
            .inner
            .tasks
            .nodes
            .iter()
            .flat_map(|node| node.subnodes.iter())
            .filter_map(|sub| match sub.manager {
                Manager::Uc1Timer(ticks) => Some(ticks),
                _ => None,
            })
            .collect::<Vec<_>>();
        ticks.sort_unstable();
        assert_eq!(ticks, [30, 300, 300, 600, 2400, 4500, 4500]);

        let (node, sub) = game.select("ambush-pre-post")?;
        world.time = 5.;
        game.arm_uc1_timer(&world);
        assert_eq!(
            game.rt.inner.tasks.activation(&game.rt.dc, (node, sub))?,
            Activation::Running
        );
        world.time = 5.999;
        game.tick(&modules, &mut world)?;
        assert!(game.rt.inner.task_change.is_none());
        world.time = 6.;
        game.tick(&modules, &mut world)?;
        assert_eq!(
            game.rt.inner.tasks.activation(&game.rt.dc, (node, sub))?,
            Activation::Complete
        );
        // The submarine join has another live inbound task (ambush-post).
        // Completing this timer alone must not skip the other branch.
        assert!(game.rt.inner.task_change.is_none());
        let (node, subnode) = game.select("pre-movie")?;
        assert_eq!(game.rt.inner.tasks.nodes[node].name, "monastery-3");
        game.arm_uc1_timer(&world);
        world.time = 7.999;
        game.tick(&modules, &mut world)?;
        assert!(game.rt.inner.task_change.is_none());
        world.time = 8.0;
        game.tick(&modules, &mut world)?;
        assert_eq!(
            game.rt
                .inner
                .tasks
                .activation(&game.rt.dc, (node, subnode))?,
            Activation::Complete
        );
        let (next_node, next_sub) = game
            .rt
            .inner
            .task_change
            .take()
            .context("normal timer did not advance")?;
        assert_eq!(
            game.rt.inner.tasks.nodes[next_node].subnodes[next_sub].name,
            "movie-sullivan-reunion"
        );

        game.select("ambush-pre-post")?;
        game.arm_uc1_timer(&world);
        let movie = game.select("movie-intro")?;
        world.time = 20.;
        game.tick(&modules, &mut world)?;
        assert!(game.rt.inner.task_change.is_none());
        assert_eq!(
            game.rt.inner.tasks.activation(&game.rt.dc, movie)?,
            Activation::Running
        );
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail task graph"]
    fn uc1_diveboat_fail_selects_the_original_continue_not_the_next_wave() -> Result<()> {
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
        let mut dc = Dc::default();
        for name in ["tasks", "region"] {
            let bytes = std::fs::read(std::path::Path::new(&root).join(format!("dc1/{name}.bin")))?;
            dc.load(sid(name), &bytes)?;
        }
        let graph = crate::task::Graph::read(&mut dc)?;
        let node = sid("dive-boat");
        let at = |name| graph.find_in_node(node, sid(name)).unwrap();
        let first = at("encounter-first-wave");
        let second = at("encounter-second-wave");
        let turret = at("encounter-turret-boat");
        let intro = at("movie-intro");
        for (source, bits) in [(first, 0x80), (second, 0), (turret, 0)] {
            let sub = &graph.nodes[source.0].subnodes[source.1];
            assert_eq!(dc.mem.u32(sub.native + 0x28)?, bits);
            assert!(sub.continue_player.is_some());
            assert_eq!(graph.uc1_dive_retry_target(&dc, source)?, Some(source));
        }
        assert!(graph.uc1_dive_retry_target(&dc, intro)?.is_none(), "movie failure has a different manager");
        let mut rt = crate::ss::Runtime::new(dc);
        rt.inner.tasks = graph;
        rt.select_task(first)?;
        let owner = rt.task_incarnation().unwrap();
        assert!(rt.queue_uc1_dive_swim_fail(owner, 2200)?);
        assert!(!rt.queue_uc1_dive_swim_fail(owner, 2300)?);
        assert_eq!(rt.consume_uc1_dive_swim_fail(Some(first), 3399)?, None);
        assert_eq!(rt.consume_uc1_dive_swim_fail(Some(first), 3400)?, Some(first));
        assert_eq!(rt.consume_uc1_dive_swim_fail(Some(first), 3401)?, None);
        assert_eq!(rt.inner.tasks.activation(&rt.dc, first)?, crate::task::Activation::Running);
        assert!(rt.inner.task_change.is_none(), "Fail must not complete or advance the wave");
        assert!(rt.queue_uc1_dive_swim_fail(owner, 9000)?);
        rt.select_task(first)?;
        assert_eq!(rt.consume_uc1_dive_swim_fail(Some(first), 10200)?, None);
        assert!(!rt.queue_uc1_dive_swim_fail(owner, 10300)?);
        let flags = |(node, sub): (usize, usize)| rt.inner.tasks.nodes[node].subnodes[sub].native + 0x28;
        let (first_flags, second_flags, intro_flags) = (flags(first), flags(second), flags(intro));
        rt.select_task(second)?;
        let owner = rt.task_incarnation().unwrap();
        rt.dc.mem.write_u32(second_flags, 1)?;
        assert_eq!(rt.inner.tasks.uc1_dive_retry_target(&rt.dc, second)?, Some(first));
        assert!(rt.queue_uc1_dive_swim_fail(owner, 12000)?);
        assert_eq!(rt.consume_uc1_dive_swim_fail(Some(second), 13199)?, None);
        assert_eq!(rt.consume_uc1_dive_swim_fail(Some(second), 13200)?, Some(first));
        assert_eq!(rt.inner.tasks.activation(&rt.dc, second)?, crate::task::Activation::Running);
        assert!(rt.queue_uc1_dive_swim_fail(owner, 14000)?);
        rt.dc.mem.write_u32(first_flags, 0x81)?;
        assert_eq!(rt.inner.tasks.uc1_dive_retry_target(&rt.dc, second)?, Some(intro));
        assert_eq!(rt.consume_uc1_dive_swim_fail(Some(second), 15200)?, None,
            "a queued first-wave target cannot be reinterpreted as the movie");
        assert!(!rt.queue_uc1_dive_swim_fail(owner, 15300)?,
            "movie recovery has not been bound to the playable host continuation");
        rt.dc.mem.write_u32(intro_flags, 0x41)?;
        assert_eq!(rt.inner.tasks.uc1_dive_retry_target(&rt.dc, second)?, None);
        Ok(())
    }

    #[test]
    #[ignore = "uses the two exact retail first-wave crew wait rows"]
    fn uc1_first_wave_crew_wait_consumes_real_reply_not_a_draw_count() -> Result<()> {
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
        let bytes = std::fs::read(std::path::Path::new(&root).join("dc1/encounter-defines.bin"))?;
        let catalog = EncounterCatalog::read(&bytes)?;
        let definition = catalog.get(sid("*dive-boat-encounter-first-wave*")).unwrap();
        assert_eq!(definition.commands.len(), 59);
        let mut cursor = Cursor { next: 57, ..Default::default() };
        let mut w = Probe::default();
        let a = sid("pirate-boat-a-1");
        let b = sid("pirate-boat-b-1");
        assert_eq!(cursor.tick(definition, &mut w, None, |_, _| false), Stop::Waiting { index: 57 });
        w.boat_crew.insert(a, CrewReply::Slots([Some(1 << 31), Some(1 << 30), None, None]));
        assert_eq!(cursor.tick(definition, &mut w, None, |_, _| false), Stop::Waiting { index: 57 });
        w.boat_crew.insert(a, CrewReply::Slots([Some(1 << 31), Some(u32::MAX), None, None]));
        assert_eq!(cursor.tick(definition, &mut w, None, |_, _| false), Stop::Waiting { index: 58 });
        w.boat_crew.insert(b, CrewReply::NoReceiver);
        assert_eq!(cursor.tick(definition, &mut w, None, |_, _| false), Stop::EndOfCommands);
        assert!(!CrewReply::Slots([None, None, None, Some(1)]).crew_dead());
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail task graph"]
    fn uc1_dive_wave_native_completion_only_retires_its_live_foreground() -> Result<()> {
        use crate::task::Activation;
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
        let modules = Modules(std::path::Path::new(&root).join("dc1"));
        let mut world = Probe::default();
        let mut game = crate::game::Game::boot(&modules, &mut world)?;
        let node = sid("dive-boat");
        let at = |name| game.rt.inner.tasks.find_in_node(node, sid(name)).unwrap();
        let (first, second, turret, common, movie) = (at("encounter-first-wave"), at("encounter-second-wave"),
            at("encounter-turret-boat"), at("encounter-common"), at("movie-1"));
        game.rt.select_task(first)?;
        game.start(&modules, &mut world, &[])?;
        let first_owner = game.rt.task_incarnation().unwrap();
        let id = sid("*dive-boat-encounter-first-wave*");
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, first_owner, id, Stop::Waiting { index: 56 })?);
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, first_owner, id,
            Stop::Blocked { index: 57, reason: "requires native crew receipt" })?);
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, first_owner, sid("*dive-boat-encounter-common*"), Stop::EndOfCommands)?);
        assert!(game.rt.queue_uc1_dive_swim_fail(first_owner, 2400)?);
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, first_owner, id, Stop::EndOfCommands)?);
        assert!(game.rt.inner.task_change.is_none());
        game.rt.cancel_uc1_dive_swim_fail(first_owner);
        // Supply only a finished command-table receipt to exercise the
        // terminal native branch. No actual battle or scripted kill here.
        assert!(game.rt.complete_uc1_dive_wave(&mut world, first_owner, id, Stop::EndOfCommands)?);
        assert_eq!(game.rt.inner.task_change.take(), Some(second));
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, first)?, Activation::Complete);
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, common)?, Activation::Running);
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, first_owner, id, Stop::EndOfCommands)?);
        game.rt.select_task(second)?;
        game.start(&modules, &mut world, &[])?;
        let second_owner = game.rt.task_incarnation().unwrap();
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, first_owner, id, Stop::EndOfCommands)?);
        let id = sid("*dive-boat-encounter-second-wave*");
        assert!(game.rt.complete_uc1_dive_wave(&mut world, second_owner, id, Stop::EndOfCommands)?);
        assert_eq!(game.rt.inner.task_change.take(), Some(turret));
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, second)?, Activation::Complete);
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, common)?, Activation::Running);
        game.rt.select_task(turret)?;
        game.start(&modules, &mut world, &[])?;
        let turret_owner = game.rt.task_incarnation().unwrap();
        let id = sid("*dive-boat-encounter-turret-boat*");
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, second_owner, id, Stop::EndOfCommands)?);
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, turret_owner, id, Stop::Waiting { index: 33 })?);
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, common)?, Activation::Running);
        assert!(game.rt.complete_uc1_dive_wave(&mut world, turret_owner, id, Stop::EndOfCommands)?);
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, turret)?, Activation::Complete);
        assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc, common)?, Activation::Complete,
            "turret's original on_end callback must retire the parallel common task");
        assert_eq!(game.rt.inner.task_change.take(), Some(movie));
        assert!(!game.rt.complete_uc1_dive_wave(&mut world, turret_owner, id, Stop::EndOfCommands)?);
        Ok(())
    }

    #[test]
    #[ignore = "uses the original UC1 Dive Boat choreography bytecode"]
    fn uc1_rescue_approach_and_flyby_are_local_literal_tracks() -> Result<()> {
        let dc1 = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN")
            .context("set ND_UC1_MAIN")?).join("dc1");
        let mut dc = Dc::default();
        let module = dc.load(sid("igc-dive-boat"), &std::fs::read(dc1.join("igc-dive-boat.bin"))?)?.clone();
        let cues = IgcCatalog::read(&module, &dc)?;
        let rescue = cues.get(sid("dive-boat-sullivan-rescue")).context("stock rescue")?;
        let prefix = rescue.verified_rescue_opening(&dc)?.context("stock local tracks")?;
        for (motion, original) in prefix.hull.iter().zip(
            ["pirate-boat-d-enter", "pirate-boat-d-idle", "pirate-boat-d-exit"])
        {
            assert_eq!(motion.actor, sid("pirate-boat-d-1"));
            assert_eq!(motion.clip, sid(original));
            assert_eq!(motion.locator, sid("position-dive-boat-1"));
        }
        assert_eq!(prefix.flyby.actor, sid("seaplane-1"));
        assert_eq!(prefix.flyby.clip, sid("seaplane-flyby"));
        assert!(!igc_wait_elapsed(2., 8.69, prefix.flyby_delay));
        assert!(igc_wait_elapsed(2., 8.71, prefix.flyby_delay));
        let command = rescue.verified_rescue_go_attack(&dc)?.context("stock timer command")?;
        let stinger = rescue.verified_rescue_stinger(&dc, &cues)?.context("stock timer stinger child")?;
        let props = rescue.verified_rescue_props(&dc)?.context("director-owned environment events")?;
        assert_eq!(props.map(|cue| cue.delay), [7.25, 2., 8.5, 0.5]);
        assert_eq!(props.map(|cue| cue.actor),
            ["crane-1", "dive-boat-cratestack-1", "dive-boat-cratestack-2", "crane-2"].map(sid));
        let plane_voice = rescue.verified_rescue_plane_dialogue(&dc, &cues)?.context("seaplane voice child")?;
        assert_eq!(plane_voice.look, RescuePlaneLook { target: sid("seaplane-1"),
            process_context_flag: true, dof_arguments: [0; 9] });
        assert_eq!(plane_voice.prelude, [12., 1.]);
        assert_eq!(plane_voice.pause, 2.);
        assert_eq!(plane_voice.voices[2], (sid("elena"), sid("vox-PAN12_ELN_01")));
        let tail = rescue.verified_rescue_timer_tail(&dc)?.context("stock original bounded tail")?;
        assert_eq!(tail.waits, [8., 1., 1.2, 0.6]);
        for (lambda, row) in tail.lambdas.into_iter().zip([17, 18, 19, 21, 23, 25, 26, 27]) {
            assert!(matches!(rescue.rows[row].kind, IgcRowKind::Script(value) if value == lambda));
        }
        assert_eq!(stinger.delay, 23.5);
        let mut timer = ArmedIgcTimer::new(5., command);
        assert!(timer.poll(7.99).is_none());
        assert_eq!(timer.poll(8.).map(|row| row.lambda), Some(command.lambda));
        assert!(timer.poll(9.).is_none());
        let IgcRowKind::Script(attack_wait) = rescue.rows[12].kind else { anyhow::bail!("stock timer wait"); };
        let (args, _) = crate::script::lambda_code(&dc, attack_wait)?;
        dc.mem.write_u32(args + 4, 4_f32.to_bits())?;
        assert!(rescue.verified_rescue_go_attack(&dc)?.is_none());
        assert!(rescue.verified_rescue_opening(&dc)?.is_some(), "the original boat and plane lanes are independent");
        let voices = rescue.verified_rescue_dialogues(&dc, &cues)?;
        assert_eq!(voices.len(), 2);
        assert_eq!((voices[0].delay, voices[1].delay), (7., 32.));
        assert_eq!(voices[0].lines, [(sid("elena"), sid("vox-PAN02_ELN_05")), (sid("player"), sid("vox-PAN10_DRK_01"))]);
        assert_eq!(voices[1].lines, [(sid("player"), sid("vox-PAN02_DRK_02")), (sid("elena"), sid("vox-PAN04_ELN_02"))]);
        let IgcRowKind::Script(activate) = rescue.rows[44].kind else { anyhow::bail!("stock vox-2 activation"); };
        let (arguments, _) = crate::script::lambda_code(&dc, activate)?;
        dc.mem.write_u32(arguments + 4, sid("dive-boat-cavalrys-here"))?;
        let retained = rescue.verified_rescue_dialogues(&dc, &cues)?;
        assert_eq!(retained.len(), 1, "an altered vox-2 must not admit or cancel vox-3");
        assert_eq!(retained[0].delay, 32.);
        let IgcRowKind::Script(wait) = rescue.rows[3].kind else { anyhow::bail!("stock wait"); };
        let (args, _) = crate::script::lambda_code(&dc, wait)?;
        dc.mem.write_u32(args + 4, 5.0_f32.to_bits())?;
        assert!(rescue.verified_rescue_opening(&dc)?.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 encounter and IGC retail bytecode"]
    fn uc1_turret_continuation_rearms_the_same_player_and_preserves_spawn_order() -> Result<()> {
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
        let root = std::path::Path::new(&root).join("dc1");
        let mut dc = Dc::default();
        let bytes = std::fs::read(root.join("igc-dive-boat.bin"))?;
        let cues = dc.load(sid("igc-dive-boat"), &bytes)?.clone();
        let catalog = EncounterCatalog::read(&std::fs::read(root.join("encounter-defines.bin"))?)?;
        let cues = IgcCatalog::read(&cues, &dc)?;
        let definition = catalog.get(sid("*dive-boat-encounter-turret-boat*")).unwrap();
        assert_eq!(definition.commands.len(), 34);
        let mut cursor = Cursor::default();
        let mut world = Probe::default();
        let mut admitted = 0;
        let mut dispatch = |command: Dispatch<'_>, _: &mut dyn crate::ss::World| match command {
            Dispatch::Play(cue) => {
                if cue.id == sid("dive-boat-elena-skills-restored") {
                    assert!(cue.verified_elena_restore(&dc).unwrap().is_some());
                    admitted += 1;
                    true
                } else {
                    assert_eq!(cue.id, sid("dive-boat-sullivan-rescue"));
                    false
                }
            }
            _ => panic!("cursor must not skip an unfinished lane"),
        };
        assert_eq!(cursor.tick(definition, &mut world, Some(&cues), &mut dispatch), Stop::Waiting { index: 1 });
        assert!(world.armed_swim.is_empty() && world.spawns.is_empty());
        world.player_live = true;
        let stop = cursor.tick(definition, &mut world, Some(&cues), &mut dispatch);
        assert_eq!(stop, Stop::Waiting { index: 4 });
        assert!(world.deck_scalar.is_none());
        assert_eq!(world.armed_swim, [sid("dive-boat-swim-death")]);
        assert_eq!(world.spawns, [sid("pirate-boat-d-1"), sid("seaplane-1")]);
        assert_eq!(cursor.tick(definition, &mut world, Some(&cues), &mut dispatch), stop);
        world.deck_live = true;
        assert_eq!(cursor.tick(definition, &mut world, Some(&cues), &mut dispatch),
            Stop::Blocked { index: 5, reason: "retail IGC found; track activation is not implemented" });
        assert_eq!(world.deck_scalar, Some(0.03));
        assert_eq!(admitted, 1);
        assert_eq!(world.armed_swim.len(), 1);
        assert_eq!(world.spawns.len(), 2);
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail DC folder"]
    fn uc1_boat_common_lane_spans_the_real_fork_through_turret_exit() -> Result<()> {
        let root =
            std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let mut dc = Dc::default();
        for name in ["tasks", "region"] {
            let bytes = std::fs::read(std::path::Path::new(&root).join(format!("dc1/{name}.bin")))?;
            dc.load(sid(name), &bytes)?;
        }
        let graph = crate::task::Graph::read(&mut dc)?;
        let node = sid("dive-boat");
        let common = graph.find_in_node(node, sid("encounter-common")).unwrap();
        for name in [
            "encounter-first-wave",
            "encounter-second-wave",
            "encounter-turret-boat",
        ] {
            let at = graph.find_in_node(node, sid(name)).unwrap();
            assert_eq!(
                graph.parallel_uc1_encounters(at),
                [(common.1, sid("*dive-boat-encounter-common*"))]
            );
        }
        for name in ["movie-intro", "encounter-common", "movie-1"] {
            let at = graph.find_in_node(node, sid(name)).unwrap();
            assert!(graph.parallel_uc1_encounters(at).is_empty());
        }
        let (chapter, turret) = graph
            .find_in_node(node, sid("encounter-turret-boat"))
            .unwrap();
        let end = graph.nodes[chapter].subnodes[turret].on_end.unwrap();
        let statics = dc.mem.u32(end + 4)?;
        assert_eq!(dc.mem.u32(statics)?, sid("task-complete!"));
        assert_eq!(dc.mem.u32(statics + 4)?, node);
        assert_eq!(dc.mem.u32(statics + 8)?, sid("encounter-common"));
        assert!(dc.symbols.contains_key(&sid("task-complete!")));

        let modules = Modules(std::path::Path::new(&root).join("dc1"));
        let mut world = Probe { ocean_supported: true, ..Default::default() };
        let mut game = crate::game::Game::boot(&modules, &mut world)?;
        let common_log = |world: &Probe| {
            world
                .prints
                .iter()
                .filter(|line| line.contains("*dive-boat-encounter-common*"))
                .count()
        };
        game.select("encounter-first-wave")?;
        game.start(&modules, &mut world, &[])?;
        assert_eq!(common_log(&world), 1);
        assert!(world.ocean_active);
        assert!(!world.spawns.contains(&sid("pirate-boat-mist-1")));
        assert!(world.prints.iter().any(|line| line.contains("blocked at row 1") && line.contains("mist controller")));
        assert!(matches!(
            game.rt.inner.tasks.activation(&game.rt.dc, common)?,
            crate::task::Activation::Running
        ));
        game.start(&modules, &mut world, &[])?;
        assert_eq!(common_log(&world), 1);
        game.select("encounter-second-wave")?;
        game.start(&modules, &mut world, &[])?;
        assert_eq!(common_log(&world), 1);
        assert!(world.ocean_active, "the existing parallel lane survives the authored edge");
        game.select("encounter-second-wave")?; // Explicit same-checkpoint restart.
        game.start(&modules, &mut world, &[])?;
        assert_eq!(common_log(&world), 2);
        game.select("movie-1")?;
        game.start(&modules, &mut world, &[])?;
        assert_eq!(common_log(&world), 2);
        assert!(!world.ocean_active, "the following non-encounter has no camera lease");
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail DC folder"]
    fn uc1_stock_first_igc_motion_is_submitted_once_without_completing_the_track() -> Result<()> {
        let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let modules = Modules(std::path::Path::new(&root).join("dc1"));
        let mut world = Probe { admit_opening: true, ..Default::default() };
        let mut game = crate::game::Game::boot(&modules, &mut world)?;
        game.select("encounter-first-wave")?;
        game.start(&modules, &mut world, &[])?;
        assert_eq!(game.uc1_encounter_stop(), Some(Stop::Waiting { index: 36 }));
        assert_eq!(world.spawns, [sid("pirate-boat-a-1")]);
        let prompt = game.uc1_message(sid("hint-aim-shoot-dive-boat"))
            .context("original encounter message exists")?;
        assert_eq!((prompt.duration, prompt.flags), (10., 0x10_0000));
        for now in [0., 0.016, 1., 2.999] {
            world.time = now;
            game.tick(&modules, &mut world)?;
            assert_eq!(game.uc1_encounter_stop(), Some(Stop::Waiting { index: 36 }));
            assert_eq!(world.spawns, [sid("pirate-boat-a-1")]);
        }
        for now in [3., 4.999, 5., 6., 12.] {
            world.time = now;
            game.tick(&modules, &mut world)?;
            assert_eq!(world.spawns, [sid("pirate-boat-a-1"), sid("pirate-boat-b-1")]);
            if now < 5. {
                assert_eq!(game.uc1_encounter_stop(), Some(Stop::Waiting { index: 39 }));
            } else {
                assert!(matches!(game.uc1_encounter_stop(), Some(Stop::Blocked { index: 40, .. })));
            }
        }
        let [a, b] = world.motions.as_slice() else { panic!("{:?}", world.motions) };
        for ((actor, clip, options), (target, motion)) in [a, b].into_iter().zip([
            ("pirate-boat-a-1", "pirate-boat-a-enter"), ("pirate-boat-b-1", "pirate-boat-b-enter")
        ]) {
            assert_eq!((*actor, *clip), (sid(target), sid(motion)));
            assert_eq!(options.rate, Some(1.));
            assert_eq!(options.locator, Some(([1., 2., 3.], [0., 0., 0., 1.])));
        }
        assert!(game.rt.inner.task_change.is_none(), "submitting motion is not IGC completion");
        Ok(())
    }

    #[test]
    #[ignore = "uses the owner-installed UC1 retail DC folder"]
    fn uc1_stock_encounter_definitions_keep_order_and_operands() -> Result<()> {
        let root =
            std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN to the UC1 main folder")?;
        let bytes = std::fs::read(std::path::Path::new(&root).join("dc1/encounter-defines.bin"))?;
        let defs = EncounterCatalog::read(&bytes)?;
        assert_eq!(
            defs.definitions()
                .iter()
                .map(|d| d.commands.len())
                .collect::<Vec<_>>(),
            [6, 59, 91, 34, 9, 42]
        );
        let first = defs.get(sid("*dive-boat-encounter-first-wave*")).unwrap();
        assert_eq!(
            (
                first.commands[0].action.text.as_str(),
                first.commands[0].args[0].text.as_str()
            ),
            ("create-group", "swimmers")
        );
        assert_eq!(first.commands[1].action.text, "add-to-group");
        assert!(
            first
                .commands
                .iter()
                .any(|command| command.action.text == "wait")
        );
        let mut cursor = Cursor::default();
        let mut world = Probe::default();
        let mut dc = Dc::default();
        let igc = std::fs::read(std::path::Path::new(&root).join("dc1/igc-dive-boat.bin"))?;
        let raw = dc.load(sid(IGC_MODULE), &igc)?.clone();
        let igc = IgcCatalog::read(&raw, &dc)?;
        assert_eq!(igc.0.len(), 27);
        assert_eq!(igc.0.iter().map(|d| d.tracks.len()).sum::<usize>(), 54);
        assert_eq!(igc.0.iter().map(|d| d.rows.len()).sum::<usize>(), 181);
        let swim = igc.get(sid("dive-boat-swim-death")).context("stock swim failure cue")?;
        assert!(swim.swim_failure_verified);
        let mut wrong_order = swim.clone();
        wrong_order.rows.swap(5, 6);
        assert!(!wrong_order.verified_swim_failure(&dc)?,
            "the same row count and known id are not proof of the pairing order");
        use SwimFailureOp::*;
        let mut clock = SwimFailureCue::start(swim, &dc, 900)?.context("original swim clock")?;
        let mut tick = |t, player, pirate| clock.poll(t, true, false, player, pirate);
        assert_eq!(tick(900, false, false), [BirthPuppet]);
        assert!(tick(1199, true, true).is_empty(), "must wait for the stock one-second signal");
        assert!(tick(1200, true, false).is_empty(), "not paired until the pirate bind");
        assert_eq!(tick(1201, true, true), [PairAnimations]);
        assert!(tick(1559, true, true).is_empty());
        assert_eq!(tick(1560, true, true), [StartRumble]);
        assert!(tick(1649, true, true).is_empty());
        assert_eq!(tick(1650, true, true), [FailActiveTask]);
        assert!(tick(2400, true, true).is_empty(), "one original cue, not a repeat");
        let mut no_pair = SwimFailureCue::start(swim, &dc, 0)?.unwrap();
        assert_eq!(no_pair.poll(0, true, false, false, false), [BirthPuppet]);
        assert!(no_pair.poll(300, true, false, false, false).is_empty());
        assert_eq!(no_pair.poll(750, true, false, false, false), [StartRumble, FailActiveTask]);
        let mut dead = SwimFailureCue::start(swim, &dc, 0)?.unwrap();
        assert_eq!(dead.poll(0, true, true, false, false), [BirthPuppet]);
        assert_eq!(dead.poll(300, true, true, true, true), [CancelCue]);
        assert!(dead.poll(1000, true, true, true, true).is_empty());
        let mut stale = SwimFailureCue::start(swim, &dc, 0)?.unwrap();
        assert_eq!(stale.poll(0, true, false, false, false), [BirthPuppet]);
        assert_eq!(stale.poll(100, false, false, true, true), [CancelCue]);
        assert!(stale.poll(750, true, false, true, true).is_empty(), "owner change is terminal");
        assert!(SwimFailureCue::start(&wrong_order, &dc, 0)?.is_none());
        let attack = igc.get(sid("dive-boat-attack-a-1")).unwrap();
        assert_eq!(
            (
                attack.scene.as_str(),
                attack.tracks.len(),
                attack.rows.len()
            ),
            ("dive-boat", 4, 10)
        );
        assert_eq!(attack.rows[0].track.text, "pirate-boat");
        // Advisory bytecode trace only. No real world, actor, timing or
        // stock IGC is executed; every intercepted native returns zero.
        use crate::script::{MAX_ARGS, Natives, Outcome, Status, Thread};
        const NAMES: [&str; 7] = [
            "get-spawner-locator",
            "igc-play-animation",
            "igc-wait",
            "send-event",
            "play-animation",
            "igc-wait-for",
            "igc-activate",
        ];
        #[derive(Default)]
        struct Trace {
            calls: Vec<(usize, Vec<u32>)>,
            errors: Vec<String>,
        }
        impl Natives for Trace {
            fn call(
                &mut self,
                _: &mut Dc,
                id: u32,
                args: &[u32; MAX_ARGS],
                argc: u32,
            ) -> Result<(u32, Status)> {
                self.calls
                    .push((id as usize, args[..argc as usize].to_vec()));
                Ok((0, Status::Continue))
            }
            fn lookup(&self, id: u32) -> Option<u32> {
                NAMES
                    .iter()
                    .position(|name| sid(name) == id)
                    .map(|i| i as u32)
            }
            fn error(&mut self, error: String) {
                self.errors.push(error);
            }
        }
        let mut trace = Trace::default();
        for row in &attack.rows {
            let IgcRowKind::Script(program) = row.kind else {
                panic!("unexpected label in first dive boat cue");
            };
            assert!(matches!(
                Thread::new(&dc, program, &[0; 3])?.run(&mut dc, &mut trace)?,
                Outcome::Returned(_)
            ));
        }
        assert!(trace.errors.is_empty(), "{:?}", trace.errors);
        assert_eq!(
            trace.calls.iter().map(|v| NAMES[v.0]).collect::<Vec<_>>(),
            [
                "get-spawner-locator",
                "igc-play-animation",
                "igc-wait",
                "send-event",
                "get-spawner-locator",
                "play-animation",
                "igc-wait-for",
                "get-spawner-locator",
                "igc-play-animation",
                "send-event",
                "igc-activate",
                "igc-wait-for",
                "igc-activate"
            ]
        );
        let trigger = attack.verified_timer_event(&dc)?.context("stock first wave timer")?;
        assert_eq!(trigger.delay, 6.);
        assert!(matches!(attack.rows[2].kind, IgcRowKind::Script(lambda) if lambda == trigger.lambda));
        let mut timer = ArmedIgcTimer::new(30., trigger);
        assert!(timer.poll(29.9).is_none());
        assert!(timer.poll(f64::NAN).is_none());
        assert!(timer.poll(35.999).is_none());
        assert!(timer.poll(36.).is_some());
        assert!(timer.poll(37.).is_none());
        assert_eq!(dc.mem.cstr(trace.calls[1].1[0])?, "pirate-boat-a-1");
        assert_eq!(dc.mem.cstr(trace.calls[1].1[1])?, "pirate-boat-a-enter");
        assert_eq!(trace.calls[2].1[0], 6_f32.to_bits());
        let stopped = cursor.tick(first, &mut world, Some(&igc), |_, _| false);
        assert!(matches!(stopped, Stop::Blocked { index: 34, .. }));
        assert_eq!(first.commands[23].action.text, "spawner-control");
        assert_eq!(cursor.groups[0].1.len(), 18);
        assert_eq!(cursor.groups[1].1.len(), 3);
        assert_eq!(cursor.limiter_regions.len(), 6);
        assert_eq!(
            cursor.limiter_regions[0],
            (
                sid("pirate-swimmer-c-a-1"),
                vec![sid("ai-exclusion-right-1")]
            )
        );
        assert_eq!(first.commands[34].action.text, "play-igc");
        assert_eq!(world.spawns, [sid("pirate-boat-a-1")]);
        assert_eq!(cursor.tick(first, &mut world, Some(&igc), |_, _| false), stopped);
        assert_eq!(world.spawns, [sid("pirate-boat-a-1")]);
        let (mut advancing, mut world) = (Cursor::default(), Probe::default());
        let mut actions = Vec::new();
        let mut dispatch = |action: Dispatch<'_>, _world: &mut dyn crate::ss::World| {
            match action {
                Dispatch::Play(cue) => {
                    actions.push((true, cue.id));
                    cue.id == sid("dive-boat-attack-a-1")
                }
                Dispatch::Message(id) => { actions.push((false, id)); false }
                Dispatch::RescueRetired(_) | Dispatch::SinkingRetired(_) => false,
            }
        };
        for now in [0., 2.999, 3.] {
            world.time = now;
            let stop = advancing.tick(first, &mut world, Some(&igc), &mut dispatch);
            if now < 3. { assert_eq!(stop, Stop::Waiting { index: 36 }); }
            else { assert!(matches!(stop, Stop::Blocked { index: 38, .. })); }
        }
        assert_eq!(actions, [
            (true, sid("dive-boat-attack-a-1")), (false, sid("hint-aim-shoot-dive-boat")),
            (true, sid("dive-boat-attack-b-1"))
        ]);
        assert_eq!(world.spawns, [sid("pirate-boat-a-1"), sid("pirate-boat-b-1")]);
        let mut corrupt = bytes;
        let at = 0x2c8; // First wave command count in this exact retail sample.
        corrupt[at..at + 4].copy_from_slice(&0u32.to_be_bytes());
        assert!(EncounterCatalog::read(&corrupt).is_err());
        Ok(())
    }
}
