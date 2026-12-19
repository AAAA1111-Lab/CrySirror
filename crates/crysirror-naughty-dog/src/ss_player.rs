// SPDX-License-Identifier: MPL-2.0
//! Player script natives (`DcPlayer*`, PPU 0x670000–0x679000).
use super::{Ctx, Setting};
use crate::dc::{Dc, sid};
use crate::script::{MAX_ARGS, Status};
use anyhow::{Context, Result};

/// PPU 0x14d574: the radial controller dead zone is 0.2 (0xad2bc);
/// compare the normalized camera-space heading with the target at dot > 0.7.
/// Pad::left is right/up, unlike the hardware's raw negative-Y forward.
fn stick_towards(stick:[f32;2],camera:[f32;3],player:[f32;3],target:[f32;3])->bool {
    let s=glam::Vec2::from_array(stick);
    if s.length_squared()<=0.2_f32.powi(2){return false;}
    let Some(f)=glam::Vec2::new(camera[0],camera[2]).try_normalize() else{return false;};
    let wish=(glam::Vec2::new(-f.y,f.x)*s.x+f*s.y).normalize_or_zero();
    let offset=glam::Vec2::new(target[0]-player[0],target[2]-player[2]).normalize_or_zero();
    wish.dot(offset)>0.7
}

/// BCAS20097 678810..6788CC. Project the offset, not the actor's
/// forward. A vertically aligned point uses world +Z, including when
/// the player faces the opposite way. The angular boundary is exclusive.
pub(crate) fn facing_position(p: [f32; 3], q: [f32; 4], target: [f32; 3], degrees: f32) -> bool {
    let offset = glam::Vec3::new(target[0] - p[0], 0., target[2] - p[2]);
    let direction = if offset.length_squared() > 1e-30 {
        offset.normalize()
    } else {
        glam::Vec3::Z
    };
    let forward = glam::Quat::from_array(q).normalize() * glam::Vec3::Z;
    forward.dot(direction).clamp(-1., 1.).acos().to_degrees() < degrees
}

/// The UC1 restore template is owned by the chapter/save path, not the
/// live player's selected weapon. BCUS98103 0x5241b0 only replaces the
/// global 36-byte record. The host's explicit fresh-game/chapter entry
/// separately installs that template into the new inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Uc1StartingSet([(u32, i32); 3]);

impl Uc1StartingSet {
    fn read(dc: &Dc) -> Result<Option<Self>> {
        let Some(module) = dc.module(sid("player-settings")) else { return Ok(None); };
        let Some(&(_, set)) = module.entries.iter()
            .find(|(name, _)| *name == sid("*player-starting-weapons*")) else { return Ok(None); };
        let within = |p: u32, n: u32| p.checked_sub(module.base).and_then(|i| i.checked_add(n))
            .is_some_and(|end| end <= module.len);
        let header = set.checked_sub(4).context("missing UC1 weapon set class")?;
        anyhow::ensure!(within(header, 40) && dc.mem.u32(header)? == 0xb220_a6c4,
            "invalid UC1 starting weapon set");
        let mut slots = [(0, 0); 3];
        for (i, slot) in slots.iter_mut().enumerate() {
            let row = set + 12 * i as u32;
            let string = dc.mem.u32(row)?;
            anyhow::ensure!(within(string, 1), "UC1 starting weapon name outside player settings");
            let name = dc.mem.cstr(string)?;
            let weapon = dc.mem.u32(row + 4)?;
            let ammo = dc.mem.u32(row + 8)? as i32;
            anyhow::ensure!(within(string, u32::try_from(name.len())? + 1)
                && !name.is_empty() && sid(&name) == weapon && ammo >= 0,
                "invalid UC1 starting weapon row");
            *slot = (weapon, ammo);
        }
        Ok(Some(Self(slots)))
    }

    fn start_new_inventory(self, inner: &mut super::Inner) -> Result<()> {
        let mut weapons = std::collections::BTreeMap::new();
        let mut selected = None;
        for (i, (weapon, ammo)) in self.0.into_iter().enumerate() {
            if weapon != sid("none") {
                anyhow::ensure!(weapons.insert(weapon, ammo).is_none(), "duplicate UC1 starting weapon");
                if i != 2 { selected.get_or_insert(weapon); }
            }
        }
        inner.weapons = weapons;
        inner.current_weapon = selected;
        inner.holstered = true;
        Ok(())
    }
}

fn reset_uc1_checkpoint_weapon_template(dc: &Dc, inner: &mut super::Inner) -> Result<()> {
    if let Some(template) = Uc1StartingSet::read(dc)? {
        inner.uc1_starting_weapon_set = Some(template);
    }
    Ok(())
}

/// Original fresh-game/chapter loadout. Not invoked on natural subnode
/// or level changes; an empty saved loadout is legitimate.
pub(super) fn reset_starting_weapons(dc: &Dc, inner: &mut super::Inner) -> Result<()> {
    if dc.uc1 {
        reset_uc1_checkpoint_weapon_template(dc, inner)?;
        if let Some(template) = inner.uc1_starting_weapon_set {
            template.start_new_inventory(inner)?;
        }
        return Ok(());
    }
    if let Some(&set) = dc.symbols.get(&sid("*player-starting-weapons*")) {
        inner.weapons.clear();
        inner.current_weapon = None;
        inner.holstered = true;
        for slot in 0..4 {
            let weapon = dc.mem.u32(set + 16 * slot + 4)?;
            if weapon != 0 && weapon != sid("none") {
                inner.weapons.insert(weapon, dc.mem.u32(set + 16 * slot + 8)? as i32);
                inner.current_weapon.get_or_insert(weapon);
            }
        }
    }
    Ok(())
}

