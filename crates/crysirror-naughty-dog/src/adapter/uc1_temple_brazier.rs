// SPDX-License-Identifier: MPL-2.0
//! Runtime walk and independent cameras for the original upper brazier cue.
use super::*;
use crate::uc1_amazon_intro::{TempleBrazierSource,BRAZIER,BRAZIER_FLAME,BRAZIER_MATCHBOX,PLAYER};
use crate::{uc1_particles::flame,uc1_temple_fire as fire};


use crate::uc1_amazon_intro::{BRAZIER_HINT_GOAL,BRAZIER_HINT_VOICES,SULLIVAN,TempleBrazierHintsSource};

const BRAZIER_ID:u32=sid(BRAZIER);
const TRAVEL_ID:u32=sid(BRAZIER_FLAME);
const MATCHBOX:u32=sid(BRAZIER_MATCHBOX);

const MATCHBOX_ART:&str="sullivans-matchbox";
const MATCHBOX_CLIP:u32=sid("temple-matchbox");
const SULLIVAN_CLIP:u32=sid("lighting-brazier");

pub(super) fn matchbox(s:&SpawnerRecord)->bool{
    s.name==BRAZIER_MATCHBOX && s.process_type==0x3ddf_0498
        && s.art_group.as_deref()==Some(MATCHBOX_ART) && s.parent.is_none()
}
pub(super) fn owns_clip(rig:&RigRef,clip:u32)->bool{
    matches!(rig,RigRef::Own(art) if art==MATCHBOX_ART && clip==MATCHBOX_CLIP
        || art=="sullivan-amazon" && clip==SULLIVAN_CLIP)
}

pub(super) fn physical_prop(game:&Game,s:&SpawnerRecord)->bool{
    fire::travel(s) || game.uc1_state_object(s).and_then(|graph|fire::FireSource::read(s,graph)).is_some()
}

pub(super) fn hanging_lamp(game:&Game,spawner:&SpawnerRecord)->bool{
    game.rt.dc.uc1 && game.uc1_state_object(spawner).is_some_and(|graph|fire::upper_lamp(spawner,graph))
}

#[derive(Clone, Copy, Debug)]
enum LampReaction {
    Queue(u32),
    Reacting { clip:u32, serial:u64, started:f64 },
    Fired { clip:u32, serial:u64, started:f64 },
}

pub(super) struct LiveLamp {
    entity:u32,
    generation:u64,
    on_fire:bool,
    clip:Option<u32>,
    contact:Option<fire::LampContactSource>,
    reaction:Option<LampReaction>,
}
impl LiveLamp {
    pub(super) fn birth(entity:u32,generation:u64,contact:Option<fire::LampContactSource>)->Self{
        Self{entity,generation,on_fire:false,clip:None,contact,reaction:None}
    }
    pub(super) fn observes(&self,stage:&Stage,owner:u32,clip:u32,serial:u64)->bool{
        self.owns(stage,owner) && matches!(self.reaction,
            Some(LampReaction::Reacting{clip:c,serial:s,..}|LampReaction::Fired{clip:c,serial:s,..})
                if c==clip && s==serial)
    }
    fn owns(&self,stage:&Stage,object:u32)->bool{
        stage.binding_generation(object)==self.generation && stage.visible.contains(&object)
            && stage.entities.get(&object).is_some_and(|ids|ids.as_slice()==[self.entity])
    }
}

impl Stage{
    /// An owned foreground contact only. The Attack envelope from
    /// A3C70 and the lower-case StateObject transition are different
    /// layers; don't use an inventable raw event or a global burn toggle.
    pub(super) fn uc1_lamp_joint_contact(&mut self,entity:u32,joint:usize)->bool {
        let object=fire::SCAFFOLD_LAMP;
        let Some(lamp)=self.uc1_temple_lamps.get(&object).filter(|lamp|lamp.entity==entity
            && lamp.owns(self,object) && lamp.on_fire && lamp.clip==Some(sid(fire::LAMP_BURN_CLIP))
            && lamp.reaction.is_none())else{return false};
        let Some(clip)=lamp.contact.and_then(|source|source.for_joint(joint))else{return false};
        self.uc1_temple_lamps.get_mut(&object).expect("retained lamp contact owner").reaction=Some(LampReaction::Queue(clip));
        true
    }

    pub(super) fn uc1_lamp_event(&mut self,object:u32,event:u32,args:&[u32])->bool{
        if event!=sid("set-flag") || args!=[sid("on-fire")] { return false; }
        if !self.uc1_temple_lamps.get(&object).is_some_and(|lamp|lamp.owns(self,object)){return false;}
        self.uc1_temple_lamps.get_mut(&object).expect("live lamp").on_fire=true;
        true
    }
}

