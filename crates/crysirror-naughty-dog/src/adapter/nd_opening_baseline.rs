// SPDX-License-Identifier: MPL-2.0
//! First playable retail checkpoint: shared host pad path, independent
//! task/director and native animation receipts. Not a campaign playthrough.
use super::*;

#[derive(Clone,Debug)]
struct Sample {
    root:[f32;3],
    yaw:f32,
    controls:bool,
    held:Option<u32>,
    authored_grip:Option<(u32,usize,f32)>,
    mode:Option<crate::player::Mode>,
    graph:Option<(String,u32,f32)>,
    script:Option<u32>,
    layers:Vec<(String,f32,f32)>,
    folds:Vec<(String,f32)>,
    cpu_nodes:usize,
    cpu_pelvis:Option<crysirror_scene::components::NodePose>,
    raw_left:[f32;2],
    left:[f32;2],
    move_blocked:bool,
    uc1_entry:Option<(crate::uc1_player_graph::GroundGraphOwner,crate::uc1_player_graph::IdleRunRequest)>,
    uc1_desired:Option<crate::uc1_player_graph::GroundDesiredAxis>,
    uc1_entry_state:Option<(bool,Option<(bool,bool,f32)>,bool)>,
    uc1_graph_epoch:Option<(u64,u64)>,
    uc1_release_phase:Option<crate::uc1_player_graph::GroundLeafPhase>,
    uc1_early_turn:Option<(u32,u8)>,
    uc1_facing_owned:bool,
}
fn sample(s:&Session, world: &crysirror_scene::world::World)->Option<Sample>{
    let hero=s.player.as_ref()?;
    let entity=hero.entity?;
    let animation=world.entities(ClientId(1)).into_iter().find(|(id,_,_)|*id==entity)
        .and_then(|(_,_,entity)| entity.animation.as_ref());
    let folds=animation.into_iter().flat_map(|anim|&anim.layers)
        .filter_map(|layer|layer.crossfade_to.map(|w|(layer.clip.clone(),w))).collect();
    let layers=animation.into_iter().flat_map(|anim|&anim.layers)
        .map(|layer|(layer.clip.clone(),layer.time,layer.weight)).collect();
    let actor=hero.anim.as_ref().zip(s.anim_table.as_ref());
    Some(Sample{root:hero.position,yaw:hero.yaw,controls:hero.controls,held:hero.pipe.as_ref().map(|h|h.id),
        authored_grip:hero.grip.and_then(|g|g.body.map(|body|(body,g.edge,g.s))),
        mode:actor.map(|(controller,table)|controller.mode(table)),
        graph:actor.map(|(controller,table)|(controller.name(table),
            controller.anim.machine.state,controller.anim.machine.time)),
        script:s.stage.animations.get(&sid("player")).map(|m|m.clip),
        raw_left:s.stage.pad.left,
        left:s.stage.gameplay_player_pad(hero,s.game.as_ref()).left,
        move_blocked:s.game.as_ref().is_some_and(|g|g.rt.uc3_joypad_command_blocked(sid("move"))),
        uc1_entry:s.stage.uc1_live_initial_run_offer.map(|(owner,request,_)|(owner,request)),
        uc1_desired:s.stage.uc1_live_ground_entry.as_ref().map(|live|live.desired),
        uc1_entry_state:s.stage.uc1_live_ground_entry.as_ref().map(|e|(
            e.todo_steady,e.brake.as_ref().map(|b|(b.short,b.to_idle,b.leaf.current().routed_word())),e.idle_return.is_some())),
        uc1_graph_epoch:s.stage.current_player_component().and_then(|p|Some((p.generation,p.uc1_graph_epoch()?))),
        uc1_release_phase:s.stage.uc1_live_ground_entry.as_ref().zip(s.uc1_ground_graphs.as_ref())
            .and_then(|(entry,graphs)|entry.clock.move_ctrl_release_word(graphs.entry(entry.request.direction))),
        uc1_early_turn:s.stage.uc1_live_ground_entry.as_ref().and_then(|entry|entry.early_turn.as_ref()
            .map(|turn|(turn.owner.selector,if entry.idle_return.is_some(){2}else{u8::from(turn.settle.is_some())}))),
        uc1_facing_owned:s.stage.uc1_dive_facing.is_some(),
        cpu_nodes:animation.map_or(0,|state|state.nodes.len()),
        cpu_pelvis:animation.and_then(|state|state.nodes.get("pelvis").copied()),
        layers,folds})
}
struct Scratch(std::path::PathBuf);
impl Drop for Scratch{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}

