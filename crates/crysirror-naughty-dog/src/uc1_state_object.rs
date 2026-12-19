// SPDX-License-Identifier: MPL-2.0
//! Original UC1 StateObject registry. These definitions are not the
//! UC2 SsProcess format. The bootstrap (0x1afe00) loads their module
//! alongside encounter definitions; the spawn receiver looks up the
//! spawner's `script` property (0x1b8478, id 0x4d95edb1).
use crate::dc::{Dc, Memory, Module, sid};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};

pub(crate) const MODULE: &str = "state-object-defines";
const STATE_OBJECT: u32 = sid("state-object");
const PROPERTY_MAP_CLASS: u32 = 0x422b_54c5;
const PROPERTY_VALUE_CLASS: u32 = 0xafe0_ddef;
const STATE_TABLE_CLASS: u32 = 0xff1f_1a9f;
const SECOND_STATE_CLASS: u32 = 0x5513_06f8;

#[derive(Clone, Debug)]
pub struct Definition {
    pub id: u32,
    pub name: String,
    pub properties: Vec<Property>,
    pub states: Vec<State>,
}

#[derive(Clone, Debug)]
pub struct Property {
    pub id: u32,
    pub name: String,
    /// Original typed value address for formats not yet interpreted.
    pub value: u32,
    /// Bit 0 is set on the stock boat's `igc-signal` property reference.
    /// Preserve the other flags instead of assigning them string semantics.
    pub value_flags: u32,
    pub text: Option<String>,
    pub value_id: u32,
}

/// Native paired state records. The nonzero second record is a separate
/// class, not an extra state or a UC2 end callback.
#[derive(Clone, Debug)]
pub struct State {
    pub primary: u32,
    pub secondary: Option<u32>,
    pub properties: Vec<Property>,
    pub transitions: Vec<Transition>,
}

#[derive(Clone, Debug)]
pub struct Transition {
    /// Stock tables contain zero here. Preserve for distinct variants.
    pub selector: u32,
    pub properties: Vec<Property>,
}
impl State {
    pub fn named(&self, id: u32) -> bool {
        self.properties
            .iter()
            .any(|p| p.id == sid("name") && p.value_id == id && p.value_flags == 0)
    }
}
impl Transition {
    pub fn on(&self, event: u32) -> bool {
        self.properties
            .iter()
            .any(|p| p.id == sid("event") && p.value_id == event && p.value_flags == 0)
    }
}

/// The native state object has six ordered slots. These are vehicle
/// occupants, not independent scene spawners or skeleton joint names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CrewSlot {
    Driver,
    Gunner,
    Passenger(u8),
}

/// Arguments to the original occupant factory. Resolve these before
/// allocating any actors: an unsupported authored value must not turn
/// into a visible placeholder occupant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CrewSpawn<'a> {
    pub slot: CrewSlot,
    pub schema: &'a str,
    pub archetype: Option<&'a str>,
    pub attach: Option<&'a str>,
    pub name: Option<&'a str>,
    pub variant: Option<&'a str>,
    pub mesh: Option<&'a str>,
    pub invincible: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiveDeckAttachment {
    pub(crate) object: u32,
    pub(crate) joint: u32,
    pub(crate) art: &'static str,
}

/// The native flag-1 path resolves the value's StringId in the source
/// spawner table (0x1b1568 -> 0x1b12f0); the map key is not that id.
/// It may also consult schema defaults. Do not silently substitute a
/// literal for a reference or invent a value for a missing schema row.
fn resolve_text<'a>(
    property: &Property,
    spawner: &'a crate::scene::SpawnerRecord,
) -> Result<Option<&'a str>> {
    let value = spawner
        .properties
        .iter()
        .find(|(key, _)| *key == property.value_id)
        .map(|(_, value)| value);
    match value {
        Some(crate::ss::Property::Str(text)) => Ok(Some(text)),
        Some(_) => anyhow::bail!(
            "UC1 StateObject reference {} is not a spawner string",
            property.name
        ),
        None => anyhow::bail!(
            "UC1 StateObject reference {} requires an unbound schema default",
            property.name
        ),
    }
}

fn property_text<'a>(
    properties: &'a [Property],
    spawner: &'a crate::scene::SpawnerRecord,
    id: u32,
) -> Result<Option<&'a str>> {
    let Some(prop) = properties.iter().find(|p| p.id == id) else {
        return Ok(None);
    };
    match prop.value_flags {
        0 => Ok(prop.text.as_deref()),
        1 => resolve_text(prop, spawner),
        _ => anyhow::bail!(
            "unsupported UC1 StateObject property kind for {}",
            prop.name
        ),
    }
}

impl Definition {
    /// 0x1b7e6c..0x1b7ea4 sets the boat platform bit from this
    /// StateObject property before binding foreground collision.
    pub(crate) fn boat_platform(&self, spawner: &crate::scene::SpawnerRecord) -> Result<bool> {
        Ok(spawner.process_type == 0x2aa0_e693
            && property_text(&self.properties, spawner, sid("platform"))? == Some("true"))
    }

