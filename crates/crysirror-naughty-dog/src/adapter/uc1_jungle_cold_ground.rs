// SPDX-License-Identifier: MPL-2.0
//! UC1 Jungle A-1 authored post-traversal Continue body, cold native
//! Move entry only. The 3986, 914 world and 786 support producers are
//! separate. A later sampled body or graph generation never re-enters.
use super::{Game, HashMap, HashSet, LevelSpawnPlayer, Player, Stage, sid};
use crate::uc1_player_graph::{
    GroundCollisionBody, GroundCollisionMove, GroundCollisionShapeBatch, GroundDesiredAxis,
    GroundFacingProbeResult, GroundGaitChange, GroundOrdinaryIntent, GroundRequestController,
    GroundRunKick, GroundSpeedInput, GroundSteadyVelocity, GroundTurnFacing, GroundTurnFacingGate,
    GroundGraphOwner, GroundSupportState, NeutralIdle, OrdinaryGroundGraphs,
};
use glam::{Quat,Vec3};

pub(super) struct Scope<'a> {
    pub(super) stage:&'a Stage,
    pub(super) game:&'a Game,
    pub(super) packages:&'a HashSet<String>,
    pub(super) neutral:&'a NeutralIdle,
    pub(super) graphs:&'a OrdinaryGroundGraphs,
    pub(super) domain:&'a super::uc1_jungle_pickup_domain::Scope,
    pub(super) birds:&'a HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>,
    pub(super) prior:(LevelSpawnPlayer,bool),
    pub(super) verified:(LevelSpawnPlayer,GroundGraphOwner,f64),
}

#[derive(Clone,Copy)]
pub(super) struct FirstMotion {
    pub(super) actor:LevelSpawnPlayer,
    pub(super) root:[f32;3],
    pub(super) axis:[f32;3],
    original_velocity:[f32;3],
    pub(super) contact:GroundSupportState,
    pub(super) drop_probe_center:Option<[f32;3]>,
    base:GroundGraphOwner,
    target:GroundDesiredAxis,
    derivative:f32,
    at:f64,
    pub(super) steps:u16,
    start_entry:crate::uc1_player_graph::IdleRunRequest,
}

