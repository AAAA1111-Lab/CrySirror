// SPDX-License-Identifier: MPL-2.0
//! Dive Boat and Jungle A-1 pirates: authored entry completions into the
//! original upper-body aim tree. Do not turn a completed movie clip into
//! a combat, navigation, attack, or encounter-death acknowledgement.
use super::*;
use crate::uc1_anim::{Graph, PirateEntryExit};
use crate::uc1_npc::{StockNpcEntry, SwimmerReceiver};

pub(super) const BANK: &str = "pirate-base.pak";
pub(super) const BASE: &str = "1p-gunout-pose-pirate-front-idle";
const AIM: &str = "1p-gunout-pose-pirate-front-add-aim-all";
pub(super) const BIRTH_AIM: &str = "uc1-boarder-birth-aim";

#[derive(Clone)]
pub(super) struct Prepared {
    entry: u32,
    bank: &'static str,
    exit: PirateEntryExit,
    /// 386dd0 seeds the animation info before the NPC receives input.
    fields: [u32; 3],
    values: [f32; 3],
}
impl Prepared {
    pub(super) fn read(dc: &crate::dc::Dc, graph: &Graph, entry: &StockNpcEntry) -> Result<Self> {
        let exit = graph.pirate_entry_exit(dc, sid(entry.state))?;
        ensure!(exit.base == BASE && exit.aim == AIM, "unexpected UC1 boarder aim tree");
        let (fields, values) = graph.pirate_birth_info(dc)?;
        Ok(Self { entry: sid(entry.clip), bank: entry.bank, exit, fields, values })
    }
}

#[derive(Clone)]
pub(super) struct Edge {
    owner: (u64, u32),
    outgoing: (String, String),
    end: f32,
}

pub(super) struct Live {
    owner: (u64, u32),
    outgoing: (String, String),
    end: f32,
    start: f64,
    blend: f32,
    bank: PoseBank,
    held_pose_published: bool,
}

#[derive(Clone)]
pub(super) struct PoseBank {
    asset: String,
    base_seconds: f32,
    // Source for on-demand contact queries: exactly the published clip
    // library, without costume meshes/textures or a second render upload.
    pose_model: Arc<crysirror_asset::pbr::PbrModel>,
}

impl PoseBank {
    fn posed_globals(&self, elapsed: f32) -> Option<Vec<glam::Mat4>> {
        use crysirror_asset::anim::{PoseLayer, global_pose, local_pose_with_joint_deltas};
        let [base, delta] = self.pose_model.animations.as_slice() else { return None; };
        if base.name != BASE || delta.name != BIRTH_AIM || !elapsed.is_finite() { return None; }
        let layers = [
            PoseLayer { clip: base, time: elapsed.clamp(0., self.base_seconds), weight: 1.,
                looping: false, layer: 0, additive: false },
            PoseLayer { clip: delta, time: 0., weight: 1., looping: false, layer: 0, additive: true },
        ];
        let locals = local_pose_with_joint_deltas(&self.pose_model, &layers, &[1]);
        Some(global_pose(&self.pose_model, &locals))
    }
}

impl Live {
    fn elapsed(&self, now: f64) -> f32 { ((now-self.start) as f32).max(0.) }
}

/// Players or other systems may query this port with a previously resolved
/// surface range, but it never decides impact, damage or advancement. We
/// currently own only the full-weight arrival tree, not the outgoing fade,
/// different combat skills, unrelated pirates or boat crew.
#[allow(dead_code)] // Original physical weapon input and obstruction owner are separate.
pub(super) fn cast_current_swimmer(session: &Session, receiver: SwimmerReceiver,
    origin: glam::Vec3, direction: glam::Vec3, limit: f32)
    -> Result<Option<crate::uc1_capsule::PosedContact>>
{
    with_current_swimmer(session,receiver,|bank,rows,elapsed,world|
        bank.cast(rows,elapsed,world,origin,direction,limit))
}

