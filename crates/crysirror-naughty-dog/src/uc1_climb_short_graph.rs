// SPDX-License-Identifier: MPL-2.0
//! Retail UC1 JumpController pools 16 and 17’s authored animation graphs. Reading
//! these leaves does not admit a ledge, perform its fit query or move Drake.
use super::{GroundCollisionBody, GroundGraphOwner, GroundHandoff, GroundHandoffOffer,
    GroundLeafPlayback, GroundLeafSample, PlayerGraph, sid};
use anyhow::{Result, ensure};
use glam::{Vec3, Vec3Swizzles};

fn authored_leaf(g: &PlayerGraph<'_>, name: &str, count: u32, slot: u32, kind: u32, clip: &str) -> Result<(String,usize,usize)> {
    let export = format!("*{name}*");
    let at = g.state(&export, name)?;
    let nodes = g.ptr(at + 8)?;
    let node = nodes + 48;
    let params = g.ptr(at + 20)?;
    ensure!(g.word(at)? == count && nodes + count as usize * 24 <= g.ptr(at + 12)?
        && g.word(at + 28)? == 0x0002_ffff
        && g.word(at + 32)? == 0x01ff_0000
        && g.word(at + 40)? == sid(&export) && g.word(at + 44)? == sid(name)
        && g.word(node)? == kind && g.name(node + 8)? == "motiontree"
        && g.word(node + 12)? == sid("motiontree")
        && g.word(node + 16)? == (slot << 16 | 0x52e7),
        "unexpected UC1 climb {name} graph");
    let authored = g.name(params + slot as usize * 4)?;
    ensure!(authored == clip, "unexpected UC1 climb {name} clip");
    Ok((authored.to_owned(), nodes, params))
}

#[allow(dead_code)]
pub(crate) struct ShortClimbGraph {
    pub(crate) idle: String,
    pub(crate) run: String,
    pub(crate) contact: String,
    pub(crate) exit_idle: String,
    pub(crate) exit_run: String,
    pub(crate) into_contact: [GroundHandoff; 2],
}

#[allow(dead_code)]
impl ShortClimbGraph {
    const IDLE: &'static str = "idle-climb-short-close";
    const RUN: &'static str = "run-climb-short-close";
    const CONTACT: &'static str = "climb-short-close-mid-jump";
    const EXIT_IDLE: &'static str = "climb-short-close-idle";
    const EXIT_RUN: &'static str = "climb-short-close-run";

    pub(crate) fn read(blob: &[u8]) -> Result<Self> {
        let g = PlayerGraph::read(blob)?;
        let motion = sid("LocoAnimNode");
        let (idle, idle_nodes, idle_params) = authored_leaf(&g, Self::IDLE, 4, 2, motion, "idle^climb-onto-1m")?;
        let (run, run_nodes, run_params) = authored_leaf(&g, Self::RUN, 4, 2, motion, "idle^climb-onto-1m")?;
        let (contact, _, _) = authored_leaf(&g, Self::CONTACT, 3, 2, motion, "climb-onto-1m")?;
        // These are distinct nodes even though the two entry clips coincide.
        let (exit_idle, _, _) = authored_leaf(&g, Self::EXIT_IDLE, 8, 7, 0xeb9d_beab, "climb-onto-1m^idle")?;
        let (exit_run, _, _) = authored_leaf(&g, Self::EXIT_RUN, 5, 9, 0xeb9d_beab, "climb-onto-1m^run")?;
        let into_contact = |nodes: usize, params: usize| {
            let row = nodes + 3 * 24;
            ensure!(g.word(row)? == 0x82eb_1db2
                && g.name(row + 8)? == "->climb-short-close-mid"
                && g.word(row + 16)? == 0x0003_11bc,
                "missing UC1 pool 17 mid-climb offer");
            let init = GroundHandoff::read(&g, params + 12)?;
            ensure!(init.target_selector == 0x0a55_75eb && init.active_range == [1., 1.0e8]
                && init.flags == 1, "invalid UC1 pool 17 mid-climb offer");
            Ok(init)
        };
        Ok(Self {
            idle, run, contact, exit_idle, exit_run,
            into_contact: [into_contact(idle_nodes, idle_params)?, into_contact(run_nodes, run_params)?],
        })
    }

    /// 341E44..341EBC selects the authored Run entry only when the
    /// original PlayerCollision XYZ velocity's length is strictly >2 m/s.
    /// This requires that owner's measured speed, not stick magnitude.
    pub(crate) fn entry_selector(speed: f32) -> Option<u32> {
        if !speed.is_finite() || speed < 0. { return None; }
        Some(if speed > 2. { 0x0856_d227 } else { 0x3acb_5374 })
    }
}

/// Distinct retail pool 16: jump to a knee grip instead of performing
/// the short climb-over. Offers apply to real registered graph owners.
#[allow(dead_code)]
pub(crate) struct MediumClimbGraph {
    pub(crate) clips: Vec<String>,
    pub(crate) incoming: [GroundHandoff; 4],
    pub(crate) knee_content: [GroundHandoff;2],
}

