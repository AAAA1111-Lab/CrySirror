// SPDX-License-Identifier: MPL-2.0
//! Original Temple first-door player IGC input and native physical tracks.
use super::*;
use crate::uc1_temple_props::DoorPart;
use crate::uc1_amazon_intro::{
    FIRST_DOOR_CUE, PLAYER, SULLIVAN, FirstDoorCartTail, CART_CRUSH_DELAY,
    DRAKE_CART_CRUSH_LINE, DRAKE_CART_LET_GO_LINE, SULLIVAN_CART_LINE,
};
const DOOR_CART_CLOSE:&str="temple-door-close-part2";
const SULLIVAN_CART_CLOSE:&str="sullivan-temple-chain-close-part2";
const DRAKE_JUMPS:&str="hero-jump-off-cart";

const OPEN_PROPS:[DoorPart;2]=[DoorPart::Door,DoorPart::Chain];
const PLAYER_OPEN:&str="hero-temple-chain-open";
const SULLIVAN_OPEN:&str="sullivan-temple-chain-open";
const SULLIVAN_HOLD:&str="sullivan-temple-chain-idlever02";
const PLAYER_CLOSE:&str="hero-temple-chain-close";
const DROP:&str="temple-door-1drop";
const HUD:u32=sid("*hud-triangle-up-down*");

#[derive(Clone,Copy)]
pub(super) struct ArticulatedBody {pub entity:u32,pub part:DoorPart}

pub(super) struct LiveDoor {
    owner:LevelSpawnPlayer,
    bodies:[(u32,u32,u64);2],
    motion:[u64;3],
    closing:bool,
    ok_to_stop:bool,
    player_row12:bool,
    contact:bool,
    exit_pending:bool,
}

pub(super) struct Handoff {
    player:LevelSpawnPlayer,
    sullivan:u32,
    generation:u64,
    bodies:[(u32,u32,u64);2],
    phase:SullivanPhase,
    pub(super) move_locked:bool,
    tail:Option<CartTail>,
    journal:Option<super::uc1_temple_journal::Journal>,
    brazier:Option<super::uc1_temple_brazier::Brazier>,
}

struct CartTail {
    source:FirstDoorCartTail,
    hold_at:f64,
    sullivan_voice:Option<crate::vox::SpeechReceipt>,
    speech:Option<crate::vox::SpeechReceipt>,
    let_go:Option<f64>,
    motion:[u64;3],
    crush:Option<super::uc1_temple_cart::Crushing>,
    reply:Option<crate::vox::SpeechReceipt>,
    jump:Option<u64>,
    pub(super) released:bool,

}

impl Handoff {
    pub(super) fn journal_look_active(&self,stage:&Stage)->bool{
        stage.binding_generation(self.sullivan)==self.generation
            && self.journal.as_ref().is_some_and(|journal|journal.look_active(stage,self.player))
    }

    pub(super) fn locks_left(&self,stage:&Stage)->bool{
        self.move_locked && stage.current_player_component()==Some(self.player)
            && stage.binding_generation(self.sullivan)==self.generation
    }
}

#[cfg(test)]
impl Handoff {
    pub(super) fn diagnostic(&self,stage:&Stage)->String{
        let phase=match self.phase {
            SullivanPhase::WaitExit{contact,pending}=>format!("wait-exit contact={contact} pending={pending}"),
            SullivanPhase::Route=>"no mounted route yet".into(),
            SullivanPhase::Walking(..)=>"walking".into(),
            SullivanPhase::Open{tracks,holding,..}=>format!("open {:?} holding={holding}",tracks),
        };
        format!("{phase}; Sullivan {:?} owner {:08x}/{} live motion {:?}, walk owner {:?}, goal {:?}",
            stage.locator(self.sullivan),self.sullivan,self.generation,stage.animations.get(&self.sullivan).map(|a|(a.clip,a.failed)),
            stage.uc1_amazon_sullivan_walk.as_ref().map(|a|a.owner),
            stage.spawner_locator(sid("position-71")))
    }
}

