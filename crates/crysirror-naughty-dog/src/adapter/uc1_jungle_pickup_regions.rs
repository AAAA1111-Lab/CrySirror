// SPDX-License-Identifier: MPL-2.0
//! Original retained region callback evidence for the direct A1 walk.
//! A missing implementation or unknown touched callback is not absence
//! of a native physics producer.
use crate::{dc::{Dc,sid},mesh::Loaded,script,trigger::{Region,Shape},uc1_region};
use anyhow::{Result,ensure};
use glam::Vec3;

#[derive(Default)]
pub(super) struct Recorder {
    guarded:Vec<Region>,
    seen_world:bool,
    seen_ingame:bool,
    denied:bool,
    last:Option<Vec3>,
}

pub(super) fn sound_only(dc:&Dc,statics:u32,code:&[u32])->bool{
    code==[0x0c00_0000,0x0900_0000,0x1500_0000,0x0c01_0100,
        0x0b01_0100,0x1640_0100,0x1c00_0001,0]
        && dc.mem.u32(statics).ok()==Some(sid("sound-sphere"))
        && dc.mem.u32(statics+4).ok().and_then(|addr|dc.mem.cstr(addr).ok())
            .is_some_and(|name|!name.is_empty())
}

fn inert_without_side_ai(dc:&Dc,statics:u32,code:&[u32],name:&str,edge:usize)->bool{
    if name!="npc150-4" || ![0,2].contains(&edge) {return false;}
    let one=[0x0c00_0000,0x0900_0000,0x1500_0000,0x0c01_0100,0x0b01_0100,
        0x0c02_0200,0x0b02_0200,0x0c03_0300,0x0b03_0300,0x1640_0100,0x1641_0200,
        0x1642_0300,0x1c00_0003];
    let mut two=one;
    two[5]=0x0c02_0400;
    if code.len()!=27 || code[..13]!=one || code[13..26]!=two || code[26]!=0
        || dc.mem.u32(statics).ok()!=Some(sid("send-ai-event"))
    {return false;}
    let values=if edge==0{["set_atom","player_in_npc150-2","true","ja1-message-05"]}
        else{["set_atom","ja1-message-05","false","ja1-message-05a"]};
    values.into_iter().enumerate().all(|(i,expected)|
        dc.mem.u32(statics+4*(i as u32+1)).ok().and_then(|ptr|dc.mem.cstr(ptr).ok())
            .is_some_and(|s|s==expected))
}

impl Recorder {
    pub(super) fn load(&mut self,name:&str,pak:&Loaded,origin:Vec3)->Result<()>{
        let result=self.load_checked(name,pak,origin);
        if result.is_err(){self.denied=true;}
        result
    }

    fn load_checked(&mut self,name:&str,pak:&Loaded,origin:Vec3)->Result<()>{
        ensure!(origin==Vec3::ZERO,"unexpected world origin for original A1 region receipt");
        let flag=match name {
            "jungle-a-1"=>&mut self.seen_world,
            "jungle-a-1-ingame"=>&mut self.seen_ingame,
            _=>anyhow::bail!("unrecognized A1 region owner"),
        };
        ensure!(!*flag,"duplicate A1 region source");
        *flag=true;
        let mut dc=Dc::default();
        dc.uc1=true;
        for tree in pak.directory.items.iter().filter(|i|i.kind=="REGION_TREE") {
            for raw in uc1_region::regions(pak,tree.payload_offset as usize)? {
                let mut guarded=raw.region.state_script.is_some();
                for (edge,cb) in raw.callbacks.into_iter().enumerate(){
                    let Some(at)=cb else{continue;};
                    let lambda=uc1_region::lambda(&mut dc,pak,at)?;
                    let (statics,code)=script::lambda_code(&dc,lambda)?;
                    if !sound_only(&dc,statics,&code)
                        && !inert_without_side_ai(&dc,statics,&code,&raw.region.name,edge)
                    {guarded=true;}
                }
                if guarded{self.guarded.push(raw.region);}
            }
        }
        Ok(())
    }

    /// Current physical footpoint and the previous frame, not the
    /// planned destination. Any live unknown writer permanently closes
    /// this direct-Continue proof; session reload needs a fresh recorder.
    pub(super) fn physical_sample(&mut self,now:Vec3,original_side_ai_absent:bool)->Option<bool>{
        if self.denied || !self.seen_world || !self.seen_ingame{return None;}
        let previous=self.last.replace(now).unwrap_or(now);
        if !original_side_ai_absent || !previous.is_finite() || !now.is_finite()
            || (now-previous).length()>0.40
            || self.guarded.iter().any(|r|r.flags&1==0
                && (r.categories.is_empty() || r.categories.contains(&sid("player")))
                && r.shapes.iter().any(|shape| touches(shape,previous,now)))
        {
            self.denied=true;
            return None;
        }
        Some(true)
    }
}

pub(super) fn touches(shape:&Shape,from:Vec3,to:Vec3)->bool{
    let travel=to-from;
    const SLOP:f32=0.012;
    match shape {
        Shape::Uc1Planes(faces) if !faces.is_empty() => {
            let (mut lo,mut hi)=(0.0_f32,1.0_f32);
            for &(n,d) in faces{
                let a=n.dot(from)+d-SLOP;
                let b=n.dot(to)+d-SLOP;
                if !a.is_finite() || !b.is_finite(){ return true; }
                if a<=0. && b<=0. {continue;}
                if a>0. && b>0. {return false;}
                let entry=a/(a-b);
                if a>0.{lo=lo.max(entry);}else{hi=hi.min(entry);}
                if lo>hi{return false;}
            }
            true
        }
        Shape::Sphere(origin,radius)=>{
            let norm=travel.length_squared();
            let fraction=if norm>0.{((*origin-from).dot(travel)/norm).clamp(0.,1.)}else{0.};
            (from+travel*fraction-*origin).length_squared()<=(*radius+SLOP).powi(2)
        }
        _=>true,
    }
}