/// 0x575ed0 records player position, distance threshold and time budget.
#[derive(Clone, Copy, Debug)]
pub(super) struct MoveTracker {
    start: glam::Vec3,
    radius_sq: f32,
    expires: f64,
}
impl MoveTracker {
    fn new(start: [f32; 3], distance: f32, timeout: f32, now: f64) -> Self {
        Self { start: start.into(), radius_sq: distance * distance, expires: now + f64::from(timeout) }
    }
    /// sub_575f1c checks the timer first, then squared displacement (not
    /// accumulated travel). Both calls can occur in the same native tick.
    pub(super) fn sample(self, at: [f32; 3], now: f64) -> [Option<u32>; 2] {
        [(now >= self.expires).then_some(0x9ebe_1a10),
         (self.start.distance_squared(at.into()) > self.radius_sq).then_some(0x0224_6218)]
    }
}

/// Script setting keys. `sub_15F480(owner, variable, value, priority)`
/// overrides a setting variable for 9 frames (`sub_15E628`, expiry frame
/// + 9). Natives whose owner sid is their own name are keyed by it; those
/// sharing the `script` owner are keyed by the variable's address.
pub const SETTING_BRUTAL_MELEE_DISABLED: u32 = 0x8e83_955a;
pub const SETTING_INVINCIBLE: u32 = 0xa707_046c;
pub const SETTING_LIGHT_COMBO_TUTORIAL: u32 = 0x0892_ffa1;
/// `set-player-infinite-ammo` writes its flag through `sub_15F8AC` into
/// the setting variable at 0xF5041A; the address keys it.
pub const SETTING_INFINITE_AMMO: u32 = 0x00f5_041a;
/// `set-ragdoll-flow` (`sub_15F934`, value float) and
/// `allow-camera-cut-compensate` settings.
pub const SETTING_RAGDOLL_FLOW: u32 = 0x00e1_4cb0;
/// `player-force-hard-land`: owner `script`, variable 0xF504F1, value true
/// at priority 100; the next landing is a hard one.
pub const SETTING_FORCE_HARD_LAND: u32 = 0x00f5_04f1;
pub const SETTING_CAMERA_CUT_COMPENSATE: u32 = 0xfaa7_265b;
// 67350C: E10674 -> DC627C; DBE42C -> F5047D. Sibling force-stealth
// reads DBE434 -> F5047C instead. Both pass zero extra ticks to 15F480.
pub const SETTING_FORCE_STEALTH: u32 = 0x00f5_047c;
pub const SETTING_FORCE_NO_STEALTH: u32 = 0x00f5_047d;
// 6723CC: TOC DBE398 -> F504A0, owner 97E5FDAB, byte true, 30 extra ticks.
// Retail 5409FC returns 0.5 in place of collision object member +E4 while set.
// Do not replace every world collision radius: these are scoped controller reads.
pub const SETTING_FORCE_UBOAT_COLLISION: u32 = 0x00f5_04a0;
// BCAS25009 4B95DC / 4B950C: independent per-mode walk/run slots.
// This runtime currently exposes the ordinary player mode (index zero).
pub(super) const UC3_STEALTH_GAIT: [u32; 2] = [0x0126_5ee0, 0x0126_5ef0];
const SETTING_FRAMES: u64 = 9;

