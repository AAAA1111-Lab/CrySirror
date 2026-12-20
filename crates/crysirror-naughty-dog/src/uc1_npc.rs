// SPDX-License-Identifier: MPL-2.0
//! Original UC1 NPC appearance data is embedded in ai.bin's default
//! scenario, not the sequel's character/appearance registries.
use crate::dc::{Memory, Module, sid};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

const SCENARIO: u32 = 0x43e3_0fe6;
const ARCHETYPE: u32 = 0xc2d3_ff20;
const MODELS: u32 = 0x12fa_3a7a;
pub(crate) const DEFAULTS: u32 = sid("*ai-scenario-defaults*");

#[derive(Clone, Debug)]
pub struct Archetype {
    pub name: String,
    pub models: Vec<String>,
    pub model_flags: u32,
    /// Archetype +0x20 copied by 0x3cf4e8 to live NPC +0x2818.
    pub skills: u32,
    pub(crate) vitality: VitalityPreset,
    pub(crate) initial_weapon: Option<InitialWeapon>,
    pub(crate) ordinary_vision: Option<OrdinaryVisionCone>,
}

/// BCAS20024 0x3cf4b4..0x3cf4d0 -> 0x4050f0 installs
/// archetype +0x3c as both current/maximum, +0x40 as recovery per
/// second and +0x44 as a truncated count of 300 Hz guest ticks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct VitalityPreset {
    pub(crate) maximum: f32,
    pub(crate) recovery: f32,
    pub(crate) delay_ticks: u64,
}

impl VitalityPreset {
    fn read(mem: &Memory, record: u32) -> Result<Self> {
        let maximum = f32::from_bits(mem.u32(record + 0x3c)?);
        let recovery = f32::from_bits(mem.u32(record + 0x40)?);
        let delay_seconds = f32::from_bits(mem.u32(record + 0x44)?);
        let delay = delay_seconds * 300.;
        ensure!(maximum.is_finite() && recovery.is_finite() && delay.is_finite()
            && delay >= 0. && (delay as f64) < i64::MAX as f64,
            "unsupported UC1 NPC vitality preset");
        Ok(Self { maximum, recovery, delay_ticks: delay.trunc() as u64 })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Vitality {
    pub(crate) preset: VitalityPreset,
    pub(crate) current: f32,
    pub(crate) can_die: bool,
    last_damage: u64,
}

impl Vitality {
    pub(crate) const fn born(preset: VitalityPreset) -> Self {
        Self { preset, current: preset.maximum, can_die: true, last_damage: 0 }
    }
    pub(crate) fn advance(&mut self, tick: u64, dt: f32) {
        // 0x405268 recovers only while still alive and below the original
        // maximum, once elapsed ticks reach the configured delay; its FMA
        // may not be replaced by the sequel's integral point component.
        if dt.is_finite() && dt >= 0. && self.current > 0. && self.current < self.preset.maximum
            && self.preset.recovery.abs() > 0.
            && tick.checked_sub(self.last_damage).is_some_and(|age| age >= self.preset.delay_ticks)
        {
            self.current = self.preset.recovery.mul_add(dt, self.current).min(self.preset.maximum);
        }
    }

    // 0x405170 -> 0x405108 applies a resolved game damage amount
    // and tests for <=0. Do not use this to infer an original hit.
    pub(crate) fn apply_resolved_damage(&mut self, amount: f32, tick: u64) -> bool {
        self.last_damage = tick;
        self.current -= amount;
        if !self.can_die { self.current = self.current.max(0.01); }
        self.current <= 0.
    }
}

/// An exact resident target acquired before a contact is resolved.
/// A subsequent actor with the same spawner name cannot receive it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SwimmerReceiver {
    pub(crate) name: u32,
    pub(crate) generation: u64,
    pub(crate) entity: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DamageState { Survived, Defeated }

/// The target row of an ordinary UC1 NPC. BCAS20024
/// `3da964` reads row+24 as the signed query slot; no assignment does
/// not count as either visibility or occlusion. Actor incarnations are
/// separate from the native query's result word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SightOwner {
    pub(crate) entity: u32,
    pub(crate) generation: u64,
}

/// BCAS20024 3DBD0C..38/3DBEA8..E8 ordinary LOS job, not the
/// projectile's ray or the 786 support sphere. The ordinary no-selector
/// cohort leaves the registered shape selector at the initialized -1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SightRayFilter;

impl SightRayFilter {
    pub(crate) const CATEGORY: u32 = 0x0d12;
    pub(crate) const PACKED: [u8; 16] = [
        0, 0, 0x0d, 0x12, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 1, 0, 0, 0,
    ];

