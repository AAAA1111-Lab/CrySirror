// SPDX-License-Identifier: MPL-2.0
//! Original BCAS20024 raised pickup graph, independent of pickup selection
//! and inventory consumption. The grant clock and exit graph are separate.
use super::{GroundClipClock,GroundGraphOwner,GroundHandoff,GroundLeafPlayback,
    GroundLeafSample,GroundTransitionFade,GroundTransitionPhase,PlayerGraph,sid};
use anyhow::{Result,ensure};

#[derive(Clone)]
pub(crate) struct RaisedPickup {
    clip:String,
    threshold:f32,
    exit_idle:GroundHandoff,
}

pub(crate) struct RaisedPickupPlayback {
    owner:GroundGraphOwner,
    leaf:GroundLeafPlayback,
    fade:GroundTransitionPhase,
    threshold:f32,
    ticks:f32,
}

impl RaisedPickup {
    pub(crate) const NAME:&'static str="*idle-pick-up-1m*";

    pub(crate) fn read(bytes:&[u8])->Result<Self> {
        let g=PlayerGraph::read(bytes)?;
        // Native 2CB9E8 registers base node fifteen group0. The active
        // pickup graph feeds its +14 current and +10 threshold independently.
        let base=g.export("*player-base*")?;
        let base_nodes=g.ptr(base+8)?;
        let pickup=base_nodes+15*24;
        ensure!(g.word(base)?>15 && pickup+24<=g.ptr(base+12)?
            && g.word(pickup)?==0x1ce5_6190
            && g.name(pickup+8)?=="*pickup-ctrl*"
            && g.word(pickup+12)?==sid("*pickup-ctrl*"),"missing original UC1 pickup controller");
        let state=g.state(Self::NAME,"pick-up")?;
        let nodes=g.ptr(state+8)?;
        let edges=g.ptr(state+12)?;
        let constants=g.ptr(state+16)?;
        let parameters=g.ptr(state+20)?;
        ensure!(g.word(state)?==5 && g.word(state+4)?==0x0003_000b
            && nodes+5*24<=edges && edges+3*12<=constants
            && constants+11*8<=parameters,"invalid original raised pickup records");
        let leaf=nodes+48;
        ensure!(g.word(leaf)?==sid("LocoAnimNode") && g.name(leaf+8)?=="motiontree"
            && g.word(leaf+12)?==sid("motiontree")
            && g.word(leaf+16)?==0x000b_52e7,"unexpected UC1 pickup clock node");
        let clip=g.name(parameters+11*4)?;
        ensure!(clip=="pickup-1m","wrong original raised pickup clip");
        let mut tick_edges=0;
        for i in 0..3 {
            let a=edges+i*12;
            let pair=g.word(a)?;
            if pair&0xffff==15 {
                ensure!(pair==0x0002_000f && g.word(a+4)?==0x0100_0301
                    && g.word(a+8)?==0x0001_0100,"unexpected UC1 pickup ticks wire");
                tick_edges+=1;
            }
        }
        ensure!(tick_edges==1,"missing or duplicate UC1 pickup ticks wire");
        let mut threshold=None;
        for i in 0..11 {
            let a=constants+i*8;
            let key=g.word(a)?;
            if key>>16==15 && g.word(a+4)?==0x0100_0000 {
                let k=(key&0xffff) as usize;
                ensure!(k<11 && threshold.replace(g.word(parameters+4*k)?).is_none(),
                    "ambiguous original pickup threshold");
            }
        }
        ensure!(threshold==Some(7.0_f32.to_bits()),"unexpected raised pickup threshold");
        let exit=nodes+96;
        ensure!(g.word(exit)?==0x82eb_1db2 && g.name(exit+8)?=="trans2"
            && g.word(exit+16)?==0x0025_11bc,"missing original pickup idle successor");
        let exit_idle=GroundHandoff::read(&g,parameters+37*4)?;
        ensure!(exit_idle.target_selector==sid("*idle*") && exit_idle.active_range==[0.8,1.0e8]
            && exit_idle.flags==0
            && exit_idle.fade==(GroundTransitionFade{primary_span:0.2,secondary_span:-1.,curve:0}),
            "unexpected original pickup idle envelope");
        Ok(Self {clip:clip.into(),threshold:7.,exit_idle})
    }

    pub(crate) fn clip(&self)->&str{&self.clip}

    /// 2CC580/88 passes .2, −1 in the original raised entry request;
    /// 37... then advances its own finite live motiontree, not a wall timer.
    pub(crate) fn bind(&self,owner:GroundGraphOwner,clock:GroundClipClock)->Option<RaisedPickupPlayback> {
        let GroundClipClock{frames,fps,looping}=clock;
        if owner.selector!=sid(Self::NAME) || owner.generation==0
            || frames!=9 || fps!=15. || looping {return None;}
        Some(RaisedPickupPlayback {
            owner,leaf:GroundLeafPlayback::from_clip(frames,fps,looping,-1.,0.,1.)?,
            fade:(GroundTransitionFade{primary_span:0.2,secondary_span:-1.,curve:0}).start()?,
            threshold:self.threshold,ticks:((frames-1) as f32*(30./fps)).trunc(),
        })
    }