    /// 1b816c and 1b81c8 resolve the two independent water-motion
    /// switches into StateObject +b69/+b68. Either native update entry
    /// reaches 1b06e0. +b5d is the separate debug selector; only the
    /// ordinary twelve-joint emitter branch is implemented here.
    pub(crate) fn dive_ordinary_wake(&self, spawner: &crate::scene::SpawnerRecord) -> Result<bool> {
        if !matches!(self.id, id if id == sid("*so-pirate-boat-new-attack*") ||
            id == sid("*so-pirate-boat-new-30cal*"))
            || spawner.art_group.as_deref() != Some("pirate-boat")
            || !matches!(spawner.process_type, 0x2aa0_e693 | 0x3f61_8896)
        {
            return Ok(false);
        }
        let property = |name| property_text(&self.properties, spawner, sid(name));
        let water=property("pirate-boat-water")?;
        let bob=property("water-bob")?;
        let debug=property("debug")?;
        if [water,bob,debug].iter().any(|x| !matches!(x, None | Some("true" | "false"))) {
            return Ok(false);
        }
        Ok((water == Some("true") || bob == Some("true")) && debug != Some("true"))
    }

    /// Both common-lane background boats use this same static idle
    /// StateObject, with no occupants or anim/motor cue in the idle row.
    pub(crate) fn mist_hull(&self, spawner: &crate::scene::SpawnerRecord) -> Result<bool> {
        if !matches!(spawner.name.as_str(), "pirate-boat-mist-1" | "pirate-boat-mist-2")
            || self.id != sid("*so-pirate-boat-new-attack*") || !self.boat_platform(spawner)?
        { return Ok(false); }
        let property = |name| property_text(&self.properties, spawner, sid(name));
        Ok(property("spawn")? == Some("idle") && property("move")? == Some("true")
            && property("pirate-boat-water")? == Some("true") && self.crew(spawner)?.is_empty()
            && self.states.iter().any(|state| state.named(sid("idle")) && state.properties.len() == 1))
    }

    /// D1 has a named scene attachment owned by its factory, not a
    /// free-standing scene spawner and not one of its crew slots.
    /// 1b78bc–1b798c resolves and registers the independent child.
    pub(crate) fn dive_deck_attachment(&self, spawner: &crate::scene::SpawnerRecord)
        -> Result<Option<DiveDeckAttachment>>
    {
        if self.id != sid("*so-pirate-boat-new-30cal*") || spawner.name != "pirate-boat-d-1"
            || spawner.process_type != 0x3f61_8896 || spawner.art_group.as_deref() != Some("pirate-boat")
        {
            return Ok(None);
        }
        let field = |key| property_text(&self.properties, spawner, sid(key));
        let (Some(name), Some(joint), Some(art)) = (field("turret-name")?, field("turret-attach")?, field("turret")?)
            else { return Ok(None) };
        if (name, joint, art) != ("dive-turret-1", "joint2", "browning30cal") {
            return Ok(None);
        }
        Ok(Some(DiveDeckAttachment { object: sid(name), joint: sid(joint), art: "browning30cal.pak" }))
    }

    /// D1's own StateObject transitions, not the other hulls' board-cmd path.
    pub(crate) fn d1_gunner_departs(&self, spawner: &crate::scene::SpawnerRecord) -> Result<bool> {
        if self.dive_deck_attachment(spawner)?.is_none()
            || property_text(&self.properties, spawner, sid("spawn"))? != Some("idle")
        { return Ok(false); }
        let [idle, attack, jump] = self.states.as_slice() else { return Ok(false); };
        let named = |state: &State, name: &str, command: Option<&str>| {
            state.named(sid(name)) && state.properties.len() == 1 + usize::from(command.is_some())
                && command.is_none_or(|cmd| state.properties.iter().any(|p| p.id == sid("crew-command")
                    && p.value_flags == 0 && p.value_id == sid(cmd)))
        };
        let transitions = |state: &State, event: &str, successor: &str| {
            matches!(state.transitions.as_slice(), [edge] if edge.on(sid(event))
                && edge.selector == 0 && edge.properties.len() == 2
                && edge.properties.iter().any(|p| p.id == sid("state") && p.value_flags == 0
                    && p.value_id == sid(successor)))
        };
        Ok(named(idle, "idle", None) && transitions(idle, "go-attack", "attack")
            && named(attack, "attack", Some("attack")) && transitions(attack, "jump-off", "jump")
            && named(jump, "jump", Some("jump")) && jump.transitions.is_empty())
    }

    /// Native 0x1b6ec0 through 0x1b7570: default four numbered slots;
    /// driver and gunner are independent of the count (0x1b73d8).
    /// The numeric gate never creates an occupant without a schema row.
    /// The optional turret is a different child, initialized before these
    /// six slots (0x1b78bc); it is not a crew member.
    pub fn crew<'a>(
        &'a self,
        spawner: &'a crate::scene::SpawnerRecord,
    ) -> Result<Vec<CrewSpawn<'a>>> {
        let property = |id| property_text(&self.properties, spawner, id);
        let count = property(sid("crew-count"))?
            .map(str::parse::<usize>)
            .transpose()
            .context("invalid UC1 crew-count")?
            .unwrap_or(4);
        let mut result = Vec::with_capacity(6);
        for (at, prefix) in ["driver", "gunner", "crew-0", "crew-1", "crew-2", "crew-3"]
            .into_iter()
            .enumerate()
        {
            let slot = match at {
                0 => CrewSlot::Driver,
                1 => CrewSlot::Gunner,
                n if n - 2 < count => CrewSlot::Passenger((n - 2) as u8),
                _ => break,
            };
            let Some(schema) = property(sid(prefix))? else {
                continue;
            };
            let field = |suffix| property(sid(&format!("{prefix}-{suffix}")));
            result.push(CrewSpawn {
                slot,
                schema,
                archetype: field("archetype")?,
                attach: field("attach")?,
                name: field("name")?,
                variant: field("var")?,
                mesh: field("mesh")?,
                invincible: field("invincible")?,
            });
        }
        Ok(result)
    }
}