    pub(crate) fn accepts(self, registered_d0: u32, pat: u16) -> bool {
        registered_d0 & Self::CATEGORY != 0 && pat & 0x0100 == 0
    }
}

/// 3C73D0 sees two distinct original inputs: the manually maintained
/// Focusable +32 point and Targetable's first active posed spot. The
/// latter is not always the default, even for the same live player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlayerSightSpots {
    pub(crate) focusable_20: Option<glam::Vec3>,
    pub(crate) active_targetable_10: Option<glam::Vec3>,
}

impl PlayerSightSpots {
    pub(crate) const CAMERA_CONE_DOT: f32 = f32::from_bits(0x3f7d_cf55);

    pub(crate) fn select(self, special_mode: bool, posed_npc_shoulder_camera_dot: Option<f32>)
        -> Option<glam::Vec3>
    {
        // Native fcmpu 7,dot,cut at 3C7578; bf 28 jumps to the
        // Focusable fallback if "less" is false, including equality.
        let prefer_spot = special_mode || posed_npc_shoulder_camera_dot
            .filter(|dot| dot.is_finite())? < Self::CAMERA_CONE_DOT;
        let selected = if prefer_spot {
            self.active_targetable_10.or(self.focusable_20)
        } else {
            self.focusable_20
        };
        selected.filter(|p| p.is_finite())
    }
}

#[test]
fn uc1_native_ordinary_los_packed_filter_and_target_branches_are_distinct() {
    use glam::Vec3;
    let focus = Vec3::new(4., 8., 15.);
    let chest = Vec3::new(5., 8., 14.);
    let spots = PlayerSightSpots { focusable_20: Some(focus), active_targetable_10: Some(chest) };
    let cut = PlayerSightSpots::CAMERA_CONE_DOT;
    assert_eq!(spots.select(false, Some(cut)), Some(focus));
    assert_eq!(spots.select(false, Some(f32::from_bits(cut.to_bits() - 1))), Some(chest));
    assert_eq!(spots.select(false, None), None, "unavailable camera is not a fallback branch");
    assert_eq!(spots.select(true, None), Some(chest), "native mode 1 bypasses the camera");
    assert_eq!(PlayerSightSpots { active_targetable_10: None, ..spots }.select(true, None),
        Some(focus));
    assert_eq!(PlayerSightSpots { focusable_20: None, ..spots }.select(false, Some(cut)),
        None, "missing Focusable is not the posed slot");
    let filter = SightRayFilter;
    assert!(filter.accepts(0x0010, 0x4000));
    assert!(filter.accepts(0x0010, 0x0200), "projectile PAT exclusion is different");
    assert!(!filter.accepts(0x0010, 0x0100));
    assert!(!filter.accepts(0x1020, 0));
    assert_eq!(&SightRayFilter::PACKED[8..], &[255,255,255,255,1,0,0,0]);
}

/// Original ordinary close accept and directional cone. The values
/// come from the actor's own default-scenario archetype, not a common
/// NPC reach or the parallel Targetable/camera branch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OrdinaryVisionCone {
    near: f32,
    center: f32,
    edge: f32,
    vertical: f32,
    horizontal: f32,
}