fn opening(title:&str,root:&std::path::Path,task:&str,short_release:Option<usize>,side_probe:bool)->Result<()>{
    preview_opening(title,root,task,short_release,side_probe,false)
}
fn preview_opening(title:&str,root:&std::path::Path,task:&str,short_release:Option<usize>,side_probe:bool,
    native_root:bool)->Result<()>{
    let case=if side_probe {"side-steering".into()}
        else {short_release.map_or_else(||"regular".to_owned(),|frame|format!("release-{frame}"))};
    let output=Scratch(std::env::temp_dir().join(format!("crysirror-retail-baseline-{title}-{case}-{}",std::process::id())));
    std::fs::create_dir(&output.0)?;
    let project=serde_json::from_value(json!({"schema":2,"name":"ND retail opening movement evidence","content_revision":"1",
        "canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport","adapter":"crysirror-script-v1",
            "game":"transport","program":[]}]}))?;
    let mut runtime=crysirror_runtime::runtime::Runtime::with_asset_root(project,root,&output.0,
        crysirror_runtime::AdapterRegistry::default())?;
    let mut vm=NaughtyDogVm::new(ClientId(1),Config{title:Some(title.into()),task:Some(task.into()),..Default::default()})?;
    let deadline=std::time::Instant::now()+std::time::Duration::from_secs(210);
    let mut samples=Vec::new();
    let mut loaded=None;
    let mut latest=vec![];
    let mut native_errors=Vec::new();
    let steady_stop_probe=title=="uc1" && !side_probe && short_release==Some(62);
    let steady_probe=title=="uc1" && !side_probe && (short_release==Some(60) || steady_stop_probe);
    let mut steady_offer=None;
    let mut first_steady_facing=None;
    let mut actual_steady_poses=Vec::new();
    let mut actual_steady_stop=Vec::new();
    let mut actual_stock_roots=Vec::new();
    let mut stock_brake_roots=Vec::new();
    let trace_dive_corridor=!native_root && steady_probe && std::env::var_os("ND_TEST_UC1_DIVE_ORIGINAL_CORRIDOR").is_some();
    let mut dive_corridor=Vec::new();
    let release_frame=if steady_stop_probe{62}else if steady_probe{64}else{short_release.unwrap_or(48)};
    // The steady path consumes the full source Run→brake fade
    // before the brake's authored phase gate and 2s idle handoff.
    let repeat_frame=if steady_stop_probe{185}else{155};
    let repeat_uc1=title=="uc1" && (short_release.is_none() || steady_stop_probe) && !side_probe;
    let uc2_lateral=title=="uc2" && side_probe;
    let count=if uc2_lateral{release_frame+21}else if side_probe{160}else if repeat_uc1{repeat_frame+12}else if short_release.is_some(){126}else{73};
    let movement_key=if side_probe{b::KEY_A}else{b::KEY_W};
    while std::time::Instant::now()<deadline && samples.len()<count {
        let phase=samples.len();
        let fwd=(24..release_frame).contains(&phase) || (repeat_uc1 && phase>=repeat_frame);
        let new_press=phase==24 || (repeat_uc1 && phase==repeat_frame);
        let pad=InputFrame{buttons_down:if fwd{movement_key}else{0},
            buttons_pressed:if new_press{movement_key}else{0},..Default::default()};
        runtime.tick(if loaded.is_some(){25}else{16},pad)?;
        vm.step(&mut runtime.host,pad,1_000_000)?;
        let Some(s)=vm.state.as_ref()else{continue};
        latest=s.stage.log.iter().rev().take(10).cloned().collect::<Vec<_>>();
        let Some(plan)=s.plan.as_ref().filter(|_|s.started && s.pending.is_empty())else{continue};
        let Some(hero)=sample(s,&runtime.host.engine.world)else{continue};
        if native_root && phase>=23 && phase<=release_frame+28 {
            if let Some(m)=s.stage.uc1_dive_brake_motion.filter(|m|m.at==s.stage.now) {
                eprintln!("UC1 actual residual brake {phase} {} {:?}->{:?}, speed {:.6}->{:.6}",
                    m.frames,m.before,m.position,m.prior_speed,m.velocity.scalar_180);
                stock_brake_roots.push((phase,m,hero.root));
            }
            let first=s.stage.uc1_dive_first_native_motion.filter(|m|m.at==s.stage.now)
                .map(|m|(m.before,m.next.map(|m|m.0)));
            let fr=s.stage.uc1_dive_fr_motion.filter(|m|m.at==s.stage.now).map(|m|(m.before,m.position));
            let steady=s.stage.uc1_dive_steady_live.filter(|m|m.facing.at==s.stage.now).map(|m|(m.before,m.position));
            let accepted=steady.map(|(a,b)|(a,b,"Run")).or_else(||fr.map(|(a,b)|(a,b,"FR")))
                .or_else(||first.and_then(|(a,b)|Some((a,b?,"Neutral"))));
            if let Some((before,next,source))=accepted {
                let owner=s.stage.current_player_component().context("current original root owner")?;
                let rendered=runtime.host.engine.world.entities(ClientId(1)).into_iter()
                    .find(|(id,_,_)|*id==owner.entity).context("original body rendered instance")?.2.transform.translation;
                let actual_previous=samples.last().map(|f:&Sample|f.root);
                actual_stock_roots.push((phase,source,before,next,actual_previous,hero.root,rendered));
            }
            eprintln!("UC1 same-body root {phase} live={:?} first={first:?} fr={fr:?} steady={steady:?} limit={:?}",
                hero.root,s.stage.uc1_dive_fr_motion_limit.map(|limit|(limit.at,limit.start,limit.delta,
                    limit.background_clear,limit.dynamic_clear)));
        }
        if native_root && phase>=90 && phase<repeat_frame && samples.last().is_some_and(|prev:&Sample|prev.root!=hero.root) {
            let task=s.game.as_ref().and_then(|g|g.rt.inner.task)
                .and_then(|(a,b)|s.game.as_ref().and_then(|g|g.rt.inner.tasks.nodes.get(a))
                    .and_then(|n|n.subnodes.get(b)).map(|r|r.name.as_str()));
            eprintln!("UC1 first conversion {phase} now {:.6} root {:?}, owner {:?} position {:?} zero {:?}, registry {} hulls {:?}, visible {} NPC {} AP {} incoming {:?} support floor {:?} modules",
                s.stage.now,hero.root,s.stage.current_player_component().map(|a|(a.entity,a.generation)),
                samples.last().map(|prev|prev.root),s.stage.uc1_dive_brake_motion.map(|m|(m.at,m.position)),
                NaughtyDogVm::uc1_dive_dynamic_registry_matches(&s.stage),s.stage.uc1_native_seats.keys().collect::<Vec<_>>(),
                !s.player_hidden,s.stage.npc_spawners.len(),s.stage.animations.contains_key(&sid("player")),
                hero.uc1_entry_state,s.stage.ground.height(hero.root[0],hero.root[2],hero.root[1]+0.6));
            eprintln!("UC1 conversion details: stage task {task:?}, swimmers {} boarders {} corpses {} exact {} module wrappers {:?}; {:?}",
                s.stage.uc1_swimmer_live.len(),s.stage.uc1_boarder_live.len(),s.stage.corpses.len(),
                s.stage.uc1_follow_background_incomplete,s.stage.uc1_follow_background.keys().collect::<Vec<_>>(),latest);
        }
        if steady_stop_probe && !fwd && phase>=release_frame
            && let Some(live)=s.stage.uc1_live_ground_entry.as_ref()
            && let Some(active)=live.steady_brake.as_ref()
        {
            assert!(s.stage.current_player_component()==Some(active.outgoing.actor));
            assert_eq!(active.stop.owner.selector,sid("*run-idle*"));
            assert_eq!(active.stop.mirror,0);
            assert_eq!(active.stop.playback.name,"move^idle2");
            assert!(hero.cpu_nodes>0 && hero.layers.is_empty());
            actual_steady_stop.push((phase,active.frames,active.stop.playback.entry_fade.progress[0],
                active.stop.playback.leaf.current().routed_word(),hero.cpu_pelvis.clone()));
        }
        if loaded.is_none() {
            let rt=&s.game.as_ref().context("actual stock task/director")?.rt;
            let (node,row)=rt.inner.task.context("retail opening task bound")?;
            let task=&rt.inner.tasks.nodes[node];
            eprintln!("{title}: actual original checkpoint {}/{} loaded level {}, nav meshes {}",
                task.name,task.subnodes[row].name,plan.level,s.stage.navigation.meshes.len());
            if title=="uc1" {
                let graphs=s.uc1_ground_graphs.as_ref().context("resident original ground catalog")?;
                let source=s.player_rig.as_ref().and_then(|r|r.as_ref()).context("resident original player rig")?;
                let names=graphs.animation_names();
                assert_eq!(names.len(),37);
                assert!(names.iter().all(|name|source.1.iter().any(|clip|
                    clip.name==*name && !clip.align.is_empty())));
                let birth=s.stage.uc1_dive_ground_base.context("owned original Dive Ground birth")?;
                let axis=birth.axis_birth.context("original mounted Continue spawner orientation")?;
                assert_eq!((axis.previous_30,axis.desired_c0),(axis.facing_90,axis.facing_90));
                let facing=glam::Vec3::from_array(axis.facing_90);
                let authored=s.stage.spawners.get(&birth.actor.spawner).context("real Continue spawner")?;
                assert!((facing-glam::Quat::from_array(authored.rotation)*glam::Vec3::Z).length()<2e-6);
                let physical=glam::Quat::from_rotation_y(hero.yaw)*glam::Vec3::Z;
                let planar=facing.with_y(0.).try_normalize().context("horizontal bearing of original birth")?;
                assert!((planar-physical).length()<2e-6);
                eprintln!("UC1 original Ground activation owned body {} stamps previous/current/desired from authored rotation: {:?}, separate host bearing {planar:?}",
                    birth.actor.entity,axis.facing_90);
            }
            loaded=Some((task.name.clone(),task.subnodes[row].name.clone(),plan.level.clone()));
        }
        assert!(hero.root.iter().all(|x|x.is_finite()));
        if trace_dive_corridor && (24..release_frame).contains(&phase)
            && let Some(ride)=s.stage.uc1_live_ground_entry.as_ref()
            && let Some(previous)=samples.last()
        {
            use crate::uc1_player_graph::{GroundCollisionBody,GroundCollisionMove,GroundCollisionShapeBatch};
            let previous:&Sample=previous;
            let body=GroundCollisionBody{id:ride.owner.entity,generation:ride.owner.generation,
                registered_position:hero.root,contact_offset:[0.;3]};
            let v=[hero.root[0]-previous.root[0],0.,hero.root[2]-previous.root[2]];
            let query=GroundCollisionMove::from_velocity(body,v,1.)
                .context("directed tangent of actual held-W fixture")?;
            let Some(GroundCollisionShapeBatch::Dual(pair))=query.world_shapes(body,0,0)
            else{anyhow::bail!("ordinary non-Swim original dual shape");};
            let mut unresolved_background=Vec::new();
            let mut dynamic=[false;2];
            for (i,shape) in pair.into_iter().enumerate() {
                for (name,data) in &s.stage.uc1_follow_background {
                    if !data.known_background_nonblocking_for_flat_dual_motion(shape)? {
                        unresolved_background.push((i,name.as_str()));
                    }
                }
                dynamic[i]=NaughtyDogVm::uc1_dive_dynamic_sphere_clear_for_scope(
                    &mut runtime.host,ClientId(1),&s.stage,&[],s.stage.now,shape.sphere_center.into(),
                    shape.delta.into(),shape.probe.radius+shape.probe.tolerance,Uc1DiveDynamicSphereScope::World914)?;
            }
            if phase==39 {
                // Query the same accepted XZ through both the current
                // compatibility ground and only the exact authored
                // deck's fixed PAT17 triangles. Do not install a new
                // collider or overwrite the actual player position.
                let source=s.stage.uc1_follow_background.get("dive-boat")
                    .context("mounted original Dive Type-E deck source")?;
                assert_eq!(source.islands.len(),11);
                let faces=source.islands.iter().flat_map(|island|&island.groups).flat_map(|group|&group.faces);
                assert_eq!(faces.clone().count(),5752);
                let exact=faces.filter(|face|face.native_surface==0x17)
                    .map(|face|crate::collision::Triangle{vertices:face.vertices,pat:0x17})
                    .collect::<Vec<_>>();
                let mut original=crate::ground::Ground::default();
                original.add_collision(&exact);
                let [x,y,z]=hero.root;
                let authored=original.support(x,z,y+0.6)
                    .context("stock fixed PAT17 deck under the physically reached point")?;
                let current=s.stage.ground.support(x,z,y+0.6)
                    .context("actual active Ground receives the original fixed deck")?;
                assert_eq!(authored.1,None);
                assert_eq!(current.1,None);
                assert!((authored.0-0.650390625).abs()<1e-6);
                assert!((authored.0-current.0).abs()<1e-6);
                if let Some(step)=s.stage.uc1_dive_fr_motion.filter(|step|step.at==s.stage.now) {
                    assert_eq!(hero.root,step.position);
                } else {
                    assert!((authored.0-y).abs()<1e-6);
                }
                eprintln!("UC1 held-W same XZ at sample39: active Ground {current:?} matches installed fixed PAT17 {authored:?}; physical player y={y:.9}; original terrain, not native character solver");
            }
            if dynamic.iter().any(|&clear|!clear) {
                for (i,shape) in pair.into_iter().enumerate().filter(|(i,_)|!dynamic[*i]) {
                    let (start,delta)=(shape.sphere_center.into(),shape.delta.into());
                    let radius=shape.probe.radius+shape.probe.tolerance;
                    let mut foreground=Vec::new();
                    for (&sid,list) in &s.stage.entities {
                        for &id in list {
                            let broad=s.stage.ground.uc1_foreground_bounds_overlap(id,start,delta,radius);
                            if broad==Some(true) {
                                foreground.push((sid,id,s.stage.ground.uc1_foreground_disjoint_native_faces(
                                    id,start,delta,radius)));
                            }
                        }
                    }
                    foreground.sort_unstable();
                    let elena=s.stage.uc1_elena_contact.as_ref().map(|actor|
                        actor.clears_native_world_914(&mut runtime.host,ClientId(1),&s.stage,&[],start,delta,radius));
                    let exact_elena=if matches!(elena,Some(Ok(false))) {
                        s.stage.uc1_elena_contact.as_ref().map(|actor|
                            actor.with_current_capsules(&mut runtime.host,ClientId(1),&s.stage,&[],
                                |rows,joint|crate::uc1_capsule::mounted_world_914_capsule_gap(
                                    rows,start,delta,shape.probe.radius,joint)))
                    }else{None};
                    match exact_elena {
                        Some(Ok(mut rows)) => {
                            rows.sort_by(|a,b|a.2.min(a.4).total_cmp(&b.2.min(b.4)));
                            eprintln!("UC1 held-W Elena geometry {phase}/{i}: (target, group, rigid swept, rigid initial, affine bound, scale) {:x?}",&rows[..rows.len().min(3)]);
                            if let Some(scaled) = rows.iter().find(|row|row.5.into_iter().any(|w|(w-1.).abs()>1e-4)) {
                                eprintln!("UC1 held-W Elena non-unit stock pose transform {phase}/{i}: {scaled:x?}");
                            }
                        }
                        Some(Err(reason)) => eprintln!("UC1 held-W Elena geometry {phase}/{i} unavailable: {reason:#}"),
                        None => (),
                    }
                    let mut crew=Vec::new();
                    for (&hull,seats) in &s.stage.uc1_native_seats {
                        for (slot,_) in seats.summary().into_iter().enumerate().filter(|(_,r)|r.is_some()) {
                            let view=s.stage.uc1_passenger_receiver(hull,slot as u8).map(|owner|
                                uc1_crew::current_passenger_clears_world_914(&s.stage,owner,s.stage.now,start,delta,radius));
                            crew.push((hull,slot,view));
                        }
                    }
                    eprintln!("UC1 held-W dynamic unresolved {phase}/{i}: exact registry {}, foreground {foreground:x?}, Elena {elena:?}, mounted roles {crew:x?}",
                        NaughtyDogVm::uc1_dive_dynamic_registry_matches(&s.stage));
                }
            }
            unresolved_background.sort_unstable();
            let proposal=NaughtyDogVm::uc1_dive_flat_dual_support_proposal(&mut runtime.host,
                ClientId(1),&s.stage,&[],s.stage.now,query,body,0,0,
                crate::uc1_player_graph::GroundSupportState::native_birth(true),false)?;
            eprintln!("UC1 held-W corridor sample {phase} root {:?} tangent {v:?}: static unresolved {unresolved_background:?}; dynamic {dynamic:?}; directed vote {:?}",hero.root,proposal.as_ref().map(|(p,r)|(*p,r.supported)));
            dive_corridor.push((phase,unresolved_background.is_empty(),dynamic,proposal.is_some()));
        }
        if !native_root && steady_probe && steady_offer.is_none() && (24..release_frame).contains(&phase)
            && let (Some(ride),Some(graphs))=(s.stage.uc1_live_ground_entry.as_ref(),s.uc1_ground_graphs.as_ref())
        {
            use crate::uc1_player_graph::{GroundCollisionMove, GroundGraphOwner};
            let entry=graphs.entry(ride.request.direction);
            let owner=GroundGraphOwner{selector:ride.request.direction.internal_selector(),
                generation:ride.owner.uc1_graph_epoch().context("live source epoch")?};
            if let Some((steady,fade))=ride.clock.steady_departure(entry,owner) {
                let leaf=ride.clock.move_ctrl_release_word(entry).context("original first directional clock")?.routed_word();
                // Real body-owned base phase, not a newly selected clip
                // zero or the outgoing directional +112=.9 clock.
                let base=s.stage.uc1_dive_first_run_base(ride)
                    .context("first native controller birth still belongs to this live body and entry")?;
                assert_eq!(base.graph,GroundGraphOwner{selector:sid("*player-base*"),..owner});
                assert_eq!(base.control.words[8].to_bits(),0_u32);
                let ready=ride.steady_offer.as_ref()
                    .context("physical producer prepared original Run successor without a fixture activation")?;
                assert_eq!((ready.owner,ready.base,ready.fade),(steady,base.graph,fade));
                let birth=ready.clocks.release_sample(ready.owner).context("original bound move leaf")?.routed_word();
                assert_eq!(birth,base.control.words[8]);
                assert_ne!(birth,leaf);
                assert!(ready.clocks.release_sample(GroundGraphOwner{generation:steady.generation+1,..steady}).is_none());
                eprintln!("UC1 first live body {} uses its original *move-ctrl* +48 birth {birth} instead of outgoing +112={leaf:.3}; all 8 mounted steady clocks bind without an injected phase",ride.owner.entity);
                let game=s.game.as_ref().context("native Dive task receipt")?;
                let (node,row)=game.rt.inner.task.context("current Dive task")?;
                let sub=&game.rt.inner.tasks.nodes[node].subnodes[row];
                let flags=game.rt.dc.mem.u32(sub.native+0x28)?;
                let task_gate=s.stage.uc1_ground_task_blend.last_write();
                assert_eq!(sub.name,"encounter-first-wave");
                assert_eq!(flags,0x80);
                let side=game.rt.inner.tasks.find_in_node(sid("dive-boat"),sid("encounter-common"))
                    .context("original parallel Dive manager")?;
                assert_eq!(game.rt.inner.tasks.activation(&game.rt.dc,side)?,crate::task::Activation::Running);
                assert_eq!(game.rt.dc.mem.u32(game.rt.inner.tasks.nodes[side.0].subnodes[side.1].native+0x28)?,0x14);
                assert_eq!(task_gate,Some((sid("encounter-common"),true)));
                eprintln!("UC1 held-W original Run prerequisite: current foreground +28={flags:#x} wrote nothing; live parallel encounter-common +28=0x14 enables the 5/s Run blend");
                let damped=base.damping.context("same physical owner has uninterrupted ordinary game-time damper history")?;
                assert!(damped.samples>=24 && damped.game_seconds>0.6);
                assert!(damped.state.values[0]>0.5 && damped.state.values[0]<1.);
                assert_eq!(damped.state.values[1],0.,"real held stick is not the separate Sprint debug event");
                eprintln!("UC1 held-W owned Run dampers after {} physical ticks ({:.3}s): {:?}, derivative {:?}",
                    damped.samples,damped.game_seconds,damped.state.values,damped.state.derivatives);
                let ports=ready.outgoing_speed_ports.context("same-tick original Run port +28/+32 source")?;
                assert_eq!(ports.payload_1c,damped.state.values[0]*0.98_f32);
                assert_eq!(ports.payload_20,damped.state.values[0].mul_add(1.2,1.-damped.state.values[0]));
                assert!(ports.payload_1c>0.95 && ports.payload_20>1.19);
                eprintln!("UC1 held-W authored candidate outgoing Run ports +28={:.7}, +32={:.7}; no successor turn or slope pose assumed",
                    ports.payload_1c,ports.payload_20);
                let consecutive_facing=samples.iter().rev().take_while(|p|p.uc1_facing_owned).count();
                let route=samples.iter().enumerate().take(phase).skip(24)
                    .map(|(i,p)|(i,p.uc1_facing_owned,p.yaw)).collect::<Vec<_>>();
                eprintln!("UC1 preceding consecutive authored facing steps at steady departure: {}, current owner {}; route {route:?}",
                    consecutive_facing,hero.uc1_facing_owned);
                assert!(consecutive_facing>=24 && hero.uc1_facing_owned,
                    "rigid original Elena negative must preserve the physical facing owner");
                let facing=ready.outgoing_facing.context("same original actor/frame supplies outgoing signed-facing inputs")?;
                assert_eq!(facing.source,owner);
                assert_eq!(facing.at,s.stage.now);
                assert!(facing.step>0.);
                let previous=samples.last().context("preceding physical state")?.yaw;
                let heading=|axis:[f32;3]|axis[0].atan2(axis[2]);
                assert!((heading(facing.previous)-previous).abs()<2e-6);
                assert!((heading(facing.accepted)-hero.yaw).abs()<2e-6);
                assert!(heading(facing.desired)>heading(facing.accepted)
                    && heading(facing.accepted)>heading(facing.previous));
                eprintln!("UC1 steady offer actual same-frame orientation: previous {:?}, accepted {:?}, desired {:?}; dt {:.6}; successor turn not yet active",
                    facing.previous,facing.accepted,facing.desired,facing.step);
                let query=GroundCollisionMove::support_at(hero.root,true).context("mounted geometry scout shape")?;
                let mut coverage=s.stage.uc1_follow_background.iter().map(|(name,background)|
                    (name,background.flat_type_e_support(query))).collect::<Vec<_>>();
                coverage.sort_by_key(|x|x.0);
                eprintln!("UC1 mounted sustained W: live original first directional clock {leaf:.5} at sample {phase}; run owner {steady:?}, candidate fade {fade:?}, actor root {:?}; flat Type-E support geometry only {coverage:?}",hero.root);
                let support=NaughtyDogVm::uc1_dive_published_flat_primary_support(&mut runtime.host,
                    ClientId(1),&s.stage,&[],s.stage.now,query)
                    .context("mounted flat primary support and actual dynamic partition coverage")?
                    .context("stock static plane is not publishable when a live registered shape is unresolved")?;
                assert_eq!((support.packet_pat,support.normal_q15),(0x17,[0,i16::MAX,0]));
                // The probe now starts from the actual authored deck
                // height. Compare the original radius/displacement to
                // that raw plane, not the obsolete rendered-art height.
                let planar_fraction=(query.origin[1]-0.650390625-query.probe.radius)/-query.delta[1];

                assert!((support.fraction-planar_fraction).abs()<1e-6);
                let mut vote=crate::uc1_player_graph::GroundSupportState::native_birth(true);
                assert!(vote.accept_primary(Some(support.original_input())).is_none());
                assert!(vote.supported && !vote.restrict_fast_mix);
                eprintln!("UC1 mounted sustained W: same accepted scene sample excludes all registered competing bodies; original primary 786 vote supported and +131 cleared (no world solve)");
                // Preserve the earlier directed positive and negative
                // controls at their recorded compatible root. Repeating
                // its tangent from a different, newly live root would
                // test a different, unexecuted surface intersection.
                // The default mounted driver below separately checks
                // every actual native owner's 914/786 endpoint.
                let directed_root=[3.420585,0.650390625,8.157027];
                let tangent=[0.12871933,0.,-0.07701492];
                let body=crate::uc1_player_graph::GroundCollisionBody{
                    id:ride.owner.entity,generation:ride.owner.generation,
                    registered_position:directed_root,contact_offset:[0.;3],
                };
                let query=GroundCollisionMove::from_velocity(body,tangent,1.)
                    .context("observed tangent in directed geometry test")?;
                let Some(crate::uc1_player_graph::GroundCollisionShapeBatch::Dual(spheres))=
                    query.world_shapes(body,0,0) else{anyhow::bail!("original dual shape test")};
                let mut proofs=vec![];
                for (pak,background) in &s.stage.uc1_follow_background {
                    let a=background.known_background_nonblocking_for_flat_dual_motion(spheres[0])?;
                    let b=background.known_background_nonblocking_for_flat_dual_motion(spheres[1])?;
                    if !(a&&b) {proofs.push((pak,a,b));}
                }
                proofs.sort_by_key(|(name,..)|*name);
                assert!(proofs.is_empty(),"original all-package dual shape exclusion changed: {proofs:?}");
                let mut dynamic=[false;2];
                for (i,sphere) in spheres.into_iter().enumerate() {
                    dynamic[i]=NaughtyDogVm::uc1_dive_dynamic_sphere_clear(&mut runtime.host,ClientId(1),
                        &s.stage,&[],s.stage.now,sphere.sphere_center.into(),sphere.delta.into(),
                        sphere.probe.radius+sphere.probe.tolerance)?;
                }
                if !dynamic[0] {
                    let sphere=spheres[0];
                    let (from,motion)=(sphere.sphere_center.into(),sphere.delta.into());
                    let r=sphere.probe.radius+sphere.probe.tolerance;
                    let overlap=s.stage.ground.uc1_foreground_registered_bounds_overlap(from,motion,r);
                    let mut body_candidates=vec![];
                    for (&spawner,ids) in &s.stage.entities {
                        for &id in ids {
                            if s.stage.ground.uc1_foreground_bounds_overlap(id,from,motion,r)==Some(true) {
                                body_candidates.push((spawner,id,s.stage.ground
                                   .uc1_foreground_disjoint_native_faces(id,from,motion,r)));
                            }
                        }
                    }
                    body_candidates.sort_unstable();
                    let elena=s.stage.uc1_elena_contact.as_ref()
                        .map(|owner|owner.clears_native_sphere(&mut runtime.host,ClientId(1),&s.stage,
                            &[],from,motion,r)).transpose()?;
                    let mut crew=vec![];
                    for (&hull,seats) in &s.stage.uc1_native_seats {
                        for (slot,row) in seats.summary().into_iter().enumerate() {
                            if row.is_none(){continue;}
                            let clear=s.stage.uc1_passenger_receiver(hull,slot as u8).map(|owner|
                                uc1_crew::current_passenger_clears_native_sphere(&s.stage,owner,s.stage.now,from,motion,r))
                                .transpose()?;
                            crew.push((hull,slot,clear));
                        }
                    }
                    eprintln!("UC1 unresolved lower 914: foreground bounds {overlap} {body_candidates:x?}, Elena clearance {elena:?}, native passenger clearance {crew:x?}");
                }
                let same_owner=NaughtyDogVm::uc1_dive_flat_dual_nonblocking_world_motion(&mut runtime.host,
                    ClientId(1),&s.stage,&[],s.stage.now,query,body,0,0,false)?;
                let stale=crate::uc1_player_graph::GroundCollisionBody{generation:body.generation+1,..body};
                assert!(!NaughtyDogVm::uc1_dive_flat_dual_nonblocking_world_motion(&mut runtime.host,
                    ClientId(1),&s.stage,&[],s.stage.now,query,stale,0,0,false)?);
                let mut precise=[false;2];
                for (i,shape) in spheres.into_iter().enumerate() {
                    precise[i]=NaughtyDogVm::uc1_dive_dynamic_sphere_clear_for_scope(
                        &mut runtime.host,ClientId(1),&s.stage,&[],s.stage.now,shape.sphere_center.into(),
                        shape.delta.into(),shape.probe.radius+shape.probe.tolerance,Uc1DiveDynamicSphereScope::World914)?;
                }
                assert!(dynamic[1],"coarse upper sphere remains clear above the stock deck");
                assert_eq!(precise,[true,true],"both separately posed 914 spheres must actually clear");
                assert!(same_owner);
                let plate=*s.stage.entities.get(&sid("dive-boat-groundplate-2"))
                    .and_then(|ids|ids.first()).context("actual still-owned original deckplate")?;
                let dirty=[json!({"op":"set_transform","id":plate})];
                assert!(!NaughtyDogVm::uc1_dive_flat_dual_nonblocking_world_motion(&mut runtime.host,
                    ClientId(1),&s.stage,&dirty,s.stage.now,query,body,0,0,false)?,
                    "proved bind-frame clearance cannot survive a pending plate change");
                let blocked=GroundCollisionMove::from_velocity(body,[0.,0.,0.7],1.)
                    .context("directed negative-control motion toward the original plate")?;
                assert!(!NaughtyDogVm::uc1_dive_flat_dual_nonblocking_world_motion(&mut runtime.host,
                    ClientId(1),&s.stage,&[],s.stage.now,blocked,body,0,0,false)?,
                    "do not discard the plate when moving toward its actual side");
                let (next,contact)=NaughtyDogVm::uc1_dive_flat_dual_support_proposal(&mut runtime.host,
                    ClientId(1),&s.stage,&[],s.stage.now,query,body,0,0,vote,false)?
                    .context("directed same-owner query with subsequent original support")?;
                assert!(contact.supported && !contact.restrict_fast_mix);
                assert_eq!(contact.normal(),vote.normal(),"a 786 read is not a replacement world normal");
                let supplied=glam::Vec3::from_array(directed_root)+glam::Vec3::from_array(tangent);
                assert!((glam::Vec3::from_array(next)-supplied).length()<2e-6);
                eprintln!("UC1 mounted 914 horizontal directed probe (not original native velocity): 12 stock packages excluded; dynamic coarse {dynamic:?}, original-piece refinement {precise:?}, same-owned pair accepted {same_owner}, next original support {:?}",(next,contact));
                steady_offer=Some((phase,steady,fade,leaf));
            }
        }
        let trace_steering=std::env::var_os("ND_TEST_STOCK_STEERING_COVERAGE").is_some();
        let elena_boundary=steady_probe && (33..=36).contains(&phase);
        if title=="uc1" && (elena_boundary || phase>=24 && phase<=(if trace_steering{release_frame.min(52)}else{31})
            && (side_probe || trace_steering))
        {
            use crate::uc1_player_graph::{GroundGraphOwner,GroundTurnFacing};
            let actor=s.player.as_ref().context("mounted live player")?;
            if let Some(live)=s.stage.uc1_live_ground_entry.as_ref() {
                let graphs=s.uc1_ground_graphs.as_ref().context("mounted graph")?;
                let entry=graphs.entry(live.request.direction);
                let owner=GroundGraphOwner{selector:live.request.direction.internal_selector(),
                    generation:live.owner.uc1_graph_epoch().context("same retired/delivered owner fence")?};
                let target=live.desired.desired;
                let facing=GroundTurnFacing::bind_directional_entry(entry,live.request,owner,target,0.)
                    .context("directional steering owner")?;
                let [a,b]=facing.obstacle_shapes(owner,actor.position,sid("run")).context("authored pre-steering probes")?;
                for (i,probe) in [a,b].into_iter().enumerate() {
                    let start=probe.sphere_center.into();
                    let delta=probe.delta.into();
                    let r=probe.probe.radius;
                    let resident:std::collections::BTreeMap<_,_>=s.stage.uc1_follow_background.iter().map(|(pak,g)|
                        (pak,g.known_background_clear_of_turn_probe(probe).unwrap_or(false))).collect();
                    let mut registered=std::collections::BTreeMap::new();
                    for sid in s.stage.uc1_dive_props.keys().chain(s.stage.uc1_boat_platforms.iter()) {
                        for id in s.stage.entities.get(sid).into_iter().flatten() {
                            registered.insert((*sid,*id),s.stage.ground.uc1_foreground_bounds_overlap(*id,start,delta,r));
                        }
                    }
                    let mut actor_bounds=std::collections::BTreeMap::new();
                    for &id in s.stage.npc_spawners.iter().chain(&s.stage.party_spawners).chain(&s.stage.script_npcs) {
                        if s.stage.visible.contains(&id) {
                            let elena=s.stage.uc1_elena_contact.as_ref().filter(|b|b.actor==id);
                            actor_bounds.insert(id,elena.map(|b|{
                                let broad=b.clearance(&s.stage,&[],start,delta,r);
                                let affine=b.clears_native_sphere(&mut runtime.host,ClientId(1),&s.stage,&[],start,delta,r);
                                let rigid=b.clears_steering_sphere(&mut runtime.host,ClientId(1),&s.stage,&[],start,delta);
                                (broad,affine.map_err(|error|format!("{error:#}")),rigid.map_err(|error|format!("{error:#}")))
                            }));
                        }
                    }
                    let passenger_bounds:std::collections::BTreeMap<_,_>=s.stage.uc1_native_seats.keys()
                        .copied().filter(|hull|s.stage.visible.contains(hull))
                        .flat_map(|hull|(0..4).filter_map(move |seat|
                            s.stage.uc1_passenger_receiver(hull,seat).map(|owner|
                                ((hull,seat),uc1_crew::current_passenger_clears_steering_sphere(
                                    &s.stage,owner,s.stage.now,start,delta).ok())))).collect();
                    let coherent=NaughtyDogVm::uc1_dive_published_steering_probe(
                        &mut runtime.host,ClientId(1),&s.stage,&[],s.stage.now,probe).map_err(|error|format!("{error:#}"));
                    if side_probe && (24..=release_frame).contains(&phase) {
                        assert!(matches!(coherent, Ok(Some(crate::uc1_player_graph::GroundFacingProbeResult::Miss))),
                            "unresolved A steering source {phase}/{i}: {coherent:?}");
                    }
                    if trace_steering || elena_boundary { eprintln!("UC1 steering source evidence phase={phase} probe={i} root={:?} yaw={:.5} target={target:?} coherent={coherent:?} resident={resident:?} incomplete={} actors={actor_bounds:?} passengers={passenger_bounds:?} rigid={registered:?} any_rigid={} swimmers={} boarders={} seated={} ragdolls={}",
                        actor.position,actor.yaw,s.stage.uc1_follow_background_incomplete,
                        s.stage.ground.uc1_foreground_registered_bounds_overlap(start,delta,r),
                        s.stage.uc1_swimmer_live.len(),s.stage.uc1_boarder_live.len(),s.stage.uc1_native_seats.len(),
                        s.stage.ragdoll_loops.keys().filter(|sid|s.stage.visible.contains(sid)).count()); }
                }
            }
        }
        native_errors=s.game.as_ref().unwrap().rt.inner.errors.iter().take(12).cloned().collect();
        if steady_probe && let Some(trial)=s.stage.uc1_dive_steady_facing_trial.filter(|t|t.incoming.at==s.stage.now) {
            assert!(first_steady_facing.replace((phase,trial)).is_none());
        }
        if steady_probe && let Some(held)=s.stage.uc1_dive_steady_live.filter(|p|p.facing.at==s.stage.now) {
            let offer=s.stage.uc1_live_ground_entry.as_ref().and_then(|live|live.steady_offer.as_ref())
                .context("real held Run draw lost its owned clock")?;
            let feedback=offer.phase_feedback.context("authored Run feedback was not published")?;
            assert_eq!(held.facing.source,offer.owner);
            assert_eq!(s.stage.uc1_dive_ground_base.context("same original Run controller base")?
                .control.words[8],feedback.move_ctrl_30);
            assert_eq!(feedback.move_ctrl_30,feedback.move_ctrl_6c);
            assert!(hero.cpu_nodes>=30 && hero.layers.is_empty(),
                "the engine did not apply the native ordinary Run joint buffer");
            actual_steady_poses.push((phase,held.frames,offer.fade.progress[0],feedback.move_ctrl_30,
                hero.cpu_pelvis.context("actual hosted steady pelvis")?,held.position,hero.root));
        }
        samples.push(hero);
    }
    let fmt=|i:usize|{
        let a=&samples[i];
        format!("{i}: pos {:?}, controls {}, pipe {:?}, mode {:?}, graph {:?}, script {:?}, move blocked {}, raw left {:?}, effective left {:?}, submitted layers {:?}",
            a.root,a.controls,a.held,a.mode,a.graph,a.script,a.move_blocked,a.raw_left,a.left,a.layers)
    };
    for i in [0,12,23,24,25,28,32,36,44,47,48,54,60,72,147,154,155,156,160,166]{
        if i < samples.len() { eprintln!("{title} {}",fmt(i)); }
    }
    ensure!(samples.len()==count,"{title} mounted checkpoint / actor: {}/{} samples, latest {:?}",samples.len(),count,latest);
    assert!(samples.iter().any(|x|!x.layers.is_empty()),
        "{title} original actor has no animation driver");
    if uc2_lateral {
        let session=vm.state.as_ref().context("still mounted stock first train")?;
        let (body,edge,start_s)=samples[23].authored_grip.context("first actual rail grip has an owner")?;
        assert_eq!(edge,7,"actual stock first rail's starting segment");
        assert!(session.stage.entities.get(&sid("trn-wrk-rail-1"))
            .is_some_and(|ids|ids.contains(&body)),"original physical handrail");
        assert_eq!(samples[24].left,[-1.,0.],"real A admitted without forcing a traversal command");
        let next=(24..release_frame).find(|&i|samples[i].authored_grip
            .is_some_and(|(owner,edge,_)|owner==body && edge==5))
            .with_context(||format!("actual handrail 7→5 does not occur: last {:?}",samples.last()))?;
        assert!(samples[23..=next].iter().all(|frame|frame.mode==Some(crate::player::Mode::Hang)));
        let (_,_,arrived_s)=samples[next].authored_grip.unwrap();
        assert!(native_errors.is_empty(),"{native_errors:?}");
        eprintln!("UC2 first physical rail A: owned rail {body}, segment 7 at {start_s:.5}m → 5 at {arrived_s:.5}m on sample {next}, no false pull-up");
        return Ok(());
    }
    if side_probe {
        assert_eq!(samples[24].raw_left,[-1.,0.],"real host side-stick ingress");
        let target=samples[24].uc1_desired.context("physical A entered true original directional graph")?.desired;
        let heading=|yaw| (glam::Quat::from_rotation_y(yaw)*glam::Vec3::Z)
            .dot(glam::Vec3::from_array(target)).clamp(-1.,1.).acos().to_degrees();
        let before=heading(samples[23].yaw);
        let after=heading(samples[24].yaw);
        assert!(before>90. && after>90. && after<before,
            "real rear-side body response must move without snapping: {before:.3}° → {after:.3}°");
        assert!(samples[24].controls && native_errors.is_empty());
        eprintln!("UC1 actual three-frame A: heading delta {before:.3}° before, {after:.3}° after first sample.");

        // Independent original controller oracle, driven by the three
        // physical A samples above. It does not mutate the actual host.
        use crate::uc1_player_graph::{GroundGraphOwner,GroundTurnFacing,GroundTurnFacingGate};
        use glam::{Quat,Vec3};
        let session=vm.state.as_ref().context("same mounted side sample's session")?;
        let graphs=session.uc1_ground_graphs.as_ref().context("original four explicit route owners")?;
        let idle=session.uc1_neutral_idle.as_ref().context("original neutral graph")?;
        let (neutral,entry)=samples[24].uc1_entry.context("actual neutral→directional request")?;
        let direction=GroundGraphOwner{selector:entry.direction.internal_selector(),..neutral};
        let mut shadow=Quat::from_rotation_y(samples[23].yaw)*Vec3::Z;
        let mut derivative=0.;
        let frame=GroundTurnFacingGate{word_7c:0,word_80:1,phase_70:0.,start_74:0.,end_78:0.};
        for (i,sample) in samples[24..release_frame].iter().enumerate() {
            let target=sample.uc1_desired.context("same stock desired axis")?.desired;
            let own=if i==0 {neutral}else{direction};
            let mut steering=if i==0 {
                GroundTurnFacing::bind_neutral(idle,own,target,derivative)
            }else{
                GroundTurnFacing::bind_directional_entry(graphs.entry(entry.direction),entry,own,target,derivative)
            }.context("original neutral or directional side-request steering owner")?;
            assert!(shadow.dot(target.into())>=-0.5, "stock mode-1 reversal cannot be reachable here");
            shadow=steering.advance(own,shadow.to_array(),frame,0.025,1.)
                .context("original non-reversal facing response")?.0.into();
            derivative=steering.derivative;
        }
        let last=&samples[release_frame-1];
        let target=last.uc1_desired.context("retained original A direction")?.desired;
        let release=last.uc1_release_phase.context("first entry leaf's original release clock")?;
        let mirror=graphs.initial_mirror_word().context("original initial mirror component")?;
        let (turn,receiver,_)=graphs.directional_turn(entry,direction,release,target,
            GroundTurnFacing::planar_orientation(shadow.to_array()).context("native source quaternion")?,mirror)
            .context("original three-frame A selects exact misaligned release")?;
        let remainder=shadow.dot(target.into()).clamp(-1.,1.).acos().to_degrees();
        assert!((90. ..100.).contains(&remainder) && receiver.generation==direction.generation);
        assert_eq!(receiver.selector,sid("*idle-turn-bl*"));
        let authored=receiver.selector;
        assert_eq!(samples[release_frame].uc1_early_turn,Some((authored,0)));
        assert!(samples[release_frame].uc1_facing_owned && samples[release_frame].cpu_nodes>=30);
        let posed_forward=Quat::from_rotation_y(last.yaw)*Vec3::Z;
        assert!(posed_forward.distance(shadow)<2e-4,"real rendered heading must match independent stock calculation");
        let settle=(release_frame+1..count).find(|&i|samples[i].uc1_early_turn==Some((authored,1)))
            .with_context(||format!("original angular turn never reached settle: {latest:?}"))?;
        let resume=(settle+1..count).find(|&i|samples[i].uc1_early_turn==Some((authored,2)))
            .with_context(||format!("stock settle never offered neutral: {latest:?}"))?;
        let finished=(resume+1..count).find(|&i|samples[i].uc1_early_turn.is_none()
            && samples[i].layers.len()==2 && samples[i].layers[0].0=="idle-base-big2"
            && samples[i].folds.is_empty()).with_context(||format!("did not retire to neutral: {latest:?}"))?;
        assert!((79..=81).contains(&(finished-resume)));
        let branch_angle=|phase:usize|(Quat::from_rotation_y(samples[phase].yaw)*Vec3::Z)
            .dot(target.into()).clamp(-1.,1.).acos().to_degrees();
        assert!(branch_angle(release_frame)>90. && branch_angle(settle)<15.,
            "original turn must consume most of the real remaining angle");
        assert!(samples[settle..resume].iter().any(|pose|pose.layers.iter()
            .any(|(name,_,_)|name=="idle^turn-180-l-o^idle-settle")));
        assert!(samples[release_frame..=finished].iter().all(|sample|sample.uc1_graph_epoch
            .is_some_and(|(_,epoch)|epoch==receiver.generation)));
        let new_idle=&samples[resume];
        assert_eq!(new_idle.folds.last().map(|(name,w)|(name.as_str(),*w)),Some(("idle-base-big2",0.)));
        assert!(native_errors.is_empty(),"{native_errors:?}");
        eprintln!("UC1 mounted A: {remainder:.3}° retained at original source phase {:.5}, BackLeft {authored:08x} clip mix {:.5}; body at {:.3}° for settle, real turn→settle→idle at {release_frame}/{settle}/{resume}/{finished}; side-turn root still uses compatibility integrator",
            release.routed_word(),turn.clip_mix,branch_angle(settle));
        return Ok(());
    }
    if title=="uc1" && !native_root {
        let target=samples[24].uc1_desired.context("physical W entered the stock movement graph")?.desired;
        let error=|yaw| (glam::Quat::from_rotation_y(yaw)*glam::Vec3::Z)
            .dot(glam::Vec3::from_array(target)).clamp(-1.,1.).acos().to_degrees();
        let [before,first,next]=[23,24,25].map(|i|error(samples[i].yaw));
        assert!(samples[24].uc1_facing_owned && samples[25].uc1_facing_owned,
            "stock moderate-angle body consumer lacks first/second physical snapshot: {before:.3}° → {first:.3}° → {next:.3}°");
        assert!(before>first && first>next && next>0.5,
            "native measured W body steering must advance across frames, not snap: {before:.3}° → {first:.3}° → {next:.3}°");
        let first_step=glam::Vec3::from_array(samples[24].root)
            -glam::Vec3::from_array(samples[23].root);
        assert!((first_step.length()-0.009375).abs()<2e-5,
            "actual root must consume first original +16, not a 6m/s host step: {first_step:?}");
        let facing=glam::Quat::from_rotation_y(samples[24].yaw)*glam::Vec3::Z;
        assert!(first_step.normalize().dot(facing)>0.99999);
        eprintln!("UC1 actual W body steering: {before:.3}° → {first:.3}° → {next:.3}° with original first native root");
    }
    if native_root {
        let a=glam::Vec3::from_array(samples[23].root);
        let b=glam::Vec3::from_array(samples[24].root);
        assert!(((b-a).length()-0.009375).abs()<2e-5,
            "stock first +16 exactly once: {:?} -> {:?}",a,b);
        assert_eq!(actual_stock_roots.iter().map(|r|r.0).collect::<Vec<_>>(),
            (24..release_frame).collect::<Vec<_>>(),"native root lost its held-input owner: {latest:?}");
        assert_eq!(actual_stock_roots[0].1,"Neutral");
        assert!(actual_stock_roots.iter().any(|r|r.1=="FR"));
        assert!(actual_stock_roots.iter().any(|r|r.1=="Run"));
        for (frame,source,before,next,previous,actual,rendered) in actual_stock_roots {
            assert_eq!(Some(before),previous,"native query not based on the actual {source} root in {frame}");
            assert_eq!(next,actual,"original endpoint must commit exactly once in {source} sample {frame}");
            assert!((glam::Vec3::from(rendered)-glam::Vec3::from(next)).length()<=2e-6,
                "scene owner rendered a different endpoint in {source} sample {frame}: {rendered:?} vs {next:?}");
        }
        let travelled=a.distance(glam::Vec3::from_array(samples[release_frame-1].root));
        assert!(travelled>1.,"physical held travel dropped: {travelled}");
        let first=stock_brake_roots.first().context("no certified 914+786 on the physical release tick")?;
        assert_eq!(first.0,release_frame);
        assert_eq!(first.1.before,samples[release_frame-1].root);
        for (frame,brake,got) in &stock_brake_roots {
            assert_eq!(brake.position,*got,"stock brake was not the actual frame {frame} recipient");
            assert!((brake.prior_speed-brake.velocity.scalar_180-brake.prior_speed.min(0.375)).abs()<1e-6);
        }
        assert!(stock_brake_roots.windows(2).all(|w|w[1].0==w[0].0+1 && w[0].1.position==w[1].1.before));
        let zero=stock_brake_roots.iter().find(|receipt|receipt.1.velocity.scalar_180==0.)
            .context("occlusion/contact quarantine stopped the original route before its zero-speed sample")?;
        assert_eq!(zero.0,release_frame+13,"original 15m/s² decay from actual held speed");
        let restored=samples.iter().enumerate().take(repeat_frame).skip(zero.0)
            .find(|(_,s)|s.uc1_entry_state.is_none() && s.layers.len()==2
                && s.layers[0].0=="idle-base-big2" && s.layers[1].0=="idle")
            .context("real same-body run brake never returned to original neutral")?.0;
        if let Some((i,f))=samples.iter().enumerate().take(repeat_frame).skip(zero.0).find(|(_,s)|s.root!=zero.2) {
            anyhow::bail!("the host floor overwrote original supported root at {i}: {:?} -> {:?}, state {:?}, layers {:?}",
                zero.2,f.root,f.uc1_entry_state,f.layers);
        }
        assert!(samples[repeat_frame..].iter().any(|s|s.uc1_entry_state.is_some()
            && s.layers.iter().any(|(clip,_,w)|clip=="idle^move-b" && *w>0.)),
            "second physical W must still enter the original directional pose");
        eprintln!("UC1 actual physical W released to original zero after {} owned root samples (position {:?}), neutral at {restored}, new W pose admitted",
            zero.0-release_frame+1,zero.2);
        let generation=samples[24].uc1_graph_epoch.context("first live owner")?;
        assert!(samples[24..release_frame+2].iter().all(|sample|sample.uc1_graph_epoch==Some(generation)));
        return Ok(());
    }
    if steady_probe {
        let Some((phase,steady,mut fade,leaf))=steady_offer else {
            anyhow::bail!("physical sustained W never exposed the mounted original first leaf's steady candidate: {latest:?}");
        };
        assert!((45..54).contains(&phase) && (0.9 ..1.).contains(&leaf));
        assert_eq!(steady.selector,sid("*run*"));
        let session=vm.state.as_ref().context("current actual Dive session")?;
        let motion=session.stage.uc1_dive_first_native_motion
            .context("first native neutral motion from actual W and both original support envelopes")?;
        assert_eq!(motion.before,samples[23].root);
        assert!(Some(motion.actor)==session.stage.current_player_component());
        assert!(motion.at<session.stage.now && motion.speed>0.);
        assert_eq!(motion.proposal.scalar_180,0.375);
        assert!(motion.previous_support.supported && !motion.previous_support.restrict_fast_mix);
        let native=glam::Vec3::from(motion.proposal.vector_160)*0.025;
        let actual=glam::Vec3::from(samples[24].root)-glam::Vec3::from(samples[23].root);
        assert!(native.length()>0. && native.distance(actual)<2e-6);
        let candidate=motion.next.context("first stock-velocity step resolves on actual mounted foreground")?;
        assert_eq!(candidate.0,samples[24].root);
        assert_eq!(candidate.1.normal(),[0.,1.,0.]);
        let fr=session.stage.uc1_dive_fr_motion.context("next physical held-W sustains original FR velocity")?;
        eprintln!("UC1 stock FR world proposal: {} sequential mounted held-W samples, root {:?}, +16 {:?}, normal {:?}, limit {:?}",
            fr.frames,fr.position,fr.velocity.vector(),fr.contact.normal(),session.stage.uc1_dive_fr_motion_limit);
        assert!(fr.actor==motion.actor && fr.frames>=12 && fr.at>motion.at);
        assert_eq!(fr.source.selector,crate::uc1_player_graph::IdleRunDirection::FrontRight.internal_selector());
        assert!(fr.contact.supported);
        assert_eq!(fr.contact.normal(),[-96i16,32761,658].map(|v|f32::from(v)/32768.));
        assert_eq!(fr.position[1],0.6518167);
        let (next,trial)=first_steady_facing.context("next actual held-W reaches both original Run facing probes")?;
        assert_eq!(next,phase+1);
        assert_eq!(trial.incoming.source,steady);
        assert_eq!(trial.incoming.previous,trial.outgoing.accepted);
        assert_ne!(trial.incoming.previous,trial.incoming.accepted);
        assert!(trial.incoming.at>trial.outgoing.at);
        assert!(trial.turn.value.is_finite() && trial.turn.derivative.is_finite());
        assert!(trial.speed_ports.payload_1c>0.95 && trial.speed_ports.payload_20>1.19);
        let mirror=trial.mirror.context("first stock ordinary FR→Run preserves +96 separate from actor mirror")?;
        assert_eq!((mirror.move_ctrl_60,mirror.actor_word),(0,0));
        eprintln!("UC1 candidate Run frame {next}, actor {}: the next actual pad/probe pair supplies {:?} -> {:?}, signed turn +68={:.7}, derivative +64={:.7}; inspect actual joint publication below",
            trial.actor.entity,trial.incoming.previous,trial.incoming.accepted,trial.turn.value,trial.turn.derivative);
        assert_eq!(fade.tick(0.15),Some([0.5;2]));
        assert!(samples[phase].layers.iter().any(|(clip,_,w)|clip=="idle^move-b" && *w==1.));
        assert!(native_errors.is_empty(),"{native_errors:?}");
        if trace_dive_corridor {
            // Extrapolating the previous displacement once more from the
            // new root crosses an unresolved original Type-E lower seam.
            // No support or motion may be inferred for that extra query.
            // The separate fixed straight probe above remains a positive
            // control, and the real Run successor below has its own receipt.
            assert!(dive_corridor.iter().any(|&(i,static_clear,dynamic,vote)|
                i==phase && !static_clear && dynamic==[true,true] && !vote));
            eprintln!("UC1 opening directed corridor through source transition: {dive_corridor:?}; extrapolated samples are not original velocity");
        }
        let first=actual_steady_poses.first().with_context(||format!(
            "physical held W never published the original steady Run pose: {latest:?}"))?;
        let last=actual_steady_poses.last().unwrap();
        let (entity,plate,frame)=NaughtyDogVm::uc1_dive_owned_plate_mode5(&session.stage,&[])
            .context("actual mounted live plate weak generation, idle state and shape frame")?;
        assert_eq!(plate.packet_pat,0x17);
        assert_eq!((plate.min_q11.x,plate.max_q11.y,plate.min_q11.z),(-0.703125,0.03125,-0.7197265625));
        let origin=frame.w_axis.truncate();
        assert!((origin-glam::Vec3::new(3.8046999,0.64065565,9.1952)).abs().max_element()<0.00001);
        assert!(NaughtyDogVm::uc1_dive_owned_plate_mode5(&session.stage,
            &[json!({"op":"set_node_pose","id":entity})]).is_none());
        eprintln!("UC1 retained real idle mode-5 plate body {entity}, original shape origin {origin:?}; a pending pose invalidates it");
        assert_eq!((first.0,first.1),(next,1));
        assert!((0. ..1.).contains(&first.2));
        assert!(actual_steady_poses.len()>=12 && last.2==1.,
            "missing completed physical steady blend: {actual_steady_poses:?}");
        if steady_stop_probe {
            assert_eq!(last.0,release_frame-1);
            assert!((0.1 ..0.6).contains(&last.3),"unmirrored release witness requires actual source phase: {}",last.3);
            let first=actual_steady_stop.first().context("no actual *run-idle* brake after physical W released")?;
            assert_eq!((first.0,first.1,first.2,first.3),(release_frame,1,0.,0.));
            assert!(actual_steady_stop.len()>=8 && actual_steady_stop.windows(2).all(|w|
                w[1].0==w[0].0+1 && w[1].1==w[0].1+1 && w[1].2>w[0].2 && w[1].3>w[0].3));
            assert!(actual_steady_stop.windows(2).any(|w|w[0].4!=w[1].4));
            assert!(samples.iter().skip(release_frame+8).any(|f|
                f.layers.iter().any(|(clip,_,weight)|clip=="move^idle2" && *weight==1.)));
            let first_return=samples.iter().enumerate().skip(release_frame+8)
                .find(|(_,f)|f.folds.iter().any(|(clip,_)|clip=="idle-base-big2"))
                .with_context(||format!("no stock GoIdle after settled brake: {:?}; stage {:?}",
                    samples.iter().enumerate().skip(release_frame+8).step_by(10)
                        .take(9).map(|(i,f)|(i,f.uc1_entry_state,&f.layers)).collect::<Vec<_>>(),latest))?.0;
            let folds=samples[first_return..].iter().take_while(|f|!f.folds.is_empty()).collect::<Vec<_>>();
            assert!((79..=82).contains(&folds.len()),"stock 2s settled brake-to-idle, {} frames from {first_return}",folds.len());
            assert_eq!(folds[0].folds,[("idle-base-big2".into(),0.)]);
            assert!(folds.windows(2).all(|pair|pair[1].folds[0].1>pair[0].folds[0].1));
            let restored=samples.iter().enumerate().take(repeat_frame).skip(first_return+folds.len())
                .find(|(_,f)|f.uc1_entry_state.is_none() && f.layers.len()==2
                    && f.layers[0].0=="idle-base-big2" && f.layers[0].2==1.
                    && f.layers[1].0=="idle" && f.layers[1].2==1.)
                .with_context(||format!("no stock idle after {first_return}+{} frames: {:?}; stage {:?}",
                    folds.len(),samples.iter().enumerate().take(repeat_frame).skip(first_return+folds.len()).step_by(4)
                        .map(|(i,f)|(i,f.uc1_entry_state,&f.layers)).collect::<Vec<_>>(),latest))?.0;
            assert!(samples.iter().skip(repeat_frame).any(|f|
                f.uc1_entry_state.is_some() && f.layers.iter().any(|(clip,_,w)|clip=="idle^move-b" && *w>0.)),
                "new physical W did not reacquire original directional entry after native full stop");
            eprintln!("UC1 actual released settled Run phase {:.6}: {} real stock move^idle2 CPU fade poses, full takeover, native idle at sample {}, new physical W original entry",
                last.3,actual_steady_stop.len(),restored);
        }
        assert!(actual_steady_poses.windows(2).all(|w|w[1].0==w[0].0+1
            && w[1].1==w[0].1+1 && w[0].2<=w[1].2 && w[0].3!=w[1].3));
        assert!(actual_steady_poses.windows(2).any(|w|w[0].4!=w[1].4));
        assert_eq!(last.5,last.6,"supported native endpoint is the actual live root");
        eprintln!("UC1 actual held W Run drew {} consecutive original joint buffers, frames {}..{}, fade {:.5}→{:.5}, phase {:.5}→{:.5}; native root {:?}, live root {:?}",
            actual_steady_poses.len(),first.0,last.0,first.2,last.2,first.3,last.3,last.5,last.6);
        return Ok(());
    }
    let p=|a:usize|glam::Vec3::from(samples[a].root);
    let displacement=|a,b|p(a).distance(p(b));
    eprintln!("{title} neutral/use/release m: {:.5}/{:.5}/{:.5}; latest native errors: {:?}",
        displacement(0,23),displacement(23,47),displacement(47,72),native_errors);
    if short_release==Some(27) {
        let first=samples.iter().enumerate().skip(release_frame).find(|(_,s)|s.cpu_nodes>0)
            .context("real early released W did not compose all original old pose owners")?;
        let (i,first)=first;
        assert!(i<=release_frame+4 && first.cpu_nodes>=30 && first.layers.is_empty());
        assert!(first.uc1_entry_state.is_some_and(|(_,short,idle)|
            idle && short.is_some_and(|(s,_,phase)|s && phase>=0.3)));
        let poses:Vec<_>=samples[i..].iter().take_while(|s|s.cpu_nodes>0)
            .map(|s|s.cpu_pelvis.context("actual primary composed pelvis"))
            .collect::<Result<_>>()?;
        assert!(poses.len()>=2 && poses.windows(2).any(|window|window[0]!=window[1]),
            "retained clocks must move the original pose before retiring the oldest fade");
        let resumed=&samples[i+poses.len()];
        assert_eq!(resumed.cpu_nodes,0);
        assert_eq!(resumed.folds.len(),2,
            "baseline short+idle folds take over when only the oldest source expires");
        let finished=samples[i+poses.len()..].iter().position(|s|s.folds.is_empty()
            && s.layers.len()==2 && s.layers[0].0=="idle-base-big2")
            .map(|j|j+i+poses.len()).context("original early return did not reach clean neutral")?;
        assert!(finished>=i+78 && finished<=i+81);
        assert!(native_errors.is_empty(),"{native_errors:?}");
        eprintln!("UC1 actual three-sample W: first composed short return {i}, {} posed joints, {} CPU samples, normal transport resumed {}, neutral by {finished}",
            first.cpu_nodes,poses.len(),i+poses.len());
        return Ok(());
    }
    if short_release.is_some() {
        let first=&samples[release_frame];
        let mut nested = samples[release_frame..].iter().filter(|sample|sample.folds.len()==2);
        let first_fold=nested.next().with_context(||format!(
            "real short release never retained both fade owners: first={first:?}"))?;
        assert!(first.folds==first_fold.folds);
        assert!(first.raw_left==[0.;2] && first_fold.left==[0.;2]);
        assert_eq!(first_fold.layers.iter().map(|(name,_,_)|name.as_str()).collect::<Vec<_>>(),
            ["idle-base-big2","idle","idle^move-b","move^idle2"]);
        assert!((0. ..1.).contains(&first_fold.folds[0].1));
        assert_eq!(first_fold.folds[1],("move^idle2".into(),0.));
        assert!(first_fold.layers[3].1>0.4,"authored short seed .28 is not ordinary phase zero");
        assert!(nested.any(|sample|sample.folds[1].1>0.));
        let reads=samples[release_frame..].iter().filter_map(|sample|
            sample.folds.iter().find(|(name,_)|name=="move^idle2").map(|entry|entry.1)).collect::<Vec<_>>();
        assert!(reads.windows(2).all(|v|v[1]>v[0]),"short pose weights must advance without restart");
        assert!(reads.last().is_some_and(|w|*w>0.97));
        let returned=samples[release_frame..].iter().position(|s|s.folds.iter()
            .any(|(name,_)|name=="idle-base-big2")).context("live early short return")?+release_frame;
        let first_idle=&samples[returned];
        assert!(returned<release_frame+10,"new idle request must not wait out the .4s short blend");
        assert_eq!(first_idle.layers.iter().map(|(name,_,_)|name.as_str()).collect::<Vec<_>>(),
            ["idle^move-b","move^idle2","idle-base-big2","idle"]);
        assert!((0. ..1.).contains(&first_idle.folds[0].1));
        assert_eq!(first_idle.folds[1],("idle-base-big2".into(),0.));
        assert_eq!(first_idle.layers[2].1,0.);
        assert!((first_idle.layers[3].1-2./30.).abs()<1e-6);
        let outgoing=samples[returned..].iter().map_while(|s|s.folds.iter()
            .find(|(name,_)|name=="idle-base-big2").map(|x|x.1)).collect::<Vec<_>>();
        assert!((79..=82).contains(&outgoing.len()),"{outgoing:?}");
        assert!(outgoing.windows(2).all(|x|x[0]<x[1]));
        assert!(samples[returned+outgoing.len()..].iter().all(|sample|sample.folds.is_empty()));
        assert_eq!(native_errors,Vec::<String>::new());
        eprintln!("uc1: real short seed {:.5}s retains precise outgoing tree {:?}; at sample {returned} native early idle is the new parent for {} advancing samples, no source cut",
            first_fold.layers[3].1,first_fold.folds,outgoing.len());
    } else if title == "uc1" {
        assert!(samples[..24].iter().all(|frame|frame.uc1_entry.is_none()));
        let first=samples[24..48].iter().find_map(|frame|frame.uc1_entry)
            .context("stock ordinary initial run offer from actual Dive Boat input")?;
        let (script_incarnation,graph_epoch)=samples[24].uc1_graph_epoch.context("actual primary registry epoch")?;
        assert_eq!((script_incarnation,graph_epoch,first.0.generation),(0,1,1));
        assert_eq!((first.0.selector,first.1.direction,first.1.move_ctrl_2c),
            (sid("*idle*"),crate::uc1_player_graph::IdleRunDirection::FrontRight,0.));
        assert!(samples[48..repeat_frame].iter().all(|frame|frame.uc1_entry.is_none()));
        let actor_run=samples[47].uc1_desired.context("live held move-controller facing")?;
        let actor_release=samples[48].uc1_desired.context("same actor owns the neutral input frame")?;
        assert!(actor_run.average_power>0.99);
        assert_eq!(actor_release.average_power,actor_run.average_power*0.5);
        assert_eq!(actor_release.desired,actor_run.desired,
            "physical release decreases filter history, not the last accepted world heading");
        let direction=glam::Vec3::from(actor_run.desired);
        assert!((direction.length()-1.).abs()<1e-6 && direction.y.abs()<1e-6);
        assert!(direction.dot((p(47)-p(36)).with_y(0.).normalize())>0.999,
            "the held native desire follows actual case input rather than bind pose");
        eprintln!("uc1: held movement-frame desire {direction:?}, release retains it at power {:.5}",
            actor_release.average_power);
        let entry=samples[24..48].iter().filter_map(|frame|frame.layers.iter()
            .find(|(name,_,weight)|name=="idle^move-b" && *weight>0.))
            .collect::<Vec<_>>();
        assert!(entry.iter().any(|(_,time,weight)|*time>0. && *weight>0. && *weight<1.),
            "actual primary must show the stock FR entry during its native fade");
        assert!(entry.iter().any(|(_,time,weight)|*time>0.2 && *weight==1.),
            "actual host must show the fully activated original FR pose");
        assert!(entry.windows(2).all(|w|w[0].1<w[1].1),
            "the original entry phase must not reset each held input frame");
        assert!(samples[..24].iter().all(|frame|
            frame.layers.iter().all(|(name,_,_)|name!="idle^move-b" && name!="move^idle2")));
        assert!(samples[24..48].iter().all(|frame|
            frame.layers.iter().all(|(name,_,_)|name!="move^idle2")));
        let brake=samples[48..].iter().take_while(|sample|sample.folds.is_empty()).filter_map(|frame|frame.layers.iter()
            .find(|(name,_,weight)|name=="move^idle2" && *weight>0.)).collect::<Vec<_>>();
        assert!(brake.iter().any(|(_,time,weight)|*time>0. && *weight<1.),
            "real physical release must cross-fade into the native regular brake");
        assert!(brake.iter().any(|(_,time,weight)|*time>=0.2 && *weight==1.),
            "real regular brake must reach a fully active stock sample");
        assert!(brake.windows(2).all(|pair|pair[0].1<pair[1].1));
        assert!(samples[58..repeat_frame].iter().all(|sample|
            sample.layers.iter().all(|(name,_,_)|name!="idle^move-b")),
            "native brake blend must retire the outgoing FR sample");
        let first_return=samples[48..].iter().position(|sample|sample.folds.iter()
            .any(|(name,_)|name=="idle-base-big2")).with_context(||{
                let receipts=samples[58..76].iter().map(|x|x.uc1_entry_state).collect::<Vec<_>>();
                let errors=vm.state.as_ref().into_iter().flat_map(|s|&s.stage.log)
                    .filter(|line|line.starts_with("UC1 regular")).collect::<Vec<_>>();
                format!("live native brake-to-idle candidate; successive traces {receipts:?}, receiver errors {errors:?}")
            })?+48;
        let folds=samples[first_return..].iter().take_while(|sample|!sample.folds.is_empty()).collect::<Vec<_>>();
        assert!((79..=82).contains(&folds.len()), "2s original return, not wall-clock fallback: {}",folds.len());
        assert_eq!(folds[0].layers.iter().map(|(name,_,_)|name.as_str()).collect::<Vec<_>>(),
            ["move^idle2","idle-base-big2","idle"]);
        assert_eq!(folds[0].layers[1].1,0.);
        assert!((folds[0].layers[2].1-2./30.).abs()<1e-6,"native fresh idle stagger increments independently");
        assert_eq!(folds[0].folds,[("idle-base-big2".into(),0.)]);
        assert!(folds.windows(2).all(|pair|pair[1].folds[0].1>pair[0].folds[0].1));
        assert!(folds.last().unwrap().folds[0].1>0.99);
        assert!(samples[first_return+folds.len()..repeat_frame].iter().all(|x|x.folds.is_empty() &&
            x.layers.iter().all(|(n,_,_)|n!="move^idle2")),
            "one completed brake admission must not endlessly restart from held neutral");
        let regained=samples[repeat_frame].uc1_entry.context("second fresh physical W after idle acquired")?;
        assert_eq!(regained.0,first.0,"use the existing live body/idle, not a new spawned actor");
        let resumed=samples[repeat_frame..].iter().filter_map(|x|x.layers.iter()
            .find(|(n,_,_)|n=="idle^move-a" || n=="idle^move-b")).collect::<Vec<_>>();
        assert_eq!(resumed.len(),samples.len()-repeat_frame-1,"second W must publish actual run pose after its zero-weight seed");
        assert!(resumed.windows(2).all(|v|v[0].1<v[1].1),"fresh native entry starts once");
        assert!(regained.1.move_ctrl_2c==0. && (resumed[0].1-0.025).abs()<1e-6);
        eprintln!("uc1: {} FR live samples, {} regular brake samples; original idle owns after a two-second fade ({} samples) and admits {} advancing samples on real second W; first-drive displacement covered separately",
            entry.len(),brake.len(),folds.len(),resumed.len());
    }
    if title == "uc3" {
        let paired = "pub-upstairs-tutorial-cutter-hits-drake-hero";
        let buffered = samples[24..48].iter().filter(|s|
            s.raw_left == [0.,1.] && s.move_blocked
            && s.layers.iter().any(|(name,_,weight)|name == paired && *weight == 1.)).collect::<Vec<_>>();
        assert!(!buffered.is_empty(),"the real London command owner must block while Cutter's paired pose is live");
        for s in &buffered {
            assert_eq!(s.left,[0.;2],"native London MOVE block must mask only gameplay ingress");
            assert!(s.graph.as_ref().is_some_and(|g| !g.0.starts_with("idle-run")),
                "physical W advanced the ordinary graph despite the native MOVE block: {s:?}");
            assert_eq!(s.script,Some(sid(paired)));
        }
        eprintln!("uc3: {} physical-W frames retained stock Cutter pose and suppressed MOVE",buffered.len());
        // The first sampled paired cue does not naturally traverse every
        // later tutorial prompt. Exercise the actual authored controller's
        // four mounted actions against the still-live input consumer, not
        // hand-written masks or directly edited filter state.
        let s=vm.state.as_mut().context("live London session")?;
        s.stage.read_pad(&InputFrame{buttons_down:b::KEY_W | b::PAGE_DOWN,..Default::default()},None);
        let player=s.player.as_ref().context("live London input receiver")?;
        let game=s.game.as_mut().context("live London director")?;
        let base=game.rt.dc.module(sid("ss-london")).context("original mounted London scripts")?.base;
        let native_errors=game.rt.inner.errors.len();
        let camera_blocked=game.rt.uc3_joypad_command_blocked(sid("camera"));
        for (lambda,blocked) in [(0xb28,true),(0xb40,false),(0xb58,true),(0xb70,false)] {
            let _=game.rt.run_lambda(&mut s.stage,base+lambda,&[])?;
            assert_eq!(game.rt.uc3_joypad_command_blocked(sid("move")),blocked,"native London callback {lambda:#x}");
            assert_eq!(game.rt.uc3_joypad_command_blocked(sid("camera")),camera_blocked,
                "a stock MOVE-only lambda must not alter the independent CAMERA command");
            let shown=s.stage.gameplay_player_pad(player,Some(game));
            assert_eq!(shown.left,if blocked{[0.;2]}else{[0.,1.]});
            assert_eq!(shown.right,if camera_blocked{[0.;2]}else{[1.,0.]});
            assert_eq!(s.stage.pad.left,[0.,1.],"raw script left must not be modified");
            assert_eq!(s.stage.pad.right,[1.,0.],"raw script right must not be modified");
        }
        assert_eq!(game.rt.inner.errors.len(),native_errors);
        eprintln!("uc3: stock London lambda receipts block → allow MOVE → block → allow MOVE; CAMERA remains independently blocked={camera_blocked}; both raw sticks retained");
    }
    Ok(())
}
fn disc(var:&str)->Result<std::path::PathBuf>{
    let main=std::path::PathBuf::from(std::env::var_os(var).with_context(||format!("set {var}"))?);
    Ok(main.ancestors().nth(4).context("installed retail PS3 root")?.to_owned())
}
fn directed_case(title:&'static str,root:std::path::PathBuf,task:&'static str,short_release:Option<usize>)->Result<()>{
    std::thread::Builder::new().stack_size(16<<20).spawn(move||opening(title,&root,task,short_release,false))?
        .join().map_err(|_|anyhow::anyhow!("{title} original checkpoint probe panicked"))?
}
fn directed(title:&'static str,root:std::path::PathBuf,task:&'static str)->Result<()>{
    directed_case(title,root,task,None)
}
#[test]
#[ignore = "requires the original UC1 player art on the mounted disc"]
fn uc1_mounted_hero_flip_source_owns_only_authored_body_joints() -> Result<()> {
    let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let actors=super::tests::installed_archive_at(&main,"uc1-hero-original-flip","actor20.psarc")?;
    let bank=crate::mesh::Loaded::read(actors.open("hero-default.pak")?.as_ref(),PACKAGE_LIMIT)?;
    let source=crate::skeleton::uc1_hero_flip_source(&bank)?;
    let rig=crate::skeleton::of_package(&bank)?.context("mounted hero rig")?;
    assert_eq!(rig.hash,source.hierarchy);
    assert_eq!((rig.names.len(),rig.animated,source.pairs.len(),source.centered.len()),(142,116,36,12));
    assert_eq!(source.pairs[0],([3,8],0x0a98_89ef,0x8029_128b));
    assert_eq!((rig.names[3].as_str(),rig.names[8].as_str()),("l_upper_leg","r_upper_leg"));
    assert!(source.centered.contains(&(2,0x032a_1980)));
    assert_eq!(rig.names[2],"pelvis");
    let covered=source.pairs.iter().flat_map(|(j,_,_)|*j)
        .chain(source.centered.iter().map(|(j,_)|*j)).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(covered,(0u16..84).collect());
    assert_eq!(rig.names[84],"jaw");
    assert_eq!(rig.names[115],"l_gun_holster_a");
    Ok(())
}

