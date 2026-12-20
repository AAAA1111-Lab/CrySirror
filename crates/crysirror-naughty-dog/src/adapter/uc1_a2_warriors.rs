// SPDX-License-Identifier: MPL-2.0
//! Original initial Jungle A2 Encounter 1a actors. Resident, prepared,
//! and live are distinct; later wave actors do not use this admission.
use super::{Session, SpawnerRecord, Stage, sid};
use anyhow::{Context, Result};
use crate::{mesh::Loaded, ss::{Property,World}, uc1_npc::NativeBirth};

pub(super) const PACKAGE: &str = "jungle-a-2-ingame";
pub(super) const ACTORS: [&str;3]=["warrior-110","warrior-111","warrior-112"];

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct Source {
    pub art: &'static str,
    pub profile: &'static str,
    pub long_gun: bool,
}

impl Source {
    pub(super) fn read(pak: &Loaded, group: usize, row: &SpawnerRecord) -> Result<Option<Self>> {
        let Some(i)=ACTORS.iter().position(|&name|name==row.name) else {return Ok(None)};
        if row.process_type!=sid("warrior") || row.art_group.as_deref()!=Some("pirate-base")
            || row.parent.is_some() {return Ok(None);}
        let art=["pir-smg-1a","pir-smg-2a","pir-smg-3a"][i];
        let patrol=["patrol-warrior110","patrol-warrior111","patrol-warrior112"][i];
        let (profile,long_gun)=if i==1 {("pistol-grunt-medium",false)} else {("mg-grunt-easy",true)};
        let has=|key,text| row.properties.iter().any(|(id,v)|
            *id==key && matches!(v,Property::Str(value) if value==text));
        if !has(0xe1a8_c886,"jungle-a-2") || !has(0x27d4_4dac,"encounter-1a")
            || !has(sid("archetype"),profile) || !has(sid("mesh"),art) || !has(0x6405_a12b,patrol)
            || row.properties.iter().any(|(id,_)|*id==0xa4cf_e410)
        {return Ok(None);}
        // D5528→A30D0 reads raw +68 bits 20..22, not the separate group
        // script's 18..21 mask retained by the shared SpawnerRecord.
        // These exact three stock ordinary rows have no manual +6c data.
        let mut matching=0;
        for i in 0..pak.u32(group+0x10)? as usize {
            let at=group+0x18+i*0x70;
            let Ok(name)=pak.ptr(at+0x54) else {continue};
            let Some(bytes)=pak.data.get(name..) else {continue};
            let Some(end)=bytes.iter().take(256).position(|&b|b==0) else {continue};
            if bytes[..end]!=*row.name.as_bytes(){continue;}
            if pak.u32(at+0x58)?!=sid("warrior") || pak.u32(at+0x68)?!=0
                || pak.u32(at+0x6c)?!=0 {return Ok(None);}
            matching+=1;
        }
        Ok((matching==1).then_some(Self{art,profile,long_gun}))
    }
}

pub(super) struct Prepared {
    pub entity:u32,
    pub draw:serde_json::Value,
    pub profile:NativeBirth,
}

impl Stage {
    /// First publication from a displayed level's original automatic
    /// spawner pass, never from encounter scripts or proximity.
    fn a2_warrior_birth(&mut self, name:u32, prepared:Prepared) -> Result<()> {
        anyhow::ensure!(self.entities.get(&name).is_some_and(|ids|ids.as_slice()==[prepared.entity])
            && !self.visible.contains(&name) && !self.uc1_npc_controls.contains_key(&name)
            && self.spawners.get(&name).is_some_and(|s|s.process_type==sid("warrior")),
            "UC1 A2 prepared warrior lost its unique resident owner");
        anyhow::ensure!(self.note_game_object_birth(name),"UC1 A2 warrior native owner was not registered");
        self.uc1_jungle_profiles.insert(name,prepared.profile);
        self.uc1_birth_npc_control(name,prepared.profile);
        self.declare_npc(name);
        self.script_npcs.insert(name);
        self.npc_dispatch.register(name);
        anyhow::ensure!(self.set_visible(name,true),"UC1 A2 live warrior had no display owner");
        self.ops.push(prepared.draw);
        self.log(format!("UC1 A2 original automatic warrior {name:08x} entity {}",prepared.entity));
        Ok(())
    }
}

pub(super) fn release(session:&mut Session) -> Result<()> {
    if session.stage.uc1_a2_warrior_prepared.is_empty()
        || !session.loaded_uc1_packages.contains(PACKAGE)
        || !session.stage.level_spawned(sid("jungle-a-2"))
        || !session.plan.as_ref().is_some_and(|p|p.regions.iter().any(|(name,scheme,shown,hidden)|
            name=="level-load-3" && *scheme==1 && hidden.is_empty()
                && shown.iter().map(String::as_str).eq(["jungle-a-0","jungle-a-1","jungle-a-2","sky-jungle"])))
    {return Ok(());}
    let Some(game)=session.game.as_ref().filter(|g|g.rt.dc.uc1) else {return Ok(())};
    let Some((chapter,sub))=game.rt.inner.task.filter(|&at|
        game.rt.inner.tasks.uc1_a2_first_encounter_world(at).is_some()) else {return Ok(())};
    let authored=&game.rt.inner.tasks.nodes[chapter].subnodes[sub];
    // A2928→51DED0 links the row's original task. A30D0→51C130
    // requires original status 1; the host normalizes Running to 2.
    if !game.rt.inner.tasks.uc1_subnode_running(&game.rt.dc,authored.address)?{return Ok(());}
    for id in ACTORS.into_iter().map(sid) {
        if let Some(prepared)=session.stage.uc1_a2_warrior_prepared.remove(&id) {
            session.stage.a2_warrior_birth(id,prepared)?;
        }
    }
    Ok(())
}