#[allow(dead_code)]
impl MediumClimbGraph {
    pub(crate) fn read(blob: &[u8]) -> Result<Self> {
        let g=PlayerGraph::read(blob)?;
        let motion=sid("LocoAnimNode");
        let base=g.export("*player-base*")?;
        let jump=g.ptr(base+8)?+5*24;
        ensure!(g.word(base)?>5 && g.word(jump)?==0x2f15_c73c
            && g.name(jump+8)?=="*jump-ctrl*" && g.word(jump+12)?==sid("*jump-ctrl*"),
            "original medium jump phase controller moved");
        let close_mid=0x51c9_26f0;
        let mid=0x6d34_f432;
        let mut clips=Vec::with_capacity(10);
        let mut incoming=Vec::with_capacity(4);
        for (label, clip, target) in [
            ("idle-climb-medium-close", "idle^jump-onto-1m-close", close_mid),
            ("run-climb-medium-close", "run^jump-onto-1m-close", close_mid),
            ("idle-climb-medium", "idle^jump-onto-1m", mid),
            ("run-climb-medium", "run^jump-onto-1m", mid),
        ] {
            let (clip,nodes,params)=authored_leaf(&g,label,4,0,motion,clip)?;
            let row=nodes+3*24;
            ensure!(g.word(row)?==0x82eb_1db2 && g.name(row+8)?=="->climb-medium-mid-jump"
                && g.word(row+16)?==0x0001_11bc,"invalid original UC1 medium climb edge");
            let handoff=GroundHandoff::read(&g,params+4)?;
            let at=g.state(&format!("*{label}*"),label)?;
            let wiring=g.ptr(at+12)?;
            let links=(wiring..params).step_by(12).map(|row|->Result<_>{
                Ok([g.word(row)?,g.word(row+4)?,g.word(row+8)?])
            }).collect::<Result<Vec<_>>>()?;
            ensure!(handoff.target_selector==target && handoff.active_range==[0.9,1.0e8]
                && handoff.flags==1 && links.len()==2
                && links.iter().filter(|row|**row==[0x0002_0003,0x0101_0303,0x0000_0100]).count()==1,
                "unexpected original UC1 medium climb local phase route");
            clips.push(clip);
            incoming.push(handoff);
        }
        for (label, count, slot, kind, clip) in [
            ("climb-medium-mid-jump-close",3,0,motion,"jump-onto-1m-close"),
            ("climb-medium-mid-jump",3,0,motion,"jump-onto-1m"),
            ("climb-medium-idle",4,0,0xeb9d_beab,"jump-up-1.5m^ledge-knee"),
            ("climb-medium-run",4,0,0xeb9d_beab,"jump-up-1.5m^ledge-knee"),
            ("climb-medium-idle-2",8,5,0xeb9d_beab,"ledge-grab-knee^idle"),
            ("climb-medium-run-2",5,7,0xeb9d_beab,"ledge-grab-knee^run"),
        ] {
            let (clip,_,params)=authored_leaf(&g,label,count,slot,kind,clip)?;
            if count==3 {
                let at=g.state(&format!("*{label}*"),label)?;
                let wiring=g.ptr(at+12)?;
                let links=(wiring..params).step_by(12).map(|row|->Result<_>{
                    Ok([g.word(row)?,g.word(row+4)?,g.word(row+8)?])
                }).collect::<Result<Vec<_>>>()?;
                ensure!(links.len()==3 && links.iter()
                    .filter(|row|**row==[0x0005_0002,0x0001_0100,0x0204_0100]).count()==1,
                    "original medium mid-jump must read parent Jump group1 into leaf +144");
            } else if label=="climb-medium-idle" {
                // Original LocoAnimNodeAP factory 1A3B0 publishes
                // group1 beginning at +0x60 (1A44C/1A47C).
                // This exact base mirror wire writes word3/+0x6C;
                // 372748..810 converts it to node +0x50 bit15.
                let mirror=g.ptr(base+8)?+4*24;
                ensure!(g.word(mirror)?==0x4818_0e0e
                    && g.name(mirror+8)?=="*mirror*" && g.word(mirror+12)?==sid("*mirror*"),
                    "original medium knee must consume the same base mirror");
                let at=g.state("*climb-medium-idle*",label)?;
                let wiring=g.ptr(at+12)?;
                let links=(wiring..params).step_by(12).map(|row|->Result<_>{
                    Ok([g.word(row)?,g.word(row+4)?,g.word(row+8)?])
                }).collect::<Result<Vec<_>>>()?;
                ensure!(links==[[0x0002_0003,0x0101_0303,0x0000_0100],
                              [0x0004_0002,0x0001_0000,0x0103_0100]],
                    "original medium knee live mirror or local AP phase route changed");
            }
            clips.push(clip);
        }
        let knee_edge=|label:&str,name:&str,expected:u32|->Result<GroundHandoff>{
            let at=g.state(&format!("*{label}*"),label)?;
            let nodes=g.ptr(at+8)?;
            let params=g.ptr(at+20)?;
            let wiring=g.ptr(at+12)?;
            let row=nodes+3*24;
            ensure!(g.word(row)?==0x82eb_1db2 && g.name(row+8)?==name
                && g.word(row+16)?==0x0001_11bc
                && [g.word(wiring)?,g.word(wiring+4)?,g.word(wiring+8)?]
                    ==[0x0002_0003,0x0101_0303,0x0000_0100],
                "original Pool16 knee transfer is not attached to the AP sampler's phase");
            let transfer=GroundHandoff::read(&g,params+4)?;
            ensure!(transfer.target_selector==expected && transfer.active_range==[1.0,1.0e8]
                && transfer.flags==1 && transfer.fade==super::GroundTransitionFade {
                    primary_span:0.,secondary_span:-1.,curve:0
                },"original Pool16 knee chain changes state before its complete AP key");
            Ok(transfer)
        };
        let knee_content=[
            knee_edge("climb-medium-idle","->climb-medium-idle",0x541c_df49)?,
            knee_edge("climb-medium-run","->climb-medium-run",0x9210_4fb8)?,
        ];
        Ok(Self {clips,incoming:incoming.try_into().map_err(|_| anyhow::anyhow!("UC1 medium entry span"))?,
            knee_content})
    }

    /// 338E3C..B4: full support receipt is independent of the
    /// inclusive height band computed against the action projection.
    pub(crate) fn meets_height_and_support(actor_y:f32, projection_y:f32, stock_clearance:f32)->bool {
        actor_y.is_finite() && projection_y.is_finite() && stock_clearance.is_finite()
            && stock_clearance>=1.1 && (1.2..=2.5).contains(&(projection_y-actor_y))
    }

    /// 343038/3C compares *horizontal* distance strictly below
    /// 1.5m for the close pair. Each arm independently uses XYZ speed >2.
    pub(crate) fn entry(horizontal:f32, speed:f32)->Option<u32> {
        if !horizontal.is_finite() || !speed.is_finite() || horizontal<0. || speed<0. { return None; }
        Some(match (horizontal<1.5,speed>2.) {
            (true,false)=>0x8fb6_25f4,
            (true,true)=>0xcf87_200a,
            (false,false)=>0xc18b_26d9,
            (false,true)=>0xb86d_6a85,
        })
    }
}

/// Saved attachment parity and current graph parity are different
/// lanes. 342F38/50 flips the true ordinary owner before 343298
/// saves it into Pool16 +0xF1. The subsequent Jump Process Enter
/// 35A578/58C flips the live graph word back, leaving +F1 alone.
#[allow(dead_code)]
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct MediumClimbMirror {
    pub(crate) saved_attachment:bool,
    pub(crate) live_after_enter:bool,
}

#[allow(dead_code)]
impl MediumClimbMirror {
    pub(crate) fn capture(ordinary_mirror:Option<u32>)->Option<Self> {
        let value=ordinary_mirror?;
        if value>1{return None;}
        Some(Self{saved_attachment:value==0,live_after_enter:value==1})
    }
}

#[test]
fn uc1_medium_pool16_attachment_caches_after_first_toggle_not_second() {
    assert!(MediumClimbMirror::capture(None).is_none());
    assert!(MediumClimbMirror::capture(Some(u32::MAX)).is_none());
    for (before,saved) in [(0,true),(1,false)] {
        let receipt=MediumClimbMirror::capture(Some(before)).unwrap();
        assert_eq!(receipt.saved_attachment,saved);
        assert_eq!(receipt.live_after_enter,!saved);
    }
}

/// Command payload of the original Pool16 Enter procedure, not the
/// preceding geometric test or a substitute for Jump ownership. The
/// caller must supply the live collider's own +16 velocity.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MediumClimbEntry {
    pub(crate) selector:u32,
    pub(crate) next_selector:u32,
    pub(crate) primary_fade_span:f32,
    pub(crate) secondary_fade_span:f32,
    pub(crate) selector_previous:i32,
}

#[allow(dead_code)]
impl MediumClimbGraph {
    /// Default physical mode only: 11CF98 reads the signed pad lanes
    /// after the radial remap. A sub-half-strength input forces refresh
    /// under 11CB28 even when the cut-cache feature is enabled.
    /// The presented camera's original +Z is its look direction;
    /// Back/Forward on CellPad Y is opposite the host's up-positive
    /// InputFrame, while X is right-positive on both.
    pub(crate) fn small_stick_heading(mapped:[f32;2],camera_forward:Vec3)->Option<(Vec3,f32)> {
        let [x,y]=mapped;
        let radius=x.mul_add(x,y*y).sqrt();
        if !camera_forward.is_finite() || !(0. ..0.5).contains(&radius) || radius==0. {
            return None;
        }
        let forward=Vec3::new(camera_forward.x,0.,camera_forward.z).try_normalize()?;
        let heading=(forward*y-forward.cross(Vec3::NEG_Y)*x).try_normalize()?;
        Some((heading,radius))
    }

