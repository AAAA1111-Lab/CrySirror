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