impl FirstMotion {
    pub(super) fn first_step(
        s:Scope<'_>,p:&Player,axis:[f32;2],power:f32,seconds:f32,
    )->Option<Self>{
        let stage=s.stage;
        let actor=stage.current_player_component()?;
        let base=stage.uc1_neutral_graph_origin()?;
        let guard=s.prior;
        if guard!=(actor,true) || !(s.verified.0==actor && s.verified.1==base && s.verified.2.is_finite()
            && s.verified.2<stage.now && stage.now-s.verified.2<0.1)
            || actor.spawner!=sid("continue-player-ja1-post-traversal-1")
            || stage.uc1_ground_stick.is_none_or(|(actual,input)|actual!=actor || input.power!=power)
            || !(0.95..=1.).contains(&power) || !(0. ..=0.05).contains(&seconds) || seconds==0.
            || stage.frame_seconds!=seconds
            || !axis.into_iter().all(f32::is_finite) || p.entity!=Some(actor.entity)
        {return None;}
        let game=s.game;
        if !game.rt.dc.uc1 || stage.uc1_ground_task_blend.last_write()!=Some((sid("post-traversal"),false)) {
            return None;
        }
        let (story,task)=game.rt.inner.task?;
        let story=game.rt.inner.tasks.nodes.get(story)?;
        if story.id!=sid("jungle-a-1") || story.subnodes.get(task)?.id!=sid("post-traversal")
            || s.packages.len()!=2 || !s.packages.contains("jungle-a-1")
            || !s.packages.contains("jungle-a-1-ingame")
        {return None;}
        let idle=s.neutral;
        let graphs=s.graphs;
        if !idle.admits_authored_completed_move_phase(base) {return None;}
        let spawn=stage.spawners.get(&actor.spawner)?;
        if p.position!=spawn.position {return None;}
        let body=GroundCollisionBody{id:actor.entity,generation:actor.generation,
            registered_position:spawn.position,contact_offset:[0.;3]};
        let mount=&stage.uc1_jungle_pickup_background;
        let domain=s.domain;
        let birds=s.birds;
        let before=GroundCollisionMove::support_at(body.registered_position,true)?;
        let entering=mount.a1_cold_stationary_support(before)?;
        if !entering.supported || entering.restrict_fast_mix {return None;}

        let gait=sid("run");
        let mut control=graphs.move_control_birth;
        let live=GroundGaitChange::activate(gait,base.selector)?;
        control.apply_gait(live);
        let request_owner=GroundRequestController{actor:actor.entity,generation:actor.generation};
        let GroundOrdinaryIntent::Run(kick@GroundRunKick::RetireAndRequestRun)=
            control.entry_fence.intent(power,live.live_mode,None,request_owner)?
        else{return None;};
        let (entry,_)=graphs.initial_run_offer(base,kick,None,control.words[7])?;
        if entry.direction!=crate::uc1_player_graph::IdleRunDirection::FrontRight {return None;}
        let q=Quat::from_array(spawn.rotation);
        let f=q*Vec3::Z;
        if f.y.abs()>1e-7 || (q*Vec3::X).y.abs()>1e-7 {return None;}
        let f=f.with_y(0.).try_normalize()?;
        let mut desired=GroundDesiredAxis{desired:f.to_array(),average_power:0.};
        let plan=Quat::from_rotation_y(f.x.atan2(f.z));
        if desired.ingest(power,[axis[0],0.,axis[1]],plan.to_array())!=Some(true) {return None;}
        let mut turn=GroundTurnFacing::bind_neutral(idle,base,desired.desired,0.)?;
        let shape=turn.obstacle_shapes(base,body.registered_position,gait)?;
        let inspect=|sweep| {
            (mount.cold_turn_background_cut(sweep)==Some(true)
                && domain.cold_turn_nonplayer_cut(stage,actor,birds,sweep)==Some(true))
                .then_some(GroundFacingProbeResult::Miss)
        };
        if !GroundTurnFacing::accepts_direct_probe_pair(inspect(shape[0]),inspect(shape[1])) {
            return None;
        }
        let gate=GroundTurnFacingGate{word_7c:0,word_80:1,phase_70:0.,start_74:0.,end_78:0.};
        let (aimed,_)=turn.advance(base,f.to_array(),gate,seconds,power)?;
        let speed=GroundSpeedInput{power,requested_mode:gait,live_mode:live.live_mode,
            walk_scale:1.,run_scale:1.,blends:[0.;3],turn_delta:0.,
            restrict_fast_mix:entering.restrict_fast_mix}.evaluate()?;
        let velocity=GroundSteadyVelocity::first_from_stock_neutral(base,speed,aimed,seconds,gate)?;
        let step=GroundCollisionMove::from_velocity(body,velocity.vector_160,seconds)?;
        let GroundCollisionShapeBatch::Dual([lower,upper])=step.world_shapes(body,0,0)? else{return None;};

        let clipped=mount.a1_cold_reduce_first_dual(lower,upper)?;
        let after=step.support_after_sweep(body,clipped.delta,true)?;
        let ending=mount.a1_cold_stationary_support(after)?;
        if !ending.supported || ending.restrict_fast_mix
            || domain.a1_cold_transaction_nonplayer_clear(stage,actor,birds,
                &[[lower,upper],clipped.retry],[before,after])!=Some(true)
        {return None;}
        let root=step.finish(body,clipped.delta)?;
        if !root.into_iter().all(f32::is_finite) {return None;}
        let mut contact=GroundSupportState::native_birth(false);
        if !contact.accept_world_normal(clipped.retained_q15.map(|v|f32::from(v)/32768.),3) {
            return None;
        }
        Some(Self{actor,root,axis:aimed,original_velocity:velocity.vector_160,
            contact,drop_probe_center:None,base,target:desired,derivative:turn.derivative,
            at:stage.now,steps:1,start_entry:entry})
    }

    pub(super) fn heading(self)->Option<f32>{
        let q=Quat::from_array(GroundTurnFacing::planar_orientation(self.axis)?);
        let face=q*Vec3::Z;
        Some(face.x.atan2(face.z))
    }

    pub(super) fn velocity(self)->[f32;3] {self.original_velocity}
}

pub(super) struct NextScope<'a>{
    pub(super) stage:&'a Stage,
    pub(super) domain:&'a super::uc1_jungle_pickup_domain::Scope,
    pub(super) birds:&'a HashMap<u32,super::uc1_jungle_pickup_birds::Envelope>,
    pub(super) graphs:&'a OrdinaryGroundGraphs,
    pub(super) entry:crate::uc1_player_graph::IdleRunRequest,
    pub(super) prior:FirstMotion,
}