    /// 342FDC..343038 measures horizontal distance from the retained
    /// Pool16 entry point to the position captured at selection. The
    /// two speed branches read live PlayerCollision +16 when the
    /// selected Pool16 v+0x0C runs at 35C4D8..F0. This pose command
    /// precedes the separate OldPlayer Jump enqueue (28BFA0).
    /// A stale generation has no receipt even with the right SID.
    pub(crate) fn begin_payload(&self, selected_body:GroundCollisionBody,
        current_body:GroundCollisionBody, entry_point:Vec3, collision_velocity:Vec3)
        ->Option<(MediumClimbEntry,&str,GroundHandoff)>
    {
        if selected_body.id!=current_body.id || selected_body.generation!=current_body.generation
            || !entry_point.is_finite() || !collision_velocity.is_finite()
        {return None;}
        let selected=Vec3::from_array(selected_body.registered_position);
        let current=Vec3::from_array(current_body.registered_position);
        if !selected.is_finite() || !current.is_finite() {return None;}
        self.entry_payload((entry_point-selected).xz().length(),collision_velocity.length())
    }

    /// 3430DC..E0 only tests whether true collision speed exceeds 2.
    /// An independently established finite upper bound at or below 2
    /// proves this arm without pretending to observe any exact velocity.
    /// This receipt is tied to the selected planted body, not a later
    /// compatibility root that merely happens to be close to the ledge.
    pub(crate) fn begin_bounded_payload(&self,selected_body:GroundCollisionBody,
        current_body:GroundCollisionBody,entry_point:Vec3,speed_upper:f32)
        ->Option<(MediumClimbEntry,&str,GroundHandoff)>
    {
        if selected_body!=current_body || !(0. ..=2.).contains(&speed_upper)
            || !entry_point.is_finite()
        {return None;}
        let selected=Vec3::from_array(selected_body.registered_position);
        if !selected.is_finite() {return None;}
        self.entry_payload((entry_point-selected).xz().length(),speed_upper)
    }

    fn entry_payload(&self,distance:f32,speed:f32)->Option<(MediumClimbEntry,&str,GroundHandoff)> {
        let selector=Self::entry(distance,speed)?;
        let slot=match selector {
            0x8fb6_25f4=>0,0xcf87_200a=>1,0xc18b_26d9=>2,0xb86d_6a85=>3,
            _=>return None,
        };
        let handoff=self.incoming[slot];
        let next_selector=if slot<2 {0x51c9_26f0}else{0x6d34_f432};
        if handoff.target_selector!=next_selector {return None;}
        Some((MediumClimbEntry {
            selector,next_selector,primary_fade_span:f32::from_bits(0x3e19_999a),
            secondary_fade_span:-1.,selector_previous:-1,
        },self.clips.get(slot)?,handoff))
    }
}

/// Receipt from the registered local LocoAnimNode, not a stage- or
/// controller-level Jump. A second actor or re-created graph must not
/// inherit a clock or the resulting outgoing event.
#[allow(dead_code)]
pub(crate) struct MediumClimbOpeningClock {
    owner: GroundGraphOwner,
    handoff: GroundHandoff,
    clock: GroundLeafPlayback,
}

#[allow(dead_code)]
impl MediumClimbOpeningClock {
    pub(crate) fn bind(graph:&MediumClimbGraph,owner:GroundGraphOwner,command:MediumClimbEntry,
        clip:&crate::anim::Clip)->Option<Self> {
        let slot=match command.selector {
            0x8fb6_25f4=>0,0xcf87_200a=>1,0xc18b_26d9=>2,0xb86d_6a85=>3,
            _=>return None,
        };
        let handoff=graph.incoming[slot];
        if owner.selector!=command.selector || owner.generation==0
            || command.next_selector!=handoff.target_selector
            || command.secondary_fade_span!=-1. || command.selector_previous!=-1
            || command.primary_fade_span.to_bits()!=0x3e19_999a
            || clip.name!=*graph.clips.get(slot)? || clip.additive
            || clip.looping || !clip.unsupported.is_empty()
        {return None;}
        Some(Self {
            owner,handoff,
            // Unseeded initial clip, not the separate fade packet.
            clock:GroundLeafPlayback::from_clip(clip.frames,clip.fps,false,-1.,0.,1.)?,
        })
    }

    /// Stock node publishes group3 through 371760/3717C4; the graph
    /// arrow consumes that port (not the 0.15 transition mix). A
    /// published offer still needs the matching live selector owner
    /// and resident destination before 383188 can commit the event.
    pub(crate) fn sample(&mut self,live:GroundGraphOwner,dt:f32)
        ->Option<(GroundLeafSample,Option<GroundHandoffOffer>)> {
        if self.owner!=live || !(0. ..=0.1).contains(&dt) {return None;}
        let leaf=self.clock.tick(dt,None)?;
        Some((leaf,self.handoff.offer(live,leaf.after)))
    }
}

/// Original Pool16's secondary world owner (100AA220, embedded at
/// +0x120), not either Loco graph clock. Inputs are registered world
/// endpoints, never a visual align key or an unadjusted feature anchor.
#[allow(dead_code)]
pub(crate) struct MediumTransitionWorldClock {
    owner: GroundGraphOwner,
    from: Vec3,
    to: Vec3,
    start: u64,
    duration: f32,
    last: u64,
    finished: bool,
}

#[allow(dead_code)]
impl MediumTransitionWorldClock {
    pub(crate) fn bind(owner:GroundGraphOwner,from:Vec3,to:Vec3,start:u64)->Option<Self> {
        if owner.generation==0 || !matches!(owner.selector,0x51c9_26f0|0x6d34_f432)
            || !from.is_finite() || !to.is_finite() {return None;}
        // 33A6C0..744 excludes vertical displacement for the duration
        // calculation, but leaves all three axes in both endpoint slots.
        let separation=(to-from).xz().length();
        let travel_seconds=separation*f32::from_bits(0x3e12_4925);
        if !travel_seconds.is_finite(){return None;}
        Some(Self{owner,from,to,start,duration:travel_seconds.max(0.25),last:start,finished:false})
    }

    /// Native 339314/339340 reads the previous world's completion byte
    /// before it runs another position update. At 335E80/3353C8 the
    /// current controller's 339270 mapped radius chooses a graph, not a
    /// generic grounded mode or a velocity heuristic.
    pub(crate) fn final_knee_command(&self,owner:GroundGraphOwner,next_tick:u64,
        mapped_radius:f32)->Option<(u32,super::GroundTransitionFade)> {
        if self.owner!=owner || next_tick<self.last || !self.finished
            || !mapped_radius.is_finite() || mapped_radius<0.
        {return None;}
        let sid=if mapped_radius==0. {0xb247_4ef3} else {0x98cb_dee6};
        Some((sid,super::GroundTransitionFade{primary_span:0.1,secondary_span:0.2,curve:0}))
    }

    /// 336250 uses the same elapsed and duration as the absolute root
    /// but samples the two rotations with 6FF080's shortest arc.
    /// Do not substitute the GRAF's forced phase or the AP finish yaw.
    pub(crate) fn orientation_at(&self,owner:GroundGraphOwner,tick:u64,
        first:glam::Quat,final_pose:glam::Quat)->Option<glam::Quat> {
        if self.owner!=owner || tick<self.last || !first.is_finite() || !final_pose.is_finite()
            || (first.length_squared()-1.).abs()>1.0e-4 || (final_pose.length_squared()-1.).abs()>1.0e-4
        {return None;}
        let elapsed=(tick.checked_sub(self.start)? as f32)*f32::from_bits(0x3b5a_740e);
        let ratio=(elapsed/self.duration).min(1.);
        let value=first.slerp(final_pose,ratio);
        value.is_finite().then_some(value)
    }

    /// Same-world-clock remaining seconds (35A648) are subtracted
    /// from the normalized controller 335F38 phase and then routed
    /// through *jump-ctrl* +14 to the visible mid LocoAnimNode +144.
    pub(crate) fn graph_phase(&self,owner:GroundGraphOwner,tick:u64)->Option<super::GroundLeafPhase> {
        if self.owner!=owner || tick<self.last {return None;}
        let dticks=tick.checked_sub(self.start)? as f32;
        let remaining=dticks.mul_add(-f32::from_bits(0x3b5a_740e),self.duration);
        super::GroundLeafPhase::at((1.0-remaining/self.duration).min(1.))
    }