impl NaughtyDogVm{
    pub(super) fn poll_uc1_hanging_lamps(&self,host:&mut dyn HostServices,session:&mut Session)->Result<()>{
        use crate::task::Activation;
        if session.stage.uc1_temple_lamps.is_empty(){return Ok(())}
        self.poll_uc1_lamp_contact(host,session)?;
        let rt=&session.game.as_ref().context("stock Temple hanging-lamp tasks")?.rt;
        let complete=rt.inner.tasks.find_in_node(sid("temple-1"),sid("door-1"))
            .map(|task|rt.inner.tasks.activation(&rt.dc,task)).transpose()?==Some(Activation::Complete);
        let next=session.stage.uc1_temple_lamps.iter().filter_map(|(&object,lamp)|{
            let clip=sid(if complete||lamp.on_fire{fire::LAMP_BURN_CLIP}else{fire::LAMP_IDLE_CLIP});
            (lamp.owns(&session.stage,object)&&lamp.reaction.is_none()&&lamp.clip!=Some(clip)).then_some((object,clip))
        }).collect::<Vec<_>>();
        for (object,clip) in next {
            let bank=RigRef::Own(fire::BRAZIER_ART.into());
            let lib=self.animation_library(host,session,&bank,clip,false)?;
            ensure!(lib.looping&&!lib.additive,"original hanging-lamp loop");
            let stage=&mut session.stage;
            if !stage.animate(object,clip,&crate::ss::Animate{rate:Some(1.),..Default::default()}){continue;}
            let lamp=stage.uc1_temple_lamps.get_mut(&object).expect("live lamp");
            lamp.clip=Some(clip);
            // The original burning-state entry sets on-fire even when
            // the entry predicate was completed door-1, not a flag event.
            if clip==sid(fire::LAMP_BURN_CLIP){lamp.on_fire=true;}
            stage.log(format!("UC1 Temple hanging lamp {object:08x}: original loop {clip:08x}"));
        }
        Ok(())
    }

    fn poll_uc1_lamp_contact(&self,host:&mut dyn HostServices,session:&mut Session)->Result<()> {
        use crate::uc1_encounter::igc_wait_elapsed;
        let object=fire::SCAFFOLD_LAMP;
        let Some(reaction)=session.stage.uc1_temple_lamps.get(&object)
            .filter(|lamp|lamp.owns(&session.stage,object)).and_then(|l|l.reaction)else{return Ok(())};
        let now=session.stage.now;
        match reaction {
            LampReaction::Queue(clip)=>{
                let bank=RigRef::Own(fire::BRAZIER_ART.into());
                let lib=self.animation_library(host,session,&bank,clip,false)?;
                ensure!(!lib.looping&&!lib.additive,"original Temple lamp directional contact motion");
                let stage=&mut session.stage;
                if stage.animate(object,clip,&crate::ss::Animate{rate:Some(1.),blend_in:Some(0.),waited:true,..Default::default()}){
                    let serial=stage.animation_token(object);
                    let lamp=stage.uc1_temple_lamps.get_mut(&object).expect("live lamp");
                    lamp.clip=Some(clip);
                    lamp.reaction=Some(LampReaction::Reacting {clip,serial,started:now});
                    stage.log(format!("UC1 Temple scaffold lamp: original directional attack animation {clip:08x} at {now:.3}s"));
                }
            }
            LampReaction::Reacting{clip,serial,started} if igc_wait_elapsed(started,now,1.5)=>{
                let stage=&mut session.stage;
                let issued=stage.uc1_scaffold_event(crate::uc1_temple_scaffold::OBJECT,crate::uc1_temple_scaffold::EVENT,&[]);
                let lamp=stage.uc1_temple_lamps.get_mut(&object).expect("live lamp blast timer");
                lamp.reaction=Some(LampReaction::Fired {clip,serial,started:now});
                stage.log(format!("UC1 Temple scaffold lamp: original explode2 hit-event delivered={issued} at {now:.3}s"));
            }
            LampReaction::Fired{serial,started,..} if session.stage.uc1_amazon_motion_finished(object,serial)
                || igc_wait_elapsed(started,now,3.)=>{
                session.stage.uc1_temple_lamps.get_mut(&object).expect("live lamp recovery").reaction=None;
            }
            _=>{},
        }
        Ok(())
    }
}

pub(super) struct PublishedFlame {
    entity:u32,
    generation:u64,
    source:flame::Live,
    package:VfsPath,
    textures:[VfsPath;6],
    draws:[Option<u32>;6],
    light:Option<flame::FlickerEmission>,
    point_ramp_bound:bool,
    point:Option<(u32,[f32;3],LightSpec)>,
}
#[cfg(test)]
impl PublishedFlame{
    pub(super) fn light_receipt(&self)->Option<flame::FlickerEmission>{ self.light }
    pub(super) fn diagnostic(&self)->(usize,Option<i64>,Option<[f32;3]>,[Option<u32>;6]){
        let (n,t,p)=self.source.diagnostic();
        (n,t,p,self.draws)
    }
}

