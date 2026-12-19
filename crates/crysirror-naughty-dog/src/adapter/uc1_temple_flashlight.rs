// SPDX-License-Identifier: MPL-2.0
//! Real original flashlight gadget drawable. Projection and halo are
//! independent native passes; drawing the prop must not synthesize either.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Birth {
    actor: u32,
    entity: u32,
    generation: u64,
}

#[derive(Default)]
pub(super) struct Gadget {
    bound: Option<(Birth, u32)>,
    unavailable: Option<Birth>,
    transform: Option<serde_json::Value>,
    visible: bool,
    target: Option<(Birth, crate::uc1_flashlight::SullivanSocket)>,
    socket_published: Option<crate::uc1_flashlight::SullivanSocket>,
    poses: Option<SullivanMounts>,
}

impl Gadget {
    pub(super) fn retarget(&mut self,birth:Birth,target:crate::uc1_flashlight::SullivanSocket)->bool {
        if self.bound.is_none_or(|(current,_)|current!=birth) || self.poses.is_none() {
            return false;
        }
        self.target=Some((birth,target));
        true
    }
}


impl Stage {
    /// Branch target 31 of the original region is the *independent*
    /// Bat IGC activation, even if both task conditions reject equipment.
    /// Only the two Give calls are handled here. This does not start bats.
    pub(super) fn uc1_temple_flashlight_equipment(&mut self, rt: &crate::ss::Runtime) -> Result<()> {
        use crate::{task::Activation,uc1_flashlight::Owner};
        let active = |node, task| -> Result<bool> {
            let Some(at) = rt.inner.tasks.find_in_node(sid(node),sid(task)) else { return Ok(false) };
            Ok(rt.inner.tasks.activation(&rt.dc,at)? == Activation::Running)
        };
        if !rt.dc.uc1 || !(active("temple-1","forward-trip")? || active("temple-0","temple-found")?) {
            return Ok(());
        }
        if let Some(player) = self.current_player_component() {
            self.uc1_temple_gadget_births.insert(Owner::Drake, Birth { actor: player.spawner,
                entity:player.entity, generation:player.spawner_generation });
        }
        let actor = self.party_actor(sid("sullivan"));
        if self.uc1_npc_control_ready(sid("sullivan"))
            && let Some([entity]) = self.entities.get(&actor).map(Vec::as_slice)
        {
            self.uc1_temple_gadget_births.insert(Owner::Sullivan,Birth{
                actor, entity:*entity, generation:self.binding_generation(actor),
            });
        }
        Ok(())
    }
}

const LOCAL_MOUNT: &str = "uc1-flashlight:native-local-mount";

struct SullivanMounts {
    waist: crysirror_scene::components::NodePose,
    hand: crysirror_scene::components::NodePose,
}

impl SullivanMounts {
    fn from_rig(rig:&crate::skeleton::Skeleton,source:glam::Mat4)->Result<Self>{
        use crate::uc1_flashlight::SullivanSocket;
        let pose = |socket:SullivanSocket| -> Result<_> {
            let rest=socket.authored_rest(rig).context("UC1 stock Sullivan attachment target")?;
            let (body,_)=socket.frame(rest,source).context("UC1 stock Sullivan tool bind")?;
            let (scale,rotation,translation)=body.to_scale_rotation_translation();
            let pose=crysirror_scene::components::NodePose{translation:Some(translation.to_array()),
                rotation:Some(rotation.normalize().to_array()),scale:Some(scale.to_array())};
            pose.validate()?;
            Ok(pose)
        };
        Ok(Self{waist:pose(SullivanSocket::Waist)?,hand:pose(SullivanSocket::Hand)?})
    }

    fn pose(&self,socket:crate::uc1_flashlight::SullivanSocket)->&crysirror_scene::components::NodePose{
        match socket {crate::uc1_flashlight::SullivanSocket::Waist=>&self.waist,
            crate::uc1_flashlight::SullivanSocket::Hand=>&self.hand}
    }
}

fn bind_to_stock_anchor(doc: &mut crysirror_asset::interchange::glb::Document) {
    use crysirror_asset::interchange::glb::Node;
    // The renderer first applies the parent's live * rest^-1 to this
    // anchor, then applies the local child pose rest * native-offset.
    // Their product is live * native-offset. Pose overrides must not
    // replace the anchor itself or erase the live bone's animation.
    for node in &mut doc.nodes { node.name.insert_str(0,"uc1-flashlight:"); }
    let mut mount=Node::named(LOCAL_MOUNT);
    mount.children=std::mem::take(&mut doc.roots);
    let mount_index=doc.nodes.len();
    doc.nodes.push(mount);
    let mut anchor=Node::named("uc1-flashlight:bone-follow-anchor");
    anchor.children.push(mount_index);
    doc.roots.push(doc.nodes.len());
    doc.nodes.push(anchor);
}