pub(crate) const DIVE_WHEELHOUSE_ID: u32 = sid("dive-boat-wheelhouse-particle-rig-1");
pub(crate) const DIVE_WHEELHOUSE_ART: &str = "diveboat-particle-rig";

/// The authored wheelhouse rig's state/clip pairs. The receiver resolves
/// current state first; changing an event hash alone cannot skip a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiveWheelhouseRig {
    clips: [u32; 5],
}
impl DiveWheelhouseRig {
    pub(crate) const NAMES: [&str; 5] = ["idle", "smoke", "fire1", "fire2", "fire3"];
    pub(crate) fn read(definition: &Definition, spawner: &crate::scene::SpawnerRecord)
        -> Option<Self>
    {
        use crate::ss::Property::Str;
        let prop = |id| spawner.properties.iter().find_map(|(key, value)| match value {
            Str(text) if *key == id => Some(text.as_str()),
            _ => None,
        });
        let matches = |prop: &Property, name: &str, value: &str|
            prop.id == sid(name) && prop.value_flags == 0
            && prop.text.as_deref() == Some(value) && prop.value_id == sid(value);
        let requested = "*so-dive-boat-wheelhouse-particle-rig*";
        if spawner.name != "dive-boat-wheelhouse-particle-rig-1"
            || spawner.art_group.as_deref() != Some(DIVE_WHEELHOUSE_ART)
            || spawner.process_type != 0xea68_3b0a
            || prop(sid("script")) != Some(requested)
            || prop(sid("task-node")) != Some("dive-boat")
            || prop(sid("task-sub-node")) != Some("encounter-common")
            || definition.id != sid(requested)
            || !matches!(definition.properties.as_slice(), [p] if matches(p, "spawn", "idle"))
            || definition.states.len() != Self::NAMES.len()
        {
            return None;
        }
        for (i, (&name, state)) in Self::NAMES.iter().zip(&definition.states).enumerate() {
            if !matches!(state.properties.as_slice(), [nm, anim]
                if matches(nm, "name", name) && matches(anim, "anim", name))
            {
                return None;
            }
            if let Some(next) = Self::NAMES.get(i + 1) {
                if state.secondary.is_none() || !matches!(state.transitions.as_slice(), [edge]
                    if edge.selector == 0 && matches!(edge.properties.as_slice(), [state, event]
                        if matches(state, "state", next) && matches(event, "event", next)))
                {
                    return None;
                }
            } else if !state.transitions.is_empty() {
                return None;
            }
        }
        Some(Self { clips: Self::NAMES.map(sid) })
    }

    pub(crate) fn initial_clip(self) -> u32 { self.clips[0] }

    pub(crate) fn next(self, state: usize, event: u32) -> Option<(usize, u32)> {
        let next = state.checked_add(1)?;
        let clip = *self.clips.get(next)?;
        (clip == event).then_some((next, clip))
    }
}

/// Authored Dive Boat props with an idle animation and terminal event
/// edges. State animation, camera effects, and the subsequent OldPlayer
/// cover-edge notification are separate native operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiveProp {
    Crane,
    CrateStack,
    DeckPlate,
}
impl DiveProp {
    pub(crate) const INITIAL: u32 = sid("idle");

    pub(crate) fn read(def: &Definition, spawner: &crate::scene::SpawnerRecord) -> Option<Self> {
        match spawner.art_group.as_deref() {
            Some("crane") => Self::crane(def, spawner),
            Some("diveboat-cratestack") if matches!(spawner.name.as_str(),
                "dive-boat-cratestack-1" | "dive-boat-cratestack-2" | "dive-boat-cratestack-3")
                && spawner.process_type == 0xe366_9e7f => Self::CrateStack.exploder(def, spawner, "explode"),
            Some("groundplate") if matches!(spawner.name.as_str(), "dive-boat-groundplate-1" | "dive-boat-groundplate-2"
                | "dive-boat-groundplate-3" | "dive-boat-groundplate-4" | "dive-boat-groundplate-5"
                | "dive-boat-groundplate-6" | "dive-boat-groundplate-7" | "dive-boat-groundplate-8")
                && spawner.process_type == 0x4c8d_6a4c => Self::DeckPlate.exploder(def, spawner, "blowoff"),
            Some("groundplate-round") if matches!(spawner.name.as_str(), "dive-boat-groundplate-round-1"
                | "dive-boat-groundplate-round-2" | "dive-boat-groundplate-round-3")
                && spawner.process_type == 0x4c8d_6a4c => Self::DeckPlate.exploder(def, spawner, "blowoff"),
            _ => None,
        }
    }