impl OrdinaryVisionCone {
    /// BCAS20024 408620 after a separate positive ray reply. Evaluate
    /// in the actor's actual eye frame; this is not ray visibility,
    /// a knowledge event, or AI movement permission.
    pub(crate) fn allows_eye_local(self, delta: glam::Vec3) -> Option<bool> {
        if !delta.is_finite() { return None; }
        let distance=delta.length();
        if !distance.is_finite() { return None; }
        if distance<=self.near { return Some(true); }
        let rad_to_deg=f32::from_bits(0x4265_2ee1);
        let yaw=delta.x.atan2(delta.z).abs()*rad_to_deg;
        let pitch=delta.y.atan2(delta.x.hypot(delta.z)).abs()*rad_to_deg;
        let yaw_limit=self.horizontal*0.5;
        if yaw>yaw_limit || pitch>self.vertical*0.5 { return Some(false); }
        let turn=yaw/yaw_limit;
        Some(distance<=(1.-turn).mul_add(self.center,turn*self.edge))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SightReply {
    pub(crate) observer: SightOwner,
    pub(crate) target: SightOwner,
    pub(crate) slot: u16,
    pub(crate) native_status_0e: u16,
    // Native output vector lane W, not a normalized intersection fraction.
    pub(crate) result_w_word: u32,
}

impl SightReply {
    /// 3DA994..3DA9D8 indexes the same slot into two original 16-byte
    /// arrays. Worker 601150 initially stamps all ones in the packed
    /// array; 6046B0 rebases +0x0A/+0x0C without altering +0x0E.
    /// Retain the original W word, including an unusual native value.
    pub(crate) fn from_native_rows(
        observer: SightOwner,
        target: SightOwner,
        slot: u16,
        output_vector: [u8; 16],
        packed_hit: [u8; 16],
    ) -> Self {
        Self {
            observer, target, slot,
            native_status_0e: u16::from_be_bytes([packed_hit[14], packed_hit[15]]),
            result_w_word: u32::from_be_bytes(output_vector[12..].try_into().unwrap()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OrdinarySight {
    observer: SightOwner,
    target: SightOwner,
    slot: Option<u16>,
    point: [f32; 3],
    visible: bool,
    result_w_word: u32,
    // 3DAA08 updates last observed target ownership only on a real
    // positive receipt. Later occlusion does not rewrite this word.
    last_seen: Option<SightOwner>,
}

impl OrdinarySight {
    pub(crate) fn new(observer: SightOwner, target: SightOwner) -> Option<Self> {
        (observer.entity != 0 && target.entity != 0 && observer != target).then_some(Self {
            observer, target, slot: None, point: [0.; 3], visible: false,
            result_w_word: 0, last_seen: None,
        })
    }

    pub(crate) fn owns_pair(&self, observer:SightOwner, target:SightOwner)->bool {
        self.observer==observer && self.target==target
    }

    /// Native dispatch registers the same posed target point in both
    /// the query and row. A real origin of [0,0,0] is an unset target in
    /// the stock predicate, not a geometrically visible player.
    pub(crate) fn route(&mut self, slot: u16, point: [f32; 3]) -> bool {
        if slot > i16::MAX as u16 || !point.into_iter().all(f32::is_finite) {
            return false;
        }
        self.slot = Some(slot);
        self.point = point;
        true
    }

    pub(crate) fn consume(&mut self, reply: SightReply) -> Option<bool> {
        if self.slot != Some(reply.slot) || self.observer != reply.observer
            || self.target != reply.target {
            return None;
        }
        self.slot = None;
        self.result_w_word = reply.result_w_word;
        self.visible = reply.native_status_0e == u16::MAX && self.point != [0.; 3];
        if self.visible {
            self.last_seen = Some(self.target);
        }
        Some(self.visible)
    }

    pub(crate) fn latest_contact(&self) -> Option<SightOwner> {
        self.last_seen.filter(|_| self.visible)
    }
}

#[test]
fn uc1_native_ordinary_los_result_requires_prior_slot_and_current_owners() {
    let npc = SightOwner {entity:47,generation:0};
    let hero = SightOwner {entity:260,generation:0};
    let mut row=OrdinarySight::new(npc,hero).expect("two live original owners");
    // Actual original normalized vector row and empty packed row,
    // captured independently in 600CB8 and 6046B0 with a 5m request.
    let mut packed = [0xff; 16];
    packed[12..14].fill(0);
    let output = [0x3f, 0x19, 0x99, 0x9a, 0x3f, 0x4c, 0xcc, 0xcd,
        0, 0, 0, 0, 0x40, 0xa0, 0, 0];
    let mut reply=SightReply::from_native_rows(npc, hero, 0, output, packed);
    assert_eq!(row.consume(reply),None,"no assigned original query");
    assert!(row.route(0,[4.,7.,14.]));
    assert_eq!(row.consume(SightReply {target:SightOwner{generation:1,..hero},..reply}),None);
    assert_eq!(row.consume(reply),Some(true));
    assert_eq!(row.latest_contact(),Some(hero));
    assert_eq!(row.result_w_word,5_f32.to_bits());
    assert_eq!(row.consume(reply),None,"do not replay a stale visibility reply");
    assert!(row.route(0,[4.,7.,14.]));
    reply.native_status_0e=2;
    assert_eq!(row.consume(reply),Some(false));
    assert_eq!(row.latest_contact(),None);
    assert_eq!(row.last_seen,Some(hero),"occlusion does not alter the last visible weak owner");
    assert!(row.route(0,[0.;3]));
    reply.native_status_0e=0xffff;
    assert_eq!(row.consume(reply),Some(false));
    assert!(!row.route(0xffff,[4.,7.,14.]));
}


/// The first virtual-weapon mode of the audited retail NPC archetypes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct InitialWeapon {
    pub(crate) id: u32,
    pub(crate) loaded: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NativeBirth {
    pub(crate) skills: u32,
    pub(crate) vitality: VitalityPreset,
    pub(crate) initial_weapon: Option<InitialWeapon>,
    pub(crate) ordinary_vision: Option<OrdinaryVisionCone>,
}

/// Mutable properties of the actual UC1 process, not the shared sequel AI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptControl {
    pub skills: u32,
    pub(crate) vitality: Vitality,
    /// Owns an NPC weapon only after its native puppet has been born.
    pub(crate) initial_weapon: Option<InitialWeapon>,
    pub(crate) ordinary_vision: Option<OrdinaryVisionCone>,
    /// Seeded by the actual live ordinary owner census. A seeded row
    /// has no ray receipt and cannot itself change knowledge.
    pub(crate) ordinary_sight: Option<OrdinarySight>,
    /// Birth message ae21cbbf delivered by the explicit combat factory;
    /// not evidence that the receiving combat state has picked a skill.
    pub(crate) requested_combat_birth: bool,
    /// None until an original script supplies a mode. The value is not a
    /// pose or a guarantee that a skill chose a cover location.
    pub fighting_mode: Option<u32>,
    /// Script's explicit no-ragdoll latch (original NPC +0x1f2c).
    /// The original UC1 corpse solver is not mounted by this flag.
    pub(crate) ragdoll_enabled: bool,
    /// Native NPC +10528, written independently (XYZ, then W).
    /// These receipts describe the requested zone, not a navigation solve.
    pub zone_center: Option<[f32; 3]>,
    pub zone_radius: Option<f32>,
}

impl ScriptControl {
    pub(crate) const fn born(profile: NativeBirth) -> Self {
        Self { skills: profile.skills, vitality: Vitality::born(profile.vitality),
            initial_weapon: profile.initial_weapon, ordinary_vision: profile.ordinary_vision,
            ordinary_sight:None, requested_combat_birth: false,
            fighting_mode: None, ragdoll_enabled: true, zone_center: None, zone_radius: None }
    }

    /// 0x3C6DA0's SLW clears on the sixth shift bit. 0x3C6DB8 uses
    /// ROTLW instead and always wraps the index into the 32-bit word.
    pub(crate) fn skill(&mut self, index: u32, add: bool) {
        if add {
            if index & 32 == 0 {
                self.skills |= 1u32 << (index & 31);
            }
        } else {
            self.skills &= !1u32.rotate_left(index);
        }
    }
}

impl Archetype {
    pub(crate) const fn native_birth(&self) -> NativeBirth {
        NativeBirth { skills: self.skills, vitality: self.vitality,
            initial_weapon: self.initial_weapon, ordinary_vision: self.ordinary_vision }
    }

    /// Never select the first entry from a list of several possible
    /// models; the original controller may choose by name or randomness.
    pub fn unique_model(&self) -> Option<&str> {
        match self.models.as_slice() {
            [model] => Some(model.as_str()),
            _ => None,
        }
    }

    pub fn has_model(&self, name: &str) -> bool {
        self.models.iter().any(|model| model == name)
    }
}

/// Verified explicit outfit + one-shot native entry, not full NPC AI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StockNpcEntry {
    pub outfit: &'static str,
    pub state: &'static str,
    pub clip: &'static str,
    pub bank: &'static str,
}
pub(crate) const JUNGLE_JUMPER_BANK: &str = "pirate-anim-jungle-a-1.pak";
pub(crate) const DIVE_SWIMMER_BANK: &str = "pirate-anim-dive-boat.pak";

impl StockNpcEntry {
    pub(crate) fn of_spawner(package: &str, spawner: &crate::scene::SpawnerRecord) -> Option<Self> {
        Self::jungle(package, spawner).or_else(|| Self::dive_swimmer(package, spawner))
    }

    fn jungle(package: &str, spawner: &crate::scene::SpawnerRecord) -> Option<Self> {
        if package != "jungle-a-1-ingame" || spawner.process_type != sid("pirate") { return None; }
        let jumper = match spawner.name.as_str() {
            "pirate-47" => Self { outfit: "pir-smg-6a", state: "s_spawn-ja1-zone1-wave1-jumper1", clip: "spawn-ja1-zone1-wave1-jumper1", bank: JUNGLE_JUMPER_BANK },
            "pirate-48" => Self { outfit: "pir-smg-7a", state: "s_spawn-ja1-zone1-wave1-jumper2", clip: "spawn-ja1-zone1-wave1-jumper2", bank: JUNGLE_JUMPER_BANK },
            _ => return None,
        };
        let has = |key, text| spawner.properties.iter().any(|(id, p)|
            *id == key && matches!(p, crate::ss::Property::Str(name) if name == text));
        // 0x3b0700 keeps an explicit mesh at +0xf0; 0x3b0864
        // copies the raw authored entry-state property into +0xdc.
        (has(sid("archetype"), "pistol-grunt-easy")
            && has(sid("mesh"), jumper.outfit) && has(0xa4cf_e410, jumper.state))
            .then_some(jumper)
    }

    fn dive_swimmer(package: &str, spawner: &crate::scene::SpawnerRecord) -> Option<Self> {
        if package != "dive-boat-ingame" || spawner.process_type != sid("pirate") {
            return None;
        }
        let [boat, b'-', group, b'-', seat] = spawner.name.strip_prefix("pirate-swimmer-")?.as_bytes() else {
            return None;
        };
        let outfit = match (boat, group) {
            (b'c', b'a') => "pir-smg-2a",
            (b'c', b'b') => "pir-smg-9a",
            (b'e', b'a') => "pir-smg-3a",
            (b'e', b'b') => "pir-smg-10a",
            (b'f', b'a') => "pir-smg-4a",
            (b'f', b'b') => "pir-smg-2b",
            _ => return None,
        };
        let destination = match (boat, seat) {
            (b'e', b'1') => "position-left-1",
            (b'e', b'2') => "position-rear-left-1",
            (b'e', b'3') => "position-front-left-1",
            (b'c' | b'f', b'1' | b'3') => "position-right-1",
            (b'c' | b'f', b'2') => "position-rear-right-1",
            _ => return None,
        };
        // All three boats share A's jumper2 and B's jumper1. E
        // uses a left-hand world placement but no mirrored/new clip.
        let (state, clip) = if *group == b'a' {
            ("s_spawn-dive-boat-zone1-wave1-jumper2", "spawn-dive-boat-zone1-wave1-jumper2")
        } else {
            ("s_spawn-dive-boat-zone1-wave1-jumper1", "spawn-dive-boat-zone1-wave1-jumper1")
        };
        let has = |key, text| spawner.properties.iter().any(|(id, value)|
            *id == key && matches!(value, crate::ss::Property::Str(name) if name == text));
        (has(sid("archetype"), "pistol-grunt-dive-boat-boarder") && has(sid("mesh"), outfit)
            && has(0xe1a8_c886, "dive-boat") && has(0x27d4_4dac, "encounter-common")
            && has(0xa4cf_e410, state) && has(0x3ae6_40b8, destination))
            .then_some(Self { outfit, state, clip, bank: DIVE_SWIMMER_BANK })
    }

    pub(crate) fn clip_bank(clip: u32) -> Option<&'static str> {
        match clip {
            id if [sid("spawn-ja1-zone1-wave1-jumper1"), sid("spawn-ja1-zone1-wave1-jumper2")].contains(&id) => Some(JUNGLE_JUMPER_BANK),
            id if [sid("spawn-dive-boat-zone1-wave1-jumper1"), sid("spawn-dive-boat-zone1-wave1-jumper2")].contains(&id) => Some(DIVE_SWIMMER_BANK),
            _ => None,
        }
    }

    pub(crate) fn accepts(&self, dc: &crate::dc::Dc, graph: &crate::uc1_anim::Graph,
        bank: &crate::mesh::Loaded, rig: &crate::skeleton::Skeleton) -> Result<bool> {
        if graph.name.id != sid("anim-pirate-1p") || graph.pirate_birth_info(dc).is_err() {
            return Ok(false);
        }
        let mut states = graph.states_named(sid(self.state));
        let (Some(state), None) = (states.next(), states.next()) else { return Ok(false) };
        let Some((_, at)) = crate::anim::items(bank).find(|(name, _)| *name == self.clip) else { return Ok(false) };
        Ok(state.root == crate::uc1_anim::RootKind::Clip
            && dc.mem.u32(state.root_address + 4)? == sid(self.clip)
            && crate::anim::controller_clip_binds(bank, at, rig)?)
    }
}

/// The third member of the first Jungle A-1 wave is created through
/// 0x18f000, not through the two explicit jump-entry states. Preparing
/// its outfit never publishes a live actor or its native AI event.
pub(crate) fn jungle_combat_outfit(
    package: &str, spawner: &crate::scene::SpawnerRecord,
) -> Option<&'static str> {
    use crate::ss::Property;
    const OUTFIT: &str = "pir-smg-2b";
    if package != "jungle-a-1-ingame" || spawner.name != "pirate-182"
        || spawner.process_type != sid("pirate") {
        return None;
    }
    let property = |name| spawner.properties.iter().find(|(key, _)| *key == name)
        .map(|(_, value)| value);
    let has = |key, expected| matches!(property(key),
        Some(Property::Str(value)) if value == expected);
    (has(sid("archetype"), "pistol-grunt-easy")
        && has(sid("mesh"), OUTFIT)
        && has(0x3ae6_40b8, "position-31")
        && property(0xa4cf_e410).is_none())
        .then_some(OUTFIT)
}

/// This puppet is born by its own IGC lane, not by group swimmers.
/// Retail 0x3b0700 reads the explicit "mesh" property instead of the
/// generic pirate-base art group. Admit the drawable/rig without starting
/// the encounter or asserting a live threat, boarder or combat AI.
pub(crate) fn dive_swim_failure_outfit(
    package: &str, spawner: &crate::scene::SpawnerRecord,
) -> Option<&'static str> {
    use crate::ss::Property;
    const OUTFIT: &str = "pir-smg-10a";
    if package != "dive-boat-ingame" || spawner.name != "pirate-swimmer-drowning-1"
        || spawner.process_type != sid("pirate") || spawner.art_group.as_deref() != Some("pirate-base")
        || spawner.parent.is_some() {
        return None;
    }
    let prop = |id| spawner.properties.iter().find(|(key, _)| *key == id).map(|(_, value)| value);
    let has = |id, expected| matches!(prop(id), Some(Property::Str(value)) if value == expected);
    (has(sid("mesh"), OUTFIT) && has(sid("archetype"), "pistol-grunt-easy")
        && has(0xe1a8_c886, "dive-boat") && has(0x27d4_4dac, "encounter-common")
        && prop(0xa4cf_e410).is_none()).then_some(OUTFIT)
}

pub(crate) type Catalog = HashMap<u32, Archetype>;

pub(crate) fn read(module: &Module, mem: &Memory) -> Result<Catalog> {
    let span = |p: u32, n: u32| -> Result<()> {
        ensure!(
            p.checked_sub(module.base)
                .and_then(|i| i.checked_add(n))
                .is_some_and(|end| end <= module.len),
            "UC1 archetype outside ai module"
        );
        Ok(())
    };
    let tag = |p: u32, n: u32, expected| -> Result<()> {
        let at = p.checked_sub(4).context("UC1 archetype class address")?;
        span(at, n + 4)?;
        ensure!(mem.u32(at)? == expected, "UC1 archetype class mismatch");
        Ok(())
    };
    let name = |at: u32| -> Result<(String, u32)> {
        span(at, 8)?;
        let (p, id) = (mem.u32(at)?, mem.u32(at + 4)?);
        span(p, 1)?;
        let text = mem.cstr(p)?;
        span(p, u32::try_from(text.len())? + 1)?;
        ensure!(
            !text.is_empty() && id == sid(&text),
            "UC1 archetype name mismatch"
        );
        Ok((text, id))
    };

    let &(_, defaults) = module
        .entries
        .iter()
        .find(|(id, _)| *id == DEFAULTS)
        .context("UC1 default AI scenario absent")?;
    tag(defaults, 16, SCENARIO)?;
    let map = mem.u32(defaults + 4)?;
    tag(map, 8, sid("Map"))?;
    let (count, rows) = (mem.u32(map)?, mem.u32(map + 4)?);
    ensure!(count <= 4096, "UC1 archetype count");
    span(rows, count * 12)?;
    let mut result = HashMap::with_capacity(count as usize);
    for i in 0..count {
        let at = rows + i * 12;
        let (name_text, id) = name(at)?;
        let record = mem.u32(at + 8)?;
        tag(record, 0x74, ARCHETYPE)?;
        let model = mem.u32(record + 0x70)?;
        tag(model, 12, MODELS)?;
        let (flags, n, models) = (mem.u32(model)?, mem.u32(model + 4)?, mem.u32(model + 8)?);
        ensure!(n <= 64, "UC1 archetype model count");
        span(models, n * 8)?;
        let models = (0..n)
            .map(|j| name(models + j * 8).map(|(text, _)| text))
            .collect::<Result<Vec<_>>>()?;
        let armed = match name_text.as_str() {
            "pistol-grunt-dive-boat-boarder"|"pistol-grunt-easy"|"pistol-grunt-medium" => Some((sid("pistol-semi-a"),0)),
            "mg-grunt-easy" => Some((sid("assault-rifle-a"),1)),
            _ => None,
        };
        let initial_weapon = if let Some((expected,stance))=armed {
            // 3cf5fc reads archetype +0x50, 3cf760 takes that record's
            // SID, and 3cf7cc creates the NPC's own weapon process.
            // 3cf834...3cf844 passes record +0x14 to 613f90, which
            // writes loaded directly, not save-template or player reserve.
            let p = mem.u32(record + 0x50)?;
            tag(p, 0x18, 0x3256_5de7)?;
            let (weapon, loaded) = (mem.u32(p)?, mem.u32(p + 0x14)?);
            ensure!(weapon == expected && mem.u32(p+4)?==stance && loaded <= 64,
                "unexpected UC1 audited NPC weapon");
            Some(InitialWeapon { id: weapon, loaded })
        } else {
            None
        };
        let ordinary_vision=if matches!(name_text.as_str(),
            "pistol-grunt-easy"|"pistol-grunt-medium"|"mg-grunt-easy") {
            // 3CF1C8 -> 407428 selects this original archetype, then
            // 408C34..74 copies its +64/+6C into Perception +90/+94.
            let vision=mem.u32(record+0x64)?;
            tag(vision,16,0x4fe6_0ca7)?;
            let cone=OrdinaryVisionCone{
                near:mem.f32(record+0x6c)?,center:mem.f32(vision)?,edge:mem.f32(vision+4)?,
                vertical:mem.f32(vision+8)?,horizontal:mem.f32(vision+12)?,
            };
            ensure!([cone.near,cone.center,cone.edge,cone.vertical,cone.horizontal].into_iter()
                .all(|v|v.is_finite() && v>0.),"invalid original ordinary vision profile");
            Some(cone)
        }else{None};
        ensure!(
            result
                .insert(
                    id,
                    Archetype {
                        name: name_text,
                        models,
                        model_flags: flags,
                        skills: mem.u32(record + 0x20)?,
                        vitality: VitalityPreset::read(mem, record)?,
                        initial_weapon, ordinary_vision,
                    }
                )
                .is_none(),
            "duplicate UC1 archetype"
        );
    }
    Ok(result)
}


#[cfg(test)]
#[test]
#[ignore = "uses the installed UC1 original archetype profiles"]
fn uc1_retail_npc_vitality_loads_fractional_original_health_and_recovers_on_guest_ticks() -> Result<()> {
    let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
    let bytes = std::fs::read(std::path::Path::new(&root).join("dc1/ai.bin"))?;
    let mut dc = crate::dc::Dc::default();
    let module = dc.load(sid("ai"), &bytes)?.clone();
    let profiles = read(&module, &dc.mem)?;
    let boarder = profiles[&sid("pistol-grunt-dive-boat-boarder")].vitality;
    assert_eq!(profiles[&sid("pistol-grunt-dive-boat-boarder")].initial_weapon,
        Some(InitialWeapon { id: sid("pistol-semi-a"), loaded: 8 }));
    let easy = &profiles[&sid("pistol-grunt-easy")];
    assert_eq!((easy.vitality.maximum, easy.skills), (1., 0x7c02));
    assert_eq!(easy.initial_weapon, Some(InitialWeapon { id: sid("pistol-semi-a"), loaded: 8 }));
    let cone=ScriptControl::born(easy.native_birth()).ordinary_vision.context("retail ordinary cone")?;
    assert_eq!(cone, OrdinaryVisionCone{near:2.,center:30.,edge:15.,vertical:60.,horizontal:120.});
    for (point,want) in [
        ([0.,0.,-1.],true),([0.,0.,8.],true),([0.,0.,-8.],false),
        ([8.,0.,0.],false),([0.,8.,0.],false),([0.,0.,30.],true),([0.,0.,31.],false),
        ([8.,0.,8.],true),([11.,0.,4.],false),([0.,8.,8.],false),
    ] {
        assert_eq!(cone.allows_eye_local(glam::Vec3::from_array(point)),Some(want),"{point:?}");
    }

    assert_eq!(profiles[&sid("elena-diveboat")].initial_weapon, None, "not a boarder");

    assert_eq!(boarder, VitalityPreset { maximum: 0.75, recovery: 0., delay_ticks: 0 });
    for name in ["pistol-grunt-dive-boat-attack-boat", "grenadier-grunt-dive-boat-attack-boat"] {
        assert_eq!(profiles[&sid(name)].vitality, boarder);
    }
    let mut bare = Vitality::born(boarder);
    assert!(!bare.apply_resolved_damage(0.5, 200));
    bare.advance(99999, 1.);
    assert_eq!(bare.current, 0.25);
    assert!(bare.apply_resolved_damage(0.25, 100000));
    assert_eq!(bare.current, 0.);

    let preset = profiles[&sid("elena-diveboat")].vitality;
    assert_eq!(preset, VitalityPreset { maximum: 10., recovery: 0.5, delay_ticks: 3000 });
    let mut health = Vitality::born(preset);
    assert!(!health.apply_resolved_damage(2., 1200));
    health.advance(4199, 1.);
    assert_eq!(health.current, 8., "no recovery before the original guest tick threshold");
    health.advance(4200, 0.5);
    assert_eq!(health.current, 8.25);
    health.advance(4500, 8.);
    assert_eq!(health.current, 10., "native recovery cannot exceed the archetype maximum");
    health.can_die = false;
    assert!(!health.apply_resolved_damage(10., 4700));
    assert_eq!(health.current, f32::from_bits(0x3c23_d70a));
    health.can_die = true;
    assert!(health.apply_resolved_damage(1., 4800));
    health.advance(10000, 20.);
    assert!(health.current < 0., "recovery cannot resurrect a dead vital component");
    Ok(())
}
