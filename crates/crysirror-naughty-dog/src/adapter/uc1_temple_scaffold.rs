// SPDX-License-Identifier: MPL-2.0
//! Mounted Temple 1 scaffold's native foreground receiver and body lifetime.
use super::*;
use crate::uc1_temple_scaffold as stock;

pub(super) struct Mount {
    pub(super) pose: Uc1GatePose,
    pub(super) initial: Vec<crate::collision::Object>,
    terminal: crate::collision::Object,
    restored: bool,
}

impl Mount {
    pub(super) fn read(session:&Session,bag:&crate::mesh::Loaded,rig:&crate::skeleton::Skeleton)->Result<Self>{
        ensure!((rig.hash,rig.animation_bank)==(0x3a76_d858,0x315),"stock Temple 1 scaffold receiver rig");
        let rt=&session.game.as_ref().context("stock Temple scaffold graph")?.rt;
        let graph=&rt.inner.tasks;
        let restored=graph.uc1_named_task_complete(&rt.dc,stock::TASK)?
            || graph.find_in_node(sid("temple-1-return"),sid("return-trip"))
                .map(|at|graph.activation(&rt.dc,at)).transpose()?==Some(crate::task::Activation::Running);
        let (initial,terminal)=crate::collision::uc1_temple_scaffold_shapes(bag)?;
        let initial=uc1_bound_prop_collision(rig,initial)?;
        let pose=uc1_frozen_prop_pose(bag,rig,if restored{stock::BURN}else{stock::IDLE},if restored{1.}else{0.})?;
        Ok(Self{pose,initial,terminal,restored})
    }

    pub(super) fn install(&self,stage:&mut Stage,entity:u32,world:glam::Mat4,visible:bool) {
        let shape=if self.restored{std::slice::from_ref(&self.terminal)}else{&self.initial};
        stage.ground.add_art_collision(entity,shape,world.to_cols_array(),visible);
        if !self.restored {stage.ground.pose_body(entity,&self.pose.palette);}
        stage.poses.insert(stock::OBJECT,world);
        stage.uc1_temple_scaffold=Some(Live{entity,generation:stage.binding_generation(stock::OBJECT),
            world,terminal:self.terminal.clone(),phase:if self.restored{Phase::Settled}else{Phase::Idle}});
    }
}

pub(super) fn owns_clip(rig:&RigRef,clip:u32)->bool {
    matches!(rig,RigRef::Own(art) if art==stock::ART && clip==sid(stock::BURN))
}

#[derive(Clone,Copy,Debug,PartialEq)]
enum Phase { Idle, Requested, Burning(u64), Cooling(f64), Settled }

pub(super) struct Live {
    entity:u32,
    generation:u64,
    world:glam::Mat4,
    terminal:crate::collision::Object,
    phase:Phase,
}

impl Live {
    fn owns(&self,stage:&Stage)->bool {
        stage.binding_generation(stock::OBJECT)==self.generation && stage.visible.contains(&stock::OBJECT)
            && stage.entities.get(&stock::OBJECT).is_some_and(|ids|ids.as_slice()==[self.entity])
    }
    pub(super) fn observes(&self,stage:&Stage,owner:u32,clip:u32,serial:u64)->bool {
        owner==stock::OBJECT && clip==sid(stock::BURN) && self.owns(stage) && self.phase==Phase::Burning(serial)
    }
}

impl Stage {
    pub(super) fn uc1_scaffold_event(&mut self,owner:u32,event:u32,args:&[u32])->bool {
        if owner!=stock::OBJECT || event!=stock::EVENT || !args.is_empty() {return false}
        if !self.uc1_temple_scaffold.as_ref().is_some_and(|live|live.owns(self)){return false}
        let live=self.uc1_temple_scaffold.as_mut().expect("live scaffold receiver");
        if live.phase==Phase::Idle{live.phase=Phase::Requested;}
        true
    }
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_temple_scaffold(&self,host:&mut dyn HostServices,session:&mut Session)->Result<()> {
        use crate::{task::Activation,uc1_encounter::igc_wait_elapsed};
        let Some(mut live)=session.stage.uc1_temple_scaffold.take()else{return Ok(())};
        if !live.owns(&session.stage) {return Ok(())}
        let now=session.stage.now;
        match live.phase {
            Phase::Requested => {
                let rt=&session.game.as_ref().context("live Temple 1 scaffold game")?.rt;
                let at=rt.inner.tasks.find_in_node(sid("temple-1"),stock::EVENT).context("stock burn-scaffold task")?;
                let active=rt.inner.task==Some(at) && rt.inner.tasks.activation(&rt.dc,at)?==Activation::Running;
                if active {
                    let motion=self.animation_library(host,session,&RigRef::Own(stock::ART.into()),sid(stock::BURN),false)?;
                    ensure!(!motion.looping&&!motion.additive,"stock Temple scaffold burn animation");
                    let stage=&mut session.stage;
                    if stage.animate(stock::OBJECT,sid(stock::BURN),&crate::ss::Animate{
                        rate:Some(1.),blend_in:Some(0.),blend_out:Some(0.),waited:true,..Default::default()
                    }){
                        live.phase=Phase::Burning(stage.animation_token(stock::OBJECT));
                        // StateObject burn entry completes its foreground
                        // task, not the later animation-overflow callback.
                        let rt=&mut session.game.as_mut().context("Temple scaffold task owner")?.rt;
                        rt.finish_task(stage,at,true)?;
                        if rt.inner.task_change.is_none() && let Some(next)=rt.inner.tasks.next(at)
                            && rt.inner.tasks.activation(&rt.dc,next)?==Activation::Eligible
                        {rt.inner.task_change=Some(next);}
                        stage.uc1_temple_brazier_hints=None;
                        stage.log(format!("UC1 Temple scaffold: native burn entry at {now:.3}s completes burn-scaffold; moving body retained"));
                    }else{live.phase=Phase::Idle;}
                }else{live.phase=Phase::Idle;}
            }
            Phase::Burning(serial) if session.stage.uc1_amazon_motion_finished(stock::OBJECT,serial)=>{
                live.phase=Phase::Cooling(now);
                session.stage.log(format!("UC1 Temple scaffold: original burn animation overflow at {now:.3}s"));
            }
            Phase::Cooling(at) if igc_wait_elapsed(at,now,1.)=>{
                session.stage.ground.add_art_collision(live.entity,std::slice::from_ref(&live.terminal),live.world.to_cols_array(),true);
                live.phase=Phase::Settled;
                session.stage.log(format!("UC1 Temple scaffold: named col-end replaces only the native body at {now:.3}s"));
            }
            _=>{},
        }
        session.stage.uc1_temple_scaffold=Some(live);
        Ok(())
    }
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="uses retail Temple 1 burn-scaffold checkpoint and scoped native event receiver, not a lamp hit test"]
fn uc1_temple_scaffold_native_receiver_holds_body_until_overflow_delay()->Result<()> {
    directed_scaffold(false)
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="starts at an exact owned original lamp collider, not a controller firing input"]
fn uc1_temple_scaffold_source_lamp_reacts_and_dispatches_original_link()->Result<()> {
    directed_scaffold(true)
}

