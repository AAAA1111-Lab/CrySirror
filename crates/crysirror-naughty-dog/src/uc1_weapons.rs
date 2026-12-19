// SPDX-License-Identifier: MPL-2.0
//! Read the UC1 original, independent weapon and per-player settings tables.
//! Values here are game data. In particular the floating NPC-hit scale must
//! not be consumed by the sequel's integer damage-class fallback.
use crate::dc::{Dc, Module, sid};
use anyhow::{Context, Result, ensure};
use std::collections::{HashMap, HashSet};

const WEAPON: u32 = 0xef32_c93f;
const SHOT: u32 = 0xbb9c_7e35;
const PLAYER_SETTINGS: u32 = 0x6efe_0b89;
const AMMO_POOL: u32 = 0x2cd3_4b93;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Weapon {
    pub(crate) name: String,
    pub(crate) shot_kind: u32,
    /// ProcessWeapon 617a04 compares primary WeaponDef+24 to 1 to
    /// authorize the separate held-button fire lane.
    pub(crate) primary_automatic: bool,
    /// GetWeaponSettings returns WeaponDef; WeaponController 31de88
    /// reads its +0x14 field. 319964..319974 copies it to the camera selector.
    pub(crate) action_family: u32,
    /// ProcessWeapon::Init copies this art group into the spawn record.
    pub(crate) visual: Option<String>,
    /// Original ProcessWeapon animator inputs, not player arm animations.
    pub(crate) fire_clip: Option<String>,
    pub(crate) empty_clip: Option<String>,
}