enum SullivanPhase {
    WaitExit {contact:bool,pending:bool},
    Route,
    Walking(f64,AmazonSullivanTrip),
    Open {arrived:f64, tracks:[Option<u64>;3], holding:bool},
}


/// The terminal script node is normally removed before the IGC update.
pub(super) fn observes_terminal(stage:&Stage,owner:u32,serial:u64,clip:u32)->bool{
    if stage.uc1_temple_first_door.as_ref().is_some_and(|door|
        (owner==PLAYER && door.motion[2]==serial && [PLAYER_OPEN,PLAYER_CLOSE].map(sid).contains(&clip))
        || door.bodies.iter().enumerate().any(|(i,(name,_,generation))|*name==owner
            && *generation==stage.binding_generation(owner) && door.motion[i]==serial
            && [OPEN_PROPS[i].clip(),OPEN_PROPS[i].closing()].map(sid).contains(&clip))) {
        return true
    }
    stage.uc1_temple_door_handoff.as_ref().is_some_and(|job|
        (clip==sid(SULLIVAN_OPEN) && owner==job.sullivan && stage.binding_generation(owner)==job.generation
            && matches!(&job.phase,SullivanPhase::Open{tracks,..} if tracks[2]==Some(serial)))
        || job.journal.as_ref().is_some_and(|j|j.watches(stage,owner,serial,clip)
            && stage.current_player_component()==Some(job.player))
        || job.brazier.as_ref().is_some_and(|b|(b.observes_travel(stage,owner,serial,clip)
            || b.observes_lighting(stage,job.sullivan,owner,serial,clip))
            && stage.current_player_component()==Some(job.player))
        || job.tail.as_ref().is_some_and(|t|
            (owner==job.sullivan && clip==sid(SULLIVAN_CART_CLOSE) && t.motion[2]==serial
                && stage.binding_generation(owner)==job.generation)
            || (owner==PLAYER && clip==sid(DRAKE_JUMPS) && t.jump==Some(serial)
                && stage.current_player_component()==Some(job.player))
            || (owner==job.bodies[0].0 && clip==sid(DOOR_CART_CLOSE) && t.motion[0]==serial
                && stage.binding_generation(owner)==job.bodies[0].2)))
}

