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

#[derive(Clone, Default)]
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

/// Local receipt for one old-player grounded Pool16 jump. It is
/// published by the animation request first and then used by the
/// separate native Process scheduler; not a renderer/input shortcut.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct MediumJumpAp {
    pub(super) player:LevelSpawnPlayer,
    pub(super) base:GroundGraphOwner,
    pub(super) move_incarnation:u64,
    pub(super) ap_head:GroundGraphOwner,
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ActiveMediumJump {
    pub(super) player:LevelSpawnPlayer,
    pub(super) incarnation:u64,
    pub(super) ap_head:GroundGraphOwner,
}

#[cfg(test)]
#[derive(Default)]
pub(super) struct MediumJumpLifetime {
    pending:Option<MediumJumpAp>,
    active:Option<ActiveMediumJump>,
    prior_move:Option<(GroundGraphOwner,u64)>,
    next:u64,
}

#[cfg(test)]
impl MediumJumpLifetime {
    pub(super) const DESCRIPTOR:(u32,i32)=(0x5ec9_a3e7,4);

    /// 1256E0: current +50 remains Move while queued +54 changes.
    /// An already queued flag of equal priority does not get replaced.
    pub(super) fn queue(&mut self,ap:MediumJumpAp,move_owner:&MoveLifetime,
        existing_priority:Option<i32>)->Option<(u32,i32)> {
        if self.pending.is_some() || self.active.is_some()
            || ap.ap_head.generation==0 || ap.ap_head==ap.base
            || !matches!(ap.ap_head.selector,0x8fb6_25f4|0xcf87_200a|0xc18b_26d9|0xb86d_6a85)
            || move_owner.current_ordinary_move(ap.player,ap.base)!=Some(ap.move_incarnation)
            || existing_priority.is_some_and(|existing|Self::DESCRIPTOR.1>=existing)
        {return None;}
        self.pending=Some(ap);
        Some(Self::DESCRIPTOR)
    }

    /// 127D0C retires prior state, then 127770→127944 publishes the
    /// newly created same-player process in current +50 and clears +54.
    /// Pool16 Enter's return-false branch did not replay the GRAF request.
    pub(super) fn enter(&mut self,live:LevelSpawnPlayer,ap_head:GroundGraphOwner,
        selected:(u32,i32),move_owner:&mut MoveLifetime)->Option<ActiveMediumJump> {
        let saved=self.pending.take()?;
        if self.active.is_some() || saved.player!=live || saved.ap_head!=ap_head
            || selected!=Self::DESCRIPTOR
            || move_owner.current_ordinary_move(live,saved.base)!=Some(saved.move_incarnation)
        {return None;}
        let incarnation=self.next.checked_add(1)?;
        let active=ActiveMediumJump{player:live,incarnation,ap_head};
        move_owner.reset();
        self.next=incarnation;
        self.active=Some(active);
        self.prior_move=Some((saved.base,saved.move_incarnation));
        Some(active)
    }

    /// 3395B8 sends the authored Knee request, then 3395EC sets
    /// the separate JumpController interruption word. The same
    /// same-player 35AC54→35D098 receiver observes it, and this
    /// Pool16's literal-zero +1C/+18 exits to 35AFE0→282468.
    /// Do not move the body or install the posted Move as current.
    pub(super) fn post_move_after_idle_knee(&self,player:LevelSpawnPlayer,
        opening:GroundGraphOwner,mid:GroundGraphOwner,knee:GroundGraphOwner,
        completed:u64,requested:u64,ordinary:&mut MoveLifetime)->bool {
        let Some((base,prior))=self.prior_move else{return false;};
        if self.active(player,opening).is_none() || opening.selector!=0x8fb6_25f4
            || mid.selector!=0x51c9_26f0 || knee.selector!=0xb247_4ef3
            || opening.generation!=mid.generation || mid.generation!=knee.generation
            || completed>=requested || ordinary.next!=prior || ordinary.active.is_some()
            || ordinary.pending.is_some() || player.uc1_graph_epoch()!=Some(base.generation)
        {return false;}
        ordinary.pending=Some(Pending{player,name:MOVE,priority:4});
        true
    }

    pub(super) fn outgoing_move_is_posted(&self,player:LevelSpawnPlayer,opening:GroundGraphOwner,
        ordinary:&MoveLifetime)->bool {
        self.active(player,opening).is_some()
            && self.prior_move.is_some_and(|(_,prior)|prior==ordinary.next)
            && ordinary.active.is_none()
            && ordinary.pending==Some(Pending{player,name:MOVE,priority:4})
    }

    pub(super) fn active(&self,player:LevelSpawnPlayer,ap_head:GroundGraphOwner)->Option<ActiveMediumJump> {
        self.active.filter(|active| active.player==player && active.ap_head==ap_head)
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
    fn native_pool16_idle_knee_posts_move_without_retiring_current_jump(){
        let (player,base)=ordinary_case();
        let opening=GroundGraphOwner{selector:0x8fb6_25f4,generation:2};
        let mid=GroundGraphOwner{selector:0x51c9_26f0,..opening};
        let knee=GroundGraphOwner{selector:0xb247_4ef3,..opening};
        let mut normal=MoveLifetime::default();
        let mut jump=MediumJumpLifetime::default();
        normal.queue_bound_continue(player,OLD_PLAYER,TASK);
        normal.ordinary_tick(player,Some(base),0.,false);
        let selected=jump.queue(MediumJumpAp{player,base,move_incarnation:1,ap_head:opening},
            &normal,None).unwrap();
        assert!(jump.enter(player,opening,selected,&mut normal).is_some());
        assert!(!jump.post_move_after_idle_knee(player,opening,mid,knee,75,75,&mut normal));
        assert!(!jump.post_move_after_idle_knee(player,opening,mid,
            GroundGraphOwner{generation:3,..knee},75,77,&mut normal));
        assert!(!jump.post_move_after_idle_knee(LevelSpawnPlayer{generation:2,..player},
            opening,mid,knee,75,77,&mut normal));
        assert!(jump.post_move_after_idle_knee(player,opening,mid,knee,75,77,&mut normal));
        assert!(jump.outgoing_move_is_posted(player,opening,&normal));
        assert!(!jump.post_move_after_idle_knee(player,opening,mid,knee,75,78,&mut normal));
        assert_eq!(normal.current_ordinary_move(player,base),None);
        assert!(jump.active(player,opening).is_some());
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