    /// 335FC8 v+14 samples absolute XYZ. 359D30 checks the previous
    /// v+0C/+14 latch. 336250 and 335FC8 set that latch only when
    /// elapsed strictly exceeds the selected duration, not at equality.
    /// Neither result is an acknowledgement from PlayerCollision or
    /// permission to publish an actual world transform.
    pub(crate) fn sample(&mut self,owner:GroundGraphOwner,tick:u64)->Option<(Vec3,bool)> {
        if self.owner!=owner || tick<self.last {return None;}
        let elapsed=(tick.checked_sub(self.start)? as f32)*f32::from_bits(0x3b5a_740e);
        let fraction=(elapsed/self.duration).min(1.);
        let next=self.to-self.from;
        let value=Vec3::new(next.x.mul_add(fraction,self.from.x),
            next.y.mul_add(fraction,self.from.y),next.z.mul_add(fraction,self.from.z));
        let ready_before_sampling=self.finished;
        self.finished|=elapsed>self.duration;
        self.last=tick;
        Some((value,ready_before_sampling))
    }
}

/// Stock 335A40 writes a velocity, not a naked pose. Keep the live
/// host binding and the nonzero native-style body token distinct, since a
/// first hosted birth legitimately has generation zero.
#[cfg(test)]
pub(crate) fn medium_first_body_step(
    offered:super::GroundCollisionBody,live:super::GroundCollisionBody,
    weak:u64,time:f32,wanted:Vec3,
)->Option<(Vec3,Vec3)> {
    if offered!=live || live.id==0 || weak!=live.generation.checked_add(1)?
        || live.contact_offset!=[0.;3] || time!=0.008 || !wanted.is_finite()
    {return None;}
    let root=Vec3::from_array(live.registered_position);
    let delta=wanted-root;
    if !root.is_finite() || !(0.<delta.y && delta.y<=0.04) || delta.length()>0.05 {
        return None;
    }
    // 2DDEA8's reciprocal/refinement yields this exact scalar for the
    // observed .008s frame. 2E1150 produces the scaled displacement,
    // which 2E0EA0 then adds to the already-registered weak body.
    let velocity=delta*time.recip();
    Some((root+velocity*time,velocity))
}

#[test]
fn uc1_medium_body_step_requires_matching_native_style_serial() {
    let body=super::GroundCollisionBody{id:263,generation:0,
        registered_position:[-78.59698486328125,-0.8924612998962402,-11.656375885009766],
        contact_offset:[0.;3]};
    let wanted=Vec3::new(-78.58201599121094,-0.8701450228691101,-11.656375885009766);
    let (root,v)=medium_first_body_step(body,body,1,0.008,wanted).unwrap();
    assert_eq!(root,wanted);
    assert_eq!(v,Vec3::new(1.871108889579773,2.789534568786621,0.));
    assert!(medium_first_body_step(body,body,0,0.008,wanted).is_none());
    assert!(medium_first_body_step(body,body,2,0.008,wanted).is_none());
    assert!(medium_first_body_step(body,super::GroundCollisionBody{
        generation:1,..body
    },2,0.008,wanted).is_none());
}

#[test]
fn uc1_medium_world_transition_uses_distinct_stock_tick_latch() {
    let owner=GroundGraphOwner{selector:0x51c9_26f0,generation:19};
    let from=Vec3::new(-78.5,-0.75,-11.5);
    let to=Vec3::new(-78.,0.5,-11.5);
    let mut clock=MediumTransitionWorldClock::bind(owner,from,to,100).unwrap();
    let first_yaw=glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let target_yaw=glam::Quat::from_xyzw(0.,0.77019125223,0.,0.63781297207);
    let world=clock.orientation_at(owner,103,first_yaw,target_yaw).unwrap();
    assert!(world.abs_diff_eq(glam::Quat::from_xyzw(0.,0.7097532153,0.,0.7044503689),5e-7));
    let delivered=clock.sample(owner,115).unwrap();
    // Installed PPC 335FC8 exact directed source packet, not a
    // recreated gameplay endpoint.
    assert_eq!(delivered,(Vec3::new(-78.4,-0.5,-11.5),false));
    assert_eq!(clock.graph_phase(owner,115).unwrap().routed_word().to_bits(),0x3e4c_cccc);

    let stale=GroundGraphOwner{generation:20,..owner};
    assert_eq!(clock.sample(stale,200),None);
    assert_eq!(clock.sample(owner,175),Some((to,false)));
    assert_eq!(clock.final_knee_command(owner,176,0.),None);
    assert_eq!(clock.sample(owner,176),Some((to,false)));
    let (idle,dual_fade)=clock.final_knee_command(owner,177,0.).unwrap();
    assert_eq!(idle,0xb247_4ef3);
    assert_eq!((dual_fade.primary_span,dual_fade.secondary_span,dual_fade.curve),(0.1,0.2,0));
    assert_eq!(clock.final_knee_command(owner,177,0.2).unwrap().0,0x98cb_dee6);
    assert_eq!(clock.final_knee_command(stale,177,0.),None);
    assert_eq!(clock.final_knee_command(owner,177,f32::NAN),None);
    assert_eq!(clock.sample(owner,177),Some((to,true)));
    assert_eq!(clock.sample(owner,176),None);
    let mut wide=MediumTransitionWorldClock::bind(owner,Vec3::ZERO,Vec3::new(3.5,8.,0.),0).unwrap();
    assert_eq!(wide.sample(owner,75),Some((Vec3::new(1.75,4.,0.),false)));
}

/// The first two Pool16 close leaves share one *local* authored point.
/// This is a key/clock bridge only: the authorized AP/controller must
/// provide the live actor's basis and admit position separately. Do
/// not set the actor origin to the selected lip's Y on Jump start.
#[allow(dead_code)]
pub(crate) struct MediumCloseTrackFit {
    shared_local_point:Vec3,
    tracks:[Vec<(Vec3,Vec3)>;2],
}

#[allow(dead_code)]
impl MediumCloseTrackFit {
    pub(crate) fn read(close:&crate::anim::Clip,mid:&crate::anim::Clip)->Option<Self> {
        let [close,mid]=[close,mid];
        let mut tracks:[Vec<(Vec3,Vec3)>;2]=Default::default();
        let mut shared=None;
        for (slot,(clip,name,frames)) in [
            (close,"idle^jump-onto-1m-close",8),(mid,"jump-onto-1m-close",7)
        ].into_iter().enumerate() {
            if clip.name!=name || clip.frames!=frames || clip.fps!=30. || clip.looping || clip.additive
                || !clip.unsupported.is_empty() || clip.align.len()!=frames || clip.ap_reference.len()!=frames
            {return None;}
            for ((root,root_rot),(ap,ap_rot)) in clip.align.iter().zip(&clip.ap_reference) {
                if !root.is_finite() || !ap.is_finite()
                    || *root_rot!=glam::Quat::IDENTITY || *ap_rot!=glam::Quat::IDENTITY
                {return None;}
                let point=*root+*ap;
                let reference=*shared.get_or_insert(point);
                if !point.abs_diff_eq(reference,2e-5) {return None;}
                tracks[slot].push((*root,*ap));
            }
        }
        if !tracks[0].last()?.0.abs_diff_eq(tracks[1].first()?.0,2e-5) {return None;}
        Some(Self{shared_local_point:shared?,tracks})
    }