pub(super) fn swimmer_correction_overlap(session: &Session, receiver: SwimmerReceiver,
    start: glam::Vec3, delta: glam::Vec3) -> Result<bool>
{
    with_current_swimmer(session,receiver,|bank,rows,elapsed,world|
        bank.with_pose(elapsed,world,|frame|
            crate::uc1_capsule::overlaps_aim_correction(rows,start,delta,frame)))
}

fn with_current_swimmer<T>(session: &Session, receiver: SwimmerReceiver,
    query: impl FnOnce(&PoseBank, &[crate::uc1_capsule::Capsule], f32, glam::Mat4) -> Result<T>) -> Result<T>
{
    let stage = &session.stage;
    ensure!(stage.uc1_swimmer_receiver(receiver.name) == Some(receiver), "stale UC1 swimmer");
    let pose = stage.uc1_boarder_live.get(&receiver.name).context("unpublished UC1 swimmer pose")?;
    ensure!(pose.owner == (receiver.generation, receiver.entity)
        && owns(stage, receiver.name, pose.owner) && !stage.animations.contains_key(&receiver.name),
        "UC1 swimmer no longer owns the arrival tree");
    let elapsed = pose.elapsed(stage.now);
    ensure!(elapsed >= pose.blend, "UC1 swimmer contact during unsupported arrival fade");
    let world = *stage.poses.get(&receiver.name).context("unpublished UC1 swimmer root transform")?;
    let Some(RigRef::Own(art)) = session.entity_rigs.get(&receiver.entity) else {
        anyhow::bail!("UC1 swimmer lost its mounted costume");
    };
    let (_, rows) = stage.uc1_capsules.as_ref().and_then(|cat| cat.select(art))
        .context("original UC1 swimmer capsule rows")?;
    query(&pose.bank, rows, elapsed, world)
}

impl PoseBank {
    fn cast(&self, rows: &[crate::uc1_capsule::Capsule], elapsed: f32, world: glam::Mat4,
        origin: glam::Vec3, direction: glam::Vec3, limit: f32)
        -> Result<Option<crate::uc1_capsule::PosedContact>>
    {
        self.with_pose(elapsed,world,|frame|crate::uc1_capsule::cast_posed(rows,origin,direction,limit,frame))
    }

    fn with_pose<T>(&self, elapsed:f32, world:glam::Mat4,
        query: impl FnOnce(&dyn Fn(&str)->Option<glam::Mat4>)->Result<T>) -> Result<T>
    {
        let globals = self.posed_globals(elapsed).context("UC1 swimmer arrival pose")?;
        let joint_frame = |joint: &str| {
            let mut matches = self.pose_model.nodes.iter().enumerate().filter(|(_, node)| node.name == joint);
            let (index, _) = matches.next()?;
            if matches.next().is_some() { return None; }
            Some(world * *globals.get(index)?)
        };
        query(&joint_frame)
    }
}

