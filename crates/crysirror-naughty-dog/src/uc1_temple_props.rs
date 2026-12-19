// SPDX-License-Identifier: MPL-2.0
//! First Temple door actors on the original IGC's `open` barrier.
//! Closed physical shapes come from UC1 foreground records, not render scenery.
use anyhow::{Context,Result,ensure};
use crate::{dc::sid, mesh::Loaded};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum DoorPart { Door, Chain }

impl DoorPart {
    pub(crate) fn art(self)->&'static str{
        match self {Self::Door=>"temple-door",Self::Chain=>"temple-door-chain"}
    }
    pub(crate) fn spawner(self)->&'static str{
        match self {Self::Door=>"temple-door-1",Self::Chain=>"temple-door-chain-1"}
    }
    pub(crate) fn clip(self)->&'static str{
        match self {Self::Door=>"temple-door-open",Self::Chain=>"chain-temple-chain-open"}
    }
    pub(crate) fn closing(self)->&'static str{
        match self {Self::Door=>"temple-door-close",Self::Chain=>"chain-temple-chain-close"}
    }
    pub(crate) fn forward_art(row:&crate::scene::SpawnerRecord)->Option<&'static str>{
        [Self::Door,Self::Chain].into_iter().find(|part|part.matches(row)).map(Self::art)
    }

    pub(crate) fn matches(self,row:&crate::scene::SpawnerRecord)->bool{
        use crate::ss::Property;
        let prop=|name:&str,value:&str|row.properties.iter().any(|(id,p)|
            *id==sid(name) && matches!(p,Property::Str(s) if s==value));
        row.name==self.spawner() && row.art_group.as_deref()==Some(self.art()) &&
            match self {
                Self::Door=>row.properties.iter().any(|(key,p)|
                    *key==0xe1a8_c886 && matches!(p,Property::Str(s) if s=="temple-1")) && row.properties.iter().any(|(key,p)|
                    *key==0x27d4_4dac && matches!(p,Property::Str(s) if s=="forward-trip")),
                Self::Chain=>prop("script","*so-temple-door-chain*"),
            }
    }
    pub(crate) fn pieces(self,p:&Loaded)->Result<Vec<crate::collision::Uc1PropPiece>>{
        let pieces=crate::collision::uc1_foreground_pieces(p)?;
        let expected:&[usize]=match self {Self::Door=>&[2],Self::Chain=>&[1,2,2]};
        ensure!(pieces.iter().map(|p|p.joint).eq(expected.iter().copied()),
            "UC1 Temple invalid first-door native foreground joints");
        Ok(pieces)
    }

    pub(crate) fn motion(self,bank:&Loaded,rig:&crate::skeleton::Skeleton)->Result<crate::anim::Clip>{
        motion(bank,rig,self.clip())
    }
}

pub(crate) fn motion(bank:&Loaded,rig:&crate::skeleton::Skeleton,clip:&str)->Result<crate::anim::Clip>{
    let (_,at)=crate::anim::items(bank).find(|(n,_)|*n==clip).context("native Temple first-door clip unavailable")?;
    ensure!(crate::anim::controller_clip_binds(bank,at,rig)?,"UC1 Temple first-door motion rig/bank");
    let out=crate::anim::decode(bank,at,clip,rig.animated)?;
    ensure!(out.fps.is_finite() && out.fps>0. && out.phase_frames>0 && out.unsupported.is_empty(),
        "UC1 Temple unsupported first-door motion");
    Ok(out)
}

/// The two placed cart incarnations in BCAS20024 use the same named
/// path. Resolve its actual stored key as well as the name property;
/// they happen to agree for these two loaded placements.
pub(crate) const CART_SPLINE_NAME:&str="door-jam-spline-1";
pub(crate) const CART_SPLINE_INSTANCE:u32=0xc622_6c02;
pub(crate) const CART_BANK:&str="anim-temple-1-new.pak";

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum CartPart{Cart,Crushed}

