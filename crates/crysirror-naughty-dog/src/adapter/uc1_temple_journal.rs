// SPDX-License-Identifier: MPL-2.0
//! Temple brazier contextual Journal, after the original first-door tail.
use super::*;
use crate::uc1_amazon_intro::{
    TempleJournalSource,BRAZIER_JOURNAL_HUD,BRAZIER_JOURNAL_PROP,BRAZIER_JOURNAL_REGION,
    PLAYER,SULLIVAN,SULLIVAN_CART_POST_LINES,PLAYER_JOURNAL_LEAD_LINES,
    PLAYER_JOURNAL_READING_LINE,SULLIVAN_JOURNAL_READING_LINE,
};
use crate::vox::SpeechReceipt;

const BOOK:u32=sid(BRAZIER_JOURNAL_PROP);
const BOOK_ART:&str="drake-journal-temple-b";
const HERO_READ:u32=sid("hero-read-journal");
const HERO_IDLE:u32=sid("hero-read-journal-idle");
const BOOK_READ:u32=sid("journal-read-journal");
// 195BA0 maps the raw pad to a script priority word. Sullivan's
// callback tests 0x20 (physical CellPad L2 at report word 3, bit 1).
// The Journal cue tests 0x800 (Select: report word 2, bit 1).
// These gates intentionally do not use the same physical button.
const LOOK_BUTTON:u32=0x20;
const BOOK_BUTTON:u32=0x800;

pub(super) fn placement(s:&SpawnerRecord)->bool{
    s.name==BRAZIER_JOURNAL_PROP && s.process_type==0x4003493a
        && s.art_group.as_deref()==Some(BOOK_ART) && s.parent.is_none()
}

pub(super) fn owns_clip(rig:&RigRef,clip:u32)->Option<&'static str>{
    match rig {
        RigRef::Player if [HERO_READ,HERO_IDLE].contains(&clip)=>Some("proto.pak"),
        RigRef::Own(art) if art==BOOK_ART && clip==BOOK_READ=>Some("drake-journal-temple-b.pak"),
        _=>None,
    }
}

pub(super) struct Journal {
    source:TempleJournalSource,
    phase:Phase,
    lead_at:Option<f64>,
    read_at:Option<f64>,
    dialogue:ReadingDialogue,
}

#[derive(Default)]
enum ReadingDialogue{
    #[default]
    NotYet,
    Drake(SpeechReceipt),
    WaitSullivan(f64),
    Done,
}

enum Phase {
    WaitCompanion(f64,u8),
    CompanionVoice(SpeechReceipt,u8),
    Offer,
    Lead(u8,Option<SpeechReceipt>),
    Ready,
    Opening{entity:u32,generation:u64,hero:u64,book:u64},
    Reading{entity:u32,generation:u64},
    Closing{entity:u32,generation:u64,frame:f64,pending:u8},
    Closed,
}

impl Journal {
    pub(super) fn new(source:TempleJournalSource,now:f64)->Self{
        Self{source,phase:Phase::WaitCompanion(now,0),lead_at:None,read_at:None,
            dialogue:ReadingDialogue::NotYet}
    }
    pub(super) fn watches(&self,stage:&Stage,owner:u32,serial:u64,clip:u32)->bool{
        matches!(self.phase,Phase::Opening{hero,book,entity,generation}
            if (owner==PLAYER && hero==serial && clip==HERO_READ)
            || (owner==BOOK && book==serial && clip==BOOK_READ && stage.binding_generation(BOOK)==generation
                && stage.entities.get(&BOOK).is_some_and(|v|v.as_slice()==[entity])))
    }
    pub(super) fn ready_to_light(&self)->bool{
        matches!(self.phase,Phase::Closed) && matches!(self.dialogue,ReadingDialogue::Done)
    }

    fn poll_dialogue(&mut self,stage:&mut Stage){
        use crate::uc1_encounter::igc_wait_elapsed;
        let (Some(lead),Some(read))=(self.lead_at,self.read_at)else{return};
        let now=stage.now;
        match &self.dialogue {
            ReadingDialogue::NotYet=>{
                let ready=lead+2.;
                // Row 78's wait starts when Drake's separate lead-in was
                // activated. Row 80's wait is after both that and reading.
                if igc_wait_elapsed(ready.max(read),now,2.)
                    && let Some(line)=stage.start_uc1_igc_speech(PLAYER,sid(PLAYER_JOURNAL_READING_LINE))
                {self.dialogue=ReadingDialogue::Drake(line);}
            }
            ReadingDialogue::Drake(line) if line.done(now,f64::INFINITY)=>{
                self.dialogue=ReadingDialogue::WaitSullivan(now);
            }
            ReadingDialogue::WaitSullivan(at) if igc_wait_elapsed(*at,now,1.)=>{
                // Row 83 says rather than IGC-says: enqueue but no voice
                // receipt on this track. Row 84 instead waits for book exit.
                if stage.say(SULLIVAN,sid(SULLIVAN_JOURNAL_READING_LINE)){
                    self.dialogue=ReadingDialogue::Done;
                }
            }
            _=>{},
        }
    }