fn bank(vm: &NaughtyDogVm, host: &mut dyn HostServices, session: &mut Session, rig: &RigRef, spec: &Prepared)
    -> Result<PoseBank>
{
    let RigRef::Own(art) = rig else { anyhow::bail!("UC1 boarder is not an original own rig"); };
    if let Some(bank) = session.uc1_boarder_banks.get(art) { return Ok(bank.clone()); }
    if !session.anim_packages.contains_key(BANK) {
        let reader = session.actors.open(BANK)?;
        let package = crate::mesh::Loaded::read(reader.as_ref(), PACKAGE_LIMIT)?;
        session.anim_packages.insert(BANK.into(), Arc::new(package));
    }
    let package = &session.anim_packages[BANK];
    let skel = session.own_rigs.get(art).context("original UC1 boarder skeleton")?;
    let read = |name, expected: (usize, usize, f32, bool)| -> Result<_> {
        let mut matches = crate::anim::items(package).filter(|(n, _)| *n == name);
        let (_, at) = matches.next().context("original boarder pose missing")?;
        ensure!(matches.next().is_none() && crate::anim::controller_clip_binds(package, at, skel)?,
            "UC1 boarder clip must bind its exact rig");
        let clip = crate::anim::decode(package, at, name, skel.animated)?;
        ensure!((clip.frames, clip.phase_frames, clip.fps, clip.additive) == expected
            && !clip.looping && clip.unsupported.is_empty(), "UC1 boarder clip signature");
        Ok((clip, crate::anim::duration(package, at)?))
    };
    let ((base, base_seconds), (aim, aim_seconds)) =
        (read(BASE, (151,150,15.,false))?, read(AIM, (150,149,30.,true))?);
    let phase = spec.exit.phases(|field| spec.fields.iter().position(|f| *f == field)
        .map_or(f32::NAN, |i| spec.values[i]), aim.phase_frames as f32)
        .context("original UC1 boarder phase selectors")?;
    let birth_aim = compose_birth_aim(skel, &base, &aim, phase.map(|p| p * aim_seconds))?;
    // The scene accepts four layers. Three fixed, original birth strips
    // compose into one joint-local track before fading their base; changing
    // the global layer limit or discarding a strip is not needed.
    let glb = crate::scene::animation_library(&crate::scene::Rig {
        skeleton: skel, clips: &[base, birth_aim],
    }).to_glb()?;
    ensure!(glb.len() <= MODEL_LIMIT, "UC1 boarder stance animation library too large");
    session.next_model += 1;
    let path = host.upload_model(vm.client, 0x4e44_0000 + session.next_model, &glb)?;
    let pose_model = crysirror_asset::pbr::load_geometry(&glb,
        |_| anyhow::bail!("external asset in UC1 boarder animation bank"))?;
    let bank = PoseBank { asset: path.relative().into(), base_seconds, pose_model: Arc::new(pose_model) };
    session.uc1_boarder_banks.insert(art.clone(), bank.clone());
    Ok(bank)
}

/// Retain the native order of the three static strips. The compact
/// translation is in the base joint's frame; where an intervening rotation
/// is applied before a later translation, the base scale must be uniform.
fn compose_birth_aim(skel: &crate::skeleton::Skeleton, base: &crate::anim::Clip,
    aim: &crate::anim::Clip, seconds: [f32; 3]) -> Result<crate::anim::Clip>
{
    use glam::{Quat, Vec3};
    let keys = seconds.map(|t| (t * aim.fps).round() as usize);
    ensure!(keys == [0, 6, 2] && seconds.into_iter().zip(keys)
        .all(|(t, k)| t.is_finite() && (t * aim.fps - k as f32).abs() < 1e-5 && k < aim.frames),
        "unverified UC1 boarder birth aim keys {keys:?}");
    let mut joints = Vec::with_capacity(aim.joints.len());
    let uniform = |s: Vec3| (s.max_element() - s.min_element()).abs() <= 1e-7;
    for (index, row) in aim.joints.iter().enumerate() {
        let (mut t, mut q, mut s) = (Vec3::ZERO, Quat::IDENTITY, Vec3::ONE);
        for key in keys {
            let d = row.translation.as_ref().map_or(Some(Vec3::ZERO), |v| v.get(key).copied())
                .context("UC1 aim translation key")?;
            let r = row.rotation.as_ref().map_or(Some(Quat::IDENTITY), |v| v.get(key).copied())
                .context("UC1 aim rotation key")?;
            let c = row.scale.as_ref().map_or(Some(Vec3::ONE), |v| v.get(key).copied())
                .context("UC1 aim scale key")?;
            if d != Vec3::ZERO && q != Quat::IDENTITY {
                ensure!(skel.rest.get(index).is_some_and(|x| uniform(x.2))
                    && base.joints.get(index).and_then(|v| v.scale.as_ref()).is_none_or(|v| v.iter().copied().all(uniform)),
                    "UC1 birth aim needs live nonuniform base-scale composition on joint {index}");
            }
            t += q * (s * d);
            q = (q * r).normalize();
            s *= c;
        }
        joints.push(crate::anim::JointTrack {
            translation: row.translation.is_some().then_some(vec![t]),
            rotation: row.rotation.is_some().then_some(vec![q]),
            scale: row.scale.is_some().then_some(vec![s]),
        });
    }
    let mut combined = aim.clone();
    combined.name = BIRTH_AIM.into();
    combined.frames = 1;
    combined.phase_frames = 0;
    combined.phase_per_frame = 1.;
    combined.joints = joints;
    combined.scalars.clear();
    combined.align.clear();
    combined.ap_reference.clear();
    combined.ankles = Vec::new().into();
    combined.root_speed = 0.;
    Ok(combined)
}