impl CartPart {
    pub(crate) fn art(self)->&'static str{
        match self {Self::Cart=>"temple-spanish-cart",Self::Crushed=>"temple-spanish-cart-crush"}
    }
    pub(crate) fn script(self)->&'static str{
        match self {Self::Cart=>"*so-temple-spanish-cart*",Self::Crushed=>"*so-temple-spanish-cart-crushed*"}
    }
    pub(crate) fn spawner(self)->&'static str{
        match self {Self::Cart=>"temple-spanish-cart-2",Self::Crushed=>"temple-spanish-cart-crushed-1"}
    }

    pub(crate) fn placement(self,row:&crate::scene::SpawnerRecord)->bool{
        let text=|key,value| {
            let mut rows=row.properties.iter().filter(|(id,_)|*id==key);
            rows.next().is_some_and(|(_,v)|matches!(v,crate::ss::Property::Str(s) if s==value))
                && rows.next().is_none()
        };
        let factory=match self{Self::Cart=>0x45ef_3168,Self::Crushed=>sid("StateObject")};
        row.name==self.spawner() && row.art_group.as_deref()==Some(self.art())
            && row.process_type==factory && text(sid("script"),self.script())
            && text(sid("spline"),CART_SPLINE_NAME)
            && (self==Self::Crushed || text(0xe1a8_c886,"temple-1") && text(0x27d4_4dac,"forward-trip"))
    }

    /// Verify the literal producer, not merely an animation or similarly
    /// named cue. Cart-by-stick is a separate code path, not one of these
    /// installed forward-level placements.
    pub(crate) fn graph(self,def:&crate::uc1_state_object::Definition)->bool {
        use crate::uc1_state_object::{Property,State};
        let has=|list:&[Property],name:&str,flags:u32,value:&str| {
            let mut props=list.iter().filter(|p|p.id==sid(name));
            props.next().is_some_and(|p|p.value_flags==flags && p.value_id==sid(value)
                && p.text.as_deref()==Some(value)) && props.next().is_none()
        };
        let state=|state:&State,fields:&[(&str,u32,&str)]|
            fields.iter().all(|&(k,f,v)|has(&state.properties,k,f,v));
        let edge=|from:&State,event:&str,to:Option<&str>,fields:&[(&str,u32,&str)]|{
            let mut matches=from.transitions.iter().filter(|row|row.selector==0 && row.on(sid(event))
                && to.is_none_or(|to|has(&row.properties,"state",0,to))
                && fields.iter().all(|&(k,f,v)|has(&row.properties,k,f,v)));
            matches.next().is_some() && matches.next().is_none()
        };
        if def.id!=sid(self.script()) || !has(&def.properties,"spawn",0,"spawn-state"){return false}
        match self {
            Self::Cart=>{
                let [spawn,done,wait,reset,start,push,finish,positioned,hide]=def.states.as_slice() else{return false};
                [spawn,done,wait,reset,start,push,finish,positioned,hide].iter().zip([
                    "spawn-state","done","wait-for-player","reset-player","player-push-start",
                    "player-push","player-push-finish","finished","hide",
                ]).all(|(row,name)|row.named(sid(name)))
                    && state(spawn,&[("follow-spline",1,"spline"),("spline-position",0,"0.0"),
                        ("follow-spline-hermite",0,"off"),("follow-spline-speed",0,"0.0")])
                    && edge(wait,"player-position",Some("player-push-start"),&[
                        ("distance",0,"1.0"),("angle",0,"90.0"),("anim",0,"cart-push-cart"),
                        ("player-anim",0,"hero-push-cart"),("button-pressed?",0,"triangle"),
                        ("display-hud",0,"*hud-triangle-hold*"),
                    ])
                    && state(reset,&[("follow-spline-speed",0,"0.0"),("set-animation-speed",0,"0.0")])
                    && state(start,&[("anim",0,"cart-push-cart"),("anim-speed",0,"0.0"),("anim-phase",0,"previous"),
                        ("anim-fade-time",0,"0.4"),("player-anim",0,"hero-push-cart"),("update-player-ap-loc",0,"true")])
                    && edge(start,"always",None,&[("button-released?",0,"triangle"),("display-hud",0,"*hud-triangle-hold*")])
                    && start.transitions.iter().filter(|r|r.on(sid("always"))).all(|r|
                        r.properties.iter().all(|p|p.id!=sid("state")))
                    && edge(start,"timer",Some("player-push"),&[("time",0,"0.4")])
                    && edge(push,"always",Some("reset-player"),&[("button-released?",0,"triangle")])
                    && edge(push,"follow-spline-point-greater-than",Some("player-push-finish"),&[("spline-point",0,"0.38")])
                    && state(push,&[("follow-spline-speed",0,"1.0"),("anim-speed",0,"1.0")])
                    && state(finish,&[("follow-spline-speed",0,"1.0"),("anim-phase",0,"previous")])
                    && edge(finish,"follow-spline-point-greater-than",Some("finished"),&[("spline-point",0,"0.99")])
                    && state(positioned,&[("anim",0,"cart-push-cart"),("anim-speed",0,"0.0"),("anim-phase",0,"previous"),
                        ("igc-signal",0,"temple-door-sullivan-1"),
                        ("igc-signal-name",0,"cart-in-position"),("task-complete",0,"temple-1-hint-cart")])
                    && edge(positioned,"always",Some("hide"),&[("flag-set?",0,"on-crush")])
            }
            Self::Crushed=>{
                let [spawn,display,crush,finish,done,returns]=def.states.as_slice() else{return false};
                [spawn,display,crush,finish,done,returns].iter().zip([
                    "spawn-state","display-state","crushed-state","finish","done","return-trip",
                ]).all(|(row,name)|row.named(sid(name)))
                    && state(spawn,&[("follow-spline",1,"spline"),("spline-position",0,"1.0"),
                        ("follow-spline-hermite",0,"off"),("hidden",0,"true"),("collision",0,"off")])
                    && edge(spawn,"always",Some("display-state"),&[("flag-set?",0,"on-crush")])
                    && edge(display,"always",Some("crushed-state"),&[])
                    && state(crush,&[("anim",0,"crush"),("nav-blocker",0,"enable")])
                    && edge(crush,"timer",Some("finish"),&[("time",0,"4.13")])
                    && state(finish,&[("collision",0,"col_end"),("igc-signal",0,"temple-door-sullivan-1"),
                        ("igc-signal-name",0,"cart-crushed")])
            }
        }
    }
}