/// The path and the standing controller use separate geometry. At the
/// second native waypoint the projected path begins directly above
/// Sullivan's planted foot (same XZ, NAV roughly 0.148m higher). Advance
/// along the real portals, not an impossible purely vertical first step.
pub(super) fn ground_path(stage:&Stage,start:[f32;3],route:&[glam::Vec3])->Option<AmazonSullivanTrip>{
    const UC1_PROJECTION_HEIGHT:f32=1.;
    let p=glam::Vec3::from_array(start);
    let first=*route.first()?;
    let horizontal=glam::Vec2::new(first.x-p.x,first.z-p.z).length_squared();
    if horizontal>1e-12 || (first.y-p.y).abs()<0.001 {
        return AmazonSullivanTrip::from_route(start,route.iter().map(|v|v.to_array()).collect());
    }
    if (first.y-p.y).abs()>UC1_PROJECTION_HEIGHT ||
        !stage.ground.contact_at(p.x,p.z,p.y+0.035).is_some_and(|(y,_)|(y-p.y).abs()<=0.035)
    {return None;}
    let supported=route.iter().skip(1).map(|v|{
        let (y,_)=stage.ground.contact_at(v.x,v.z,v.y+0.035)?;
        if (v.y-y).abs()>UC1_PROJECTION_HEIGHT{return None;}
        Some([v.x,y,v.z])
    }).collect::<Option<Vec<_>>>()?;
    AmazonSullivanTrip::from_route(start,supported)
}

// The stock lambda activates a separate IGC. It may outlive the door
// props and earlier camera blocks; ownership is the same actor/spawn only.
pub(super) struct BrazierHints {
    source:TempleBrazierHintsSource,
    sullivan:u32,
    generation:u64,
    player:LevelSpawnPlayer,
    phase:HintPhase,
}
enum HintPhase {
    Start,
    FindRoute,
    Walking(f64,AmazonSullivanTrip),
    Say(usize),
    Wait(usize,f64),
}

#[derive(Clone, Copy, Default)]
enum DoorStory {
    #[default]
    Unlit,
    Lighting { generation:u64, animation:u64 },
    Wait3(f64),
    Wait4(f64),
    TaskDispatched,
    Complete,
}

pub(super) struct Brazier {
    source:TempleBrazierSource,
    next:usize,
    walking:Option<(f64,AmazonSullivanTrip)>,
    arrived:Option<f64>,
    camera_step:u8,
    lit_at:Option<f64>,
    player_locked:bool,
    applied_look:bool,
    route_rejected:Option<usize>,
    train:Option<(u32,u64,u64)>,
    ignition:bool,
    travel_done:bool,
    door_story:DoorStory,
}

impl Brazier{
    pub(super) fn new(source:TempleBrazierSource)->Self{
        Self{source,next:0,walking:None,arrived:None,camera_step:0,lit_at:None,player_locked:false,applied_look:false,route_rejected:None,train:None,ignition:false,travel_done:false,door_story:DoorStory::Unlit}
    }
    pub(super) fn observes_lighting(&self,stage:&Stage,sullivan:u32,owner:u32,serial:u64,clip:u32)->bool{
        owner==sullivan && clip==SULLIVAN_CLIP
            && matches!(self.door_story,DoorStory::Lighting{generation,animation}
                if animation==serial && stage.binding_generation(owner)==generation)
    }

    pub(super) fn observes_travel(&self,stage:&Stage,owner:u32,serial:u64,clip:u32)->bool{
        owner==TRAVEL_ID && clip==sid(fire::TRAVEL_CLIP)
            && self.train.is_some_and(|(entity,generation,expected)|expected==serial
                && stage.binding_generation(owner)==generation && stage.entities.get(&owner).is_some_and(|v|v.as_slice()==[entity]))
    }