    fn crane(def: &Definition, spawner: &crate::scene::SpawnerRecord) -> Option<Self> {
        use crate::ss::Property::Str;
        let known = "*so-crane*";
        if !matches!(spawner.name.as_str(), "crane-1" | "crane-2")
            || spawner.art_group.as_deref() != Some("crane") || spawner.process_type != 0x57b1_6f7d
            || def.name != "so-crane" || def.id != sid(known)
            || !matches!(spawner.properties.as_slice(), [(id, Str(name))] if *id == sid("script") && name == known)
        {
            return None;
        }
        let exact = |p: &Property, key: &str, value: &str| p.id == sid(key)
            && p.value_flags == 0 && p.text.as_deref() == Some(value) && p.value_id == sid(value);
        if !matches!(def.properties.as_slice(), [spawn] if exact(spawn, "spawn", "idle")) {
            return None;
        }
        let [idle, collapse, damaged] = def.states.as_slice() else { return None; };
        if !matches!(idle.properties.as_slice(), [name, clip]
            if exact(name, "name", "idle") && exact(clip, "anim", "idle")) || idle.secondary.is_none() {
            return None;
        }
        let [to_damage, to_collapse] = idle.transitions.as_slice() else { return None; };
        for (transition, event, target) in [(to_damage, "rpg-hit-damaged", "damaged"),
            (to_collapse, "rpg-hit-collapse", "collapse")]
        {
            if transition.selector != 0 || !matches!(transition.properties.as_slice(), [state, on]
                if exact(state, "state", target) && exact(on, "event", event))
            {
                return None;
            }
        }
        for (state, requested) in [(collapse, "collapse"), (damaged, "damaged")] {
            if !state.transitions.is_empty() || !matches!(state.properties.as_slice(), [name, clip, barrel, rumble, delay]
                if exact(name, "name", requested) && exact(clip, "anim", requested)
                && exact(barrel, "no-explosion", "*dummy-barrel-settings*")
                && exact(rumble, "rumble", "*crane-destroy-igc*") && exact(delay, "rumble-delay", "2.5"))
            {
                return None;
            }
        }
        Some(Self::Crane)
    }

    fn exploder(self, def: &Definition, spawner: &crate::scene::SpawnerRecord, terminal_clip: &str) -> Option<Self> {
        let script = "*so-dive-boat-exploder*";
        if spawner.parent.is_some() || def.id != sid(script)
            || property_text(&def.properties, spawner, sid("spawn")).ok()?? != "idle"
            || property_text(&def.properties, spawner, sid("nav-blocker")).ok()?? != "disable"
            || def.properties.len() != 2
            || !spawner.properties.iter().any(|(id, value)| *id == sid("script")
                && matches!(value, crate::ss::Property::Str(value) if value == script))
        {
            return None;
        }
        let [idle, broken, exploded] = def.states.as_slice() else { return None; };
        if !idle.named(Self::INITIAL) || idle.text(spawner, sid("anim")).ok()?? != "idle"
            || idle.secondary.is_none() || idle.transitions.len() != 2
        {
            return None;
        }
        for (state, name, event) in [(broken, "break", "trigger-break"), (exploded, "explode", "trigger-explode")] {
            if !state.named(sid(name)) || !state.transitions.is_empty()
                || state.text(spawner, sid("anim")).ok()?? != terminal_clip
                || !state.properties.iter().any(|p| p.id == sid("anim") && p.value_flags == 1
                    && p.value_id == sid("exploder-anim"))
                || !state.properties.iter().any(|p| p.id == sid("camera-shake")
                    && p.value_flags == 2 && p.value_id == sid("rand"))
                || !idle.transitions.iter().any(|edge| edge.selector == 0 && edge.on(sid(event))
                    && matches!(property_text(&edge.properties, spawner, sid("state")), Ok(Some(value)) if value == name))
            {
                return None;
            }
        }
        // Retail 1b37a8 resolves the nav-blocker property independently
        // from the state animation. Its disable branch 1b59c4 -> 132cb8
        // clears a separately owned blocker field, not the art joint.
        Some(self)
    }

    pub(crate) fn clips(self) -> &'static [&'static str] {
        match self {
            Self::Crane => &["idle", "collapse", "damaged"],
            Self::CrateStack => &["idle", "explode"],
            Self::DeckPlate => &["idle", "blowoff"],
        }
    }

    /// Logical state and animation are distinct: the two stock
    /// exploder states reference the same per-spawner authored clip.
    pub(crate) fn select(self, current: u32, event: u32) -> Option<(u32, u32)> {
        if current != Self::INITIAL { return None; }
        match (self, event) {
            (Self::Crane, e) if e == sid("rpg-hit-collapse") => Some((sid("collapse"), sid("collapse"))),
            (Self::Crane, e) if e == sid("rpg-hit-damaged") => Some((sid("damaged"), sid("damaged"))),
            (Self::CrateStack, e) if e == sid("trigger-break") => Some((sid("break"), sid("explode"))),
            (Self::CrateStack, e) if e == sid("trigger-explode") => Some((sid("explode"), sid("explode"))),
            (Self::DeckPlate, e) if e == sid("trigger-break") => Some((sid("break"), sid("blowoff"))),
            (Self::DeckPlate, e) if e == sid("trigger-explode") => Some((sid("explode"), sid("blowoff"))),
            _ => None,
        }
    }
}