#[test]
#[ignore = "requires the original UC1 disc build/main mount"]
fn uc1_mounted_groundplate_mode5_keeps_quantized_corner_and_native_face_words() -> Result<()> {
    let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let actors=super::tests::installed_archive_at(&main,"uc1-dive-mode5-groundplate","actor20.psarc")?;
    let bank=crate::mesh::Loaded::read(actors.open("groundplate.pak")?.as_ref(),PACKAGE_LIMIT)?;
    let plate=crate::collision::uc1_dive_plate_mode5(&bank)?;
    assert_eq!(plate.min_q11,glam::Vec3::new(-1440.,-65.,-1474.)/2048.);
    assert_eq!(plate.max_q11,glam::Vec3::new(1439.,64.,1473.)/2048.);
    assert_eq!(plate.packet_pat,0x17);
    assert_eq!(plate.placement,glam::Mat4::IDENTITY);
    assert_eq!(plate.shape_offset.row(3),glam::Vec4::W);
    let raw=crate::collision::uc1_foreground_pieces(&bank)?;
    assert_eq!(raw.len(),1);
    let float_corner=raw[0].triangles.iter().flat_map(|face|face.vertices).fold(
        glam::Vec3::splat(f32::INFINITY),glam::Vec3::min);
    assert_ne!(float_corner,plate.min_q11);
    let vec=|bits:[u32;3]|glam::Vec3::from_array(bits.map(f32::from_bits));
    let axis=vec([0x3f5bae61,0,0xbf03705c]);
    let length=f32::from_bits(0x3e0bd099);
    let first_center=vec([0xbf601bd0,0x3f02db73,0xbf377143]);
    let hit=plate.near_upper_corner(first_center,axis,length).context("stock positive corner receipt")?;
    assert_eq!(hit.clip_distance.to_bits(),0x3d1d680e);
    assert_eq!(hit.normal_q15,[-9130,31451,-1086]);
    assert_eq!(hit.local_point_offset.to_array().map(f32::to_bits),[0x3e0eaa70,0xbef5b6e6,0x3c87cb00]);
    let f32_center=vec([0xbf601bd0,0x3f02db74,0xbf377140]);
    let two=plate.near_upper_corner(f32_center,axis,length).context("native rounded local frame receipt")?;
    assert_eq!(two.clip_distance.to_bits(),0x3d1d6848);
    assert_eq!(two.normal_q15,hit.normal_q15);
    let world_prepared=vec([0x3f5bae78,0,0xbf037036]);
    let three=plate.near_upper_corner(f32_center,world_prepared,f32::from_bits(0x3e0bd08b))
        .context("original world endpoints and local translation")?;
    assert_eq!(three.clip_distance.to_bits(),0x3d1d6842);
    assert_eq!(three.normal_q15,hit.normal_q15);
    assert!(plate.near_upper_corner(first_center,-axis,length).is_none());
    assert!(plate.near_upper_corner(first_center+glam::Vec3::Y*0.75,axis,length).is_none());
    assert!(plate.near_upper_corner(first_center,axis,length*0.1).is_none());
    // Original PPC 5F6618 eighth lower query emitted zero mode-5
    // rows even though the bound to separate float triangles did not
    // certify it. X overlaps; combined Y/Z against the Q11 box clear.
    let eighth=glam::Vec3::new(-0.64667654,0.532609,-0.8579006);
    assert!(plate.outside_world_staging(eighth,glam::Vec3::new(0.11307645,0.,-0.06765556),0.5));
    assert!(!plate.outside_world_staging(first_center,axis*length,0.5));
    assert!(!plate.outside_world_staging(eighth,glam::Vec3::new(0.11307645,0.,0.2),0.5));
    eprintln!("UC1 registered groundplate uses original mode5 Q11 {:?}..{:?}; float-source corner {:?}",
        plate.min_q11,plate.max_q11,float_corner);
    Ok(())
}