    pub(super) fn retire(&mut self,stage:&mut Stage,owner:LevelSpawnPlayer){
        if self.player_locked && stage.uc1_control_lock==Some(owner){stage.uc1_control_lock=None;}
        self.player_locked=false;
        for name in ["cam-brazier-2","cam-brazier-3"] {
            if stage.uc1_camera.live_fixed(sid(name)).is_some(){
                stage.uc1_camera_command(crate::uc1_camera::Command::Disable{spawner:sid(name),seconds:0.5},None);
            }
        }
        if stage.visible.contains(&MATCHBOX){stage.kill(MATCHBOX);}
    }
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_upper_brazier(&self,host:&mut dyn HostServices,session:&mut Session,
        cue:&mut Brazier,sullivan:u32,world:&mut Vec<serde_json::Value>)->Result<()>{
        use crate::uc1_encounter::igc_wait_elapsed;
        let stage=&mut session.stage;
        let now=stage.now;
        if cue.arrived.is_none(){
            if !cue.applied_look {
                let game=session.game.as_mut().context("upper brazier director original runtime")?;
                game.rt.run_lambda(stage,cue.source.look,&[0,0,0])?;
                cue.applied_look=true;
            }
            let goals=["igc-sullivan-pos-21","position-131"];
            if cue.next==goals.len(){
                cue.arrived=Some(now);
                stage.log("UC1 upper brazier: original Sullivan path completed both native movement orders".into());
                return Ok(())
            }
            let Some(walk)=stage.uc1_amazon_sullivan_walk.as_ref().filter(|w|w.owner==sullivan)else{return Ok(())};
            if let Some((start,trip))=cue.walking.as_ref(){
                if walk.publish_trip(now-*start,trip).apply(stage,sullivan,world){
                    stage.log(format!("UC1 upper brazier: original nav {} arrived at {:.3}s after {:.3}s",
                        goals[cue.next],now,now-*start));
                    cue.walking=None;
                    cue.next+=1;
                }
                return Ok(())
            }
            if let Some((start,_))=stage.locator(sullivan)
                && let Some(((goal,_),_))=stage.spawner_locator(sid(goals[cue.next]))
            {
                let route=stage.navigation.uc1_igc_projected_path(start.into(),goal.into());
                let trip=route.as_deref().and_then(|path|ground_path(stage,start,path));
                if let Some(trip)=trip{
                    stage.log(format!("UC1 upper brazier: native move row {:08x} to {} at {:.3}s ({:.3}m, {:?} -> {:?})",
                        cue.source.move_rows[cue.next],goals[cue.next],now,trip.path.last().unwrap().0,start,goal));
                    cue.walking=Some((now,trip));
                }else if cue.route_rejected!=Some(cue.next){
                    cue.route_rejected=Some(cue.next);
                    stage.log(format!("UC1 upper brazier: no usable route {} {:?} -> {:?}; portals {:?}",
                        goals[cue.next],start,goal,route));
                }
            }
            return Ok(())
        }
        let start=cue.arrived.context("original upper-brazier route receipt")?;
        if cue.camera_step<3 {
            let (delay,rows)=match cue.camera_step {
                0=>(0.,&cue.source.camera[0..1]),
                1=>(3.,&cue.source.camera[1..3]),
                _=>(8.,&cue.source.camera[3..4]),
            };
            if igc_wait_elapsed(start,now,delay) {
                let game=session.game.as_mut().context("upper brazier original camera director")?;
                for &row in rows {game.rt.run_lambda(stage,row,&[0,0,0])?;}
                match cue.camera_step {
                    0=>{
                        cue.player_locked=stage.uc1_control_event(PLAYER,sid("disable-all-controls"),&[]);
                        stage.uc1_request_walk_mode(sid("walk"));
                    }
                    2=>{
                        if cue.player_locked { stage.uc1_control_event(PLAYER,sid("enable-all-controls"),&[]); }
                        cue.player_locked=false;
                        stage.uc1_request_walk_mode(sid("run"));
                    }
                    _=>{},
                }
                stage.log(format!("UC1 upper brazier: original camera row set {} at {:.3}s",cue.camera_step,now-start));
                cue.camera_step+=1;
            }
        }
        if cue.lit_at.is_none()&&igc_wait_elapsed(start,now,1.){
            let Some((at,_))=stage.spawner_locator(sid("position-129"))else{return Ok(())};
            let Some(entity)=stage.entities.get(&MATCHBOX).filter(|v|v.len()==1).map(|v|v[0])
                .filter(|_|stage.spawners.get(&MATCHBOX).is_some_and(matchbox))else{return Ok(())};
            let prop=RigRef::Own(MATCHBOX_ART.into());
            let actor=RigRef::Own("sullivan-amazon".into());
            if session.entity_rigs.get(&entity)!=Some(&prop){return Ok(())}
            let matchbox_lib=self.animation_library(host,session,&prop,MATCHBOX_CLIP,false)?;
            let sullivan_lib=self.animation_library(host,session,&actor,SULLIVAN_CLIP,false)?;
            if [matchbox_lib,sullivan_lib].into_iter().any(|c|c.looping||c.additive||c.ap_reference.is_empty()){
                return Ok(())
            }
            let stage=&mut session.stage;
            stage.place(MATCHBOX,at.0,at.1);
            if !stage.spawn(MATCHBOX){return Ok(())}
            for (actor,clip,row,blend) in [(sullivan,SULLIVAN_CLIP,cue.source.motions[0],0.4),
                (MATCHBOX,MATCHBOX_CLIP,cue.source.motions[1],0.)] {
                ensure!(stage.animate(actor,clip,&crate::ss::Animate{
                    producer:Some(row),waited:true,rate:Some(1.),blend_in:Some(blend),locator:Some(at),..Default::default()
                }),"original upper-brazier torch owner retired");
            }
            cue.door_story=DoorStory::Lighting {
                generation:stage.binding_generation(sullivan),animation:stage.animation_token(sullivan),
            };
            cue.lit_at=Some(now);
            stage.log(format!("UC1 upper brazier: authored lighting-now ({:08x}) started both distinct matchbox/Sullivan poses; flame producer pending",
                cue.source.lights_from));
        }
        self.poll_uc1_brazier_fire(host,session,cue)?;
        self.poll_uc1_brazier_door_story(session,cue,sullivan)
    }