impl NaughtyDogVm {
    pub(super) fn serve_uc1_temple_flashlight(&self, host: &mut dyn HostServices, s:&mut Session,
        world:&mut Vec<serde_json::Value>) -> Result<()>
    {
        use crate::uc1_flashlight::{self as flash,Owner};
        if !s.game.as_ref().is_some_and(|g|g.rt.dc.uc1) {return Ok(())}
        // Drake's 0x2c5ba0 immediately clears the native drawable bit.
        // Retain his independent ownership packet; don't publish it until
        // the real consumer that sets his visibility is available.
        let request = s.stage.uc1_temple_gadget_births.get(&Owner::Sullivan).copied()
            .filter(|b| s.stage.binding_generation(b.actor)==b.generation
                && s.stage.party_actor(sid("sullivan"))==b.actor
                && s.stage.entities.get(&b.actor).is_some_and(|v|v.as_slice()==[b.entity])
                && matches!(s.entity_rigs.get(&b.entity),Some(RigRef::Own(art)) if art=="sullivan-amazon"));
        let gate=&mut s.uc1_temple_flashlight;
        if let Some((old, id))=gate.bound && Some(old)!=request {
            world.push(json!({"op":"despawn","id":id}));
            if let Some(index)=s.entities.iter().position(|(existing,_)|*existing==id) {
                let (_,asset)=s.entities.swap_remove(index);
                host.release_model(self.client,&asset)?;
            }
            gate.bound=None;
            gate.transform=None;
            gate.visible=false;
            gate.target=None;
            gate.socket_published=None;
            gate.poses=None;
        }
        let Some(birth)=request.filter(|b|gate.unavailable!=Some(*b)) else{return Ok(())};
        if !s.stage.visible.contains(&birth.actor) {
            if let Some((_, id))=gate.bound && gate.visible {
                world.push(json!({"op":"set_visible","id":id,"visible":false}));
                gate.visible=false;
            }
            return Ok(());
        }
        let Some(root)=world.iter().rev().find(|op|op["op"]=="set_transform" && op["id"]==birth.entity)
            .map(|op|op["transform"].clone()).or_else(||{
                let (p,q)=s.stage.locator(birth.actor)?;
                let (x,y,z)=glam::Quat::from_array(q).to_euler(glam::EulerRot::XYZ);
                Some(json!({"translation":p,"rotation_degrees":[x.to_degrees(),y.to_degrees(),z.to_degrees()],"scale":[1.,1.,1.]}))
            }) else{return Ok(())};
        let id=if let Some((_,id))=gate.bound {
            if !gate.visible { world.push(json!({"op":"set_visible","id":id,"visible":true})); }
            id
        } else{
            let prepared=(||->Result<(VfsPath,SullivanMounts)>{
                let owner=s.own_rigs.get("sullivan-amazon").context("UC1 mounted exact Sullivan rig")?;
                let reader=s.actors.open("flashlight.pak")?;
                let pak=crate::mesh::Loaded::read(reader.as_ref(),PACKAGE_LIMIT)?;
                let art=flash::drawable(&pak)?;
                let mut doc=scene::document_lit(flash::RESOURCE,&art.meshes,reader.as_ref(),&pak.directory,
                    MAX_TEXTURE,None,Some(&scene::Rig{skeleton:&art.skeleton,clips:std::slice::from_ref(&art.idle)}))?;
                let mounts=SullivanMounts::from_rig(owner,art.source)?;
                bind_to_stock_anchor(&mut doc);
                let bytes=doc.to_glb()?;
                ensure!(bytes.len()<=MODEL_LIMIT,"UC1 flashlight model limit");
                s.next_model+=1;
                Ok((host.upload_model(self.client,0x4e44_0000+s.next_model,&bytes)?,mounts))
            })();
            let (asset,mounts)=match prepared {
                Ok(a)=>a,
                Err(e)=>{
                    s.stage.log(format!("UC1 native Sullivan flashlight draw unavailable: {e:#}"));
                    gate.unavailable=Some(birth);
                    return Ok(());
                }
            };
            s.next_model+=1;
            let id=0x100+s.next_model;
            world.push(json!({"op":"spawn","entity":{"id":id,"name":"uc1-sullivan:flashlight",
                "transform":root,"geometry":{"kind":"scene","asset":asset.relative()}}}));
            s.entities.push((id,asset));
            gate.poses=Some(mounts);
            gate.bound=Some((birth,id));
            gate.transform=Some(root.clone());
            s.stage.log("UC1 native Sullivan flashlight: stock model bound to the live pelvis; no substitute light".into());
            id
        };
        let socket=gate.target.filter(|(owner,_)|*owner==birth).map_or(flash::SullivanSocket::Waist,|(_,s)|s);
        if gate.socket_published!=Some(socket)
            && let Some(mounts)=&gate.poses
        {
            world.push(json!({"op":"set_animation","id":id,"animation":{
                "follow":birth.entity,"attach":socket.bone(),
                "nodes":{(LOCAL_MOUNT):mounts.pose(socket)},
                "layers":[{"clip":"idle","speed":0.,"time":0.,"looping":false}]}}));
            gate.socket_published=Some(socket);
        }
        gate.visible=true;
        if gate.transform.as_ref()!=Some(&root) {
            world.push(json!({"op":"set_transform","id":id,"transform":root}));
            gate.transform=Some(root);
        }
        Ok(())
    }
}

