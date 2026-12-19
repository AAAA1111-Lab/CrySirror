// SPDX-License-Identifier: MPL-2.0
//! Narrow original ambient A0 HiddenTreasure admission. This is neither
//! weapon ammo nor a reason to synthesize any of the masked spawners.
use super::{SpawnerRecord, sid};
use crate::uc1_jungle_treasure::{self as original, Birth, Catalog, Collected, Weak};

pub(super) const NAME: &str = "treasure-59";
pub(super) const ART: &str = "treasure-cs";
pub(super) const KIND: u32 = 0xfc51_12eb;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ambient {
    pub(super) position: [f32; 3],
    pub(super) collected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Registered {
    pub(super) weak: Weak,
    pub(super) origin: [f32; 3],
}

pub(super) fn scope(origin:&str, source:&SpawnerRecord)->bool {
    origin=="jungle-a-0-ingame" && source.process_type==original::FACTORY
        && source.flags==0 && source.parent.is_none() && source.name==NAME
        && source.art_group.as_deref()==Some("treasure")
}

pub(super) fn read(
    loaded:&crate::mesh::Loaded, group:usize, source:&SpawnerRecord,
    table:&[u8], profile:&Collected,
)->Option<Ambient>{
    let catalog=Catalog::read(table)?;
    let count=loaded.u32(group+0x10).ok()? as usize;
    if count>65536{return None;}
    let mut found=None;
    for i in 0..count {
        let row=group+0x18+0x70*i;
        if loaded.u32(row+0x44).ok()?!=sid(NAME) {continue;}
        let p=original::placement(&loaded.data,|slot|loaded.ptr(slot).ok(),group,row,&catalog,profile)?;
        if p.world_name!=sid(NAME) || p.birth!=Birth::Ambient || p.position!=source.position
            || p.definition.native_type!=KIND || p.definition.art!=ART
            || p.definition.title!=0x6650_31f2 || p.definition.pickup_message!=0x0ce9_e88c
            || found.replace(Ambient{position:p.position,collected:p.collected_type}).is_some()
        { return None; }
    }
    found
}