    pub(super) fn owns_controls(&self)->bool{
        matches!(self.phase,Phase::Opening{..}|Phase::Reading{..}|Phase::Closing{..})
    }

    pub(super) fn look_active(&self,stage:&Stage,owner:LevelSpawnPlayer)->bool{
        // Retail igc-set-journal-look-active sets the current instance's
        // +0xa0 bit28 before book birth. Scope its presentation mirror
        // to the live original child/authoritative player; no other IGCs.
        let (entity,generation)=match self.phase {
            Phase::Opening{entity,generation,..}|Phase::Reading{entity,generation}
                |Phase::Closing{entity,generation,..}=>(entity,generation),
            _=>return false,
        };
        stage.current_player_component()==Some(owner)
            && stage.uc1_control_lock==Some(owner)
            && stage.visible.contains(&BOOK)
            && stage.binding_generation(BOOK)==generation
            && stage.entities.get(&BOOK).is_some_and(|v|v.as_slice()==[entity])
    }

    pub(super) fn retire(&self,stage:&mut Stage,owner:LevelSpawnPlayer){
        if !self.owns_controls(){return;}
        if let Phase::Opening{entity,generation,..}|Phase::Reading{entity,generation}
            |Phase::Closing{entity,generation,..}=self.phase {
            if stage.binding_generation(BOOK)==generation && stage.entities.get(&BOOK).is_some_and(|v|v.as_slice()==[entity]){
                stage.stop_animation(BOOK,0,0.);
                stage.kill(BOOK);
            }
        }
        if stage.uc1_control_lock==Some(owner){stage.uc1_control_lock=None;}
    }
}