impl State {
    /// Resolve a literal or authored spawner reference, e.g. the original
    /// boat's dead state targets the caller's own IGC, not a global cue.
    pub fn text<'a>(
        &'a self,
        spawner: &'a crate::scene::SpawnerRecord,
        id: u32,
    ) -> Result<Option<&'a str>> {
        property_text(&self.properties, spawner, id)
    }
}

/// Exact stock A-0 gate pair state contract. Do not use its checkpoint
/// final pose as a substitute for synchronizing the playable IGC tracks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GatePlacement<'a> {
    pub gate: &'a crate::scene::SpawnerRecord,
    pub lock: &'a crate::scene::SpawnerRecord,
    pub monitor: &'a str,
    pub fallen_gate_clip: &'a str,
    pub fallen_lock_clip: &'a str,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RestoredGateActor {
    pub id: u32,
    pub clip: String,
    pub collision: bool,
}

impl<'a> GatePlacement<'a> {
    pub(crate) fn restored(&self, dc: &Dc, tasks: &crate::task::Graph) -> Result<bool> {
        tasks.uc1_named_task_complete(dc, self.monitor)
    }

    pub(crate) fn restored_actors(&self) -> [RestoredGateActor; 2] {
        [
            RestoredGateActor { id: sid(&self.gate.name), clip: self.fallen_gate_clip.into(), collision: true },
            RestoredGateActor { id: sid(&self.lock.name), clip: self.fallen_lock_clip.into(), collision: false },
        ]
    }

    /// Confirm the instance IDs, property references, named state rows and
    /// conditional edge directly against this disc's level + DC modules.
    pub(crate) fn read(
        gate: &'a crate::scene::SpawnerRecord,
        lock: &'a crate::scene::SpawnerRecord,
        gate_def: &'a Definition,
        lock_def: &'a Definition,
    ) -> Result<Option<Self>> {
        use crate::ss::Property::Str;
        let prop = |s: &'a crate::scene::SpawnerRecord, property| match s.properties
            .iter().find(|(id, _)| *id == property).map(|(_, value)| value) {
            Some(Str(text)) => Some(text.as_str()),
            _ => None,
        };
        if (gate.name.as_str(), gate.art_group.as_deref(), gate.process_type)
                != ("jungle-gate-9", Some("jungle-gate"), 0x2b80_cc44)
            || (lock.name.as_str(), lock.art_group.as_deref(), lock.process_type)
                != ("doorlock-1", Some("doorlock"), 0x14eb_6551)
            || gate.parent.is_some() || lock.parent.is_some()
            || (gate_def.id, lock_def.id) != (sid("*so-jungle-gate*"), sid("*so-doorlock*"))
            || prop(gate, sid("script")) != Some("*so-jungle-gate*")
            || prop(lock, sid("script")) != Some("*so-doorlock*")
        {
            return Ok(None);
        }
        let Some(monitor) = prop(gate, sid("monitor-task"))
            .filter(|s| *s == "jungle-a-0-pre-gate" && prop(lock, sid("monitor-task")) == Some(*s))
        else { return Ok(None); };
        let (Some(gate_idle), Some(lock_idle), Some(opened), Some(fallen), Some(done)) = (
            gate_def.states.iter().find(|s| s.named(sid("idle"))),
            lock_def.states.iter().find(|s| s.named(sid("idle"))),
            gate_def.states.iter().find(|s| s.named(sid("opened"))),
            gate_def.states.iter().find(|s| s.named(sid("fallen"))),
            lock_def.states.iter().find(|s| s.named(sid("done"))),
        ) else { return Ok(None); };
        let edge = |from: &State, on, to, task: bool| from.transitions.iter().any(|t|
            t.selector == 0 && t.on(on) && t.properties.iter().any(|p|
                p.id == sid("state") && p.value_flags == 0 && p.value_id == to)
                && t.properties.len() == 2 + usize::from(task)
                && (!task || t.properties.iter().any(|p| p.id == sid("task-complete?")
                    && p.value_flags == 1 && p.value_id == sid("monitor-task"))));
        if property_text(&gate_def.properties, gate, sid("spawn"))? != Some("idle")
            || property_text(&lock_def.properties, lock, sid("spawn"))? != Some("idle")
            || gate_idle.text(gate, sid("spawn"))? != Some("doorlock")
            || gate_idle.text(gate, sid("navmesh"))? != Some("block")
            || opened.text(gate, sid("navmesh"))? != Some("unblock")
            || fallen.text(gate, sid("navmesh"))? != Some("unblock")
            || !edge(gate_idle, sid("open"), sid("opened"), false)
            || !edge(gate_idle, sid("always"), sid("fallen"), true)
            || !edge(lock_idle, sid("always"), sid("done"), true)
            || fallen.text(gate, sid("anim-phase"))? != Some("1.0")
            || done.text(lock, sid("anim-phase"))? != Some("1.0")
            // 0x1b2f40 -> 0x1b2f58: present but empty (SID 0)
            // disables collision; absent leaves the caller's body unchanged.
            || done.text(lock, sid("collision"))? != Some("")
            || fallen.text(gate, sid("collision"))?.is_some()
        {
            return Ok(None);
        }
        let (Some(fallen_gate_clip), Some(fallen_lock_clip)) =
            (fallen.text(gate, sid("anim"))?, done.text(lock, sid("anim"))?) else {
                return Ok(None);
            };
        Ok(Some(Self { gate, lock, monitor, fallen_gate_clip, fallen_lock_clip }))
    }
}