use crate::uc1_amazon_intro::{
    CALENDAR_AP,CALENDAR_GRAB,CALENDAR_POINT,CALENDAR_POINT_IDLE,CALENDAR_PUT_BACK,CALENDAR_PUT_BACK_END,
    CALENDAR_VOICE,CALENDAR_WALK,CalendarContact,CalendarSource,SULLIVAN,calendar_motion_autos,
};
use crate::uc1_flashlight::SullivanSocket;

pub(super) fn owns_calendar_clip(rig:&RigRef,clip:u32)->bool{
    matches!(rig,RigRef::Own(art) if art=="sullivan-amazon")
        && [CALENDAR_GRAB,CALENDAR_POINT,CALENDAR_POINT_IDLE,CALENDAR_PUT_BACK,CALENDAR_PUT_BACK_END,
            crate::uc1_amazon_intro::CALENDAR_LADDER_CLIP]
            .map(sid).contains(&clip)
}

enum CalendarPhase {
    Intro,
    WaitBeforeNav(f64),
    Walk(f64,AmazonSullivanTrip),
    Grab,
    Pointing { since:f64, body:(u32,u64), hand_sent:bool },
    Retiring { since:f64, body:(u32,u64), waist_sent:bool },
    Done,
}

pub(super) struct CalendarCue {
    source:CalendarSource,
    auto_blend:f32,
    lead:LevelSpawnPlayer,
    buddy:Birth,
    stopped:bool,
    phase:CalendarPhase,
}

impl CalendarCue {
    fn owns(&self,stage:&Stage)->bool{
        let o=self.buddy;
        stage.current_player_component()==Some(self.lead) && stage.party_actor(SULLIVAN)==o.actor
            && stage.binding_generation(o.actor)==o.generation && stage.visible.contains(&o.actor)
            && stage.entities.get(&o.actor).is_some_and(|ids|ids.as_slice()==[o.entity])
    }

    pub(super) fn observes(&self,stage:&Stage,actor:u32,motion:u64,clip:u32)->bool {
        actor==self.buddy.actor && self.owns(stage)
            && match self.phase {
                CalendarPhase::Pointing{body,..}|CalendarPhase::Retiring{body,..}=>body==(clip,motion),
                _=>false,
            }
    }
}