    /// Exit depends on the live graph's explicit idle request, not the
    /// grant threshold or mere acquisition of the selected item.
    pub(crate) fn idle_offer(&self,owner:GroundGraphOwner,leaf:GroundLeafSample,
        requested:Option<u32>)->Option<GroundTransitionPhase>{
        if owner.selector!=sid(Self::NAME) || owner.generation==0 {return None;}
        self.exit_idle.offer(owner,leaf.after)?
            .commit(owner,requested,|id|id==sid("*idle*")).map(|(_,fade)|fade)
    }
}

impl RaisedPickupPlayback {
    pub(crate) fn frame(&mut self,owner:GroundGraphOwner,dt:f32)
        -> Option<(GroundLeafSample,f32,f32)>
    {
        if self.owner!=owner || !(0. ..=0.1).contains(&dt){return None;}
        let sample=self.leaf.tick(dt,None)?;
        let [mix,_]=self.fade.tick(dt)?;
        Some((sample,mix,sample.after.routed_word()*self.ticks))
    }
    pub(crate) fn threshold(&self)->f32{self.threshold}
}

#[test]
#[ignore="requires installed original UC1 GRAF"]
fn uc1_retail_raised_pickup_graph_clock_and_requested_idle_are_separate()->Result<()> {
    let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").unwrap());
    let bytes=std::fs::read(main.ancestors().nth(4).unwrap().join(super::PATH))?;
    let bank=RaisedPickup::read(&bytes)?;
    assert_eq!(bank.clip(),"pickup-1m");
    let owner=GroundGraphOwner{selector:sid(RaisedPickup::NAME),generation:81};
    let stale=GroundGraphOwner{generation:82,..owner};
    let time=GroundClipClock{frames:9,fps:15.,looping:false};
    let mut play=bank.bind(owner,time).unwrap();
    assert_eq!(play.threshold(),7.);
    assert!(play.frame(stale,0.016).is_none());
    assert!(bank.bind(owner,GroundClipClock{fps:30.,..time}).is_none());
    let mut passed_at=None;
    let mut exit_at=None;
    for i in 0..40 {
        let (sample,fade,ticks)=play.frame(owner,if i==0{0.}else{1./60.}).unwrap();
        assert!(bank.idle_offer(owner,sample,None).is_none());
        if ticks>=play.threshold() && passed_at.is_none(){passed_at=Some(i); assert_eq!(fade,1.);}
        if bank.idle_offer(owner,sample,Some(sid("*idle*"))).is_some(){exit_at=Some(i);break;}
    }
    assert!(passed_at.is_some() && exit_at>passed_at,"grant phase precedes the outgoing idle offer");
    Ok(())
}

/// Exact 2CC65C low original idle pickup. Sharing the clock type with
/// raised does not share its leaf length or its request-only .2s exit.
#[allow(dead_code)]
pub(crate) struct LowPickup {
    clip: String,
    exit_idle: GroundHandoff,
    exit_run: GroundHandoff,
    exit_loop: GroundHandoff,
}
#[allow(dead_code)]
impl LowPickup {
    pub(crate) const NAME: &'static str = "*idle-pick-up*";

    pub(crate) fn read(bytes: &[u8]) -> Result<Self> {
        let g = PlayerGraph::read(bytes)?;
        let base = g.export("*player-base*")?;
        let pickup = g.ptr(base + 8)? + 15 * 24;
        ensure!(g.word(base)? > 15 && pickup + 24 <= g.ptr(base + 12)?
            && g.word(pickup)? == 0x1ce5_6190 && g.name(pickup + 8)? == "*pickup-ctrl*"
            && g.word(pickup + 12)? == sid("*pickup-ctrl*"),"missing original low pickup receiver");
        let state = g.state(Self::NAME, "pick-up")?;
        let (nodes, edges, constants, parameters) = (g.ptr(state + 8)?,g.ptr(state + 12)?,
            g.ptr(state + 16)?,g.ptr(state + 20)?);
        ensure!(g.word(state)? == 6 && g.word(state+4)? == 0x0004_000b
            && nodes + 6*24 <= edges && edges + 4*12 <= constants
            && constants + 11*8 <= parameters,"invalid original low pickup rows");
        let leaf=nodes+2*24;
        ensure!(g.word(leaf)? == sid("LocoAnimNode") && g.name(leaf+8)? == "motiontree"
            && g.word(leaf+12)? == sid("motiontree") && g.word(leaf+16)? == 0x000b_52e7,
            "invalid original low pickup clock");
        let clip=g.name(parameters+11*4)?;
        ensure!(clip=="idle^pick-up","wrong original low pickup leaf");
        for (i,(dst,wire,ports)) in [(5,0x0101_0303,0x100),(15,0x0100_0301,0x1_0100),
            (4,0x0101_0303,0x100),(3,0x0101_0303,0x100)].into_iter().enumerate()
        {
            let e=edges+i*12;
            ensure!([g.word(e)?,g.word(e+4)?,g.word(e+8)?]==[0x0002_0000|dst,wire,ports],
                "changed original low pickup edge {i}");
        }
        let mut threshold=None;
        for i in 0..11 {
            let a=constants+i*8;
            let key=g.word(a)?;
            if key>>16==15 && g.word(a+4)?==0x0100_0000 {
                let k=(key&0xffff) as usize;
                ensure!(k<11 && threshold.replace(g.word(parameters+4*k)?).is_none(),"ambiguous low threshold");
            }
        }
        ensure!(threshold==Some(7.0_f32.to_bits()),"incorrect original low threshold");
        let transitions=[(3,"trans2",0x000c_11bc,12),(4,"trans3",0x0025_11bc,37),(5,"trans1",0x003e_11bc,62)];
        let mut slots=Vec::with_capacity(3);
        for (row,name,hdr,param) in transitions {
            let node=nodes+row*24;
            ensure!(g.word(node)?==0x82eb_1db2 && g.name(node+8)?==name
                && g.word(node+16)?==hdr && g.word(node+20)?==0xffff_0000,
                "unexpected original low pickup successor {row}");
            slots.push(GroundHandoff::read(&g,parameters+4*param)?);
        }
        let [exit_run,exit_idle,exit_loop]:[GroundHandoff;3] =
            slots.try_into().ok().expect("three known stock transition rows");
        for (value,target,start,span,flags,curve) in [
            (exit_run,"*pick-up^run*",0.8,0.4,0,0),
            (exit_idle,"*idle*",0.8,0.8,0,1),
            (exit_loop,"*pick-up-loop*",1.,0.,1,0),
        ]{
            ensure!(value.target_selector==sid(target) && value.active_range==[start,1.0e8]
                && value.flags==flags && value.fade==GroundTransitionFade{primary_span:span,secondary_span:-1.,curve},
                "wrong original low pickup handoff to {target}");
        }
        Ok(Self{clip:clip.into(),exit_idle,exit_run,exit_loop})
    }