#[test]
#[ignore="uses mounted original Dive Boat and physical lateral input across the entry boundary"]
fn uc1_mounted_opening_lateral_steering_evidence()->Result<()>{
    let root=disc("ND_UC1_MAIN")?;
    std::thread::Builder::new().stack_size(16<<20)
        .spawn(move||opening("uc1",&root,"dive-boat/encounter-first-wave",Some(27),true))?
        .join().map_err(|_|anyhow::anyhow!("stock lateral steer witness panicked"))?
}
#[test]
#[ignore="uses the actual mounted UC1 opening and physical short W release"]
fn uc1_mounted_opening_short_release_retains_outgoing_fade()->Result<()>{
    directed_case("uc1",disc("ND_UC1_MAIN")?,"dive-boat/encounter-first-wave",Some(30))
}
#[test]
#[ignore="uses the actual mounted UC1 opening and three real W samples"]
fn uc1_mounted_opening_very_early_short_release_keeps_all_three_pose_owners()->Result<()>{
    directed_case("uc1",disc("ND_UC1_MAIN")?,"dive-boat/encounter-first-wave",Some(27))
}
#[test]
#[ignore="boots actual mounted UC1 opening Dive Boat encounter"]
fn uc1_mounted_opening_input_and_pose()->Result<()>{
    directed("uc1",disc("ND_UC1_MAIN")?,"dive-boat/encounter-first-wave")
}
#[test]
#[ignore="mounted UC1 sustained physical W reaches its stock directional source's steady candidate"]
fn uc1_mounted_opening_sustained_w_observes_real_steady_departure()->Result<()>{
    directed_case("uc1",disc("ND_UC1_MAIN")?,"dive-boat/encounter-first-wave",Some(60))
}
#[test]
#[ignore="mounted UC1 full original Run then physical W release at unmirrored authored phase"]
fn uc1_mounted_opening_settled_run_releases_to_native_brake()->Result<()>{
    directed_case("uc1",disc("ND_UC1_MAIN")?,"dive-boat/encounter-first-wave",Some(62))
}
#[test]
#[ignore="boots actual mounted UC2 first (not revisited) cliff climb"]
fn uc2_mounted_opening_input_and_pose()->Result<()>{
    directed("uc2",std::path::PathBuf::from(std::env::var_os("UNCHARTED2_ROOT").context("set UNCHARTED2_ROOT")?),
        "train-wreck-first/train-wreck-climb")
}
#[test]
#[ignore="boots original mounted UC2 first rail and feeds ordinary physical A"]
fn uc2_mounted_first_rail_physical_a_follows_original_adjacent_hold()->Result<()>{
    let root=std::path::PathBuf::from(std::env::var_os("UNCHARTED2_ROOT").context("set UNCHARTED2_ROOT")?);
    std::thread::Builder::new().stack_size(16<<20).spawn(move||
        opening("uc2",&root,"train-wreck-first/train-wreck-climb",Some(118),true))?
        .join().map_err(|_|anyhow::anyhow!("original UC2 first rail side probe panicked"))?
}

#[test]
#[ignore = "needs installed original BCAS25009 Chateau task and level data"]
fn uc3_chateau_north_fork_starts_and_owns_the_original_ai_scripts() -> Result<()> {
    chateau_north_ai_task("cha-manor-north-grounds-mid-combat", false)?;
    chateau_north_ai_task("cha-manor-north-grounds", true)
}

fn chateau_north_ai_task(task_name: &'static str, expect_guard: bool) -> Result<()> {
    std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
        const OWNER: u32 = sid("ss-manor-north-ai");
        const STEALTH: u32 = sid("ss-manor-north-stealth");
        const GUARD: u32 = sid("npc-cha-grounds-north-4");
        const GUARD_RESTORE: u32 = sid("npc-cha-grounds-north-4-spawn-1");
        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!(
            "crysirror-uc3-chateau-ai-owner-{}-{task_name}", std::process::id()
        )));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 Chateau AI task owner",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default())?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some(task_name.into()), ..Default::default()
        })?;
        let input = InputFrame::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(90);
        let mut started = None;
        let mut owner_process = None;
        let mut first_guard_root = None;
        while std::time::Instant::now() < deadline {
            runtime.tick(33, input)?;
            vm.step(&mut runtime.host, input, 1_000_000)?;
            let Some(s) = vm.state.as_mut().filter(|s| s.started && s.pending.is_empty()) else { continue };
            let rt = &mut s.game.as_mut().context("mounted Chateau task graph")?.rt;
            let graph = &rt.inner.tasks;
            let fore = rt.inner.task.context("current authored checkpoint")?;
            let here = &graph.nodes[fore.0];
            assert_eq!(here.name, "chateau");
            assert_eq!(here.subnodes[fore.1].name, task_name);
            let index = |name: &str| -> Result<(usize,usize)> {
                graph.find_in_node(sid("chateau"),sid(name))
                    .with_context(|| format!("mounted stock task {name}"))
            };
            let side = index("cha-manor-north-ai")?;
            let task = &here.subnodes[side.1];
            let water = index("cha-cave-water")?;
            let well = index("cha-cave-well")?;
            let last = index("cha-manor-north-keep")?;
            let exact = |f:(usize,usize),t:(usize,usize)| here.edges.iter().any(|&(a,b)|
                here.subnodes[f.1].id==a && here.subnodes[t.1].id==b);
            assert!(exact(water, well) && exact(water, side) && exact(side, last));
            assert!(!graph.parallel_scripts(water).contains(&side)
                && graph.parallel_scripts(well).contains(&side)
                && graph.parallel_scripts(fore).contains(&side)
                && !graph.parallel_scripts(last).contains(&side));
            assert_eq!(task.state_script, Some(OWNER));
            assert_eq!(rt.dc.mem.u32(task.native + 0x5c)?, OWNER);
            assert!(task.continue_player.is_none() && task.manager == Manager::None);
            assert!(task.on_start.is_none() && task.on_end.is_none());
            let north = index("cha-manor-north-grounds")?;
            assert_eq!(rt.dc.mem.u32(here.subnodes[well.1].native + 0x30)?, 4);
            assert_eq!(rt.dc.mem.u32(here.subnodes[north.1].native + 0x30)?,
                if expect_guard {3} else {4});
            let since = *started.get_or_insert(s.stage.now);
            if let Some(current) = rt.process_by_name(OWNER) {
                assert_eq!(*owner_process.get_or_insert(current), current,
                    "the same native task process must survive each frame");
                if let Some(child) = rt.process_by_name(STEALTH) {
                    assert_ne!(child, current);
                    let child_state = rt.state_name(child);
                    let live = s.stage.agents.agents.get(&GUARD);
                    if let Some(guard)=live
                        && first_guard_root.is_none() {
                        // +D00 asks for the stock restore placement, not
                        // the different original DriveUp cinematic birth.
                        let locator = s.stage.spawners.get(&GUARD_RESTORE)
                            .context("mounted #4 stock post-IGC spawn-1 locator")?;
                        assert_eq!(guard.position, locator.position);
                        first_guard_root=Some(guard.position);
                    }
                    let ready = if expect_guard {
                        child_state == Some(sid("stealth")) && live.is_some()
                    } else {
                        child_state == Some(sid("done")) && live.is_none()
                    };
                    if ready && s.stage.now-since >= 0.75 {
                        eprintln!("Chateau {task_name}: native owner {current} child {child}, state {child_state:08x?}, original #4 birth {:?} at {:.3}s",
                            live.map(|a|a.position),s.stage.now);
                        return Ok(());
                    }
                }
            }
            ensure!(s.stage.now-since<9.0, "Chateau {task_name} owner {owner_process:?} did not reach exact gate; child={:?}, central={}, north={}, errors: {}",
                rt.process_by_name(STEALTH).and_then(|child|rt.state_name(child)),
                World::level_spawned(&s.stage,sid("cha-grounds-central")),
                World::level_spawned(&s.stage,sid("cha-grounds-north")),
                rt.inner.errors.iter().rev().take(8).cloned().collect::<Vec<_>>().join(" | "));
        }
        anyhow::bail!("original Chateau AI task startup was not mounted")
    })?.join().map_err(|_| anyhow::anyhow!("Chateau task script probe panicked"))?
}