/// The Temple entrance statue's attributed model and two-state contract.
pub(crate) const TEMPLE_ENTRANCE_ART:&str="temple-entrance-expose";
pub(crate) const TEMPLE_ENTRANCE_SPAWNER:&str="temple-entrance-expose-2";
pub(crate) const TEMPLE_ENTRANCE_TASK:&str="temple-0-break-entrance";
pub(crate) fn temple_entrance_statue(def:&Definition,spawn:&crate::scene::SpawnerRecord)->Result<bool>{
    if spawn.name!=TEMPLE_ENTRANCE_SPAWNER || spawn.art_group.as_deref()!=Some(TEMPLE_ENTRANCE_ART)
        || spawn.process_type!=sid(TEMPLE_ENTRANCE_ART) || def.id!=sid("*so-temple-entrance-expose*")
    {return Ok(false);}
    let [idle,done]=def.states.as_slice() else{return Ok(false)};
    if !idle.named(sid("idle")) || !done.named(sid("done")) || idle.transitions.len()!=2
        || !done.transitions.is_empty() || idle.text(spawn,sid("anim"))?!=Some("idle")
        || property_text(&def.properties,spawn,sid("spawn"))?!=Some("idle")
        || property_text(&def.properties,spawn,sid("nav-blocker"))?!=Some("disable")
        || done.text(spawn,sid("anim"))?!=Some("push-chunk")
        || done.text(spawn,sid("anim-phase"))?!=Some("1.0")
        || done.text(spawn,sid("collision"))?!=Some("col_end")
    {return Ok(false);}
    let edge=|event:&str,monitor:Option<&str>|idle.transitions.iter().any(|t|t.selector==0
        && t.on(sid(event)) && t.properties.len()==2+usize::from(monitor.is_some())
        && t.properties.iter().any(|p|p.id==sid("state") && p.value_flags==0 && p.value_id==sid("done"))
        && monitor.is_none_or(|task|t.properties.iter().any(|p|p.id==sid("task-complete?")
            && p.value_flags==0 && p.value_id==sid(task) && p.text.as_deref()==Some(task))));
    Ok(edge("go-done",None) && edge("always",Some(TEMPLE_ENTRANCE_TASK)))
}

/// Temple 0B's collapsing footing is not the push-statue StateObject.
pub(crate) const TEMPLE_CRUMBLE_ART:&str="temple-crumble-block";
pub(crate) const TEMPLE_CRUMBLE_SPAWNER:&str="temple-crumble-block-1";
pub(crate) const TEMPLE_CRUMBLE_TASK:&str="temple-0-temple-found";

/// The two action entries share a clip but do not share input ownership.
/// Only the standing event freezes and sticks the player to the actor.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct TempleCrumble {
    pub(crate) freeze_standing:f32,
}

impl TempleCrumble{
    pub(crate) fn read(def:&Definition,spawn:&crate::scene::SpawnerRecord)->Result<Option<Self>>{
        if spawn.name!=TEMPLE_CRUMBLE_SPAWNER || spawn.art_group.as_deref()!=Some(TEMPLE_CRUMBLE_ART)
            || def.id!=sid("*so-temple-crumble-block*") || spawn.process_type!=sid(TEMPLE_CRUMBLE_ART)
        {return Ok(None);}
        let [idle,normal,fast,done]=def.states.as_slice() else{return Ok(None)};
        let state_properties=|state:&State,values:&[(&str,&str)]|->Result<bool>{
            if state.properties.len()!=values.len()+1{return Ok(false);}
            for &(k,v) in values{
                if state.text(spawn,sid(k))?!=Some(v){return Ok(false);}
            }
            Ok(true)
        };
        if ![idle,normal,fast,done].iter().zip(["idle","crumble","fast-crumble","done"])
            .all(|(a,n)|a.named(sid(n)))
            || property_text(&def.properties,spawn,sid("spawn"))?!=Some("idle")
            || !state_properties(idle,&[("anim","idle"),("cant-climb","true"),("stop-hanging","on")])?
            || !state_properties(normal,&[("anim","crumble"),("cant-climb","true"),("stop-hanging","on"),
                ("freeze-player","1.25"),("sticky-player","on")])?
            || !state_properties(fast,&[("anim","crumble"),("cant-climb","true"),("stop-hanging","on")])?
            || !state_properties(done,&[("anim","crumble"),("igc-signal","crumble-block"),("igc-signal-name","block-in-place"),
                ("anim-phase","1.0"),("stick-player","off")])?
            || idle.transitions.len()!=3 || normal.transitions.len()!=1 || fast.transitions.len()!=1 || !done.transitions.is_empty()
        {return Ok(None);}
        let edge=|state:&State,event,target,monitor:bool|state.transitions.iter().any(|t|t.selector==0
            && t.on(sid(event)) && t.properties.len()==2+usize::from(monitor)
            && t.properties.iter().any(|p|p.id==sid("state") && p.value_flags==0 && p.value_id==sid(target))
            && (!monitor || t.properties.iter().any(|p|p.id==sid("task-complete?") && p.value_flags==0
                && p.value_id==sid(TEMPLE_CRUMBLE_TASK) && p.text.as_deref()==Some(TEMPLE_CRUMBLE_TASK))));
        if !edge(idle,"standing-on","crumble",false) || !edge(idle,"crumble","fast-crumble",false)
            || !edge(idle,"always","done",true) || !edge(normal,"animation-overflowed","done",false)
            || !edge(fast,"animation-overflowed","done",false)
        {return Ok(None);}
        Ok(Some(Self{freeze_standing:1.25}))
    }
}