fn current_owner(stage: &Stage, actor: u32, spec: &Prepared) -> Option<(u64, u32)> {
    let generation = stage.binding_generation(actor);
    let [entity] = stage.entities.get(&actor)?.as_slice() else { return None; };
    if !stage.object_navigation.owns(actor, *entity)
        || !stage.visible.contains(&actor) || stage.npc_dead.contains(&actor)
        || stage.uc1_npc_entry_clips.get(&actor) != Some(&spec.entry)
    { return None; }
    match spec.bank {
        crate::uc1_npc::DIVE_SWIMMER_BANK => {
            (stage.uc1_swimmer_live.get(&actor) == Some(&(generation, *entity))
                && stage.uc1_verified_swimmer(actor) == Some(*entity)).then_some((generation, *entity))
        }
        crate::uc1_npc::JUNGLE_JUMPER_BANK => {
            let record = stage.spawners.get(&actor)?;
            let entry = StockNpcEntry::of_spawner("jungle-a-1-ingame", record)?;
            (sid(entry.clip) == spec.entry).then_some((generation, *entity))
        }
        _ => None,
    }
}

fn owns(stage: &Stage, actor: u32, owner: (u64, u32)) -> bool {
    stage.uc1_boarder_ready.get(&actor).and_then(|spec| current_owner(stage, actor, spec)) == Some(owner)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OrdinaryObserver {
    pub(super) who: crate::uc1_npc::SightOwner,
    pub(super) eye: glam::Vec3,
    pub(super) eye_frame: glam::Mat4,
    pub(super) right_shoulder: glam::Vec3,
}

/// Stock eye and right-shoulder sockets from the same live ProcessNpc
/// pose. 3DBDE0 -> 3BCB00 reads the headb eye; the ordinary locator
/// constructor 3B0E64..3B1098 -> 478D0 adds 7cm in local +Z and
/// rotates +90° about X. 3C73D0 -> 3BCAD0 reads a different shoulder.
pub(super) fn ordinary_sight_pose(session:&Session,actor:u32)
    -> Result<Option<OrdinaryObserver>>
{
    if actor!=sid("pirate-47") && actor!=sid("pirate-48") {return Ok(None);}
    let stage=&session.stage;
    let Some(pose)=stage.uc1_boarder_live.get(&actor).filter(|pose|
        owns(stage,actor,pose.owner) && stage.visible.contains(&actor)
            && !stage.animations.contains_key(&actor))
    else {return Ok(None);};
    let elapsed=pose.elapsed(stage.now);
    if elapsed<pose.blend {return Ok(None);}
    let Some(world)=stage.poses.get(&actor).copied() else {return Ok(None);};
    let who=crate::uc1_npc::SightOwner{entity:pose.owner.1,generation:pose.owner.0};
    pose.bank.with_pose(elapsed,world,|frame|{
        let h=f32::from_bits(0x3f35_04f3);
        let local_eye=glam::Mat4::from_rotation_translation(glam::Quat::from_xyzw(h,0.,0.,h),
            glam::Vec3::Z*f32::from_bits(0x3d8f_5c29));
        let Some(eye_frame)=frame("headb").map(|m|m*local_eye).filter(|m|m.is_finite())
        else {return Ok(None);};
        let eye=eye_frame.w_axis.truncate();
        // 3B1E60/84 uses the direct locator registration, not
        // the nearby head and neck's translated capsule mounts.
        let Some((joint,local))=crate::uc1_capsule::stock_target_mount(0x3411_880a)
        else {return Ok(None);};
        let Some(right_shoulder)=frame(joint).map(|m|(m*local).w_axis.truncate()).filter(|p|p.is_finite())
        else {return Ok(None);};
        Ok(Some(OrdinaryObserver{who,eye,eye_frame,right_shoulder}))
    })
}

pub(super) fn ordinary_sight_eye(session:&Session,actor:u32)
    -> Result<Option<(crate::uc1_npc::SightOwner,glam::Vec3)>>
{
    Ok(ordinary_sight_pose(session,actor)?.map(|observer|(observer.who,observer.eye)))
}

/// Original OldPlayer 2B28B0 and ProcessNpc 3CF078 register through
/// the same 3DB590 census; its 408AA0 receiver seeds a weak target row
/// with slot -1 and visibility clear. Initially retain only the exact
/// two ordinary Jungle actors. Do not mistake explicit combat births
/// for ordinary registration or dispatch a ray from a missing owner.
pub(super) fn refresh_ordinary_sight_registry(stage:&mut Stage) {
    use crate::uc1_npc::{OrdinarySight,SightOwner};
    let hero=stage.current_player_component().filter(|p|
        stage.level_spawned(sid("jungle-a-1")) &&
        (p.spawner==sid("continue-player-statue-1") ||
            p.spawner==sid("continue-player-ja1-post-traversal-1")))
        .map(|p| SightOwner{entity:p.entity,generation:p.generation});
    for actor in [sid("pirate-47"),sid("pirate-48")] {
        let pair=hero.and_then(|target|{
            if !stage.uc1_npc_control_ready(actor) || !stage.visible.contains(&actor) {return None;}
            let prepared=stage.uc1_boarder_ready.get(&actor)?;
            let (generation,entity)=current_owner(stage,actor,prepared)?;
            Some((SightOwner{entity,generation},target))
        });
        let Some(npc)=stage.uc1_npc_controls.get_mut(&actor) else {continue;};
        npc.ordinary_sight=match pair.filter(|_| !npc.requested_combat_birth && npc.ordinary_vision.is_some()) {
            Some((observer,target)) if npc.ordinary_sight.as_ref().is_some_and(|row|row.owns_pair(observer,target))
                => npc.ordinary_sight,
            Some((observer,target))=>OrdinarySight::new(observer,target),
            None=>None,
        };
    }
}

/// Narrow CPU reconstruction of BCAS20024 PickSpot row 0 for the
/// mounted A1 neutral player. 2C0D94..DC8 installs targChest as a
/// zero-offset child of the real spined joint; 1C9764/70 publishes
/// that translation. Never manufacture the distinct Focusable +32.
#[allow(dead_code)] // audited mounted source before the real D12 scheduler is connected
pub(super) fn ordinary_player_neutral_target_spot(
    session: &Session, owner: LevelSpawnPlayer,
    animation: &crysirror_scene::components::AnimationState,
    world: glam::Mat4,
) -> Result<Option<(crate::uc1_npc::SightOwner, glam::Vec3)>> {
    use crysirror_asset::anim::{global_pose, local_pose_with_joint_deltas, PoseLayer};
    let Some(neutral)=session.uc1_neutral_idle.as_ref() else{return Ok(None)};
    let Some(Some((skeleton,clips)))=session.player_rig.as_ref() else{return Ok(None)};
    let Some(bank)=session.rig_libraries.get("Player") else{return Ok(None)};
    let Some(origin)=session.stage.uc1_neutral_graph_origin() else{return Ok(None)};
    let stock_continue=owner.spawner==sid("continue-player-ja1-post-traversal-1")
        || (owner.spawner==sid("continue-player-statue-1")
            && session.plan.as_ref().is_some_and(|p|matches!((p.level.as_str(),p.name.as_str()),
                ("jungle-a-0","introduction")|("jungle-a-1","encounter-control"))));
    if session.stage.current_player_component()!=Some(owner)
        || !stock_continue
        || origin.selector!=neutral.selector
        || animation.machine.is_some() || animation.follow.is_some() || animation.montage.is_some()
        || !animation.nodes.is_empty() || !world.is_finite()
    {return Ok(None);}
    let [base,delta]=animation.layers.as_slice() else{return Ok(None)};
    if base.source.as_ref()!=Some(bank) || delta.source.as_ref()!=Some(bank)
        || base.clip!=neutral.base || delta.clip!=neutral.delta || !base.looping
        || base.additive || base.joint_delta || !delta.additive || !delta.joint_delta
        || base.weight!=1. || delta.weight!=neutral.overlay_weight
        || base.target_weight!=base.weight || delta.target_weight!=delta.weight
        || base.crossfade_to.is_some() || delta.crossfade_to.is_some()
        || base.joint_delta_mix.is_some() || delta.joint_delta_mix.is_some()
        || !base.time.is_finite() || !delta.time.is_finite()
    {return Ok(None);}
    let mut joint = skeleton.names.iter().enumerate().filter(|(_,name)| name.as_str()=="spined");
    let Some((spined,_))=joint.next().filter(|_|joint.next().is_none()) else{return Ok(None)};
    let mut keep=vec![false;skeleton.names.len()];
    let mut j=Some(spined);
    while let Some(i)=j {
        if keep[i] {return Ok(None);}
        keep[i]=true;
        j=skeleton.parents[i];
    }
    let mounted=clips.iter().filter(|c|c.name==base.clip || c.name==delta.clip)
        .cloned().collect::<Vec<_>>();
    if mounted.len()!=2 {return Ok(None);}
    let doc=scene::tracked_animation_library(&scene::Rig{skeleton,clips:&mounted},Some(&keep));
    let model=crysirror_asset::pbr::load_pbr(&doc.to_glb()?, |_|anyhow::bail!("external source on UC1 sight rig"))?;
    let Some(index)=model.nodes.iter().position(|node|node.name=="spined") else{return Ok(None)};
    let layer=|input:&crysirror_scene::components::AnimationLayer| {
        let clip=model.animations.iter().find(|c| c.name==input.clip)?;
        Some(PoseLayer{clip,time:input.time,weight:input.weight,looping:input.looping,
            layer:input.blend_layer,additive:input.additive})
    };
    let Some(layers)=layer(base).zip(layer(delta)).map(|(a,b)|[a,b]) else{return Ok(None)};
    let locals=local_pose_with_joint_deltas(&model,&layers,&[1]);
    let globals=global_pose(&model,&locals);
    let Some(joint)=globals.get(index) else{return Ok(None)};
    let point=(world * *joint).w_axis.truncate();
    Ok(point.is_finite().then_some((crate::uc1_npc::SightOwner{
        entity:owner.entity,generation:owner.generation,
    },point)))
}

pub(super) fn arrivals(stage: &Stage) -> Vec<(u32, Edge)> {
    // Read the actual loaded entry before script_animations retires it.
    stage.uc1_boarder_ready.iter().filter_map(|(&actor, spec)| {
        let owner = current_owner(stage, actor, spec)?;
        let active = stage.animations.get(&actor)?;
        let end = active.duration?;
        (active.clip == spec.entry && !active.failed && !active.looping
            && active.speed == 1. && end > 0.
            && active.crossed_end(active.elapsed(stage.now), end)).then_some(())?;
        Some((actor, Edge { owner, outgoing: active.source.clone()?, end }))
    }).collect()
}

pub(super) fn publish(vm: &NaughtyDogVm, host: &mut dyn HostServices, session: &mut Session,
    edges: Vec<(u32, Edge)>, world: &mut Vec<serde_json::Value>)
{
    if edges.is_empty() && session.stage.uc1_boarder_live.is_empty() { return; }
    let mut live = std::mem::take(&mut session.stage.uc1_boarder_live);
    live.retain(|&actor, pose| owns(&session.stage, actor, pose.owner)
        && !session.stage.animations.contains_key(&actor));
    for (actor, edge) in edges {
        if !owns(&session.stage, actor, edge.owner) || session.stage.animations.contains_key(&actor) {
            continue;
        }
        let Some(spec) = session.stage.uc1_boarder_ready.get(&actor).cloned() else { continue };
        let Some(rig) = session.entity_rigs.get(&edge.owner.1).cloned() else { continue };
        let activate = (|| -> Result<Live> {
            let bank = bank(vm, host, session, &rig, &spec)?;
            Ok(Live { owner: edge.owner, outgoing: edge.outgoing, end: edge.end,
                start: session.stage.now, blend: spec.exit.blend_seconds, bank, held_pose_published: false })
        })();
        match activate {
            Ok(pose) => { live.insert(actor, pose); }
            Err(e) => session.stage.log(format!("UC1 boarder arrival {actor:08x}: {e:#}")),
        }
    }
    for pose in live.values_mut() {
        // The fixed-offset tree has no time-dependent output after its
        // non-looping base reaches the last key.
        if pose.held_pose_published { continue; }
        let elapsed = pose.elapsed(session.stage.now);
        let gain = (elapsed / pose.blend).clamp(0., 1.);
        let mut layers = Vec::with_capacity(3);
        if gain < 1. {
            layers.push(json!({"clip":pose.outgoing.1,"source":pose.outgoing.0,
                "time":pose.end,"speed":0.,"looping":false,"weight":1.-gain,"target_weight":1.-gain}));
        }
        if gain > 0. {
            layers.push(json!({"clip":BASE,"source":pose.bank.asset,
                "time":elapsed.min(pose.bank.base_seconds),"speed":0.,"looping":false,"weight":gain,"target_weight":gain}));
            layers.push(json!({"clip":BIRTH_AIM,"source":pose.bank.asset,"time":0.,"speed":0.,
                "looping":false,"weight":gain,"target_weight":gain,
                "additive":true,"joint_delta":true}));
        }
        world.push(json!({"op":"set_animation","id":pose.owner.1,"animation":{"layers":layers}}));
        pose.held_pose_published = gain == 1. && elapsed >= pose.bank.base_seconds;
    }
    session.stage.uc1_boarder_live = live;
}

#[cfg(test)]
pub(super) fn verify_stock_subtree(
    bank: &crate::mesh::Loaded,
    skel: &crate::skeleton::Skeleton,
    jump: crate::anim::Clip,
) -> Result<()> {
    use crysirror_asset::anim::{PoseLayer, local_pose_with_joint_deltas};
    let open = |name| -> Result<_> {
        let (_, at) = crate::anim::items(bank).find(|(n, _)| *n == name)
            .context("stock boarder transition fixture")?;
        crate::anim::decode(bank, at, name, skel.animated)
    };
    let phases = [0., 0.2, 2./30.];
    let base = open(BASE)?;
    let aim = open(AIM)?;
    let combined = compose_birth_aim(skel, &base, &aim, phases)?;
    let clips = &[jump, base, aim, combined];
    let doc = crate::scene::animation_library(&crate::scene::Rig { skeleton: skel, clips });
    let model = crysirror_asset::pbr::load_geometry(&doc.to_glb()?, |_| anyhow::bail!("expected internal stock clips"))?;
    let find = |name: &str| model.animations.iter().find(|c| c.name == name)
        .context("published stock pose clip");
    let old = find(&clips[0].name)?;
    let base = find(BASE)?;
    let aim = find(AIM)?;
    let combined = find(BIRTH_AIM)?;
    let layer = |clip, time, weight, additive| PoseLayer { clip, time, weight, additive, looping:false, layer:0 };
    for gain in [0.01, 0.25, 0.5, 0.75, 1.] {
        for t in [0., 0.13, 2.1, 6.71, 10.] {
            let prior = [layer(old, old.duration, 1.-gain, false), layer(base, t, gain, false)];
            let stock = [prior[0].clone(), prior[1].clone(), layer(aim, phases[0], gain, true),
                layer(aim, phases[1], gain, true), layer(aim, phases[2], gain, true)];
            let compact = [prior[0].clone(), prior[1].clone(), layer(combined, 0., gain, true)];
            let reference = local_pose_with_joint_deltas(&model, &stock, &[2, 3, 4]);
            let reduced = local_pose_with_joint_deltas(&model, &compact, &[2]);
            for (a, b) in reference.iter().zip(&reduced) {
                ensure!(a.translation.abs_diff_eq(b.translation, 2e-5)
                    && a.scale.abs_diff_eq(b.scale, 2e-5)
                    && a.rotation.dot(b.rotation).abs() > 1.-2e-6,
                    "stock arrival compact pose differs at blend {gain} / {t}s");
            }
        }
    }
    Ok(())
}

/// The actual endpoint and ray are derived from the loaded retail animation
/// layers, not from a hit supplied by a script or the test scene's artwork.
#[cfg(test)]
pub(super) fn verify_stock_arrival_contact(bank: &crate::mesh::Loaded, skel: &crate::skeleton::Skeleton,
    rows: &[crate::uc1_capsule::Capsule]) -> Result<()>
{
    use glam::{Mat4, Quat, Vec3};
    let open = |name| -> Result<_> {
        let (_, at) = crate::anim::items(bank).find(|(n, _)| *n == name).context("stock boarder bank")?;
        Ok((crate::anim::decode(bank, at, name, skel.animated)?, crate::anim::duration(bank, at)?))
    };
    let (base, base_seconds) = open(BASE)?;
    let (aim, _) = open(AIM)?;
    let compact = compose_birth_aim(skel, &base, &aim, [0., 0.2, 2./30.])?;
    let glb = crate::scene::animation_library(&crate::scene::Rig { skeleton:skel, clips:&[base, compact] }).to_glb()?;
    let pose = PoseBank { asset: String::new(), base_seconds,
        pose_model: Arc::new(crysirror_asset::pbr::load_geometry(&glb, |_| anyhow::bail!("external stock clip"))?) };
    let world = Mat4::from_rotation_translation(Quat::from_rotation_y(0.71), Vec3::new(5., -1., 8.));
    let head = rows.first().context("stock head capsule")?;
    let (bone, offset) = crate::uc1_capsule::stock_target_mount(head.target).context("stock head target mount")?;
    let index = pose.pose_model.nodes.iter().position(|node| node.name == bone).context("head bone index")?;
    for time in [0.28, 2.1, 6.71, base_seconds] {
        let globals = pose.posed_globals(time).context("rendered arrival sample")?;
        let (a,b) = head.endpoints(world * globals[index] * offset).context("retail head endpoints")?;
        let center = (a+b)*0.5;
        let origin = center + Vec3::Z*2.;
        let contact = pose.cast(rows,time,world,origin,-Vec3::Z,3.)?.context("stock arrival capsule surface")?;
        ensure!(contact.row < rows.len() && contact.surface.distance > 0. && contact.surface.distance < 2.,
            "invalid stock posed contact");
        ensure!(pose.cast(rows,time,world,origin,-Vec3::Z,contact.surface.distance * 0.5)?.is_none(),
            "an earlier obstruction must cap the stock posed query");
    }
    Ok(())
}
