// SPDX-License-Identifier: MPL-2.0
//! Narrow original A-1 neutral → directional entry pose. The existing
//! character movement owns every position update. Do not publish stock
//! Move permission, an original collision receipt or a steady-run pose.
use super::{LevelSpawnPlayer, Uc1GroundIdleReturn, sid};
use crate::uc1_player_graph::{
    GroundClipClock, GroundDesiredAxis, GroundDirectionalBrake, GroundGaitChange, GroundGraphOwner,
    GroundOrdinaryIntent,
    GroundRequestController, GroundRunKick, GroundTransitionPhase, IdleRunPlayback, IdleRunRequest,
    NeutralIdle, OrdinaryGroundGraphs,
};
use crysirror_scene::components::{AnimationLayer, AnimationState};

#[derive(Default)]
pub(super) struct State {
    used: Option<LevelSpawnPlayer>,
    entry: Option<Entry>,
    /// Last positively completed original GoIdle graph. A fallback or
    /// visual idle alone never sets this owner.
    returned_neutral: Option<(LevelSpawnPlayer,GroundGraphOwner)>,
    stagger_counter: i32,
}

struct Entry {
    actor: LevelSpawnPlayer,
    graph: GroundGraphOwner,
    request: IdleRunRequest,
    clock: IdleRunPlayback,
    fade: GroundTransitionPhase,
    neutral: AnimationState,
    desired: GroundDesiredAxis,
    brake: Option<GroundDirectionalBrake>,
    idle_return: Option<Uc1GroundIdleReturn>,
}

pub(super) struct Frame {
    pub(super) stock_power: f32,
    pub(super) world_input: [f32;2],
    pub(super) actor_yaw: f32,
    pub(super) moved: bool,
    pub(super) dt: f32,
}

