// SPDX-License-Identifier: MPL-2.0
//! Own a narrow original raised ground pickup and its return to idle.
//! Selection, actual graph phase, one-shot receiver, and poses stay separate.
use super::{LevelSpawnPlayer,Stage,Uc1GroundIdleReturn,sid,uc1_jungle_pickup_grant as grant,uc1_jungle_pickup_mount::SlotFourStock};
use crate::{anim::Clip,uc1_player_graph::{GroundClipClock,GroundGraphOwner,NeutralIdle,
    RaisedPickup,RaisedPickupPlayback}};
use crysirror_scene::components::{AnimationLayer,AnimationState};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct ReachAction {
    pending:Option<Pending>,
    active:Option<Active>,
    generation:u64,
    consumed:Vec<grant::Item>,
}
#[derive(Clone,Copy)]
struct Pending {
    actor:LevelSpawnPlayer,
    item:grant::Item,
    source:GroundGraphOwner,
    move_action:u64,
}
struct Active {
    posted:grant::Receiver,
    selected:GroundGraphOwner,
    clip:RaisedPickupPlayback,
    await_grant:Option<grant::RaisedGrant>,
    prior:AnimationState,
    committed:Option<grant::Receipt>,
    exit:Option<Uc1GroundIdleReturn>,
}

pub(super) struct FrameResult {
    pub(super) visual:AnimationState,
    pub(super) grant:Option<grant::Receipt>,
    /// This is the completed idle graph fade, not when the original
    /// 2CC42C queued Move (that posts at the successful earlier event).
    pub(super) returned:bool,
}

impl ReachAction {
    pub(super) fn reset(&mut self){self.cancel();self.consumed.clear();}
    pub(super) fn cancel(&mut self){self.pending=None;self.active=None;}
    pub(super) fn consumed(&self,stage:&Stage,name:u32)->bool{
        self.consumed.iter().any(|&item|item.name==name && item.is_retained_hidden(stage))
    }

    /// 2C2980 approach: the same native WeaponPickup sends 56CED40D
    /// and a completed Move phase offers 77ADC34F at priority 4.
    pub(super) fn offer(&mut self,actor:LevelSpawnPlayer,item:grant::Item,
        old_move:u64,source:GroundGraphOwner)->bool{
        if old_move==0 || source.selector!=sid("*idle*") || self.pending.is_some()
            || self.active.is_some() {return false;}
        self.pending=Some(Pending{actor,item,source,move_action:old_move});
        true
    }

    pub(super) fn pending(&self)->bool{self.pending.is_some()}
    pub(super) fn active(&self)->bool{self.active.is_some()}

    /// Receives the separate process promotion on the next ordinary tick,
    /// then binds the original graph pose. No grant on offer or promotion.
    pub(super) fn begin(&mut self,stage:&Stage,old_owner:LevelSpawnPlayer,
        old_move:u64,source:GroundGraphOwner,bank:&RaisedPickup,clip:&Clip,
        prior:AnimationState,source_library:&str,idle:&NeutralIdle)->Option<u64>{
        let pending=self.pending.take()?;
        if pending.actor!=old_owner || pending.move_action!=old_move || pending.source!=source
            || stage.current_player_component()!=Some(old_owner)
            || grant::Item::from_live(stage,pending.item.name)?.0!=pending.item
            || clip.name!=bank.clip() || clip.additive || !clip.unsupported.is_empty()
            || prior.machine.is_some() || prior.montage.is_some() || prior.follow.is_some()
            || !prior.nodes.is_empty() || prior.layers.len()!=2 || !idle.stagger_overlay
            || prior.layers[0].clip!=idle.base || prior.layers[0].additive || !prior.layers[0].looping
            || prior.layers[1].clip!=idle.delta || !prior.layers[1].joint_delta
            || !prior.layers[1].additive || prior.layers[1].speed!=0.
            || prior.layers.iter().any(|l|l.source.as_deref()!=Some(source_library)
                || l.weight!=1. || l.target_weight!=1. || l.crossfade_to.is_some())
            || prior.validate().is_err()
        {return None;}
        let generation=self.generation.checked_add(1)?;
        let selected=GroundGraphOwner{selector:sid(RaisedPickup::NAME),generation};
        let playback=bank.bind(selected,GroundClipClock{frames:clip.frames,fps:clip.fps,
            looping:clip.looping})?;
        let receiver=grant::Receiver{actor:old_owner,item:pending.item,action_incarnation:generation};
        let signal=grant::RaisedGrant::bind(receiver,playback.threshold())?;
        self.active=Some(Active{posted:receiver,selected,clip:playback,await_grant:Some(signal),
            prior,committed:None,exit:None});
        self.generation=generation;
        Some(generation)
    }