pub(super) fn owns_clip(rig:&RigRef,clip:u32)->bool{
    match rig {
        RigRef::Player=>matches!(clip,id if id==sid(PLAYER_OPEN)||id==sid(PLAYER_CLOSE)),
        RigRef::Own(art) if art=="sullivan-amazon"=>[SULLIVAN_OPEN,SULLIVAN_HOLD,SULLIVAN_CART_CLOSE].map(sid).contains(&clip),
        RigRef::Own(art)=>OPEN_PROPS.into_iter().any(|part|
            part.art()==art && ([part.clip(),part.closing()].map(sid).contains(&clip)
                || part==DoorPart::Door && clip==sid(DOOR_CART_CLOSE))),
        _=>false,
    }
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_temple_first_door(&self,host:&mut dyn HostServices,session:&mut Session,
        world:&mut Vec<serde_json::Value>)->Result<()> {
        use crate::task::Activation;
        let Some(game)=session.game.as_ref().filter(|g|g.rt.dc.uc1) else{return Ok(())};
        if !session.plan.as_ref().is_some_and(|p|p.level=="temple-1"){return Ok(())}
        let Some(forward)=game.rt.inner.tasks.find_in_node(sid("temple-1"),sid("forward-trip")) else{return Ok(())};
        if game.rt.inner.tasks.activation(&game.rt.dc,forward)?!=Activation::Running{return Ok(())}
        let stage=&mut session.stage;
        let current=stage.current_player_component();
        let Some(owner)=current else{return Ok(())};
        let live=&stage.uc1_temple_first_door;
        let find=|side:DoorPart|->Option<(u32,u32,u64)>{
            let name=sid(side.spawner());
            let data=stage.uc1_temple_articulated.get(&name)?;
            (data.part==side && stage.visible.contains(&name)
                && stage.entities.get(&name)?.as_slice()==[data.entity]).then(||(name,data.entity,stage.binding_generation(name)))
        };
        let [Some(door),Some(chain)]=OPEN_PROPS.map(find) else{return Ok(())};
        let bodies=[door,chain];
        if live.as_ref().is_some_and(|a|a.owner!=owner || a.bodies!=bodies) {
            stage.uc1_temple_first_door=None;
            return Ok(());
        }
        let here=stage.uc1_amazon_first_door_regions.iter().any(|i|stage.player_regions.contains(i));
        if stage.uc1_temple_door_handoff.is_some() {
            return self.poll_uc1_temple_door_handoff(host,session,world,owner,bodies,here);
        }
        if !here && stage.uc1_temple_first_door.is_none(){return Ok(())}
        let Some(source)=stage.uc1_temple_door_source else{return Ok(())};
        // Original 0x69dc has no held-button shortcut. Its press age is the
        // native clock minus the oldest retained rising edge. A first pressed
        // receipt is required because a directed host can start at clock 0.
        let down=stage.pad_last_press.contains_key(&crate::pad::TRIANGLE)
            && stage.uc1_button_press_interval(1,1)<=f32::from_bits(0x3e99_999a);
        let ids=[door.0,chain.0,PLAYER];
        let mut opening=false;
        let mut dropping=false;
        let mut carry_exit=false;
        if let Some(mut action)=stage.uc1_temple_first_door.take(){
            action.exit_pending|=std::mem::replace(&mut action.contact,here)&&!here;
            let finished:[bool;3]=std::array::from_fn(|i|stage.uc1_amazon_motion_finished(ids[i],action.motion[i]));
            let admitted=(0..3).all(|i|finished[i]||stage.animations.get(&ids[i])
                .is_some_and(|a|a.serial==action.motion[i] && !a.failed));
            if action.closing {
                // The independent drop cue polls the DOOR phase below .7;
                // a retired or different clip is not an opted-in receipt.
                action.ok_to_stop|=stage.animations.get(&ids[0])
                    .filter(|a|a.serial==action.motion[0] && a.source.is_some() && !a.failed)
                    .and_then(|a|a.duration.and_then(|d|(d>0.).then(||a.elapsed(stage.now)/d)))
                    .is_some_and(|phase|phase.is_finite() && phase<f32::from_bits(0x3f33_3333));
                if finished[2] && !action.player_row12 {
                    action.player_row12=true;
                    if action.ok_to_stop && stage.uc1_npc_control_ready(SULLIVAN) {
                        let sullivan=stage.party_actor(SULLIVAN);
                        let generation=stage.binding_generation(sullivan);
                        stage.start_uc1_igc_speech(SULLIVAN,source.wants_chain_line);
                        stage.uc1_temple_door_handoff=Some(Handoff{player:owner,sullivan,generation,bodies,
                            phase:SullivanPhase::WaitExit{contact:here,pending:action.exit_pending},move_locked:false,tail:None,journal:None,brazier:None});
                        stage.log("UC1 first Temple door: stock drop admitted Sullivan; awaiting his separate region exit signal".into());
                        return Ok(())
                    }
                }
                if admitted && !finished.into_iter().all(|v|v) {
                    stage.uc1_temple_first_door=Some(action);
                }
            } else if admitted {
                // Door row22 raises its own drop on physical terminal,
                // independently of the input driver's timeout.
                dropping=!down || finished[0];
                carry_exit=action.exit_pending;
                stage.uc1_temple_first_door=Some(action);
            }
        } else if here {
            stage.uc1_display_button_hud(HUD);
            opening=down && stage.uc1_control_lock.is_none()
                && ids.iter().all(|id|!stage.animations.contains_key(id));
        }
        if !opening && !dropping{return Ok(())}
        let req=[RigRef::Own(DoorPart::Door.art().into()),RigRef::Own(DoorPart::Chain.art().into()),RigRef::Player];
        let names=if opening {[DoorPart::Door.clip(),DoorPart::Chain.clip(),PLAYER_OPEN]}
            else {[DoorPart::Door.closing(),DoorPart::Chain.closing(),PLAYER_CLOSE]};
        if !matches!(session.entity_rigs.get(&owner.entity),Some(RigRef::Player))
            || !bodies.iter().zip(&req).all(|((_,entity,_),rig)|session.entity_rigs.get(entity)==Some(rig))
        {return Ok(())}
        let door_lib=self.animation_library(host,session,&req[0],sid(names[0]),false)?;
        let chain_lib=self.animation_library(host,session,&req[1],sid(names[1]),false)?;
        let hero_lib=self.animation_library(host,session,&req[2],sid(names[2]),false)?;
        if [&door_lib,&chain_lib].into_iter().any(|l|l.looping||l.additive||l.collision_clip.is_none())
            || hero_lib.looping || hero_lib.additive || hero_lib.ap_reference.is_empty()
        {return Ok(())}
        let stage=&mut session.stage;
        let Some(ap)=chain_ap(stage,chain.0,&chain_lib) else{return Ok(())};
        let producer=Some(sid(if opening{FIRST_DOOR_CUE}else{DROP}));
        let mut serial=[0;3];
        for (i,(actor,name)) in ids.into_iter().zip(names).enumerate() {
            let options=crate::ss::Animate {
                producer, waited:true, rate:Some(if dropping && i<2 {6.}else{1.}),
                blend_in:Some(if i<2{0.}else if opening{0.3}else{0.2}),
                locator:(i==2).then_some(ap), ..Default::default()
            };
            ensure!(stage.animate(actor,sid(name),&options),"original first Temple door motion owner retired");
            serial[i]=stage.animation_token(actor);
        }
        if opening {
            // Player track row 21 is independent of the motion-waiting
            // owner. Only the real mounted door's root receives the sound.
            if let Some((at,_))=stage.joint_locator(door.0,sid("root")) {
                stage.play_uc1_positioned_sound("door-slide-open",at,
                    crate::ss::sound_natives::uc1_volume(-2.),0.);
                stage.log(format!("UC1 Temple door open audio at original root; row {:08x}",source.player_open_sound));
            }
        }
        stage.uc1_temple_first_door=Some(LiveDoor{owner,bodies,motion:serial,closing:dropping,ok_to_stop:false,player_row12:false,contact:here,exit_pending:carry_exit});
        stage.log(if opening {format!("UC1 first Temple door: accepted native recent Triangle, fired open on three original tracks (driver {:08x})",source.input_driver)}
            else {format!("UC1 first Temple door: native drop released three close tracks (driver {:08x})",source.drop_driver)});
        Ok(())
    }

    fn poll_uc1_temple_door_handoff(&self,host:&mut dyn HostServices,session:&mut Session,world:&mut Vec<serde_json::Value>,
        player:LevelSpawnPlayer,bodies:[(u32,u32,u64);2],inside:bool)->Result<()> {
        let stage=&mut session.stage;
        let Some(mut job)=stage.uc1_temple_door_handoff.take() else{return Ok(())};
        if job.player!=player || job.bodies!=bodies || stage.party_actor(SULLIVAN)!=job.sullivan
            || stage.binding_generation(job.sullivan)!=job.generation || !stage.visible.contains(&job.sullivan)
        {
            if let Some(journal)=job.journal{journal.retire(stage,job.player);}
            if let Some(mut brazier)=job.brazier{brazier.retire(stage,job.player);}
            return Ok(())
        }
        let Some(source)=stage.uc1_temple_door_source else{return Ok(())};
        let exit=match &mut job.phase {
            SullivanPhase::WaitExit{contact,pending}=>std::mem::take(pending)
                || std::mem::replace(contact,inside)&&!inside,
            _=>false,
        };
        if exit {
            let game=session.game.as_mut().context("mounted UC1 first-door session")?;
            // The original exit callback deactivates the player's cue and
            // wakes this separate track; its look row uses the chain point.
            stage.uc1_temple_first_door=None;
            game.rt.run_lambda(stage,source.sullivan_look,&[0,0,0])?;
            stage.log("UC1 first Temple door: received the original exit; Sullivan waits for the authored navigation order".into());
            job.phase=SullivanPhase::Route;
        }
        if matches!(job.phase,SullivanPhase::Route)
            && !stage.animations.contains_key(&job.sullivan)
            && stage.uc1_amazon_sullivan_walk.as_ref().is_some_and(|p|p.owner==job.sullivan)
            && let Some((start,_))=stage.locator(job.sullivan)
            && let Some(((goal,_),_))=stage.spawner_locator(source.sullivan_chain_goal)
            && let Some(route)=stage.navigation.uc1_igc_projected_path(start.into(),goal.into())
            && let Some(trip)=AmazonSullivanTrip::from_route(start,route.into_iter().map(|p|p.to_array()).collect())
        {
            job.phase=SullivanPhase::Walking(stage.now,trip);
            stage.log("UC1 first Temple door: original region exit requested Sullivan path to position-71".into());
        }
        if let SullivanPhase::Walking(started,trip)=&job.phase
            && let Some(walk)=stage.uc1_amazon_sullivan_walk.as_ref().filter(|p|p.owner==job.sullivan)
        {
            if walk.publish_trip(stage.now-*started,trip).apply(stage,job.sullivan,world) {
                job.phase=SullivanPhase::Open{arrived:stage.now,tracks:[None;3],holding:false};
                stage.log(format!("UC1 first Temple door: Sullivan reached the native projected position-71, original open row {:08x}",source.sullivan_open));
            }
        }
        if let SullivanPhase::Open{arrived,tracks,holding}=&mut job.phase {
            // Row 9 fans the same receipt out to independent tracks.
            // The door and chain wait their own clocks; Sullivan's body
            // doesn't wait for either start nor borrow their completion.
            let wait=[1.,0.1,0.];
            let blend=[0.4,0.4,0.5];
            let names=[DoorPart::Door.clip(),DoorPart::Chain.clip(),SULLIVAN_OPEN];
            let ids=[bodies[0].0,bodies[1].0,job.sullivan];
            let rigs=[RigRef::Own(DoorPart::Door.art().into()),RigRef::Own(DoorPart::Chain.art().into()),
                RigRef::Own("sullivan-amazon".into())];
            for i in 0..3 {
                if tracks[i].is_some()
                    || !crate::uc1_encounter::igc_wait_elapsed(*arrived,session.stage.now,wait[i]){continue}
                let engine=self.animation_library(host,session,&rigs[i],sid(names[i]),false)?;
                ensure!(!engine.additive && !engine.looping && (i==2 || engine.collision_clip.is_some()),
                    "original Sullivan chain-opening motion type");
                let mut options=crate::ss::Animate{producer:Some(source.sullivan_motions[i]),
                    rate:Some(1.),blend_in:Some(blend[i]),waited:true,..Default::default()};
                if i==2 {
                    let lib=self.animation_library(host,session,&rigs[1],sid(names[1]),false)?;
                    let Some(at)=chain_ap(&session.stage,bodies[1].0,&lib) else{continue};
                    options.locator=Some(at);
                }
                let stage=&mut session.stage;
                if stage.animate(ids[i],sid(names[i]),&options){
                    tracks[i]=Some(stage.animation_token(ids[i]));
                    if i==0 && let Some((at,_))=stage.joint_locator(ids[0],sid("root")) {
                        stage.play_uc1_positioned_sound("door-slide-open",at,crate::ss::sound_natives::uc1_volume(-2.),0.);
                    }
                    stage.log(format!("UC1 first Temple door: Sullivan cue started {} after {:.3}s",
                        names[i],stage.now-*arrived));
                }
            }
            if !*holding && tracks[2].is_some_and(|serial|session.stage.uc1_amazon_motion_finished(job.sullivan,serial)) {
                let hold=self.animation_library(host,session,&rigs[2],sid(SULLIVAN_HOLD),false)?;
                ensure!(!hold.additive,"stock Sullivan chain hold motion type");
                // 18CFA8/89000 compares the requested clip in this
                // object’s own bank; the Sullivan idle clip does not bind
                // to the chain actor, so its optional locator is null.
                *holding=session.stage.animate(job.sullivan,sid(SULLIVAN_HOLD),&crate::ss::Animate{
                    producer:Some(source.sullivan_motions[3]),rate:Some(1.),
                    blend_in:Some(0.4),..Default::default()
                });
                if *holding {
                    let g=session.game.as_ref().context("mounted UC1 first-door continuation")?;
                    if let Some(source)=FirstDoorCartTail::read(&g.rt.dc)? {
                        job.tail=Some(CartTail{source,hold_at:session.stage.now,sullivan_voice:None,speech:None,
                            let_go:None,motion:[0;3],crush:None,reply:None,jump:None,released:false});
                    }
                    session.stage.log("UC1 first Temple door: Sullivan holding the chain; awaiting original cart-in-position".into());
                }
            }
        }
        self.poll_uc1_temple_cart_tail(host,session,&mut job)?;
        if job.journal.is_none()
            && job.tail.as_ref().is_some_and(|tail|tail.motion[2]!=0
                && session.stage.uc1_amazon_motion_finished(job.sullivan,tail.motion[2]))
            && let Some(game)=session.game.as_ref()
            && let Some(source)=crate::uc1_amazon_intro::TempleJournalSource::read(&game.rt.dc)?
        {
            job.journal=Some(super::uc1_temple_journal::Journal::new(source,session.stage.now));
        }
        if let Some(journal)=job.journal.as_mut(){
            self.poll_uc1_temple_journal(host,session,journal,job.player)?;
        }
        if job.brazier.is_none() && job.journal.as_ref().is_some_and(|j|j.ready_to_light())
            && let Some(game)=session.game.as_ref()
            && let Some(source)=crate::uc1_amazon_intro::TempleBrazierSource::read(&game.rt.dc)?
        {
            job.brazier=Some(super::uc1_temple_brazier::Brazier::new(source));
        }
        if let Some(brazier)=job.brazier.as_mut(){
            self.poll_uc1_upper_brazier(host,session,brazier,job.sullivan,world)?;
        }
        session.stage.uc1_temple_door_handoff=Some(job);
        Ok(())
    }

    fn poll_uc1_temple_cart_tail(&self,host:&mut dyn HostServices,session:&mut Session,job:&mut Handoff)->Result<()>{
        use crate::uc1_encounter::igc_wait_elapsed;
        let Some(tail)=job.tail.as_mut().filter(|t|!t.released)else{return Ok(())};
        let stage=&mut session.stage;
        let now=stage.now;
        if tail.sullivan_voice.is_none() && igc_wait_elapsed(tail.hold_at,now,1.) {
            tail.sullivan_voice=stage.start_uc1_igc_speech(SULLIVAN,sid(SULLIVAN_CART_LINE));
        }
        if !super::uc1_temple_cart::cart_positioned(stage,job.player){return Ok(())}
        if tail.speech.is_none(){
            let Some(receipt)=stage.start_uc1_igc_speech(PLAYER,sid(DRAKE_CART_LET_GO_LINE))else{return Ok(())};
            tail.speech=Some(receipt);
            job.move_locked=true;
            stage.uc1_request_walk_mode(sid("walk"));
            stage.log(format!("UC1 first Temple door: scoped cart-in-position reached original player rows {:08x}/{:08x}",
                tail.source.clamp_input,tail.source.walk_mode));
            return Ok(())
        }
        if tail.let_go.is_none() && tail.speech.as_ref().is_some_and(|r|r.done(now,f64::INFINITY)) {
            let ids=[job.bodies[0].0,job.bodies[1].0,job.sullivan];
            let clips=[DOOR_CART_CLOSE,DoorPart::Chain.closing(),SULLIVAN_CART_CLOSE].map(sid);
            let rigs=[RigRef::Own(DoorPart::Door.art().into()),RigRef::Own(DoorPart::Chain.art().into()),
                RigRef::Own("sullivan-amazon".into())];
            for (i,(rig,clip)) in rigs.iter().zip(clips).enumerate(){
                let loaded=self.animation_library(host,session,rig,clip,false)?;
                ensure!(!loaded.additive&&!loaded.looping&&(i==2||loaded.collision_clip.is_some()),
                    "original UC1 door cart close motion");
            }
            let chain=self.animation_library(host,session,&rigs[1],sid(DoorPart::Chain.clip()),false)?;
            let stage=&mut session.stage;
            let Some(locator)=chain_ap(stage,job.bodies[1].0,&chain)else{return Ok(())};
            for (i,(id,clip)) in ids.into_iter().zip(clips).enumerate(){
                ensure!(stage.animate(id,clip,&crate::ss::Animate{
                    producer:Some(tail.source.tracks[i]),waited:true,rate:Some(1.),
                    blend_in:Some(if i<2{0.}else{0.2}),locator:(i==2).then_some(locator),..Default::default()
                }),"original UC1 cart closure actor retired");
                tail.motion[i]=stage.animation_token(id);
            }
            for (i,(name,joint)) in [("door-slide-cls","anim"),("t1-chain-door-d","root")].into_iter().enumerate(){
                if let Some((at,_))=stage.joint_locator(ids[i],sid(joint)){
                    stage.play_uc1_positioned_sound(name,at,crate::ss::sound_natives::uc1_volume(-2.),0.);
                }
            }
            tail.let_go=Some(now);
            stage.log(format!("UC1 first Temple door: original voiced let-go admitted three physical closing tracks and positioned sounds {:08x}/{:08x}",
                tail.source.sfx[0],tail.source.sfx[1]));
        }
        let Some(let_go)=tail.let_go else{return Ok(())};
        if tail.crush.is_none() && igc_wait_elapsed(let_go,now,CART_CRUSH_DELAY) {
            tail.crush=self.start_uc1_temple_cart_crush(host,session,job.player,tail.source.start_crush)?;
        }
        let stage=&mut session.stage;
        if tail.reply.is_none() && igc_wait_elapsed(let_go,now,2.) {
            tail.reply=stage.start_uc1_igc_speech(PLAYER,sid(DRAKE_CART_CRUSH_LINE));
        }
        let crushed=tail.crush.as_mut().is_some_and(|crush|crush.poll(stage));
        if tail.jump.is_none() && crushed && tail.reply.as_ref().is_some_and(|r|r.done(now,f64::INFINITY)){
            let clip=self.animation_library(host,session,&RigRef::Player,sid(DRAKE_JUMPS),false)?;
            ensure!(!clip.additive&&!clip.looping&&!clip.align.is_empty(),"original UC1 jump down from cart");
            let stage=&mut session.stage;
            if stage.animate(PLAYER,sid(DRAKE_JUMPS),&crate::ss::Animate{
                producer:Some(tail.source.jump),waited:true,rate:Some(1.),blend_in:Some(0.2),..Default::default()
            }){
                tail.jump=Some(stage.animation_token(PLAYER));
                stage.log("UC1 first Temple door: real cart-crushed and voice receipts admitted the original jump-off clip".into());
            }
        }
        let stage=&mut session.stage;
        if tail.jump.is_some_and(|serial|stage.uc1_amazon_motion_finished(PLAYER,serial))
            && stage.uc1_amazon_motion_finished(job.bodies[0].0,tail.motion[0])
        {
            job.move_locked=false;
            stage.uc1_request_walk_mode(sid("run"));
            stage.log(format!("UC1 first Temple door: independent jump and door-down receipts returned controls at {:08x}/{:08x}; journal handoff pending",
                tail.source.release_input,tail.source.run_mode));
            tail.released=true;
        }
        Ok(())
    }
}

fn chain_ap(stage:&Stage,chain:u32,clip:&LibraryClip)->Option<([f32;3],[f32;4])>{
    let (pos,quat)=stage.locator(chain)?;
    let compose=|(t,q):(glam::Vec3,glam::Quat)|glam::Mat4::from_rotation_translation(q,t);
    let ap=compose(*clip.ap_reference.first()?);
    let align=clip.align.first().copied().map_or(glam::Mat4::IDENTITY,compose);
    let placed=glam::Mat4::from_rotation_translation(glam::Quat::from_array(quat).normalize(),pos.into());
    let (_,rotation,translation)=(placed*align*ap).to_scale_rotation_translation();
    Some((translation.to_array(),rotation.to_array()))
}