    /// Consume actual selected leaf phase, never a wall timer nor a
    /// bind-time frame index. Preserve separate axis and geometry owner
    /// rather than smuggling in a root assignment through an AP proof.
    pub(crate) fn sample(&self,source:u32,phase:super::GroundLeafPhase)->Option<(Vec3,Vec3)> {
        let keys=match source {
            0x8fb6_25f4=>&self.tracks[0],
            0x51c9_26f0=>&self.tracks[1],
            _=>return None,
        };
        let last=keys.len().checked_sub(1)?;
        let key=phase.routed_word()*last as f32;
        let a=(key as usize).min(last);
        let (root,ap)=keys[a];
        let (next_root,next_ap)=keys[(a+1).min(last)];
        let w=key-a as f32;
        let sample=(root.lerp(next_root,w),ap.lerp(next_ap,w));
        (sample.0+sample.1).abs_diff_eq(self.shared_local_point,2e-5).then_some(sample)
    }
}

/// A bound owned by one planted OldPlayer, one live Move incarnation,
/// and that Move's completed base graph. This is not a velocity field
/// and cannot certify a newly loaded character at the same position.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) struct MediumClimbPlant {
    body:GroundCollisionBody,
    base:GroundGraphOwner,
    move_serial:u64,
    speed_upper:f32,
    tick_now:f64,
    duration:f64,
}

#[allow(dead_code)]
impl MediumClimbPlant {
    pub(crate) fn start(body:GroundCollisionBody,base:GroundGraphOwner,move_serial:u64,
        previous_boundary:f32,previous_tick:f64)->Option<Self> {
        if !body.registered_position.into_iter().chain(body.contact_offset).all(f32::is_finite)
            || body.id==0 || base.generation==0 || move_serial==0
            || !previous_boundary.is_finite() || previous_boundary<0.
            || !previous_tick.is_finite()
        {return None;}
        Some(Self{body,base,move_serial,speed_upper:previous_boundary,tick_now:previous_tick,duration:0.})
    }

    /// A caller must prove both original support variants, that no script
    /// or non-ordinary owner can replace the live velocity producer, and
    /// that the actual prior stationary phase completed. Never update on
    /// the Cross frame: that frame has nonzero mapped physical input.
    pub(crate) fn observe(self,idle:&super::NeutralIdle,body:GroundCollisionBody,base:GroundGraphOwner,
        move_serial:u64,tick_now:f64,power:f32,closed_world:bool)->Option<Self> {
        if !closed_world || self.body!=body || self.base!=base || self.move_serial!=move_serial {
            return None;
        }
        let dt=tick_now-self.tick_now;
        if !dt.is_finite() || dt<=0. || dt>0.0334 {return None;}
        let speed_upper=super::GroundSteadyVelocity::neutral_speed_upper_bound(
            idle,base,self.speed_upper,dt as f32,power)?;
        Some(Self{speed_upper,tick_now,duration:self.duration+dt,..self})
    }

    pub(crate) fn for_cross(self,actor:GroundCollisionBody,base:GroundGraphOwner,
        move_serial:u64,tick_now:f64)->Option<(f32,f64)> {
        let dt=tick_now-self.tick_now;
        (self.body==actor && self.base==base && self.move_serial==move_serial
            && self.duration>0. && dt.is_finite() && dt>=0. && dt<=0.0334
            && (0. ..=2.).contains(&self.speed_upper))
            .then_some((self.speed_upper,self.duration))
    }
}

/// The authored pool 17 sphere packet (XYZ; not a substitute for the
/// worker's fourth lane, body enumeration or completion receipt).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ClimbSphere {
    pub(crate) center: Vec3,
    pub(crate) delta: Vec3,
    pub(crate) radius: f32,
    pub(crate) category: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MediumClimbFit {
    pub(crate) projection: Vec3,
    inward:glam::Vec2,
    pub(crate) approach: ClimbSphere,
    pub(crate) support: ClimbSphere,
}

/// 3731A8 AP attachment only; no body write and no claim about the
/// current owner bit. Native flag 1 negates local X and conjugates
/// the entire decoded key quaternion (not reflection by a fixed plane).
#[allow(dead_code)]
pub(crate) fn medium_attach_ap(anchor:(Vec3,glam::Quat),key:(Vec3,glam::Quat),
    mirrored:Option<bool>)->Option<(Vec3,glam::Quat)> {
    let (position,basis)=anchor;
    let (mut translation,mut rotation)=key;
    if !position.is_finite() || !translation.is_finite() || !basis.is_finite()
        || !rotation.is_finite() || (basis.length_squared()-1.).abs()>1.0e-4
        || (rotation.length_squared()-1.).abs()>1.0e-4
    {return None;}
    match mirrored {
        Some(true)=>{
            translation.x= -translation.x;
            rotation=rotation.conjugate();
        }
        Some(false)=>{}
        None if translation.x==0. && rotation==glam::Quat::IDENTITY=>{},
        None=>return None,
    }
    // This exact original first-knee input is pure Y under a yaw-only
    // basis. Preserve its directly sampled invariant world-Y lane
    // instead of introducing a host quaternion multiply's extra ULP.
    if translation.x==0. && translation.z==0. && rotation==glam::Quat::IDENTITY
        && basis.x==0. && basis.z==0.
    {return Some((position-Vec3::Y*translation.y,basis));}
    let world=basis*rotation.conjugate();
    Some((position-world*translation,world))
}

#[test]
fn uc1_medium_ap_uses_original_full_key_conjugation_when_mirrored() {
    let anchor=(Vec3::new(-78.035697937,0.444399386644,-11.656375885),
        glam::Quat::from_xyzw(0.,0.77019125223,0.,0.63781297207));
    let decoded=(Vec3::new(0.125,0.6,0.03125),
        glam::Quat::from_xyzw(0.1,0.2,0.3,0.86_f32.sqrt()));
    assert!(medium_attach_ap(anchor,decoded,None).is_none());
    for (mirrored,position,orientation) in [
        (false,Vec3::new(-77.9955291748,0.0194055140,-11.2155036926),
            glam::Quat::from_xyzw(-0.294838697,0.586683393,-0.114324778,0.745521665)),
        (true,Vec3::new(-78.354072571,0.0409975350,-11.991795540),
            glam::Quat::from_xyzw(0.294838697,0.841808558,0.114324778,0.437445164)),
    ] {
        let (v,q)=medium_attach_ap(anchor,decoded,Some(mirrored)).unwrap();
        assert!(v.abs_diff_eq(position,8e-6),"{v} != {position}");
        assert!(q.abs_diff_eq(orientation,5e-7),"{q:?} != {orientation:?}");
    }
    let invariant=(Vec3::Y*0.5,glam::Quat::IDENTITY);
    assert_eq!(medium_attach_ap(anchor,invariant,None),medium_attach_ap(anchor,invariant,Some(true)));
}

#[cfg(test)]
pub(crate) struct MediumKneeAp {
    pub(crate) first:(Vec3,glam::Quat),
    pub(crate) later:(Vec3,glam::Quat),
    pub(crate) cached_later:(Vec3,glam::Quat),
}

#[cfg(test)]
pub(crate) struct MediumKneeChannels {
    pub(crate) align_delta: Vec3,
    pub(crate) graph_ap: (Vec3, glam::Quat),
}