#[cfg(all(test,feature="runtime"))]
fn directed_scaffold(lamp_contact:bool)->Result<()> {
    const CLIENT:ClientId=ClientId(1);
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root=disc.ancestors().nth(4).context("installed PS3 game directory")?;
    let scratch=std::env::temp_dir().join(format!("crysirror-uc1-native-scaffold-{}",std::process::id()));
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    std::fs::create_dir(&scratch)?;
    let scratch=Scratch(scratch);
    let p:crysirror_runtime::model::Project=serde_json::from_value(json!({
        "schema":2,"name":"UC1 Temple 1 stock scaffold","content_revision":"1","canvas":[1280,720],
        "assets":"PS3_GAME","clients":[{"name":"transport","adapter":"crysirror-script-v1","game":"transport","program":[]}]
    }))?;
    let mut runtime=crysirror_runtime::runtime::Runtime::with_asset_root(p,root,&scratch.0,
        crysirror_runtime::AdapterRegistry::default())?;
    let mut vm=NaughtyDogVm::new(CLIENT,Config{title:Some("uc1".into()),task:Some("temple-1/burn-scaffold".into()),
        ..Default::default()})?;
    let mut owner=None;
    let mut start=None;
    let mut overflow=None;
    let mut saw_skin=false;
    let mut lamp_start=None;
    let mut expected_lamp_clip=None;
    let mut saw_main_floor_camera=false;
    let mut follow_lens=None;
    let mut follow_evidence=None;
    for _ in 0..500 {
        runtime.tick(50,InputFrame::default())?;
        vm.step(&mut runtime.host,InputFrame::default(),1_000_000)?;
        runtime.tick(0,InputFrame::default())?;
        let Some(s)=vm.state.as_mut().filter(|s|s.started&&s.pending.is_empty())else{continue};
        let live=s.stage.uc1_temple_scaffold.as_ref()
            .with_context(||format!("mounted stock scaffold (logs {:?})",s.stage.log))?;
        assert!(live.owns(&s.stage),"physical entity must be alive and visible");
        let rt=&s.game.as_ref().context("mounted UC1 task ledger")?.rt;
        let complete=rt.inner.tasks.uc1_named_task_complete(&rt.dc,stock::TASK)?;
        let (entity,generation,phase)=(live.entity,live.generation,live.phase);
        let coll=s.stage.ground.uc1_binding_state(entity);
        if let Some(camera)=s.stage.uc1_camera.selected()
            .filter(|selected|selected.request.spawner==sid("cam_temple1_mainfloor-1"))
        {
            assert_eq!((camera.request.mode,camera.request.seconds),(sid("follow"),2.));
            saw_main_floor_camera=true;
            follow_evidence=Some((s.stage.uc1_follow_background.keys().cloned().collect::<Vec<_>>(),
                s.stage.uc1_follow_background_incomplete,
                s.player.as_ref().map(|p|(p.uc1_follow_manual,p.position,p.fall,p.controls,p.uc1_follow_birth.is_some())),
                s.stage.uc1_follow_stock_focus.map(|(_,p)|p),s.stage.uc1_follow_manual_trace.as_ref().map(|trace|trace.frames),
                s.stage.uc1_follow_manual_trace_attempted,
            ));
            if let Some(trace)=s.stage.uc1_follow_manual_trace.as_ref().filter(|t|t.owner==camera)
                && let (Some(packet),Some(published))=(trace.latest,trace.published_at)
                && published==s.stage.now
            {
                assert!(trace.frames>=1);
                assert!(packet.position.iter().all(|x|x.is_finite()));
                assert!((1.0..179.0).contains(&packet.fov));
                follow_lens=Some((packet.position,packet.fov,trace.frames));
            }
        }
        if owner.is_none(){
            assert_eq!(coll,Some((true,16)));
            assert_eq!(phase,Phase::Idle);
            assert!(!complete);
            assert!(!s.stage.uc1_scaffold_event(stock::OBJECT,stock::EVENT,&[0]),"no other signature");
            assert!(!s.stage.uc1_scaffold_event(0,stock::EVENT,&[]),"no unowned collider");
            if lamp_contact {
                use crate::uc1_temple_fire::{LAMP_BURN_CLIP,LAMP_JOINTS,SCAFFOLD_LAMP};
                if s.stage.foreground_animation(SCAFFOLD_LAMP)!=Some(sid(LAMP_BURN_CLIP)){continue}
                let lamp=s.stage.entities[&SCAFFOLD_LAMP][0];
                assert_eq!(s.stage.ground.uc1_binding_state(lamp),Some((true,32)));
                let joint=(0..32).find_map(|index|{
                    let [a,b,c]=s.stage.ground.uc1_test_body_triangle(lamp,index)?.map(glam::Vec3::from_array);
                    let center=(a+b+c)/3.;
                    let normal=(b-a).cross(c-a).try_normalize()?;
                    let (t,joint)=s.stage.ground.uc1_foreground_joint_hit(lamp,center+normal*0.02,normal*-0.04)??;
                    (t>0. && t<1.).then_some(joint?).filter(|j|*j==5+index/8)
                }).context("normal-facing real lamp joint in mounted position")?;
                expected_lamp_clip=Some(sid(&format!("burning-hit-{}",LAMP_JOINTS[joint-5])));
                assert!(!s.stage.uc1_lamp_joint_contact(lamp,4));
                assert!(!s.stage.uc1_lamp_joint_contact(entity,joint));
                assert!(s.stage.uc1_lamp_joint_contact(lamp,joint));
                assert!(!s.stage.uc1_lamp_joint_contact(lamp,joint),"a second packet cannot reenter the same active state");
            } else {
                // Test only the exact native receiver, not an upstream producer.
                s.stage.native_event(stock::OBJECT,stock::EVENT,&[]);
            }
            owner=Some((entity,generation));
            continue;
        }
        assert_eq!(owner,Some((entity,generation)));
        if let Some(clip)=expected_lamp_clip && !complete {
            if let Some(reaction)=s.stage.animations.get(&crate::uc1_temple_fire::SCAFFOLD_LAMP)
                .filter(|anim|anim.source.is_some() && anim.clip==clip)
            {
                lamp_start.get_or_insert(reaction.start);
            }
            assert_eq!(coll,Some((true,16)));
        }
        if lamp_contact && start.is_none() && complete {
            let delay=s.stage.now-lamp_start.context("actual authored directional lamp animation")?;
            assert!((1.45..=1.56).contains(&delay),"native 1.5s lamp timer, measured {delay}");
            eprintln!("Mounted owned lamp joint selected original skin and sent the linking event after {delay:.3}s");
        }
        match phase {
            Phase::Burning(serial)=>{
                assert!(complete,"original task completes on burn-state entry");
                start.get_or_insert(s.stage.now);
                saw_skin|=s.stage.animations.get(&stock::OBJECT).is_some_and(|a|a.serial==serial
                    && a.source.is_some() && a.clip==sid(stock::BURN) && !a.failed);
                assert_eq!(coll,Some((true,16)),"do not swap while the native burn is running");
            }
            Phase::Cooling(at)=>{
                overflow.get_or_insert(at);
                assert!((6.4..=6.7).contains(&(at-start.context("real burn start")?)));
                assert_eq!(coll,Some((true,16)),"fire-wait must retain the initial body");
            }
            Phase::Settled=>{
                let elapsed=s.stage.now-overflow.context("native overflow receipt")?;
                assert!((1. ..=1.06).contains(&elapsed),"authored fire-wait is 1s, saw {elapsed}");
                assert!(complete && saw_skin);
                assert!(saw_main_floor_camera,"original main-floor Follow2 request must have reached camera arbitration");
                let lens=follow_lens.with_context(||format!("original main-floor Follow2 lens must be published on a stationary tick, last evidence {follow_evidence:?}"))?;
                eprintln!("Mounted Temple 1 Follow2 lens: eye {:?}, FOV {:.3}, frames {}",lens.0,lens.1,lens.2);
                assert_eq!(coll,Some((true,38)));
                assert!(rt.inner.task.is_some_and(|at|rt.inner.tasks.nodes[at.0].subnodes[at.1].id==sid("calendar")));
                eprintln!("Mounted exact scaffold receiver: burn task→calendar preserved body {entity}, real animation, then 16→38 native triangles after {elapsed:.3}s post-overflow");
                return Ok(())
            }
            _=>{},
        }
    }
    anyhow::bail!("Temple scaffold did not reach authored terminal: {:?}",vm.state.as_ref().map(|s|&s.stage.log))
}