#[test]
#[ignore="boots actual mounted UC3 London opening upstairs checkpoint"]
fn uc3_mounted_opening_input_and_pose()->Result<()>{
    directed("uc3",disc("ND_UC3_MAIN")?,"pub-upstairs")
}

#[test]
#[ignore = "mounts the actual BCAS25009 room-reveal predecessor and drives one retail region lambda"]
fn uc3_original_room_reveal_region_allows_stock_stealth_training_start() -> Result<()> {
    std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!(
            "crysirror-uc3-station-room-reveal-{}", std::process::id()
        )));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 station launch guard",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default(),
        )?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some("victorian-station-room-reveal-shimmy".into()),
            ..Default::default()
        })?;
        let input = InputFrame::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(45);
        let mut launched = None;
        while std::time::Instant::now() < deadline {
            runtime.tick(16, input)?;
            vm.step(&mut runtime.host, input, 1_000_000)?;
            let Some(s) = vm.state.as_mut().filter(|s| s.started && s.pending.is_empty()) else { continue };
            let game = s.game.as_mut().context("mounted station script runtime")?;
            let training = sid("ss-victorian-station-stealth-training-1");
            let pid = game.rt.process_by_name(training).context("retail training controller")?;
            if let Some(when) = launched {
                if game.rt.state_name(pid) == Some(0xb5ef_bdc1) {
                    assert!(!game.rt.inner.errors.iter().any(|e| e.contains("0xbdb00965")));
                    eprintln!("BCAS25009: original close-task-13 inside lambda reaches real training state b5efbdc1");
                    return Ok(());
                }
                ensure!(s.stage.now - when < 1.0, "retail training process did not leave initial state: {:?}",
                    game.rt.state_name(pid));
                continue;
            }
            let (n, r) = game.rt.inner.task.context("retail room-reveal task")?;
            assert_eq!(game.rt.inner.tasks.nodes[n].subnodes[r].name, "victorian-station-room-reveal-shimmy");
            assert_eq!(game.rt.state_name(pid), Some(sid("initial")));
            assert!(s.stage.current_player_component().is_some());
            assert!(!s.stage.object_spawned(sid("npc-first-pass-stealth-4")));
            let (i, (_, callbacks)) = s.stage.regions.iter().enumerate()
                .find(|(_, (region, _))|region.id == 0xc994_8ee7).context("stock close-task-13 region")?;
            assert!(!s.stage.player_regions.contains(&i), "directed fixture must not claim spatial traversal");
            let inside = callbacks[1].context("stock retained-inside lambda")?;
            let (statics, code) = crate::script::lambda_code(&game.rt.dc, inside)?;
            assert_eq!(code[15..18], [0x15000600, 0x1c000000, 0x30000000]);
            assert_eq!(game.rt.dc.mem.u32(statics + 24)?, sid("player-fell-to-death?"));
            let before = s.player.as_ref().context("mounted player")?.position;
            game.rt.run_lambda(&mut s.stage, inside, &[])?;
            assert_eq!(s.player.as_ref().context("unchanged player")?.position, before);
            launched = Some(s.stage.now);
        }
        anyhow::bail!("original room-reveal region fixture did not finish loading")
    })?.join().map_err(|_| anyhow::anyhow!("UC3 stock room-reveal region fixture panicked"))?
}


#[test]
#[ignore = "requires the original mounted UC1 disc"]
fn uc1_dive_registered_same_body_root_releases_through_zero() -> Result<()> {
    let main=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let root=main.ancestors().nth(4).context("PS3 mounted root")?.to_owned();
    std::thread::Builder::new().stack_size(16<<20)
        .spawn(move||preview_opening("uc1",&root,"dive-boat/encounter-first-wave",Some(62),false,true))?
        .join().expect("native UC1 root test worker")
}

#[test]
#[ignore = "actual BCAS25009 forest-crawl checkpoint physical approach"]
fn uc3_original_forest_ordinary_wall_shimmy_from_controller() -> Result<()> {
    std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        use crysirror_core::service::{ControllerAxis, ControllerInputSample, InputSourcesFrame};
        use glam::Vec3;

        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!(
            "crysirror-uc3-forest-wall-{}", std::process::id()
        )));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 forest crawl",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default(),
        )?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some("cha-forest-crawl".into()),
            ..Default::default()
        })?;
        let path_id = 0x7ac4_93f6;
        let input = InputFrame::default();
        let request_outbound = std::env::var_os("ND_FOREST_WALL_OUTBOUND").is_some();
        let mut born = None;
        let mut entry = None;
        let mut attached = None;
        let mut neutral_tail = None;
        let mut outward = false;
        let mut saw_exit_run = false;
        let mut seen = Vec::<String>::new();
        let mut next_report = 0.0;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(65);
        while std::time::Instant::now() < deadline {
            let mut pad = ControllerInputSample { id: 1, ..Default::default() };
            if let Some((start, _)) = born
                && let Some(s) = vm.state.as_ref().filter(|s| s.started && s.pending.is_empty())
                && let Some(p) = s.player.as_ref()
                && let Some(path) = s.stage.splines.get(&path_id) {
                let at = Vec3::from_array(p.position);
                let mut heading = Vec3::ZERO;
                if s.stage.now >= start + 0.5 {
                    if entry.is_none() {
                        // Approach the nearer authored end with physical ground input.
                        heading = (*path.points.last().unwrap() - at).with_y(0.).normalize_or_zero();
                    } else if outward {
                        heading = (*path.points.last().unwrap() - *path.points.first().unwrap()).with_y(0.).normalize();
                    } else if s.stage.now >= entry.unwrap() + 0.8 && neutral_tail.is_none() {
                        // Traverse toward the far end only after attachment. No pose or actor writes.
                        heading = (*path.points.first().unwrap() - *path.points.last().unwrap()).with_y(0.).normalize_or_zero();
                    }
                }
                let orbit = (p.view_yaw.sin(), -p.view_yaw.cos());
                let grounded_lens = s.stage.named_follow.is_none() && s.stage.camera_semi.is_none()
                    && s.stage.directed_camera.is_none() && (s.stage.camera_rail.as_ref().is_some_and(|r|
                        matches!(r.mode, crate::camera_rail::DAMPED | crate::camera_rail::FOLLOW))
                        || s.stage.camera_rail.is_none()
                            && s.stage.camera.is_some_and(|id| s.stage.spawners.contains_key(&id)));
                let lens = if grounded_lens { s.stage.camera_view.map(|(_, f, u, _)| (f, u)) } else { None };
                let forward = ground_stick_heading([0., 1.], orbit, lens);
                let right = ground_stick_heading([1., 0.], orbit, lens);
                pad.axes[ControllerAxis::LeftX as usize] = 0.60 * (right[0] * heading.x + right[1] * heading.z);
                pad.axes[ControllerAxis::LeftY as usize] = 0.60 * (forward[0] * heading.x + forward[1] * heading.z);
            }
            runtime.host.publish_input_sources(InputSourcesFrame {
                controller_backend: true, controllers: vec![pad], ..Default::default()
            })?;
            runtime.tick(16, input)?;
            vm.step(&mut runtime.host, input, 1_000_000)?;
            let Some(s) = vm.state.as_ref().filter(|s| s.started && s.pending.is_empty()) else { continue };
            let g = s.game.as_ref().context("mounted original game")?;
            let (n, r) = g.rt.inner.task.context("mounted original forest task")?;
            assert_eq!(g.rt.inner.tasks.nodes[n].subnodes[r].name, "cha-forest-crawl");
            let path = s.stage.splines.get(&path_id).context("mounted authored forest spline")?;
            assert!(path.ordinary_wall_point_profile && path.parent.is_none() && path.flags == 0);
            let p = s.player.as_ref().context("mounted player")?;
            let at = Vec3::from_array(p.position);
            let name = p.anim.as_ref().zip(s.anim_table.as_ref()).map(|(a,t)| a.name(t)).unwrap_or_default();
            let (start, origin) = *born.get_or_insert((s.stage.now, at));
            let elapsed = s.stage.now - start;
            if name.starts_with("wall-shimmy-") {
                entry.get_or_insert(s.stage.now);
                if seen.last() != Some(&name) {
                    if name.starts_with("wall-shimmy-exit-") {
                        ensure!(outward && name.ends_with("-run"), "wrong original physical exit: {name}, {at:?} {seen:?}");
                        saw_exit_run = true;
                    }
                    seen.push(name.clone());
                }
                if name.starts_with("wall-shimmy-idle-") {
                    attached.get_or_insert(at);
                }
                if name.starts_with("wall-shimmy-move-") {
                    let motion = at - attached.context("real idle ownership before move")?;
                    let inward = (*path.points.first().unwrap() - *path.points.last().unwrap()).normalize();
                    if motion.dot(inward) > 0.32 { neutral_tail.get_or_insert(s.stage.now); }
                }
                if !outward && neutral_tail.is_some() && name.starts_with("wall-shimmy-idle-") {
                    ensure!(at.distance(origin) > 6., "fixture did not travel from the real checkpoint");
                    eprintln!("BCAS25009 stock forest physical shimmy: {seen:?}; actual start {origin:?}, retained pose {at:?}");
                    if !request_outbound { return Ok(()); }
                    outward = true;
                }
            } else if saw_exit_run {
                ensure!(name == "run" || name == "idle" || name.starts_with("idle-run"), "wrong regular mode after original exit: {name}");
                eprintln!("BCAS25009 stock forest physical outbound: {seen:?} -> {name}, final root {at:?}");
                return Ok(());
            }
            if elapsed >= next_report {
                next_report = elapsed + 0.5;
                let own = s.stage.current_player_component().map(|x| x.entity);
                eprintln!("stock forest t={elapsed:.3}, state {name}, root {at:?}, owner {own:?}, closest endpoint {:?}, pad {:?}, controls {}, fall {}",
                    path.points.last(), s.stage.pad.left, p.controls, p.fall);
            }
            ensure!(elapsed < 12., "stock forest bounded physical approach ended at {at:?} from {origin:?}; visited modes {seen:?}; errors {:?}",
                g.rt.inner.errors.iter().rev().take(8).collect::<Vec<_>>());
        }
        anyhow::bail!("forest original task never completed mounting")
    })?.join().map_err(|_| anyhow::anyhow!("UC3 natural forest wall probe panicked"))?
}

#[test]
#[ignore = "needs installed original BCAS25009 Chateau assets"]
fn uc3_chateau_original_north_checkpoint_owns_armed_guard_pose_and_route_field() -> Result<()> {
    std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        const TASK: &str = "cha-manor-north-grounds";
        const GUARD: u32 = 0x93f6_b49e;
        const ROUTE: u32 = 0xbff1_6cc6;
        const STEALTH: u32 = 0x03ce_2ccd;
        const RESTORE_LOCATOR: u32 = 0x8b56_75f9;
        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!(
            "crysirror-uc3-chateau-guard-{}", std::process::id()
        )));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 Chateau guard",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default(),
        )?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some(TASK.into()), ..Default::default()
        })?;
        let input = InputFrame::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        let mut activated = None;
        let mut born = None;
        while std::time::Instant::now() < deadline {
            runtime.tick(33, input)?;
            vm.step(&mut runtime.host, input, 1_000_000)?;
            let Some(s) = vm.state.as_ref().filter(|s| s.started && s.pending.is_empty()) else { continue };
            let game = s.game.as_ref().context("mounted Chateau process")?;
            let entered = game.rt.process_by_name(STEALTH)
                .and_then(|pid| game.rt.state_name(pid)) == Some(sid("stealth"));
            if activated.is_none() && !entered {
                // The original script may issue the restored birth on
                // the way into stealth. Do not require the child to have
                // switched state on the same frame as that callback.
                if s.stage.agents.get(GUARD).is_some() {
                    assert!(game.rt.process_by_name(sid("ss-manor-north-ai")).is_some(),
                        "guard born without the original north AI task owner");
                }
                continue;
            }
            let activated = *activated.get_or_insert(s.stage.now);
            ensure!(s.stage.now - activated < 5., "mounted guard failed to publish actual armed pose");
            let Some(guard) = s.stage.agents.get(GUARD) else { continue };
            let source = s.stage.spawners.get(&RESTORE_LOCATOR).context("original guard restore locator")?;
            assert_eq!(guard.position, source.position, "source route field moved the actor without a skill");
            assert_eq!(guard.max_hit_points, 100.);
            assert_eq!(guard.config.skills, 0x0f0f_0d84);
            assert_eq!(guard.anim_gunout, Some(true));
            assert_eq!(guard.uc3_retained_patrol_route, Some(ROUTE));
            assert!(guard.autonomous_ai_enabled() && guard.knowledge == 0);
            assert!(guard.order.is_none() && guard.patrol.is_none() && !s.stage.animations.contains_key(&GUARD),
                "original route field must not start the absent route enrollment");
            let slots = guard.uc3_demeanor.as_ref().context("original armed light pose profile")?;
            assert_eq!(slots.current(), 0x74b4_8205);
            let ids = s.stage.entities.get(&GUARD).context("original selected armed guard sections")?;
            assert_eq!(ids.len(), 2);
            let (graph, table) = s.npc_anim.as_ref().context("mounted native NPC graph")?;
            let idle = table.get(sid("s_ambient-gunout-idle")).context("native armed idle")?;
            let levels = s.stage.uc3_npc_demeanors.as_ref().unwrap().of(slots.current()).unwrap();
            let originals: HashSet<_> = graph.clips(idle.tree).into_iter().map(|id|s.anim_sets.resolve(levels,id)).collect();
            let visible = runtime.host.engine.world.entities(ClientId(1));
            if ids.iter().all(|id| visible.iter().any(|(actual, _, body)| *actual==*id
                && body.visible && body.animation.as_ref().is_some_and(|a| a.layers.iter().any(|leaf|
                    leaf.weight > 0. && leaf.time > 0. && originals.contains(&sid(&leaf.clip)))))) {
                let since = *born.get_or_insert(s.stage.now);
                if s.stage.now - since >= 0.75 {
                    eprintln!("Chateau natural restored #4 armed birth {:?}, state {:08x} active on both sections, route field {ROUTE:08x} without movement", source.position,idle.id);
                    return Ok(());
                }
            }
        }
        anyhow::bail!("Chateau original north-checkpoint guard failed bounded observation")
    })?.join().map_err(|_| anyhow::anyhow!("Chateau original guard worker panicked"))?
}

#[test]
#[ignore = "mounted BCAS25009 well continuation and physical controller"]
fn uc3_chateau_well_checkpoint_attaches_the_original_rim_before_physical_climb() -> Result<()> {
    use crysirror_core::service::{ControllerAxis, ControllerInputSample, InputSourcesFrame};
    std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!("crysirror-uc3-chateau-continue-grip-{}", std::process::id())));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 Chateau rim",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default(),
        )?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some("cha-manor-north-grounds".into()), ..Default::default()
        })?;
        let input = InputFrame::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut born = None;
        let mut climbed = false;
        while std::time::Instant::now() < deadline {
            let mut pad = ControllerInputSample {id: 1, ..Default::default()};
            if let Some(s) = vm.state.as_ref().filter(|s| s.started && s.pending.is_empty())
                && let Some(p) = s.player.as_ref()
                && p.grip.is_some() {
                let orbit = (p.view_yaw.sin(), -p.view_yaw.cos());
                let f = ground_stick_heading([0.,1.], orbit, None);
                let r = ground_stick_heading([1.,0.], orbit, None);
                let (x,z) = (p.yaw.sin(),p.yaw.cos());
                pad.axes[ControllerAxis::LeftX as usize]=0.7*(r[0]*x+r[1]*z);
                pad.axes[ControllerAxis::LeftY as usize]=0.7*(f[0]*x+f[1]*z);
            }
            runtime.host.publish_input_sources(InputSourcesFrame{
                controller_backend:true,controllers:vec![pad],..Default::default()
            })?;
            runtime.tick(33, input)?;
            vm.step(&mut runtime.host, input, 1_000_000)?;
            let Some(s) = vm.state.as_ref().filter(|s|s.started && s.pending.is_empty()) else { continue };
            let p = s.player.as_ref().context("mounted original Player")?;
            let plan = s.plan.as_ref().context("mounted original checkpoint plan")?;
            let table = s.anim_table.as_ref().context("mounted authored Player modes")?;
            let ctrl = p.anim.as_ref().context("live Player animation controller")?;
            if born.is_none() {
                assert_eq!(plan.continue_grip, Some(sid("continue-cha-player-8")));
                let source = s.stage.spawners.get(&sid("continue-cha-player-8")).context("original Continue marker")?;
                assert!((source.position[1] - -0.9988652).abs() < 0.0001);
                let grip = p.grip.context("original resume must hang at rim, not spawn on the floor")?;
                let edge = s.stage.ground.edge(grip.body, grip.edge).context("authored static rim edge")?;
                assert!(grip.body.is_none() && edge.flags & crate::collision::EDGE_CAN_HANG != 0);
                assert!((edge.p0.y - -0.876).abs() < 0.01 && (edge.p1.y - -0.876).abs() < 0.01);
                assert_eq!(ctrl.mode(table), crate::player::Mode::Hang);
                born = Some(s.stage.now);
                eprintln!("Chateau stock marker {:?}: authored rim edge {} native Hang", source.position, grip.edge);
                continue;
            }
            climbed |= ctrl.mode(table)==crate::player::Mode::Climb;
            if climbed && ctrl.mode(table)==crate::player::Mode::Ground && p.grip.is_none() {
                ensure!(p.position[1] > -2.5, "physical climb returned to the well floor: {:?}", p.position);
                eprintln!("Chateau stock rim: physical climb reached Ground {:?} at {:.3}s", p.position, s.stage.now);
                return Ok(());
            }
            ensure!(s.stage.now - born.unwrap() < 6., "original rim did not retire under physical left stick: {:?} {}", p.position, ctrl.name(table));
        }
        anyhow::bail!("authored Chateau checkpoint was never mounted")
    })?.join().map_err(|_| anyhow::anyhow!("UC3 physical well continuation probe panicked"))?
}