    pub(crate) fn clip(&self)->&str{&self.clip}

    pub(crate) fn bind(&self,owner:GroundGraphOwner,clock:GroundClipClock)->Option<RaisedPickupPlayback>{
        let GroundClipClock{frames,fps,looping}=clock;
        if owner.selector!=sid(Self::NAME) || owner.generation==0 || frames!=6 || fps!=15. || looping{
            return None;
        }
        Some(RaisedPickupPlayback{
            owner,
            leaf:GroundLeafPlayback::from_clip(frames,fps,looping,-1.,0.,1.)?,
            fade:(GroundTransitionFade{primary_span:0.2,secondary_span:-1.,curve:0}).start()?,
            threshold:7.,
            ticks:((frames-1) as f32*(30./fps)).trunc(),
        })
    }

    /// The idle offer explicitly requires an original idle request. The
    /// separately authored automatic Loop is not evidence of a return to idle.
    pub(crate) fn stationary_idle_offer(&self,owner:GroundGraphOwner,leaf:GroundLeafSample,
        requested:Option<u32>)->Option<GroundTransitionPhase>
    {
        if owner.selector!=sid(Self::NAME) || owner.generation==0
            || requested!=Some(sid("*idle*"))
            || self.exit_run.target_selector==sid("*idle*") || self.exit_loop.target_selector==sid("*idle*")
        {return None;}
        self.exit_idle.offer(owner,leaf.after)?
            .commit(owner,requested,|id|id==sid("*idle*")).map(|(_,fade)|fade)
    }
}

#[test]
#[ignore="requires installed original UC1 low pickup GRAF"]
fn uc1_retail_low_pickup_uses_its_six_frame_receiver_and_requested_idle_fade()->Result<()> {
    let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").unwrap());
    let bytes=std::fs::read(main.ancestors().nth(4).unwrap().join(super::PATH))?;
    let graph=LowPickup::read(&bytes)?;
    assert_eq!(graph.clip(),"idle^pick-up");
    let owner=GroundGraphOwner{selector:sid(LowPickup::NAME),generation:81};
    let stale=GroundGraphOwner{generation:82,..owner};
    let clock=GroundClipClock{frames:6,fps:15.,looping:false};
    let mut live=graph.bind(owner,clock).expect("low graph clock");
    assert!(graph.bind(owner,GroundClipClock{frames:9,..clock}).is_none());
    assert!(live.frame(stale,0.016).is_none());
    let mut grant_at=None;
    for i in 0..40 {
        let (pose,_,ticks)=live.frame(owner,if i==0{0.}else{1./60.}).unwrap();
        if ticks>=live.threshold() && grant_at.is_none(){grant_at=Some(i);}
        assert!(graph.stationary_idle_offer(owner,pose,None).is_none());
        if let Some(mut fade)=graph.stationary_idle_offer(owner,pose,Some(sid("*idle*"))) {
            assert!(i>grant_at.expect("pickup callback before idle"));
            assert!(graph.stationary_idle_offer(owner,pose,Some(sid("*pick-up^run*"))).is_none());
            assert!((fade.tick(0.1).unwrap()[0]-0.09455872).abs()<1.0e-6);
            return Ok(());
        }
    }
    panic!("original low pickup did not offer its explicitly requested idle");
}