use crate::uc1_temple_scaffold::calendar_pillar as pillar;

pub(super) struct PillarMount {
    pub(super) pose:Uc1GatePose,
    initial:Vec<crate::collision::Object>,
    terminal:Vec<crate::collision::Object>,
    restored:bool,
}
impl PillarMount {
    pub(super) fn read(session:&Session,bag:&crate::mesh::Loaded,rig:&crate::skeleton::Skeleton)->Result<Self>{
        ensure!((rig.hash,rig.animation_bank)==(0xf676_6d4c,785),"stock Calendar pillar skin");
        let rt=&session.game.as_ref().context("Calendar pillar original state")?.rt;
        let restored=rt.inner.tasks.uc1_named_task_complete(&rt.dc,"temple-1-calendar")?;
        let (initial,terminal)=crate::collision::uc1_temple_calendar_pillar_shapes(bag)?;
        let initial=uc1_bound_prop_collision(rig,initial)?;
        let pose=uc1_frozen_prop_pose(bag,rig,if restored{pillar::FALL}else{pillar::IDLE},if restored{1.}else{0.})?;
        Ok(Self{pose,initial,terminal,restored})
    }

    pub(super) fn install(&self,stage:&mut Stage,entity:u32,world:glam::Mat4,visible:bool){
        let geometry=if self.restored{&self.terminal}else{&self.initial};
        stage.ground.add_uc1_art_collision(entity,geometry,world.to_cols_array(),visible);
        if !self.restored{stage.ground.pose_body(entity,&self.pose.palette);}
        stage.poses.insert(pillar::OBJECT,world);
        stage.uc1_calendar_pillar=Some(Pillar{entity,world,generation:stage.binding_generation(pillar::OBJECT),
            terminal:self.terminal.clone(),reaction:None,phase:if self.restored{PillarPhase::Restored}else{PillarPhase::Idle}});
    }
}

pub(super) fn owns_pillar_clip(rig:&RigRef,clip:u32)->bool{
    matches!(rig,RigRef::Own(art) if art==pillar::ART)&&clip==sid(pillar::FALL)
}

#[derive(Clone,Copy,Debug,PartialEq)]
enum PillarPhase {Idle,Requested,Fall{at:f64,motion:u64},Shake{motion:u64},Settled,Enabled,Restored,Disabled}

pub(super) struct Pillar {
    entity:u32,
    generation:u64,
    world:glam::Mat4,
    terminal:Vec<crate::collision::Object>,
    phase:PillarPhase,
    reaction:Option<PillarPlayerReaction>,
}

struct PillarPlayerReaction {
    owner:LevelSpawnPlayer,
    serial:u64,
    voice:Option<crate::vox::SpeechReceipt>,
}

impl Pillar {
    fn owns(&self,stage:&Stage)->bool{
        stage.binding_generation(pillar::OBJECT)==self.generation
            && stage.visible.contains(&pillar::OBJECT)
            && stage.entities.get(&pillar::OBJECT).is_some_and(|ids|ids.as_slice()==[self.entity])
    }