impl Stage {
    pub(super) fn uc1_calendar_contact(&mut self,rt:&mut crate::ss::Runtime,contact:CalendarContact)->Result<()>{
        use crate::task::Activation;
        match contact {
            CalendarContact::StopPointing => {
                // A stop from before this cue starts is not a saved input
                // bit. The native signal addresses the existing instance.
                if let Some(cue)=self.uc1_temple_calendar.as_ref().filter(|c|c.owns(self))
                    && !matches!(cue.phase,CalendarPhase::Done)
                {
                    self.uc1_temple_calendar.as_mut().expect("verified instance").stopped=true;
                }
            }
            CalendarContact::Enter => {
                if self.uc1_temple_calendar.as_ref().is_some_and(|c|c.owns(self)) {return Ok(())}
                let Some(task)=rt.inner.tasks.find_in_node(sid("temple-1"),sid("calendar"))else{return Ok(())};
                if rt.inner.tasks.activation(&rt.dc,task)?!=Activation::Running{return Ok(())}
                let Some(lead)=self.current_player_component()else{return Ok(())};
                let actor=self.party_actor(SULLIVAN);
                let Some([entity])=self.entities.get(&actor).map(Vec::as_slice)else{return Ok(())};
                if !self.visible.contains(&actor) || !self.uc1_npc_control_ready(SULLIVAN)
                    || self.spawners.get(&actor).and_then(|r|r.art_group.as_deref())!=Some("sullivan-amazon")
                {return Ok(())}
                let Some(source)=CalendarSource::read(&rt.dc)?else{return Ok(())};
                let Some(auto_blend)=calendar_motion_autos(&rt.dc)? else {return Ok(())};
                self.uc1_temple_calendar=Some(CalendarCue{source,auto_blend,lead,phase:CalendarPhase::Intro,
                    buddy:Birth{actor,entity:*entity,generation:self.binding_generation(actor)},stopped:false});
            }
        }
        Ok(())
    }
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_calendar_flashlight(&self,host:&mut dyn HostServices,s:&mut Session,
        world:&mut Vec<serde_json::Value>)->Result<()>{
        use crate::uc1_encounter::igc_wait_elapsed;
        let Some(mut cue)=s.stage.uc1_temple_calendar.take().filter(|cue|cue.owns(&s.stage))else{return Ok(())};
        let now=s.stage.now;
        let buddy=cue.buddy.actor;
        match &mut cue.phase {
            CalendarPhase::Intro=>{
                let Some(game)=s.game.as_mut().filter(|g|g.rt.dc.uc1)else{return Ok(())};
                game.rt.run_lambda(&mut s.stage,cue.source.remove_skill,&[0;3])?;
                s.stage.start_uc1_igc_speech(SULLIVAN,sid(CALENDAR_VOICE));
                cue.phase=CalendarPhase::WaitBeforeNav(now);
                s.stage.log(format!("UC1 Calendar: live Sullivan bound, original intro voice at {now:.3}s"));
            }
            CalendarPhase::WaitBeforeNav(at) if igc_wait_elapsed(*at,now,2.)=>{
                let stage=&s.stage;
                if let Some((start,_))=stage.locator(buddy)
                    && let Some(((goal,_),_))=stage.spawner_locator(sid(CALENDAR_WALK))
                    && let Some(path)=stage.navigation.uc1_igc_projected_path(start.into(),goal.into())
                    && let Some(trip)=super::uc1_temple_brazier::ground_path(stage,start,&path)
                {
                    cue.phase=CalendarPhase::Walk(now,trip);
                    s.stage.log(format!("UC1 Calendar: original nav row {:08x} to {CALENDAR_WALK} at {now:.3}s",cue.source.nav));
                }
            }
            CalendarPhase::Walk(at,trip)=>{
                let stage=&mut s.stage;
                let publication=stage.uc1_amazon_sullivan_walk.as_ref().filter(|w|w.owner==buddy)
                    .map(|w|w.publish_trip(now-*at,trip));
                if publication.is_some_and(|walk|walk.apply(stage,buddy,world)){
                    cue.phase=CalendarPhase::Grab;
                }
            }
            CalendarPhase::Grab=>{
                if let Some((at,_))=s.stage.spawner_locator(sid(CALENDAR_AP)) {
                    let clip=sid(CALENDAR_GRAB);
                    let rig=RigRef::Own("sullivan-amazon".into());
                    let source=self.animation_library(host,s,&rig,clip,false)?;
                    if !source.additive && !source.ap_reference.is_empty()
                        && s.stage.animate(buddy,clip,&crate::ss::Animate{producer:Some(cue.source.grab),waited:false,
                            rate:Some(1.),blend_in:Some(0.5),locator:Some(at),..Default::default()})
                    {
                        cue.phase=CalendarPhase::Pointing{since:now,body:(clip,s.stage.animation_token(buddy)),hand_sent:false};
                        s.stage.log(format!("UC1 Calendar: original draw pose and anim-start at {now:.3}s"));
                    }
                }
            }
            CalendarPhase::Pointing{since,body,hand_sent}=>{
                if !*hand_sent && igc_wait_elapsed(*since,now,0.5) {
                    // The native wrapper is a no-op without the already
                    // born, matching gadget. Never allocate on retarget.
                    let applied=s.uc1_temple_flashlight.retarget(cue.buddy,SullivanSocket::Hand);
                    *hand_sent=true;
                    s.stage.log(format!("UC1 Calendar: native hand row {:08x} at {now:.3}s gadget={applied}",cue.source.hand));
                }
                if cue.stopped && igc_wait_elapsed(*since,now,2.)
                    && let Some((at,_))=s.stage.spawner_locator(sid(CALENDAR_AP))
                {
                    let clip=sid(CALENDAR_PUT_BACK);
                    let rig=RigRef::Own("sullivan-amazon".into());
                    let source=self.animation_library(host,s,&rig,clip,false)?;
                    if !source.additive && !source.ap_reference.is_empty()
                        && s.stage.animate(buddy,clip,&crate::ss::Animate{producer:Some(cue.source.put_back),waited:true,
                            rate:Some(1.),blend_in:Some(0.),locator:Some(at),..Default::default()})
                    {
                        cue.phase=CalendarPhase::Retiring{since:now,body:(clip,s.stage.animation_token(buddy)),waist_sent:false};
                        s.stage.log(format!("UC1 Calendar: both original stop and anim-enough gates admitted put-away at {now:.3}s"));
                    }
                } else if s.stage.uc1_amazon_motion_finished(buddy,body.1) {
                    let auto=if body.0==sid(CALENDAR_GRAB){CALENDAR_POINT}else{CALENDAR_POINT_IDLE};
                    if let Some(next)=self.uc1_calendar_motion_auto(host,s,buddy,auto,cue.auto_blend)?{
                        *body=next;
                    }
                }
            }
            CalendarPhase::Retiring{since,body,waist_sent}=>{
                if !*waist_sent && igc_wait_elapsed(*since,now,0.5) {
                    let applied=s.uc1_temple_flashlight.retarget(cue.buddy,SullivanSocket::Waist);
                    *waist_sent=true;
                    s.stage.log(format!("UC1 Calendar: native waist row {:08x} at {now:.3}s gadget={applied}",cue.source.waist));
                }
                if s.stage.uc1_amazon_motion_finished(buddy,body.1) {
                    if body.0==sid(CALENDAR_PUT_BACK) {
                        if let Some(next)=self.uc1_calendar_motion_auto(host,s,buddy,CALENDAR_PUT_BACK_END,cue.auto_blend)?{
                            *body=next;
                        }
                    } else if *waist_sent {
                        cue.phase=CalendarPhase::Done;
                    }
                }
            }
            _=>{},
        }
        s.stage.uc1_temple_calendar=Some(cue);
        Ok(())
    }
}