    fn poll_uc1_brazier_door_story(&self,session:&mut Session,cue:&mut Brazier,sullivan:u32)->Result<()>{
        use crate::task::Activation;
        use crate::uc1_encounter::igc_wait_elapsed;
        let stage=&mut session.stage;
        let now=stage.now;
        match cue.door_story {
            DoorStory::Lighting{generation,animation} if animation!=0
                && stage.binding_generation(sullivan)==generation
                && stage.uc1_amazon_motion_finished(sullivan,animation) =>
            {
                cue.door_story=DoorStory::Wait3(now);
                stage.log(format!("UC1 upper brazier: original Sullivan lighting clip reached terminal at {now:.3}s; waiting on its own track"));
            }
            DoorStory::Wait3(at) if igc_wait_elapsed(at,now,3.) => { cue.door_story=DoorStory::Wait4(now); }
            DoorStory::Wait4(at) if igc_wait_elapsed(at,now,4.) => {
                let Some(game)=session.game.as_mut().filter(|g|g.rt.dc.uc1)else{return Ok(())};
                let graph=&game.rt.inner.tasks;
                let Some(door)=graph.find_in_node(sid("temple-1"),sid("door-1"))else{return Ok(())};
                if graph.activation(&game.rt.dc,door)?!=Activation::Running {return Ok(())}
                game.rt.run_lambda(stage,cue.source.doors_task,&[0;3])?;
                cue.door_story=DoorStory::TaskDispatched;
                stage.log(format!("UC1 upper brazier: original door-1 task-complete row {:08x} invoked at {now:.3}s",
                    cue.source.doors_task));
                Self::activate_uc1_brazier_hints(game,stage,cue,sullivan)?;
            }
            DoorStory::TaskDispatched => {
                let Some(game)=session.game.as_ref()else{return Ok(())};
                Self::activate_uc1_brazier_hints(game,stage,cue,sullivan)?;
            }
            _=>{},
        }
        Ok(())
    }

    fn activate_uc1_brazier_hints(game:&Game,stage:&mut Stage,cue:&mut Brazier,sullivan:u32)->Result<()> {
        if !game.rt.inner.tasks.uc1_named_task_complete(&game.rt.dc,"temple-1-door-1")? {
            return Ok(())
        }
        cue.door_story=DoorStory::Complete;
        let Some(player)=stage.current_player_component()else{return Ok(())};
        let Some(source)=TempleBrazierHintsSource::read(&game.rt.dc)?else{return Ok(())};
        if stage.uc1_temple_brazier_hints.is_none() {
            stage.uc1_temple_brazier_hints=Some(BrazierHints {
                source,sullivan,generation:stage.binding_generation(sullivan),player,phase:HintPhase::Start,
            });
            stage.log(format!("UC1 upper brazier: original activation row {:08x} queued separate Sullivan hints",cue.source.hints));
        }
        Ok(())
    }

