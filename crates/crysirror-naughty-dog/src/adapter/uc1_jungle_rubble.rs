// SPDX-License-Identifier: MPL-2.0
//! Original Jungle A-1 wall, limited to its intact cold owner's palette.
//! BCAS20024 SimpleBreakable 1A1FC8→119DC8 retains the leaf art after
//! factory inheritance. GetScriptDef 118BE0 defaults to the leaf art
//! in stars; the separate definition's joints are matched during 11A0B8.
//! 119A70 then registers each linked COL2 shape. No fragment spawning,
//! damage, restore from a spent wall, or feature edges are implemented.
use super::{SpawnerRecord,Stage,Uc1GatePose,sid,uc1_bound_prop_collision,uc1_frozen_prop_pose};
use super::uc1_jungle_factory::{self,Scope};
use crate::mesh::Loaded;
use anyhow::{ensure,Context,Result};

pub(super) const ART:&str=Scope::RUBBLE.leaf_art;
pub(super) const NAME:&str="breakable-rubble-wall-3x1-jungle-1";

pub(super) fn record(origin:&str,s:&SpawnerRecord)->bool {
    origin=="jungle-a-1-ingame" && s.name==NAME && s.process_type==Scope::RUBBLE.alias
        && s.art_group.as_deref()==Some(ART) && s.flags==0 && s.parent.is_none()
        && s.properties.is_empty()
}

pub(super) fn authored_source(p:&Loaded,group:usize)->Result<bool>{
    if !uc1_jungle_factory::recorded(p,group,Scope::RUBBLE)? {return Ok(false);}
    let count=p.u32(group+0x10)? as usize;
    ensure!(count<=65536,"A-1 rubble source group limit");
    let mut matching=0;
    for i in 0..count {
        let at=group+0x18+0x70*i;
        let Ok(name)=p.ptr(at+0x54) else{continue;};
        if !p.data.get(name..).is_some_and(|s|s.starts_with(NAME.as_bytes())
            && s.get(NAME.len())==Some(&0)){continue;}
        matching+=1;
        if p.u32(at+0x58)?!=Scope::RUBBLE.alias || p.u32(at+0x68)?!=2
            || [p.u32(at+0x20)?,p.u32(at+0x24)?,p.u32(at+0x28)?]!=[1f32.to_bits();3]
            || p.u32(p.ptr(at+0x50)?)?!=0{return Ok(false);}
        let directives=p.ptr(at+0x6c)?;
        if [p.u32(directives)?,p.u32(directives+4)?,p.u32(directives+8)?,
            p.u32(directives+12)?,p.u32(directives+16)?,p.u32(directives+20)?]
            !=[sid("action-pack"),1,sid("CoverActionPack"),sid("action-pack-count"),1,8] {
            return Ok(false);
        }
    }
    Ok(matching==1)
}

pub(super) struct Mount {
    pub(super) pose:Uc1GatePose,
    pub(super) intact:Vec<crate::collision::Object>,
}
impl Mount {
    pub(super) fn read(p:&Loaded,rig:&crate::skeleton::Skeleton)->Result<Self>{
        ensure!((rig.hash,rig.animation_bank,rig.animated)==(0x1776_a13f,0x736,58),
            "stock Jungle rubble rig");
        let mut groups=p.directory.items.iter().filter(|i|i.kind=="ARTGROUP_DATA" && i.name==ART);
        let group=groups.next().context("stock A-1 rubble art")?;
        ensure!(groups.next().is_none(),"ambiguous stock A-1 rubble art");
        let owner=p.ptr(group.payload_offset as usize+0x30)?+32;
        ensure!(p.directory.items.iter().filter(|i|i.kind=="COLLISION_DATA_FOREGROUND")
            .map(|i|i.payload_offset as usize).eq([owner]),"stock A-1 rubble body owner");
        let pieces=crate::collision::uc1_foreground_pieces(p)?;
        let joints=pieces.iter().map(|v|v.joint).collect::<std::collections::BTreeSet<_>>();
        ensure!(pieces.len()==57 && pieces.iter().map(|part|part.triangles.len()).sum::<usize>()==702
            && joints.into_iter().eq(0..56),"stock A-1 rubble original joint and native face count");
        let pose=uc1_frozen_prop_pose(p,rig,"idle",0.)?;
        ensure!(pose.clip.frames==1 && pose.clip.phase_frames==0,"A-1 rubble single-key idle");
        Ok(Self{pose,intact:uc1_bound_prop_collision(rig,pieces)?})
    }
    pub(super) fn install(&self,stage:&mut Stage,id:u32,world:glam::Mat4,visible:bool){
        stage.ground.add_uc1_art_collision(id,&self.intact,world.to_cols_array(),visible);
        stage.ground.pose_body(id,&self.pose.palette);
        stage.ground.enable_features(id,false);
    }
}