#[test]
#[ignore = "mounted BCAS25009 ordinary guard, authored well checkpoint and physical controller"]
fn uc3_chateau_restored_guard_records_first_clear_ordinary_sight() -> Result<()> {
    use crate::vision::Uc3Evidence;
    use crysirror_core::service::{ControllerAxis, ControllerButton, ControllerInputSample, InputSourcesFrame};
    use glam::{Quat, Vec3};
    std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        const GUARD: u32 = sid("npc-cha-grounds-north-4");
        const STEALTH: u32 = sid("ss-manor-north-stealth");
        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!("crysirror-uc3-chateau-clear-sight-{}",std::process::id())));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 Chateau ordinary sight",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default(),
        )?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some("cha-manor-north-grounds".into()), ..Default::default()
        })?;
        let input = InputFrame::default();
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(30);
        let (mut activated,mut born,mut approach)=(None,None,None);
        let mut saw_blocked=false;
        let mut climbed=false;
        let mut confirmed: Option<(f64, Vec3)> = None;
        let mut pulse=0.;
        while std::time::Instant::now()<deadline {
            let mut pad=ControllerInputSample{id:1,..Default::default()};
            if let Some(goal)=approach && let Some(s)=vm.state.as_ref().filter(|s|s.started)
                && let Some(p)=s.player.as_ref() {
                let hanging=p.anim.as_ref().zip(s.anim_table.as_ref())
                    .is_some_and(|(a,t)|a.mode(t)==crate::player::Mode::Hang);
                let mut d:Vec3=goal-Vec3::from_array(p.position);
                if hanging && let Some(g)=p.grip && let Some(edge)=s.stage.ground.edge(g.body,g.edge) {
                    d=Vec3::new(p.yaw.sin(),0.,p.yaw.cos());
                    if edge.flags & crate::collision::EDGE_CAN_STAND==0 && s.stage.now>pulse {
                        pad.buttons[ControllerButton::South as usize]=1.;
                        pulse=s.stage.now+0.45;
                    }
                }
                if d.with_y(0.).length()>0.5 {
                    let heading=d.with_y(0.).normalize();
                    let orbit=(p.view_yaw.sin(),-p.view_yaw.cos());
                    let shown=!hanging && s.stage.named_follow.is_none() && s.stage.camera_semi.is_none()
                        && s.stage.directed_camera.is_none() && (s.stage.camera_rail.as_ref().is_some_and(|r|
                            matches!(r.mode,crate::camera_rail::DAMPED | crate::camera_rail::FOLLOW))
                        || s.stage.camera_rail.is_none()
                            && s.stage.camera.is_some_and(|id|s.stage.spawners.contains_key(&id)));
                    let lens=if shown {s.stage.camera_view.map(|(_,f,u,_)|(f,u))}else{None};
                    let f=ground_stick_heading([0.,1.],orbit,lens);
                    let r=ground_stick_heading([1.,0.],orbit,lens);
                    pad.axes[ControllerAxis::LeftX as usize]=0.7*(r[0]*heading.x+r[1]*heading.z);
                    pad.axes[ControllerAxis::LeftY as usize]=0.7*(f[0]*heading.x+f[1]*heading.z);
                }
            }
            runtime.host.publish_input_sources(InputSourcesFrame {
                controller_backend:true,controllers:vec![pad],..Default::default()
            })?;
            runtime.tick(33,input)?;
            vm.step(&mut runtime.host,input,1_000_000)?;
            let Some(s)=vm.state.as_mut().filter(|s|s.started && s.pending.is_empty()) else {continue};
            let rt=&s.game.as_ref().context("mounted Chateau process")?.rt;
            if activated.is_none() {
                if rt.process_by_name(STEALTH).and_then(|p|rt.state_name(p))==Some(sid("stealth")) {
                    activated=Some(s.stage.now);
                }
                continue;
            }
            ensure!(s.stage.now-activated.unwrap()<14.,"ordinary clear approach never reached the stock sight threshold");
            let Some(g)=s.stage.agents.get(GUARD) else {continue};
            let hero=s.player.as_ref().context("actual mounted Chateau Player")?;
            let meter=g.uc3_first_contact.context("guard's ordinary first-contact meter")?;
            let ids=s.stage.entities.get(&GUARD).context("guard's live mounted sections")?;
            let visible=runtime.host.engine.world.entities(ClientId(1));
            if ids.iter().any(|id|!visible.iter().any(|(actual,_,body)|*actual==*id && body.visible
                && body.animation.as_ref().is_some_and(|anim|anim.layers.iter().any(|leaf|leaf.weight>0. && leaf.time>0.)))) {
                continue;
            }
            if s.stage.now-*born.get_or_insert(s.stage.now)<0.75 {continue;}
            approach.get_or_insert(Vec3::from_array(g.position)+5.*(Quat::from_rotation_y(g.yaw)*Vec3::Z));
            let mode=hero.anim.as_ref().zip(s.anim_table.as_ref()).map(|(a,t)|a.mode(t));
            climbed|=mode==Some(crate::player::Mode::Climb);
            if mode==Some(crate::player::Mode::Hang) && let Some(head)=s.npcs.iter()
                .find(|n|n.name==GUARD && n.sensor_head.is_some()).and_then(|n|n.sensor_head) {
                let body=glam::Mat4::from_rotation_translation(Quat::from_rotation_y(g.yaw),g.position.into());
                let (eye,_)=crate::vision::ambient_sensor(body*head,body.transform_point3(Vec3::Z*100.));
                let suspended_target=Vec3::from_array(hero.position)+Vec3::Y*1.3;
                if s.stage.ground.raycast_owned(eye.to_array(),suspended_target.to_array())
                    .is_some_and(|(_,hit)|hit.pat==6) {
                    assert_eq!(meter.threshold(),Uc3Evidence::None);
                    saw_blocked=true;
                }
            }
            let now = s.stage.now;
            let hero_pos = Vec3::from_array(hero.position);
            let current = g.uc3_ordinary_visibility;
            let has_generic_contact = g.has_confirmed_contact(sid("player"));
            let generic_state_unchanged = g.autonomous_ai_enabled() && g.order.is_none()
                && g.knowledge == 0 && !has_generic_contact;
            let script_visible = s.game.as_mut().context("mounted Chateau game")?.rt.call_for_test(
                &mut s.stage, "npc-can-see?", &[GUARD, sid("player")])?;
            if mode == Some(crate::player::Mode::Hang) && saw_blocked {
                assert_eq!(script_visible, 0, "the authored rim is not visible to this guard");
            }
            if let Some((at, point)) = confirmed {
                if hero_pos.distance(point)>0.65 && mode==Some(crate::player::Mode::Ground)
                    && current.is_some_and(|entry| !entry.clear) {
                    assert_eq!(script_visible, 0);
                    assert_eq!(meter.threshold(), Uc3Evidence::Confirm);
                    assert!(generic_state_unchanged);
                    eprintln!("Chateau native npc-can-see? 0→1 at {at:.3}s→0 at {now:.3}s;                         accumulated meter {}, grounded retreat {hero_pos:?}", meter.value());
                    return Ok(());
                }
            } else if meter.threshold()==Uc3Evidence::Confirm {
                assert!(saw_blocked && climbed && hero.controls);
                assert_eq!(mode,Some(crate::player::Mode::Ground));
                assert!(generic_state_unchanged,
                    "this narrow receiver records visual evidence, not published combat knowledge");
                assert_eq!(script_visible, 1, "native lookup consumes this actual guard sample: {current:?}, live {}, {}",
                    s.stage.binding_generation(GUARD), s.stage.binding_generation(sid("player")));
                assert!(current.is_some_and(|entry| entry.clear));
                let authority=s.npcs.iter().find(|n| n.name==GUARD && n.sensor_head.is_some())
                    .context("exact live guard pose producer")?;
                let entity=visible.iter().find(|(id,_,_)| *id==authority.entity)
                    .context("exact live guard rendered owner entity")?.2;
                let published=&entity.animation.as_ref().context("live guard mixer")?.layers;
                let rig=s.sensor_rigs.get(&authority.rig).and_then(Option::as_ref).context("live guard mounted rig")?;
                let binding=rig.diagnostic_uc3_live_root(published)?;
                let (scale, root_rotation, root_translation)=binding.to_scale_rotation_translation();
                assert!(scale.abs_diff_eq(Vec3::ONE,1e-4), "non-unit root needs the original rigid projection: {scale:?}");
                let root=entity.transform.matrix()*glam::Mat4::from_rotation_translation(root_rotation,root_translation);
                let row=Quat::from_xyzw(-0.7071063,0.,0.,0.70710725).normalize();
                let axis=root.transform_vector3(row*(Vec3::Y*0.5));
                let center=root.w_axis.truncate();
                assert!((axis.length()-0.5).abs()<1e-4);
                // Independently reconstruct both native player spheres from
                // the live foot root and measure distance to the mounted
                // animated capsule segment, not to the guard's foot.
                let center_dist=[0.5,1.3].map(|height| {
                    let ball=hero_pos+Vec3::Y*height;
                    let edge=(ball-center).dot(axis)/axis.length_squared();
                    ball.distance(center+axis*edge.clamp(-1.,1.))
                });
                let receipts=s.stage.uc3_chateau_contact_receipts;
                assert!(center_dist.iter().all(|d|*d>=0.999),"standing guard body penetrated: {center_dist:?}; {receipts} contact steps");
                assert!(receipts>0,"new sight sample never ran a physical guard contact");
                eprintln!("Chateau actual t={now:.3}: {receipts} guard contact steps, player sphere centers to posed guard segment {center_dist:?} m (minimum 1 m), original {:?}",published.iter().map(|l|(&l.clip,l.time,l.weight)).collect::<Vec<_>>());
                confirmed=Some((now, hero_pos));
                // Back out of the cone via the same already traversed
                // ground, without changing a player transform or sensor.
                approach=Some(hero_pos-Vec3::X*3.);
                eprintln!("Chateau ordinary acquisition at {now:.3}s, actual input now retreats from {hero_pos:?}");
            }
        }
        anyhow::bail!("authored Chateau checkpoint was not mounted")
    })?.join().map_err(|_| anyhow::anyhow!("Chateau ordinary sight verifier panicked"))?
}

#[test]
#[ignore = "requires original BCAS25009 mounted Docks script"]
fn uc3_docks_stock_script_visual_report_records_the_live_player_only() -> Result<()> {
    use crate::game::ModuleSource;
    let dir=std::env::var_os("ND_UC3_MAIN").context("set ND_UC3_MAIN")?;
    let archive=tests::installed_archive_at(std::path::Path::new(&dir),"uc3-visual-report-context","bin.psarc")?;
    let module="ss-grave/ss-grave-03-docks-ai";
    let mut rt=crate::ss::Runtime::new(crate::dc::Dc::default());
    let source=rt.dc.load(sid(module),&ModuleSource::read(&archive,module)?)?.clone();
    assert!(rt.dc.uc3 && !rt.dc.uc1);
    let lambda=source.base+0x6b14;
    let (statics, code)=crate::script::lambda_code(&rt.dc,lambda)?;
    assert_eq!(code,[0x15000000,0x3f010100,0x3f020200,0x43180100,0x43190200,0x1c000002]);
    let observer=0x1748_e7bf;
    let player=sid("player");
    assert_eq!(rt.dc.mem.u32(statics)?,sid("npc-add-visual-combat-contact"));
    assert_eq!((rt.dc.mem.u32(statics+4)?,rt.dc.mem.u32(statics+8)?),(observer,player));
    // Directed scene fixture: use mounted authored spawners and the ordinary
    // lifecycle; the original state-script lambda is invoked independently,
    // so this does not imply a natural Docks story progression.
    let pak=tests::installed_archive_at(std::path::Path::new(&dir),"uc3-docks-visual-pak","pak23.psarc")?;
    let p=crate::mesh::Loaded::read(pak.open("grave-03-docks-barges-ingame12.pak")?.as_ref(),PACKAGE_LIMIT)?;
    let runners=[observer,0x1a0b_c166,0x1eca_dcd1,0x008d_8cd4];
    let catalog=crate::uc3_npc_demeanor::Catalog::read(
        &ModuleSource::read(&archive,"npc-demeanors")?,
        &ModuleSource::read(&archive,"npc-demeanor-matrix")?,
    )?;
    let mut stage=Stage {
        now:4.25,
        uc3_npc_demeanors:Some(Arc::new(catalog)),
        ..Stage::default()
    };
    for group in p.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
        for row in scene::spawner_records(&p,group.payload_offset as usize)? {
            let id=sid(&row.name);
            if !runners.contains(&id) {continue;}
            assert_eq!(row.process_type,sid("Pirate"));
            assert_eq!(Stage::uc3_docks_pirate_default_faction(&row),Some(crate::npc::RetailUc3Faction::SOLDIER));
            let mut unsupported=row.clone();
            unsupported.art_group=Some("different-pirate-look".into());
            assert_eq!(Stage::uc3_docks_pirate_default_faction(&unsupported),None);
            stage.declare_npc(id);
            stage.spawners.insert(id,row);
        }
    }
    for id in runners {assert!(World::spawn(&mut stage,id));}
    stage.sync_agents();
    assert_eq!(stage.agents.agents.len(),4);
    assert!(stage.agents.agents.values().all(|a|a.uc3_faction==Some(crate::npc::RetailUc3Faction::SOLDIER)));
    rt.run_lambda(&mut stage,lambda,&[])?;
    assert!(stage.agents.get(observer).unwrap().contacts.is_empty());
    stage.player_locator=Some(([4.,5.,6.],[0.,0.,0.,1.]));
    stage.binding_generations.insert(player,41);
    stage.player_focus_ignored=true;
    rt.run_lambda(&mut stage,lambda,&[])?;
    assert!(stage.agents.get(observer).unwrap().contacts.is_empty());
    stage.player_focus_ignored=false;
    assert_eq!(rt.run_lambda(&mut stage,lambda,&[])?,0);
    let live=stage.agents.get(observer).context("mounted call's observer")?;
    assert!(live.has_confirmed_contact(player));
    assert!(stage.agents.agents.iter().filter(|(id,_)|**id!=observer).all(|(_,a)|a.contacts.is_empty()));
    assert!(live.uc3_ordinary_visibility.is_none());
    assert!(live.uc3_confirmed_contact_kind(player).is_none());
    assert!(live.player_sight_point.is_none() && live.prefer_target.is_none());
    assert_eq!(live.knowledge,0);
    assert_eq!(stage.agents.uc3_script_visual_stamp(observer,41),Some(1275));
    assert_eq!(stage.agents.uc3_script_visual_stamp(observer,42),None);
    stage.agents.release_contacts(player);
    assert_eq!(stage.agents.uc3_script_visual_stamp(observer,41),None);
    assert!(rt.missing().is_empty(),"{:?}",rt.missing());
    assert!(rt.inner.errors.is_empty(),"{:?}",rt.inner.errors);
    Ok(())
}

#[test]
#[ignore = "requires BCAS25009 mounted Docks second-wave actors"]
fn uc3_docks_second_wave_original_spawn_lambdas_admit_six_live_runner_instances() -> Result<()> {
    use crate::game::ModuleSource;
    let dir=std::env::var_os("ND_UC3_MAIN").context("set ND_UC3_MAIN")?;
    let dir=std::path::Path::new(&dir);
    let modules=tests::installed_archive_at(dir,"uc3-docks-wave2-script","bin.psarc")?;
    let levels=tests::installed_archive_at(dir,"uc3-docks-wave2-map","pak23.psarc")?;
    let mut catalog=crate::uc3_npc_demeanor::Catalog::read(
        &ModuleSource::read(&modules,"npc-demeanors")?,
        &ModuleSource::read(&modules,"npc-demeanor-matrix")?,
    )?;
    assert!(catalog.register_docks_pirate_medium(&ModuleSource::read(&modules,"npc-demeanors")?).is_err());
    catalog.register_docks_pirate_medium(&ModuleSource::read(&modules,"ai-archetypes")?)?;
    let mut stage=Stage {uc3_npc_demeanors:Some(Arc::new(catalog)), ..Stage::default()};
    let mut rt=crate::ss::Runtime::new(crate::dc::Dc::default());
    for module in ["script-user-funcs","ss-grave/ss-grave-03-docks-ai"] {
        rt.dc.load(sid(module),&ModuleSource::read(&modules,module)?)?;
    }
    assert!(rt.dc.uc3 && !rt.dc.uc1);
    let source=rt.dc.module(sid("ss-grave/ss-grave-03-docks-ai")).unwrap().base;
    let helper=rt.dc.module(sid("script-user-funcs")).unwrap().base;
    assert_eq!(rt.dc.symbols.get(&sid("spawn-npc-attack-player")).copied(),Some(helper+0x4ae4));
    let p=crate::mesh::Loaded::read(levels.open("grave-03-docks-barges-ingame12.pak")?.as_ref(),PACKAGE_LIMIT)?;
    let births=[
        (0x6a9c,0x1748_e7bf),(0x6ab4,0x044c_9163),(0x6acc,0x090f_b7ba),
        (0x6bbc,0x1a0b_c166),(0x6cac,0x1eca_dcd1),(0x6d9c,0x008d_8cd4),
    ];
    for group in p.directory.items.iter().filter(|i|i.kind=="SPAWNER_GROUP") {
        for row in scene::spawner_records(&p,group.payload_offset as usize)? {
            stage.install_level_spawner(row);
        }
    }
    assert_eq!(stage.npc_declarations.iter().filter(|id|births.iter().any(|(_,actor)|actor==*id)).count(),6);
    assert!(births.iter().all(|(_,id)|World::npc(&stage,*id).is_none()));
    assert!(stage.agents.agents.is_empty());
    if let Some(unsupported)=stage.spawners.values().find(|row|row.process_type==sid("Pirate")
        && Stage::uc3_docks_pirate_default_faction(row).is_none()) {
        assert!(!stage.npc_spawners.contains(&sid(&unsupported.name)));
    }
    let player=sid("player");
    stage.player_locator=Some(([2.,3.,4.],[0.,0.,0.,1.]));
    stage.binding_generations.insert(player,41);
    for (index,(offset,who)) in births.into_iter().enumerate() {
        let lambda=source+offset;
        let (statics,code)=crate::script::lambda_code(&rt.dc,lambda)?;
        assert_eq!(code,[0x15000000,0x3f010100,0x0c020000,0x43180100,0x43190200,0x1b000002]);
        assert_eq!(rt.dc.mem.u32(statics)?,sid("spawn-npc-attack-player"));
        assert_eq!(rt.dc.mem.u32(statics+4)?,who);
        let pos=stage.spawners[&who].position;
        rt.run_lambda(&mut stage,lambda,&[])?;
        assert_eq!(World::npc(&stage,who),Some(false),"{who:08x}");
        assert_eq!(stage.agents.agents.len(),index+1,"command must not birth other dormant runners");
        let npc=stage.agents.get(who).context("stock synchronous Pirate birth")?;
        assert_eq!(npc.uc3_faction,Some(crate::npc::RetailUc3Faction::SOLDIER));
        assert!(!stage.spawners[&who].properties.iter().any(|(key,p)| *key == 0x10e2_f7bc
            && matches!(p, super::Property::Int(v) if *v > 0)));
        assert_eq!(npc.archetype, sid("pirate-medium"));
        assert_eq!((npc.config.skills, npc.hit_points, npc.max_hit_points), (0x0f0f_0d84, 100., 100.));
        assert_eq!(npc.position,pos,"stock zero alternate-spawn argument must preserve placed origin");
        assert_eq!(npc.uc3_confirmed_contact_kind(player),Some(crate::npc::RetailContactKind::ScriptCombat));
        assert_eq!(npc.knowledge,crate::npc::KNOWLEDGE_COMBAT);
        assert!(npc.player_sight_point.is_none() && npc.uc3_ordinary_visibility.is_none());
        assert!(npc.order.is_none(),"birth/contact must not invent a move; next script row owns movement");
    }
    // Initial generation 0 is valid for a script-only actor. Retirement
    // invalidates that incarnation; the same stock spawn can then replace it.
    let first=births[0].1;
    let previous=stage.binding_generation(first);
    assert!(World::kill(&mut stage,first));
    stage.sync_agents();
    assert!(stage.agents.get(first).is_none());
    assert_ne!(stage.binding_generation(first),previous);
    rt.run_lambda(&mut stage,source+births[0].0,&[])?;
    let recreated = stage.agents.get(first).context("recreated original Pirate")?;
    assert_eq!((recreated.config.skills, recreated.hit_points), (0x0f0f_0d84, 100.));
    assert_eq!(recreated.uc3_confirmed_contact_kind(player),
        Some(crate::npc::RetailContactKind::ScriptCombat));
    assert_eq!(stage.agents.agents.len(),6);
    assert!(rt.missing().is_empty(),"{:?}",rt.missing());
    assert!(rt.inner.errors.is_empty(),"{:?}",rt.inner.errors);
    Ok(())
}

