// SPDX-License-Identifier: MPL-2.0
//! Combat data and rules: weapons, NPC archetypes, damage and hit tests.
//!
//! Data (`dc1.psarc`):
//! - `weapons.bin`: a map of `weapon-def` records. +0x08 automatic, +0x0c
//!   weapon class, +0x14 seconds between shots (assault rifle 0.1, semi
//!   pistol 0.22, shotgun 0.3), +0x18 clip (30, 15, 6), +0xe0 bullet
//!   `StringId`, +0xe4 pellets (shotgun 10), +0xe8 pellet spread degrees.
//! - `ai.bin`: maps of `ai-archetype` records (the spawner tag `archetype`
//!   names one): +0x10 vision range (60 m), +0x14 class name, +0x18 damage
//!   class (`light-class`, `medium-class`, …), +0x3c hit points (100),
//!   +0x50 the `ai-weapon-skill`; `ai-weapon-skill` +0x00 weapon
//!   `StringId`, +0x28/+0x2c the pause between bursts (0.4–0.8 s), +0x30
//!   and +0x34 the burst length in shots.
//! - `damage-settings.bin`: `*weapon-damage-settings*`, a map of weapon →
//!   map of damage class → boxed `int32` hit points per bullet
//!   (`pistol-chloe`: light 50, medium 25, heavy 9).
//! - `weapons.bin` `bullet-settings` entries (named by the weapon's +0xe0):
//!   +0x08 a name-set of surface → impact effect (`stone-pistol-squib`,
//!   `character` → `group-hit-meat`), +0x0c the water impact effect, +0x14
//!   the spark effect, +0x18 surface → decal, +0x4c the tracer beam and
//!   +0x54 the tracer smoke (strings). A name-set is `{array*, count}`
//!   of `count` key/value pairs, each name `{string*, StringId}`; the keys
//!   are the PAT surface names (`collision::SURFACES`).
//! - `player-settings.bin`: the single-player `*player-health-settings*`
//!   record. The similarly named player-health-settings.bin is not its owner.
//! - `dda-settings.bin`: the per-profile triples select dynamic difficulty
//!   (572E0), NOT player HP deltas. A separate five-knot curve scales the
//!   active NPC skill's integer value (1C59D0 -> 1B2AB0 -> 5780C -> 5708C).
use crate::dc::{Dc, sid};
use anyhow::{Result, ensure};
use glam::Vec3;
use std::collections::HashMap;

const TYPE_MAP: u32 = sid_const(b"map");
const TYPE_INT32: u32 = 0xa45e_4e75;

const fn sid_const(s: &[u8]) -> u32 {
    let mut c: u32 = 0;
    let mut i = 0;
    while i < s.len() {
        c ^= (s[i] as u32) << 24;
        let mut k = 0;
        while k < 8 {
            c = if c & 0x8000_0000 != 0 { (c << 1) ^ 0x04c1_1db7 } else { c << 1 };
            k += 1;
        }
        i += 1;
    }
    c
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WeaponDef {
    pub automatic: bool,
    pub class: u32,
    pub interval: f32,
    pub clip: u32,
    pub bullet: u32,
    pub pellets: u32,
    pub spread_degrees: f32,
    /// Name `StringId`s (0 when absent): +0x28 the fire sound (`p-fire`),
    /// +0x2C reload, +0x30 empty-click, +0x50 the shell-ejection effect,
    /// +0x54 the shell sound, +0x8C the muzzle-flash effect.
    pub fire_sound: u32,
    pub reload_sound: u32,
    pub empty_sound: u32,
    pub shell_effect: u32,
    pub shell_sound: u32,
    pub muzzle_effect: u32,
}

/// A bullet's effects (`StringId`s; 0 when absent).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BulletDef {
    /// Surface name → impact effect, and → decal.
    pub impacts: HashMap<u32, u32>,
    pub decals: HashMap<u32, u32>,
    pub water: u32,
    pub spark: u32,
    pub tracer: u32,
    pub tracer_smoke: u32,
}