/// Flag overrides set to true by their natives, keyed by the setting
/// variable each writes (`sub_15F480(owner, variable, &true, 100)`,
/// variables resolved from the TOC; owner sids in parentheses where they
/// differ from the name).
pub const FLAG_SETTINGS: &[(&str, u32)] = &[
    ("set-player-no-igc-kill-grenade", 0x00f5_0530),
    ("disable-player-cover-exit", 0x00f5_0503),
    ("player-disable-blindfire-targeting", 0x00f5_0529),
    ("player-no-reload", 0x00f5_041c),
    ("player-disable-melee", 0x00f5_0534),
    ("player-force-hanging", SETTING_FORCE_HANG),
    ("player-disable-flat-jump", SETTING_DISABLE_FLAT_JUMP),
    ("journal-disable", 0x00f5_0538),
    ("disable-follow-camera-collision", 0x00f5_047b),
    ("player-disable-cover", 0x00f5_04ea),
    ("player-disable-cover-exit-over", 0x00f5_047e),
    // 673788 posts its own variable. Neither of the tutorial's ordinary
    // exit/vault inhibitors is this around-the-side gate (55EC7C).
    ("disable-low-cover-exit-around", 0x00f5_0528),
    ("force-stealth-off", 0x00e1_63f4),
    ("player-disable-jump", SETTING_DISABLE_JUMP),
    ("player-disable-jump-from-edge", SETTING_DISABLE_EDGE_JUMP),
    ("player-disable-edge-180", SETTING_DISABLE_EDGE_180),
    ("player-force-dyno-jump-up", SETTING_FORCE_DYNO_UP),
    ("player-train-wreck-dyno-jump-hack", SETTING_DYNO_TRAIN_SLOPE_BYPASS),
    ("player-force-medium-combo-tutorial", 0x00f4_0e1b),
    ("player-force-stealth", SETTING_FORCE_STEALTH),
    ("player-force-no-stealth", SETTING_FORCE_NO_STEALTH),
    ("player-hide-weapons", 0x00f5_0536),
    ("player-set-teaching-combo-mode", 0x00f4_0e1d),
    ("set-player-on-collapsing-building", 0x00f5_052e),
    ("dont-collide-against-allies", 0x00f5_0434),
    // owner `blindfire-only-right`
    ("player-blindfire-only-right", 0x00f6_3538),
    ("player-disable-cover-switch", 0x00f5_0550),
    ("player-disable-roll", SETTING_DISABLE_ROLL),
    ("rail-enable-truck-jump", 0x00f6_e74c),
    ("set-player-carry-npc-slow-walk", 0x00f5_1298),
    ("sla-force-tackle", 0x00ec_6294),
    ("camera-shake-in-zoom-camera", 0x00f5_0532),
];
// Native wrappers 0x67287C / 0x6728F4 write these independent settings
// through sub_15F480 (bool) and sub_15F934 (float), for the same nine ticks.
// They are not an instruction to teleport or forcibly trigger a jump.
pub const SETTING_DYNO_TRAIN_SLOPE_BYPASS: u32 = 0x00f5_0553;
/// Server slot (TOC 0xdbe410) refreshed by 0x67314c for nine script ticks.
pub const SETTING_JUMP_SPAWNER: u32=0x00f5_0548;
pub const SETTING_TARGET_SPAWNER_ANGLE: u32=0x00f5_0524;
/// The disc default at 0xdbe444. 0x6fefd0 compares a dot product against
/// this scalar times PI/180, not cos(degrees).
pub const DEFAULT_TARGET_SPAWNER_ANGLE: f32=f32::from_bits(0x42206d9d);
pub const SETTING_DYNO_AIM_ANGLE: u32 = 0x00f5_04d0;
pub const SETTING_FORCE_DYNO_UP: u32 = 0x00f5_04e0;
pub const SETTING_FORCE_HANG: u32 = 0x00f5_04e2;
pub const SETTING_DISABLE_EDGE_JUMP: u32 = 0x00f5_042d;
/// 0x67305C -> 0x15F480: independently gates the opposed-edge query at 0x5AD27C.
pub const SETTING_DISABLE_EDGE_180: u32 = 0x00f5_04e3;
pub const SETTING_DISABLE_FLAT_JUMP: u32 = 0x00f5_04e7;
pub const SETTING_DISABLE_JUMP: u32 = 0x00f5_04e4;
pub const SETTING_DISABLE_ROLL: u32 = 0x00f5_04e9;
pub const SETTING_DISABLE_COVER: u32 = 0x00f5_04ea;
pub const SETTING_NO_RELOAD: u32 = 0x00f5_041c;
pub const SETTING_HIDE_WEAPONS: u32 = 0x00f5_0536;
/// `set-player-max-fall-height (metres)`: `sub_15F934` float override of
/// 0xF5050C (owner 0x2516CF0D), default 8 m; falls beyond it kill.
pub const SETTING_MAX_FALL_HEIGHT: u32 = 0x00f5_050c;
pub const DEFAULT_MAX_FALL_HEIGHT: f32 = 8.;
/// `set-reverse-jump-enable (on)`: owner 0xF7374238, variable 0xF50495.
pub const SETTING_REVERSE_JUMP: u32 = 0x00f5_0495;
/// `player-force-aiming-time (seconds)`: owner `player-force-aiming-time`,
/// variable 0xF503FE, held for `seconds × 300` extra ticks.
pub const SETTING_FORCE_AIMING: u32 = 0x00f5_03fe;


type Reply = Option<(u32, Status)>;