#[test]
#[ignore = "requires a mounted original BCAS25009 Docks checkpoint"]
fn uc3_docks_checkpoint_projects_original_npc_floor_owners() -> Result<()> {
    std::thread::Builder::new().stack_size(16 << 20).spawn(|| {
        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!(
            "crysirror-uc3-docks-nav-{}", std::process::id()
        )));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 Docks original NAV ownership",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default())?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some("grave-03-docks-mid".into()), ..Default::default()
        })?;
        let input = InputFrame::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(75);
        let mut diagnostics = Vec::new();
        let mut resident_samples = 0;
        while std::time::Instant::now() < deadline {
            runtime.tick(33, input)?;
            vm.step(&mut runtime.host, input, 1_000_000)?;
            let Some(s) = vm.state.as_mut().filter(|s| s.started && s.pending.is_empty()) else { continue };
            let stage = &s.stage;
            let nav = &stage.navigation;
            let exact = |name:&str| nav.meshes.iter().find(|m| m.name == name);
            diagnostics = stage.log.iter().rev().filter(|row|
                row.contains("Docks") || row.contains("docks-barges")
                    || row.contains("grave-col-barge") || row.contains("grave-col-wharf"))
                .take(20).cloned().collect::<Vec<_>>();
            let Some(source) = exact("navshape-9074+9076+9078+9082") else { continue };
            let Some(crane) = exact("navshape-9072") else { continue };
            let Some(wharf) = exact("navshape-9059+9063+9061") else { continue };
            let Some(bridge) = exact("navshape-16623") else { continue };
            let rt = &s.game.as_ref().context("mounted Docks game")?.rt;
            let (n,k) = rt.inner.task.context("stock Docks checkpoint")?;
            assert_eq!(rt.inner.tasks.nodes[n].subnodes[k].name, "grave-03-docks-mid");
            let world = |name| World::locator(stage, sid(name)).map(|p| glam::Vec3::from_array(p.0))
                .with_context(|| format!("stock Docks {name} locator"));
            let (runner,a,b) = (world("npc-docks-runner-1")?, world("pos-runner-goal-a-1")?,
                world("pos-runner-goal-a-2")?);
            if [source,crane,wharf,bridge].into_iter().any(|m|m.polys.is_empty()) {
                let states = [source,crane,wharf,bridge].map(|m| m.parent.map(|id| {
                    let bodies = stage.entities.get(&id).map(|entities| entities.iter().map(|&e|
                        (e,stage.ground.uc1_binding_state(e),stage.ground.body_transform(e)))
                        .collect::<Vec<_>>());
                    (id,stage.visible.contains(&id),bodies)
                }));
                diagnostics.push(format!("stock ownership active {} {} {} {}; {states:?}",
                    source.polys.len(),crane.polys.len(),wharf.polys.len(),bridge.polys.len()));
                resident_samples += 1;
                if resident_samples > 4 {
                    anyhow::bail!("stock Docks owners absent after residency: {diagnostics:?}");
                }
                continue;
            }
            assert_eq!(source.parent, Some(sid("barge-30x10-backwall-1")));
            assert_eq!(crane.parent, Some(sid("barge-20x10-crane-1")));
            assert_eq!(wharf.parent, Some(sid("wharf-cluster-c-1")));
            assert_eq!((source.find(runner),crane.find(a),wharf.find(b)),(Some(0),Some(0),Some(29)));
            // Original +6BA4 names this distinct terminal spawner. It is
            // deliberately higher than its actual wharf contact plane.
            let final_wharf = exact("navshape-9018+9057+14908").context("third Docks goal NAV")?;
            let final_body = sid("wharf-cluster-b-1");
            let final_id = sid("pos-runner-goal-a-3");
            let final_goal = world("pos-runner-goal-a-3")?;
            assert_eq!(final_wharf.parent, Some(final_body));
            assert_eq!(final_wharf.find(final_goal), Some(31));
            let ((resolved, _), owner) = World::spawner_locator(stage, final_id)
                .context("authored third Docks waypoint")?;
            assert_eq!(owner, Some(final_body));
            assert!(glam::Vec3::from_array(resolved).abs_diff_eq(final_goal, 1.0e-4));
            let &[final_entity] = stage.entities[&final_body].as_slice() else {
                anyhow::bail!("terminal landing requires one native wharf body");
            };
            let (height, contact) = stage.ground.support(final_goal.x, final_goal.z, final_goal.y + 0.5)
                .context("stock third Docks goal solid surface")?;
            assert_eq!(contact, Some(final_entity));
            assert!((height - 0.49987227).abs() < 1.0e-4);
            assert!((height - final_goal.y).abs() > 0.43, "never snap the original waypoint to the surface");
            let y = glam::Vec3::Y * 0.6;
            assert_eq!(stage.ground.raycast_owned((final_goal + y).to_array(), (final_goal - y).to_array())
                .map(|(owner, _)| owner), Some(Some(final_entity)));
            assert!(!stage.navigation.meshes.iter().flat_map(|m| &m.links).any(|_| true),
                "a separate wharf surface cannot create an AP crossing");
            eprintln!("Docks +6BA4 stock third waypoint {final_goal:?}, physical wharf contact {height} from body {final_entity}");
            for (floor, point) in [(source, runner), (crane, a), (wharf, b)] {
                let owner = floor.parent.context("original physical NAV parent")?;
                let &[entity] = stage.entities[&owner].as_slice() else {
                    anyhow::bail!("stock Docks owner {owner:08x} must have one physical host binding")
                };
                let support = stage.ground.support(point.x, point.z, point.y + 0.5);
                let ray = stage.ground.raycast_owned((point + glam::Vec3::Y * 0.6).to_array(),
                    (point - glam::Vec3::Y * 0.6).to_array());
                eprintln!("Docks floor {} point {point:?}: body {entity:08x}, solid {:?}, support {support:?}, ray {ray:?}",
                    floor.name, stage.ground.uc1_binding_state(entity));
                assert!(stage.ground.uc1_binding_state(entity).is_some_and(|(on, n)| on && n > 0));
                assert!(support.is_some_and(|(y, on)| on == Some(entity) && (y - point.y).abs() < 0.4),
                    "authored locator should stand on its genuine foreground owner, not just NAV");
                assert_eq!(ray.map(|(owner, _)| owner), Some(Some(entity)));
            }
            let bridge_name = sid("grave-bridge-metal-2x2o5-48");
            assert_eq!(bridge.parent, Some(bridge_name));
            assert_eq!(bridge.polys.len(), 1);
            let &[bridge_entity] = stage.entities[&bridge_name].as_slice() else {
                anyhow::bail!("original Docks bridge must have one physical entity");
            };
            let center = bridge.origin + bridge.polys[0].centroid();
            let raised = glam::Vec3::Y * 0.3;
            let support = stage.ground.support(center.x, center.z, center.y + 0.3)
                .context("stock middle bridge walkable surface")?;
            let ray = stage.ground.raycast_owned((center + raised).to_array(), (center - raised).to_array());
            assert_eq!(support.1, Some(bridge_entity));
            assert!((support.0 - center.y).abs() < 0.15);
            assert_eq!(ray.map(|(owner, _)| owner), Some(Some(bridge_entity)));
            assert_eq!(stage.ground.uc1_binding_state(bridge_entity), Some((true, 12)));
            assert_eq!(stage.ground.body_edges(bridge_entity).len(), 4);
            let rounded = stage.ground.player_registration_hit(center)
                .context("original joint-9 bridge rounded contact")?;
            assert_eq!(rounded.0.map(|support| support.entity), Some(bridge_entity));
            // Real AP-local endpoint offsets from retail C46EC/C4D88.
            // The bridge can own the intervening segment without registering
            // any artificial link to its two adjacent decks.
            let ap_end = |name, dz| -> Result<glam::Vec3> {
                let (p,q) = World::locator(stage,sid(name)).context("authored jump action pack")?;
                Ok(glam::Vec3::from_array(p)
                    + glam::Quat::from_array(q).normalize() * (glam::Vec3::Z * dz))
            };
            let near = ap_end("traversal-action-pack-jump-across-380", 1.)?;
            let far = ap_end("traversal-action-pack-jump-across-647", -0.5)?;
            assert_eq!((bridge.find(near), bridge.find(far)), (Some(0), Some(0)));
            assert!(nav.path(near, far).is_some(), "only the bridge's own interior path may be served");
            eprintln!("Docks stock bridge center {center:?}, CPU surface {support:?}, original AP near/far {near:?} → {far:?}");
            let from = nav.find(runner).context("current original runner face")?;
            assert_eq!(nav.meshes[from.0].id,source.id);
            let own_floor = source.origin + source.polys[from.1].centroid();
            assert!(nav.path(runner, own_floor).is_some(), "local locomotion should now have a real floor");
            assert!(nav.path(runner, a).is_none(), "unregistered crossing cannot manufacture a walk");
            eprintln!("Docks actual configured checkpoint {} at {:.3}: installed runner/goal0/goal1 face (0,0,29), genuine same-deck path {:.3} m, no direct crossing",
                s.plan.as_ref().map_or("?", |plan| plan.level.as_str()), stage.now, runner.distance(own_floor));
            // Next original AI callback (do not invoke the later move or
            // synthesize its arrive): +6AE4 binds runner 1 to crane marker.
            let stage = &mut s.stage;
            let main = std::env::var_os("ND_UC3_MAIN").context("set ND_UC3_MAIN")?;
            let modules = tests::installed_archive_at(std::path::Path::new(&main),
                "uc3-docks-zone-marker", "bin.psarc")?;
            let mut rt = crate::ss::Runtime::new(crate::dc::Dc::default());
            // The mid-Docks checkpoint mounts the original floors and
            // spawners, not this branch's AI module. Exercise the original
            // callback from the same disc in a directed test runtime.
            for module in ["script-user-funcs", "ss-grave/ss-grave-03-docks-ai"] {
                let bytes = crate::game::ModuleSource::read(&modules, module)?;
                rt.dc.load(sid(module), &bytes)?;
            }
            assert!(rt.dc.uc3 && !rt.dc.uc1);
            let script = rt.dc.module(sid("ss-grave/ss-grave-03-docks-ai"))
                .context("first Docks runner marker native module")?.base;
            let actor = sid("npc-docks-runner-1");
            let (args, _) = crate::script::lambda_code(&rt.dc, script + 0x6ba4)?;
            assert_eq!((rt.dc.mem.u32(args)?, rt.dc.mem.u32(args + 4)?, rt.dc.mem.u32(args + 8)?),
                (sid("wait-npc-move-to-spawner"), actor, final_id));
            // The locator's original parent is not necessarily the
            // closest support: C-1 is parented to cargo, but above wharf C.
            let cargo = sid("barge-30x10-cargocon-1");
            let &[cargo_entity] = stage.entities[&cargo].as_slice() else {
                anyhow::bail!("original cargo barge must have one physical owner");
            };
            let cargo_nav = stage.navigation.meshes.iter().find(|m|
                m.name == "navshape-14128+14129+14133+14134").context("cargo NAV surface")?;
            assert_eq!(cargo_nav.parent, Some(cargo));
            let ((c2, _), owner) = World::spawner_locator(stage,sid("pos-runner-goal-c-2"))
                .context("original cargo C-2")?;
            assert_eq!(owner,Some(cargo));
            assert_eq!(cargo_nav.find(c2.into()),Some(10));
            let (cargo_y,binding) = stage.ground.support(c2[0],c2[2],c2[1]+0.25)
                .context("original cargo C-2 support")?;
            assert_eq!(binding,Some(cargo_entity));
            assert!((cargo_y-0.99998772).abs()<1.0e-4);
            for (birth, who, rows) in [
                (0x6a9c,actor, [(0x6ae4,"pos-runner-goal-a-1","barge-20x10-crane-1"),
                    (0x6b44,"pos-runner-goal-a-2","wharf-cluster-c-1")]),
                (0x6bbc,sid("npc-docks-runner-2"), [(0x6bd4,"pos-runner-goal-b-1","barge-20x10-crane-1"),
                    (0x6c34,"pos-runner-goal-b-2","barge-30x10-cargocon-1")]),
                (0x6cac,sid("npc-docks-runner-3"), [(0x6cc4,"pos-runner-goal-c-1","barge-30x10-cargocon-1"),
                    (0x6d24,"pos-runner-goal-c-2","barge-30x10-cargocon-1")]),
                (0x6d9c,sid("npc-docks-runner-4"), [(0x6db4,"pos-runner-goal-d-1","wharf-cluster-c-1"),
                    (0x6e14,"pos-runner-goal-d-2","barge-30x10-cargocon-1")]),
            ] {
                if stage.agents.get(who).is_none() { rt.run_lambda(stage, script + birth, &[])?; }
                for (offset, label,parent) in rows {
                    let goal=sid(label);
                    let (args,_) = crate::script::lambda_code(&rt.dc,script+offset)?;
                    assert_eq!((rt.dc.mem.u32(args)?,rt.dc.mem.u32(args+4)?,rt.dc.mem.u32(args+8)?),
                        (sid("npc-set-zone-marker"),who,goal));
                    let ((p,_), owner) = World::spawner_locator(stage,goal).context("zone marker locator")?;
                    assert_eq!(owner,Some(sid(parent)));
                    rt.run_lambda(stage, script + offset, &[])?;
                    let config=&stage.agents.get(who).context("stock runner birth")?.config;
                    let binding=config.zone_marker_binding.context("stock runner marker owner")?;
                    assert!(binding.resolve(stage).context("current original owner generation")?
                        .w_axis.truncate().abs_diff_eq(p.into(),1.0e-4));
                    assert_eq!(config.zone_marker,Some(p));
                }
            }
            for (offset,index,c) in [(0x6ba4,1,'a'),(0x6c94,2,'b'),(0x6d84,3,'c'),(0x6e74,4,'d')] {
                let marker=sid(&format!("pos-runner-goal-{c}-3"));
                let (args,_) = crate::script::lambda_code(&rt.dc,script+offset)?;
                assert_eq!((rt.dc.mem.u32(args)?,rt.dc.mem.u32(args+4)?,rt.dc.mem.u32(args+8)?),
                    (sid("wait-npc-move-to-spawner"),sid(&format!("npc-docks-runner-{index}")),marker));
                assert_eq!(World::spawner_locator(stage,marker).unwrap().1,Some(final_body));
            }
            eprintln!("Docks stock cargo solid {cargo_y}, eight original zone marker calls, four final wharf-bound locator records");
            let final_nav=&stage.navigation.meshes.iter().find(|m|
                m.name=="navshape-9018+9057+14908").context("terminal original wharf NAV")?;
            let start=final_nav.polys.iter().map(|polygon|final_nav.origin+polygon.centroid())
                .find(|&p| p.distance(final_goal)>0.6
                    && stage.navigation.path(p,final_goal).is_some())
                .context("controlled reachable original wharf position")?;
            let old_position=stage.agents.get(actor).unwrap().position;
            stage.agents.get_mut(actor).unwrap().position=start.into();
            let process=rt.spawn(sid("ss-grave-docks-combat"),sid("ss-grave-docks-combat"),None)?;
            assert_eq!(rt.run_owned_lambda_for_test(stage,process,script+0x6ba4)?,
                crate::script::Outcome::Suspended);
            let terminal_runner=stage.agents.get_mut(actor).unwrap();
            assert!(matches!(&terminal_runner.order,Some(crate::npc::Order::Move{radius,path,..})
                if *radius==0.5 && path.last().is_some_and(|&p|
                    glam::Vec3::from_array(p).abs_diff_eq(final_goal,1.0e-4))));
            terminal_runner.position=old_position;
            terminal_runner.replace_lower_order(None);
            eprintln!("Docks +6BA4 original terminal command accepted with original missing-property 0.5 m threshold");
            let marker = sid("pos-runner-goal-a-1");
            let owner = sid("barge-20x10-crane-1");
            let (args,_) = crate::script::lambda_code(&rt.dc, script + 0x6ae4)?;
            assert_eq!((rt.dc.mem.u32(args)?, rt.dc.mem.u32(args + 4)?, rt.dc.mem.u32(args + 8)?),
                (sid("npc-set-zone-marker"), actor, marker));
            if stage.agents.get(actor).is_none() {
                rt.run_lambda(stage, script + 0x6a9c, &[])?;
            }
            rt.run_lambda(stage, script + 0x6ae4, &[])?;
            let npc = stage.agents.get(actor).context("original Docks runner from native birth")?;
            let weak = npc.config.zone_marker_binding.context("actual native zone marker parent")?;
            assert_eq!(npc.config.zone_update_method, 3);
            assert_eq!(World::spawner_locator(stage, marker).unwrap().1, Some(owner));
            assert!(glam::Vec3::from_array(npc.config.zone_marker.unwrap()).abs_diff_eq(a, 1e-4));
            let &[entity] = stage.entities[&owner].as_slice() else {
                anyhow::bail!("crane marker requires one genuine parent body");
            };
            let actual = stage.ground.body_transform(entity).context("crane collision frame")?;
            let pivot = actual.transform_point3(glam::Vec3::ZERO);
            let delta = glam::Mat4::from_translation(pivot + glam::Vec3::new(0.5, 0.1, -0.2))
                * glam::Mat4::from_rotation_y(0.21) * glam::Mat4::from_translation(-pivot);
            // Isolated test-only move of the same live body, not a
            // modification of the mounted stage data or its shader.
            stage.ground.move_body(entity, (delta * actual).to_cols_array());
            stage.update_combat_zones(None);
            let moved = glam::Vec3::from_array(stage.agents.get(actor)
                .unwrap().config.zone_marker.unwrap());
            let expected = delta.transform_point3(a);
            assert!(moved.abs_diff_eq(expected, 1.0e-4), "{moved:?} != {expected:?}");
            assert!(moved.distance(a) > 0.2);
            assert!(weak.resolve(stage).unwrap().transform_point3(glam::Vec3::ZERO).abs_diff_eq(expected, 1.0e-4));
            assert!(stage.agents.get(actor).unwrap().order.is_none(), "zone update cannot issue a jump");
            let pitch = glam::Mat4::from_translation(pivot + glam::Vec3::new(0.1, 0.2, -0.3))
                * glam::Mat4::from_rotation_x(0.31) * glam::Mat4::from_translation(-pivot);
            stage.ground.move_body(entity, (pitch * actual).to_cols_array());
            uc3_docks_nav::DocksFloors::refresh(stage);
            assert!(stage.navigation.meshes.iter().find(|m| m.name == "navshape-9072")
                .context("tilted crane NAV entry preserved")?.polys.is_empty(),
                "a non-upright original owner cannot use the XZ poly projection");
            let pitched = pitch.transform_point3(a);
            stage.update_combat_zones(None);
            assert!(glam::Vec3::from_array(stage.agents.get(actor).unwrap().config.zone_marker
                .context("pitched original script marker")?).abs_diff_eq(pitched,1.0e-4));
            assert!(weak.resolve(stage).context("pitched marker has live actor generation")?
                .w_axis.truncate().abs_diff_eq(pitched,1.0e-4));
            stage.ground.enable_body(entity, false);
            assert!(weak.resolve(stage).is_none());
            stage.update_combat_zones(None);
            assert!(glam::Vec3::from_array(stage.agents.get(actor).unwrap().config.zone_marker
                .context("disabled body retains last real marker")?).abs_diff_eq(pitched,1.0e-4));
            eprintln!("Docks original +6AE4 marker: {a:?} to yaw {moved:?}, pitch {pitched:?}; invalid body retains last marker");
            return Ok(());
        }
        anyhow::bail!("stock Docks owners did not mount: {diagnostics:?}")
    })?.join().map_err(|_| anyhow::anyhow!("Docks original floor fixture panicked"))?
}

#[test]
#[ignore = "restore actual BCAS25009 Docks checkpoint and its original parallel AI task"]
fn uc3_docks_mounted_checkpoint_starts_only_the_original_ai_task_owner() -> Result<()> {
    mounted_docks_ai_checkpoint(MountedDocksProof::Idle)
}

#[test]
#[ignore = "direct exact mounted Docks controller +6B8 completion callback"]
fn uc3_docks_directed_stock_completion_notifies_only_after_native_status() -> Result<()> {
    mounted_docks_ai_checkpoint(MountedDocksProof::Callback)
}

#[test]
#[ignore = "direct exact mounted Docks winch +200C signal to the already live stock controller"]
fn uc3_docks_directed_winch_signal_resumes_real_mid_controller() -> Result<()> {
    mounted_docks_ai_checkpoint(MountedDocksProof::Signal)
}

#[test]
#[ignore = "evaluate the real Docks winch predicate in the attached region with directed player-state inputs"]
fn uc3_docks_stock_winch_predicate_rejects_swimming_in_its_live_region() -> Result<()> {
    mounted_docks_ai_checkpoint(MountedDocksProof::SwimGate)
}

#[test]
#[ignore = "use original winch region and physical Triangle edge on the mounted play scene"]
fn uc3_docks_mounted_winch_triangle_enters_its_original_crane_state() -> Result<()> {
    mounted_docks_ai_checkpoint(MountedDocksProof::WinchButton)
}