/// The C/E/F ship sequence enters only a temporary command state
/// for boarding, then returns to idle. The final kill-me enters
/// death-state, where the original property kills this hull only.
/// This certifies the receiver path, not boarder AI or attachment.
pub(crate) fn boarding_hull(
    definition: &Definition, spawner: &crate::scene::SpawnerRecord,
) -> Result<bool> {
    let cue = match spawner.name.as_str() {
        "pirate-boat-c-1" => "dive-boat-attack-c-1",
        "pirate-boat-e-1" => "dive-boat-attack-e-1",
        "pirate-boat-e-2" => "dive-boat-attack-e-2",
        "pirate-boat-f-1" => "dive-boat-attack-f-1",
        _ => return Ok(false),
    };
    if spawner.process_type != 0x2aa0_e693 || definition.id != sid("*so-pirate-boat-new-attack*")
        || !spawner.properties.iter().any(|(k, v)| *k == 0xb5ef_bdc1
            && matches!(v, crate::ss::Property::Str(name) if name == cue))
    {
        return Ok(false);
    }
    let (Some(idle), Some(board), Some(death)) = (
        definition.states.iter().find(|st| st.named(sid("idle"))),
        definition.states.iter().find(|st| st.named(sid("board-cmd"))),
        definition.states.iter().find(|st| st.named(sid("death-state"))),
    ) else { return Ok(false); };
    let transition = |source: &State, event, target| source.transitions.iter().filter(|tr|
        tr.selector == 0 && tr.on(event)
            && tr.properties.len() == 2
            && tr.properties.iter().any(|p| p.id == sid("state") && p.value_flags == 0
                && p.value_id == target)).count() == 1;
    Ok(property_text(&definition.properties, spawner, sid("spawn"))? == Some("idle")
        && transition(idle, sid("board-cmd"), sid("board-cmd"))
        && board.text(spawner, sid("crew-command"))? == Some("board-dive-boat")
        && transition(board, sid("always"), sid("idle"))
        && transition(idle, sid("kill-me"), sid("death-state"))
        && death.text(spawner, sid("kill"))? == Some("me"))
}

pub(crate) type Catalog = HashMap<u32, Definition>;