impl State {
    pub(super) fn step(
        &mut self, actor: LevelSpawnPlayer, base: Option<GroundGraphOwner>,
        graphs: &OrdinaryGroundGraphs, idle: &NeutralIdle, rig: &crate::skeleton::Skeleton,
        clips: &[crate::anim::Clip], bank: &str, input: Frame,
        live_seed: impl FnOnce() -> Option<AnimationState>,
    ) -> Option<AnimationState> {
        let Frame{stock_power:power,world_input,actor_yaw,moved,dt}=input;
        let Some(base)=base else {self.clear(); return None;};
        if !(0. ..=1.).contains(&power) || !(0. ..=0.1).contains(&dt) || !actor_yaw.is_finite() {
            self.clear();
            return None;
        }
        if self.entry.as_ref().is_some_and(|s| s.actor!=actor || s.graph!=base)
            || self.returned_neutral.is_some_and(|previous|previous!=(actor,base))
        {
            self.clear();
        }
        if power>0. || moved {
            self.returned_neutral=None;
        }
        let frame=glam::Quat::from_rotation_y(actor_yaw);
        let clock=|name:&str| {
            let clip=clips.iter().find(|c|c.name==name && !c.looping && !c.additive)?;
            Some(GroundClipClock{frames:clip.frames,fps:clip.fps,looping:clip.looping})
        };
        if power==0. {
            let mut entry=self.entry.take()?;
            let prior=entry.neutral.clone();
            let result=entry.release_pose(graphs,idle,rig,clips,bank,actor,frame,dt,
                &mut self.stagger_counter,clock);
            return match result {
                Some((pose,true)) => {
                    self.used=None;
                    // This receipt follows the actual authored return
                    // fader, not a reconstructed finite clock or the
                    // mere fallback publication of the same idle clip.
                    self.returned_neutral=(!moved
                        && idle.admits_authored_completed_move_phase(base))
                        .then_some((actor,base));
                    Some(pose)
                }
                Some((pose,false)) => {self.entry=Some(entry); Some(pose)}
                None => Some(prior),
            };
        }
        if !moved || self.entry.as_ref().is_some_and(|e|e.brake.is_some()) {
            return self.entry.take().map(|e|e.neutral);
        }
        let mut dt = dt;
        if self.entry.is_none() {
            if self.used==Some(actor) {return None;}
            let run = sid("run");
            let mut control=graphs.move_control_birth;
            let gait=GroundGaitChange::activate(run,base.selector)?;
            control.apply_gait(gait);
            let request_owner=GroundRequestController{actor:actor.entity,generation:actor.generation};
            let GroundOrdinaryIntent::Run(kick @ GroundRunKick::RetireAndRequestRun)=
                control.entry_fence.intent(power,gait.live_mode,None,request_owner)?
            else {return None;};
            let (request,fade)=graphs.initial_run_offer(base,kick,None,control.words[7])?;
            let clock=graphs.entry(request.direction).bind_entry(request,run,false,false,clock)?;
            let seed=live_seed()?;
            if seed.machine.is_some() || seed.montage.is_some() || seed.follow.is_some() || !seed.nodes.is_empty()
                || seed.layers.len()!=if idle.stagger_overlay {2}else{1}
                || seed.layers.first().is_none_or(|l|l.clip!=idle.base || l.source.as_deref()!=Some(bank)
                    || l.additive || !l.looping || l.weight!=1. || l.target_weight!=1.)
                || seed.layers.get(1).is_some_and(|l|l.clip!=idle.delta || l.source.as_deref()!=Some(bank)
                    || !l.additive || !l.joint_delta || l.weight!=idle.overlay_weight || l.speed!=0.)
            {return None;}
            self.used=Some(actor);
            self.entry=Some(Entry{actor,graph:base,request,clock,fade,neutral:seed,
                desired: GroundDesiredAxis{desired:(frame*glam::Vec3::Z).to_array(),average_power:0.},
                brake:None,idle_return:None});
            dt=0.;
        }
        let mut entry=self.entry.take()?;
        entry.desired.ingest(power,[world_input[0],0.,world_input[1]],frame.to_array())?;
        let topology=graphs.entry(entry.request.direction);
        let [mix,_]=entry.fade.tick(dt)?;
        let leaves=entry.clock.tick(topology,sid("run"),false,false,dt)?;
        entry.neutral.layers[0].time+=dt*entry.neutral.layers[0].speed;
        let mut layers=Vec::with_capacity(entry.neutral.layers.len()+2);
        if mix<1. {
            for mut layer in entry.neutral.layers.iter().cloned() {
                layer.speed=0.;
                layer.weight=1.-mix;
                layer.target_weight=layer.weight;
                layers.push(layer);
            }
        }
        for (name,weight,sample) in leaves {
            let w=mix*weight;
            if w>0. {
                layers.push(AnimationLayer {
                    source:Some(bank.into()), clip:name.into(), time:sample.source_seconds,
                    speed:0., weight:w, target_weight:w, fade:0., looping:false, blend_layer:0,
                    additive:false, joint_delta:false, joint_delta_mix:None, crossfade_to:None,
                });
            }
        }
        let state=AnimationState {layers,..Default::default()};
        if state.validate().is_err(){return None;}
        if entry.clock.candidate(topology).is_some() {
            // The first leaf has selected original steady Run, but the
            // A-1 speed/turn/slope writers have not supplied those ports.
            // Relinquish to compatibility neutral instead of a fake loop.
            return Some(entry.neutral);
        }
        self.entry=Some(entry);
        Some(state)
    }

    /// Pose graph head only. Caller still needs the matching native
    /// active Move process, original body, and the live pickup weak item.
    #[allow(dead_code)]
    pub(super) fn returned_neutral_head(&self, actor:LevelSpawnPlayer,
        current:GroundGraphOwner)->Option<GroundGraphOwner> {
        (self.returned_neutral==Some((actor,current))).then_some(current)
    }

    pub(super) fn shared_idle_counter(&mut self)->&mut i32{&mut self.stagger_counter}