#[test]
#[ignore = "mounted original Docks Mid; physical left stick follows stock winch deck NAV, then physical Triangle"]
fn uc3_docks_natural_winch_approach_uses_live_walk_and_region() -> Result<()> {
    mounted_docks_ai_checkpoint(MountedDocksProof::WinchWalk)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MountedDocksProof { Idle, Callback, Signal, SwimGate, WinchButton, WinchWalk }

fn mounted_docks_ai_checkpoint(directed_finish: MountedDocksProof) -> Result<()> {
    use crate::game::ModuleSource;
    std::thread::Builder::new().stack_size(16 << 20).spawn(move || {
        const OWNER: u32 = sid("ss-grave-docks-ai");
        const COMBAT: u32 = sid("ss-grave-docks-combat");
        const RUNNER: u32 = sid("npc-docks-runner-1");
        let root = disc("ND_UC3_MAIN")?;
        let out = Scratch(std::env::temp_dir().join(format!("crysirror-uc3-docks-task-{}-{directed_finish:?}",std::process::id())));
        std::fs::create_dir(&out.0)?;
        let project = serde_json::from_value(json!({"schema":2,"name":"BCAS25009 stock Docks AI owner",
            "content_revision":"1","canvas":[1280,720],"assets":"PS3_GAME","clients":[{"name":"transport",
            "adapter":"crysirror-script-v1","game":"transport","program":[]}]}))?;
        let mut runtime = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &root, &out.0, crysirror_runtime::AdapterRegistry::default(),
        )?;
        let mut vm = NaughtyDogVm::new(ClientId(1), Config {
            title: Some("uc3".into()), task: Some("grave-03-docks-mid".into()), ..Default::default()
        })?;
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(45);
        let input=InputFrame::default();
        let mut ongoing=None;
        while std::time::Instant::now()<deadline {
            runtime.tick(33,input)?;
            vm.step(&mut runtime.host,input,1_000_000)?;
            let Some(s)=vm.state.as_ref().filter(|s|s.started && s.pending.is_empty()) else {continue};
            let rt=&s.game.as_ref().context("Docks checkpoint VM")?.rt;
            let here=rt.inner.task.context("current Docks checkpoint")?;
            let graph=&rt.inner.tasks;
            let index=|key:&str|graph.find_in_node(sid("grave"),sid(key)).with_context(||format!("stock {key}"));
            let approach=index("grave-03-docks-approach")?;
            let intro=index("grave-03-docks-intro")?;
            let start=index("grave-03-docks-start")?;
            let mid=index("grave-03-docks-mid")?;
            let destroyed=index("grave-03-docks-zodiacs-destroyed")?;
            let sea=index("grave-04-rough-seas-start")?;
            let side=index("grave-03-docks-ai")?;
            let node=&graph.nodes[here.0];
            let stock=&node.subnodes[side.1];
            assert_eq!(here,mid);
            assert_eq!(stock.state_script,Some(OWNER));
            assert_eq!(rt.dc.mem.u32(stock.native+0x5c)?,OWNER);
            assert!(stock.level.is_empty() && stock.continue_player.is_none() && stock.manager==Manager::None
                && stock.on_start.is_none() && stock.on_end.is_none());
            let linked=|a:(usize,usize),b:(usize,usize)|
                node.edges.contains(&(node.subnodes[a.1].id,node.subnodes[b.1].id));
            assert!(linked(approach,side)&&linked(approach,intro)&&linked(side,sea)&&linked(destroyed,sea));
            for task in [intro,start,mid,destroyed] {
                assert!(graph.parallel_scripts(task).contains(&side));
            }
            assert!(!graph.parallel_scripts(approach).contains(&side));
            assert!(!graph.parallel_scripts(sea).contains(&side));
            let Some(owner)=rt.process_by_name(OWNER) else {continue;};
            let Some(combat)=rt.process_by_name(COMBAT) else {continue;};
            assert_ne!(owner,combat);
            assert_eq!(rt.inner.procs[owner].script,*rt.dc.symbols.get(&OWNER).context("stock Docks AI descriptor")?);
            assert_eq!(rt.inner.procs[combat].script,*rt.dc.symbols.get(&COMBAT).context("stock Docks combat descriptor")?);
            assert!(rt.active_side_arms(here).contains(&side));
            assert!(!graph.named_subnode_complete(&rt.dc,sid("grave-03-docks-mid"))?,
                "the directed fixture must not artificially complete mid to start wave two");
            assert!(s.stage.agents.get(RUNNER).is_none(),
                "task restore may start AI but cannot fast-forward combat or birth wave-two actors");
            let birth=ongoing.get_or_insert((owner,combat,s.stage.now));
            assert_eq!((owner,combat),(birth.0,birth.1));
            if s.stage.now-birth.2>=0.5 {
                for completed in [intro, start] {
                    let original = node.subnodes[completed.1].native;
                    assert_eq!(rt.dc.mem.u32(original+0x30)?,4,"stock predecessor clock");
                }
                assert_ne!(rt.dc.mem.u32(node.subnodes[mid.1].native+0x30)?,4,
                    "the initial stock combat checkpoint must not start second wave early");
                let first=rt.process_by_name(sid("ss-grave-docks-first-runners"))
                    .context("the live original first-runners child")?;
                assert_eq!(rt.state_name(first),Some(sid("done")),
                    "original completed-start branch retires the earlier runner event loop");
                eprintln!("Docks first-runners uses original restored +30=4 on intro and start; live child state done");
                eprintln!("Docks original parallel AI #{owner} owns child #{combat}, child source state {:?}, no second-wave birth at {:.3}s",
                    rt.state_name(combat),s.stage.now);
                if directed_finish==MountedDocksProof::Idle { return Ok(()); }
                // This branch drives the verified original controller
                // callback as a directed test. It does not claim that
                // the live fight/boat prerequisite happened naturally.
                let raw_mid=node.subnodes[mid.1].native;
                let s=vm.state.as_mut().context("mounted Docks stage")?;
                let modules=s.modules.as_ref().context("original Docks controller modules")?;
                let game=s.game.as_mut().context("mounted Docks process context")?;
                let module_name="ss-grave/ss-grave-03-docks-controller";
                let module=game.rt.dc.module(sid(module_name)).or_else(||game.rt.dc.module(sid("ss-grave-03-docks-controller"))).map(|live|live.base);
                let base=match module {
                    Some(live)=>live,
                    None=>game.rt.dc.load(sid(module_name),&ModuleSource::read(modules,module_name)?)?.base,
                };
                if directed_finish==MountedDocksProof::WinchWalk {
                    use crysirror_core::service::{ControllerAxis, ControllerButton, ControllerInputSample, InputSourcesFrame};
                    let region=sid("region-winch-1");
                    let owner=sid("barge-15x10-winch-1");
                    let winch=game.rt.process_by_name(region).context("mounted real winch script")?;
                    assert_eq!(game.rt.state_name(winch),Some(sid("winch-available")));
                    let shape=s.stage.regions.iter().find(|(r,_)|r.id==region)
                        .context("winch region shape not mounted")?.0.clone();
                    assert_eq!(shape.parent,Some(owner));
                    let (at,q)=s.stage.region_frame(&shape).context("original winch region parent")?;
                    let center=at+q*glam::Vec3::new(6.093865,2.004447,0.990253);
                    let deck=s.stage.entities.get(&owner).context("native winch deck geometry")?[0];
                    let entry=glam::Vec3::from_array(s.player.as_ref().context("original checkpoint player")?.position);
                    let nav=&s.stage.navigation;
                    let start=nav.floor_point(entry).context("natural Winch checkpoint NAV")?;
                    let stop=nav.floor_point(center).context("stock winch projected arrival")?;
                    let mesh=nav.find(start).context("winch start face")?.0;
                    assert_eq!(nav.find(stop).context("winch end face")?.0,mesh);
                    assert_eq!(nav.meshes[mesh].parent,Some(owner));
                    let line=nav.path(start,stop).context("original connected winch deck polygons")?;
                    let mut point=0usize;
                    let mut press=None;
                    let mut walked=false;
                    let mut support_samples=0;
                    let clock=s.stage.now;
                    let mut next_trace=0.0;
                    loop {
                        let live=vm.state.as_ref().context("retain natural Docks checkpoint")?;
                        let p=live.player.as_ref().context("retain natural controllable player")?;
                        let now=live.stage.now;
                        let winc=live.game.as_ref().and_then(|g| g.rt.state_name(winch));
                        let pos=glam::Vec3::from_array(p.position);
                        if winc==Some(sid("move-crane")) {
                            assert!(press.is_some() && walked && support_samples>3);
                            assert!(pos.with_y(0.).distance(entry.with_y(0.))>5.0);
                            assert_ne!(live.game.as_ref().unwrap().rt.dc.mem.u32(raw_mid+0x30)?,4);
                            eprintln!("Docks natural winch: real stick + original same-deck walking/contact {support_samples} samples, physical Triangle entered original crane at {now:.3}s, start {entry:?} → {pos:?}");
                            return Ok(());
                        }
                        anyhow::ensure!(now-clock<14. && std::time::Instant::now()<deadline,
                            "original winch region unreachable by physical input: {pos:?} target {stop:?}, node {point}/{}, state {winc:?}",line.len());
                        let mut pad=ControllerInputSample{id:1,..Default::default()};
                        let mode=p.anim.as_ref().zip(live.anim_table.as_ref()).map(|(a,t)|a.mode(t));
                        let grounded=mode==Some(crate::player::Mode::Ground);
                        walked |= grounded && p.controls && pos.with_y(0.).distance(entry.with_y(0.))>1.0;
                        let support=live.stage.ground.support(pos.x,pos.z,pos.y+0.25)
                            .is_some_and(|(_,which)|which==Some(deck));
                        support_samples+=u32::from(grounded&&support);
                        let inside=World::in_region(&live.stage,sid("player"),region);
                        if now >= next_trace {
                            eprintln!("Docks natural winch {:.3} root {pos:?} stock floor {support} controls {} mode {mode:?} point {point} inside {inside}",now,p.controls);
                            next_trace=now+1.;
                        }
                        if inside {
                            if press.is_none() && grounded && support && p.controls {
                                press=Some(now);
                                pad.buttons[ControllerButton::North as usize]=1.;
                            }
                        } else {
                            while point<line.len().saturating_sub(1) && pos.with_y(0.).distance(line[point].with_y(0.))<0.4 {
                                point+=1;
                            }
                            let goal=line.get(point).copied().unwrap_or(stop);
                            let heading=(goal-pos).with_y(0.).normalize_or_zero();
                            let orbit=(p.view_yaw.sin(),-p.view_yaw.cos());
                            let shown=live.stage.named_follow.is_none() && live.stage.camera_semi.is_none()
                                && live.stage.directed_camera.is_none() && (live.stage.camera_rail.as_ref().is_some_and(|r|
                                    matches!(r.mode,crate::camera_rail::DAMPED | crate::camera_rail::FOLLOW))
                                || live.stage.camera_rail.is_none()
                                    && live.stage.camera.is_some_and(|id|live.stage.spawners.contains_key(&id)));
                            let lens=if shown {live.stage.camera_view.map(|(_,f,u,_)|(f,u))}else{None};
                            let f=ground_stick_heading([0.,1.],orbit,lens);
                            let r=ground_stick_heading([1.,0.],orbit,lens);
                            pad.axes[ControllerAxis::LeftX as usize]=0.7*(r[0]*heading.x+r[1]*heading.z);
                            pad.axes[ControllerAxis::LeftY as usize]=0.7*(f[0]*heading.x+f[1]*heading.z);
                        }
                        runtime.host.publish_input_sources(InputSourcesFrame {
                            controller_backend:true,controllers:vec![pad],..Default::default()
                        })?;
                        runtime.tick(33,InputFrame::default())?;
                        vm.step(&mut runtime.host,InputFrame::default(),1_000_000)?;
                    }
                }
                if directed_finish==MountedDocksProof::WinchButton {
                    use crysirror_core::service::buttons::KEY_V;
                    let region=sid("region-winch-1");
                    let winch=game.rt.process_by_name(region).context("mounted real winch region process")?;
                    assert_eq!(game.rt.inner.procs[winch].spawner,Some(region));
                    assert_eq!(game.rt.state_name(winch),Some(sid("winch-available")));
                    let r=s.stage.regions.iter().find(|(r,_)|r.id==region)
                        .context("winch region shape not mounted")?.0.clone();
                    assert_eq!(r.parent,Some(sid("barge-15x10-winch-1")));
                    let (at,q)=s.stage.region_frame(&r).context("original winch region parent")?;
                    let center=at+q*glam::Vec3::new(6.093865,2.004447,0.990253);
                    let actual=s.stage.player_locator.context("live mounted player")?;
                    let press=InputFrame{buttons_down:KEY_V,buttons_pressed:KEY_V,..Default::default()};
                    let hold=InputFrame{buttons_down:KEY_V,..Default::default()};
                    assert!(!World::in_region(&s.stage,sid("player"),region));
                    s.stage.read_pad(&press,None);
                    // Outside: the same physical press emits no inside event.
                    assert_eq!(crate::trigger::cache_event(false,false),None);
                    s.stage.now+=0.033;
                    game.rt.tick(&mut s.stage)?;
                    assert_eq!(game.rt.state_name(winch),Some(sid("winch-available")));
                    s.stage.player_locator=Some((center.to_array(),actual.1));
                    assert!(World::in_region(&s.stage,sid("player"),region));
                    // Directed placement for the region gate; dispatch the
                    // original trigger event phase, not a direct state set.
                    let (_,inside)=crate::trigger::cache_event(true,true).context("mounted inside event")?;
                    assert_eq!(inside,sid("inside"));
                    s.stage.read_pad(&hold,None);
                    game.rt.post_region_event(region,inside,sid("player"));
                    s.stage.now+=0.033;
                    game.rt.tick(&mut s.stage)?;
                    assert_eq!(game.rt.state_name(winch),Some(sid("winch-available")),"held Triangle has no rising edge");
                    s.stage.read_pad(&InputFrame::default(),None);
                    s.stage.now+=0.033;
                    game.rt.tick(&mut s.stage)?;
                    s.stage.read_pad(&press,None);
                    game.rt.post_region_event(region,inside,sid("player"));
                    s.stage.now+=0.033;
                    game.rt.tick(&mut s.stage)?;
                    assert_eq!(game.rt.process_by_name(region),Some(winch));
                    assert_eq!(game.rt.state_name(winch),Some(sid("move-crane")));
                    assert_ne!(game.rt.dc.mem.u32(raw_mid+0x30)?,4,"button alone cannot complete Mid");
                    eprintln!("Docks stock winch +1B74: outside and held input do not activate it; directed original region plus new keyboard Triangle edge enters move-crane on the same native bound process");
                    // Mounted stock shape proof; no render substitute or
                    // second animation dispatch after the real button.
                    let ramp=sid("ob-gangplank-ramp-1");
                    let deck=sid("barge-15x10-winch-1");
                    let single=|stage:&Stage,name| -> Result<u32> {
                        let ids=stage.entities.get(&name).context("mounted stock physical owner")?;
                        anyhow::ensure!(ids.len()==1,"stock collision must share the real owning instance");
                        Ok(ids[0])
                    };
                    let names=["sa-docks-collision-1","sa-docks-collision-2"].map(sid);
                    let blockers=[single(&s.stage,names[0])?,single(&s.stage,names[1])?];
                    assert_ne!(blockers[0],blockers[1]);
                    for (name,id) in names.into_iter().zip(blockers) {
                        assert!(World::object_spawned(&s.stage,name));
                        assert_eq!(s.stage.ground.uc1_binding_state(id),Some((true,12)));
                    }
                    // Not every same-art placement is activated by this native owner.
                    assert!(!s.stage.entities.contains_key(&sid("sa-docks-collision-11")));
                    let deck_id=single(&s.stage,deck)?;
                    let ramp_id=single(&s.stage,ramp)?;
                    let (deck_on,deck_faces)=s.stage.ground.uc1_binding_state(deck_id)
                        .context("stock winch deck lacks physical shapes")?;
                    let (ramp_on,ramp_faces)=s.stage.ground.uc1_binding_state(ramp_id)
                        .context("stock gangplank lacks three original physical shapes")?;
                    anyhow::ensure!(deck_on&&ramp_on&&deck_faces==202&&ramp_faces==126,
                        "stock shapes not enabled/solid {deck_faces}/{ramp_faces}");
                    let body_points=|stage:&Stage, id, count| (0..count).map(|i|
                        stage.ground.uc1_test_body_triangle(id,i)).collect::<Option<Vec<_>>>();
                    let start_ramp=body_points(&s.stage,ramp_id,ramp_faces).context("all ramp source faces")?;
                    let ramp_world=s.stage.ground.body_transform(ramp_id).context("stock ramp body frame")?;
                    let clock_start=s.stage.now;
                    let mut max_delta=0.0f32;
                    let mut seen_phase=false;
                    while vm.state.as_ref().unwrap().stage.now-clock_start<8.0 {
                        runtime.tick(33,InputFrame::default())?;
                        vm.step(&mut runtime.host,InputFrame::default(),1_000_000)?;
                        let live=vm.state.as_ref().context("keep mounted Docks checkpoint")?;
                        let rt=&live.game.as_ref().context("keep mounted original runtime")?.rt;
                        assert_eq!(rt.process_by_name(region),Some(winch));
                        assert_eq!(single(&live.stage,ramp)?,ramp_id);
                        assert_eq!(single(&live.stage,deck)?,deck_id);
                        assert_eq!(live.stage.ground.uc1_binding_state(deck_id),Some((true,deck_faces)));
                        assert_eq!(live.stage.ground.uc1_binding_state(ramp_id),Some((true,ramp_faces)));
                        let posed_world=live.stage.ground.body_transform(ramp_id)
                            .context("same stock ramp body frame")?.inverse();
                        if let Some(phase)=World::animation_phase(&live.stage,ramp) {
                            seen_phase |= phase > 0.1 && phase < 0.9;
                        }
                        let points=body_points(&live.stage,ramp_id,ramp_faces).context("same original source faces")?;
                        for (a,b) in start_ramp.iter().flatten().zip(points.iter().flatten()) {
                            let d=ramp_world.inverse().transform_point3(glam::Vec3::from_array(*a))
                                -posed_world.transform_point3(glam::Vec3::from_array(*b));
                            max_delta=max_delta.max(d.length());
                        }
                        if rt.state_name(winch)==Some(sid("wait-blow-up-rafts")) {
                            assert_ne!(rt.dc.mem.u32(raw_mid+0x30)?,4);
                            for (name,id) in names.into_iter().zip(blockers) {
                                assert!(!World::object_spawned(&live.stage,name));
                                assert_eq!(live.stage.ground.uc1_binding_state(id),Some((false,12)),
                                    "the genuine authored kill retires physical contact");
                            }
                            assert!(seen_phase && max_delta>0.2,
                                "normal ramp clip must move its real collider, not just show a clip: phase={seen_phase} delta={max_delta}");
                            eprintln!("stock winch real deck {deck_faces} + ramp {ramp_faces} solid faces, actual authored ramp delta {max_delta:.3}m, same live wait at {:.3}s",live.stage.now);
                            return Ok(());
                        }
                    }
                    anyhow::bail!("stock crane did not publish its next genuine waiting state");
                }
                if directed_finish==MountedDocksProof::SwimGate {
                    use crate::script::Outcome;
                    let name=sid("ss-grave-docks-raft-winch");
                    let winch=game.rt.process_by_name(sid("region-winch-1")).context("mounted original live winch region")?;
                    assert_eq!(Some(&game.rt.inner.procs[winch].script),game.rt.dc.symbols.get(&name));
                    let source=game.rt.dc.module(sid("ss-grave/ss-grave-03-docks-ai"))
                        .or_else(||game.rt.dc.module(sid("ss-grave-03-docks-ai")))
                        .context("mounted stock AI module")?.base;
                    let eligibility=source+0x1d24;
                    let (args,ops)=crate::script::lambda_code(&game.rt.dc,eligibility)?;
                    assert_eq!(ops,[0x15000000,0x3f010100,0x0c020200,0x43180100,0x43190200,
                        0x1c000002,0x2f0e0000,0x15000200,0x15010300,0x3f020400,0x43180200,
                        0x1c010101,0x43180100,0x1b000001,0x2f130000,0x15000500,0x3f010600,
                        0x43180100,0x1c000001]);
                    let words=(0..7).map(|i|game.rt.dc.mem.u32(args+4*i)).collect::<Result<Vec<_>,_>>()?;
                    let region=sid("region-winch-4");
                    assert_eq!(words,[sid("player-in-region?"),region,0x9ce2_ab57,
                        sid("player-in-state?"),sid("Swim"),sid("go"),sid("blow-up-rafts")]);
                    let region_ptr=s.stage.regions.iter().find(|(vol,_)|vol.id==region)
                        .context("mounted winch4 shape")?.0.clone();
                    assert_eq!(region_ptr.parent,Some(sid("ob-gangplank-ramp-1")));
                    assert_eq!(region_ptr.name,"region-winch-4");
                    assert!(matches!(&region_ptr.shapes[..],
                        [crate::trigger::Shape::Planes(rows)] if rows.len()==6));
                    let (origin,rotation)=s.stage.region_frame(&region_ptr)
                        .context("live authored gangplank frame")?;
                    let inside=origin+rotation*glam::Vec3::new(5.6445,2.1972,-0.0029);
                    // Directed locator at the centroid of the six original
                    // planes; every native call and process remains stock.
                    let pose=s.stage.player_locator.context("live mounted primary player")?.1;
                    let swimmer=sid(crate::player::script_swim_action(true));
                    assert_eq!(swimmer,0xb713_a9fd);
                    assert_eq!(crate::player::script_swim_action(false),"Swimming");
                    s.stage.player_locator=Some(((inside+rotation*glam::Vec3::X*6.).to_array(),pose));
                    s.stage.publish_player_action(Some(sid("Move")),false);
                    assert!(!World::in_region(&s.stage,sid("player"),region));
                    assert!(!matches!(game.rt.run_owned_lambda_for_test(&mut s.stage,winch,eligibility)?,Outcome::Aborted));
                    s.stage.player_locator=Some((inside.to_array(),pose));
                    assert!(World::in_region(&s.stage,sid("player"),region));
                    s.stage.publish_player_action(Some(swimmer),false);
                    assert_eq!(game.rt.call_for_test(&mut s.stage,"player-in-state?",&[sid("Swim")])?,1);
                    assert!(!matches!(game.rt.run_owned_lambda_for_test(&mut s.stage,winch,eligibility)?,Outcome::Aborted));
                    s.stage.publish_player_action(Some(sid("Move")),false);
                    assert_eq!(game.rt.run_owned_lambda_for_test(&mut s.stage,winch,eligibility)?,Outcome::Aborted);
                    assert_ne!(game.rt.dc.mem.u32(raw_mid+0x30)?,4,"eligibility is not task completion");
                    assert_eq!(game.rt.inner.task_change,None);
                    eprintln!("Docks stock winch +1D24: original parented six-plane region rejects outside and live Swim class, accepts in-region Move on same owner; no task advanced");
                    return Ok(());
                }
                if directed_finish==MountedDocksProof::Signal {
                    let manager=game.rt.process_by_name(sid("ss-grave-03-docks-manager-1"))
                        .context("mounted natural manager spawner missing")?;
                    let ctl=game.rt.process_by_name(sid("ss-grave-03-docks-controller"))
                        .context("original manager spawned no named controller")?;
                    let winch=game.rt.process_by_name(sid("region-winch-1"))
                        .context("original mounted winch region owns no live script")?;
                    assert_eq!(Some(&game.rt.inner.procs[winch].script),
                        game.rt.dc.symbols.get(&sid("ss-grave-docks-raft-winch")));
                    assert_ne!(manager,ctl);
                    let mid_id=sid("mid");
                    assert_eq!(game.rt.state_name(ctl),Some(mid_id));
                    assert_eq!(game.rt.inner.procs[ctl].vars.get(&mid_id).copied().unwrap_or(0),0);
                    let descriptor=game.rt.inner.procs[winch].script;
                    assert_eq!(game.rt.dc.mem.u32(descriptor)?,sid("ss-grave-docks-raft-winch"));
                    let source=game.rt.dc.module(sid("ss-grave/ss-grave-03-docks-ai"))
                        .or_else(||game.rt.dc.module(sid("ss-grave-03-docks-ai")))
                        .context("mounted stock AI module")?.base;
                    // Verify mounted code independently of descriptor
                    // addresses: registration may project a region script
                    // to a separate owner record.
                    let signal=source+0x200c;
                    let (args,ops)=crate::script::lambda_code(&game.rt.dc,signal)?;
                    assert_eq!(ops,[0x15000000,0x3f010100,0x0c02ffff,0x3f030200,
                        0x43180100,0x43190200,0x431a0300,0x1c000003]);
                    assert_eq!((game.rt.dc.mem.u32(args)?,game.rt.dc.mem.u32(args+4)?,
                        game.rt.dc.mem.u32(args+8)?),(sid("set-boolean"),mid_id,
                            sid("ss-grave-03-docks-controller")));
                    // Direct only the original winch sender. Leave the
                    // live controller waiter and +6B8 to run by scheduling.
                    assert!(matches!(game.rt.run_owned_lambda_for_test(&mut s.stage,winch,signal)?,
                        crate::script::Outcome::Returned(_)));
                    assert_eq!(game.rt.inner.procs[ctl].vars.get(&mid_id),Some(&1));
                    assert_ne!(game.rt.dc.mem.u32(raw_mid+0x30)?,4);
                    assert_eq!(game.rt.inner.task_change,None);
                    for _ in 0..12 {
                        s.stage.now+=0.033;
                        game.rt.tick(&mut s.stage)?;
                        if game.rt.state_name(combat)==Some(sid("combat-second-wave")) {
                            assert_eq!(game.rt.dc.mem.u32(raw_mid+0x30)?,4);
                            assert_eq!(game.rt.inner.task_change,Some(destroyed));
                            assert_eq!(game.rt.process_by_name(COMBAT),Some(combat));
                            eprintln!("Docks original winch +200C released live controller #{ctl}; stock +688/+6A0→+6B8 wrote Mid completion and the natural Combat child received its original state edge");
                            return Ok(());
                        }
                    }
                    anyhow::bail!("live controller did not advance after original winch signal");
                }
                let callback=base+0x6b8;
                let (args,ops)=crate::script::lambda_code(&game.rt.dc,callback)?;
                assert_eq!(ops,[0x15000000,0x3f010100,0x3f020200,0x43180100,
                    0x43190200,0x1b000002]);
                assert_eq!((game.rt.dc.mem.u32(args)?,game.rt.dc.mem.u32(args+4)?,game.rt.dc.mem.u32(args+8)?),
                    (sid("task-complete!"),sid("grave"),sid("grave-03-docks-mid")));
                game.rt.run_lambda(&mut s.stage,callback,&[])?;
                assert_eq!(game.rt.dc.mem.u32(raw_mid+0x30)?,4,"write must already precede event delivery");
                assert_eq!(game.rt.state_name(combat),Some(sid("initial")),"completion does not jump the child");
                assert_eq!(game.rt.inner.task_change,Some(destroyed));
                for _ in 0..6 {
                    s.stage.now+=0.033;
                    game.rt.tick(&mut s.stage)?;
                    if game.rt.state_name(combat)==Some(sid("combat-second-wave")) {
                        assert_eq!(game.rt.process_by_name(COMBAT),Some(combat));
                        eprintln!("Docks stock +6B8 completed real Mid; exact same Combat child observed posted 15469F61 and entered second wave");
                        return Ok(());
                    }
                }
                anyhow::bail!("original Combat child did not consume Mid completion");
            }
        }
        anyhow::bail!("mounted real Docks task failed to start its original AI and combat child")
    })?.join().map_err(|_| anyhow::anyhow!("Docks original task worker panicked"))?
}