pub(super) fn may_open(session:&Session,owner:LevelSpawnPlayer)->bool{
    let stage=&session.stage;
    if stage.player_state().is_some_and(|s|[sid("Move"),sid("IdleAmbient")].contains(&s)){return true}
    // BCUS98103 OldPlayer has no DC1 anim-player module, so the
    // sequel adapter's shared action field normally says Normal here.
    // Admit only this native door-tail run receipt plus a live grounded
    // ordinary OldPlayer. Do not make Normal a synonym for Move.
    stage.player_state()==Some(sid("Normal"))
        && stage.current_player_component()==Some(owner)
        && stage.uc1_walk_policy==Some((owner,sid("run")))
        && session.uc1_neutral_idle.is_some() && session.uc1_ground_graphs.is_some()
        && stage.uc1_control_lock.is_none() && !stage.animations.contains_key(&PLAYER)
        && !session.player_hidden && session.death.is_none()
        && session.player.as_ref().is_some_and(|p|
            p.entity==Some(owner.entity) && p.controls && p.anim.is_none() && p.fall==0.
            && p.air_top.is_none() && p.grip.is_none() && p.wall_rope.is_none()
            && stage.ground.contact_at(p.position[0],p.position[2],p.position[1]+0.035)
                .is_some_and(|(y,_)|(y-p.position[1]).abs()<=0.035))
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_temple_journal(&self,host:&mut dyn HostServices,session:&mut Session,
        journal:&mut Journal,owner:LevelSpawnPlayer)->Result<()>{
        use crate::uc1_encounter::igc_wait_elapsed;
        let normal_pose=may_open(session,owner);
        let stage=&mut session.stage;
        let here=stage.player_regions.iter().any(|&i|stage.regions.get(i)
            .is_some_and(|(r,_)|r.name==BRAZIER_JOURNAL_REGION));
        let rising=stage.pad.script_button_words()[0];
        let look_button=rising==LOOK_BUTTON;
        let book_button=rising==BOOK_BUTTON;
        let now=stage.now;
        journal.poll_dialogue(stage);
        match &mut journal.phase {
            Phase::WaitCompanion(start,i) if igc_wait_elapsed(*start,now,if *i==0{2.25}else{1.})=>{
                if *i==0 {
                    let game=session.game.as_mut().context("Temple journal native runtime")?;
                    game.rt.run_lambda(stage,journal.source.companion_look,&[0,0,0])?;
                }
                if *i<2 {
                    if let Some(receipt)=stage.start_uc1_igc_speech(SULLIVAN,sid(SULLIVAN_CART_POST_LINES[*i as usize])){
                        journal.phase=Phase::CompanionVoice(receipt,*i);
                    }
                } else if stage.spawner_locator(sid("position-129")).is_some(){
                    journal.phase=Phase::Offer;
                    stage.log(format!("UC1 Temple journal: original Sullivan cue offered position-129; waiting for rising L2 in original region ({:08x})",journal.source.offer));
                }
            }
            Phase::CompanionVoice(voice,i) if voice.done(now,f64::INFINITY)=>{
                journal.phase=Phase::WaitCompanion(now,*i+1);
            }
            Phase::Offer if look_button && here=>{
                journal.lead_at=Some(now);
                journal.phase=Phase::Lead(0,None);
                stage.log(format!("UC1 Temple journal: scoped L2 enabled original Drake two-line lead-in ({:08x})",journal.source.activate));
            }
            Phase::Lead(i,receipt)=>{
                if receipt.as_ref().is_some_and(|voice|voice.done(now,f64::INFINITY)){
                    *i+=1;
                    *receipt=None;
                }
                if *i==2{
                    journal.phase=Phase::Ready;
                    stage.log("UC1 Temple journal: both original lead-in receipts enabled the regional Journal HUD".into());
                }
                else if receipt.is_none(){
                    *receipt=stage.start_uc1_igc_speech(PLAYER,sid(PLAYER_JOURNAL_LEAD_LINES[*i as usize]));
                }
            }
            Phase::Ready if here && normal_pose=>{
                let Some(&book)=stage.entities.get(&BOOK).and_then(|v|v.as_slice().first())
                    .filter(|_|stage.spawners.get(&BOOK).is_some_and(placement))else{return Ok(())};
                let book_rig=RigRef::Own(BOOK_ART.into());
                if session.entity_rigs.get(&book)!=Some(&book_rig) || stage.visible.contains(&BOOK){return Ok(())}
                stage.uc1_display_button_hud(BRAZIER_JOURNAL_HUD);
                if !book_button || stage.uc1_control_lock.is_some() || stage.animations.contains_key(&PLAYER){return Ok(())}
                let hero=self.animation_library(host,session,&RigRef::Player,HERO_READ,false)?;
                let idle=self.animation_library(host,session,&RigRef::Player,HERO_IDLE,false)?;
                let prop=self.animation_library(host,session,&book_rig,BOOK_READ,false)?;
                if hero.looping||hero.additive || !idle.looping || prop.additive{return Ok(())}
                let Some((ap,q))=hero.ap_reference.first().copied()else{return Ok(())};
                let stage=&mut session.stage;
                let Some((at,rot))=stage.locator(PLAYER)else{return Ok(())};
                let original=glam::Quat::from_array(rot).normalize();
                let target=glam::Vec3::from_array(at)+original*ap;
                let rotation=(original*q).normalize();
                // Pre-position the hidden prop at the exact reader AP before
                // showing it. Do not flash the remote staging spawner.
                stage.place(BOOK,target.to_array(),rotation.to_array());
                if !stage.spawn(BOOK){return Ok(())}
                let generation=stage.binding_generation(BOOK);
                let _=stage.uc1_control_event(PLAYER,sid("disable-all-controls"),&[]);
                ensure!(stage.animate(PLAYER,HERO_READ,&crate::ss::Animate{producer:Some(journal.source.layers[0]),
                    waited:true,rate:Some(1.),blend_in:Some(0.2),..Default::default()}),"stock Temple reader lost live owner");
                ensure!(stage.animate(BOOK,BOOK_READ,&crate::ss::Animate{producer:Some(journal.source.layers[1]),
                    rate:Some(1.),blend_in:Some(0.2),locator:Some((target.to_array(),rotation.to_array())),..Default::default()}),
                    "stock Temple book lost live owner");
                journal.read_at=Some(now);
                journal.phase=Phase::Opening{
                    entity:book,generation,hero:stage.animation_token(PLAYER),book:stage.animation_token(BOOK)};
                stage.log("UC1 Temple journal: original Select opened the mounted book and admitted Drake's reader animation".into());
            }
            Phase::Opening{entity,generation,hero,book}=> {
                if stage.binding_generation(BOOK)!=*generation || !stage.visible.contains(&BOOK)
                    || stage.entities.get(&BOOK).is_none_or(|ids|ids.as_slice()!=[*entity]){return Ok(())}
                if stage.uc1_amazon_motion_finished(PLAYER,*hero)
                    && (stage.animations.get(&BOOK).is_some_and(|a|a.serial==*book&&a.source.is_some())
                        || stage.uc1_amazon_motion_finished(BOOK,*book))
                    && stage.animate(PLAYER,HERO_IDLE,&crate::ss::Animate{producer:Some(journal.source.layers[2]),
                        rate:Some(1.),blend_in:Some(0.),..Default::default()})
                {
                    journal.phase=Phase::Reading{entity:*entity,generation:*generation};
                    stage.log("UC1 Temple journal: real Drake animation terminal admitted original reader idle".into());
                }
            }
            Phase::Reading{entity,generation}=> {
                stage.uc1_display_button_hud(BRAZIER_JOURNAL_HUD);
                if book_button{
                    journal.phase=Phase::Closing{entity:*entity,generation:*generation,frame:now,pending:2};
                }
            }
            Phase::Closing{frame,pending,..} if *frame<now=>{
                *frame=now;
                *pending-=1;
                if *pending==0{
                    journal.retire(stage,owner);
                    stage.stop_animation(PLAYER,0,0.);
                    journal.phase=Phase::Closed;
                    stage.log("UC1 Temple journal: native Select retired the book after two frames and restored control; lighting cue not yet admitted".into());
                }
            }
            _=>{},
        }
        Ok(())
    }
}