    pub(super) fn poll_uc1_temple_brazier_hints(&self,session:&mut Session,world:&mut Vec<serde_json::Value>)->Result<()> {
        use crate::uc1_encounter::igc_wait_elapsed;
        let stage=&mut session.stage;
        let Some(mut hint)=stage.uc1_temple_brazier_hints.take()else{return Ok(())};
        if !session.plan.as_ref().is_some_and(|p|p.level=="temple-1")
            || stage.current_player_component()!=Some(hint.player)
            || stage.party_actor(SULLIVAN)!=hint.sullivan
            || stage.binding_generation(hint.sullivan)!=hint.generation
            || !stage.visible.contains(&hint.sullivan)
        { return Ok(()) }
        let now=stage.now;
        match &hint.phase {
            HintPhase::Start => {
                use crate::task::Activation;
                let game=session.game.as_mut().context("stock Temple hints director still mounted")?;
                let graph=&game.rt.inner.tasks;
                let Some(task)=graph.find_in_node(sid("temple-1"),sid("burn-scaffold"))else{return Ok(())};
                match graph.activation(&game.rt.dc,task)? {
                    Activation::Running => {
                        game.rt.run_lambda(stage,hint.source.message,&[0;3])?;
                        hint.phase=HintPhase::FindRoute;
                    }
                    Activation::Complete=>return Ok(()),
                    _=>{},
                }
            }
            HintPhase::FindRoute => {
                if let Some((start,_))=stage.locator(hint.sullivan)
                    && let Some(((goal,_),_))=stage.spawner_locator(sid(BRAZIER_HINT_GOAL))
                {
                    let path=stage.navigation.uc1_igc_projected_path(start.into(),goal.into());
                    if let Some(trip)=path.as_deref().and_then(|p|ground_path(stage,start,p)) {
                        stage.log(format!("UC1 Temple brazier hints: native move row {:08x} to {} at {now:.3}s",
                            hint.source.move_to,BRAZIER_HINT_GOAL));
                        hint.phase=HintPhase::Walking(now,trip);
                    }
                }
            }
            HintPhase::Walking(start,trip) => {
                let publication=stage.uc1_amazon_sullivan_walk.as_ref().filter(|w|w.owner==hint.sullivan)
                    .map(|w|w.publish_trip(now-*start,trip));
                if publication.is_some_and(|walk|walk.apply(stage,hint.sullivan,world)) {
                    stage.log(format!("UC1 Temple brazier hints: authored done-walking before dialogue at {now:.3}s"));
                    hint.phase=HintPhase::Say(0);
                }
            }
            HintPhase::Say(i) => {
                // igc-say is not awaited: the original waits its next
                // explicit duration even if a speech asset is unavailable.
                let line=BRAZIER_HINT_VOICES[*i];
                let admitted=stage.start_uc1_igc_speech(SULLIVAN,sid(line)).is_some();
                stage.log(format!("UC1 Temple brazier hints: authored voice {line} row {:08x} at {now:.3}s admitted={admitted}",
                    hint.source.voice[*i]));
                hint.phase=HintPhase::Wait(*i,now);
            }
            HintPhase::Wait(i,at) if igc_wait_elapsed(*at,now,[15.,20.,4.][*i]) => {
                if *i==2 {
                    stage.log(format!("UC1 Temple brazier hints: authored audio-done at {now:.3}s"));
                    return Ok(())
                }
                hint.phase=HintPhase::Say(i+1);
            }
            _=>{},
        }
        stage.uc1_temple_brazier_hints=Some(hint);
        Ok(())
    }

    fn poll_uc1_brazier_fire(&self,host:&mut dyn HostServices,session:&mut Session,cue:&mut Brazier)->Result<()>{
        use crate::uc1_encounter::igc_wait_elapsed;
        let Some(start)=cue.lit_at else{return Ok(())};
        let now=session.stage.now;
        if !cue.ignition && igc_wait_elapsed(start,now,3.){
            let Some(game)=session.game.as_ref() else{return Ok(())};
            let stage=&session.stage;
            let Some(source)=stage.spawners.get(&BRAZIER_ID).and_then(|s|
                game.uc1_state_object(s).and_then(|graph|fire::FireSource::read(s,graph)))else{return Ok(())};
            let Some(&[entity])=stage.entities.get(&BRAZIER_ID).map(Vec::as_slice)else{return Ok(())};
            let Some((at,q))=stage.locator(BRAZIER_ID)else{return Ok(())};
            if stage.visible.contains(&BRAZIER_ID) || session.entity_rigs.get(&entity)!=Some(&RigRef::Own(fire::BRAZIER_ART.into())){return Ok(())}
            let generation=stage.binding_generation(BRAZIER_ID);
            let clip=self.animation_library(host,session,&RigRef::Own(fire::BRAZIER_ART.into()),source.animation,false)?;
            if clip.looping||clip.additive{return Ok(())}
            // Locators are already rebased to the current task for simulation.
            // The original emitter register stores the authored world transform;
            // the live packet subtracts task origin exactly once at projection.
            let native_position=glam::Vec3::from_array(at)+session.task_origin;
            let source=flame::Live::new(native_position.to_array(),q,
                (BRAZIER_ID as u16).wrapping_mul(7853).wrapping_add(13849),now)
                .context("native brazier flame locator")?;
            let (package,textures)=self.upload_uc1_brazier_primary(host,session)?;
            let stage=&mut session.stage;
            ensure!(stage.animate(BRAZIER_ID,sid(fire::BURN_CLIP),&crate::ss::Animate{
                producer:Some(cue.source.ignite),rate:Some(1.),..Default::default()
            }),"native invisible brazier burn actor");
            let point_ramp_bound=package_path(&session.mount,"post")
                .ok_or_else(||anyhow::anyhow!("stock post package missing"))
                .and_then(|p|Ok(session.mount.open(&p)?))
                .and_then(|reader|flame::point_ramp_contract(reader.as_ref()));
            let point_ramp_bound=match point_ramp_bound {
                Ok(())=>true,
                Err(error)=>{stage.log(format!("UC1 Temple point light not admitted: {error:#}"));false}
            };
            session.uc1_brazier_color=Some(PublishedFlame{entity,generation,source,package,textures,
                draws:[None;6],light:None,point_ramp_bound,point:None});
            cue.ignition=true;
            stage.log(format!("UC1 upper brazier: burn event {:08x} admitted original hidden actor and color producer",cue.source.ignite));
        }
        if cue.train.is_none() && !cue.travel_done && igc_wait_elapsed(start,now,5.){
            let stage=&session.stage;
            let Some(&[entity])=stage.entities.get(&TRAVEL_ID).map(Vec::as_slice)
                .filter(|_|stage.spawners.get(&TRAVEL_ID).is_some_and(fire::travel))else{return Ok(())};
            let rig=RigRef::Own(fire::TRAVEL_ART.into());
            let motion=sid(fire::TRAVEL_CLIP);
            if session.entity_rigs.get(&entity)!=Some(&rig){return Ok(())}
            let clip=self.animation_library(host,session,&rig,motion,false)?;
            if clip.looping||clip.additive{return Ok(())}
            let stage=&mut session.stage;
            if !stage.spawn(TRAVEL_ID){return Ok(())}
            if stage.animate(TRAVEL_ID,motion,&crate::ss::Animate{producer:Some(cue.source.motions[2]),
                waited:true,rate:Some(1.),blend_in:Some(0.4),..Default::default()}){
                cue.train=Some((entity,stage.binding_generation(TRAVEL_ID),stage.animation_token(TRAVEL_ID)));
                stage.log(format!("UC1 upper brazier: authored travelling fire motion {:08x} is live",cue.source.motions[2]));
            }
        }
        if let Some((entity,generation,serial))=cue.train{
            let stage=&mut session.stage;
            if stage.binding_generation(TRAVEL_ID)==generation
                && stage.entities.get(&TRAVEL_ID).is_some_and(|e|e.as_slice()==[entity])
                && stage.uc1_amazon_motion_finished(TRAVEL_ID,serial)
            {
                let game=session.game.as_mut().context("original travelling fire lamp dispatch")?;
                for row in cue.source.lamp_flags {game.rt.run_lambda(stage,row,&[0,0,0])?;}
                cue.train=None;
                cue.travel_done=true;
                stage.log("UC1 upper brazier: travelling fire reached terminal; four original lamp lambda calls".into());
            }
        }
        Ok(())
    }