impl Ctx<'_> {
    fn set_setting(&mut self, id: u32, value: u32) {
        let until = self.inner.frame + SETTING_FRAMES;
        self.inner.settings.insert(id, Setting::through_frame(value, until));
    }
    /// An override held `seconds` longer (the last `sub_15F480` argument
    /// adds ticks to the expiry).
    fn set_setting_for(&mut self, id: u32, value: u32, seconds: f32) {
        let frames = (seconds.max(0.) / self.world.frame_seconds().max(1e-3)).ceil() as u64;
        let until = self.inner.frame + SETTING_FRAMES + frames;
        self.inner.settings.insert(id, Setting::through_frame(value, until));
    }

    pub(super) fn player_native(&mut self, dc: &mut Dc, name: &str, a: &[u32; MAX_ARGS], n: usize) -> Result<Reply> {
        let ok = |v: u32| Ok(Some((v, Status::Continue)));
        let player = self.world.locator(sid("player")).is_some();
        if let Some(&(_, var)) = FLAG_SETTINGS.iter().find(|(k, _)| *k == name) {
            // 6730D4 → DBE40C. Keep the generic setting mirror for
            // script queries, but time the actual grip override in game ticks.
            if var == SETTING_FORCE_HANG { self.world.force_hanging(); }
            // 670B1C → 15F480, no extension; not nine controller updates.
            if var == SETTING_FORCE_DYNO_UP { self.world.force_dyno_jump_up(); }
            // 672124 also uses 15F480, +9 game ticks with no extension.
            if var == SETTING_DISABLE_FLAT_JUMP { self.world.suppress_in_place_jump(); }
            if dc.uc3 && matches!(var, SETTING_FORCE_STEALTH | SETTING_FORCE_NO_STEALTH) {
                // Distinct UC3 slots at 126EF0E/0F, registered by
                // 50C9E8/50CA88. Both reset their base to false then
                // publish true, priority 100 and no extra time via
                // 9B0EE4. Preserve separate shadow keys for the host.
                self.inner.settings.insert(var, Setting::uc3_through_tick(1, self.world.now(), 9));
            } else if dc.uc3 && matches!(var, SETTING_DISABLE_JUMP | SETTING_DISABLE_EDGE_JUMP | SETTING_DISABLE_ROLL) {
                // BCAS25009 50C1BC/50E558/50E20C -> 9B0EE4: true,
                // priority 100, extra 0. +9 ticks on world clock +136
                // (9D70D0..7104; 1/300s), inclusive at 9B07AC..7C4.
                self.inner.settings.insert(var, Setting::uc3_through_tick(1, self.world.now(), 9));
            } else {
                self.set_setting(var, 1);
            }
            return ok(0);
        }
        match name {
            "player-fell-to-death?" if dc.uc3 && !dc.uc1 && n == 0 => {
                // BCAS25009 OPD 1176BC0 -> 5109C4. The zero-argument
                // calls in Victorian Station and Yemen have no actor:
                // 97D538 returns null, 510AB8 skips the actor operation
                // and 510B40 writes false. An unbound sentinel reads as
                // true in the source's negated guard. Do not infer the
                // nonzero-argument receiver or use a host death flag.
                return ok(0);
            }
            "set-stealth-walk-type" | "set-stealth-run-type" if dc.uc3 && !dc.uc1 => {
                // 51855C/51843C validate the ID in *player-movement-anim-list*.
                // 4B950C/4B95DC restore the native default then enqueue
                // the StringId for +9 world ticks (9B0DA4, extra time 0).
                // Original Victorian +1D70/+1D88 pass an explicit
                // zero as the second argument; both PPU wrappers
                // dispatch the validated ID with r4 (mode) equal to zero.
                if (n == 1 || (n == 2 && a[1] == 0)) && self.world.uc3_movement_row_exists(a[0]) {
                    let slot = UC3_STEALTH_GAIT[usize::from(name == "set-stealth-run-type")];
                    self.inner.settings.insert(slot, Setting::uc3_through_tick(a[0], self.world.now(), 9));
                }
            }
            // 671FBC: script/DBE370 -> F504F0, true, priority 100,
            // no extra ticks. This setting uses the 300 Hz game clock.
            "player-disable-ledge-grab" => self.world.suppress_top_ledge_grab(),
            // DBEC7C → DF9EF8 → 67219C, .9 in F504F4 for +9 game ticks.
            "player-force-shorter-jumps" => self.world.force_shorter_jumps(),
            // 6731BC gives F5052F a false base and a priority-100
            // override until 15F480's clock + 9 + 300. This clock is
            // in 300 Hz game ticks, not calls to the host frame loop.
            "force-death-camera" => {
                let tick = (self.world.now() * 300.).round() as i64;
                self.world.force_death_camera(tick + 9 + 300);
            }
            "force-uboat-collision" => {
                self.inner.settings.insert(SETTING_FORCE_UBOAT_COLLISION,
                    Setting::through_frame(1, self.inner.frame + SETTING_FRAMES + 30));
            }
            "set-player-max-fall-height" => self.set_setting(SETTING_MAX_FALL_HEIGHT, if n > 0 { a[0] } else { DEFAULT_MAX_FALL_HEIGHT.to_bits() }),
            "player-set-dyno-jump-aim-angle" => {
                if n > 0 { self.set_setting(SETTING_DYNO_AIM_ANGLE, a[0]); }
            }
            "set-player-jump-spawner" => { if n>0 { self.set_setting(SETTING_JUMP_SPAWNER,a[0]); } }
            "set-target-spawner-angle" => {
                self.set_setting(SETTING_TARGET_SPAWNER_ANGLE,if n>0{a[0]}else{DEFAULT_TARGET_SPAWNER_ANGLE.to_bits()});
            }
            "set-reverse-jump-enable" if n == 1 => self.set_setting(SETTING_REVERSE_JUMP, u32::from(a[0] != 0)),
            "player-force-aiming-time" if n == 1 => {
                let t = f32::from_bits(a[0]);
                if t < 0. {
                    self.inner.error(format!("player-force-aiming-time : negative time {t} specified, setting time to 0.0"));
                }
                self.set_setting_for(SETTING_FORCE_AIMING, 1, t.max(0.));
            }
            // (set-reload-pistol-if-empty on): a persistent variable write
            // (`sub_15F8AC`, 0xF5049A), like infinite ammo.
            "set-reload-pistol-if-empty" if n == 1 => {
                self.inner.settings.insert(0x00f5_049a, Setting::through_frame(u32::from(a[0] != 0), u64::MAX));
            }
            "player-disable-brutal-melee" => self.set_setting(SETTING_BRUTAL_MELEE_DISABLED, 1),
            "set-ragdoll-flow" if n > 0 => self.set_setting(SETTING_RAGDOLL_FLOW, a[0]),
            "player-force-hard-land" => self.set_setting(SETTING_FORCE_HARD_LAND, 1),
            "allow-camera-cut-compensate" => self.set_setting(SETTING_CAMERA_CUT_COMPENSATE, 1),
            // (player-disable-controls-explicit mask): as
            // `player-disable-controls`; mask 0 disables nothing.
            "player-disable-controls-explicit" => {
                // UC3 50B254 is likewise a diagnostic-only native.
                if dc.uc3 { return ok(0); }
                self.world.player_control_mask(if n == 0 { 0 } else { a[0] });
            }
            "set-player-invincible" => self.set_setting(SETTING_INVINCIBLE, 1),
            // Also clears the tutorial's pending state (`sub_15FDCC`).
            "player-force-light-combo-tutorial" => self.set_setting(SETTING_LIGHT_COMBO_TUTORIAL, 1),
            "set-player-infinite-ammo" => {
                let on = n > 0 && a[0] != 0;
                self.set_setting(SETTING_INFINITE_AMMO, u32::from(on));
            }
            // The melee combo window belongs to the melee skill's states
            // (`sub_708EF0` 0xE1938143 / 0xFA706B68): the player
            // controller has none, so no combo is open.
            "player-can-melee-combo?" => return ok(0),
            // (player-in-combat?): the global combat flag (`sub_7E8748`):
            // an NPC in combat.
            "player-in-combat?" => {
                let fighting = self.world.agents_ref().is_some_and(|x| x.agents.values().any(|a| a.in_combat()));
                return ok(u32::from(fighting));
            }
            // The carried object's id (+0x4C) while carrying; nothing is
            // ever picked up by the controller.
            "get-player-carried-object" => {
                if !player {
                    self.inner.error("DcGetPlayerCarriedObject: cannot find player".into());
                }
                return ok(self.world.player_carried().unwrap_or(0));
            }
            // Inventory at player +0x388 (`sub_2CE6D0`).
            "player-has-weapon?" => {
                let weapon = if n > 0 { a[0] } else { 0 };
                return ok(u32::from(player && self.inner.weapons.contains_key(&weapon)));
            }
            // (give-player-weapon weapon [ammo]): set the ammo of a held
            // weapon, or spawn one (`sub_873F68`, full ammo for -1) and
            // send the player its pick-up event.
            "give-player-weapon" => {
                if player && n > 0 {
                    let ammo = if n > 1 { a[1] as i32 } else { -1 };
                    let held = self.inner.weapons.contains_key(&a[0]);
                    if !held || ammo > -1 {
                        self.inner.weapons.insert(a[0], ammo);
                    }
                    self.inner.current_weapon = Some(a[0]);
                }
                return ok(0);
            }
            // UC1 0x1883b0 -> 0x5241b0 overwrites its saved set, not a
            // live player's weapon or holster. UC2 has a separate layout.
            "weapon-set-reset" => {
                if dc.uc1 {
                    reset_uc1_checkpoint_weapon_template(dc, self.inner)?;
                } else {
                    reset_starting_weapons(dc, self.inner)?;
                }
                return ok(0);
            }
            // (player-set-prone-mode settings): the prone settings record
            // (player +0x2190); the controller has no prone movement.
            "player-set-prone-mode" => {
                if player && n > 0 {
                    self.inner.prone = Some(a[0]);
                }
                return ok(0);
            }
            // (mirror-aiming-at? object frame): the object's process is asked
            // (event 0x318A8879) whether the player aims at the frame; the
            // controller has no aiming, so it never does.
            "mirror-aiming-at?" => {
                if n <= 1 {
                    self.inner.error("mirror-aiming-at? : not enough parameters".into());
                } else if a[1] == 0 {
                    self.inner.error("mirror-aiming-at? : passed null boundFrame".into());
                }
                return ok(0);
            }
            // (get-joint-angle-diff-from-bindpose object joint): degrees
            // between the joint's current local rotation and its bind
            // rotation (`sub_151E60`, × 57.29578).
            "get-joint-angle-diff-from-bindpose" => {
                if n <= 1 {
                    self.inner.error(format!("{name}: Expected 2 arguments: (object-name string) (joint-name string)"));
                    return ok(0);
                }
                let object = self.inner.process(a[0]).and_then(|p| self.inner.procs[p].spawner).unwrap_or(if a[0] == sid("self") { self.proc.and_then(|p| self.inner.procs[p].spawner).unwrap_or(0) } else { a[0] });
                return match self.world.joint_bind_angle(object, a[1]) {
                    Some(radians) => ok((radians * 57.295_78).to_bits()),
                    None => {
                        self.inner.error(format!("{name}: Object {object:#010x} has no joint {:#010x}", a[1]));
                        ok(0)
                    }
                };
            }
            "player-in-state?" => {
                if n == 0 || a[0] == 0 {
                    return ok(0);
                }
                return ok(u32::from(self.world.player_state() == Some(a[0])));
            }
            // (kill-player-no-anim [ragdoll] [death-cam] [delay]): defaults
            // false, true, 1/15 s; 1 when there is a player.
            "kill-player-no-anim" => {
                if !player {
                    return ok(0);
                }
                let ragdoll = n > 0 && a[0] != 0;
                let camera = n < 2 || a[1] != 0;
                let delay = if n > 2 { f32::from_bits(a[2]) } else { 1. / 15. };
                self.world.kill_player(ragdoll, camera, delay);
                return ok(1);
            }
            _ => return self.player_native2(dc, name, a, n),
        }
        ok(0)
    }

    fn state_is(&self, class: &str) -> bool {
        self.world.player_state() == Some(sid(class))
    }

    /// Player queries and requests served by the host controller.
    fn player_native2(&mut self, dc: &mut Dc, name: &str, a: &[u32; MAX_ARGS], n: usize) -> Result<Reply> {
        let ok = |v: u32| Ok(Some((v, Status::Continue)));
        let okf = |v: f32| Ok(Some((v.to_bits(), Status::Continue)));
        let f = |i: usize, default: f32| if n > i { f32::from_bits(a[i]) } else { default };
        let player = self.world.locator(sid("player"));
        let point = |dc: &Dc, at: u32| -> Result<[f32; 3]> { Ok([dc.mem.f32(at)?, dc.mem.f32(at + 4)?, dc.mem.f32(at + 8)?]) };
        match name {
            // (kill-player): 673B28 sends C8887624 to a live primary
            // Player. This is admission, not a Death or retry receipt.
            "kill-player" => ok(u32::from(self.world.request_primary_kill())),
            // (fall-to-death flag value): event 0x9C13A939 to the player.
            "fall-to-death" => {
                self.world.player_request(PlayerRequest::Kill { fall: true });
                ok(0)
            }
            // Health system +348: set (+0x10) / get (+0x24) whole hit points.
            "set-player-health" => {
                if player.is_none() {
                    self.inner.error("pget-player-health: cannot find player".into());
                } else if n > 0 {
                    self.world.player_request(PlayerRequest::SetHealth(a[0] as i32 as f32));
                }
                ok(0)
            }
            "get-player-health" => {
                if player.is_none() {
                    self.inner.error("pget-player-health: cannot find player".into());
                    return ok(0);
                }
                ok(self.world.player_hit_points() as u32)
            }
            // The length of the player's horizontal velocity.
            "get-player-speed" => {
                if player.is_none() {
                    self.inner.error("get-player-speed: cannot find player".into());
                }
                okf(self.world.player_speed().unwrap_or(0.))
            }
            // (player-turn-to point) (`sub_5794C0`).
            "player-turn-to" => {
                if n > 0 && a[0] != 0 {
                    let p = point(dc, a[0])?;
                    self.world.player_request(PlayerRequest::TurnTo(p));
                }
                ok(0)
            }
            "player-climb-up" => {
                self.world.player_request(PlayerRequest::ClimbUp);
                ok(0)
            }
            "player-force-edge-fall" => {
                self.world.player_request(PlayerRequest::EdgeFall);
                ok(0)
            }
            // (player-force-jump-at locator).
            "player-force-jump-at" => {
                if n > 0 && a[0] != 0 {
                    let p = point(dc, a[0])?;
                    self.world.player_request(PlayerRequest::JumpAt(p));
                }
                ok(0)
            }
            "player-unparent" => {
                self.world.player_request(PlayerRequest::Unparent);
                ok(0)
            }
            "player-hide-this-frame" => {
                self.world.player_request(PlayerRequest::HideThisFrame);
                ok(0)
            }
            "player-go-ragdoll" => {
                self.world.player_request(PlayerRequest::Ragdoll);
                ok(0)
            }
            "player-fire-weapon-at-reticle" => {
                self.world.player_request(PlayerRequest::Fire);
                ok(0)
            }
            // (player-take-melee-damage attacker).
            "player-take-melee-damage" => {
                if n == 0 {
                    self.inner.error("player-take-melee-damage: not enough parameters".into());
                    return ok(0);
                }
                if self.world.locator(a[0]).is_none() {
                    self.inner.error(format!("player-take-melee-damage: cannot find attacker {:#010x}", a[0]));
                    return ok(0);
                }
                self.world.player_request(PlayerRequest::MeleeDamage(a[0]));
                ok(0)
            }
            "player-climbing-up?" => ok(u32::from(self.state_is("EdgeClimbUp"))),
            "player-in-cover?" => ok(u32::from(self.state_is("Cover"))),
            "player-can-melee?" => ok(self.world.player_can_melee(self.proc.map(|p|self.inner.procs[p].name)) as u32),
            // No swing bars or combo-teaching predicates in the controller.
            "player-hanging-on-bar?" | "player-is-aiming?" | "player-teach-combo-square?" | "player-teach-combo-triangle?" => {
                if name == "player-hanging-on-bar?" && player.is_none() {
                    self.inner.error("player-hanging-on-bar? - player not found".into());
                }
                ok(0)
            }
            "player-aim-time?" => okf(0.),
            "player-pushing?" => {
                if n == 0 {
                    self.inner.error("player-pushing? - expects one argument 'name' of string type".into());
                    return ok(0);
                }
                // 6743E0 -> 710C58 compares the explicit receiver, including
                // self, to the current feature actor (not player support).
                let target = self.object(a[0]);
                ok(u32::from(self.world.player_edge_push().is_some_and(|(owner, _)| owner == target)))
            }
            "player-pushing-speed" => okf(self.world.player_edge_push().map_or(0., |(_, speed)| speed)),
            "player-push-forward-speed" => okf(0.),
            "player-initiate-melee" => {self.world.initiate_melee();ok(0)},
            // Hurt within the last half second.
            "player-check-for-got-hit" => ok(u32::from(self.world.player_hit_age() < 0.5)),
            "get-player-platform" => ok(self.world.player_support().unwrap_or(0)),
            // (player-has-weapon-and-ammo? weapon) / (…-and-no-ammo? weapon):
            // -1 stands for the weapon's full load.
            "player-has-weapon-and-ammo?" | "player-has-weapon-and-no-ammo?" => {
                let ammo = if n > 0 { self.inner.weapons.get(&a[0]).copied() } else { None };
                let want_ammo = name == "player-has-weapon-and-ammo?";
                ok(u32::from(ammo.is_some_and(|v| (v != 0) == want_ammo)))
            }
            // (remove-player-weapon weapon) / (player-remove-weapons).
            "remove-player-weapon" | "player-remove-weapons" => {
                if name == "player-remove-weapons" {
                    self.inner.weapons.clear();
                } else if n > 0 {
                    self.inner.weapons.remove(&a[0]);
                }
                if self.inner.current_weapon.is_some_and(|w| !self.inner.weapons.contains_key(&w)) {
                    self.inner.current_weapon = self.inner.weapons.keys().next().copied();
                }
                ok(0)
            }
            // UC1 DC handler 195368 posts 2e0a4317 with a constant zero
            // payload. OldPlayer 2c3b20..2c3b74 resolves its controller
            // +0x110, vtable +0xfc -> 32b5e0, the immediate stow operation.
            // Script words must not leak into the later title's mode API.
            "holster-player-weapon" if dc.uc1 => {
                if self.world.uc1_has_live_weapon_controller() {
                    self.inner.holstered = true;
                }
                ok(0)
            }
            // (holster-player-weapon mode): `immediate`, `fast`, `slow` or
            // `false` (draw again).
            "holster-player-weapon" => {
                let mode = if n > 0 { a[0] } else { sid("slow") };
                self.inner.holstered = mode != sid("false") && mode != 0;
                ok(0)
            }
            // (player-instant-draw-weapon weapon).
            "player-instant-draw-weapon" => {
                if n > 0 && self.inner.weapons.contains_key(&a[0]) {
                    self.inner.current_weapon = Some(a[0]);
                }
                self.inner.holstered = false;
                ok(0)
            }
            // (player-facing-position? point max-degrees): the angle between
            // the player's forward and the point.
            "player-facing-position?" => {
                let (Some((p, q)), true) = (player, n > 1 && a[0] != 0) else { return ok(0) };
                let target = point(dc, a[0])?;
                ok(u32::from(facing_position(p, q, target, f(1, 0.))))
            }
            // (player-in-npc-way? npc): within 1.5 m ahead of the NPC.
            "player-in-npc-way?" => {
                let (Some((p, _)), Some((o, q))) = (player, if n > 0 { self.world.locator(a[0]) } else { None }) else { return ok(0) };
                let fwd = glam::Quat::from_array(q).normalize() * glam::Vec3::Z;
                let d = glam::Vec3::from_array(p) - glam::Vec3::from_array(o);
                ok(u32::from(d.length() < 1.5 && d.dot(fwd) > 0.))
            }
            // The grabbable edge nearest the player (within 3 m).
            "player-get-closest-edge-locator" => {
                let Some((p, _)) = player else {
                    self.inner.error("player-get-closest-edge-locator: Can't find player.".into());
                    return ok(0);
                };
                match self.world.closest_edge(p, 3.) {
                    Some((at, q)) => ok(crate::ss::rail_natives::alloc_frame(dc, at, q)?),
                    None => {
                        self.inner.error("player-get-closest-edge-locator: Can't find edge locator.".into());
                        ok(0)
                    }
                }
            }
            // (is-stick-pressed-towards point): the left stick, taken in the
            // camera's frame, points within 45° of the direction to the
            // point.
            "is-stick-pressed-towards" => {
                let (Some((p, _)), Some(cam), true) = (player, self.world.camera_forward(), n > 0 && a[0] != 0) else { return ok(0) };
                let s = self.world.sticks(0);
                ok(u32::from(stick_towards([s[0],s[1]],cam,p,point(dc,a[0])?)))
            }
            // (pad-get-button-press-interval pad button).
            "pad-get-button-press-interval" => okf(if n < 2 { 0. } else if dc.uc1 {
                self.world.uc1_button_press_interval(a[0], a[1])
            } else { self.world.button_press_interval(a[0], a[1]) }),
            "calc-start-phase" | "calc-start-phase-range" | "calc-start-phase-max-frames" | "calc-new-phase-from-speed" => {
                let op = crate::player::phase_native(sid(name)).expect("phase native");
                okf(op.evaluate(&a[..n], |id| self.world.player_clip(id), || self.world.player_ankles())?)
            }
            "choose-stumble-anim" => {
                if n < 12 {
                    self.inner.error("choose-stumble-anim: expected twelve arguments".into());
                    return ok(0);
                }
                let who = self.object(a[0]);
                let actor = who == sid("player") || self.world.npc(who).is_some();
                let Some((pos, rot)) = self.world.locator(who).filter(|_| actor) else {
                    self.inner.error("choose-stumble-anim: missing character".into());
                    return ok(0);
                };
                let desired = match a[1] {
                    0 => glam::Vec3::Z, 1 => -glam::Vec3::Z, 2 => glam::Vec3::X, 3 => -glam::Vec3::X,
                    dir => anyhow::bail!("choose-stumble-anim: invalid direction {dir}"),
                };
                let rot = glam::Quat::from_array(rot);
                let flat = |axis: glam::Vec3| (rot * axis * glam::vec3(1., 0., 1.)).normalize_or_zero();
                let (forward, right) = (flat(glam::Vec3::Z), flat(glam::Vec3::X));
                for (i, direction) in [forward, -forward, -right, right].into_iter().enumerate() {
                    if desired.dot(direction) > 0.707 {
                        if std::env::var_os("ND_TRACE_STUMBLE").is_some(){eprintln!("stumble-select who={who:08x} yaw={rot:?} direction={direction:?} candidate={:08x} distance={:.3}",a[2+i],f(8+i,0.));}
                        if a[2 + i] != 0 && self.world.stumble_clearance(pos.into(), direction, f(8 + i, 0.))? {
                            return ok(a[2 + i]);
                        }
                        break;
                    }
                }
                ok(a[6 + usize::from(self.next_random() >= 0x8000_0000)])
            }
            // sub_677508 anchors on the victim at the higher of the two roots,
            // facing horizontally from the attacker toward the victim.
            "get-grapple-ap-ref" => {
                if n < 2 {
                    self.inner.error("get-grapple-ap-ref: not enough parameters".into());
                    return ok(0);
                }
                let character = |id| {
                    (id == sid("player") || self.world.npc(id).is_some())
                        .then(|| self.world.locator(id)).flatten()
                };
                let attacker_id = self.object(a[0]);
                match (character(attacker_id), character(self.object(a[1]))) {
                    (Some((attacker, _)), Some((mut victim, _))) => {
                        let dx = victim[0] - attacker[0];
                        let dz = victim[2] - attacker[2];
                        let yaw = if dx * dx + dz * dz > 1e-30 { dx.atan2(dz) } else { std::f32::consts::PI };
                        victim[1] = victim[1].max(attacker[1]);
                        let rot = glam::Quat::from_rotation_y(yaw);
                        let address = crate::ss::rail_natives::alloc_frame(dc, victim, rot.to_array())?;
                        if let Some(parent) = self.world.binding_parent(attacker_id)
                            && let Some(basis) = super::FrameBinding::parent_pose(self.world, parent)
                        {
                            let world = glam::Mat4::from_rotation_translation(rot, victim.into());
                            self.inner.bound_frames.insert(address, super::FrameBinding {
                                source_spawner: None,
                                parent, generation: self.world.binding_generation(parent), local: basis.inverse() * world,
                            });
                        }
                        ok(address)
                    }
                    _ => {
                        self.inner.error("get-grapple-ap-ref: could not find attacker and victim".into());
                        ok(0)
                    }
                }
            }
            // (set-move-mode mode): a `*player-move-modes*` entry
            // (`sub_644BC0`), recorded.
            "set-move-mode" => {
                self.inner.move_mode = if n > 0 { Some(a[0]) } else { None };
                ok(0)
            }
            "set-walk-mode" if !dc.uc1 => {
                self.inner.error("set-walk-mode: This is no longer supported, talk to a programmer!".into());
                ok(0)
            }
            "player-enable-move-tracker" => {
                if n >= 2 && let Some((at, _)) = self.world.locator(sid("player")) {
                    self.inner.move_tracker = Some(MoveTracker::new(at, f32::from_bits(a[0]), f32::from_bits(a[1]), self.world.now()));
                }
                ok(0)
            }
            // Still without a consumer: animation update rate,
            // binoculars and health regeneration.
            "player-lerp-anim-update-rate" | "show-binoculars" => ok(0),
            _ => Ok(None),
        }
    }
}