pub(super) struct LadderHints {
    player:LevelSpawnPlayer,
    buddy:Birth,
    source:[u32;8],
    phase:LadderHintPhase,
}

enum LadderHintPhase {
    Start,
    Wait{line:usize,at:f64},
    Speech{line:usize,at:f64,receipt:crate::vox::SpeechReceipt},
    Done,
}

impl LadderHints {
    fn owns(&self,stage:&Stage)->bool {
        let b=self.buddy;
        stage.current_player_component()==Some(self.player) && stage.party_actor(SULLIVAN)==b.actor
            && stage.visible.contains(&b.actor) && stage.binding_generation(b.actor)==b.generation
            && stage.entities.get(&b.actor).is_some_and(|ids|ids.as_slice()==[b.entity])
    }
}

impl Stage {
    pub(super) fn uc1_terminate_calendar_ladder_hints(&mut self) {
        if self.uc1_calendar_ladder_hints.as_ref().is_some_and(|cue|cue.owns(self)) {
            // Original Pillar fall sends terminate-sully-hints, and the
            // original forward-trip per-frame callback retires this cue.
            self.uc1_calendar_ladder_hints=None;
        }
    }
}

impl Stage {
    pub(super) fn uc1_calendar_activate_ladder_hints(&mut self,rt:&crate::ss::Runtime)->Result<()> {
        use crate::uc1_amazon_intro::{CALENDAR_BARRELS,calendar_ladder_hints_source};
        use crate::task::Activation;
        let active=|task|->Result<bool>{
            let Some(at)=rt.inner.tasks.find_in_node(sid("temple-1"),sid(task))else{return Ok(false)};
            Ok(rt.inner.tasks.activation(&rt.dc,at)?==Activation::Running)
        };
        if self.uc1_calendar_ladder_hints.as_ref().is_some_and(|h|h.owns(self))
            || !active("calendar")? || !active("forward-trip")? {return Ok(())}
        let Some(source)=calendar_ladder_hints_source(&rt.dc)? else{return Ok(())};
        let Some(player)=self.current_player_component()else{return Ok(())};
        let actor=self.party_actor(SULLIVAN);
        let Some([entity])=self.entities.get(&actor).map(Vec::as_slice)else{return Ok(())};
        let buddy=Birth{actor,entity:*entity,generation:self.binding_generation(actor)};
        if !self.visible.contains(&actor) || self.spawners.get(&actor).and_then(|p|p.art_group.as_deref())!=Some("sullivan-amazon")
        {return Ok(())}
        self.uc1_calendar_ladder_hints=Some(LadderHints{player,buddy,source,phase:LadderHintPhase::Start});
        for barrel in CALENDAR_BARRELS {self.native_event(sid(barrel),sid("go-idle"),&[]);}
        Ok(())
    }
}