impl Weapon {
    /// 31df48 table, before 574b0 looks up the matching computable on
    /// the real character rig. A lookup ID does not prove that the
    /// animation resource or a current weapon is resident.
    pub(crate) fn aim_computable(&self) -> Option<u32> {
        [0xf4f6_f5ef, 0xf100_72fa, 0xca4f_f3d2, 0xf4f6_f5ef, 0xf482_63bc]
            .get(self.action_family as usize).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlayerSettings {
    pub(crate) magazine: u32,
    pub(crate) ammo_pool: u32,
    pub(crate) base_npc_hit: f32,
    pub(crate) distance_base: f32,
    pub(crate) minimum_distance_scale: f32,
    pub(crate) distance_end: f32,
    /// The original weapon profile selected by 6173bc..61745c;
    /// CameraControlZoom 517404..51741c reads +0x78 for its native lens.
    pub(crate) aim_hfov: f32,
    pub(crate) distance_start_factor: f32,
    /// GetWeaponHolsterOffset's authored locator, before composition with
    /// the owning animator's selected live socket.
    pub(crate) holster_translation: [f32; 3],
    pub(crate) holster_rotation: [f32; 4],
}

impl PlayerSettings {
    /// BCUS98103 0x2b72f4..0x2b7378 distance branch for a valid
    /// nondegenerate profile. This is only the scalar interpolation,
    /// not collision, an impact result, the debug branch or DDA.
    pub(crate) fn distance_scale(self, distance: f32) -> Option<f32> {
        let start = self.distance_base * self.distance_start_factor;
        let span = self.distance_end - start;
        if !distance.is_finite() || distance < 0. || !span.is_finite() || span <= 0. {
            return None;
        }
        let t = ((distance - start) / span).clamp(0., 1.);
        Some(t.mul_add(self.minimum_distance_scale, 1. - t))
    }
}

/// Resolved player primary profile and WeaponDef channels read by
/// 31b35c/616e70 (cooldown) and 31b4e4/6169e8 (loaded-magazine debit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PrimaryFireSettings {
    pub(crate) cooldown: f32,
    pub(crate) instant_count: u32,
    pub(crate) skip_loaded_debit: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AmmoPool {
    /// UC1 617664 and 6193d8 use this cap for loaded + reserve.
    pub(crate) total_cap: u32,
    /// At initial controller construction, 32a5d8/32a720 use this
    /// separate upper bound on the saved row before restoring ammo.
    pub(crate) restore_cap: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rounds {
    pub(crate) loaded: u32,
    pub(crate) reserve: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sidearm {
    pub(crate) player_birth: u64,
    pub(crate) weapon: u32,
    pub(crate) rounds: Rounds,
}

/// Original gameplay emitter location, independent of weapon art labels,
/// orientation of the target ray, and the separate magazine attachment.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Muzzle {
    pub(crate) joint: Option<String>,
    pub(crate) local_offset: [f32; 3],
}

impl Muzzle {
    /// BCUS98103 61aa80/61aa90 resolves WeaponDef +0x68 on the ProcessWeapon's
    /// own rig. Empty/missing returns negative and 61ae48 uses joint zero.
    /// A caller must supply that rig's current world-space joint transforms,
    /// not the player's wrist, a rest pose or a previous incarnation.
    #[allow(dead_code)]
    pub(crate) fn point_on(&self, joints: &[String], posed: &[glam::Mat4])
        -> Option<glam::Vec3>
    {
        if joints.is_empty() || joints.len() != posed.len() { return None; }
        let index = self.joint.as_ref()
            .and_then(|name| joints.iter().position(|joint| joint == name)).unwrap_or(0);
        let frame = posed[index];
        if !frame.is_finite() || !self.local_offset.into_iter().all(f32::is_finite) {
            return None;
        }
        // 61970c..6197dc recovers a unit basis from the mounted joint.
        // Therefore body/model scale does not stretch the gameplay offset.
        // Refuse an unresolved, projective, mirrored or sheared source.
        if [frame.x_axis.w, frame.y_axis.w, frame.z_axis.w, frame.w_axis.w] != [0., 0., 0., 1.] {
            return None;
        }
        let x = frame.x_axis.truncate().try_normalize()?;
        let y = frame.y_axis.truncate().try_normalize()?;
        let z = frame.z_axis.truncate().try_normalize()?;
        if !x.cross(y).abs_diff_eq(z, 1e-4) { return None; }
        let [a, b, c] = self.local_offset;
        let point = frame.w_axis.truncate() + (a*x + b*y + c*z);
        point.is_finite().then_some(point)
    }
}

/// Native WeaponDef +0x10 (slot class) and PlayerWeaponSettings
/// +0x68/+0x6c (fresh ProcessWeapon ammo roll), kept distinct from
/// +0x14 action/animation family, saved ammo restore, and UI counters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NativePickupProfile {
    pub(crate) slot: u32,
    pub(crate) action_family: u32,
    pub(crate) magazine: u32,
    pub(crate) fresh_reserve_bounds: [i32;2],
    pub(crate) pool: AmmoPool,
}

pub(crate) struct Catalog {
    ordered_pickup_defs: Vec<(u32, String)>,
    pickup_kinds: HashMap<u32,u32>,
    pickup_ranges: HashMap<u32,[i32;2]>,
    slot_four_template: Option<(u32,i32)>,
    stock_pickup_multiplier: Option<f32>,
    pub(crate) muzzles: HashMap<u32, Muzzle>,
    pub(crate) primary_fire: HashMap<u32, PrimaryFireSettings>,
    pub(crate) weapons: HashMap<u32, Weapon>,
    pub(crate) settings: HashMap<u32, PlayerSettings>,
    pub(crate) ammo_pools: HashMap<u32, AmmoPool>,
}

impl Catalog {
    pub(crate) fn pickup_definitions(&self) -> impl Iterator<Item=(u32,&str)> {
        self.ordered_pickup_defs.iter().map(|(id, art)|(*id,art.as_str()))
    }

    pub(crate) fn native_pickup_profile(&self, weapon:u32)->Option<NativePickupProfile> {
        let slot=match self.pickup_kinds.get(&weapon)? {0=>2,1=>3,2=>4,_=>return None};
        let action_family=self.weapons.get(&weapon)?.action_family;
        let (magazine,pool)=self.ammo_for(weapon)?;
        let [lo,hi]=*self.pickup_ranges.get(&weapon)?;
        if lo<0 || hi<lo {return None;}
        Some(NativePickupProfile{slot,action_family,magazine,fresh_reserve_bounds:[lo,hi],pool})
    }

    /// Original checked float symbol DCC3F02F used by fresh UC1
    /// ProcessWeapon when +0x29C is zero (6171A4 → 6172B0). The
    /// instance's actual flag and native RNG must still be known.
    pub(crate) fn stock_pickup_multiplier(&self)->Option<f32> {self.stock_pickup_multiplier}

    /// Authored third row of the original saved 36-byte start set.
    /// 32A1E8/+1F8 restore this separately from equipped slot 2.
    pub(crate) fn slot_four_template(&self)->Option<(u32,i32)> {self.slot_four_template}

    pub(crate) fn read(raw_weapons: &[u8], raw_settings: &[u8], raw_player: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let weapons = dc.load(sid("weapons"), raw_weapons)?.clone();
        let settings = dc.load(sid("player-weapon-settings"), raw_settings)?.clone();
        let player = dc.load(sid("player-settings"), raw_player)?.clone();
        let span = |module: &Module, p: u32, n: u32| -> Result<()> {
            ensure!(p.checked_sub(module.base).and_then(|x| x.checked_add(n))
                .is_some_and(|end| end <= module.len), "UC1 weapon record outside its source module");
            Ok(())
        };
        let tag = |module, p: u32, n: u32, id| -> Result<()> {
            let at = p.checked_sub(4).context("UC1 weapon record missing class word")?;
            span(module, at, n + 4)?;
            ensure!(dc.mem.u32(at)? == id, "unexpected UC1 weapon record class");
            Ok(())
        };
        let string = |module, p: u32| -> Result<String> {
            span(module, p, 1)?;
            let name = dc.mem.cstr(p)?;
            span(module, p, u32::try_from(name.len())? + 1)?;
            Ok(name)
        };
        let clip = |module, p: u32| -> Result<Option<String>> {
            if p == 0 { return Ok(None); }
            let name = string(module, p)?;
            ensure!(name.len() <= 128 && name.bytes().all(|c| c.is_ascii_alphanumeric()
                || matches!(c, b'-' | b'_')), "invalid UC1 weapon animation name");
            Ok((!name.is_empty()).then_some(name))
        };
        let atom = |module, at: u32| -> Result<(String, u32)> {
            span(module, at, 8)?;
            let name = string(module, dc.mem.u32(at)?)?;
            let id = dc.mem.u32(at + 4)?;
            ensure!(!name.is_empty() && id == sid(&name), "UC1 weapon name/id mismatch");
            Ok((name, id))
        };
        let entry = |module: &Module, symbol: &str| -> Result<u32> {
            module.entries.iter().find(|(id, _)| *id == sid(symbol))
                .map(|(_, address)| *address).with_context(|| format!("missing UC1 {symbol}"))
        };
        let mut p = entry(&weapons, "*weapon-defs*")?;
        let mut seen = HashSet::new();
        let mut definitions = HashMap::new();
        let mut ordered_pickup_defs = Vec::new();
        let mut pickup_kinds = HashMap::new();
        let mut muzzles = HashMap::new();
        let mut debit_flags = HashMap::new();
        while p != 0 {
            ensure!(seen.len() < 128 && seen.insert(p), "cyclic/oversize UC1 weapon chain");
            tag(&weapons, p, 0xc4, WEAPON)?;
            let (name, id) = atom(&weapons, p)?;
            let shot = dc.mem.u32(p + 0xa8)?;
            tag(&weapons, shot, 4, SHOT)?;
            // BCUS98103 0x61a978..0x61a980 copies weapon-def +0x30
            // directly into the spawn record consumed by its game object.
            let art = string(&weapons, dc.mem.u32(p + 0x30)?)?;
            ensure!(!art.is_empty() && art.len() <= 128 && art.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
                "invalid UC1 weapon art group");
            ordered_pickup_defs.push((id,art.clone()));
            pickup_kinds.insert(id,dc.mem.u32(p + 0x10)?);
            let visual = (art != "NO_ART_GROUP").then_some(art);
            // 61e03c..61e0a8 chooses the empty-clip only with an
            // authored nonempty name and matching ammo gate. The ordinary
            // path reads +0x24. Neither value implies a gameplay shot.
            let fire_clip = clip(&weapons, dc.mem.u32(p + 0x24)?)?;
            let empty_clip = clip(&weapons, dc.mem.u32(p + 0x2c)?)?;
            // 61aa38–61aa50 copies +0x8c/0x90/0x94 to the process's
            // local emission vector; +0x44 is a different attachment.
            let muzzle = Muzzle {
                joint: clip(&weapons, dc.mem.u32(p + 0x68)?)?,
                local_offset: [dc.mem.f32(p + 0x8c)?, dc.mem.f32(p + 0x90)?, dc.mem.f32(p + 0x94)?],
            };
            ensure!(muzzle.local_offset.into_iter().all(f32::is_finite)
                && muzzles.insert(id, muzzle).is_none(), "invalid/duplicate UC1 muzzle definition");
            debit_flags.insert(id, dc.mem.u32(p + 0xb4)? != 0);
            ensure!(definitions.insert(id, Weapon { name, shot_kind: dc.mem.u32(shot)?,
                action_family: dc.mem.u32(p + 0x14)?, primary_automatic: dc.mem.u32(p + 0x18)? == 1,
                visual, fire_clip, empty_clip }).is_none(),
                "duplicate UC1 weapon");
            p = dc.mem.u32(p + 0xc0)?;
        }
        let root = entry(&settings, "*player-weapon-settings*")?;
        tag(&settings, root, 8, sid("Map"))?;
        let (len, rows) = (dc.mem.u32(root)?, dc.mem.u32(root + 4)?);
        ensure!(len <= 128, "oversize UC1 player settings map");
        span(&settings, rows, len * 12)?;
        let mut profiles = HashMap::new();
        let mut pickup_ranges = HashMap::new();
        let mut primary_fire = HashMap::new();
        for i in 0..len {
            let row = rows + i * 12;
            let (_, id) = atom(&settings, row)?;
            let p = dc.mem.u32(row + 8)?;
            tag(&settings, p, 0x160, PLAYER_SETTINGS)?;
            // BCUS98103 0x312838..0x312914, only the three position
            // lanes and the complete authored XYZW rotation.
            let slot = p + 0x140;
            let profile = PlayerSettings {
                magazine: dc.mem.u32(p + 0x0c)?,
                ammo_pool: dc.mem.u32(p + 0x10)?,
                base_npc_hit: dc.mem.f32(p + 0x60)?,
                distance_base: dc.mem.f32(p + 0x64)?,
                minimum_distance_scale: dc.mem.f32(p + 0x7c)?,
                distance_end: dc.mem.f32(p + 0x80)?,
                aim_hfov: dc.mem.f32(p + 0x78)?,
                distance_start_factor: dc.mem.f32(p + 0x110)?,
                holster_translation: [dc.mem.f32(slot)?, dc.mem.f32(slot + 4)?, dc.mem.f32(slot + 8)?],
                holster_rotation: [dc.mem.f32(slot + 16)?, dc.mem.f32(slot + 20)?,
                    dc.mem.f32(slot + 24)?, dc.mem.f32(slot + 28)?],
            };
            ensure!(profile.holster_translation.into_iter().all(f32::is_finite)
                && glam::Quat::from_array(profile.holster_rotation).is_normalized(),
                "invalid UC1 weapon holster locator");
            ensure!([profile.base_npc_hit, profile.distance_base, profile.minimum_distance_scale,
                profile.distance_end, profile.distance_start_factor].into_iter().all(|v| v.is_finite() && v >= 0.),
                "invalid UC1 player weapon scalar");
            ensure!(profile.aim_hfov.is_finite() && (0. ..180.).contains(&profile.aim_hfov)
                && profile.aim_hfov > 0., "invalid UC1 weapon camera FOV");
            ensure!(profiles.insert(id, profile).is_none(), "duplicate UC1 player weapon settings");
            pickup_ranges.insert(id,[dc.mem.u32(p + 0x68)? as i32,dc.mem.u32(p + 0x6c)? as i32]);
            let cooldown = dc.mem.f32(p)?;
            if let Some(&skip_loaded_debit) = debit_flags.get(&id) && cooldown.is_finite() && cooldown >= 0. {
                primary_fire.insert(id, PrimaryFireSettings {
                    cooldown, instant_count: dc.mem.u32(p + 0x28)?, skip_loaded_debit,
                });
            }
        }
        // GetAmmoPool (614528..614574) looks up +0x10 through
        // *player-ammo-pools*, which is separate from per-weapon settings.
        // No substituted pistol/default cap for an absent lookup.
        let pool_map = entry(&player, "*player-ammo-pools*")?;
        tag(&player, pool_map, 8, sid("Map"))?;
        let (count, table) = (dc.mem.u32(pool_map)?, dc.mem.u32(pool_map + 4)?);
        ensure!(count <= 128, "oversize UC1 ammo pool table");
        span(&player, table, count * 12)?;
        let mut ammo_pools = HashMap::new();
        for i in 0..count {
            let row = table + i * 12;
            let (_, id) = atom(&player, row)?;
            let pool = dc.mem.u32(row + 8)?;
            tag(&player, pool, 8, AMMO_POOL)?;
            ensure!(ammo_pools.insert(id, AmmoPool { total_cap: dc.mem.u32(pool)?, restore_cap: dc.mem.u32(pool + 4)? }).is_none(),
                "duplicate UC1 ammo pool");
        }
        // Unrecognized optional start metadata disables only the
        // scoped slot-four birth, not an unrelated weapon catalog.
        let slot_four_template = player.entries.iter()
            .find(|(id,_)|*id==sid("*player-starting-weapons*"))
            .and_then(|&(_,set)|{
                tag(&player,set,36,0xb220_a6c4).ok()?;
                let (_,weapon)=atom(&player,set+0x18).ok()?;
                Some((weapon,dc.mem.u32(set+0x20).ok()? as i32))
            });
        let stock_pickup_multiplier = {
            let mut matches=settings.entries.iter().filter(|&&(id,_)|id==sid("*player-weapon-pickup-settings*"));
            matches.next().filter(|_|matches.next().is_none()).and_then(|&(_,value)| {
                tag(&settings,value,4,0x8663_8eb8).ok()?;
                let scale=dc.mem.f32(value).ok()?;
                (scale.is_finite() && scale>=0.).then_some(scale)
            })
        };
        Ok(Self { ordered_pickup_defs, pickup_kinds, pickup_ranges, slot_four_template, stock_pickup_multiplier, weapons: definitions, settings: profiles, ammo_pools, muzzles, primary_fire })
    }

    /// Original starting WeaponController's first fire mode. This is
    /// the live instance's initial split, not the new save-row value
    /// and not a call to reload, pickup, or consume ammunition.
    pub(crate) fn restore_sidearm(&self, player_birth: u64, weapon: u32, saved: i32) -> Option<Sidearm> {
        let (magazine, pool) = self.ammo_for(weapon)?;
        let total = u32::try_from(saved).ok()?.min(pool.restore_cap);
        // 6147a8..6147e4 stores min(magazine, total), then the remainder.
        let loaded = total.min(magazine);
        Some(Sidearm { player_birth, weapon, rounds: Rounds { loaded, reserve: total - loaded } })
    }

    pub(crate) fn ammo_for(&self, weapon: u32) -> Option<(u32, AmmoPool)> {
        let settings = self.settings.get(&weapon)?;
        Some((settings.magazine, *self.ammo_pools.get(&settings.ammo_pool)?))
    }
}

#[cfg(test)]
#[test]
#[ignore = "uses the original UC1 weapon and player tables"]
fn uc1_retail_weapon_data_does_not_require_the_sequel_damage_table() -> Result<()> {
    let root = std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?;
    let dc1 = std::path::Path::new(&root).join("dc1");
    assert!(!dc1.join("damage-settings.bin").exists());
    let data = Catalog::read(&std::fs::read(dc1.join("weapons.bin"))?,
        &std::fs::read(dc1.join("player-weapon-settings.bin"))?,
        &std::fs::read(dc1.join("player-settings.bin"))?)?;
    assert_eq!(data.stock_pickup_multiplier(),Some(2.),"original named Float, not the fixed 1.0 lane");
    assert_eq!((data.weapons.len(), data.settings.len(), data.ammo_pools.len()), (23, 23, 17));
    let starter = sid("pistol-semi-a");
    assert_eq!(data.settings[&starter].aim_hfov, 45.);
    assert_eq!(data.settings[&sid("sniper-rifle-a")].aim_hfov, 15.);
    assert_eq!(data.weapons[&starter], Weapon {
        name: "pistol-semi-a".into(), shot_kind: 0, action_family: 0, primary_automatic: false, visual: Some("9mm-shooter".into()),
        fire_clip: Some("p-fire".into()), empty_clip: Some("p-noammo".into()),
    });
    assert_eq!(data.muzzles.len(), data.weapons.len());
    assert_eq!(data.muzzles[&starter], Muzzle {
        joint: None, local_offset: [0., f32::from_bits(0x3d99_999a), f32::from_bits(0x3e2f_1aa0)],
    });
    assert_eq!(data.muzzles[&sid("pistol-semi-b")].local_offset, [0., 0.083, 0.201]);
    for (name, family, computable) in [("pistol-semi-a", 0, 0xf4f6_f5ef),
        ("assault-rifle-a", 1, 0xf100_72fa), ("shotgun-b", 2, 0xca4f_f3d2),
        ("pistol-full-b", 3, 0xf4f6_f5ef), ("hand-grenade-b", 4, 0xf482_63bc)] {
        let source = &data.weapons[&sid(name)];
        assert_eq!((source.action_family, source.aim_computable()), (family, Some(computable)));
    }
    let mut unrecognized = data.weapons[&starter].clone();
    unrecognized.action_family = 5;
    assert_eq!(unrecognized.aim_computable(), None, "the native fallback looks up zero, not a known family");
    assert!(!data.weapons[&sid("pistol-semi-b")].primary_automatic);
    assert!(data.weapons[&sid("pistol-full-b")].primary_automatic);
    assert!(data.weapons[&sid("assault-rifle-a")].primary_automatic);
    assert!(!data.weapons[&sid("shotgun-b")].primary_automatic);
    assert_eq!(data.weapons[&starter].shot_kind, data.weapons[&sid("pistol-full-b")].shot_kind,
        "trigger repeat is not the visual/shot class");
    assert_eq!(data.weapons[&sid("turret-a")].visual, None);
    assert_eq!(data.ammo_for(starter), Some((8, AmmoPool { total_cap: 40, restore_cap: 24 })));
    let pistol=data.native_pickup_profile(starter).context("original pistol pickup profile")?;
    assert_eq!((pistol.slot,pistol.action_family,pistol.magazine,pistol.fresh_reserve_bounds),
        (2,0,8,[10,12]));
    let compact=data.native_pickup_profile(sid("pistol-full-b")).context("slot/family proof")?;
    assert_eq!((compact.slot,compact.action_family),(2,3));
    let grenade=data.native_pickup_profile(sid("hand-grenade-b")).context("original grenade pickup profile")?;
    assert_eq!(data.slot_four_template(),Some((sid("hand-grenade-b"),0)));
    assert_eq!((grenade.slot,grenade.action_family,grenade.magazine,grenade.fresh_reserve_bounds),
        (4,4,4,[1,1]));
    assert!(data.native_pickup_profile(sid("turret-a")).is_none());
    assert!(data.native_pickup_profile(0).is_none());
    assert_eq!(data.ammo_for(sid("smg-b")), Some((5, AmmoPool { total_cap: 105, restore_cap: 0 })));
    assert_eq!(data.ammo_for(sid("smg-c")), Some((35, AmmoPool { total_cap: 105, restore_cap: 0 })));
    assert!(data.ammo_for(sid("turret-a")).is_none(), "no guessed reserve for a fixed turret");
    for (saved, loaded, reserve) in [(0, 0, 0), (1, 1, 0), (9, 8, 1), (19, 8, 11), (40, 8, 16)] {
        assert_eq!(data.restore_sidearm(11, starter, saved),
            Some(Sidearm { player_birth: 11, weapon: starter, rounds: Rounds { loaded, reserve } }));
    }
    assert_eq!(data.restore_sidearm(11, starter, -1), None);
    assert_eq!(data.settings[&starter].holster_translation, [-0.01295, 0.10006, 0.11852]);
    assert_eq!(data.settings[&starter].holster_rotation.map(f32::to_bits),
        [0x3c71_4e22, 0x3e1c_6e90, 0xbf76_de52, 0x3e5c_d8bf]);
    assert_eq!(data.settings[&starter].base_npc_hit, 0.375);
    assert_eq!(data.primary_fire[&starter], PrimaryFireSettings {
        cooldown: f32::from_bits(0x3eb3_3333), instant_count: 1, skip_loaded_debit: false,
    });
    assert_eq!(data.settings[&starter].distance_scale(1.), Some(1.));
    let alternate = data.settings[&sid("assault-rifle-a")];
    assert_eq!((alternate.base_npc_hit, alternate.distance_end), (0.3, 24.));
    assert_eq!(alternate.distance_scale(1.), Some(1.));
    assert_eq!(alternate.distance_scale(24.), Some(0.57));
    assert_eq!(alternate.distance_scale(200.), Some(0.57));
    assert!((alternate.distance_scale(14.5).unwrap() - 0.785).abs() < 1e-7);
    assert_eq!(alternate.distance_scale(f32::NAN), None);
    Ok(())
}

#[test]
fn original_muzzle_uses_posed_weapon_joint_and_unscaled_offset() {
    use glam::{Mat4, Quat, Vec3};
    let root = Mat4::from_scale_rotation_translation(Vec3::new(2., 3., 4.),
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2), Vec3::new(2., 3., 4.));
    let slide = Mat4::from_translation(Vec3::new(8., 9., 10.));
    let joints = ["root".into(), "slide".into()];
    let pose = [root, slide];
    let mut source = Muzzle { joint: None, local_offset: [0., 0.075, 0.171] };
    assert!(source.point_on(&joints, &pose).unwrap()
        .abs_diff_eq(Vec3::new(1.925, 3., 4.171), 1e-6));
    source.joint = Some("slide".into());
    assert!(source.point_on(&joints, &pose).unwrap()
        .abs_diff_eq(Vec3::new(8., 9.075, 10.171), 1e-6));
    assert!(source.point_on(&joints, &[root]).is_none());
    assert!(source.point_on(&joints, &[root, Mat4::ZERO]).is_none());
}