    pub(super) fn simulate(&mut self,stage:&mut Stage,actor:LevelSpawnPlayer,
        bank:&RaisedPickup,stock:&mut SlotFourStock,inventory:&mut BTreeMap<u32,i32>,
        library:&str,dt:f32,idle_bank:&NeutralIdle,clips:&[Clip],idle_counter:&mut i32)
        ->Option<FrameResult>{
        let mut a=self.active.take()?;
        if a.posted.actor!=actor || stage.current_player_component()!=Some(actor)
            || !(0. ..=0.1).contains(&dt) {return None;}
        let (sample,fade,absolute_ticks)=a.clip.frame(a.selected,dt)?;
        let mut new_grant=None;
        if let Some(gate)=a.await_grant && gate.crosses(a.posted,absolute_ticks) {
            new_grant=grant::commit(stage,stock,a.posted,gate,absolute_ticks,inventory);
            a.committed=new_grant;
            if let Some(receipt)=new_grant {self.consumed.push(receipt.source);}
            a.await_grant=None;
        }
        let idle=sid("*idle*");
        let mut fresh_exit=false;
        // 2CC42C reoffers Move after the original grant callback branch.
        // Graph transition does not begin until its own .8 normalized row.
        if a.exit.is_none() && a.await_grant.is_none() && a.committed.is_some()
            && let Some(fade)=bank.idle_offer(a.selected,sample,Some(idle))
        {
            a.exit=Some(Uc1GroundIdleReturn::bind_fade(fade,idle_bank,clips,idle_counter).ok()?);
            fresh_exit=true;
        }
        let leaf=|name:&str,time,looping,additive,speed,crossfade_to|AnimationLayer{
            source:Some(library.into()),clip:name.into(),time,speed,
            weight:1.,target_weight:1.,fade:0.,looping,blend_layer:0,
            additive,joint_delta:additive,joint_delta_mix:None,crossfade_to,
        };
        a.prior.layers[0].time+=dt*a.prior.layers[0].speed;
        let mut returned=false;
        let visual=if let Some(exit)=a.exit.as_mut(){
            let t=if fresh_exit {0.}else{dt};
            let incoming=exit.fade.tick(t)?[0];
            let idle_seconds=exit.base.tick(t,None)?.source_seconds;
            returned=incoming==1.;
            let mut layers=Vec::with_capacity(3);
            if !returned {
                layers.push(leaf(bank.clip(),sample.source_seconds,false,false,0.,None));
            }
            layers.extend([
                leaf(&idle_bank.base,idle_seconds,true,false,f32::from(returned),(!returned).then_some(incoming)),
                leaf(&idle_bank.delta,exit.overlay_sample,false,true,0.,None),
            ]);
            AnimationState{layers,..Default::default()}
        }else if fade==1. {
            AnimationState{layers:vec![leaf(bank.clip(),sample.source_seconds,false,false,0.,None)],..Default::default()}
        }else{
            let mut current=a.prior.clone();
            for layer in &mut current.layers { layer.speed=0.; }
            if fade>0. {
                current.layers.push(leaf(bank.clip(),sample.source_seconds,false,false,0.,Some(fade)));
            }
            current
        };
        if visual.validate().is_err(){return None;}
        // If the weak item or slot retired before the callback, do not
        // consume an unbound item or leave an unsupported action latched.
        if a.await_grant.is_none() && a.committed.is_none() {
            return Some(FrameResult{visual:a.prior,grant:None,returned:false});
        }
        if !returned {self.active=Some(a);}
        Some(FrameResult{visual,grant:new_grant,returned})
    }
}