    pub(super) fn observes(&self,stage:&Stage,actor:u32,motion:u64,clip:u32)->bool{
        actor==pillar::OBJECT && clip==sid(pillar::FALL) && self.owns(stage)
            && matches!(self.phase,PillarPhase::Fall{motion:expected,..}|PillarPhase::Shake{motion:expected} if expected==motion)
    }

    pub(super) fn observes_player(&self,stage:&Stage,actor:u32,serial:u64,clip:u32)->bool{
        actor==sid("player") && clip==sid(crate::uc1_amazon_intro::CALENDAR_PILLAR_REACTION_CLIP)
            && self.owns(stage) && self.reaction.as_ref().is_some_and(|r|r.voice.is_none() && serial==r.serial
                && stage.current_player_component()==Some(r.owner))
    }

}

/// Only the already-admitted native descent may publish its overflow.
pub(super) struct LadderMotion {
    actor:u32,
    actor_generation:u64,
    actor_entity:u32,
    pillar:(u32,u64),
    player:LevelSpawnPlayer,
    serial:u64,
}
impl LadderMotion {
    pub(super) fn observes(&self,stage:&Stage,actor:u32,serial:u64,clip:u32)->bool {
        actor==self.actor && serial==self.serial && clip==sid(crate::uc1_amazon_intro::CALENDAR_LADDER_CLIP)
            && stage.current_player_component()==Some(self.player)
            && stage.binding_generation(actor)==self.actor_generation
            && stage.visible.contains(&actor)
            && stage.entities.get(&actor).is_some_and(|ids|ids.as_slice()==[self.actor_entity])
            && stage.uc1_calendar_pillar.as_ref().is_some_and(|p|p.owns(stage)
                && (p.entity,p.generation)==self.pillar && p.phase==PillarPhase::Settled)
    }
}

impl NaughtyDogVm {
    /// Admit the located VFS clip only for the live actor after the
    /// independently verified approach receipt. This method has no
    /// player movement, fallback warp, spline IO, or task transition.
    pub(super) fn uc1_calendar_descent_at_arrival(&self,host:&mut dyn HostServices,s:&mut Session,
        arrived:(u32,u64))->Result<Option<u64>>
    {
        use crate::uc1_amazon_intro::{CALENDAR_LADDER_AP,CALENDAR_LADDER_CLIP,
            CALENDAR_LADDER_START,CalendarLadderSource,SULLIVAN};
        let stage=&s.stage;
        if stage.uc1_calendar_ladder_motion.is_some() {return Ok(None)}
        let actor=stage.party_actor(SULLIVAN);
        if arrived!=(actor,stage.binding_generation(actor)) || !stage.visible.contains(&actor)
            || stage.spawners.get(&actor).and_then(|x|x.art_group.as_deref())!=Some("sullivan-amazon")
        {return Ok(None)}
        let Some(player)=stage.current_player_component()else{return Ok(None)};
        let Some(&[actor_entity])=stage.entities.get(&actor).map(Vec::as_slice)else{return Ok(None)};
        let Some(body)=stage.uc1_calendar_pillar.as_ref().filter(|p|p.owns(stage)&&p.phase==PillarPhase::Settled)
            else{return Ok(None)};
        if stage.uc1_calendar_ladder_offer!=Some((body.entity,body.generation,pillar::LADDER))
            || !stage.inactive_splines.contains(&pillar::SPLINE)
            || !s.loaded_uc1_packages.contains("temple-2-ingame")
        {return Ok(None)}
        let Some((_,_))=stage.spawner_locator(sid(CALENDAR_LADDER_START))else{return Ok(None)};
        let Some((reference,_))=stage.spawner_locator(sid(CALENDAR_LADDER_AP))else{return Ok(None)};
        let pillar=(body.entity,body.generation);
        let rt=&s.game.as_ref().context("original Calendar descent director")?.rt;
        let Some(live)=rt.inner.task else{return Ok(None)};
        if rt.inner.tasks.find_in_node(sid("temple-1"),sid("calendar"))!=Some(live) {return Ok(None)}
        let Some(source)=CalendarLadderSource::read(&rt.dc)?else{return Ok(None)};
        let clip=sid(CALENDAR_LADDER_CLIP);
        let library=self.animation_library(host,s,&RigRef::Own("sullivan-amazon".into()),clip,false)?;
        ensure!(!library.additive && !library.looping && library.fps==30. && !library.align.is_empty()
            && !library.ap_reference.is_empty(),"exact original Calendar descent AP");
        if !s.stage.animate(actor,clip,&crate::ss::Animate{producer:Some(source.rows[5]),rate:Some(1.),blend_in:Some(0.2),
            waited:true,locator:Some(reference),..Default::default()})
        {return Ok(None)}
        let serial=s.stage.animation_token(actor);
        s.stage.uc1_calendar_ladder_motion=Some(LadderMotion{actor,actor_generation:arrived.1,
            actor_entity,pillar,player,serial});
        Ok(Some(serial))
    }
}

/// The three authored near-pillar props are distinct GameObjects.
pub(super) struct CalendarBarrel {
    pub(super) entity:u32,
    pub(super) generation:u64,
    pub(super) armed:bool,
    requested:bool,
}
impl CalendarBarrel {
    pub(super) fn new(entity:u32,generation:u64)->Self{
        Self{entity,generation,armed:false,requested:false}
    }
    pub(super) fn owns(&self,stage:&Stage,target:u32)->bool{
        stage.binding_generation(target)==self.generation && stage.visible.contains(&target)
            && stage.entities.get(&target).is_some_and(|ids|ids.as_slice()==[self.entity])
    }
}

impl Stage {
    pub(super) fn uc1_calendar_barrel_event(&mut self,target:u32,event:u32,args:&[u32])->bool {
        if ![sid("go-idle"),sid("explode")].contains(&event) || !args.is_empty(){return false;}
        let Some(armed)=self.uc1_calendar_barrels.get(&target).filter(|p|p.owns(self,target)).map(|p|p.armed)else{return false};
        if event==sid("go-idle") && !armed && self.animate(target,sid("idle"),&crate::ss::Animate::default()){
            self.uc1_calendar_barrels.get_mut(&target).expect("live original prop").armed=true;
        } else if event==sid("explode") && armed {
            self.uc1_calendar_barrels.get_mut(&target).expect("live armed Calendar prop").requested=true;
        }
        true
    }
}