pub(crate) fn read(module: &Module, mem: &Memory) -> Result<Catalog> {
    let in_module = |a: u32, n: u32| {
        ensure!(
            a.checked_sub(module.base)
                .and_then(|n0| n0.checked_add(n))
                .is_some_and(|end| end <= module.len),
            "UC1 StateObject record outside module"
        );
        Ok(())
    };
    let tagged = |a: u32, id: u32, n: u32| -> Result<()> {
        let tag = a.checked_sub(4).context("UC1 StateObject class address")?;
        in_module(tag, n + 4)?;
        ensure!(mem.u32(tag)? == id, "UC1 StateObject class mismatch");
        Ok(())
    };
    let string = |pointer: u32| -> Result<String> {
        in_module(pointer, 1)?;
        let value = mem.cstr(pointer)?;
        in_module(pointer, u32::try_from(value.len())? + 1)?;
        Ok(value)
    };
    let properties = |header: u32| -> Result<Vec<Property>> {
        tagged(header, PROPERTY_MAP_CLASS, 8)?;
        let (n, table) = (mem.u32(header)?, mem.u32(header + 4)?);
        ensure!(n <= 256, "UC1 StateObject property count");
        in_module(table, n * 12)?;
        let mut properties = Vec::with_capacity(n as usize);
        for i in 0..n {
            let row = table + 12 * i;
            let name = string(mem.u32(row)?)?;
            let id = mem.u32(row + 4)?;
            ensure!(sid(&name) == id, "UC1 StateObject property key");
            let value = mem.u32(row + 8)?;
            tagged(value, PROPERTY_VALUE_CLASS, 12)?;
            let value_pointer = mem.u32(value + 4)?;
            let text = if value_pointer == 0 {
                None
            } else {
                Some(string(value_pointer)?)
            };
            properties.push(Property {
                id,
                name,
                value,
                value_flags: mem.u32(value)?,
                text,
                value_id: mem.u32(value + 8)?,
            });
        }
        Ok(properties)
    };
    let mut result = HashMap::new();
    for &(id, at) in &module.entries {
        if mem.type_of(at)? != STATE_OBJECT {
            continue;
        }
        tagged(at, sid("StateObject"), 20)?;
        let name = string(mem.u32(at)?)?;
        // Seven stock exports deliberately alias a different internal
        // name. Like the original lookup, use the dictionary key.
        ensure!(!name.is_empty(), "empty UC1 StateObject name");
        let object_properties = properties(mem.u32(at + 4)?)?;
        let mut seen = HashSet::new();
        ensure!(
            object_properties.iter().all(|p| seen.insert(p.id)),
            "duplicate UC1 StateObject property"
        );
        let state_header = mem.u32(at + 8)?;
        tagged(state_header, STATE_TABLE_CLASS, 8)?;
        let (sn, st) = (mem.u32(state_header)?, mem.u32(state_header + 4)?);
        ensure!(sn <= 256, "UC1 StateObject state count");
        in_module(st, sn * 8)?;
        let mut states = Vec::with_capacity(sn as usize);
        for i in 0..sn {
            let row = st + 8 * i;
            let (primary, secondary) = (mem.u32(row)?, mem.u32(row + 4)?);
            let primary_properties = properties(primary)?;
            let mut transitions = Vec::new();
            if secondary != 0 {
                tagged(secondary, SECOND_STATE_CLASS, 8)?;
                let (count, table) = (mem.u32(secondary)?, mem.u32(secondary + 4)?);
                ensure!(count <= 256, "UC1 StateObject transition count");
                in_module(table, count * 8)?;
                for j in 0..count {
                    let at = table + j * 8;
                    transitions.push(Transition {
                        selector: mem.u32(at)?,
                        properties: properties(mem.u32(at + 4)?)?,
                    });
                }
            }
            states.push(State {
                primary,
                secondary: (secondary != 0).then_some(secondary),
                properties: primary_properties,
                transitions,
            });
        }
        ensure!(
            result
                .insert(
                    id,
                    Definition {
                        id,
                        name,
                        properties: object_properties,
                        states
                    }
                )
                .is_none(),
            "duplicate UC1 StateObject"
        );
    }
    Ok(result)
}

#[cfg(test)]
#[test]
#[ignore = "uses the owner-installed UC1 retail DC folder"]
fn uc1_original_state_object_sources_bind_boat_crew_and_keep_state_records_separate() -> Result<()>
{
    let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
    let bytes = std::fs::read(
        std::path::Path::new(&root)
            .join("dc1")
            .join(format!("{MODULE}.bin")),
    )?;
    let mut dc = crate::dc::Dc::default();
    let module = dc.load(sid(MODULE), &bytes)?.clone();
    let catalog = read(&module, &dc.mem)?;
    assert_eq!(catalog.len(), 219);
    assert_eq!(
        catalog.values().map(|d| d.properties.len()).sum::<usize>(),
        381
    );
    assert_eq!(catalog.values().map(|d| d.states.len()).sum::<usize>(), 795);
    let captain = &catalog[&sid("*so-pirate-boat-new-attack*")];
    assert_eq!((captain.properties.len(), captain.states.len()), (18, 8));
    assert_eq!(captain.properties[0].name, "spawn");
    assert!(
        captain
            .properties
            .iter()
            .any(|p| p.id == sid("crew-0-mesh"))
    );
    assert!(
        captain
            .properties
            .iter()
            .any(|p| p.id == sid("crew-1-archetype"))
    );
    assert_eq!(
        captain
            .states
            .iter()
            .filter(|state| state.secondary.is_some())
            .count(),
        7
    );
    assert_eq!(
        catalog
            .values()
            .flat_map(|d| &d.states)
            .map(|s| s.transitions.len())
            .sum::<usize>(),
        813
    );
    let idle = captain
        .states
        .iter()
        .find(|s| s.named(sid("idle")))
        .context("original idle state")?;
    let attack = idle
        .transitions
        .iter()
        .find(|t| t.on(sid("attack-cmd")))
        .context("original branch on attack-cmd")?;
    let next = attack
        .properties
        .iter()
        .find(|p| p.id == sid("state"))
        .context("original transition target")?
        .value_id;
    let attack = captain
        .states
        .iter()
        .find(|s| s.named(next))
        .context("original attack state")?;
    assert_eq!(
        attack
            .properties
            .iter()
            .find(|p| p.id == sid("crew-command"))
            .and_then(|p| p.text.as_deref()),
        Some("attack")
    );
    let dead = captain
        .states
        .iter()
        .find(|s| s.named(sid("dead")))
        .context("original crew-death state")?;
    let signal = dead
        .properties
        .iter()
        .find(|p| p.id == sid("igc-signal"))
        .context("original IGC signal reference")?;
    assert_eq!(
        (signal.value_flags, signal.text.as_deref(), signal.value_id),
        (1, Some("igc"), sid("igc"))
    );
    assert!(
        catalog[&sid("*so-crane*")]
            .states
            .iter()
            .any(|state| state.secondary.is_none())
    );
    assert_eq!(
        catalog[&sid("*so-fort-english-helmet*")].name,
        "so-fort-floodlight"
    );
    Ok(())
}
