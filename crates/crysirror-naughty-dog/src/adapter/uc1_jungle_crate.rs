// SPDX-License-Identifier: MPL-2.0
//! A-1's placed SimpleActor before any break/impulse. BCAS20024
//! SimpleActor factory 19DEE8 installs vtable 100A40C8, whose +18
//! starts 19DA38 → 12E250 → 11B410 → 11AA80, independently of the
//! spawner's action-pack hint. Admit exactly this root's existing native
//! FG piece, not an inferred impulse, fragment, or blanket prop hull.
use super::{SpawnerRecord,sid};
use crate::mesh::Loaded;
use anyhow::{Result,ensure};

pub(super) const ART:&str="crate-wood-1x1x1-a";
pub(super) const NAME:&str="crate-wood-1x1x1-a-185";
pub(super) const CONTINUE:&str="continue-player-ja1-post-traversal-1";

pub(super) fn record(origin:&str,s:&SpawnerRecord)->bool {
    origin=="jungle-a-1-ingame" && s.name==NAME
        && s.process_type==sid("SimpleActor") && s.art_group.as_deref()==Some(ART)
        && s.flags==0 && s.parent.is_none()
}

pub(super) fn authored_source(p:&Loaded,group:usize)->Result<bool> {
    let count=p.u32(group+0x10)? as usize;
    ensure!(count<=65536,"A-1 crate source group limit");
    let mut matching=0;
    for i in 0..count {
        let at=group+0x18+0x70*i;
        let Ok(name)=p.ptr(at+0x54) else{continue;};
        if !p.data.get(name..).is_some_and(|s|s.starts_with(NAME.as_bytes())
            && s.get(NAME.len())==Some(&0)){continue;}
        matching+=1;
        if p.u32(at+0x68)?!=2 {return Ok(false);}
        let directives=p.ptr(at+0x6c)?;
        // A2ABC/A2AE0 uses action-pack, not the manual-spawn flag.
        // 3B45F0..3B4768 constructs eight idle action slots. That pack
        // does not itself publish an actor or determine collision mode.
        if [p.u32(directives)?,p.u32(directives+4)?,p.u32(directives+8)?,
            p.u32(directives+12)?,p.u32(directives+16)?,p.u32(directives+20)?]
            !=[0x7dbc3381,1,0x8ce4827b,0xb111d2e9,1,8] {
            return Ok(false);
        }
    }
    Ok(matching==1)
}

pub(super) fn pieces(p:&Loaded)->Result<Vec<crate::collision::Uc1PropPiece>> {
    let mut groups=p.directory.items.iter().filter(|i|i.kind=="ARTGROUP_DATA" && i.name==ART);
    let Some(group)=groups.next() else{anyhow::bail!("stock A-1 crate art group missing");};
    ensure!(groups.next().is_none(),"ambiguous stock crate art group");
    let owner=p.ptr(group.payload_offset as usize+0x30)?+32;
    ensure!(p.directory.items.iter().filter(|i|i.kind=="COLLISION_DATA_FOREGROUND")
        .map(|i|i.payload_offset as usize).eq([owner]),"A-1 crate original foreground owner");
    let parts=crate::collision::uc1_foreground_pieces(p)?;
    ensure!(parts.len()==1 && parts[0].joint==0 && parts[0].triangles.len()==12,
        "A-1 crate initial root COL2 has one 12-face body");
    Ok(parts)
}