    /// A second exact GRAF handoff can return to the same original
    /// neutral head, without reusing the previous pose's stagger sample.
    pub(super) fn mark_idle_from_pickup(&mut self,actor:LevelSpawnPlayer,
        base:GroundGraphOwner,idle:&NeutralIdle){
        self.entry=None;
        self.used=None;
        self.returned_neutral=idle.admits_authored_completed_move_phase(base)
            .then_some((actor,base));
    }

    pub(super) fn clear(&mut self) {self.entry=None;self.returned_neutral=None;}
}

impl Entry {
    /// Native fader chain for a straight directional release. If input
    /// and body facing choose Turn instead, do not make a brake fit it.
    fn release_pose(
        &mut self, graphs: &OrdinaryGroundGraphs, idle: &NeutralIdle,
        rig: &crate::skeleton::Skeleton, clips: &[crate::anim::Clip], bank: &str,
        actor: LevelSpawnPlayer, rotation: glam::Quat, dt: f32,
        stagger_counter: &mut i32, clock: impl FnMut(&str)->Option<GroundClipClock>,
    )->Option<(AnimationState,bool)> {
        let run=sid("run");
        let topo=graphs.entry(self.request.direction);
        let first=self.brake.is_none();
        if first {
            let owner=GroundRequestController{actor:actor.entity,generation:actor.generation};
            let mut fence=graphs.move_control_birth.entry_fence;
            if fence.intent(0.,run,None,owner)!=Some(GroundOrdinaryIntent::GoIdle) {return None;}
            let heading=(rotation*glam::Vec3::Z).dot(self.desired.desired.into());
            self.brake=graphs.exits.bind_directional_brake(graphs.short_brake.as_ref(),
                topo,&self.clock,run,Some(heading),clock)
                .filter(|b|self.fade.progress[0]==1. || (b.short && self.request.move_ctrl_2c==0.));
        }
        let brake=self.brake.as_mut()?;
        // Keep the first directional, brake and neutral clocks independent.
        let [entry_fraction,_]=self.fade.tick(dt)?;
        let [(original,one,outgoing),(_,none,_)]=self.clock.tick(topo,run,false,false,dt)?;
        if one!=1. || none!=0. {return None;}
        let retained=Some((original,outgoing.source_seconds));
        if brake.to_idle {
            let fresh=self.idle_return.is_none();
            if fresh {
                self.idle_return=Some(Uc1GroundIdleReturn::bind(graphs,brake,actor,
                    sid("idle"),idle,clips,stagger_counter).ok()?);
            }
            let dt_idle=if fresh{0.}else{dt};
            let next=self.idle_return.as_mut()?;
            return if brake.short && entry_fraction<1. {
                next.pose_wide_short(brake,idle,rig,clips,&mut self.neutral,
                    retained,entry_fraction,dt_idle,dt).ok()
            }else{
                next.pose(brake,idle,bank,dt_idle,retained,dt).ok()
            };
        }
        self.neutral.layers[0].time+=dt*self.neutral.layers[0].speed;
        let brake_dt=if first{0.}else{dt};
        let mix=brake.entry_fade.tick(brake_dt)?[0];
        let brake_frame=brake.leaf.tick(brake_dt,None)?;
        brake.to_idle=brake.idle_handoff.candidate(brake_frame.after.routed_word()).is_some()
            && (mix==1. || brake.short);
        let mut layers=Vec::with_capacity(4);
        if entry_fraction<1. {
            for mut layer in self.neutral.layers.iter().cloned() {
                layer.speed=0.;
                layers.push(layer);
            }
        }
        let new=|name:&str,time,crossfade_to|AnimationLayer {
            source:Some(bank.into()),clip:name.into(),time,speed:0.,weight:1.,
            target_weight:1.,fade:0.,looping:false,blend_layer:0,additive:false,
            joint_delta:false,joint_delta_mix:None,crossfade_to,
        };
        layers.push(new(original,outgoing.source_seconds,(entry_fraction<1.).then_some(entry_fraction)));
        layers.push(new(&brake.name,brake_frame.source_seconds,Some(mix)));
        let state=AnimationState{layers,..Default::default()};
        state.validate().ok()?;
        Some((state,false))
    }
}
