// SPDX-License-Identifier: MPL-2.0
//! Original low-pickup Player visual ownership while its separate
//! same-item action event is pending or acknowledged.
use super::{LevelSpawnPlayer, Uc1GroundIdleReturn, sid,
    uc1_jungle_treasure_receiver::weak_player};
use crate::{anim::Clip,uc1_jungle_treasure::{NativeAction,Weak},
    uc1_low_treasure_action::{ActiveLow,MoveOwner,Selected},
    uc1_player_graph::{GroundClipClock,GroundGraphOwner,LowPickup,NeutralIdle}};
use crysirror_scene::components::{AnimationLayer,AnimationState};

#[derive(Default)]
pub(super) struct Reach {
    pending:Option<(LevelSpawnPlayer,Selected)>,
    active:Option<Playing>,
    generation:u64,
}
struct Playing {
    actor:LevelSpawnPlayer,
    current:GroundGraphOwner,
    prior:AnimationState,
    action:ActiveLow,
    resume_after: u64,
    return_fade:Option<Uc1GroundIdleReturn>,
}
pub(super) struct FrameResult {
    pub(super) pose:AnimationState,
    pub(super) returned:bool,
    pub(super) event:Option<NativeAction>,
}
impl Reach {
    pub(super) fn active(&self)->bool {self.active.is_some()}
    pub(super) fn pending(&self)->bool {self.pending.is_some()}
    pub(super) fn cancel(&mut self){self.pending=None;self.active=None;}

    /// This offer follows verified 60CE4AB4/56CED40D and consumes no
    /// inventory. It remains pending until the next old-process tick.
    pub(super) fn offer(&mut self, actor:LevelSpawnPlayer,base:GroundGraphOwner,
        move_incarnation:u64,item:Weak) {
        if !self.active() && !self.pending() && move_incarnation!=0
            && base.selector==sid("*idle*") && actor.uc1_graph_epoch()==Some(base.generation)
        {
            self.pending=Some((actor,Selected{
                source:MoveOwner{actor:weak_player(actor),action:move_incarnation,base},item
            }));
        }
    }

    pub(super) fn begin(&mut self,actor:LevelSpawnPlayer,base:GroundGraphOwner,
        move_incarnation:u64,item:Weak,bank:&LowPickup,clip:&Clip,prior:AnimationState,
        library:&str,idle:&NeutralIdle)->Option<()> {
        let (selected_actor,selected)=self.pending.take()?;
        let source=MoveOwner{actor:weak_player(actor),action:move_incarnation,base};
        if selected_actor!=actor || selected.item!=item || selected.source!=source
            || clip.name!=bank.clip() || clip.additive || !clip.unsupported.is_empty()
            || prior.machine.is_some() || prior.montage.is_some() || prior.follow.is_some()
            || !prior.nodes.is_empty() || prior.layers.len()!=2 || !idle.stagger_overlay
            || prior.layers[0].clip!=idle.base || prior.layers[0].additive || !prior.layers[0].looping
            || prior.layers[1].clip!=idle.delta || !prior.layers[1].joint_delta
            || !prior.layers[1].additive || prior.layers[1].speed!=0.
            || prior.layers.iter().any(|l|l.source.as_deref()!=Some(library)
                || l.weight!=1. || l.target_weight!=1. || l.crossfade_to.is_some())
            || prior.validate().is_err()
        {return None;}
        let generation=self.generation.checked_add(1)?;
        let current=GroundGraphOwner{selector:sid(LowPickup::NAME),generation};
        let action=ActiveLow::bind(selected,source,current,bank,
            GroundClipClock{frames:clip.frames,fps:clip.fps,looping:clip.looping})?;
        self.active=Some(Playing{actor,current,prior,action,resume_after:move_incarnation,return_fade:None});
        self.generation=generation;
        Some(())
    }

    pub(super) fn expected_event(&self,actor:LevelSpawnPlayer,posted:NativeAction)->Option<NativeAction>{
        let current=self.active.as_ref().filter(|p|p.actor==actor)?;
        current.action.expected_event(posted)
    }

    pub(super) fn receive_event(&mut self,actor:LevelSpawnPlayer,posted:NativeAction)->Option<u64> {
        let p=self.active.as_mut()?;
        if p.actor!=actor || !p.action.accept_item_callback(posted){return None;}
        Some(p.resume_after)
    }

    pub(super) fn go_idle(&mut self,actor:LevelSpawnPlayer,base:GroundGraphOwner,incarnation:u64) {
        if let Some(p)=self.active.as_mut().filter(|p|p.actor==actor) {
            p.action.accept_go_idle(MoveOwner{actor:weak_player(actor),action:incarnation,base},sid("idle"));
        }
    }

    pub(super) fn step(&mut self,actor:LevelSpawnPlayer,item:Option<Weak>,bank:&LowPickup,
        idle:&NeutralIdle,clips:&[Clip],library:&str,idle_counter:&mut i32,dt:f32)->Option<FrameResult> {
        let mut p=self.active.take()?;
        if p.actor!=actor || !(0. ..=0.1).contains(&dt){return None;}
        let f=p.action.step(weak_player(actor),item,p.current,dt,bank)?;
        let fresh=f.idle_fade.is_some();
        if let Some(fade)=f.idle_fade {
            p.return_fade=Some(Uc1GroundIdleReturn::bind_fade(fade,idle,clips,idle_counter).ok()?);
        }
        let leaf=|clip:&str,time,looping,additive,speed,crossfade_to|AnimationLayer{
            source:Some(library.into()),clip:clip.into(),time,speed,weight:1.,target_weight:1.,
            fade:0.,looping,blend_layer:0,additive,joint_delta:additive,joint_delta_mix:None,crossfade_to
        };
        p.prior.layers[0].time+=dt*p.prior.layers[0].speed;
        let mut returned=false;
        let pose=if let Some(exit)=p.return_fade.as_mut() {
            let span=if fresh{0.}else{dt};
            let incoming=exit.fade.tick(span)?[0];
            let idle_time=exit.base.tick(span,None)?.source_seconds;
            returned=incoming==1.;
            let mut layers=Vec::with_capacity(3);
            if !returned {layers.push(leaf(bank.clip(),f.sample.source_seconds,false,false,0.,None));}
            layers.extend([
                leaf(&idle.base,idle_time,true,false,f32::from(returned),(!returned).then_some(incoming)),
                leaf(&idle.delta,exit.overlay_sample,false,true,0.,None),
            ]);
            AnimationState{layers,..Default::default()}
        } else if f.incoming==1. {
            AnimationState{layers:vec![leaf(bank.clip(),f.sample.source_seconds,false,false,0.,None)],..Default::default()}
        } else {
            let mut a=p.prior.clone();
            for l in &mut a.layers {l.speed=0.;}
            if f.incoming>0. {
                a.layers.push(leaf(bank.clip(),f.sample.source_seconds,false,false,0.,Some(f.incoming)));
            }
            a
        };
        if pose.validate().is_err(){return None;}
        if !returned {self.active=Some(p);}
        Some(FrameResult{pose,returned,event:f.item_event})
    }
}