    fn upload_uc1_brazier_primary(&self,host:&mut dyn HostServices,session:&mut Session)->Result<(VfsPath,[VfsPath;6])>{
        if session.uc1_particle_bank.is_none(){
            let dc=session.modules.as_ref().context("original UC1 particle module archive")?;
            session.uc1_particle_bank=Some(crate::uc1_particles::Bank::parse(&crate::game::ModuleSource::read(
                dc,crate::uc1_particles::MODULE)?)?);
        }
        let mounted=package_path(&session.mount,"particle").context("original Temple particle art package")?;
        let reader=session.mount.open(&mounted)?;
        let loaded=crate::mesh::Loaded::read(reader.as_ref(),PACKAGE_LIMIT)?;
        let table=loaded.directory.items.iter().find(|i|i.kind=="MATERIAL_TABLE_1").context("original Temple particle materials")?;
        let all=crate::uc1_particles::materials(&loaded,table.payload_offset as usize,
            &flame::MATERIALS.map(|(_,mat,_)|mat).into_iter().collect())?;
        let mut pending=Vec::new();
        let task=(||->Result<_>{
            let mut upload=|bytes:&[u8]|->Result<VfsPath>{
                session.next_model+=1;
                let path=host.upload_model(self.client,0x4e44_0000+session.next_model,bytes)?;
                pending.push(path.clone());
                Ok(path)
            };
            let mut texture=Vec::with_capacity(6);
            let mut exact=None;
            for (name,mat,id) in flame::MATERIALS{
                let shader=all.get(&mat).and_then(|m|m.passes.iter().find_map(|p|p.flame_wgsl.as_deref()))
                    .context("original Temple flame primary shader")?;
                ensure!(exact.is_none_or(|s|s==shader),"Temple flame material program split");
                exact=Some(shader);
                let input=crate::uc1_particles::native_particle_texture(&loaded,reader.as_ref(),id,name,[128,128],8)?;
                texture.push(upload(&input.packed)?);
            }
            let package=upload(&flame::package(exact.context("original Temple flame shader")?)?)?;
            Ok((package,texture.try_into().map_err(|_|anyhow::anyhow!("Temple native texture count"))?))
        })();
        if task.is_err(){for asset in pending {host.release_model(self.client,&asset)?;}}
        task
    }

    pub(super) fn clear_uc1_brazier_color(&self,host:&mut dyn HostServices,session:&mut Session,
        world:&mut Vec<serde_json::Value>)->Result<()>{
        let Some(prior)=session.uc1_brazier_color.take()else{return Ok(())};
        for id in prior.draws.into_iter().flatten(){world.push(json!({"op":"despawn","id":id}));}
        if let Some((id,..))=prior.point{world.push(json!({"op":"despawn","id":id}));}
        host.release_model(self.client,&prior.package)?;
        for t in prior.textures{host.release_model(self.client,&t)?;}
        Ok(())
    }