impl NaughtyDogVm {
    pub(super) fn poll_uc1_ladder_hints(&self,s:&mut Session)->Result<()> {
        use crate::uc1_amazon_intro::CALENDAR_LADDER_HINT_LINES;
        use crate::uc1_encounter::igc_wait_elapsed;
        let Some(mut cue)=s.stage.uc1_calendar_ladder_hints.take().filter(|h|h.owns(&s.stage))
            else{return Ok(())};
        let now=s.stage.now;
        match cue.phase {
            LadderHintPhase::Start=>{
                if s.stage.uc1_temple_calendar.as_ref().is_some_and(|orig|orig.owns(&s.stage)){
                    s.stage.uc1_temple_calendar=None;
                }
                s.uc1_temple_flashlight.retarget(cue.buddy,SullivanSocket::Waist);
                cue.phase=LadderHintPhase::Wait{line:0,at:now};
                s.stage.log(format!("UC1 Calendar ladder hints: retired original pointing cue, used native waist row {:08x}",cue.source[1]));
            }
            LadderHintPhase::Wait{line,at} if igc_wait_elapsed(at,now,if line==2{3.}else{20.})=>{
                if let Some(name)=CALENDAR_LADDER_HINT_LINES.get(line){
                    if let Some(receipt)=s.stage.start_uc1_igc_speech(SULLIVAN,sid(name)){
                        cue.phase=LadderHintPhase::Speech{line,at:now,receipt};
                        s.stage.log(format!("UC1 Calendar ladder hints: requested native speech {name} at {now:.3}s"));
                    }
                }else{cue.phase=LadderHintPhase::Done;}
            }
            LadderHintPhase::Speech{line,at,ref receipt} if receipt.done(now,at)=>{
                cue.phase=LadderHintPhase::Wait{line:line+1,at:now};
            }
            _=>{},
        }
        s.stage.uc1_calendar_ladder_hints=Some(cue);
        Ok(())
    }
}

impl NaughtyDogVm {
    fn uc1_calendar_motion_auto(&self,host:&mut dyn HostServices,s:&mut Session,buddy:u32,
        name:&str,blend:f32)->Result<Option<(u32,u64)>>{
        let clip=sid(name);
        let rig=RigRef::Own("sullivan-amazon".into());
        let source=self.animation_library(host,s,&rig,clip,false)?;
        if source.additive || !s.stage.animate(buddy,clip,&crate::ss::Animate{
            rate:Some(1.),blend_in:Some(blend),..Default::default()
        }) {return Ok(None)}
        s.stage.log(format!("UC1 Calendar: original auto graph admitted {name} at {:.3}s",s.stage.now));
        Ok(Some((clip,s.stage.animation_token(buddy))))
    }
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="uses original Temple Calendar chapter and its two physical checkpoint regions"]
fn uc1_calendar_real_regions_play_original_flashlight_pose_chain()->Result<()>{
    use crate::uc1_amazon_intro::{CALENDAR_POINT_IDLE,CALENDAR_PUT_BACK_END};
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root=disc.ancestors().nth(4).context("mounted UC1 disc root")?;
    let tmp=std::env::temp_dir().join(format!("crysirror-uc1-live-calendar-{}",std::process::id()));
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    std::fs::create_dir(&tmp)?;
    let tmp=Scratch(tmp);
    let project:crysirror_runtime::model::Project=serde_json::from_value(json!({
        "schema":2,"name":"UC1 original Calendar point and stop volumes","content_revision":"1","canvas":[1280,720],
        "assets":"PS3_GAME","clients":[{"name":"transport","adapter":"crysirror-script-v1","game":"transport","program":[]}]
    }))?;
    let mut runtime=crysirror_runtime::runtime::Runtime::with_asset_root(project,root,&tmp.0,
        crysirror_runtime::AdapterRegistry::default())?;
    let mut vm=NaughtyDogVm::new(ClientId(1),Config{title:Some("uc1".into()),task:Some("temple-1/calendar".into()),
        ..Default::default()})?;
    let mut phase=0;
    let mut samples=Vec::new();
    let mut saw_terminal_tails=false;
    let mut saw_point_idle=false;
    let mut upper=None;
    let mut until=None;
    let place=|s:&mut Session,c:CalendarContact|->Result<usize>{
        let &index=s.stage.uc1_temple_calendar_contacts.iter().find(|(_,x)|**x==c).map(|(i,_)|i)
            .context("original Calendar region")?;
        let (region,_)=&s.stage.regions[index];
        let local=super::tests::uc1_test_temple_contact_center(region)?;
        let frame=s.stage.uc1_region_origins[&index]-s.task_origin;
        assert!(region.contains_local(local));
        let p=s.player.as_mut().context("real Drake owner")?;
        p.clear_traversal();
        p.fall=0.;
        p.position=(local+frame).to_array();
        Ok(index)
    };
    for _ in 0..550 {
        let pad=InputFrame::default();
        runtime.tick(50,pad)?;
        vm.step(&mut runtime.host,pad,1_000_000)?;
        runtime.tick(0,pad)?;
        let Some(s)=vm.state.as_mut().filter(|s|s.started&&s.pending.is_empty())else{continue};
        if phase==0{
            let actor=s.stage.party_actor(SULLIVAN);
            assert!(s.stage.visible.contains(&actor),"cold Calendar uses its actual original Sullivan birth");
            assert!(s.stage.uc1_temple_gadget_births.is_empty(),"cold Calendar cannot invent earlier flashlight equipment");
            upper=Some(place(s,CalendarContact::Enter)?);
            phase=1;
            continue;
        }
        if let Some(c)=s.stage.uc1_temple_calendar.as_ref() {
            assert!(c.owns(&s.stage));
            if let Some(a)=s.stage.animations.get(&c.buddy.actor).filter(|a|a.source.is_some()&&!a.failed) {
                if samples.last()!=Some(&a.clip){samples.push(a.clip);}
            }
            let pose=match c.phase {
                CalendarPhase::Pointing{body,hand_sent:true,..}=>Some(body),
                _=>None
            };
            if phase==1 {
                if let Some((clip,_))=pose.filter(|(id,_)|*id==sid(CALENDAR_POINT_IDLE)) {
                    assert_eq!(clip,sid(CALENDAR_POINT_IDLE));
                    assert!(!c.stopped);
                    assert!(s.stage.player_regions.contains(&upper.context("first indexed physical contact")?));
                    saw_point_idle=true;
                    let now=s.stage.now;
                    if now>=*until.get_or_insert(now+0.5){
                        place(s,CalendarContact::StopPointing)?;
                        phase=2;
                        continue;
                    }
                }
            }
            if phase==2 {
                if let CalendarPhase::Retiring{body,waist_sent,..}=c.phase {
                    assert!(c.stopped);
                    saw_terminal_tails|=body.0==sid(CALENDAR_PUT_BACK_END)&&waist_sent;
                }
                if matches!(c.phase,CalendarPhase::Done){
                    assert!(saw_point_idle&&saw_terminal_tails);
                    for id in [CALENDAR_GRAB,CALENDAR_POINT,CALENDAR_POINT_IDLE,CALENDAR_PUT_BACK,CALENDAR_PUT_BACK_END].map(sid){
                        assert!(samples.contains(&id),"real renderer did not publish {id:08x}, actual {samples:08x?}");
                    }
                    assert!(s.stage.uc1_temple_gadget_births.is_empty());
                    eprintln!("Calendar mounted: actual enter/stop contacts, original Sullivan route and all five posed clips; cold checkpoint does not fabricate the earlier flashlight");
                    return Ok(())
                }
            }
        }
    }
    anyhow::bail!("Calendar original path incomplete at phase {phase}; clips {samples:08x?}, log {:?}",
        vm.state.as_ref().map(|s|&s.stage.log))
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="uses the mounted Calendar checkpoint and the exact original six-plane hints contact"]
fn uc1_calendar_mounted_ladder_hint_arms_three_named_props_and_voices()->Result<()> {
    calendar_ladder_hint_fixture(false)
}