/// What a script asks of the player controller.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlayerRequest {
    Kill { fall: bool },
    SetHealth(f32),
    TurnTo([f32; 3]),
    ClimbUp,
    EdgeFall,
    JumpAt([f32; 3]),
    Unparent,
    HideThisFrame,
    Ragdoll,
    Fire,
    MeleeDamage(u32),
}


#[cfg(test)]
mod move_tracker_tests {
    use super::{MoveTracker,stick_towards};

    #[test]
    fn facing_gate_matches_the_isolated_retail_geometry() {
        // tools/replay_nd_player_facing.py: supplied player and valid query.
        use super::facing_position;
        let p = [1., 2., 3.];
        let q = glam::Quat::IDENTITY.to_array();
        for (v, angle) in [
            ([0.,0.,1.], 0.), ([1.,0.,0.], 90.), ([0.,0.,-1.], 180.),
            ([0.,5.,1.], 0.), ([1.,5.,0.], 90.), ([0.,2.,0.], 0.),
            ([0.;3], 0.), ([1.,0.,1.], 45.),
        ] {
            let target = std::array::from_fn(|i| p[i] + v[i]);
            for limit in [0., 1., 30., 45., 46., 89., 90., 91., 120., 180., 181.] {
                assert_eq!(facing_position(p, q, target, limit), angle < limit, "{v:?} {limit}");
            }
        }
        for (dx, expected) in [(1e-17, true), (1e-16, true), (1e-14, false), (1e-13, false)] {
            assert_eq!(facing_position([0.;3], q, [dx,0.,0.], 30.), expected);
        }
        let yaw = glam::Quat::from_rotation_y(90f32.to_radians()).to_array();
        let pitch = glam::Quat::from_rotation_x(-60f32.to_radians()).to_array();
        assert_eq!([89., 91.].map(|l| facing_position(p, yaw, [1.,4.,3.], l)), [false,true]);
        assert_eq!([30., 61.].map(|l| facing_position(p, pitch, [1.,2.,4.], l)), [false,true]);
    }

    #[test]
    fn snow_cliff_wake_input_agrees_with_the_displayed_camera_and_pad_up() {
        // Real burning-tree camera, prone Drake root and leap-dest-pos-1.
        let cam=[0.14598,-0.15932,-0.97637]; let p=[13.0165,3.8497,-4.9316]; let to=[12.11,3.59,-6.06];
        assert!(stick_towards([-1.,1.],cam,p,to)); assert!(!stick_towards([-1.,-1.],cam,p,to));
        assert!(!stick_towards([-0.1,0.1],cam,p,to)); assert!(!stick_towards([0.,0.],cam,p,to));
    }
    #[test]
    fn native_distance_is_strict_and_both_edges_have_a_defined_order() {
        let t = MoveTracker::new([4., 5., 6.], 5., 2., 10.);
        assert_eq!(t.sample([7., 9., 6.], 11.9), [None, None]);
        assert_eq!(t.sample([4., 5., 11.1], 11.9), [None, Some(0x02246218)]);
        assert_eq!(t.sample([4., 5., 6.], 12.), [Some(0x9ebe1a10), None]);
        assert_eq!(t.sample([4., 5., 11.1], 12.), [Some(0x9ebe1a10), Some(0x02246218)]);
    }
}