#[allow(dead_code)]
impl MediumClimbFit {
    /// The +18 Align delta (3717F0→CC018) is clip-local and differs from
    /// the +1C AP target (373728→3731A8). Decode each at the same routed
    /// phase; no fader output, body displacement, or graph advance is implied.
    #[cfg(test)]
    pub(crate) fn idle_knee_channels(&self, clip: &crate::anim::Clip,
        mirror: MediumClimbMirror, from: super::GroundLeafPhase, to: super::GroundLeafPhase,
    ) -> Option<MediumKneeChannels> {
        if mirror.live_after_enter || from.routed_word() > to.routed_word()
            || clip.align.len() != clip.frames
            || clip.align.iter().any(|(p,q)| !p.is_finite() || *q != glam::Quat::IDENTITY)
        { return None; }
        self.idle_knee_ap(clip,mirror)?;
        let sample = |rows: &[(Vec3,glam::Quat)], phase: super::GroundLeafPhase| {
            let last = rows.len()-1;
            let key = phase.routed_word() * last as f32;
            let i = (key as usize).min(last);
            let a = rows[i].0;
            let b = rows[(i+1).min(last)].0;
            // CBD80 decodes the two samples independently before CC018
            // subtracts. In particular never derive one stream from the other.
            let t = key - i as f32;
            Vec3::new((b.x-a.x).mul_add(t,a.x),(b.y-a.y).mul_add(t,a.y),
                (b.z-a.z).mul_add(t,a.z))
        };
        let local_delta = sample(&clip.align,to)-sample(&clip.align,from);
        let local_ap = sample(&clip.ap_reference,to);
        let basis = glam::Quat::from_rotation_y(self.inward.x.atan2(self.inward.y));
        let ap = medium_attach_ap((self.projection,basis),
            (local_ap,glam::Quat::IDENTITY),Some(mirror.live_after_enter))?;
        Some(MediumKneeChannels{align_delta:local_delta,graph_ap:ap})
    }

    /// Distinguish the three original receipts: an invariant start,
    /// live AP-node mirror controlling its pose-relative target, and
    /// Pool16's independently saved mirror used by its world owner.
    /// This does not write a movement endpoint.
    #[cfg(test)]
    pub(crate) fn idle_knee_ap(&self,clip:&crate::anim::Clip,mirror:MediumClimbMirror)
        ->Option<MediumKneeAp> {
        if clip.name!="jump-up-1.5m^ledge-knee" || clip.frames!=9 || clip.fps!=15.
            || clip.looping || clip.additive || !clip.unsupported.is_empty()
            || clip.ap_reference.len()!=clip.frames
            || !clip.ap_reference.iter().all(|(p,q)|p.is_finite() && *q==glam::Quat::IDENTITY)
        {return None;}
        let basis=glam::Quat::from_rotation_y(self.inward.x.atan2(self.inward.y));
        let anchor=(self.projection,basis);
        let first=*clip.ap_reference.first()?;
        let last=*clip.ap_reference.last()?;
        let first_live=medium_attach_ap(anchor,first,Some(mirror.live_after_enter))?;
        let cached_first=medium_attach_ap(anchor,first,Some(mirror.saved_attachment))?;
        if first_live!=cached_first{return None;}
        let later=medium_attach_ap(anchor,last,Some(mirror.live_after_enter))?;
        let cached_later=medium_attach_ap(anchor,last,Some(mirror.saved_attachment))?;
        Some(MediumKneeAp{first:first_live,later,cached_later})
    }

    /// Original 36C130 -> 3731A8 with default apReference and first
    /// sample. In this narrow branch the mounted key is X/Z-neutral
    /// with identity rotation, so the optional mirror bit does not
    /// alter either the orientation or the positional result.
    pub(crate) fn knee_world_endpoint(&self,clip:&crate::anim::Clip)->Option<(Vec3,glam::Quat)> {
        if clip.name!="jump-up-1.5m^ledge-knee" || clip.frames!=9
            || clip.fps!=15. || clip.looping || clip.additive || !clip.unsupported.is_empty() {
            return None;
        }
        let &(translation,rotation)=clip.ap_reference.first()?;
        if translation.x!=0. || translation.z!=0. || !translation.y.is_finite()
            || rotation!=glam::Quat::IDENTITY {return None;}
        // Pool16 builds its selected anchor's rotation from the
        // flattened inward feature normal at 338BDC..338D88.
        let basis=glam::Quat::from_rotation_y(self.inward.x.atan2(self.inward.y));
        medium_attach_ap((self.projection,basis),(translation,rotation),None)
    }

    /// Interior-only subset of 338B38 → 3376D0: Pool 16's first cast
    /// ends along the feature normal, not opposite the aim (Pool 17),
    /// and its next cast is the separate retained-feature support.
    pub(crate) fn interior(actor: Vec3, forward: Vec3, edge: &crate::collision::Edge) -> Option<Self> {
        let projection = ShortClimbFit::interior_projection(actor, forward, edge)?;
        let witness = ShortClimbFit::fixed_feature_witness(actor, edge)?;
        let center = actor + Vec3::Y;
        let inward=(-edge.n1).xz().try_normalize()?;
        Some(Self {
            projection,inward,
            approach: ClimbSphere {
                center,
                delta: projection + edge.n1 * 0.3 - center,
                radius: 0.2,
                category: 0x0f92,
            },
            support: ShortClimbFit::ground_clearance(witness, edge.n1)?,
        })
    }

    /// The accepted geometric score in 3376D0 -> 338FD4 is 3D distance
    /// to the proposed alignment, minus 5 times forward/XZ alignment.
    /// It is not the shape's collision fraction or the nearest feature
    /// endpoint. The strict smaller-value arbiter is 336794..7A0.
    pub(crate) fn rank(self,actor:Vec3,heading:Vec3)->Option<f32> {
        if !actor.is_finite() || !heading.is_normalized() || heading.y!=0.
            || !(1.2..=2.5).contains(&(self.projection.y-actor.y)) {return None;}
        let offset=self.projection-actor;
        let planar=offset.xz();
        if planar.length()>2.5 {return None;}
        let alignment=heading.xz().dot(planar.try_normalize()?);
        Some(alignment.mul_add(-5.,offset.length()))
    }

    /// Best possible score from any point on a stock competitor's span,
    /// not a guessed selection. For the relevant static FEATURE_DB_2
    /// paths, 300AB0's clamped interpolation and 35CFE0/35D038's
    /// inward endpoint alternatives stay on that segment. The best
    /// forward angle may be evaluated independently of closest 3D
    /// distance because subtracting it makes the bound optimistic.
    pub(crate) fn optimistic_rival_rank(actor:Vec3,heading:Vec3,
        edge:&crate::collision::Edge)->Option<f64> {
        if !actor.is_finite() || !heading.is_normalized() || heading.y!=0.
            || !edge.p0.is_finite() || !edge.p1.is_finite() {return None;}
        let actor=actor.as_dvec3();
        let a=edge.p0.as_dvec3()-actor;
        let b=edge.p1.as_dvec3()-actor;
        // No interpolated point can enter the stock inclusive height
        // band. Keep borderline endpoints to absorb VMX rounding.
        if a.y.max(b.y)<1.199 || a.y.min(b.y)>2.501 {
            return Some(f64::INFINITY);
        }
        let d=b-a;
        let t=if d.length_squared()>0. {(-a.dot(d)/d.length_squared()).clamp(0.,1.)} else {0.};
        let distance=(a+d*t).length();
        let basis=heading.as_dvec3().xz().try_normalize()?;
        let lateral=glam::DVec2::new(-basis.y,basis.x);
        let [a,b]=[a.xz(),b.xz()];
        let la=a.dot(lateral);
        let lb=b.dot(lateral);
        let fa=a.dot(basis);
        let fb=b.dot(basis);
        // On one positive-forward, same-side segment the slope seen
        // from actor is a weighted average of the endpoint slopes.
        // Unresolved classifications instead get ideal alignment.
        let max_dot=if la*lb>0. && fa>0. && fb>0. {
            (fa/a.length()).max(fb/b.length()).clamp(0.,1.)
        } else {1.};
        Some(distance-5.*max_dot)
    }