impl NaughtyDogVm {
    /// StateObject's named cinematic handoff and next `die` state.
    /// A direct native event is allowed only on a currently armed
    /// foreground owner. The separate authored explosion render/audio
    /// settings and projectile admission are not implemented here.
    pub(super) fn poll_uc1_calendar_barrel_cascade(&self,s:&mut Session)->Result<()> {
        use crate::task::Activation;
        use crate::uc1_amazon_intro::{CALENDAR_BARRELS,calendar_pillar_producer_source};
        let stock_pending=CALENDAR_BARRELS.into_iter().any(|name|{
            let key=sid(name);
            s.stage.uc1_calendar_barrels.get(&key).is_some_and(|b|b.owns(&s.stage,key)&&b.requested)
        });
        if !stock_pending {return Ok(())}
        let rt=&s.game.as_ref().context("live Calendar barrel dispatch world")?.rt;
        let is_live=|task|->Result<bool>{
            let Some(id)=rt.inner.tasks.find_in_node(sid("temple-1"),sid(task))else{return Ok(false)};
            Ok(rt.inner.tasks.activation(&rt.dc,id)?==Activation::Running)
        };
        if !is_live("calendar")? || !is_live("forward-trip")? {return Ok(())}
        if !s.stage.uc1_calendar_barrel_cascade {
            let Some(rows)=calendar_pillar_producer_source(&rt.dc)? else{return Ok(())};
            let stage=&mut s.stage;
            if !stage.uc1_calendar_pillar.as_ref().is_some_and(|p|p.owns(stage)&&p.phase==PillarPhase::Idle)
                || CALENDAR_BARRELS.into_iter().any(|name|{
                    let key=sid(name);
                    !stage.uc1_calendar_barrels.get(&key).is_some_and(|b|b.armed&&b.owns(stage,key))
                })
            {return Ok(())}
            stage.uc1_calendar_barrel_cascade=true;
            let members=[pillar::OBJECT,sid(CALENDAR_BARRELS[1]),sid(CALENDAR_BARRELS[0]),sid(CALENDAR_BARRELS[2])];
            for (row,target) in rows.into_iter().zip(members){
                stage.native_event(target,sid("explode"),&[]);
                stage.log(format!("UC1 Calendar: original pillar cascade row {row:08x} delivered to {target:08x}"));
            }
            // Leave the live objects intact until the independent
            // always→die transition is processed on the next poll.
            return Ok(())
        }
        let stage=&mut s.stage;
        for name in CALENDAR_BARRELS{
            let key=sid(name);
            if stage.uc1_calendar_barrels.get(&key).is_some_and(|b|b.requested&&b.owns(stage,key)){
                stage.kill(key);
                stage.uc1_calendar_barrels.remove(&key);
            }
        }
        Ok(())
    }
}

impl Stage {
    pub(super) fn uc1_calendar_pillar_event(&mut self,target:u32,event:u32,args:&[u32])->bool{
        if target!=pillar::OBJECT || !args.is_empty()
            || ![sid("explode"),sid("enable-spline"),sid("disable-spline")].contains(&event) {return false}
        if !self.uc1_calendar_pillar.as_ref().is_some_and(|body|body.owns(self)){return false}
        let body=self.uc1_calendar_pillar.as_mut().expect("exact mounted Calendar pillar");
        match (body.phase,event) {
            (PillarPhase::Idle,id) if id==sid("explode")=>body.phase=PillarPhase::Requested,
            (PillarPhase::Settled|PillarPhase::Restored|PillarPhase::Disabled,id) if id==sid("enable-spline")=>
                body.phase=PillarPhase::Enabled,
            (PillarPhase::Restored,id) if id==sid("disable-spline")=>body.phase=PillarPhase::Disabled,
            _=>{},
        }
        true
    }
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_calendar_pillar(&self,host:&mut dyn HostServices,s:&mut Session)->Result<()>{
        use crate::{task::Activation,uc1_encounter::igc_wait_elapsed};
        let Some(mut body)=s.stage.uc1_calendar_pillar.take().filter(|p|p.owns(&s.stage))else{
            s.stage.uc1_calendar_ladder_offer=None;
            return Ok(())
        };
        let now=s.stage.now;
        match body.phase{
            PillarPhase::Requested=>{
                let rt=&s.game.as_ref().context("Calendar pillar task owner")?.rt;
                let live=rt.inner.tasks.find_in_node(sid("temple-1"),sid("calendar"))
                    .map(|at|rt.inner.tasks.activation(&rt.dc,at)).transpose()?==Some(Activation::Running);
                if live{
                    let source=self.animation_library(host,s,&RigRef::Own(pillar::ART.into()),sid(pillar::FALL),false)?;
                    ensure!(!source.looping && !source.additive,"stock Calendar collapse one-shot");
                    if s.stage.animate(pillar::OBJECT,sid(pillar::FALL),&crate::ss::Animate{
                        blend_in:Some(0.),blend_out:Some(0.),waited:true,..Default::default()
                    }){
                        // StateObject's authored anim-speed updates this live fall
                        // after admission, not the default request for other props.
                        ensure!(s.stage.set_animation_speed(pillar::OBJECT,1.5),
                            "live Calendar collapse speed owner");
                        body.phase=PillarPhase::Fall{at:now,motion:s.stage.animation_token(pillar::OBJECT)};
                        s.stage.uc1_terminate_calendar_ladder_hints();
                        body.reaction=self.uc1_start_pillar_reaction(host,s)?;
                        s.stage.log(format!("UC1 Calendar pillar: original fall started at {now:.3}s"));
                    }
                }else{body.phase=PillarPhase::Idle;}
            }
            PillarPhase::Fall{at,motion} if igc_wait_elapsed(at,now,2.4)=>{
                // Exact retail state timer, distinct from the clip's
                // overflow. The StateObject dispatch default resolves
                // through the current OldPlayer's procedural camera.
                if s.stage.current_player_component().is_some(){
                    s.stage.uc1_camera_shake.start_calendar_pillar((now*300.).round() as i64);
                }
                body.phase=PillarPhase::Shake{motion};
                s.stage.log(format!("UC1 Calendar pillar: exact 2.4s StateObject phase at {now:.3}s"));
            }
            PillarPhase::Shake{motion} if s.stage.uc1_amazon_motion_finished(pillar::OBJECT,motion)=>{
                s.stage.ground.add_uc1_art_collision(body.entity,&body.terminal,body.world.to_cols_array(),true);
                body.phase=PillarPhase::Settled;
                // Don't activate an incomplete ladder director. Retain
                // its original grant, distinct from unlocking the spline
                // (which belongs to later Ladder row 6) or completing Calendar.
                s.stage.uc1_calendar_ladder_offer=Some((body.entity,body.generation,pillar::LADDER));
                s.stage.log(format!("UC1 Calendar pillar: exact col_end and ladder offer at {now:.3}s"));
            }
            _=>{},
        }
        if let Some(mut reaction)=body.reaction.take() {
            let stage=&mut s.stage;
            if stage.current_player_component()==Some(reaction.owner) {
                if let Some(delivery)=&reaction.voice {
                    if !delivery.done(now,now){body.reaction=Some(reaction);}
                } else if stage.uc1_amazon_motion_finished(sid("player"),reaction.serial) {
                    if stage.uc1_control_lock==Some(reaction.owner) {
                        stage.uc1_control_event(sid("player"),sid("enable-all-controls"),&[]);
                        reaction.voice=stage.start_uc1_igc_speech(sid("player"),
                            sid(crate::uc1_amazon_intro::CALENDAR_PILLAR_REACTION_VOICE));
                        stage.log(format!("UC1 Calendar pillar: native Drake reaction overflow restored its input lease at {now:.3}s"));
                        if reaction.voice.is_some(){body.reaction=Some(reaction);}
                    }
                } else if stage.animations.get(&sid("player")).is_some_and(|a|a.serial==reaction.serial&&!a.failed)
                    && stage.uc1_control_lock==Some(reaction.owner) {
                    body.reaction=Some(reaction);
                } else if stage.uc1_control_lock==Some(reaction.owner){
                    stage.uc1_control_event(sid("player"),sid("enable-all-controls"),&[]);
                }
            }
        }
        let spline_enabled=matches!(body.phase,PillarPhase::Enabled|PillarPhase::Restored);
        let _=s.stage.activate_spline(pillar::SPLINE,spline_enabled);
        s.stage.uc1_calendar_pillar=Some(body);
        Ok(())
    }

