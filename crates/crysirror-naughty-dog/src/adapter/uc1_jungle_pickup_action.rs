// SPDX-License-Identifier: MPL-2.0
//! Original BCAS20024 A0/A1 direct-Continue OldPlayer action provenance.
//! Distinct from the host movement mode and from the currently posed GRAF.
use super::{LevelSpawnPlayer, sid};
use crate::uc1_player_graph::GroundGraphOwner;

const SCOPED_PLAYER: u32 = sid("continue-player-ja1-post-traversal-1");
pub(super) const OLD_PLAYER: u32 = 0xa71b_cd71;
const MOVE: u32 = 0xe193_9f43;
const TASK: [u32;2] = [sid("jungle-a-1"),sid("post-traversal")];
const DIRECT_INTRO: [u32;2]=[sid("jungle-a-0"),sid("introduction")];
const INTRO_PLAYER:u32=sid("continue-player-statue-1");

pub(super) fn direct_intro(task:[u32;2],actor:LevelSpawnPlayer)->bool {
    task==DIRECT_INTRO && actor.spawner==INTRO_PLAYER && actor.entity!=0
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Pending {
    player:LevelSpawnPlayer,
    name:u32,
    priority:i32,
}
#[derive(Clone, Copy)]
struct Active {
    player:LevelSpawnPlayer,
    name:u32,
    incarnation:u64,
    base:GroundGraphOwner,
}

#[derive(Default)]
pub(super) struct MoveLifetime {
    pending:Option<Pending>,
    active:Option<Active>,
    next:u64,
}

impl MoveLifetime {
    pub(super) fn reset(&mut self){
        self.pending=None;
        self.active=None;
    }

    /// 526B34 -> 2BBC80 -> 1A3D00 -> OldPlayer's 282468 Init;
    /// Move at priority 4 starts as pending +54, not current +50.
    pub(super) fn queue_bound_continue(&mut self,current:LevelSpawnPlayer,
        allocated_class:u32,task:[u32;2]){
        self.reset();
        if allocated_class==OLD_PLAYER && current.entity!=0
            && ((current.spawner==SCOPED_PLAYER && task==TASK) || direct_intro(task,current)) {
            self.pending=Some(Pending{player:current,name:MOVE,priority:4});
        }
    }

    /// 127770..944 installs the pending Move as current +50 before
    /// Enter's original 28C344..394 consumes the ordinary pad. Only the
    /// proven neutral first packet is in this slice, not moving activation.
    /// Never re-queue when action ownership is lost or infer it from a pose.
    pub(super) fn ordinary_tick(&mut self,current:LevelSpawnPlayer,base:Option<GroundGraphOwner>,
        mapped_power:f32,separate_horizontal_movement:bool) {
        let Some(base)=base else{self.reset();return;};
        if self.active.is_some_and(|old|old.player!=current || old.base!=base){
            self.reset();
            return;
        }
        if let Some(pending)=self.pending.take()
            && pending.player==current && (pending.name,pending.priority)==(MOVE,4)
            && mapped_power==0. && !separate_horizontal_movement
            && current.uc1_graph_epoch()==Some(base.generation)
            && let Some(incarnation)=self.next.checked_add(1)
        {
            self.next=incarnation;
            self.active=Some(Active{player:current,name:MOVE,incarnation,base});
        }
    }

    /// Original 2CC42C's new priority-four Move after a completed
    /// same-player pickup recipient. This is not a new Continue birth.
    pub(super) fn offer_after_pickup(&mut self,current:LevelSpawnPlayer,
        original_base:GroundGraphOwner,retired_move:u64)->bool {
        if retired_move==0 || self.next!=retired_move || self.pending.is_some()
            || self.active.is_some() || original_base.selector!=sid("*idle*")
            || current.uc1_graph_epoch()!=Some(original_base.generation)
        {return false;}
        self.pending=Some(Pending{player:current,name:MOVE,priority:4});
        true
    }

    pub(super) fn current_ordinary_move(&self,current:LevelSpawnPlayer,
        live_origin:GroundGraphOwner)->Option<u64> {
        let action=self.active?;
        (action.player==current && action.name==MOVE && action.base==live_origin)
            .then_some(action.incarnation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ordinary_case()->(LevelSpawnPlayer,GroundGraphOwner){
        (LevelSpawnPlayer{spawner:SCOPED_PLAYER,entity:71,generation:0,spawner_generation:19},
         GroundGraphOwner{selector:sid("*idle*"),generation:1})
    }

    #[test]
    fn native_queued_move_is_not_active_or_rearmed_after_stale_owner(){
        let (owner,base)=ordinary_case();
        let mut action=MoveLifetime::default();
        action.queue_bound_continue(owner,OLD_PLAYER,TASK);
        assert_eq!(action.current_ordinary_move(owner,base),None);
        action.ordinary_tick(owner,Some(base),0.,false);
        assert_eq!(action.current_ordinary_move(owner,base),Some(1));
        action.ordinary_tick(owner,Some(base),0.85,true);
        assert_eq!(action.current_ordinary_move(owner,base),Some(1));
        let next=LevelSpawnPlayer{generation:1,..owner};
        action.ordinary_tick(next,Some(GroundGraphOwner{generation:2,..base}),0.,false);
        assert_eq!(action.current_ordinary_move(owner,base),None);
        action.ordinary_tick(owner,Some(base),0.,false);
        assert_eq!(action.current_ordinary_move(owner,base),None);
    }

    #[test]
    fn native_neutral_entry_rejects_selected_other_actor_and_cold_motion(){
        let (owner,base)=ordinary_case();
        let mut action=MoveLifetime::default();
        action.queue_bound_continue(owner,OLD_PLAYER,[TASK[0],0]);
        action.ordinary_tick(owner,Some(base),0.,false);
        assert_eq!(action.current_ordinary_move(owner,base),None);
        for (power,movement) in [(0.85,false),(0.,true)]{
            action.queue_bound_continue(owner,OLD_PLAYER,TASK);
            action.ordinary_tick(owner,Some(base),power,movement);
            action.ordinary_tick(owner,Some(base),0.,false);
            assert_eq!(action.current_ordinary_move(owner,base),None);
        }
        action.queue_bound_continue(owner,OLD_PLAYER,TASK);
        action.ordinary_tick(LevelSpawnPlayer{spawner_generation:20,..owner},Some(base),0.,false);
        assert_eq!(action.current_ordinary_move(owner,base),None);
    }
}