impl BulletDef {
    /// The impact effect on a surface name (`collision::surface_name`),
    /// else the spark.
    pub fn impact(&self, surface: &str) -> u32 {
        self.impacts.get(&sid(surface)).copied().unwrap_or(self.spark)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Archetype {
    /// ai-archetype +14. Used independently by the Soldier constructor
    /// for navigation and for animation sets (200A88, 202488, 202060).
    pub class: u32,
    pub vision: f32,
    pub damage_class: u32,
    pub health: u32,
    /// ai-archetype +44: points per second in 1CF7A8 → A2594.
    pub health_recovery_rate: f32,
    pub weapon_skill: u32,
    /// Optional native laser controller profile (ai-archetype +0x38).
    /// It is not the turret skill at +0x58, nor a general shooting delay.
    pub laser_aim: Option<LaserAimProfile>,
    /// 234504 copies both words from the archetype's +A0 record into
    /// the melee controller. This is NOT contact knowledge (actor +2664).
    pub melee_profile: Option<[u32; 2]>,
    /// Original archetype gate at +0xac, consulted by Npc::CanThrowGrenade.
    pub grenade_skill: u32,
    /// At spawn 0x1cf7a8 copies the original archetype +0x20 to configuration +0x20.
    pub granted_skills: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LaserAimProfile {
    pub id: u32,
    /// Stock 24C680, 24CCB0 and 24B2A0 use the first three intervals.
    /// Keep the other authored values without assigning them a meaning.
    pub parameters: [f32; 7],
}

impl LaserAimProfile {
    fn read(dc: &Dc, id: u32) -> Option<Self> {
        // 240B98 -> 1E2FD0: resolve the named record before installing
        // it at actor+6224. A missing one does not activate LaserAim.
        let &p = dc.symbols.get(&id)?;
        if dc.mem.type_of(p).ok()? != 0x5862_167c {
            return None;
        }
        let mut parameters = [0.; 7];
        for (i, value) in parameters.iter_mut().enumerate() {
            *value = dc.mem.f32(p + 4 * i as u32).ok()?;
        }
        parameters.iter().all(|x| x.is_finite() && *x >= 0.)
            .then_some(Self { id, parameters })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WeaponSkill {
    pub weapon: u32,
    pub burst_pause: [f32; 2],
    pub burst_shots: [u32; 2],
    /// Pair read by 24C3A4 → 1EDAEC. Negative values are legal.
    pub laser_shot_hold: Option<[f32; 2]>,
    /// 1C59D0, skill +8, only for the single-event branch (+16 <= 1).
    /// Some(0) is an authored zero, not a missing value.
    pub single_event_points: Option<u32>,
}

impl WeaponSkill {
    pub(crate) fn fixed_laser_shot_hold(&self)->Option<f32> {
        // This shoulder/perch path has the authored [-1,-1] pair; do
        // not invent an RNG value for the distinct non-constant branch.
        let [a,b]=self.laser_shot_hold?;
        (a.is_finite() && a==b).then_some(a)
    }
}

/// BCAS20097 57598 without a per-player progression sample (E12CA0).
/// This is not an implementation of the live profile statistics.
pub(crate) const DEFAULT_DDA: f32 = 5.;
/// Legacy estimate only for unverified sources, such as explicit script events.
pub(crate) const FALLBACK_EVENT_POINTS: f32 = 5.;

#[derive(Clone, Debug)]
struct PlayerScale {
    knots: [f32; 5],
    values: [f32; 5],
    hard: f32,
    crushing: f32,
}

impl PlayerScale {
    fn read(dc: &Dc) -> Result<Option<Self>> {
        let Some(&p) = dc.symbols.get(&0x0d21_1e1f) else { return Ok(None) };
        ensure!(dc.mem.type_of(p)? == sid("dda-settings"), "unexpected DDA settings type");
        let [lo, mid, hi] = [dc.mem.f32(p+28)?, dc.mem.f32(p+24)?, dc.mem.f32(p+20)?];
        let knots = [lo, 0.5*(lo+mid), mid, 0.5*(mid+hi), hi];
        ensure!(knots.iter().all(|x| x.is_finite()) && knots.windows(2).all(|x| x[0] < x[1]),
            "invalid DDA input intervals");
        // Soldier +178 returns false (3D38C); the alternative curve at +44 is distinct.
        let row = dc.mem.u32(p+40)?;
        ensure!(row != 0 && dc.mem.type_of(row)? == 0x04b1_828b, "invalid DDA player curve");
        let mut values = [0.; 5];
        for (i, value) in values.iter_mut().enumerate() {
            *value = dc.mem.f32(row+4*i as u32)?;
        }
        let hard = dc.mem.f32(p+64)?;
        let crushing = dc.mem.f32(p+56)?;
        ensure!(values.iter().chain([&hard, &crushing]).all(|x| x.is_finite() && *x >= 0.),
            "invalid DDA player factors");
        Ok(Some(Self { knots, values, hard, crushing }))
    }

    fn apply(&self, base: u32, modifier: f32, difficulty: u32, dda: f32) -> u32 {
        // Two conversions, not one. The first truncation precedes the curve.
        let raw = (base as f32 * modifier) as u32;
        let i = self.knots.partition_point(|&x| x <= dda).clamp(1, 4) - 1;
        let t = ((dda - self.knots[i]) / (self.knots[i+1] - self.knots[i])).clamp(0., 1.);
        let scale = (1.-t)*self.values[i] + t*self.values[i+1];
        let profile = match difficulty { 3 => self.hard, 4 => self.crushing, _ => 1. };
        // Regular player receiver: +F0 -> 107BC (1.0). No invented modifier.
        let points = (raw as f32 * scale) * profile;
        if difficulty == 0 && points > 0. { points.max(1.) as u32 } else { points as u32 }
    }
}

/// Player hit points and the default player loadout.
pub const PLAYER_HEALTH: f32 = 100.;
/// BCAS20097 single-player defaults for callers without a module source.
/// Runtime values are loaded from the selected record in player-settings.
pub const REGEN_DELAY: f32 = 6.;
pub const REGEN_RATE: f32 = 20.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlayerRecovery {
    maximum: f32,
    delay: f32,
    rate: f32,
}

impl Default for PlayerRecovery {
    fn default() -> Self {
        Self { maximum: PLAYER_HEALTH, delay: REGEN_DELAY, rate: REGEN_RATE }
    }
}

impl PlayerRecovery {
    fn read(dc: &Dc) -> Result<Option<Self>> {
        // 576530 supplies this symbol to 57C400 (+6968). On Attack,
        // 5B6C14 resolves it again. Ordinary SP 460378 returns 1.0 for
        // the 460F1C / 460EE4 modifier, unlike the multiplayer paths.
        let Some(&p) = dc.symbols.get(&sid("*player-health-settings*")) else { return Ok(None) };
        ensure!(dc.mem.type_of(p)? == sid("player-health-settings"), "unexpected player health type");
        let maximum = dc.mem.u32(p)? as f32;
        let delay = dc.mem.f32(p + 4)?;
        let rate = dc.mem.f32(p + 8)?;
        ensure!(maximum > 0. && delay.is_finite() && delay >= 0. && rate.is_finite() && rate >= 0.,
            "invalid player health settings");
        // fctiwz at 5B6C88 precedes A2430's conversion back to seconds.
        let delay = (delay * 300.) as i32 as f32 * (1. / 300.);
        Ok(Some(Self { maximum, delay, rate }))
    }
}
/// Fallback damage of an unlisted weapon and class.
pub const DEFAULT_DAMAGE: i32 = 25;
/// Capsule of a character for hit tests: radius and height (metres).
pub const CHARACTER_RADIUS: f32 = 0.4;
pub const CHARACTER_HEIGHT: f32 = 1.8;
/// Fraction of the player's head height at which NPCs aim.
const AIM_HEIGHT: f32 = 0.75;

/// Authored TraversalActionPack definition from the ai.bin linked list.
#[derive(Clone, Copy, Debug)]
pub struct TraversalDef {
    pub class: u32,
    pub cost: f32,
    pub entry: glam::Vec3,
    pub exit: glam::Vec3,
    pub clip: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombatBehaviorDef {
    pub charge_distance: f32,
    pub stalk_flag: u32,
}

#[derive(Clone, Debug, Default)]
pub struct CombatData {
    pub weapons: HashMap<u32, WeaponDef>,
    /// HUD eligibility threshold (retail weapon-def +F0) for the ordinary
    /// primary firearm. A nonpositive value selects the displayed capacity.
    pub(crate) hud_ammo_limits: HashMap<u32, i32>,
    /// Definition -> drawn prop art key, not the pickup-to-inventory table.
    pub(crate) carried_art: HashMap<u32, u32>,
    /// Preserve the definition's section name for F57C0's direct lookup
    /// when that key has no explicit looks.bin entry.
    pub(crate) carried_sections: HashMap<u32, String>,
    /// Subset with an empty visual alias selector and identity
    /// local rotation (872FC0); other rigs need their own offsets.
    pub(crate) carried_root_axis: std::collections::HashSet<u32>,
    /// Retail weapons.bin art-group to pickup weapon map (0x4077a4a4).
    pub pickup_models: HashMap<u32,u32>,
    /// SP player-weapon-settings.bin inclusive default collectible ranges, not magazine capacities.
    pub pickup_amounts: HashMap<u32,[i32;2]>,
    /// BCAS20097 ordinary single-player maximum of magazine + reserve.
    /// Adaptive/unknown table rows are not representable by this receipt.
    uc2_stock_pickup_caps: HashMap<u32, i32>,
    pub bullets: HashMap<u32, BulletDef>,
    pub traversal: HashMap<u32, TraversalDef>,
    /// 195298: AI cinematic-action-pack definitions, not traversal links.
    pub(crate) cine_aps: std::collections::HashSet<u32>,
    /// Original 0x240c9c: the behaviour dictionary is settings+8, not the
    /// archetype/weapon-skill maps. Keep both the +0xa8 distance input to
    /// SlaChargeSkill::CanActivate and the +0xac SlaStalkSkill branch flag.
    pub behaviors: HashMap<u32, CombatBehaviorDef>,
    pub archetypes: HashMap<u32, Archetype>,
    pub(crate) vision_settings: crate::vision::Catalog,
    pub skills: HashMap<u32, WeaponSkill>,
    /// Selected by character class and the primary skill, not by the
    /// rendered part name. The entries are in native registration order.
    pub(crate) soldier_animation_sets: HashMap<u32, [u32; 4]>,
    /// `(weapon, damage class)` → hit points per bullet.
    pub damage: HashMap<(u32, u32), i32>,
    /// Legacy inspection field: Normal profile DDA values, NOT HP deltas.
    pub player_damage: [f32; 3],
    player_scale: Option<PlayerScale>,
    pub(crate) player_recovery: Option<PlayerRecovery>,
}

/// Every map object a module's pointers reach: `(key, value address)`.
fn maps(dc: &Dc, module: u32) -> Result<Vec<Vec<(u32, u32)>>> {
    let Some(m) = dc.module(module) else { return Ok(Vec::new()) };
    let (base, len) = (m.base, m.len);
    let mut out = Vec::new();
    let mut at = base;
    while at + 8 <= base + len {
        // Candidate objects follow their type word.
        if dc.mem.u32(at)? == TYPE_MAP {
            let p = at + 4;
            let (count, pairs) = (dc.mem.u32(p)?, dc.mem.u32(p + 4)?);
            if count > 0 && count < 4096 && pairs >= base && pairs + 8 * count <= base + len {
                out.push((0..count).map(|i| Ok((dc.mem.u32(pairs + 8 * i)?, dc.mem.u32(pairs + 8 * i + 4)?))).collect::<Result<Vec<_>>>()?);
            }
        }
        at += 4;
    }
    Ok(out)
}

impl CombatData {
    /// Read the modules by name (any may be missing).
    pub fn parse(modules: &[(&str, &[u8])]) -> Result<Self> {
        let mut dc = Dc::default();
        for (name, bytes) in modules {
            dc.load(sid(name), bytes)?;
        }
        let mut data = Self { player_damage: [2.5, 5., 8.], player_scale: PlayerScale::read(&dc)?,
            player_recovery: PlayerRecovery::read(&dc)?, ..Default::default() };
        let (def, arch, skill) = (sid("weapon-def"), sid("ai-archetype"), sid("ai-weapon-skill"));
        if let Some(&settings) = dc.symbols.get(&0x5bfc_a00e) {
            data.vision_settings=crate::vision::Catalog::load(&dc,settings)?;
            let map = dc.mem.u32(settings + 8)?;
            ensure!(dc.mem.type_of(map)? == TYPE_MAP, "invalid native combat behaviour map");
            let (n, entries) = (dc.mem.u32(map)?, dc.mem.u32(map + 4)?);
            ensure!(n <= 4096, "invalid native combat behaviour count");
            for i in 0..n {
                let key = dc.mem.u32(entries + i * 8)?;
                let row = dc.mem.u32(entries + i * 8 + 4)?;
                ensure!(dc.mem.type_of(row)? == 0xc535_eb6c, "invalid combat behaviour record");
                data.behaviors.insert(key, CombatBehaviorDef {
                    charge_distance: dc.mem.f32(row + 0xa8)?,
                    stalk_flag: dc.mem.u32(row + 0xac)?,
                });
            }
        }
        // 195298 → 158180. +04 is the type SID queried by 6E5CA26B;
        // +3C (not +30 as on traversal packs) links the next definition.
        if let Some(&var) = dc.symbols.get(&0xf1ee_0cbe) {
            let mut p = dc.mem.u32(var)?;
            let mut seen = std::collections::HashSet::new();
            while p != 0 {
                ensure!(seen.len() < 4096 && seen.insert(p) && dc.mem.type_of(p)? == 0x12e3_41b1,
                    "invalid cinematic action pack list");
                data.cine_aps.insert(dc.mem.u32(p + 4)?);
                p = dc.mem.u32(p + 0x3c)?;
            }
        }
        // 0x195298 -> 0x158180, 0x19d144: the symbol is a pointer
        // variable. Each typed record links to the next at +0x30.
        if let Some(&var) = dc.symbols.get(&0x80d51242) {
            let mut p = dc.mem.u32(var)?;
            let mut seen = std::collections::HashSet::new();
            while p != 0 {
                ensure!(seen.len() < 4096 && seen.insert(p) && dc.mem.type_of(p)? == 0x4c645d9e,
                    "invalid traversal definition list");
                let triple = |a| -> Result<glam::Vec3> {Ok(glam::Vec3::new(dc.mem.f32(a)?,dc.mem.f32(a+4)?,dc.mem.f32(a+8)?))};
                let def = TraversalDef { class:dc.mem.u32(p+8)?, cost:dc.mem.f32(p+12)?, entry:triple(p+0x10)?, exit:triple(p+0x1c)?, clip:dc.mem.u32(p+0x28)? };
                if def.entry.is_finite() && def.exit.is_finite() && def.clip!=0 {
                    data.traversal.insert(dc.mem.u32(p+4)?,def);
                }
                p = dc.mem.u32(p+0x30)?;
            }
        }
        if let Some(&map) = dc.symbols.get(&0x4077a4a4) {
            let (n, a) = (dc.mem.u32(map)?,dc.mem.u32(map+4)?);
            anyhow::ensure!(n <= 4096,"invalid pickup mapping count");
            for i in 0..n {
                let e = a+8*i;
                data.pickup_models.insert(dc.mem.u32(e)?,dc.mem.u32(dc.mem.u32(e+4)?)?);
            }
        }
        // 0x86f5e0 selects the single-player settings symbol; do not instead scan
        // weapons.bin (capacity) or multiplayer-weapon-settings.bin (different values).
        if let Some(&map) = dc.symbols.get(&0x974cf651) {
            let (n, a) = (dc.mem.u32(map)?, dc.mem.u32(map+4)?);
            ensure!(n <= 4096, "invalid single-player weapon settings count");
            for i in 0..n {
                let (weapon,v) = (dc.mem.u32(a+8*i)?, dc.mem.u32(a+8*i+4)?);
                if v == 0 { continue; }
                let limits = [dc.mem.u32(v+0x94)? as i32, dc.mem.u32(v+0x98)? as i32];
                if limits[0] >= 0 && limits[1] >= limits[0] {
                    data.pickup_amounts.insert(weapon, limits);
                }
                // 873EB4..EE8 counts both magazine and reserve. It passes
                // the row's +298 mode to 460A30; mode 0 returns +8C unchanged,
                // even in the DDA branch. Keep narrower than other modes or
                // a co-op settings row (when the distinct weapon class is 4).
                if !dc.uc1 && !dc.uc3 && dc.mem.type_of(v).ok()==Some(0x05dc_f870)
                    && dc.mem.u32(v+0x298).ok()==Some(0)
                    && let Ok(cap) = dc.mem.u32(v+0x8c).map(|w| w as i32) && cap>=0
                {
                    data.uc2_stock_pickup_caps.insert(weapon, cap);
                }
            }
        }
        let mut soldier_skills = HashMap::new();
        for module in ["weapons", "ai"] {
            for map in maps(&dc, sid(module))? {
                for (key, v) in map {
                    let Ok(kind) = dc.mem.type_of(v) else { continue };
                    let f = |o: u32| dc.mem.f32(v + o);
                    let w = |o: u32| dc.mem.u32(v + o);
                    if kind == def {
                        let name = |o: u32| -> u32 { w(o).ok().filter(|p| *p != 0).and_then(|p| dc.mem.cstr(p).ok()).filter(|s| !s.is_empty()).map_or(0, |s| sid(&s)) };
                        // 873F68 -> 8741C8: the process id is +F8; 874204
                        // uses +34 for its model. A nonempty +38 selects
                        // a different path. Only the primary class-0
                        // right-hand branch is verified here.
                        if w(0x0c)? == 0 && w(0xf8).ok() == Some(0x9df9_7f47)
                            && w(0x38).is_ok_and(|p| p == 0 || dc.mem.cstr(p).is_ok_and(|s| s.is_empty()))
                        {
                            let art = name(0x34);
                            if art != 0 {
                                data.carried_art.insert(key, art);
                                let section = dc.mem.cstr(w(0x34)?)?;
                                if section.len() <= 256 && section.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) {
                                    data.carried_sections.insert(art, section.to_owned());
                                }
                                // F83E8: empty selector misses, falling back to
                                // joint zero. A null/malformed string is unknown.
                                if w(0x88).is_ok_and(|p| p != 0 && dc.mem.cstr(p).is_ok_and(|s| s.is_empty()))
                                    && w(0xb8).ok() == Some(0) {
                                    data.carried_root_axis.insert(key);
                                } else {
                                    data.carried_root_axis.remove(&key);
                                }
                            }
                        }
                        if w(0x0c)? == 0 {
                            if let Ok(limit) = w(0xf0) {
                                data.hud_ammo_limits.insert(key, limit as i32);
                            }
                        } else {
                            data.hud_ammo_limits.remove(&key);
                        }
                        data.weapons.insert(key, WeaponDef {
                            automatic: w(0x8)? != 0,
                            class: w(0xc)?,
                            interval: f(0x14)?,
                            clip: w(0x18)?,
                            bullet: w(0xe0)?,
                            pellets: w(0xe4)?.max(1),
                            spread_degrees: f(0xe8)?,
                            fire_sound: name(0x28),
                            reload_sound: name(0x2c),
                            empty_sound: name(0x30),
                            shell_effect: name(0x50),
                            shell_sound: name(0x54),
                            muzzle_effect: name(0x8c),
                        });
                    } else if kind == arch {
                        let melee_profile = w(0xa0).ok().filter(|&p| p != 0).and_then(|p| {
                            Some([dc.mem.u32(p).ok()?, dc.mem.u32(p.checked_add(4)?).ok()?])
                        });
                        data.archetypes.insert(key, Archetype { melee_profile, laser_aim: w(0x38).ok().filter(|&id| id != 0).and_then(|id| LaserAimProfile::read(&dc, id)), class: w(0x14)?, vision: f(0x10)?, damage_class: w(0x18)?, health: w(0x3c)?, health_recovery_rate: f(0x44)?, weapon_skill: w(0x50)?, grenade_skill: w(0xac)?, granted_skills: ((w(0x20)? as u64) << 32) | w(0x24)? as u64 });
                    } else if kind == skill {
                        // 25EC44: archetype +50 selects the primary skill at
                        // actor +2118. The animation selectors are in that
                        // skill, NOT in the separate weapon-def record.
                        soldier_skills.insert(key, (w(4)?, w(0x10)? as i32, w(0x44)? as i32, w(0x8c)? != 0));
                        data.skills.insert(key, WeaponSkill {
                            weapon: w(0)?, burst_pause: [f(0x28)?, f(0x2c)?], burst_shots: [w(0x30)?, w(0x34)?],
                            laser_shot_hold: f(0x4c).ok().zip(f(0x50).ok()).map(|(a,b)|[a,b]),
                            single_event_points: (w(0x10)? as i32 <= 1).then_some(w(8)?),
                        });
                    }
                }
            }
        }
        for (&id, archetype) in &data.archetypes {
            let class = archetype.class;
            let Some(&(mode, primary, alternate, alternate_enabled)) =
                soldier_skills.get(&archetype.weapon_skill) else { continue };
            // BCAS20097 200A88 classifies actor+2114 -> +2770.
            // 202060 then installs base, override, cyclic list, and finally
            // the skill overlay. Restrict this to verified modular bodies.
            let (base, extra, list) = match class {
                // 200A88 maps 2AE7D6DB to 0. 202328 selects two
                // different Light overrides and cyclic lists by skill mode.
                c if c == sid("light") && mode == 0 => (0x95fe_bf6d, 0x4c13_b402, 0x304a_e41c),
                c if c == sid("light") => (0x6dc7_43b6, 0x843c_a5d5, 0xa2e2_c5a8),
                c if c == sid("medium") && mode == 0 => (0x95fe_bf6d, 0, 0x1517_1cc1),
                c if c == sid("medium") => (0x6dc7_43b6, 0, 0xd1ab_7af3),
                c if c == sid("armored") || c == sid("armor") => (0x6dc7_43b6, 0x7afe_a512, 0x8afe_d500),
                _ => continue,
            };
            let overlay = match mode {
                _ if alternate_enabled && alternate <= 1 => 0xf1c8_7a3d,
                _ if alternate_enabled => 0x0155_900c,
                0 if primary <= 1 => 0x1047_eeca,
                0 => 0xe7e5_6c1a,
                1 => 0x4470_f371,
                2 => 0xe4c0_3768,
                _ => 0,
            };
            data.soldier_animation_sets.insert(id, [base, extra, list, overlay]);
        }
        if let Some(m) = dc.module(sid("weapons")) {
            let kind = sid("bullet-settings");
            for &(name, v) in &m.entries {
                if dc.mem.type_of(v).ok() != Some(kind) {
                    continue;
                }
                let text = |o: u32| -> u32 { dc.mem.u32(v + o).ok().filter(|p| *p != 0).and_then(|p| dc.mem.cstr(p).ok()).filter(|s| !s.is_empty()).map_or(0, |s| sid(&s)) };
                let set = |o: u32| -> Result<HashMap<u32, u32>> {
                    let mut out = HashMap::new();
                    let p = dc.mem.u32(v + o)?;
                    if p == 0 {
                        return Ok(out);
                    }
                    let (items, count) = (dc.mem.u32(p)?, dc.mem.u32(p + 4)?);
                    ensure!(count < 256, "bullet name-set size");
                    for k in 0..count {
                        out.insert(dc.mem.u32(items + 16 * k + 4)?, dc.mem.u32(items + 16 * k + 12)?);
                    }
                    Ok(out)
                };
                data.bullets.insert(name, BulletDef { impacts: set(0x08)?, decals: set(0x18)?, water: text(0x0c), spark: text(0x14), tracer: text(0x4c), tracer_smoke: text(0x54) });
            }
        }
        if let Some(m) = dc.module(sid("damage-settings")) {
            if let Some(&(_, root)) = m.entries.iter().find(|(n, _)| *n == sid("*weapon-damage-settings*")) {
                let (count, pairs) = (dc.mem.u32(root)?, dc.mem.u32(root + 4)?);
                ensure!(count < 4096, "damage table size");
                for i in 0..count {
                    let (weapon, classes) = (dc.mem.u32(pairs + 8 * i)?, dc.mem.u32(pairs + 8 * i + 4)?);
                    if dc.mem.type_of(classes)? != TYPE_MAP {
                        continue;
                    }
                    let (n, inner) = (dc.mem.u32(classes)?, dc.mem.u32(classes + 4)?);
                    ensure!(n < 4096, "damage class count");
                    for k in 0..n {
                        let (class, value) = (dc.mem.u32(inner + 8 * k)?, dc.mem.u32(inner + 8 * k + 4)?);
                        if dc.mem.type_of(value)? == TYPE_INT32 {
                            data.damage.insert((weapon, class), dc.mem.u32(value)? as i32);
                        }
                    }
                }
            }
        }
        if let Some(m) = dc.module(sid("dda-settings")) {
            if let Some(&(_, normal)) = m.entries.iter().find(|(n, _)| *n == sid("*normal-difficulty-settings*")) {
                let t = [dc.mem.f32(normal)?, dc.mem.f32(normal + 4)?, dc.mem.f32(normal + 8)?];
                if t.iter().all(|v| v.is_finite() && *v >= 0.) {
                    data.player_damage = t;
                }
            }
        }
        Ok(data)
    }

    fn uc2_stock_pickup_remaining_capacity(&self, weapon: u32, total: Option<i32>) -> Option<i32> {
        // 89F524 lets a weapon not yet in the inventory be considered.
        // Negative host inventory sentinels and unknown rows aren't a
        // verified ordinary native ammo store; do not infer a cap for them.
        let total = total.filter(|&n| n >= 0)?;
        self.uc2_stock_pickup_caps.get(&weapon).map(|&cap| cap.saturating_sub(total).max(0))
    }

    pub(crate) fn uc2_stock_pickup_has_room(&self, weapon: u32, total: Option<i32>) -> bool {
        self.uc2_stock_pickup_remaining_capacity(weapon, total).is_none_or(|room| room > 0)
    }

    pub(crate) fn uc2_stock_pickup_amount(&self, weapon: u32, total: Option<i32>, quantity: i32) -> i32 {
        // 6BFB4C -> virtual +7C (6BEC98) -> 872B48 transfers same-weapon
        // ammunition only into reserve, capped to stock maximum minus
        // loaded rounds (872C08..40). The host already stores both together.
        self.uc2_stock_pickup_remaining_capacity(weapon, total).map_or(quantity, |room| quantity.min(room))
    }

    /// 0x86f840, standard SP with no bonus modifier: choose from min..=max.
    /// Difficulty zero doubles the authored bounds except for five equipment IDs.
    pub fn default_pickup_amount(weapon:u32, [lo,hi]:[i32;2], easy:bool, roll:f32) -> i32 {
        let scale = if easy && !matches!(weapon, 0x2c3c79ff|0x365a20de|0x7f3fd992|0x25be4291|0x28fd6448) {2.0} else {1.0};
        // A largest representable roll below 1 may round the f32 product up;
        // the source performs the same multiply/add/truncate in single precision.
        (scale*lo as f32 + (scale*(hi as f32-lo as f32)+1.0)*roll) as i32
    }

    /// Hit points one bullet of `weapon` takes from damage class `class`.
    pub fn damage(&self, weapon: u32, class: u32) -> i32 {
        self.damage.get(&(weapon, class)).copied().unwrap_or(DEFAULT_DAMAGE)
    }

    /// Only the active single-event Soldier skill against the ordinary
    /// opposing player is covered. Other sources retain the existing fallback.
    pub(crate) fn soldier_player_points(&self, skill: &WeaponSkill, modifier: f32, difficulty: u32, dda: f32) -> Option<u32> {
        if !modifier.is_finite() || modifier < 0. || !dda.is_finite() { return None; }
        Some(self.player_scale.as_ref()?.apply(skill.single_event_points?, modifier, difficulty, dda))
    }

    /// The weapon an archetype's skill fires.
    pub fn npc_weapon(&self, archetype: u32) -> Option<(&Archetype, Option<&WeaponSkill>, Option<&WeaponDef>)> {
        let a = self.archetypes.get(&archetype)?;
        let skill = self.skills.get(&a.weapon_skill);
        Some((a, skill, skill.and_then(|s| self.weapons.get(&s.weapon))))
    }
}

/// Distance along the ray `origin + t·dir` (unit `dir`) to a vertical
/// capsule standing at `foot`, if hit within `max`.
pub fn ray_capsule(origin: Vec3, dir: Vec3, foot: Vec3, radius: f32, height: f32, max: f32) -> Option<f32> {
    let base = foot + Vec3::Y * radius;
    let length = (height - 2. * radius).max(0.);
    let o = origin - base;
    if max < 0. { return None; }
    let axial = o.y.clamp(0., length);
    if (o - Vec3::Y * axial).length_squared() <= radius * radius { return Some(0.); }
    // The level clips the *entry surface*, not the closest point on
    // the axis. A wall behind the skin but in front of the actor's
    // centre must not swallow the impact.
    let mut first = f32::INFINITY;
    let a = dir.x * dir.x + dir.z * dir.z;
    let b = o.x * dir.x + o.z * dir.z;
    let c = o.x * o.x + o.z * o.z - radius * radius;
    let disc = b * b - a * c;
    if a > 1e-10 && disc >= 0. {
        let t = (-b - disc.sqrt()) / a;
        let y = o.y + t * dir.y;
        if t >= 0. && y >= 0. && y <= length { first = t; }
    }
    for cap in [0., length] {
        let q = o - Vec3::Y * cap;
        let b = q.dot(dir);
        let disc = b * b - (q.length_squared() - radius * radius);
        if disc >= 0. {
            let t = -b - disc.sqrt();
            if t >= 0. { first = first.min(t); }
        }
    }
    (first <= max && first.is_finite()).then_some(first)
}

/// The chance an NPC shot hits the player: base 0.35 at 10 m, falling
/// to a quarter at the vision range, × the NPC's accuracy multiplier;
/// halved while the player hangs or climbs. Not decoded from the AI
/// shooting curves (`*ai-shooting-dda-settings*`).
pub fn hit_chance(distance: f32, vision: f32, accuracy: f32, exposed: bool) -> f32 {
    let range = vision.max(10.);
    let falloff = 1. - 0.75 * ((distance - 10.) / (range - 10.)).clamp(0., 1.);
    let base = 0.35 * falloff * accuracy.max(0.);
    (if exposed { base } else { base * 0.5 }).clamp(0., 0.95)
}

/// Where NPCs aim at a player standing at `foot`.
pub fn aim_point(foot: Vec3) -> Vec3 {
    foot + Vec3::Y * CHARACTER_HEIGHT * AIM_HEIGHT
}

/// One player health component. `value` is the latest sampled points,
/// never the base of a per-render-frame recovery integrator.
#[derive(Clone, Debug, PartialEq)]
pub struct Health {
    pub value: f32,
    pub since_damage: f32,
    pub dead: bool,
    profile: PlayerRecovery,
    // 221410 replaces the live delay and rate. The next player Attack
    // reinstalls player-settings values (5B6C14); NPC writes persist.
    script_recovery: Option<(f32, f32)>,
    now: f64,
    // The initial rate is zero (57CA48). The first Attack configures
    // recovery. A later script write resets the timestamp, not the rate.
    recovering_from: Option<(i64, f32)>,
}

impl Default for Health {
    fn default() -> Self {
        Self::new(PlayerRecovery::default())
    }
}

impl Health {
    pub(crate) fn new(profile: PlayerRecovery) -> Self {
        Self { value: profile.maximum, since_damage: f32::INFINITY, dead: false,
            profile, script_recovery: None, now: 0., recovering_from: None }
    }
    /// Stock NPC 1CF7A8 calls A2594 in mode 0. Its initial
    /// delay is one second even when the archetype's +48 value
    /// differs. Reuse A2468's timestamped sampling, not a
    /// separate per-frame NPC regeneration shortcut.
    pub(crate) fn ordinary_npc(now: f64, maximum: f32, rate: f32) -> Self {
        let mut health = Self::new(PlayerRecovery { maximum, delay: 1., rate });
        health.now = now;
        // A2374 sets the initial +32 anchor to zero. A2594 starts
        // at full points, and A297C sets the real damage anchor.
        health.recovering_from = Some((0, maximum));
        health
    }

    /// Shared +15C component, single-player script native 221410. The
    /// +14 setter writes maximum, +10 current (not the other way round).
    /// The latter is not capped at maximum: ss-dig +14650 sets 1000/10000.
    pub(crate) fn apply_script(&mut self, delay: f32, rate: f32, maximum: i32, current: i32) {
        let (old_delay, old_rate) = self.script_recovery.unwrap_or_else(|| {
            if self.recovering_from.is_some() { (self.profile.delay, self.profile.rate) }
            else { (0., 0.) }
        });
        // 221508 FCTIWZ → A2430; convert seconds through integer game ticks.
        let delay = if delay >= 0. { (delay * 300.).trunc() * (1. / 300.) } else { old_delay };
        self.script_recovery = Some((delay, if rate >= 0. { rate } else { old_rate }));
        self.profile.maximum = maximum as f32;
        self.value = current as f32;
        self.recovering_from = Some((self.tick(), self.value));
    }
    fn tick(&self) -> i64 {
        (self.now * 300.).round() as i64
    }
    pub(crate) fn maximum(&self) -> f32 {
        self.profile.maximum
    }
    pub(crate) fn set_points(&mut self, value: f32) {
        self.value = value;
        if self.recovering_from.is_some() {
            self.recovering_from = Some((self.tick(), value));
        }
    }
    /// Take `amount`; true when this kills.
    pub fn hurt(&mut self, amount: f32, invincible: bool) -> bool {
        if self.dead || invincible || amount <= 0. {
            return false;
        }
        // A297C subtracts from the current integer reading. Other damage
        // producers can still supply fractional estimates, so do not change
        // those until their respective conversions are established.
        self.value = (self.value - amount).max(0.);
        self.since_damage = 0.;
        self.script_recovery = None;
        self.recovering_from = Some((self.tick(), self.value));
        self.dead = self.value == 0.;
        self.dead
    }
    pub fn step(&mut self, dt: f32) {
        self.advance_to(self.now + f64::from(dt));
    }
    pub(crate) fn advance_to(&mut self, seconds: f64) {
        if self.dead { return; }
        self.since_damage += (seconds - self.now).max(0.) as f32;
        self.now = seconds;
        let Some((at, base)) = self.recovering_from else { return };
        let (delay, rate) = self.script_recovery.unwrap_or((self.profile.delay, self.profile.rate));
        if base <= 0. || base >= self.profile.maximum || rate <= 0. { return; }
        // A2468 computes from +32 (last write), +36 (delay), +40 (rate),
        // +44 (stored points); it does not integrate the whole crossing frame.
        let elapsed = (self.tick() - at) as f32 * (1. / 300.) - delay;
        let gain = (elapsed.max(0.) * rate).trunc();
        self.value = (base + gain).min(self.profile.maximum);
    }
}

/// An NPC's gun: burst state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gun {
    pub cooldown: f32,
    pub burst_left: u32,
    pub ammo: u32,
    pub reloading: f32,
}

impl Gun {
    /// Request a manual refill without manufacturing rounds. The adapter's
    /// existing reload duration is an approximation; the input and magazine
    /// capacity are not. `loaded_limit` is min(owned rounds, clip capacity).
    pub(crate) fn request_player_reload(&mut self, loaded_limit:u32) -> bool {
        if self.ammo >= loaded_limit || self.reloading > 0. || self.cooldown > 0. { return false; }
        self.reloading = 1.5;
        true
    }

    /// 1CE988 ticks the existing component separately from skill
    /// selection. Advance pending work without initiating another action.
    pub(crate) fn advance_timers(&mut self, dt: f32, weapon: Option<&WeaponDef>) -> bool {
        let clip = weapon.map_or(12, |w| w.clip.max(1));
        if self.reloading > 0. {
            self.reloading -= dt;
            if self.reloading <= 0. {
                self.ammo = clip;
            }
            return false;
        }
        self.cooldown -= dt;
        self.cooldown <= 0.
    }

    /// Advance by `dt`; true when a shot fires now. `rand` draws in [0, 1).
    pub fn step(&mut self, dt: f32, weapon: Option<&WeaponDef>, skill: Option<&WeaponSkill>, rand: &mut dyn FnMut() -> f32) -> bool {
        let interval = weapon.map_or(0.5, |w| w.interval.max(0.05));
        if !self.advance_timers(dt, weapon) {
            return false;
        }
        if self.ammo == 0 {
            // Reload time is not decoded: 2 s.
            self.reloading = 2.;
            return false;
        }
        if self.burst_left == 0 {
            let (lo, hi) = skill.map_or((1, 3), |s| (s.burst_shots[0].max(1), s.burst_shots[1].max(s.burst_shots[0]).max(1)));
            self.burst_left = lo + ((hi - lo + 1) as f32 * rand()) as u32 % (hi - lo + 1);
        }
        self.burst_left -= 1;
        self.ammo -= 1;
        self.cooldown = if self.burst_left == 0 {
            let [a, b] = skill.map_or([0.6, 1.2], |s| s.burst_pause);
            interval + a + (b - a).max(0.) * rand()
        } else {
            interval
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capsule_accepts_exposed_front_even_when_centre_is_behind_scenery() {
        let o = Vec3::new(0.,1.,0.);
        let foot = Vec3::new(0.,0.,5.);
        let hit = ray_capsule(o, Vec3::Z, foot,0.4,1.8,4.75).unwrap();
        assert!((hit-4.6).abs()<1e-4);
        assert_eq!(ray_capsule(o, Vec3::Z, foot,0.4,1.8,4.59),None);
        assert_eq!(ray_capsule(foot+Vec3::Y, Vec3::Z, foot,0.4,1.8,0.01),Some(0.));
    }

    #[test]
    fn profile_scales_the_truncated_skill_value_and_preserves_zero() {
        let scale = PlayerScale {
            knots: [0., 2.5, 5., 10., 15.],
            values: [0.1, 0.3, 1., 1.5, 5.],
            hard: 1.25,
            crushing: 1.5,
        };
        assert_eq!(scale.apply(5, 0.75, 2, 7.5), 3);
        assert_eq!(scale.apply(5, 1., 0, 0.), 1);
        assert_eq!(scale.apply(0, 1., 0, 5.), 0);
        assert_eq!(scale.apply(8, 1., 3, 5.), 10);
        assert_eq!(scale.apply(8, 1., 4, 5.), 12);
        assert_eq!(scale.apply(10, 1., 2, -1.), 1);
        assert_eq!(scale.apply(10, 1., 2, 20.), 50);
    }

    #[test]
    fn pending_timers_run_without_dispatching_autonomous_action() {
        let mut component = Gun { ammo: 3, cooldown: 0.125, ..Default::default() };
        assert!(component.advance_timers(0.25, None));
        assert_eq!(component.ammo, 3);
        assert_eq!(component.burst_left, 0);
        component.reloading = 0.25;
        assert!(!component.advance_timers(0.25, None));
        assert_eq!(component.ammo, 12);
    }

    #[test]
    fn capsule_hits_and_misses() {
        let foot = Vec3::new(0., 0., 10.);
        let hit = ray_capsule(Vec3::new(0., 1., 0.), Vec3::Z, foot, 0.4, 1.8, 100.).unwrap();
        assert!((hit - 9.6).abs() < 1e-3, "{hit}");
        assert!(ray_capsule(Vec3::new(1., 1., 0.), Vec3::Z, foot, 0.4, 1.8, 100.).is_none());
        assert!(ray_capsule(Vec3::new(0., 3., 0.), Vec3::Z, foot, 0.4, 1.8, 100.).is_none());
        assert!(ray_capsule(Vec3::new(0., 1., 0.), Vec3::Z, foot, 0.4, 1.8, 5.).is_none());
    }

    #[test]
    fn native_recovery_uses_timestamp_and_truncates_before_new_damage() {
        let mut h = Health::default();
        h.set_points(70.);
        h.advance_to(30.);
        assert_eq!(h.value, 70.); // no attack yet
        h.set_points(100.);
        assert!(!h.hurt(35., false));
        h.advance_to(30. + 1814. / 300.);
        assert_eq!(h.value, 65.);
        assert!(!h.hurt(5., false));
        assert_eq!(h.value, 60.);
        let at = h.now;
        h.advance_to(at + 6.);
        assert_eq!(h.value, 60.);
        h.advance_to(at + 6.05);
        assert_eq!(h.value, 61.);
        h.set_points(80.);
        h.advance_to(at + 12.05);
        assert_eq!(h.value, 80.);
        h.advance_to(at + 13.05);
        assert_eq!(h.value, 100.);
        assert!(h.hurt(100., false));
        h.step(30.);
        assert_eq!(h.value, 0.);
    }

    #[test]
    fn health_regenerates_after_the_delay() {
        let mut h = Health::default();
        assert!(!h.hurt(30., false));
        h.step(1.);
        assert_eq!(h.value, 70.);
        h.step(REGEN_DELAY);
        assert!(h.value > 70.);
        assert!(!h.hurt(500., true));
        assert!(h.hurt(500., false));
        assert!(h.dead);
    }

    #[test]
    fn partial_player_reload_requires_reserve_and_does_not_refill_the_magazine_immediately() {
        let mut gun=Gun{ammo:7,..Default::default()};
        assert!(!gun.request_player_reload(7));
        assert!(gun.request_player_reload(8));
        assert_eq!(gun.ammo,7);
        assert!(!gun.request_player_reload(8));
    }

    #[test]
    fn gun_fires_bursts_then_reloads() {
        let w = WeaponDef { automatic: true, class: 1, interval: 0.1, clip: 4, pellets: 1, ..Default::default() };
        let s = WeaponSkill { weapon: 0, burst_pause: [0.5, 0.5], burst_shots: [2, 2], laser_shot_hold: None, single_event_points: None };
        let mut g = Gun { ammo: 4, ..Default::default() };
        let mut r = || 0.;
        let shots: Vec<bool> = (0..40).map(|_| g.step(0.05, Some(&w), Some(&s), &mut r)).collect();
        assert_eq!(shots.iter().filter(|s| **s).count(), 4);
        assert!(g.reloading > 0.);
    }

    #[test]
    fn hit_chance_falls_with_distance() {
        assert!(hit_chance(5., 60., 1., true) > hit_chance(50., 60., 1., true));
        assert_eq!(hit_chance(5., 60., 0., true), 0.);
        assert!(hit_chance(5., 60., 1., false) < hit_chance(5., 60., 1., true));
    }
}
