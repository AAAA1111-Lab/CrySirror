// SPDX-License-Identifier: MPL-2.0
//! UC1 Temple 0B Sullivan's AI route definitions and untagged navigation
//! knots. The authored route register is not a spline ID or a rail follower.
use crate::{dc::{Dc,sid}, mesh::Loaded};
use anyhow::{Result,ensure};
use glam::Vec3;

const SCENARIO_CLASS:u32=0x43e3_0fe6;
const ROUTE_CLASS:u32=0x106e_586a;
const SCENARIO:u32=sid("*ai-scenario-temple-0b*");
const ROUTES:[(&str,&str,u32);2]=[
    ("sully-inspect-patrol-1","spline-1538",7),
    ("sully-inspect-patrol-3","spline-1664",6),
];

#[derive(Debug,Clone)]
pub(crate) struct Route {
    pub(crate) spline:u32,
    pub(crate) waits:Vec<f32>,
}

/// Original receiver 0x406938 obtains the definition by route SID, reads
/// its +0x10 spline SID and +0x08 advance mode; 0x405fc0 selects a raw knot
/// and reads its +0x1c dwell array. Both retail routes are one-pass (mode 1).
pub(crate) fn routes(dc:&Dc)->Result<Option<[Route;2]>>{
    let Some(module)=dc.module(sid("ai")).filter(|_|dc.uc1) else{return Ok(None)};
    let Some((_,scenario))=module.entries.iter().copied().find(|&(id,_)|id==SCENARIO)
        else{return Ok(None)};
    let mem=&dc.mem;
    if mem.type_of(scenario)?!=sid("ai-scenario") || mem.u32(scenario-4)?!=SCENARIO_CLASS{return Ok(None)}
    let mut at=mem.u32(scenario+8)?;
    let mut found=[None,None];
    let mut visited=std::collections::HashSet::new();
    while at!=0 {
        ensure!(visited.len()<256 && visited.insert(at) &&
            at.checked_sub(module.base).is_some_and(|i|i+36<=module.len)
            && mem.type_of(at)?==ROUTE_CLASS,"UC1 Temple invalid AI route link");
        let id=mem.u32(at+4)?;
        if let Some(index)=ROUTES.iter().position(|&(name,_,_)|sid(name)==id) {
            let (name,spline,knots)=ROUTES[index];
            if found[index].is_some() || mem.cstr(mem.u32(at)?)?!=name
                || mem.u32(at+8)?!=1 || mem.u32(at+0x14)?!=0
                || mem.cstr(mem.u32(at+0xc)?)?!=spline || mem.u32(at+0x10)?!=sid(spline)
                || mem.u32(at+0x18)?!=knots {return Ok(None)}
            let waits=mem.u32(at+0x1c)?;
            let waits=(0..knots).map(|i|mem.f32(waits+4*i)).collect::<Result<Vec<_>>>()?;
            if !waits.iter().all(|x|x.is_finite() && *x>=0.) {return Ok(None)}
            found[index]=Some(Route {spline:sid(spline),waits});
        }
        at=mem.u32(at+0x20)?;
    }
    Ok(match found {[Some(first),Some(third)]=>Some([first,third]),_=>None})
}

/// These two raw SplineData records have no name property. Spline manager
/// 0x1a49f8 matches their stored IDs; not admitting them to the ordinary
/// tagged spline map avoids changing climbing/rail/nearest-spline choices.
pub(crate) fn knots(pak:&Loaded,origin:Vec3)->Result<Option<[Vec<Vec3>;2]>>{
    let mut result=[None,None];
    for row in pak.directory.items.iter().filter(|row|row.kind=="SPLINE_TABLE") {
        let table=row.payload_offset as usize;
        let len=pak.u32(table)? as usize;
        ensure!(len<=4096,"UC1 Temple spline count");
        for i in 0..len {
            let at=table+4+i*20;
            let id=pak.u32(at+8)?;
            let Some(index)=ROUTES.iter().position(|&(_,spline,_)|sid(spline)==id) else{continue};
            let count=ROUTES[index].2;
            if result[index].is_some() || pak.u32(at)?!=count
                || pak.u32(at+0xc)?!=0 || pak.u32(at+0x10)?!=0 {return Ok(None)}
            let points=pak.ptr(at+4)?;
            let points=(0..count as usize).map(|n|{
                let v=points+16*n;
                let p=Vec3::new(pak.f32(v)?,pak.f32(v+4)?,pak.f32(v+8)?)+origin;
                ensure!(p.is_finite() && pak.f32(v+12)?==1.,"UC1 Temple invalid patrol knot");
                Ok(p)
            }).collect::<Result<Vec<_>>>()?;
            result[index]=Some(points);
        }
    }
    Ok(match result {[Some(first),Some(third)]=>Some([first,third]),_=>None})
}