/// UC1 StateObject's non-Hermite follower still uses the stored spline's
/// Catmull-Rom segments (1ba160 → 1a4ed0/1a4c30). "Off" excludes the
/// actor-local Hermite approach, not the interpolation of these points.
pub(crate) struct CartRail { points:[glam::Vec3;5] }

impl CartRail {
    pub(crate) fn read(path:&crate::nav::Spline)->Option<Self>{
        (path.id==CART_SPLINE_INSTANCE && path.properties==[(sid("name"),3,sid(CART_SPLINE_NAME))]
            && path.parent.is_none() && !path.closed() && !path.linear()).then_some(())?;
        let points=<[glam::Vec3;5]>::try_from(path.points.as_slice()).ok()?;
        (points.iter().all(|v|v.is_finite())
            && points.windows(2).all(|v|v[0].distance_squared(v[1])>0.0001))
            .then_some(Self{points})
    }

    pub(crate) fn sample(&self,fraction:f32)->(glam::Vec3,glam::Vec3){
        let r=fraction.clamp(0.,1.)*4.;
        let i=(r as usize).min(3);
        let p=&self.points;
        // 1a4cc4 includes local fraction 1 in the last segment rather
        // than reading an extra control point past the stock array.
        let [a,b,c,d]=[p[i.saturating_sub(1)],p[i],p[i+1],p[(i+2).min(4)]];
        let t=r-i as f32;
        let b1=c-a;
        let b2=2.*a-5.*b+4.*c-d;
        let b3=-a+3.*b-3.*c+d;
        (0.5*(2.*b+b1*t+b2*(t*t)+b3*(t*t*t)),
            0.5*(b1+2.*b2*t+3.*b3*(t*t)))
    }

    /// 1a7558 uses a signed 0.1m step cap, a 0.0001m cutoff, and the
    /// derivative magnitude times (pointCount - 1) to advance fraction.
    /// The selected StateObject sends a nonnegative speed, 1.0m/s.
    pub(crate) fn advance(&self,from:f32,meters:f32)->Option<f32>{
        if !from.is_finite() || !(0. ..=1.).contains(&from) || !meters.is_finite()
            || !(0. ..=8.).contains(&meters){return None}
        let mut fraction=from;
        let mut left=meters;
        while left>0.0001 && fraction<1. {
            let delta=left.min(0.1);
            let derivative=self.sample(fraction).1.length()*4.;
            if derivative<=0.0001 {return None}
            fraction=(fraction+delta/derivative).min(1.);
            left-=delta;
        }
        Some(fraction)
    }
}