    /// 1FC360..388 maps the exact −1 miss to 10.25 rather than denying;
    /// a real return from the worker is in [0,1]. Actor ownership, actual
    /// query admission, and the original 1.2–2.5m height fence are separate.
    pub(crate) fn support_clearance(native_fraction: f32) -> Option<f32> {
        match native_fraction {
            -1. => Some(10.25),
            t if (0. ..=1.).contains(&t) => Some(t.mul_add(10.,0.25)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ShortClimbFit {
    pub(crate) projection: Vec3,
    pub(crate) approach: ClimbSphere,
    pub(crate) clear_above: ClimbSphere,
}

#[allow(dead_code)]
impl ShortClimbFit {
    /// Narrow 33BF50/35CB10 geometry for an interior feature projection.
    /// Deliberately does not handle native endpoint/linked-feature
    /// alternatives or treat these packets as a successful query.
    pub(crate) fn interior(actor: Vec3, forward: Vec3, edge: &crate::collision::Edge) -> Option<Self> {
        let projection = Self::interior_projection(actor, forward, edge)?;
        let outside = projection - forward * 0.3;
        let from = actor + Vec3::Y;
        Some(Self {
            projection,
            approach: ClimbSphere {
                center: from, delta: outside - from, radius: 0.2, category: 0x0f92,
            },
            clear_above: ClimbSphere {
                center: outside + Vec3::Y * 0.5, delta: forward * 0.6, radius: 0.2, category: 0x0f92,
            },
        })
    }

    fn interior_projection(actor: Vec3, forward: Vec3, edge: &crate::collision::Edge) -> Option<Vec3> {
        if !actor.is_finite() || !forward.is_normalized() || forward.y != 0.
            || !edge.p0.is_finite() || !edge.p1.is_finite() || !edge.n1.is_normalized()
            || edge.flags & 2 == 0 || edge.n1.dot(forward) > -0.1
        {
            return None;
        }
        let tangent = Vec3::new(-forward.z, 0., forward.x);
        let axis = edge.p1 - edge.p0;
        let span = tangent.dot(axis);
        if !span.is_finite() || span.abs() <= 0.001 { return None; }
        let t = tangent.dot(actor - edge.p0) / span;
        if !(0. < t && t < 1.) { return None; }
        Some(edge.p0 + axis * t)
    }

    /// 1FD1F8/1FD344 stores a clamped XZ projection as the static
    /// feature record's XYZ witness. It is not the aim-normal projection
    /// used by 35CB10 for the first two packets.
    pub(crate) fn fixed_feature_witness(position: Vec3, edge: &crate::collision::Edge) -> Option<Vec3> {
        if !position.is_finite() || !edge.p0.is_finite() || !edge.p1.is_finite() {
            return None;
        }
        let side = edge.p1 - edge.p0;
        let horizontal = Vec3::new(side.x, 0., side.z);
        let span = horizontal.length_squared();
        if !span.is_finite() || span <= 0. { return None; }
        let t = (horizontal.dot(position - edge.p0) / span).clamp(0., 1.);
        Some(edge.p0 + side * t)
    }

    /// 33C8D4–FC checks the *aim-normal* action projection relative to
    /// the actor, with inclusive stock bounds after support and fit.
    pub(crate) fn within_height(&self, same_actor:Vec3)->bool {
        same_actor.is_finite() && (0.4..=1.3).contains(&(self.projection.y - same_actor.y))
    }

    /// 1FC1C8 takes the selected feature record's separate, retained
    /// world witness (+16). Do not replace it with the contact projection.
    pub(crate) fn ground_clearance(feature_witness: Vec3, outward: Vec3) -> Option<ClimbSphere> {
        if !feature_witness.is_finite() || !outward.is_normalized() { return None; }
        Some(ClimbSphere {
            center: feature_witness + outward * 0.2,
            delta: outward * 2. - Vec3::Y * 10.,
            radius: 0.16, category: 0x0f12,
        })
    }
}

#[test]
fn uc1_short_climb_two_fit_packets_preserve_original_angular_projection() {
    let edge = crate::collision::Edge {
        p0: Vec3::new(-78.051956, 0.42472178, -11.768267),
        p1: Vec3::new(-78.0295, 0.45190123, -11.613719),
        n0: Vec3::new(-0.26581162, 0.95530325, -0.1293827),
        n1: Vec3::new(-0.982476, 0., 0.1863892),
        prev: Some(14), next: Some(16), flags: 0x8006,
    };
    let root = Vec3::new(-78.43674,-0.8946289,-11.684053);
    for (aim, end, clear) in [
        (Vec3::X, Vec3::new(-78.33972, 0.4395319, -11.684053), Vec3::new(0.5999985, 0., 0.)),
        (Vec3::new(0.99619470, 0., 0.08715574),
            Vec3::new(-78.333465, 0.44571912, -11.675018),
            Vec3::new(0.5977173, 0., 0.05229378)),
    ] {
        let fit=ShortClimbFit::interior(root,aim,&edge).unwrap();
        assert!(fit.approach.center.abs_diff_eq(root + Vec3::Y, 1e-6));
        assert!((fit.approach.center + fit.approach.delta).abs_diff_eq(end, 2e-5));
        assert!(fit.clear_above.center.abs_diff_eq(end + Vec3::Y * 0.5, 2e-5));
        assert!(fit.clear_above.delta.abs_diff_eq(clear, 2e-5));
        assert_eq!((fit.approach.radius, fit.approach.category), (0.2,0x0f92));
        assert_eq!((fit.clear_above.radius, fit.clear_above.category), (0.2,0x0f92));
    }
    // The original 10° path enters its endpoint-specific construction;
    // the interior-only model cannot certify that candidate.
    assert!(ShortClimbFit::interior(root,Vec3::new(0.98480775,0.,0.17364818),&edge).is_none());
    assert!(ShortClimbFit::interior(root,Vec3::NEG_X,&edge).is_none());
    assert!(ShortClimbFit::interior(root,Vec3::Z,&edge).is_none());
    assert!(ShortClimbFit::interior(root + Vec3::Z,Vec3::X,&edge).is_none());
    assert!(ShortClimbFit::interior(root,Vec3::X,&crate::collision::Edge {flags:0x8024,..edge}).is_none());
    let fit=ShortClimbFit::interior(root,Vec3::X,&edge).unwrap();
    assert!(!fit.within_height(root),"stock pool17 rejects the mounted route's 1.33416m");
    assert!(fit.within_height(root+Vec3::Y * 0.035));
    let witness=ShortClimbFit::fixed_feature_witness(root,&edge).unwrap();
    assert!(witness.abs_diff_eq(Vec3::new(-78.047928,0.42959768,-11.74054),2e-5));
    assert!(!witness.abs_diff_eq(fit.projection,0.01));
    let down=ShortClimbFit::ground_clearance(witness,edge.n1).unwrap();
    assert!(down.center.abs_diff_eq(Vec3::new(-78.24442,0.42959768,-11.703262),2e-5));
    assert!(down.delta.abs_diff_eq(Vec3::new(-1.964952,-10.,0.37277839),1e-6));
    assert_eq!((down.radius,down.category),(0.16,0x0f12));
}


#[test]
#[ignore = "requires original UC1 clear executable and mounted GRAF"]
fn uc1_retail_pool17_short_climb_binds_all_authored_graph_leaves() -> Result<()> {
    use anyhow::Context;
    let main = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root = main.ancestors().nth(4).context("installed UC1 root")?;
    let elf = std::fs::read(root.join("PS3_GAME/USRDIR/EBOOT.elf"))?;
    for (a, expected) in [
        (0x3369e0,0x38a0_0011), (0x3369ec,0x4802_31e5), (0x336a04,0x901d_0000),
        (0x341e44,0x8148_0080), (0x341eb0,0xff8d_0000), (0x341eb4,0x419d_000c),
        (0x342058,0x6000_75eb), (0x342060,0x901c_00fc),
        (0x33c768,0x3800_0f92), (0x33c790,0x4bfc_4d71), (0x33c798,0xff81_f000),
        (0x79a4f0,0x100a_a198), (0x79a580,2_f32.to_bits()),
    ] {
        assert_eq!(super::word(&elf, a - 0x10000)?, expected, "retail pool 17 {a:x}");
    }
    assert_eq!(super::word(&elf, 0x86a1a4)?, 0x007b_b180);
    assert_eq!(super::word(&elf, 0x7bb180 - 0x10000)?, 0x0034_1d88);
    let graph = ShortClimbGraph::read(&std::fs::read(root.join(super::PATH))?)?;
    assert_eq!(graph.idle, graph.run);
    assert_eq!(graph.contact, "climb-onto-1m");
    assert_eq!(graph.exit_idle, "climb-onto-1m^idle");
    assert_eq!(graph.exit_run, "climb-onto-1m^run");
    assert_eq!(graph.into_contact[0], graph.into_contact[1]);
    assert_eq!(ShortClimbGraph::entry_selector(2.), Some(sid("*idle-climb-short-close*")));
    assert_eq!(ShortClimbGraph::entry_selector(f32::from_bits(2_f32.to_bits()+1)),
        Some(sid("*run-climb-short-close*")));
    assert_eq!(ShortClimbGraph::entry_selector(f32::NAN), None);
    Ok(())
}


#[test]
fn uc1_medium_climb_uses_outward_approach_and_signed_stock_support() {
    let edge = crate::collision::Edge {
        p0: Vec3::new(-78.051956, 0.42472178, -11.768267),
        p1: Vec3::new(-78.0295, 0.45190123, -11.613719),
        n0: Vec3::new(-0.26581162, 0.95530325, -0.1293827),
        n1: Vec3::new(-0.982476, 0., 0.1863892),
        prev: Some(14), next: Some(16), flags: 0x8006,
    };
    let actor = Vec3::new(-78.43674, -0.8946289, -11.684053);
    // BCAS20024 original 33CC14 packet with installed A0 feature row 15.
    for (aim, delta) in [
        (Vec3::X, Vec3::new(0.10227203,0.33416077,0.055916786)),
        (Vec3::new(0.99619470,0.,0.08715574),Vec3::new(0.10738373,0.34034804,0.09109879)),
    ] {
        let medium = MediumClimbFit::interior(actor,aim,&edge).unwrap();
        let short = ShortClimbFit::interior(actor,aim,&edge).unwrap();
        assert_eq!(medium.approach.center,short.approach.center);
        assert!(medium.approach.delta.abs_diff_eq(delta,2e-5));
        assert!(!medium.approach.delta.abs_diff_eq(short.approach.delta,0.01));
        assert_eq!((medium.approach.radius,medium.approach.category),(0.2,0x0f92));
        assert!(medium.support.center.abs_diff_eq(Vec3::new(-78.24442,0.42959768,-11.703262),2e-5));
        assert!(medium.support.delta.abs_diff_eq(Vec3::new(-1.964952,-10.,0.37277839),1e-6));
        assert_eq!((medium.support.radius,medium.support.category),(0.16,0x0f12));
        for (fraction, expected) in [(-1.,true),(0.0849,false),(0.0851,true)] {
            assert_eq!(MediumClimbGraph::meets_height_and_support(actor.y,medium.projection.y,
                MediumClimbFit::support_clearance(fraction).unwrap()),expected);
        }
    }
    assert!(MediumClimbFit::interior(actor,Vec3::NEG_X,&edge).is_none());
    assert!(MediumClimbFit::support_clearance(-0.5).is_none());
    assert!(MediumClimbFit::support_clearance(f32::NAN).is_none());
}

#[test]
#[ignore = "requires original BCAS20024 program and mounted GRAF"]
fn uc1_retail_medium_climb_entry_uses_owned_collision_speed_and_pending_selector() -> Result<()> {
    use anyhow::Context;
    let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root=main.ancestors().nth(4).context("installed UC1 root")?;
    let elf=std::fs::read(root.join("PS3_GAME/USRDIR/EBOOT.elf"))?;
    for (at,word) in [
        (0x335c50,0x7c60_41ce),(0x335c5c,0x7c40_41ce),
        (0x35a5a4,0x8149_0038),(0x35a5b8,0x4e80_0421),
        (0x343038,0xff8d_0000),(0x34303c,0x409c_0304),
        (0x343080,0x8169_0080),(0x343084,0x396b_0010),(0x3430dc,0xff8d_0000),
        (0x343154,0x3800_ffff),(0x343158,0xd00b_000c),(0x343168,0x936b_0004),
        (0x342f38,0x4bf7_4839),(0x342f40,0x6864_0001),(0x342f50,0x4bf7_46f1),
        (0x343268,0x4bdb_5651),(0x343288,0x9019_00fc),(0x343298,0x4bf7_44d9),
        (0x3432a4,0x9879_00f1),(0x35a580,0x6864_0001),(0x35a58c,0x4bf5_d0b5),
        (0x35d124,0x2f80_0001),(0x35b038,0x8169_0058),
        (0x343548,0x92e9_001c),(0x343568,0x4bdb_5351),
        (0x79a580,2_f32.to_bits()),(0x79a5b8,1.5_f32.to_bits()),
        (0x79a7f8,0x3e19_999a),
    ] {assert_eq!(super::word(&elf,at-0x10000)?,word,"BCAS20024 pool16 0x{at:x}");}
    let graph=MediumClimbGraph::read(&std::fs::read(root.join(super::PATH))?)?;
    // A real source selector test with controlled inputs, not a live
    // body-speed receipt. Current pose position is not reused in the
    // original's selected-distance path.
    let selected=GroundCollisionBody{id:42,generation:0,registered_position:[0.;3],contact_offset:[0.;3]};
    let current=GroundCollisionBody{registered_position:[16.,0.,0.],..selected};
    for (point,velocity,expected,leaf,next) in [
        (Vec3::new(1.,2.,0.),Vec3::Y*2.,0x8fb6_25f4,"idle^jump-onto-1m-close",0x51c9_26f0),
        (Vec3::new(1.,2.,0.),Vec3::Y*2.125,0xcf87_200a,"run^jump-onto-1m-close",0x51c9_26f0),
        (Vec3::new(1.5,2.,0.),Vec3::Y*2.,0xc18b_26d9,"idle^jump-onto-1m",0x6d34_f432),
        (Vec3::new(1.5,2.,0.),Vec3::Y*2.125,0xb86d_6a85,"run^jump-onto-1m",0x6d34_f432),
    ] {
        let (receipt,clip,offer)=graph.begin_payload(selected,current,point,velocity)
            .context("real Pool16 entry selector")?;
        assert_eq!((receipt.selector,clip,receipt.next_selector),(expected,leaf,next));
        assert_eq!((receipt.selector_previous,receipt.secondary_fade_span,receipt.primary_fade_span),(-1,-1.,0.15));
        assert_eq!(offer.candidate(0.899),None);
        assert_eq!(offer.candidate(0.9),Some(next));
    }
    let stale=GroundCollisionBody{generation:1,..current};
    assert!(graph.begin_payload(selected,stale,Vec3::X,Vec3::ZERO).is_none());
    assert!(graph.begin_payload(selected,current,Vec3::X,Vec3::splat(f32::NAN)).is_none());
    Ok(())
}
