// SPDX-License-Identifier: MPL-2.0
//! BCAS20024 A-1 resting-only GameObject birth. The original Active
//! entrance does not physicalize the item or modify player inventory.
use super::{LevelSpawnPlayer, SpawnerRecord, sid};
use anyhow::{Result, ensure};

const WEAPON_PICKUP: u32 = 0x262e_333b;
const PACKAGE: &str = "jungle-a-1-ingame";
pub(super) const SOURCES: [(&str,u32,&str,u32);3] = [
    ("pickup-pistol-semi-a-10",0x6632_ccf3,"9mm-shooter",0xfa98_d21c),
    ("ammo-pickup-grenade-single-2",0xaffe_5d80,"baseball-grenade",0x7f3f_d992),
    ("ammo-pickup-grenade-single-3",0xaffe_5d80,"baseball-grenade",0x7f3f_d992),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RestingPickup {
    pub(super) weapon: u32,
    /// Native +0x118, not host random/default ammo. The later grant uses
    /// the loaded definition/settings with this independent sentinel.
    pub(super) source_count: i64,
    pub(super) transient_body: bool,
}
impl RestingPickup {
    /// The exact 6124C0 Init choice, not a cross-title placed-item grant.
    /// Search the authored definition list in its real ordering, accepting
    /// its first exact definition ID or case-insensitive art string (6125C4).
    /// Unknown raw properties or collision ownership must not land here.
    pub(super) fn from_unmodified_source<'a>(
        alias_weapon: u32, art: &'a str, source_properties_are_empty: bool,
        source_flags: u32, mods_or_parent: bool,
        definitions: impl IntoIterator<Item=(u32,&'a str)>,
    ) -> Option<Self> {
        if !source_properties_are_empty || source_flags!=0 || mods_or_parent || art.is_empty() {
            return None;
        }
        let (weapon,_) = definitions.into_iter().find(|(id, group)| *id == alias_weapon
            || group.eq_ignore_ascii_case(art))?;
        (weapon!=0).then_some(Self { weapon, source_count:-1, transient_body:false })
    }
}

#[allow(dead_code)] // The selection consumer is staged independently.
#[derive(Clone, Copy)]
pub(super) struct Registered {
    pub(super) entity: u32,
    pub(super) generation: u64,
    pub(super) origin: [f32;3],
    pub(super) init: RestingPickup,
    pub(super) stock: crate::uc1_weapons::NativePickupProfile,
}

pub(super) fn scope(origin: &str, s: &SpawnerRecord) -> bool {
    origin==PACKAGE && s.process_type==WEAPON_PICKUP && s.flags==0
        && s.parent.is_none() && s.properties.is_empty() && SOURCES.iter()
            .any(|(name,_,art,_)| s.name==*name && s.art_group.as_deref()==Some(*art))
}

pub(super) fn authored(
    package: &crate::mesh::Loaded, group: usize, origin: &str, s: &SpawnerRecord,
    weapons: &crate::uc1_weapons::Catalog,
) -> Result<Option<RestingPickup>> {
    if !scope(origin,s) { return Ok(None); }
    let &(_,alias,art,expected)=SOURCES.iter().find(|(name,_,_,_)|s.name==*name).unwrap();
    let count = package.u32(group+0x10)? as usize;
    ensure!(count<=65536,"A-1 pickup source group limit");
    let raw_name=|slot:usize| package.ptr(slot).ok().and_then(|at|package.data.get(at..));
    let exact=|bytes: &[u8], name: &str|bytes.starts_with(name.as_bytes()) && bytes.get(name.len())==Some(&0);
    let mut source=None;
    for i in 0..count {
        let at=group+0x18+0x70*i;
        if !raw_name(at+0x54).is_some_and(|b|exact(b,&s.name)) {continue;}
        if source.replace(at).is_some() {return Ok(None);}
    }
    let Some(at)=source else{return Ok(None);};
    if package.u32(at+0x58)?!=alias || package.u32(package.ptr(at+0x50)?)?!=0
        || [0x60,0x64,0x68,0x6c].into_iter().any(|off|package.u32(at+off).ok()!=Some(0))
        || [0x60,0x64,0x68,0x6c].into_iter().any(|off|package.ptr(at+off).is_ok())
    {return Ok(None);}
    let defs=package.ptr(group+0x14)?;
    let count=package.u32(defs+4)? as usize;
    ensure!(count<=4096,"A-1 pickup source alias table limit");
    for i in 0..count {
        let at=defs+8+16*i;
        if package.u32(at)?!=alias {continue;}
        if package.u32(at+4)?!=WEAPON_PICKUP
            || !raw_name(at+8).is_some_and(|b|exact(b,art)) {return Ok(None);}
        return Ok(RestingPickup::from_unmodified_source(alias,art,true,0,false,
            weapons.pickup_definitions()).filter(|init|init.weapon==expected));
    }
    Ok(None)
}


/// Same-player slot-4 stock mirror derived from the exact fresh Continue
/// branch, not an independent ProcessWeapon object or a pickup award.
/// Keep the initial 0 ready/0 reserve row separate from a missing slot.
#[allow(dead_code)] // gets queried by the native pickup receiver once it is admitted.
#[derive(Clone, Copy)]
pub(super) struct SlotFourStock {
    pub(super) owner: LevelSpawnPlayer,
    pub(super) weapon: u32,
    pub(super) rounds: crate::uc1_weapons::Rounds,
}

impl SlotFourStock {
    /// 617588: when this exact native weapon is already possessed,
    /// compare the observed loaded + reserve against ammo-pool word0.
    /// Distinct from checkpoint restore +4 and merge magazine room.
    /// Callers must hold the actual Stage's current weak owners.
    #[allow(dead_code)]
    pub(super) fn same_weapon_search_available(self,current:LevelSpawnPlayer,
        pickup:Registered)->Option<bool> {
        if self.owner!=current || self.weapon!=pickup.init.weapon
            || pickup.stock.slot!=4 || pickup.stock.action_family!=4
            || pickup.init.transient_body || pickup.init.source_count!=-1
        {return None;}
        Some(self.rounds.loaded.checked_add(self.rounds.reserve)?<pickup.stock.pool.total_cap)
    }

    pub(super) fn at_exact_fresh_birth(owner:LevelSpawnPlayer,
        catalog:&crate::uc1_weapons::Catalog, live_saved_count:Option<i32>,
    )->Option<Self> {
        let (weapon,saved)=catalog.slot_four_template()?;
        let src=catalog.native_pickup_profile(weapon)?;
        if owner.spawner!=sid("continue-player-ja1-post-traversal-1") || weapon!=sid("hand-grenade-b")
            || (src.slot,src.action_family)!=(4,4) || saved!=0 || live_saved_count!=Some(saved)
        {
            return None;
        }
        let total=u32::try_from(saved).ok()?.min(src.pool.restore_cap);
        let loaded=total.min(src.magazine);
        Some(Self{owner,weapon,rounds:crate::uc1_weapons::Rounds{loaded,reserve:total-loaded}})
    }
}

/// Both original A1 background package wrappers must be present.
/// A source error or duplicate is incomplete, never a clear native
/// physics result; the latter additionally needs every body producer.
#[derive(Default)]
pub(super) struct Backgrounds {
    parts:[Option<crate::uc1_camera::background::Background>;2],
    failed:bool,
}

impl Backgrounds {
    const NAMES:[&'static str;2]=["jungle-a-1","jungle-a-1-ingame"];

    pub(super) fn covers(source:&str)->bool {
        Self::NAMES.contains(&source)
    }

    pub(super) fn clear(&mut self) {
        *self=Self::default();
    }

    pub(super) fn load(&mut self,source:&str,package:&crate::mesh::Loaded,
        origin:glam::Vec3)->Result<()> {
        let index=Self::NAMES.iter().position(|name|*name==source)
            .ok_or_else(||anyhow::anyhow!("unrecognized A1 pickup background source"))?;
        if self.parts[index].is_some() {
            self.failed=true;
            anyhow::bail!("duplicate A1 pickup wrapper");
        }
        match crate::uc1_camera::background::Background::read(package,origin) {
            Ok(result)=> {self.parts[index]=Some(result);Ok(())}
            Err(error)=>{self.failed=true;Err(error)}
        }
    }

    /// Positive interior shelf from the actual mounted A1 pair only.
    /// Like packet_clear, this is not a complete world sweep result.
    #[allow(dead_code)]
    pub(super) fn flat_shelf_source(&self,query:crate::uc1_player_graph::GroundCollisionSupportQuery)
        ->Result<Option<crate::uc1_camera::background::FlatSupportReceipt>>
    {
        if self.failed {return Ok(None);}
        let [Some(a),Some(b)]=&self.parts else{return Ok(None);};
        let Some(Some(sample))=a.flat_type_e_support(query)? else{return Ok(None);};
        if !matches!(b.flat_type_e_support(query)?,Some(None)){return Ok(None);}
        Ok(Some(sample))
    }

    /// Known-world background clearance only; no foreground, native
    /// dynamic shapes or original 301120 reduction are implied here.
    #[allow(dead_code)] // live selector requires a separate dynamic certificate
    pub(super) fn packet_clear(&self,origin:glam::Vec3,delta:glam::Vec3)->Result<Option<bool>> {
        if self.failed {return Ok(None);}
        let [Some(a),Some(b)]=&self.parts else{return Ok(None);};
        Ok(Some(a.jungle_pickup_visibility_cut(Self::NAMES[0],origin,delta,0.1,[0x312,0],[0,0],0.)?
            && b.jungle_pickup_visibility_cut(Self::NAMES[1],origin,delta,0.1,[0x312,0],[0,0],0.)?))
    }
}