impl FirstMotion {
    pub(super) fn next_step(s:NextScope<'_>,p:&Player,mv:[f32;2],power:f32,seconds:f32)
        ->Option<Self>
    {
        use crate::uc1_player_graph::{GroundEntryVelocity,IdleRunDirection};
        let stage=s.stage;
        let prior=s.prior;
        let actor=stage.current_player_component()?;
        if actor!=prior.actor || stage.uc1_neutral_graph_origin()!=Some(prior.base)
            || stage.uc1_ground_task_blend.last_write()!=Some((sid("post-traversal"),false))
            || p.entity!=Some(actor.entity) || p.position!=prior.root
            || s.entry.direction!=IdleRunDirection::FrontRight || s.entry!=prior.start_entry
            || prior.steps==0 || !(0.95..=1.).contains(&power)
            || !(0. ..=0.05).contains(&seconds) || seconds==0. || stage.frame_seconds!=seconds
            || !stage.now.is_finite() || stage.now<=prior.at || stage.now-prior.at>0.06
        {return None;}
        let gait=sid("run");
        let active=GroundGraphOwner{selector:s.entry.direction.internal_selector(),..prior.base};
        let entry=s.graphs.entry(s.entry.direction);
        let q=GroundTurnFacing::planar_orientation(prior.axis)?;
        let mut target=prior.target;
        target.ingest(power,[mv[0],0.,mv[1]],q)?;
        let mut steering=GroundTurnFacing::bind_directional_entry(entry,s.entry,active,
            target.desired,prior.derivative)?;
        let body=GroundCollisionBody{id:actor.entity,generation:actor.generation,
            registered_position:prior.root,contact_offset:[0.;3]};
        let m=&stage.uc1_jungle_pickup_background;
        let before=GroundCollisionMove::support_at(body.registered_position,true)?;
        let entering=prior.contact;
        if !entering.supported || entering.restrict_fast_mix {return None;}

        let [a,b]=steering.obstacle_shapes(active,body.registered_position,gait)?;
        let probe=|q|{
            (m.a1_held_turn_clear(q)==Some(true)
                && s.domain.cold_turn_nonplayer_cut(stage,actor,s.birds,q)==Some(true))
                .then_some(GroundFacingProbeResult::Miss)
        };
        if !GroundTurnFacing::accepts_direct_probe_pair(probe(a),probe(b)) {return None;}
        let gate=GroundTurnFacingGate{word_7c:0,word_80:1,phase_70:0.,start_74:0.,end_78:0.};
        let (axis,_)=steering.advance(active,prior.axis,gate,seconds,power)?;
        // Original tasks.bin post-traversal native flags == 8 writes
        // mode 0. No sprint event has activated +104 on this cold owner.
        // This FR selector is not the steady 4FBEBB0E turn/slope owner:
        // 2840C0..F0 clears slope ports, 28EA20 clears +68. Both
        // primary support values remain admitted above and below.
        let speed=GroundSpeedInput{power,requested_mode:gait,live_mode:gait,
            walk_scale:1.,run_scale:1.,blends:[0.;3],turn_delta:0.,
            restrict_fast_mix:entering.restrict_fast_mix}.evaluate()?;
        let velocity=GroundEntryVelocity::step(active.selector,gait,prior.original_velocity,
            target.desired,speed,seconds)?;
        let req=GroundCollisionMove::from_velocity(body,velocity.vector(),seconds)?;
        let GroundCollisionShapeBatch::Dual([lower,upper])=req.world_shapes(body,0,0)? else{return None;};
        let mut contact=entering;
        let delta=if let Some(clipped)=m.a1_cold_terminal_pair(body.registered_position,lower,upper) {
            if !contact.accept_world_normal(clipped.retained_q15.map(|v|f32::from(v)/32768.),3) {
                return None;
            }
            clipped.displacement
        } else {
            if m.a1_cold_dual_clear(lower,upper)!=Some(true) {return None;}
            req.after_certified_miss()?
        };
        let after=req.support_after_sweep(body,delta,true)?;
        if s.domain.a1_cold_transaction_nonplayer_clear(stage,actor,s.birds,
                 &[[lower,upper]],[before,after])!=Some(true) {return None;}
        let drop_probe_center=if let Some(ending)=m.a1_cold_stationary_support(after) {
            contact.supported=ending.supported;
            contact.restrict_fast_mix=ending.restrict_fast_mix;
            None
        } else {
            let pair=req.support_drop_pair(body,0,0)?;
            let relief=m.a1_held_support_relief(after,pair)?;
            if s.domain.a1_held_secondary_nonplayer_clear(stage,actor,s.birds,[pair,relief.retry])!=Some(true)
                || contact.accept_primary(None)!=Some([0.,-0.5,0.])
                || !contact.accept_world_normal(relief.retained_q15.map(|v|f32::from(v)/32768.),3)
                || !contact.accept_drop(relief.delta)
            {return None;}
            Some(pair[0].sphere_center)
        };
        if !contact.supported || contact.restrict_fast_mix {return None;}
        let root=req.finish(body,delta)?;
        Some(Self{root,axis,original_velocity:velocity.vector(),contact,drop_probe_center,
            target,derivative:steering.derivative,at:stage.now,steps:prior.steps.checked_add(1)?,..prior})
    }
}
