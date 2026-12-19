// SPDX-License-Identifier: MPL-2.0
//! Stationary BCAS20024 low reach event, isolated from world admission.
//! Selection, actual graph advancement, receiver commit and the separate
//! resumed Move's logical GoIdle request are four different receipts.
use crate::{
    dc::sid,
    uc1_jungle_treasure::{NativeAction, Weak},
    uc1_player_graph::{GroundClipClock, GroundGraphOwner, GroundLeafSample,
        GroundTransitionPhase, LowPickup, RaisedPickupPlayback},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MoveOwner {
    pub(crate) actor: Weak,
    pub(crate) action: u64,
    pub(crate) base: GroundGraphOwner,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Selected {
    pub(crate) source: MoveOwner,
    pub(crate) item: Weak,
}

pub(crate) struct ActiveLow {
    selected: Selected,
    pending: NativeAction,
    graph: GroundGraphOwner,
    clip: RaisedPickupPlayback,
    offered_callback: bool,
    accepted_callback: bool,
    idle_request: Option<MoveOwner>,
    emitted_idle: bool,
}
pub(crate) struct Frame {
    pub(crate) sample: GroundLeafSample,
    pub(crate) incoming: f32,
    pub(crate) item_event: Option<NativeAction>,
    pub(crate) idle_fade: Option<GroundTransitionPhase>,
}

impl ActiveLow {
    /// 2C2980's return message remembers the same source Move and
    /// weak target before promotion into 77ADC34F. Entry itself
    /// cannot post the player's 89F980D7 receiver callback.
    pub(crate) fn bind(
        selected: Selected,
        current: MoveOwner,
        graph: GroundGraphOwner,
        profile: &LowPickup,
        clock: GroundClipClock,
    ) -> Option<Self> {
        if current != selected.source || current.actor == selected.item
            || current.actor.entity == 0 || selected.item.entity == 0
            || current.action == 0 || current.base.generation == 0
            || current.base.selector != sid("*idle*")
        { return None; }
        let clip = profile.bind(graph, clock)?;
        Some(Self {
            selected,
            pending: NativeAction {
                player: current.actor,
                target: selected.item,
                action_generation: graph.generation,
            },
            graph,
            clip,
            offered_callback: false,
            accepted_callback: false,
            idle_request: None,
            emitted_idle: false,
        })
    }

    /// Original PickupCtrl one-shot 2CBB40 enables this callback at
    /// an authored absolute 7/30 tick crossing, not normalized .8,
    /// and not a release, user-held button or visible drawn leaf alone.
    pub(crate) fn step(
        &mut self,
        current_actor: Weak,
        current_target: Option<Weak>,
        current_graph: GroundGraphOwner,
        dt: f32,
        profile: &LowPickup,
    ) -> Option<Frame> {
        if current_actor != self.pending.player || current_graph != self.graph
            || (!self.accepted_callback && current_target != Some(self.pending.target))
        { return None; }
        let (sample, incoming, ticks) = self.clip.frame(current_graph, dt)?;
        let item_event = if !self.offered_callback && ticks >= self.clip.threshold() {
            self.offered_callback = true;
            Some(self.pending)
        } else { None };
        let idle_fade = if self.idle_request.is_some() && !self.emitted_idle {
            profile.stationary_idle_offer(current_graph, sample, Some(sid("*idle*")))
        } else { None };
        self.emitted_idle |= idle_fade.is_some();
        Some(Frame { sample, incoming, item_event, idle_fade })
    }

    pub(crate) fn expected_event(&self, posted:NativeAction)->Option<NativeAction> {
        (self.offered_callback && !self.accepted_callback && self.pending==posted)
            .then_some(self.pending)
    }

    /// A real same-object 89F980D7 receiver acknowledgment, not a
    /// profile search result. The original 2CC42C then offers Move.
    pub(crate) fn accept_item_callback(&mut self, posted: NativeAction) -> bool {
        if !self.offered_callback || self.accepted_callback || posted != self.pending {
            return false;
        }
        self.accepted_callback = true;
        true
    }

    /// 28FE78's zero-drive path 290304→29109C→28CF40 queues logical
    /// idle, which the live low graph can consume at .8. The item
    /// acknowledgment is not this controller command. Require the
    /// caller's actual resumed Move +0x50 and same-player graph base.
    pub(crate) fn accept_go_idle(&mut self, resumed: MoveOwner, logical: u32) -> bool {
        if !self.accepted_callback || self.idle_request.is_some()
            || logical != sid("idle") || resumed.actor != self.selected.source.actor
            || resumed.base != self.selected.source.base || resumed.action <= self.selected.source.action
        { return false; }
        self.idle_request = Some(resumed);
        true
    }
}

#[test]
#[ignore = "requires mounted original UC1 low-pickup graph"]
fn mounted_low_reach_keeps_stock_event_and_logical_return_separate() -> anyhow::Result<()> {
    let mounted=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").unwrap());
    let path=mounted.ancestors().nth(4).unwrap().join(crate::uc1_player_graph::PATH);
    let profile=LowPickup::read(&std::fs::read(path)?)?;
    let graph=GroundGraphOwner{selector:sid(LowPickup::NAME),generation:4};
    let player=Weak{entity:31,generation:0};
    let item=Weak{entity:44,generation:0};
    let live=MoveOwner{actor:player,action:3,base:GroundGraphOwner{selector:sid("*idle*"),generation:1}};
    let next=MoveOwner{action:4,..live};
    let selected=Selected{source:live,item};
    let mut active=ActiveLow::bind(selected,live,graph,&profile,GroundClipClock{frames:6,fps:15.,looping:false}).unwrap();
    assert!(!active.accept_go_idle(next,sid("idle")));
    let wrong=Weak{generation:1,..item};
    assert!(active.step(player,Some(wrong),graph,0.016,&profile).is_none());
    assert!(active.step(player,Some(item),GroundGraphOwner{generation:5,..graph},0.016,&profile).is_none());
    let mut event_count=0;
    let mut when:Option<usize>=None;
    for i in 0usize..80 {
        let frame=active.step(player,if when.is_none(){Some(item)} else {None},graph,0.016,&profile).unwrap();
        assert!((0. ..=1.).contains(&frame.incoming));
        assert!(frame.sample.source_seconds>=0.);
        if let Some(posted)=frame.item_event {
            event_count+=1;
            assert!(!active.accept_item_callback(NativeAction{target:wrong,..posted}));
            assert!(active.accept_item_callback(posted));
            assert!(!active.accept_item_callback(posted));
            assert!(frame.idle_fade.is_none());
            assert!(!active.accept_go_idle(live,sid("idle")));
            assert!(!active.accept_go_idle(next,sid("*idle*")));
            when=Some(i);
        }
        if when==Some(i.saturating_sub(1))&&i>0 {
            assert!(active.accept_go_idle(next,sid("idle")));
            assert!(!active.accept_go_idle(next,sid("idle")));
        }
        if let Some(mut fade)=frame.idle_fade {
            assert_eq!(event_count,1);
            assert!(i>when.unwrap());
            assert!((fade.tick(0.1).unwrap()[0]-0.09455872).abs()<1e-6);
            for _ in 0..5 {
                let f=active.step(player,None,graph,0.016,&profile).unwrap();
                assert!(f.item_event.is_none()&&f.idle_fade.is_none());
            }
            return Ok(());
        }
    }
    anyhow::bail!("mounted native low event did not reach a distinct idle fade")
}