#[cfg(all(test,feature="runtime"))]
#[test]
#[ignore="mounted Calendar and original named prop event; does not simulate a player projectile or authored effect renderer"]
fn uc1_calendar_armed_native_events_drive_real_pillar_cascade()->Result<()> {
    calendar_ladder_hint_fixture(true)
}

#[cfg(all(test,feature="runtime"))]
fn calendar_ladder_hint_fixture(cascade:bool)->Result<()> {
    use crate::uc1_amazon_intro::{CALENDAR_BARRELS,CALENDAR_LADDER_HINT_LINES};
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root=disc.ancestors().nth(4).context("mounted UC1 disc")?;
    let temp=std::env::temp_dir().join(format!("crysirror-uc1-calendar-hints-{}",std::process::id()));
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    std::fs::create_dir(&temp)?;
    let temp=Scratch(temp);
    let p:crysirror_runtime::model::Project=serde_json::from_value(json!({
        "schema":2,"name":"UC1 Calendar stock hint geometry and voices","content_revision":"1","canvas":[1280,720],
        "assets":"PS3_GAME","clients":[{"name":"transport","adapter":"crysirror-script-v1","game":"transport","program":[]}]
    }))?;
    let mut runtime=crysirror_runtime::runtime::Runtime::with_asset_root(p,root,&temp.0,
        crysirror_runtime::AdapterRegistry::default())?;
    let mut vm=NaughtyDogVm::new(ClientId(1),Config{title:Some("uc1".into()),task:Some("temple-1/calendar".into()),
        ..Default::default()})?;
    let mut entered=false;
    let mut pcm=[None,None];
    let mut activation=None;
    let mut lines=[None,None];
    for _ in 0..920 {
        let input=InputFrame::default();
        runtime.tick(100,input)?;
        vm.step(&mut runtime.host,input,1_000_000)?;
        runtime.tick(0,input)?;
        let Some(s)=vm.state.as_mut().filter(|s|s.started&&s.pending.is_empty())else{continue};
        if !entered {
            entered=true;
            assert_eq!(s.stage.uc1_calendar_barrels.len(),3);
            if cascade {
                s.stage.native_event(sid(CALENDAR_BARRELS[0]),sid("explode"),&[]);
                assert!(!s.stage.uc1_calendar_barrel_cascade,"pre-idle cannot enqueue the original action");
            }
            for name in CALENDAR_BARRELS {
                let live=&s.stage.uc1_calendar_barrels[&sid(name)];
                assert!(live.owns(&s.stage,sid(name)) && !live.armed);
            }
            let &i=s.stage.uc1_calendar_hint_volumes.iter().next().context("mounted original Calendar hint region")?;
            let local=glam::Vec3::new(0.5885,-6.4663,-66.88067);
            assert!(s.stage.regions[i].0.contains_local(local),"centre of original six planes");
            let current=s.stage.player_locator.context("current Drake input packet")?;
            let contact=(local+s.stage.uc1_region_origins[&i]-s.task_origin).to_array();
            s.stage.player_locator=Some((contact,current.1));
            NaughtyDogVm::uc1_player_regions(&mut s.stage,&mut s.game.as_mut().unwrap().rt,s.task_origin)?;
            s.stage.player_locator=Some(current);
            assert!(s.stage.player_regions.contains(&i));
            assert!(s.stage.uc1_calendar_ladder_hints.is_some());
            for name in CALENDAR_BARRELS { assert!(s.stage.uc1_calendar_barrels[&sid(name)].armed); }
            assert!(s.stage.uc1_calendar_ladder_offer.is_none());
            if cascade {
                s.stage.native_event(sid(CALENDAR_BARRELS[0]),sid("explode"),&[1]);
                assert!(!s.stage.uc1_calendar_barrel_cascade);
                s.stage.native_event(sid(CALENDAR_BARRELS[0]),sid("explode"),&[]);
            }
            continue;
        }
        if cascade {
            if !s.stage.uc1_calendar_barrel_cascade || !s.stage.uc1_calendar_barrels.is_empty(){
                continue;
            }
            let outputs=s.stage.log.iter().filter(|r|r.contains("original pillar cascade row"))
                .collect::<Vec<_>>();
            assert_eq!(outputs.len(),4);
            for (reported,target) in outputs.iter().zip(["temple-collapse-giant-pillar-1",CALENDAR_BARRELS[1],CALENDAR_BARRELS[0],CALENDAR_BARRELS[2]]){
                assert!(reported.ends_with(&format!("{:08x}",sid(target))));
            }
            for target in CALENDAR_BARRELS {
                assert!(!s.stage.visible.contains(&sid(target)),"native kill-me retires this exact prop");
            }
            let game=s.game.as_ref().unwrap();
            assert!(!game.rt.inner.tasks.uc1_named_task_complete(&game.rt.dc,"temple-1-calendar")?);
            assert!(s.stage.uc1_calendar_ladder_hints.is_none(),"pillar fall retires the original hint cue");
            eprintln!("Original armed Calendar event sent the exact four native rows once and retired three living props; no projectile or effect claim");
            return Ok(())
        }
        let Some(cue)=s.stage.uc1_calendar_ladder_hints.as_ref()else{continue};
        if let LadderHintPhase::Wait{line:0,at}=cue.phase{activation.get_or_insert(at);}
        if let LadderHintPhase::Speech{line,at,..}=cue.phase {
            lines[line].get_or_insert(at);
            let channel=s.stage.npc_voice_owner(SULLIVAN).and_then(|owner|s.stage.npc_voice.channel(owner))
                .or_else(||s.speech_channels.get(&SULLIVAN).copied());
            if let Some(channel)=channel && let Some(source)=runtime.host.audio_info(ClientId(1),channel)?
                && source.source_playing && source.source_peak>0.0001
            {
                pcm[line]=source.source_frames;
            }
        }
        if matches!(cue.phase,LadderHintPhase::Done) {
            let first=lines[0].context("native first voice dispatch")?;
            let second=lines[1].context("native second voice dispatch")?;
            assert!((20.0..=20.11).contains(&(first-activation.context("native hint birth")?)));
            assert!(second-first>=20. && s.stage.now-second>=3.);
            assert!(pcm[0].is_some() && pcm[1].is_some() && pcm[0]!=pcm[1]);
            assert!(s.stage.uc1_control_lock.is_none());
            assert!(s.stage.uc1_calendar_ladder_offer.is_none());
            eprintln!("Stock Calendar hint contact bound three pre-idle owners, played {:?} lines {:?} with 20/20/3 waits, no pillar or player-control advance",
                pcm,CALENDAR_LADDER_HINT_LINES);
            return Ok(())
        }
    }
    anyhow::bail!("original Calendar hint director incomplete: {lines:?}, {pcm:?}, {:?}",vm.state.as_ref().map(|s|&s.stage.log))
}
