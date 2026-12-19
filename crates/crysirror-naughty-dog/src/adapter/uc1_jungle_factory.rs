// SPDX-License-Identifier: MPL-2.0
//! BCAS20024 Jungle A-1 factory resolution. Original group startup
//! A3864..A38BC calls registry membership 1CF080 for factory +4. If
//! absent, A39F0→A3288 follows the signed table index at +0x0C and
//! caches only the resolved factory and the low bit at +0x0E. Art
//! still belongs to the leaf row. Do not reinterpret the index as
//! rendering, visibility, or static-spawn flags.
use crate::{dc::sid, mesh::Loaded};
use anyhow::{ensure, Result};

const MAX_ROWS:usize=4096;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct Row { id:u32, factory:u32, file_offset:usize, parent:i16, flags:u16 }

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct Scope {
    pub alias:u32,
    pub factory:u32,
    pub leaf_art:&'static str,
    inherited:bool,
}
impl Scope {
    pub(super) const RUBBLE:Self=Self{alias:0xa1cb_3684,factory:sid("SimpleBreakable"),
        leaf_art:"rubble-break-wall-3x1-jungle",inherited:true};
    pub(super) const RAVEN:Self=Self{alias:sid("raven"),factory:sid("StateObject"),
        leaf_art:"raven",inherited:true};
    pub(super) const TOUCAN:Self=Self{alias:sid("toucan"),factory:sid("StateObject"),
        leaf_art:"toucan",inherited:true};
    pub(super) const FISH:Self=Self{alias:sid("fish"),factory:sid("StateObject"),
        leaf_art:"fish",inherited:true};
}

fn resolve(rows:&[Row], start:usize, mut resident:impl FnMut(u32)->Option<bool>)->Option<u32>{
    let mut seen=vec![false;rows.len()];
    let mut current=start;
    loop {
        let row=rows.get(current)?;
        if core::mem::replace(&mut seen[current],true){return None;}
        if row.flags&1!=0 || resident(row.factory)?{return Some(row.factory);}
        current=usize::try_from(row.parent).ok()?;
    }
}

/// Read the mounted raw source without rewriting other consumers' class IDs.
/// Only the listed leaf/factory combinations have a verified registry scope.
/// An unrelated unknown row may be its own registered class; don't guess.
pub(super) fn recorded(p:&Loaded,group:usize,scope:Scope)->Result<bool>{
    let table=p.ptr(group+0x14)?;
    let n=p.u32(table+4)? as usize;
    ensure!(n<=MAX_ROWS,"UC1 A-1 spawner class table limit");
    let mut rows=Vec::with_capacity(n);
    for i in 0..n {
        let at=table+8+16*i;
        rows.push(Row{id:p.u32(at)?,factory:p.u32(at+4)?,file_offset:at,
            parent:p.u16(at+0x0c)? as i16,flags:p.u16(at+0x0e)?});
    }
    let Some((leaf,row))=rows.iter().enumerate().find(|(_,r)|r.id==scope.alias) else{return Ok(false)};
    if rows.iter().filter(|r|r.id==scope.alias).count()!=1 {return Ok(false);}
    let art=p.ptr(row.file_offset+8)?;
    if !p.data.get(art..).is_some_and(|s|s.starts_with(scope.leaf_art.as_bytes())
        && s.get(scope.leaf_art.len())==Some(&0)){return Ok(false);}
    if scope.inherited && (row.flags&1!=0 || row.factory!=scope.alias){return Ok(false);}
    let resident=|id| match id {
        id if id==scope.factory=>Some(true),
        id if id==scope.alias && scope.inherited=>Some(false),
        _=>None,
    };
    Ok(resolve(&rows,leaf,resident)==Some(scope.factory))
}

#[cfg(test)]
mod tests{
    use super::*;
    fn r(factory:u32,parent:i16,flags:u16)->Row{
        Row{id:factory,factory,file_offset:0,parent,flags}
    }
    #[test]
    fn membership_before_parent_cache_and_invalid_paths(){
        let registry=|id|match id{1=>Some(true),2|3|4=>Some(false),_=>None};
        let rows=[r(1,-1,0),r(2,0,0),r(3,1,0),r(1,99,0),
            r(4,-1,0),r(2,6,0),r(3,5,0),r(9,0,0),r(1,-1,1),r(3,8,0)];
        let expected=[Some(1),Some(1),Some(1),Some(1),None,None,None,None,Some(1),Some(1)];
        assert_eq!(core::array::from_fn(|i|resolve(&rows,i,registry)),expected);
        assert_eq!(resolve(&[r(2,88,0)],0,registry),None);
    }
}