    pub(super) fn update_uc1_brazier_color(&self,host:&mut dyn HostServices,session:&mut Session,
        camera:&serde_json::Value,world:&mut Vec<serde_json::Value>)->Result<()>{
        use crate::render_settings::read_uc1_mist;
        let Some(live)=session.uc1_brazier_color.as_ref()else{return Ok(())};
        if session.stage.binding_generation(BRAZIER_ID)!=live.generation
            || session.stage.entities.get(&BRAZIER_ID).is_none_or(|e|e.as_slice()!=[live.entity])
            || session.stage.visible.contains(&BRAZIER_ID)
            || session.plan.as_ref().is_none_or(|p|p.level!="temple-1")
        { return self.clear_uc1_brazier_color(host,session,world); }
        let frame=(||{
            let game=session.game.as_ref().filter(|g|g.rt.dc.uc1)?;
            let group=session.uc1_particle_bank.as_ref()?.group(flame::GROUP)?;
            let camera=crysirror_scene::Camera::deserialize(camera).ok()?;
            let registers=(||{
                let (a,b)=session.stage.render_override.or(session.stage.uc1_camera_render.choice)?;
                let lookup=|id|read_uc1_mist(&game.rt.dc,id).ok().flatten();
                let first=lookup(a)?;
                if let Some((b,t))=b {first.blend(lookup(b)?,t)} else {Some(first)}
            })();
            Some((group,camera,registers))
        })();
        let live=session.uc1_brazier_color.as_mut().unwrap();
        let mut active=[false;6];
        live.light=None;
        if let Some((group,camera,registers))=frame{
            let eye=glam::Vec3::from_array(camera.eye);
            live.light=live.source.sample_flicker(group,(eye+session.task_origin).to_array(),session.stage.now)?;
            live.source.sample(group,eye,session.task_origin,session.stage.now)?;
            if let (Some(light),Some(rows))=(registers,live.source.rows(&camera,session.task_origin)){
                let look=glam::Vec3::from_array(camera.target);
                let vp=camera.projection(SCREEN[0] as f32/SCREEN[1] as f32)
                    *glam::Mat4::look_at_rh(eye,look,glam::Vec3::from_array(camera.up));
                for (i,row) in rows.into_iter().enumerate(){
                    let Some(packet)=flame::packet(live.package.relative(),live.textures[i].relative(),vp,&row,light)?
                        else{continue};
                    active[i]=true;
                    if let Some(id)=live.draws[i]{
                        world.push(json!({"op":"set_program","id":id,"program":packet}));
                    }else{
                        session.next_model+=1;let id=0x100+session.next_model;
                        world.push(json!({"op":"spawn","entity":{"id":id,"name":format!("UC1 Temple native flame primary {}",i),
                            "geometry":crysirror_scene::model::Geometry::Program(packet)}}));
                        live.draws[i]=Some(id);
                    }
                }
            }
        }
        // Type 6 copies the live RGB verbatim at 0x555c / 0x5620 /
        // 0x567c / 0x5684. The camera distance factor written to
        // stack+32 by 0x8010 is not read by this case; unlike quads,
        // this light does not go black just because Drake is close.
        let point=live.light.filter(|p|live.point_ramp_bound && p.cull_radius>=0.01
            && p.rgb.iter().any(|c|*c>0.)).map(|p|{
                let local=(glam::Vec3::from_array(p.world_center)-session.task_origin).to_array();
                let spec=LightSpec{shape:LightShape::Point,color:p.rgb,intensity:1.,
                    range:p.cull_radius,falloff:Falloff::LinearRamp256,..Default::default()};
                (local,spec)
            });
        if let Some((local,spec))=point{
            spec.validate()?;
            let id=if let Some((id,at,old))=live.point.as_ref(){
                if at!=&local{world.push(json!({"op":"set_transform","id":id,"transform":{"translation":local}}));}
                if old!=&spec{world.push(json!({"op":"set_light","id":id,"light":spec}));}
                *id
            }else{
                session.next_model+=1;
                let id=0x100+session.next_model;
                world.push(json!({"op":"spawn","entity":{"id":id,"name":"UC1 Temple native type-6 flicker light",
                    "transform":{"translation":local},"light":spec}}));
                id
            };
            live.point=Some((id,local,spec));
        }else if let Some((id,..))=live.point.take(){
            world.push(json!({"op":"despawn","id":id}));
        }
        for (i,seen) in active.into_iter().enumerate(){
            if !seen && let Some(id)=live.draws[i].take(){world.push(json!({"op":"despawn","id":id}));}
        }
        Ok(())
    }
}