    fn uc1_start_pillar_reaction(&self,host:&mut dyn HostServices,s:&mut Session)->Result<Option<PillarPlayerReaction>>{
        use crate::uc1_amazon_intro::{CALENDAR_PILLAR_REACTION_CLIP,calendar_pillar_reaction_source};
        let Some(owner)=s.stage.current_player_component().filter(|_|s.stage.uc1_control_lock.is_none())
            else{return Ok(None)};
        let game=s.game.as_ref().context("live Calendar reaction")?;
        let Some(rows)=calendar_pillar_reaction_source(&game.rt.dc)?else{return Ok(None)};
        let clip=sid(CALENDAR_PILLAR_REACTION_CLIP);
        let asset=self.animation_library(host,s,&RigRef::Player,clip,false)?;
        ensure!(!asset.additive && !asset.looping,"original Drake Calendar reaction is a one-shot");
        if !s.stage.uc1_control_event(sid("player"),sid("disable-all-controls"),&[]) {return Ok(None)}
        if !s.stage.animate(sid("player"),clip,&crate::ss::Animate{producer:Some(rows[1]),rate:Some(0.8),
            blend_in:Some(0.2),waited:true,..Default::default()})
        {
            s.stage.uc1_control_event(sid("player"),sid("enable-all-controls"),&[]);
            return Ok(None)
        }
        Ok(Some(PillarPlayerReaction{owner,serial:s.stage.animation_token(sid("player")),voice:None}))
    }

}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounted real Calendar pillar with an explicit StateObject explode event, not the upstream gameplay producer"]
fn uc1_calendar_pillar_real_body_survives_until_ladder_offer()->Result<()> {
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root=disc.ancestors().nth(4).context("mounted UC1 disc")?;
    let temp=std::env::temp_dir().join(format!("crysirror-uc1-real-pillar-{}",std::process::id()));
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    std::fs::create_dir(&temp)?;
    let temp=Scratch(temp);
    let p:crysirror_runtime::model::Project=serde_json::from_value(json!({
        "schema":2,"name":"UC1 Calendar original pillar collision and ladder offer","content_revision":"1","canvas":[1280,720],
        "assets":"PS3_GAME","clients":[{"name":"transport","adapter":"crysirror-script-v1","game":"transport","program":[]}]
    }))?;
    let mut runtime=crysirror_runtime::runtime::Runtime::with_asset_root(p,root,&temp.0,
        crysirror_runtime::AdapterRegistry::default())?;
    let mut vm=NaughtyDogVm::new(ClientId(1),Config{title:Some("uc1".into()),task:Some("temple-1/calendar".into()),
        ..Default::default()})?;
    let (mut owner,mut start,mut shake,mut sampled)=(None,None,None,false);
    let mut drake_reacted=false;
    let mut camera_rotated=false;
    let mut terminal=None;
    for _ in 0..500 {
        let pad=InputFrame::default();
        runtime.tick(50,pad)?;
        vm.step(&mut runtime.host,pad,1_000_000)?;
        runtime.tick(0,pad)?;
        let Some(s)=vm.state.as_mut().filter(|s|s.started&&s.pending.is_empty())else{continue};
        let p=s.stage.uc1_calendar_pillar.as_ref().context("exact original pillar on live host")?;
        assert!(p.owns(&s.stage));
        let (entity,generation,phase)=(p.entity,p.generation,p.phase);
        let body=s.stage.ground.uc1_binding_state(entity);
        let task=s.game.as_ref().context("live Calendar ledger")?;
        assert!(!task.rt.inner.tasks.uc1_named_task_complete(&task.rt.dc,"temple-1-calendar")?);
        if owner.is_none(){
            owner=Some((entity,generation));
            assert_eq!(body,Some((true,192)));
            assert_eq!(phase,PillarPhase::Idle);
            assert!(s.stage.uc1_calendar_ladder_offer.is_none());
            assert!(!s.stage.uc1_calendar_pillar_event(0,sid("explode"),&[]));
            assert!(!s.stage.uc1_calendar_pillar_event(pillar::OBJECT,sid("explode"),&[42]));
            s.stage.native_event(pillar::OBJECT,sid("enable-spline"),&[]);
            assert_eq!(s.stage.uc1_calendar_pillar.as_ref().unwrap().phase,PillarPhase::Idle);
            s.stage.native_event(pillar::OBJECT,sid("explode"),&[]);
            continue;
        }
        assert_eq!(owner,Some((entity,generation)));
        drake_reacted|=s.stage.animations.get(&sid("player")).is_some_and(|a|
            a.clip==sid(crate::uc1_amazon_intro::CALENDAR_PILLAR_REACTION_CLIP) && a.source.is_some() && a.speed==0.8)
            && s.stage.uc1_control_lock==s.stage.current_player_component() && s.stage.uc1_control_lock.is_some();
        match phase{
            PillarPhase::Fall{at,motion}=>{
                start.get_or_insert(at);
                sampled|=s.stage.animations.get(&pillar::OBJECT).is_some_and(|a|
                    a.serial==motion && a.clip==sid(pillar::FALL) && a.source.is_some() && a.speed==1.5);
                assert_eq!(body,Some((true,192)));
                assert!(s.stage.uc1_calendar_ladder_offer.is_none());
            }
            PillarPhase::Shake{..}=>{
                let elapsed=s.stage.now-start.context("native pillar birth")?;
                shake.get_or_insert(elapsed);
                if !camera_rotated && let Some((eye,forward,up,fovy))=s.stage.camera_view{
                    let original=json!({"eye":eye,"target":(glam::Vec3::from(eye)+glam::Vec3::from(forward)).to_array(),
                        "up":up,"fov_y_degrees":fovy});
                    let mut oriented=original.clone();
                    s.stage.apply_uc1_camera_shake(&mut oriented);
                    assert_eq!(oriented["eye"],original["eye"]);
                    assert_eq!(oriented["fov_y_degrees"],original["fov_y_degrees"]);
                    camera_rotated=oriented["target"]!=original["target"];
                }
                assert_eq!(body,Some((true,192)));
                assert!(s.stage.uc1_calendar_ladder_offer.is_none());
            }
            PillarPhase::Settled=>{
                let phase=shake.context("independent 2.4s phase")?;
                let elapsed=*terminal.get_or_insert(s.stage.now-start.context("original fall start")?);
                assert!((2.39..=2.46).contains(&phase) && (3.29..=3.42).contains(&elapsed)&&sampled);
                if s.stage.uc1_control_lock.is_some() {continue}
                assert!(drake_reacted,"the composed hero clip must own the input lease before release");
                assert!(camera_rotated,"the original 0.4 camera writes a different rotation, not a new camera or an eye offset");
                assert!(s.stage.log.iter().any(|row|row.contains("Drake reaction overflow restored its input lease")));
                assert_eq!(body,Some((true,348)));
                assert_eq!(s.stage.uc1_calendar_ladder_offer,Some((entity,generation,pillar::LADDER)));
                let ladder=s.stage.splines.get(&pillar::SPLINE).context("stock registered Ladder")?;
                assert_eq!(ladder.points.len(),3);
                assert!(ladder.properties.contains(&(sid("type"),3,sid("ladder"))));
                assert!(s.stage.inactive_splines.contains(&pillar::SPLINE));
                let spline="registered with three stock Ladder knots, not enabled";
                eprintln!("Original pillar: same owned body {entity}, 192→348 faces at {elapsed:.3}s and real ladder offer; native 2.4s phase measured {phase:.3}s; spline {spline}");
                return Ok(())
            }
            _=>{},
        }
    }
    anyhow::bail!("mounted Calendar pillar didn't reach original ladder offer: {:?}",
        vm.state.as_ref().map(|s|&s.stage.log))
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounts the original World-0→Calendar scene transfer and authored camera rail, without playing the preceding chapter"]
fn uc1_calendar_stream_loads_lower_anchors_from_original_camera()->Result<()> {
    // The combined Session/Stage fixture intentionally holds the full
    // previous and current chapter on a test thread during the handoff.
    std::thread::Builder::new().stack_size(16<<20).spawn(||calendar_camera_stream_inner(false))?
        .join().map_err(|_|anyhow::anyhow!("mounted Calendar stream fixture failed"))?
}
#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounts Temple 1 and Temple 2; directs only the native positioned ladder AP, not the approach run"]
fn uc1_calendar_mounted_native_descent_uses_positioned_ap()->Result<()> {
    std::thread::Builder::new().stack_size(16<<20).spawn(||calendar_camera_stream_inner(true))?
        .join().map_err(|_|anyhow::anyhow!("mounted Calendar AP fixture failed"))?
}

#[cfg(all(test,feature="runtime"))]
fn calendar_camera_stream_inner(descend:bool)->Result<()> {
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root=disc.ancestors().nth(4).context("mounted UC1 disc")?;
    let temp=std::env::temp_dir().join(format!("crysirror-uc1-calendar-stream-{}",std::process::id()));
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    std::fs::create_dir(&temp)?;
    let temp=Scratch(temp);
    let p:crysirror_runtime::model::Project=serde_json::from_value(json!({
        "schema":2,"name":"UC1 Calendar original World-0 and camera load","content_revision":"1","canvas":[1280,720],
        "assets":"PS3_GAME","clients":[{"name":"transport","adapter":"crysirror-script-v1","game":"transport","program":[]}]
    }))?;
    let mut runtime=crysirror_runtime::runtime::Runtime::with_asset_root(p,root,&temp.0,
        crysirror_runtime::AdapterRegistry::default())?;
    let mut vm=NaughtyDogVm::new(ClientId(1),Config{title:Some("uc1".into()),task:Some("temple-0/temple-found".into()),
        ..Default::default()})?;
    let mut changed=false;
    let mut delivered=None;
    let mut sent=false;
    let mut anim=None;
    for _ in 0..1000 {
        let pad=InputFrame::default();
        runtime.tick(50,pad)?;
        vm.step(&mut runtime.host,pad,1_000_000)?;
        runtime.tick(0,pad)?;
        let Some(mut s)=vm.state.take()else{continue};
        let result=(||->Result<bool>{
            let Some(plan)=s.plan.as_ref().filter(|_|s.started&&s.pending.is_empty())else{return Ok(false)};
            if !changed{
                assert!(plan.levels.iter().any(|n|n=="world-0"));
                assert!(s.loaded_uc1_packages.contains("world-0-ingame"));
                let game=s.game.as_ref().context("original Temple task graph")?;
                let next=game.rt.inner.tasks.find_in_node(sid("temple-1"),sid("calendar")).context("original Calendar subnode")?;
                // A directed checkpoint handoff isolates world residency; it
                // does not stand in for earlier gameplay or puzzle success.
                vm.change_task(&mut runtime.host,&mut s,next)?;
                changed=true;
                return Ok(false)
            }
            assert_eq!(plan.level,"temple-1");
            assert!(plan.levels.iter().any(|n|n=="world-0"));
            let (camera,_)=World::spawner_locator(&s.stage,sid("continue-camera-temple-calendar-top-1"))
                .context("stock Calendar camera locator")?;
            if delivered.is_none(){
                let supported=s.load_volumes.iter().filter(|(i,_,_,o)|{
                    s.stage.uc1_amazon_streaming_regions.get(i).is_some_and(|c|matches!(c,
                        crate::uc1_region::AmazonLevelSelector::CalendarHall|crate::uc1_region::AmazonLevelSelector::CalendarRoom))
                        && s.stage.holds_point(&s.stage.regions[*i].0,(glam::Vec3::from(camera.0)+s.task_origin-*o).to_array())
                }).map(|(_,vol,_,_)|vol.name.clone()).collect::<Vec<_>>();
                assert!(!supported.is_empty(),"exact original checkpoint camera must select a package, eye {:?}",camera.0);
                // Submit the installed camera packet to the real region
                // consumer if the directed handoff hasn't done so itself.
                vm.update_load_regions(&mut s,camera.0)?;
                delivered=Some(supported);
                if !s.pending.is_empty(){return Ok(false)}
            }
            let plan=s.plan.as_ref().context("retained original task")?;
            assert!(plan.levels.iter().any(|n|n=="temple-2"));
            assert!(s.loaded_uc1_packages.contains("temple-2-ingame"));
            assert_eq!(s.uc1_temple2_origin,Some(s.task_origin));
            assert!(s.stage.spawners.contains_key(&sid(crate::uc1_amazon_intro::CALENDAR_LADDER_LOOK)));
            assert!(s.stage.spawners.contains_key(&sid(crate::uc1_amazon_intro::CALENDAR_LADDER_END)));
            assert!(s.stage.regions.iter().any(|(r,_)|r.name=="drake-near-brazier-3"));
            assert!(!s.game.as_ref().unwrap().rt.inner.tasks.uc1_named_task_complete(
                &s.game.as_ref().unwrap().rt.dc,"temple-1-calendar")?);
            if !descend {
                eprintln!("Mounted World-0 actual Calendar camera {:?} selected {:?}; Temple 2 and both original lower anchors share frame {:?}",
                    camera.0,delivered,s.uc1_temple2_origin);
                return Ok(true)
            }
            let buddy=s.stage.party_actor(crate::uc1_amazon_intro::SULLIVAN);
            if !sent {
                sent=true;
                s.stage.native_event(pillar::OBJECT,sid("explode"),&[]);
            }
            if let Some((serial,start_y,old_time))=anim {
                let now=s.stage.now;
                if !s.stage.uc1_amazon_motion_finished(buddy,serial){return Ok(false)}
                let owner=s.stage.uc1_calendar_ladder_motion.as_ref().context("live same-generation AP")?;
                assert!(owner.observes(&s.stage,buddy,serial,sid(crate::uc1_amazon_intro::CALENDAR_LADDER_CLIP)));
                let (pos,_)=World::locator(&s.stage,buddy).context("live Sullivan after native AP")?;
                assert!(pos[1]<start_y-8. && (9.5..=9.8).contains(&(now-old_time)));
                assert!(s.stage.inactive_splines.contains(&pillar::SPLINE),"later native row, not the AP handler");
                eprintln!("Directed native positioned Calendar AP descended Sullivan from {start_y} to {} in {:.3}s; no fabricated player input, no spline enable",pos[1],now-old_time);
                return Ok(true)
            }
            if s.stage.uc1_calendar_ladder_offer.is_some(){
                let (arrival,_)=World::spawner_locator(&s.stage,sid(crate::uc1_amazon_intro::CALENDAR_LADDER_START))
                    .context("stock upper approach endpoint")?;
                let (start,heading)=World::locator(&s.stage,buddy).context("mounted Sullivan approach origin")?;
                let route=s.stage.scripted_nav_path(start,arrival.0).context("mounted original approach portal chain")?;
                assert_eq!(route.len(),5);
                assert_eq!(route[0],start);
                assert!(glam::Vec3::from(route[4]).abs_diff_eq(arrival.0.into(),0.0001));
                let flat=|p:glam::Vec3|glam::Vec2::new(p.x,p.z).normalize();
                let travel=flat(glam::Vec3::from(route[1])-glam::Vec3::from(start));
                let fwd=flat(glam::Quat::from_array(heading)*glam::Vec3::Z);
                eprintln!("Calendar approach requires mounted portal chain {:?}; initial yaw {:.3} radians",
                    route, fwd.perp_dot(travel).atan2(fwd.dot(travel)));
                // Starting at the recorded endpoint isolates the AP receiver.
                // It is not evidence that the unimplemented upstream run arrived.
                let receipt=(buddy,s.stage.binding_generation(buddy));
                s.stage.place(buddy,arrival.0,arrival.1);
                assert!(vm.uc1_calendar_descent_at_arrival(&mut runtime.host,&mut s,(buddy,receipt.1+1))?.is_none());
                let serial=vm.uc1_calendar_descent_at_arrival(&mut runtime.host,&mut s,receipt)?
                    .context("real mounted Calendar AP receiver")?;
                anim=Some((serial,arrival.0[1],s.stage.now));
            }
            Ok(false)
        })();
        vm.state=Some(s);
        if result?{return Ok(())}
    }
    let s=vm.state.as_ref().context("live Calendar VM")?;
    anyhow::bail!("Calendar stream did not settle: changed {changed}, delivered {delivered:?}, phase {:?}, pending {}",
        s.plan.as_ref().map(|p|&p.name),s.pending.len())
}
