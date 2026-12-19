// SPDX-License-Identifier: MPL-2.0
//! UC1 A/B/C/D/E/F-boat initial occupant presentation. 0x419a68 resolves the
//! resident hull's heading frame. 0x419af4 switches on crew-var and
//! 0x419ef8/0x419f18 enter the matching zero-fade animation state.
//! These render children are not NPC process, health, or IGC handles.
use super::*;
use glam::{EulerRot, Mat4, Quat, Vec3};

/// Verified part of the separate original occupant factory. The A/B
/// factory writes four 12-byte weak passenger slots after two separate
/// driver/gunner slots (1b7570..1b75f0), then installs the receiver.
/// These are gameplay lifetime/vitality records, not mesh instances.
#[derive(Clone, Copy)]
pub(super) struct NativeSeats([Option<SeatPreset>; 4]);

#[derive(Clone, Copy)]
struct SeatPreset {
    name: u32,
    profile: crate::uc1_npc::NativeBirth,
    can_die: bool,
}

impl NativeSeats {
    pub(super) fn read(game: &Game, owner: &SpawnerRecord) -> Result<Option<Self>> {
        use crate::uc1_state_object::CrewSlot;
        if owner.process_type != 0x2aa0_e693 || owner.art_group.as_deref() != Some("pirate-boat")
            || !matches!(owner.name.as_str(), "pirate-boat-a-1" | "pirate-boat-b-1" | "pirate-boat-a-2") {
            return Ok(None);
        }
        let Some(def) = game.uc1_state_object(owner).filter(|r| r.id == sid("*so-pirate-boat-new-attack*"))
            else { return Ok(None) };
        let mut slots = [None; 4];
        for occupant in def.crew(owner)? {
            let CrewSlot::Passenger(i) = occupant.slot else { continue; };
            let (Some(name), Some(archetype), Some(outfit)) = (occupant.name, occupant.archetype, occupant.mesh)
                else { return Ok(None); };
            let Some(profile) = game.uc1_archetype(sid(archetype)).filter(|p| p.has_model(outfit))
                else { return Ok(None); };
            if occupant.schema != "pirate" || occupant.attach != Some("heading") || name.is_empty()
                || slots[i as usize].is_some() {
                return Ok(None);
            }
            let can_die = match occupant.invincible {
                None | Some("false") => true,
                Some("true") => false,
                _ => return Ok(None),
            };
            slots[i as usize] = Some(SeatPreset { name: sid(name), profile: profile.native_birth(), can_die });
        }
        Ok((slots.iter().flatten().count() == 2).then_some(Self(slots)))
    }
}

#[derive(Clone, Copy)]
struct LivePassenger {
    name: u32,
    vitality: crate::uc1_npc::Vitality,
}

/// Each native weak passenger handle belongs to a specific hull
/// incarnation and occupied seat, not the reusable crew script name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PassengerReceiver {
    pub(super) hull: u32,
    owner: (u32, u64),
    slot: u8,
    pub(super) member: u32,
}

pub(super) struct LiveSeats {
    owner: (u32, u64),
    passengers: [Option<LivePassenger>; 4],
}

impl LiveSeats {
    pub(super) fn new(template: NativeSeats, entity: u32, generation: u64) -> Self {
        let passengers = template.0.map(|row| row.map(|row| {
            let mut vitality = crate::uc1_npc::Vitality::born(row.profile.vitality);
            vitality.can_die = row.can_die;
            LivePassenger { name: row.name, vitality }
        }));
        Self { owner: (entity, generation), passengers }
    }

    fn owner_is_current(&self, stage: &Stage, hull: u32) -> bool {
        let (entity, generation) = self.owner;
        stage.binding_generation(hull) == generation && stage.object_navigation.owns(hull, entity)
    }

    #[allow(dead_code)] // awaits the original posed-contact producer
    pub(super) fn receiver(&self, stage: &Stage, hull: u32, slot: u8) -> Option<PassengerReceiver> {
        if !self.owner_is_current(stage, hull) {
            return None;
        }
        let passenger = self.passengers.get(usize::from(slot)).copied().flatten()?;
        (passenger.vitality.current > 0.).then_some(PassengerReceiver {
            hull, owner: self.owner, slot, member: passenger.name,
        })
    }

    #[allow(dead_code)] // awaits the original posed-contact producer
    pub(super) fn receive_resolved_damage(&mut self, receiver: PassengerReceiver, amount: f32, tick: u64)
        -> Option<crate::uc1_npc::DamageState>
    {
        use crate::uc1_npc::DamageState;
        if receiver.owner != self.owner || !amount.is_finite() || amount < 0. {
            return None;
        }
        let passenger = self.passengers.get_mut(usize::from(receiver.slot))?.as_mut()?;
        if passenger.name != receiver.member || passenger.vitality.current <= 0. {
            return None;
        }
        let defeated = passenger.vitality.apply_resolved_damage(amount, tick);
        Some(if defeated { DamageState::Defeated } else { DamageState::Survived })
    }

    pub(super) fn reply(&self, stage: &Stage, hull: u32) -> Option<crate::uc1_encounter::CrewReply> {
        if !self.owner_is_current(stage, hull) {
            return None;
        }
        // Same four entries and bit as 1bbde0/1bc8e8/1bc92c/1bc8a8.
        // Missing controller support is handled before creation; slots 2
        // and 3 are empty only because the verified original profile says so.
        Some(crate::uc1_encounter::CrewReply::Slots(self.passengers.map(|row|
            row.map(|member| (u32::from(member.vitality.current <= 0.)) << 31))))
    }

    pub(super) fn summary(&self) -> [Option<(u32, f32, bool)>; 4] {
        self.passengers.map(|row| row.map(|member|
            (member.name, member.vitality.current, member.vitality.can_die)))
    }
}

pub(super) struct Draw {
    entity: u32,
    source: String,
    intro: Pose,
    rise: Option<Pose>,
    auto_entry: bool,
    director: Option<D1Director>,
    gunner_departure: Option<D1Departure>,
    boarding: bool,
    depart_at: Option<Mat4>,
    cover: Option<Pose>,
    born: Option<f64>,
    shown: bool,
    requested: Option<f64>,
    rising: Option<f64>,
    covered: Option<f64>,
    contact: Option<PassengerContact>,
}

/// A named mounted passenger's pose on the currently published hull
/// frame. This uses the same skeletal tracks as its visible submission;
/// it does not treat a hull mesh or an approximate seat point as an NPC.
struct PassengerContact {
    slot: u8,
    member: u32,
    outfit: String,
    model: Arc<crysirror_asset::pbr::PbrModel>,
    // Bound at publication only, after the real hull and pose are live.
    frame: Option<PassengerFrame>,
}

struct PassengerFrame {
    owner: (u32, u64),
    at: f64,
    root: Mat4,
    clip: String,
    time: f32,
    looping: bool,
    overlays: Vec<(crate::uc1_anim::PoseLayer, f32)>,
}

/// Contact only. A hit has not been chosen against other actors, the
/// obstructing geometry, or a particular player discharge until caller
/// resolves that separately.
#[allow(dead_code)]
pub(super) fn cast_current_passenger(stage: &Stage, receiver: PassengerReceiver,
    origin: Vec3, direction: Vec3, limit: f32) -> Result<Option<crate::uc1_capsule::PosedContact>>
{
    with_current_passenger_pose(stage, receiver, |rows,frame|
        crate::uc1_capsule::cast_posed(rows,origin,direction,limit,frame))
}

pub(super) fn passenger_correction_overlap(stage:&Stage, receiver:PassengerReceiver,
    start:Vec3, delta:Vec3) -> Result<bool>
{
    with_current_passenger_pose(stage,receiver,|rows,frame|
        crate::uc1_capsule::overlaps_aim_correction(rows,start,delta,frame))
}

/// Negative coverage only for the two stock player steering spheres.
pub(super) fn current_passenger_clears_steering_sphere(stage:&Stage,receiver:PassengerReceiver,
    physics_sample:f64,start:Vec3,delta:Vec3) -> Result<bool>
{
    current_passenger_clears_native_sphere(stage,receiver,physics_sample,start,delta,0.2)
}

/// Independent geometry exclusion; caller owns the original native
/// operation, query radius and current accepted stage tick.
pub(super) fn current_passenger_clears_native_sphere(stage:&Stage,receiver:PassengerReceiver,
    physics_sample:f64,start:Vec3,delta:Vec3,radius:f32) -> Result<bool>
{
    with_passenger_pose_at(stage,receiver,physics_sample,|rows,frame|{
        ensure!(!rows.is_empty(),"no original UC1 passenger target shapes");
        crate::uc1_capsule::clears_posed_capsule_envelopes_for_sphere(rows,start,delta,radius,frame)
    })
}

pub(super) fn current_passenger_clears_world_914(stage:&Stage,receiver:PassengerReceiver,
    physics_sample:f64,start:Vec3,delta:Vec3,radius:f32)->Result<bool>
{
    with_passenger_pose_at(stage,receiver,physics_sample,|rows,frame|{
        ensure!(!rows.is_empty(),"no original UC1 passenger world-motion targets");
        crate::uc1_capsule::clears_posed_capsules_for_world_914(rows,start,delta,radius,frame)
    })
}

fn with_current_passenger_pose<T>(stage:&Stage,receiver:PassengerReceiver,
    query:impl FnOnce(&[crate::uc1_capsule::Capsule],&dyn Fn(&str)->Option<Mat4>)->Result<T>) -> Result<T>
{
    with_passenger_pose_at(stage,receiver,stage.now,query)
}

fn with_passenger_pose_at<T>(stage:&Stage,receiver:PassengerReceiver,physics_sample:f64,
    query:impl FnOnce(&[crate::uc1_capsule::Capsule],&dyn Fn(&str)->Option<Mat4>)->Result<T>) -> Result<T>
{
    use crysirror_asset::anim::{PoseLayer, global_pose, local_pose_with_joint_deltas};
    ensure!(stage.uc1_passenger_receiver(receiver.hull, receiver.slot) == Some(receiver)
        && stage.visible.contains(&receiver.hull), "stale/hidden UC1 passenger");
    let mut matches = stage.uc1_crew_draws.get(&receiver.hull).into_iter().flatten()
        .filter(|draw| draw.shown)
        .filter_map(|draw| draw.contact.as_ref())
        .filter(|contact| (contact.slot, contact.member) == (receiver.slot, receiver.member));
    let source = matches.next().context("unbound UC1 passenger pose")?;
    ensure!(matches.next().is_none(), "ambiguous UC1 passenger draw");
    let pose = source.frame.as_ref().filter(|pose| pose.owner == receiver.owner && pose.at == physics_sample)
        .context("unpublished UC1 passenger pose for this hull tick")?;
    let find = |name: &str| {
        let mut matches = source.model.animations.iter().filter(|clip| clip.name == name);
        let clip = matches.next()?;
        matches.next().is_none().then_some(clip)
    };
    let mut layers = Vec::with_capacity(1 + pose.overlays.len());
    layers.push(PoseLayer { clip: find(&pose.clip).context("live UC1 passenger animation")?,
        time: pose.time, weight: 1., looping: pose.looping, layer: 0, additive: false });
    for (overlay, duration) in &pose.overlays {
        layers.push(PoseLayer { clip: find(&overlay.clip).context("live UC1 passenger additive strip")?,
            time: overlay.phase * duration, weight: overlay.blend,
            looping: false, layer: 0, additive: true });
    }
    let delta_indices: Vec<_> = (1..layers.len()).collect();
    let locals = local_pose_with_joint_deltas(&source.model, &layers, &delta_indices);
    let globals = global_pose(&source.model, &locals);
    let (_, rows) = stage.uc1_capsules.as_ref().and_then(|bank| bank.select(&source.outfit))
        .context("original UC1 passenger capsule rows")?;
    query(rows, &|joint| {
        let mut matches = source.model.nodes.iter().enumerate().filter(|(_, node)| node.name == joint);
        let (index, _) = matches.next()?;
        if matches.next().is_some() { return None; }
        Some(pose.root * *globals.get(index)?)
    })
}

/// 0x41b3ac stores the active commanded phase separately from the
/// jump flag; 0x41b5e4 captures the *hull body* locator, not heading.
struct D1Departure {
    pose: Pose,
    attack: bool,
    pending: bool,
    current: Option<(f64, Mat4)>,
}

impl D1Departure {
    fn advance(&mut self, now: f64, hull: Option<Mat4>) -> bool {
        if !now.is_finite() || !self.pending || self.current.is_some() { return false; }
        let Some(hull) = hull.filter(|m| m.is_finite()) else { return false; };
        self.current = Some((now, hull));
        self.pending = false;
        true
    }

    fn retire(&mut self) {
        self.attack = false;
        self.pending = false;
        self.current = None;
    }
}

/// The verified visual portion of the first D1 passenger command.
/// Native 4182b0 captures the 300-Hz clock; 4185e8 primes after
/// strictly more than 1 s, and 418724/418814 asks the actual animator
/// for reload-finished after strictly more than 2 s. 4187cc is a
/// separate NPC action and is not simulated by this draw controller.
struct D1Director {
    ready: Pose,
    attack: Pose,
    command: Option<u64>,
    primed: bool,
    ready_at: Option<f64>,
    attack_at: Option<f64>,
}

impl D1Director {
    fn advance(&mut self, now: f64, ready_pose: bool) -> bool {
        let Some(started) = self.command else { return false; };
        let ticks = ((now * 300.).round() as u64).saturating_sub(started);
        if !self.primed {
            self.primed = ticks > 300;
            return false;
        }
        if self.ready_at.is_none() && ready_pose && ticks > 600 {
            self.ready_at = Some(now);
            return true;
        }
        if let Some(start) = self.attack_at {
            if self.attack.finished(now - start) {
                self.attack_at = Some(now);
                return true;
            }
        } else if self.ready_at.is_some_and(|start| self.ready.finished(now - start)) {
            self.attack_at = Some(now);
            return true;
        }
        false
    }

    fn pose(&self) -> Option<(&Pose, f64)> {
        self.attack_at.map(|start| (&self.attack, start))
            .or_else(|| self.ready_at.map(|start| (&self.ready, start)))
    }

    fn retire(&mut self) {
        self.command = None;
        self.primed = false;
        self.ready_at = None;
        self.attack_at = None;
    }
}

#[test]
fn uc1_d1_director_visually_waits_for_its_live_command_and_both_native_thresholds() {
    let pose = |name: &str| Pose { clip: name.into(), overlays: Vec::new(), looping: false,
        fps: 15., phase_frames: 3, align: vec![(Vec3::ZERO, Quat::IDENTITY)],
        inverse_first_ap: Mat4::IDENTITY };
    let mut director = D1Director { ready: pose("reload-end"), attack: pose("attack"),
        command: None, primed: false, ready_at: None, attack_at: None };
    assert!(!director.advance(40., true));
    director.command = Some(900);
    assert!(!director.advance(4., true));
    assert!(!director.primed);
    assert!(!director.advance(4. + 1. / 300., true));
    assert!(director.primed);
    assert!(!director.advance(5., true));
    assert!(!director.advance(5. + 1. / 300., false));
    assert!(director.advance(5. + 2. / 300., true));
    assert_eq!(director.pose().map(|(pose, _)| pose.clip.as_str()), Some("reload-end"));
    assert!(director.advance(5.3, true));
    assert_eq!(director.pose().map(|(pose, _)| pose.clip.as_str()), Some("attack"));
    director.retire();
    assert!(director.pose().is_none());
    assert!(!director.advance(80., true), "a new incarnation has no inherited command");
}

/// One provenance-checked draw asset for every identical stock
/// outfit/variant in the task. Requests and clocks still belong to Draw.
#[derive(Clone)]
pub(super) struct Prepared {
    asset: VfsPath,
    intro: Pose,
    rise: Option<Pose>,
    boarding: bool,
    cover: Option<Pose>,
    contact_model: Option<Arc<crysirror_asset::pbr::PbrModel>>,
}

#[derive(Clone)]
struct Pose {
    clip: String,
    overlays: Vec<(crate::uc1_anim::PoseLayer, f32)>,
    looping: bool,
    fps: f32,
    phase_frames: usize,
    align: Vec<(Vec3, Quat)>,
    inverse_first_ap: Mat4,
}

fn frame((position, rotation): (Vec3, Quat)) -> Mat4 {
    Mat4::from_rotation_translation(rotation, position)
}

impl Pose {
    fn finished(&self, seconds: f64) -> bool {
        !self.looping && self.phase_frames > 0 && seconds * f64::from(self.fps) >= self.phase_frames as f64
    }

    fn placement(&self, hull_joint: Mat4, seconds: f32) -> Mat4 {
        let clock = seconds * self.fps;
        let phase = if self.looping && self.phase_frames != 0 {
            clock.rem_euclid(self.phase_frames as f32)
        } else { clock.max(0.) }.min((self.align.len() - 1) as f32);
        let i = phase.floor() as usize;
        let (p0, q0) = self.align[i];
        let (p1, q1) = self.align[(i + 1).min(self.align.len() - 1)];
        let weight = phase.fract();
        hull_joint * self.inverse_first_ap * frame((p0.lerp(p1, weight), q0.slerp(q1, weight)))
    }
}

fn completed_clip_successor(dc: &crate::dc::Dc, state: &crate::uc1_anim::State) -> Result<u32> {
    // 0x38fdb8 passes the current normalized phase to 0x38d858.
    // This gate accepts strictly the authored lower bound of 1.0 and
    // the current-state source, with no alternate predicate chain.
    let mut autos = state
        .transitions
        .iter()
        .filter(|edge| edge.request.id == sid("auto"));
    let auto = autos.next().context("original UC1 boat intro end")?;
    let condition = auto
        .condition
        .context("original UC1 clip-finished predicate")?;
    let arg = dc.mem.u32(condition)?;
    ensure!(
        autos.next().is_none()
            && auto.flags == 0x40
            && auto.params == [0, (-1f32).to_bits(), 0]
            && dc.mem.u32(condition + 4)? == 1
            && dc.mem.u32(condition + 8)? == 0
            && dc.mem.u32(arg - 4)? == 0x5af7_39bd
            && dc.mem.u32(arg)? == 2
            && dc.mem.u32(arg + 4)? == 1f32.to_bits()
            && dc.mem.u32(arg + 8)? == 0,
        "unsupported UC1 boat auto edge"
    );
    Ok(auto.target.id)
}

fn state_clips(
    graph: &crate::uc1_anim::Graph,
    dc: &crate::dc::Dc,
    variant: &str,
) -> Result<(String, String, Vec<crate::uc1_anim::PoseLayer>)> {
    let state = match variant {
        "crew-a-a" => 0x9feb_68c3, // 419ef8
        "crew-a-b" => 0x97f0_4dc9, // 419f18
        "crew-b-a" => 0xd5e0_22a0, // 419fc0
        "crew-b-b" => 0xddfb_07aa, // 419fe0
        _ => anyhow::bail!("unmapped UC1 boat crew variant"),
    };
    let mut states = graph.states_named(state);
    let row = states.next().context("UC1 boat initial crew state")?;
    ensure!(
        states.next().is_none() && row.root == crate::uc1_anim::RootKind::Clip,
        "UC1 boat startup state has no unique clip"
    );
    ensure!(
        dc.mem.u32(row.root_address + 4)? == row.clip_hint.id,
        "UC1 crew clip root/hint mismatch"
    );
    let mut triggers = row
        .transitions
        .iter()
        .filter(|edge| edge.request.id == sid("begin-attack"));
    let trigger = triggers.next().context("original crew rise transition")?;
    let argument = dc
        .mem
        .u32(trigger.condition.context("original crew rise predicate")?)?;
    ensure!(
        triggers.next().is_none()
            && trigger.flags == 0x40
            && dc.mem.u32(argument - 4)? == 0x5af7_39bd
            && dc.mem.bytes(argument, 12)? == [0; 12],
        "UC1 crew intro edge has unsupported conditions"
    );
    let mut targets = graph.states_named(trigger.target.id);
    let next = targets.next().context("original crew rise state")?;
    ensure!(
        targets.next().is_none()
            && next.root == crate::uc1_anim::RootKind::Clip
            && dc.mem.u32(next.root_address + 4)? == next.clip_hint.id,
        "UC1 crew rise clip root/hint mismatch"
    );
    let auto = completed_clip_successor(dc, next)?;
    let mut dest = graph.states_named(auto);
    let dest_state = dest.next().context("original UC1 boat intro successor")?;
    ensure!(dest.next().is_none(), "ambiguous UC1 boat intro successor");
    let cover = match (variant, dest_state.root, dest_state.name.name.as_str()) {
        ("crew-a-a", crate::uc1_anim::RootKind::Clip, "s_pirate_boat_a_gunman_a_cover_idle") => {
            ensure!(
                dc.mem.u32(dest_state.root_address + 4)? == dest_state.clip_hint.id
                    && completed_clip_successor(dc, dest_state)? == dest_state.name.id,
                "UC1 cover clip root or authored self-transition mismatch"
            );
            vec![crate::uc1_anim::PoseLayer { clip: dest_state.clip_hint.name.clone(),
                phase: 0., blend: 1., additive: false }]
        }
        // Original phase-complete self edge and full body/aim subtree.
        // Hit/idle2 events belong to the NPC controller, not this clock.
        ("crew-a-b", crate::uc1_anim::RootKind::Composite, "s_pirate_boat_a_gunman_b_idle1")
        | ("crew-b-a", crate::uc1_anim::RootKind::Composite, "s_pirate_boat_b_gunman_a_idle1")
        | ("crew-b-b", crate::uc1_anim::RootKind::Composite, "s_pirate_boat_b_gunman_b_idle1") => {
            ensure!(completed_clip_successor(dc, dest_state)? == dest_state.name.id,
                "UC1 crew composite idle must have its original self edge");
            crate::uc1_anim::boat_crew_idle_pose(dc, graph, dest_state)?
        }
        _ => anyhow::bail!("unmapped UC1 boat intro successor"),
    };
    Ok((
        row.clip_hint.name.clone(),
        next.clip_hint.name.clone(),
        cover,
    ))
}

/// The C/E/F diver controller selects a pair of idle states per boat
/// after resolving heading (0x419a68 -> 0x419b28..0x419b78). Like the A gunman's
/// cover idle, these clips restart via an authored end-of-phase edge.
fn boarding_clips(
    graph: &crate::uc1_anim::Graph,
    dc: &crate::dc::Dc,
    variant: &str,
) -> Result<(String, String)> {
    let (idle, jump) = match variant {
        "boarder-c-a" => (0xa0f0_aaeb, 0xbf2c_1976),
        "boarder-c-b" => (0x8d88_bd63, 0xb26f_3faf),
        "boarder-e-a" => (0x3401_11da, 0x9aad_df4c),
        "boarder-e-b" => (0x1979_0652, 0x97ee_f995),
        "boarder-f-a" => (0xfc19_4299, 0x886d_3c51),
        "boarder-f-b" => (0xd161_5511, 0x852e_1a88),
        _ => anyhow::bail!("unmapped UC1 diver variant"),
    };
    let mut rows = graph.states_named(idle);
    let row = rows.next().context("original UC1 diver idle")?;
    ensure!(
        rows.next().is_none() && row.root == crate::uc1_anim::RootKind::Clip
            && dc.mem.u32(row.root_address + 4)? == row.clip_hint.id
            && completed_clip_successor(dc, row)? == idle,
        "unsupported UC1 diver idle graph"
    );
    let mut jumps = row.transitions.iter().filter(|edge| edge.request.id == sid("jump"));
    let edge = jumps.next().context("original UC1 diver jump edge")?;
    let condition = edge.condition.context("original UC1 diver jump predicate")?;
    let arg = dc.mem.u32(condition)?;
    ensure!(
        jumps.next().is_none() && edge.target.id == jump && edge.flags == 0x40
            && edge.params == [0, (-1f32).to_bits(), 0] && dc.mem.u32(condition + 4)? == 1
            && dc.mem.u32(condition + 8)? == 0 && dc.mem.u32(arg - 4)? == 0x5af7_39bd
            && dc.mem.bytes(arg, 12)? == [0; 12],
        "unsupported UC1 diver jump graph"
    );
    let mut destination = graph.states_named(jump);
    let jump_state = destination.next().context("original UC1 diver jump")?;
    ensure!(
        destination.next().is_none() && jump_state.root == crate::uc1_anim::RootKind::Clip
            && jump_state.transitions.is_empty()
            && dc.mem.u32(jump_state.root_address + 4)? == jump_state.clip_hint.id,
        "unsupported UC1 diver jump playback"
    );
    Ok((row.clip_hint.name.clone(), jump_state.clip_hint.name.clone()))
}

fn certifies_begin_event(
    state: &crate::uc1_state_object::Definition,
    spawner: &SpawnerRecord,
) -> Result<bool> {
    let mut idle = state.states.iter().filter(|row| row.named(sid("idle")));
    let (Some(row), None) = (idle.next(), idle.next()) else {
        return Ok(false);
    };
    let mut attack = row
        .transitions
        .iter()
        .filter(|edge| edge.on(sid("attack-cmd")));
    let (Some(edge), None) = (attack.next(), attack.next()) else {
        return Ok(false);
    };
    let Some(target) = edge
        .properties
        .iter()
        .find(|p| p.id == sid("state") && p.value_flags == 0)
    else {
        return Ok(false);
    };
    let mut next = state.states.iter().filter(|row| row.named(target.value_id));
    let (Some(node), None) = (next.next(), next.next()) else {
        return Ok(false);
    };
    Ok(node.text(spawner, sid("crew-command"))? == Some("attack"))
}

fn cached_actor_bank(actors: &ArchiveMount, packages: &mut HashMap<String, Arc<crate::mesh::Loaded>>,
    name: &str) -> Result<Arc<crate::mesh::Loaded>>
{
    if let Some(package) = packages.get(name) { return Ok(Arc::clone(package)); }
    let file = actors.open(name)?;
    let package = Arc::new(crate::mesh::Loaded::read(file.as_ref(), PACKAGE_LIMIT)?);
    packages.insert(name.to_owned(), Arc::clone(&package));
    Ok(package)
}

/// D1's visible gunner uses its explicit original outfit and the
/// 0x419ed0 -- 0x419eec direct idle request. This binds only its body
/// and live pose graph: no NPC combat, hit, state-transition receipts,
/// launch logic or guessed presentation for the other crew member.
pub(super) fn prepare_d1_gunner(
    host: &mut dyn HostServices, client: ClientId, session: &mut Session,
    owner: &SpawnerRecord, world: &mut Vec<serde_json::Value>,
) -> Result<()> {
    use crate::uc1_state_object::CrewSlot;
    let actor = sid(&owner.name);
    if session.stage.uc1_crew_draws.contains_key(&actor) { return Ok(()); }
    let game = session.game.as_ref().context("UC1 D1 stock game")?;
    let definition = game.uc1_state_object(owner).context("UC1 D1 StateObject")?;
    ensure!(definition.dive_deck_attachment(owner)?.is_some(), "invalid D1 hull factory");
    let crew = definition.crew(owner)?;
    let [gunner, passenger] = crew.as_slice() else { anyhow::bail!("original D1 crew slot layout"); };
    let outfit = "pir-shotgun-1a";
    ensure!(gunner.slot == CrewSlot::Gunner && passenger.slot == CrewSlot::Passenger(0)
        && gunner.schema == "pirate" && gunner.name == Some("pirate-gunner-1")
        && gunner.attach == Some("heading") && gunner.variant.is_none() && gunner.mesh == Some(outfit)
        && gunner.archetype.is_some_and(|name| name == "pistol-grunt-dive-boat-attack-boat"
            && game.uc1_archetype(sid(name)).is_some_and(|role| role.has_model(outfit))),
        "uncertified UC1 D1 named gunner");
    let graph = crate::uc1_anim::Graph::read(&game.rt.dc, sid("anim-pirate-1p"))?;
    let state = graph.states_named(0x6722_d996).next().context("UC1 D1 gunner idle state")?;
    ensure!(completed_clip_successor(&game.rt.dc, state)? == state.name.id,
        "D1 neutral pose requires its original self-edge");
    let layers = crate::uc1_anim::boat_crew_idle_pose(&game.rt.dc, &graph, state)?;
    let bank = cached_actor_bank(&session.actors, &mut session.anim_packages, "pirate-base.pak")?;
    let asset_source = session.actors.open(&format!("{outfit}.pak"))?;
    let model = crate::mesh::Loaded::read(asset_source.as_ref(), PACKAGE_LIMIT)?;
    let skeleton = crate::skeleton::of_package(&model)?.context("D1 gunner has no original skeleton")?;
    let mut clips = layers.iter().map(|layer| {
        let (_, at) = crate::anim::items(&bank).find(|(name, _)| *name == layer.clip)
            .context("original D1 gunner clip")?;
        ensure!(crate::anim::controller_clip_binds(&bank, at, &skeleton)?, "D1 gunner clip bank");
        let clip = crate::anim::decode(&bank, at, &layer.clip, skeleton.animated)?;
        ensure!(clip.additive == layer.additive && clip.fps > 0. && clip.unsupported.is_empty(),
            "D1 gunner animation could not decode");
        Ok(clip)
    }).collect::<Result<Vec<_>>>()?;
    let body = clips.first().context("D1 gunner frame")?;
    ensure!(body.frames == 1 && body.align.len() == 1 && body.ap_reference.len() == 1
        && !body.looping, "unknown D1 neutral reference");
    let inverse_first_ap = (frame(body.align[0]) * frame(body.ap_reference[0])).inverse();
    ensure!(inverse_first_ap.is_finite(), "invalid D1 neutral AP");
    let intro = Pose { clip: body.name.clone(), overlays: layers.into_iter().skip(1).zip(clips.iter().skip(1))
        .map(|(layer, clip)| (layer, clip.phase_frames as f32 / clip.fps)).collect(),
        looping: false, fps: body.fps, phase_frames: body.phase_frames, align: body.align.clone(),
        inverse_first_ap };
    // The stock slot and idle pose remain valid if the separate departure
    // bank or its exact transition is missing; do not substitute another jump.
    let departure: Result<_> = (|| {
        ensure!(definition.d1_gunner_departs(owner)?, "invalid D1 StateObject departure edge");
        let mut matches = graph.states_named(0xd01f_3e23);
        let state = matches.next().context("D1 original departure state")?;
        let name = "pirate-boat-d-gunman-jumps-off-boat";
        ensure!(matches.next().is_none() && state.clip_hint.name == name
            && state.clip_hint.id == sid(name) && state.root == crate::uc1_anim::RootKind::Clip
            && game.rt.dc.mem.u32(state.root_address + 4)? == sid(name) && state.transitions.is_empty(),
            "D1 original departure controller");
        let bank_name = "pirate-anim-dive-boat";
        ensure!(session.all_levels.get("dive-boat").is_some_and(|level|
            level.actors.iter().any(|actor| actor == bank_name)), "D1 unmounted departure bank");
        let loaded = cached_actor_bank(&session.actors, &mut session.anim_packages, &format!("{bank_name}.pak"))?;
        let (_, at) = crate::anim::items(&loaded).find(|(clip, _)| *clip == name)
            .context("D1 original departure animation")?;
        ensure!(crate::anim::controller_clip_binds(&loaded, at, &skeleton)?, "D1 departure rig mismatch");
        let clip = crate::anim::decode(&loaded, at, name, skeleton.animated)?;
        ensure!(!clip.looping && !clip.additive && clip.frames == 38 && clip.fps == 15.
            && clip.unsupported.is_empty() && !clip.align.is_empty() && !clip.ap_reference.is_empty(),
            "D1 departure animation layout");
        let inverse_first_ap = (frame(clip.align[0]) * frame(clip.ap_reference[0])).inverse();
        ensure!(inverse_first_ap.is_finite(), "invalid D1 departure AP");
        let pose = Pose { clip: clip.name.clone(), overlays: Vec::new(), looping: false, fps: clip.fps,
            phase_frames: clip.phase_frames, align: clip.align.clone(), inverse_first_ap };
        clips.push(clip);
        Ok(D1Departure { pose, attack: false, pending: false, current: None })
    })();
    let gunner_departure = match departure {
        Ok(departure) => Some(departure),
        Err(error) => { session.stage.log(format!("UC1 D1 departure unavailable: {error:#}")); None }
    };
    let mut meshes = scene::meshes_of(&model, &model.directory)?;
    ensure!(meshes.iter().any(|mesh| mesh.skinned && mesh.fragments.iter().any(|f| !f.triangles.is_empty())),
        "UC1 D1 gunner requires its actual skinned art");
    scene::place_art_group(&mut meshes);
    let rig = scene::Rig { skeleton: &skeleton, clips: &clips };
    let document = scene::document_layers(outfit, (&meshes, asset_source.as_ref(), &model.directory),
        None, MAX_TEXTURE, None, Some(&rig))?;
    session.next_model += 1;
    let entity = 0x100 + session.next_model;
    let asset = host.upload_model(client, 0x4e44_0000 + session.next_model, &document.to_glb()?)?;
    world.push(json!({"op":"spawn", "entity":{"id":entity,
        "name":format!("{outfit}:{}:pirate-gunner-1", owner.name),
        "visible":false, "geometry":{"kind":"scene", "asset":asset.relative()}}}));
    session.stage.uc1_crew_draws.insert(actor, vec![Draw { entity, source: asset.relative().to_owned(),
        intro, rise: None, auto_entry: false, director: None, gunner_departure, cover: None, boarding: false, depart_at: None,
        born: None, shown: false, requested: None, rising: None, covered: None, contact: None }]);
    session.entities.push((entity, asset));
    Ok(())
}

/// Retail model selection (3b08a8): with the first group registered and
/// no explicit mesh, 3b0bb8..3b0bcc selects row 1 of the two-row
/// non-random descriptor. Row 0 is the base group, not the chosen mesh.
fn d1_passenger_art<'a>(
    profile: &'a crate::uc1_npc::Archetype, registered: impl Fn(&str) -> bool,
) -> Option<&'a str> {
    let [base, outfit] = profile.models.as_slice() else { return None; };
    (profile.name == "grenadier-grunt-dive-boat-attack-boat" && profile.model_flags == 0
        && base == "pirate-base" && outfit == "pir-gdr-1a"
        && registered(base) && registered(outfit)).then_some(outfit.as_str())
}

#[test]
#[ignore = "uses the owner-installed UC1 original NPC archetype table"]
fn uc1_d1_passenger_never_substitutes_the_base_outfit_or_random_variants() -> Result<()> {
    let disc = std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    let mut dc = crate::dc::Dc::default();
    let module = dc.load(sid("ai"), &std::fs::read(disc.join("dc1/ai.bin"))?)?.clone();
    let profiles = crate::uc1_npc::read(&module, &dc.mem)?;
    let profile = profiles.get(&sid("grenadier-grunt-dive-boat-attack-boat")).context("D1 original archetype")?;
    assert_eq!(d1_passenger_art(profile, |_| true), Some("pir-gdr-1a"));
    assert_eq!(d1_passenger_art(profile, |name| name == "pirate-base"), None);
    assert_eq!(d1_passenger_art(profile, |name| name == "pir-gdr-1a"), None);
    let mut alternate = profile.clone();
    alternate.model_flags = 0x0100_0000;
    assert_eq!(d1_passenger_art(&alternate, |_| true), None);
    Ok(())
}

pub(super) fn prepare_d1_passenger(
    host: &mut dyn HostServices, client: ClientId, session: &mut Session,
    owner: &SpawnerRecord, world: &mut Vec<serde_json::Value>,
) -> Result<()> {
    use crate::uc1_state_object::CrewSlot;
    let id = sid(&owner.name);
    let draws = session.stage.uc1_crew_draws.get(&id).context("live D1 draw assembly")?;
    if draws.iter().any(|draw| draw.auto_entry) { return Ok(()); }
    let game = session.game.as_ref().context("UC1 D1 stock game")?;
    let definition = game.uc1_state_object(owner).context("UC1 D1 StateObject")?;
    ensure!(definition.dive_deck_attachment(owner)?.is_some(), "invalid D1 hull factory");
    let members = definition.crew(owner)?;
    let member = members.iter().find(|member| member.slot == CrewSlot::Passenger(0))
        .context("original D1 passenger slot")?;
    ensure!(member.schema == "pirate" && member.name == Some("crew-d-a")
        && member.variant == Some("crew-d-a") && member.attach == Some("heading")
        && member.mesh.is_none(), "unverified D1 passenger factory record");
    let level = session.all_levels.get("dive-boat").context("D1 stock level actor list")?;
    let stock_outfit = "pir-gdr-1a";
    let asset_source = session.actors.open(&format!("{stock_outfit}.pak"))?;
    let model = crate::mesh::Loaded::read(asset_source.as_ref(), PACKAGE_LIMIT)?;
    let base = session.anim_packages.get("pirate-base.pak").context("D1 base art bank")?;
    let registered = |art: &str| {
        let pack = match art { "pirate-base" => base.as_ref(), "pir-gdr-1a" => &model, _ => return false };
        level.actors.iter().any(|name| name == art)
            && pack.directory.items.iter().any(|item| item.kind == "ARTGROUP_DATA" && item.name == art)
    };
    let outfit = member.archetype.and_then(|name| game.uc1_archetype(sid(name)))
        .and_then(|profile| d1_passenger_art(profile, registered))
        .context("D1 base and distinct original default outfit are not registered")?;
    let skeleton = crate::skeleton::of_package(&model)?.context("D1 passenger has no skeleton")?;
    let dc = &game.rt.dc;
    let graph = crate::uc1_anim::Graph::read(dc, sid("anim-pirate-1p"))?;
    let states = [0x830e_5daf, sid("s_pirate_boat_d_grenadier_reload_begin"),
        sid("s_pirate_boat_d_grenadier_reload_idle"), sid("s_pirate_boat_d_grenadier_reload_end"),
        sid("s_pirate_boat_d_grenadier_attack")];
    let auto = [states[1], states[2], states[2], states[4], states[4]];
    let bank_key = "pirate-anim-dive-boat";
    ensure!(level.actors.iter().any(|name| name == bank_key), "D1 animation bank not in original scene");
    let bank = cached_actor_bank(&session.actors, &mut session.anim_packages, &format!("{bank_key}.pak"))?;
    let mut clips = Vec::new();
    let mut poses = Vec::new();
    for (i, state) in states.into_iter().enumerate() {
        let mut matches = graph.states_named(state);
        let row = matches.next().context("D1 passenger stock graph state")?;
        ensure!(matches.next().is_none() && row.root == crate::uc1_anim::RootKind::Clip
            && dc.mem.u32(row.root_address + 4)? == row.clip_hint.id
            && completed_clip_successor(dc, row)? == auto[i],
            "unsupported D1 stock auto edge");
        if i == 2 {
            let mut edges = row.transitions.iter().filter(|edge| edge.request.id == sid("reload-finished"));
            let edge = edges.next().context("D1 original reload-finished edge")?;
            let predicate = edge.condition.context("D1 reload edge predicate")?;
            let data = dc.mem.u32(predicate)?;
            ensure!(edges.next().is_none() && edge.target.id == states[3] && edge.flags == 0x40
                && edge.params == [0, (-1f32).to_bits(), 0] && dc.mem.u32(predicate + 4)? == 1
                && dc.mem.u32(predicate + 8)? == 0 && dc.mem.u32(data - 4)? == 0x5af7_39bd
                && dc.mem.bytes(data, 12)? == [0; 12],
                "unsupported D1 reload-finished predicate");
        }
        let name = &row.clip_hint.name;
        let (_, at) = crate::anim::items(&bank).find(|(clip, _)| *clip == name).context("stock D1 passenger clip")?;
        ensure!(crate::anim::controller_clip_binds(&bank, at, &skeleton)?, "D1 passenger animation rig");
        let clip = crate::anim::decode(&bank, at, name, skeleton.animated)?;
        ensure!(!clip.additive && !clip.looping && clip.fps > 0.
            && if i == 2 { clip.frames == 1 && clip.phase_frames == 0 } else { clip.phase_frames > 0 },
            "unsupported stock D1 passenger phase");
        ensure!(clip.unsupported.is_empty() && !clip.align.is_empty() && !clip.ap_reference.is_empty(),
            "unsupported stock D1 passenger animation");
        let inverse_first_ap = (frame(clip.align[0]) * frame(clip.ap_reference[0])).inverse();
        ensure!(inverse_first_ap.is_finite(), "invalid D1 passenger AP");
        poses.push(Pose { clip: clip.name.clone(), overlays: Vec::new(), looping: false,
            fps: clip.fps, phase_frames: clip.phase_frames, align: clip.align.clone(), inverse_first_ap });
        clips.push(clip);
    }
    let [intro, rise, cover, ready, attack]: [Pose; 5] = poses.try_into().map_err(|_| anyhow::anyhow!("D1 pose count"))?;
    let mut meshes = scene::meshes_of(&model, &model.directory)?;
    ensure!(meshes.iter().any(|mesh| mesh.skinned && mesh.fragments.iter().any(|f| !f.triangles.is_empty())),
        "D1 passenger requires its original visible art");
    scene::place_art_group(&mut meshes);
    let rig = scene::Rig { skeleton: &skeleton, clips: &clips };
    let document = scene::document_layers(outfit, (&meshes, asset_source.as_ref(), &model.directory),
        None, MAX_TEXTURE, None, Some(&rig))?;
    session.next_model += 1;
    let entity = 0x100 + session.next_model;
    let asset = host.upload_model(client, 0x4e44_0000 + session.next_model, &document.to_glb()?)?;
    world.push(json!({"op":"spawn", "entity":{"id":entity,
        "name":format!("{outfit}:{}:crew-d-a", owner.name),
        "visible":false, "geometry":{"kind":"scene", "asset":asset.relative()}}}));
    session.stage.uc1_crew_draws.get_mut(&id).context("live D1 draw assembly")?.push(Draw {
        entity, source: asset.relative().to_owned(), intro, rise: Some(rise), auto_entry: true,
        director: Some(D1Director { ready, attack, command: None, primed: false, ready_at: None, attack_at: None }),
        gunner_departure: None,
        boarding: false, depart_at: None, cover: Some(cover), born: None, shown: false,
        requested: None, rising: None, covered: None, contact: None,
    });
    session.entities.push((entity, asset));
    Ok(())
}

/// Load both children behind the hull's actual native spawn gate; they
/// must never be advertised as existing NPC processes to the script VM.
pub(super) fn prepare(
    host: &mut dyn HostServices,
    client: ClientId,
    session: &mut Session,
    owner: &SpawnerRecord,
    graph: &mut Option<crate::uc1_anim::Graph>,
    world: &mut Vec<serde_json::Value>,
) -> Result<()> {
    let key = sid(&owner.name);
    if session.stage.uc1_crew_draws.contains_key(&key) {
        return Ok(());
    }
    let game = session
        .game
        .as_ref()
        .context("UC1 crew requires retail Game")?;
    let state_object = game
        .uc1_state_object(owner)
        .context("UC1 crew requires StateObject")?;
    let boarding = crate::uc1_state_object::boarding_hull(state_object, owner)?;
    ensure!(
        boarding || certifies_begin_event(state_object, owner)?,
        "unmapped UC1 crew command"
    );
    let crew = state_object.crew(owner)?;
    let mut children = Vec::with_capacity(crew.len());
    let mut spawned = Vec::with_capacity(crew.len());
    let mut poses = Vec::with_capacity(crew.len());
    let mut staged_assets: HashMap<_, Prepared> = HashMap::new();
    let prepare_members = (|| -> Result<()> {
        for member in crew {
            let (Some(name), Some(variant), Some(outfit)) =
                (member.name, member.variant, member.mesh)
            else {
                anyhow::bail!("incomplete UC1 boat crew record");
            };
            ensure!(
                member.schema == "pirate"
                    && member
                        .archetype
                        .and_then(|a| game.uc1_archetype(sid(a)))
                        .is_some_and(|a| a.has_model(outfit)),
                "UC1 crew rejects outfit outside the original archetype"
            );
            session.next_model += 1;
            let asset_key = (outfit.to_owned(), variant.to_owned());
            let contact_slot = match member.slot {
                crate::uc1_state_object::CrewSlot::Passenger(slot) if !boarding
                    && matches!(owner.name.as_str(), "pirate-boat-a-1" | "pirate-boat-a-2" | "pirate-boat-b-1") => Some(slot),
                _ => None,
            };
            let Prepared {
                asset,
                intro,
                rise,
                boarding,
                cover,
                contact_model,
            } = if let Some(prepared) = session
                .stage
                .uc1_crew_assets
                .get(&asset_key)
                .or_else(|| staged_assets.get(&asset_key))
            {
                prepared.clone()
            } else {
                if graph.is_none() {
                    *graph = Some(crate::uc1_anim::Graph::read(
                        &game.rt.dc,
                        sid("anim-pirate-1p"),
                    )?);
                }
                let graph = graph.as_ref().context("UC1 boat animation graph")?;
                let (intro_name, rise_name, cover_layers) = if boarding {
                    let (idle, jump) = boarding_clips(graph, &game.rt.dc, variant)?;
                    (idle, Some(jump), Vec::new())
                } else {
                    let (intro, rise, cover) = state_clips(graph, &game.rt.dc, variant)?;
                    (intro, Some(rise), cover)
                };
                // Every installed Dive Boat hull reads the exact same
                // bank as its spawned swimmers. Share the immutable decoded
                // package, but not pose clocks or owner-specific receipts.
                let bank_key = crate::uc1_npc::DIVE_SWIMMER_BANK;
                if !session.anim_packages.contains_key(bank_key) {
                    let bank = crate::mesh::Loaded::read(
                        session.actors.open(bank_key)?.as_ref(),
                        PACKAGE_LIMIT,
                    )?;
                    session.anim_packages.insert(bank_key.to_owned(), Arc::new(bank));
                }
                let bank = session.anim_packages[bank_key].as_ref();
                let file = session.actors.open(&format!("{outfit}.pak"))?;
                let model = crate::mesh::Loaded::read(file.as_ref(), PACKAGE_LIMIT)?;
                let skeleton = crate::skeleton::of_package(&model)?.context("UC1 crew rig")?;
                let clips = std::iter::once((&intro_name, false))
                    .chain(rise_name.as_ref().map(|name| (name, false)))
                    .chain(cover_layers.iter().map(|layer| (&layer.clip, layer.additive)))
                    .map(|(name, additive)| {
                        let (_, at) = crate::anim::items(bank)
                            .find(|(clip, _)| *clip == name)
                            .context("UC1 boat original crew pose absent")?;
                        ensure!(
                            crate::anim::controller_clip_binds(bank, at, &skeleton)?,
                            "UC1 crew clip/bank mismatch"
                        );
                        let clip = crate::anim::decode(bank, at, name, skeleton.animated)?;
                        ensure!(
                            clip.additive == additive
                                && clip.unsupported.is_empty()
                                && clip.fps > 0.
                                && (additive || (!clip.align.is_empty() && !clip.ap_reference.is_empty())),
                            "unsupported UC1 crew clip"
                        );
                        Ok(clip)
                    })
                    .collect::<Result<Vec<_>>>()?;
                let mut meshes = scene::meshes_of(&model, &model.directory)?;
                ensure!(
                    meshes.iter().any(|mesh| mesh.skinned
                        && mesh.fragments.iter().any(|f| !f.triangles.is_empty())),
                    "UC1 crew skinned outfit missing"
                );
                scene::place_art_group(&mut meshes);
                let rig = scene::Rig {
                    skeleton: &skeleton,
                    clips: &clips,
                };
                let doc = scene::document_layers(
                    outfit,
                    (&meshes, file.as_ref(), &model.directory),
                    None,
                    MAX_TEXTURE,
                    None,
                    Some(&rig),
                )?;
                let glb = doc.to_glb()?;
                let contact_model = if contact_slot.is_some() {
                    let animations = scene::animation_library(&rig).to_glb()?;
                    Some(Arc::new(crysirror_asset::pbr::load_geometry(&animations,
                        |_| anyhow::bail!("external UC1 passenger animation asset"))?))
                } else { None };
                let pose = |clip: crate::anim::Clip| -> Result<Pose> {
                    let inverse_first_ap =
                        (frame(clip.align[0]) * frame(clip.ap_reference[0])).inverse();
                    ensure!(inverse_first_ap.is_finite(), "non-finite UC1 crew AP");
                    Ok(Pose {
                        clip: clip.name,
                        overlays: Vec::new(),
                        looping: clip.looping,
                        fps: clip.fps,
                        phase_frames: clip.phase_frames,
                        align: clip.align,
                        inverse_first_ap,
                    })
                };
                let mut clips = clips.into_iter();
                let intro = pose(clips.next().context("UC1 crew initial pose")?)?;
                let rise = if rise_name.is_some() {
                    Some(pose(clips.next().context("UC1 crew rise pose")?)?)
                } else {
                    None
                };
                ensure!(rise.as_ref().is_none_or(|pose| !pose.looping && pose.phase_frames > 0),
                    "UC1 crew intro does not finish");
                let extended_boarder = matches!(variant, "boarder-e-a" | "boarder-e-b" | "boarder-f-a" | "boarder-f-b");
                ensure!(!boarding || (intro.phase_frames > 0 && (!intro.looping || extended_boarder)),
                    "unsupported UC1 {variant} diver idle timing");
                // The E/F source can wrap in the native animation clock.
                // It must use the same phase for its root and skin. The C
                // one-shot has a different, graph-driven restart edge.
                let cover = if let Some(base) = clips.next() {
                    let mut cover = pose(base)?;
                    for (source, clip) in cover_layers.into_iter().skip(1).zip(clips) {
                        cover.overlays.push((source, clip.phase_frames as f32 / clip.fps));
                    }
                    Some(cover)
                } else { None };
                ensure!(
                    cover
                        .as_ref()
                        .is_none_or(|pose| !pose.looping && pose.phase_frames > 0),
                    "UC1 cover self-edge needs a finite non-looping source"
                );
                let asset = host.upload_model(client, 0x4e44_0000 + session.next_model, &glb)?;
                let prepared = Prepared {
                    asset,
                    intro,
                    rise,
                    boarding,
                    cover,
                    contact_model,
                };
                staged_assets.insert(asset_key, prepared.clone());
                prepared
            };
            let contact = contact_slot.zip(contact_model).map(|(slot, model)| PassengerContact {
                slot, member: sid(name), outfit: outfit.to_owned(), model, frame: None,
            });
            let entity = 0x100 + session.next_model;
            spawned.push(json!({"op":"spawn", "entity":{"id":entity, "name":format!("{outfit}:{}:{name}", owner.name),
            "visible":false, "geometry":{"kind":"scene", "asset":asset.relative()}}}));
            let source = asset.relative().to_owned();
            poses.push((entity, asset));
            children.push(Draw {
                entity,
                source,
                intro,
                rise,
                auto_entry: false, director: None, gunner_departure: None,
                boarding,
                depart_at: None,
                cover,
                born: None,
                shown: false,
                requested: session.stage.uc1_crew_pending.get(&key).copied(),
                rising: None,
                covered: None,
                contact,
            });
        }
        Ok(())
    })();
    if let Err(error) = prepare_members {
        // No new draw or cache entry is published until all authored
        // members bind. Release only uploads owned by this failed group,
        // never assets reused from an existing hull.
        for prepared in staged_assets.values() {
            if let Err(cleanup) = host.release_model(client, &prepared.asset) {
                session
                    .stage
                    .log(format!("UC1 failed crew upload cleanup: {cleanup:#}"));
            }
        }
        return Err(error);
    }
    session.stage.uc1_crew_pending.remove(&key);
    session.stage.uc1_crew_assets.extend(staged_assets);
    session.entities.extend(poses);
    world.extend(spawned);
    session.stage.uc1_crew_draws.insert(key, children);
    Ok(())
}

/// 0x1b34a0 -> 0x1b5428 -> 0x4182b0 issues the authored
/// crew command to this hull only. 0x41aabc and 0x41abe8 advance the
/// two controllers on their first begin-attack request. No NPC/IGC
/// completion and no simulated attacks are emitted from presentation.
pub(super) fn receive(stage: &mut Stage, owner: u32, event: u32, args: &[u32]) {
    if !args.is_empty() || !stage.visible.contains(&owner) || !stage.now.is_finite() {
        return;
    }
    if owner == sid("pirate-boat-d-1") && [sid("go-attack"), sid("jump-off")].contains(&event) {
        let Some((entity, generation, _)) = stage.uc1_deck_live else { return; };
        if stage.binding_generation(owner) != generation || !stage.object_navigation.owns(owner, entity) {
            return;
        }
        if let Some(crew) = stage.uc1_crew_draws.get_mut(&owner) {
            for child in crew {
                if event == sid("go-attack") {
                    if let Some(director) = &mut child.director {
                        director.command.get_or_insert((stage.now * 300.).round() as u64);
                    }
                    if let Some(gunner) = &mut child.gunner_departure {
                        gunner.attack = true;
                    }
                } else if let Some(gunner) = &mut child.gunner_departure
                    && gunner.attack && gunner.current.is_none()
                {
                    gunner.pending = true;
                }
            }
        }
        return;
    }
    let departing = if event == sid("board-cmd") {
        if !stage.uc1_boarding_hulls.contains(&owner) { return; }
        // 0x4182d8 sets the boarding flag. 0x419800 (state != 6) reads
        // the current heading (0x419894), selects the base AP, copies
        // its transform (0x38ac80), starts jump and latches state 6.
        // It must not track later hull motion after the jump starts.
        let Some(&(joint, Some(_))) = stage.uc1_hull_sockets.get(&owner) else { return; };
        let Some((p, q)) = stage.joint_locator(owner, joint) else { return; };
        let socket = frame((p.into(), Quat::from_array(q)));
        if !socket.is_finite() { return; }
        Some(socket)
    } else if event == sid("attack-cmd") {
        None
    } else {
        return;
    };
    if let Some(crew) = stage.uc1_crew_draws.get_mut(&owner) {
        for child in crew {
            if !child.auto_entry && child.boarding == departing.is_some() && child.rise.is_some()
                && (departing.is_none() || child.born.is_some())
                && child.rising.is_none() && child.requested.is_none()
            {
                child.requested = Some(stage.now);
                child.depart_at = departing;
            }
        }
    } else if departing.is_none() && stage.spawners.get(&owner).is_some_and(|spawner| {
        // The exact retail B1 event occurs immediately at cue activation.
        // Its native occupant controllers already exist; the renderer's
        // own preparation may arrive later, so preserve that first clock.
        spawner.name == "pirate-boat-b-1"
            && spawner.properties.iter().any(|(key, value)| *key == sid("script")
                && matches!(value, Property::Str(name) if name == "*so-pirate-boat-new-attack*"))
    }) {
        stage.uc1_crew_pending.entry(owner).or_insert(stage.now);
    }
}

/// The heading publication belongs to the renderer; losing a sample
/// does not clear the NPC-owned controller's action request or phase.
/// Original 0x419800 latches state 6 separately from the heading matrix.
fn hide_draw(child: &mut Draw, world: &mut Vec<serde_json::Value>) {
    if let Some(contact) = &mut child.contact { contact.frame = None; }
    if std::mem::take(&mut child.shown) {
        world.push(json!({"op":"set_visible", "id":child.entity, "visible":false}));
    }
}

pub(super) fn hide_hull_draw(stage: &mut Stage, owner: u32) {
    if let Some(crew) = stage.uc1_crew_draws.get_mut(&owner) {
        for child in crew {
            hide_draw(child, &mut stage.ops);
        }
    }
}

/// Close the receiver on actual owner teardown, not on a render hide.
pub(super) fn retire(stage: &mut Stage, owner: u32) {
    stage.uc1_crew_pending.remove(&owner);
    if let Some(crew) = stage.uc1_crew_draws.get_mut(&owner) {
        for child in crew {
            child.born = None;
            child.requested = None;
            child.rising = None;
            child.depart_at = None;
            child.covered = None;
            if let Some(director) = &mut child.director { director.retire(); }
            if let Some(gunner) = &mut child.gunner_departure { gunner.retire(); }
            hide_draw(child, &mut stage.ops);
        }
    }
}

pub(super) fn d1_gunner_ready(stage: &Stage, owner: u32) -> bool {
    let Some((entity, generation, _)) = stage.uc1_deck_live else { return false; };
    stage.visible.contains(&owner) && stage.binding_generation(owner) == generation
        && stage.object_navigation.owns(owner, entity)
        && stage.poses.get(&owner).is_some_and(|pose| pose.is_finite())
        && stage.uc1_crew_draws.get(&owner).is_some_and(|children| children.iter().any(|child|
            child.shown && child.gunner_departure.as_ref()
                .is_some_and(|gunner| gunner.attack && !gunner.pending && gunner.current.is_none())))
}

pub(super) fn publish(stage: &mut Stage, world: &mut Vec<serde_json::Value>) {
    if stage.uc1_crew_draws.is_empty() {
        return;
    }
    // Separate read/write owners. Only the active hull of each entry can
    // provide a frame. Reading authored position before the real clip
    // pose arrives would flash the crew at the offstage stock spawn.
    let frames: HashMap<_, _> = stage
        .uc1_hull_sockets
        .iter()
        .filter_map(|(&owner, &(joint, pose))| {
            pose?;
            if owner == sid("pirate-boat-d-1") {
                let (entity, generation, _) = stage.uc1_deck_live?;
                if stage.binding_generation(owner) != generation || !stage.object_navigation.owns(owner, entity) {
                    return None;
                }
            }
            stage
                .joint_locator(owner, joint)
                .map(|(p, q)| (owner, frame((p.into(), Quat::from_array(q)))))
        })
        .collect();
    let d1 = sid("pirate-boat-d-1");
    let hull = stage.uc1_deck_live.and_then(|(entity, generation, _)| {
        (stage.visible.contains(&d1) && stage.binding_generation(d1) == generation
            && stage.object_navigation.owns(d1, entity))
            .then(|| stage.poses.get(&d1).copied()).flatten()
    });
    let contact_owners: HashMap<_, _> = stage.uc1_native_seats.iter()
        .filter(|(owner, seat)| seat.owner_is_current(stage, **owner))
        .map(|(&owner, seat)| (owner, seat.owner)).collect();
    for (&owner, children) in &mut stage.uc1_crew_draws {
        for child in children {
            // A diver in native state 6 owns the copied AP, not a weak
            // read of the boat's new socket. Born controller clocks
            // advance independently of heading/render availability.
            let gunner_changed = child.gunner_departure.as_mut().is_some_and(|gunner|
                gunner.advance(stage.now, hull.filter(|_| owner == d1)));
            let departure = child.gunner_departure.as_ref().and_then(|gunner|
                gunner.current.map(|(start, frame)| (&gunner.pose, start, frame)));
            let socket = stage.visible.contains(&owner).then(||
                departure.map(|(_, _, transform)| transform)
                    .or(child.depart_at).or_else(|| frames.get(&owner).copied())
            ).flatten();
            if child.born.is_none() && socket.is_none() {
                continue;
            }
            let first = !child.shown;
            let mut started = *child.born.get_or_insert(stage.now);
            let begin = child.requested.take().or_else(|| {
                (child.auto_entry && child.rising.is_none() && child.intro.finished(stage.now - started))
                    .then_some(stage.now)
            });
            let restart = child.boarding && child.rising.is_none() && begin.is_none()
                && child.intro.finished(stage.now - started);
            if restart {
                started = stage.now;
                child.born = Some(started);
            }
            if let Some(start) = begin {
                child.rising = Some(start);
            }
            let enter_cover = child.cover.as_ref().is_some_and(|cover| {
                if let Some(s) = child.covered {
                    // Original phase-complete auto edge re-enters the same
                    // state, even though its ANIM item is not itself looping.
                    cover.finished(stage.now - s)
                } else {
                    child
                        .rising
                        .zip(child.rise.as_ref())
                        .is_some_and(|(s, pose)| pose.finished(stage.now - s))
                }
            });
            if enter_cover {
                child.covered = Some(stage.now);
            }
            let changed = child.director.as_mut()
                .is_some_and(|director| director.advance(stage.now, child.covered.is_some()));
            let Some(socket) = socket else {
                hide_draw(child, world);
                continue;
            };
            let (base_pose, base_start) = child.covered.zip(child.cover.as_ref()).map_or_else(
                || {
                    child
                        .rising
                        .zip(child.rise.as_ref())
                        .map_or((&child.intro, started), |(s, pose)| (pose, s))
                },
                |(s, cover)| (cover, s),
            );
            let (pose, start) = departure.map(|(pose, start, _)| (pose, start))
                .or_else(|| child.director.as_ref().and_then(D1Director::pose))
                .unwrap_or((base_pose, base_start));
            let time = (stage.now - start).max(0.) as f32;
            let (_, rotation, translation) = pose.placement(socket, time).to_scale_rotation_translation();
            let (x, y, z) = rotation.to_euler(EulerRot::XYZ);
            let fixed_clock = child.contact.is_some() && contact_owners.contains_key(&owner);
            if let Some(contact) = &mut child.contact {
                contact.frame = contact_owners.get(&owner).map(|&owner| PassengerFrame {
                    owner, at: stage.now, root: Mat4::from_rotation_translation(
                        Quat::from_euler(EulerRot::XYZ, x, y, z), translation),
                    clip: pose.clip.clone(), time, looping: pose.looping, overlays: pose.overlays.clone(),
                });
            }
            world.push(json!({"op":"set_transform", "id":child.entity,
                "transform":{"translation":translation.to_array(), "rotation_degrees":[x.to_degrees(),y.to_degrees(),z.to_degrees()],
                    "scale":[1.,1.,1.]}}));
            if fixed_clock || first || begin.is_some() || enter_cover || restart || changed || gunner_changed {
                let mut layers = vec![json!({"clip":pose.clip, "source":child.source,
                    "time":time, "looping":pose.looping,
                    "speed": if fixed_clock { 0. } else { 1. }})];
                layers.extend(pose.overlays.iter().map(|(axis, duration)| json!({
                    "clip": axis.clip, "source": child.source, "time": axis.phase * duration,
                    "speed": 0., "weight": axis.blend, "target_weight": axis.blend,
                    "looping": false, "additive": true, "joint_delta": true,
                })));
                if gunner_changed && !first {
                    // 0x41b718..0x41b73c: phase 0, pose blend 0.2, motion blend 0.
                    let mut outgoing = vec![json!({"clip":base_pose.clip, "source":child.source,
                        "time":(stage.now - base_start).max(0.), "looping":base_pose.looping,
                        "weight":1., "target_weight":0., "fade":5.})];
                    outgoing.extend(base_pose.overlays.iter().map(|(axis, duration)| json!({
                        "clip":axis.clip, "source":child.source, "time":axis.phase * duration,
                        "speed":0., "weight":1., "target_weight":0., "fade":5.,
                        "looping":false, "additive":true, "joint_delta":true,
                    })));
                    layers[0]["weight"] = json!(0.);
                    layers[0]["target_weight"] = json!(1.);
                    layers[0]["fade"] = json!(5.);
                    outgoing.extend(layers);
                    layers = outgoing;
                }
                world.push(json!({"op":"set_animation", "id":child.entity, "animation":{"layers":layers}}));
            }
            if first {
                child.shown = true;
                world.push(json!({"op":"set_visible", "id":child.entity, "visible":true}));
            }
        }
    }
}

#[cfg(test)]
pub(super) fn verify_stock_passenger_contact(stage: &mut Stage, game: &Game,
    actors: &ArchiveMount, spawner: &SpawnerRecord, slot: u8) -> Result<()>
{
    let hull = sid(&spawner.name);
    let receiver = stage.uc1_passenger_receiver(hull, slot).context("stock live passenger receiver")?;
    ensure!(!stage.uc1_crew_draws.contains_key(&hull), "fixture would overwrite a live draw");
    let definition = game.uc1_state_object(spawner).context("stock boat passengers")?;
    let occupants = definition.crew(spawner)?;
    let member = occupants.iter().find(|row| row.slot == crate::uc1_state_object::CrewSlot::Passenger(slot))
        .context("original passenger slot")?;
    let outfit = member.mesh.context("original passenger costume")?;
    let variant = member.variant.context("original passenger pose")?;
    let graph = crate::uc1_anim::Graph::read(&game.rt.dc, sid("anim-pirate-1p"))?;
    let (_, _, leaves) = state_clips(&graph, &game.rt.dc, variant)?;
    let bank = crate::mesh::Loaded::read(actors.open(crate::uc1_npc::DIVE_SWIMMER_BANK)?.as_ref(), PACKAGE_LIMIT)?;
    let art = crate::mesh::Loaded::read(actors.open(&format!("{outfit}.pak"))?.as_ref(), PACKAGE_LIMIT)?;
    let skeleton = crate::skeleton::of_package(&art)?.context("mounted passenger skeleton")?;
    let clips = leaves.iter().map(|leaf| -> Result<_> {
        let (_, at) = crate::anim::items(&bank).find(|(name, _)| *name == leaf.clip)
            .context("retail crew clip")?;
        ensure!(crate::anim::controller_clip_binds(&bank, at, &skeleton)?, "unbound retail crew clip");
        crate::anim::decode(&bank, at, &leaf.clip, skeleton.animated)
    }).collect::<Result<Vec<_>>>()?;
    let source = scene::animation_library(&scene::Rig { skeleton: &skeleton, clips: &clips }).to_glb()?;
    let model = Arc::new(crysirror_asset::pbr::load_geometry(&source,
        |_| anyhow::bail!("external stock pose source"))?);
    let stock = clips.first().context("stock passenger body")?;
    let root = Mat4::from_rotation_translation(Quat::from_rotation_y(0.61), Vec3::new(7., -1., 3.));
    let intro = Pose { clip: stock.name.clone(), overlays: leaves.into_iter().skip(1).zip(clips.iter().skip(1))
        .map(|(source, clip)| (source, clip.phase_frames as f32 / clip.fps)).collect(),
        looping: stock.looping, fps: stock.fps, phase_frames: stock.phase_frames, align: stock.align.clone(),
        inverse_first_ap: Mat4::IDENTITY };
    let (_, rows) = stage.uc1_capsules.as_ref().and_then(|rows| rows.select(outfit))
        .context("retail passenger target capsule data")?;
    let head = *rows.first().context("retail passenger head")?;
    let (bone, offset) = crate::uc1_capsule::stock_target_mount(head.target)
        .context("retail passenger head mount")?;
    let joint = model.nodes.iter().position(|node| node.name == bone).context("posed passenger head node")?;
    let head_frame = |sample: f32| -> Result<_> {
        use crysirror_asset::anim::{PoseLayer, global_pose, local_pose_with_joint_deltas};
        let mut layers = vec![PoseLayer { clip: &model.animations[0], time: sample,
            weight: 1., looping: intro.looping, layer: 0, additive: false }];
        for (axis, (leaf, duration)) in intro.overlays.iter().enumerate() {
            layers.push(PoseLayer { clip: &model.animations[axis + 1], time: leaf.phase * duration,
                weight: leaf.blend, looping: false, layer: 0, additive: true });
        }
        let indices: Vec<_> = (1..layers.len()).collect();
        let locals = local_pose_with_joint_deltas(&model, &layers, &indices);
        Ok(root * global_pose(&model, &locals)[joint] * offset)
    };
    for sample in [0., 0.32, 0.8] {
        let (a, b) = head.endpoints(head_frame(sample)?).context("stock passenger pose capsule")?;
        let origin = (a + b) * 0.5 + Vec3::Z * 2.;
        let frame = PassengerFrame { owner: receiver.owner, at: stage.now, root,
            clip: intro.clip.clone(), time: sample, looping: intro.looping, overlays: intro.overlays.clone() };
        let draw = Draw { entity: 210, source: "fixture.glb".into(), intro: intro.clone(),
            rise: None, cover: None, auto_entry: false, director: None, gunner_departure: None,
            boarding: false, depart_at: None, born: Some(stage.now), shown: true, requested: None,
            rising: None, covered: None, contact: Some(PassengerContact {
                slot, member: receiver.member, outfit: outfit.into(), model: Arc::clone(&model), frame: Some(frame),
            }) };
        stage.uc1_crew_draws.insert(hull, vec![draw]);
        let hit = cast_current_passenger(stage, receiver, origin, -Vec3::Z, 3.)?
            .context("retail posed passenger missed its own capsule")?;
        ensure!(hit.surface.distance > 0. && hit.surface.distance < 2., "passenger hit distance outside its capsule");
        assert!(cast_current_passenger(stage, receiver, origin, -Vec3::Z, hit.surface.distance * 0.5)?.is_none());
        assert!(!current_passenger_clears_steering_sphere(stage,receiver,stage.now,origin,-Vec3::Z*3.)?,
            "the separate steering query cannot report clear through a live posed passenger");
        assert!(current_passenger_clears_steering_sphere(stage,receiver,stage.now,origin+Vec3::X*20.,-Vec3::Z*3.)?,
            "the same live retail actor cannot obstruct a disjoint steering envelope");
        let stale = PassengerReceiver { owner: (receiver.owner.0, receiver.owner.1.wrapping_add(1)), ..receiver };
        assert!(cast_current_passenger(stage, stale, origin, -Vec3::Z, 3.).is_err());
        assert!(current_passenger_clears_steering_sphere(stage,stale,stage.now,origin+Vec3::X*20.,-Vec3::Z*3.).is_err());
        assert!(current_passenger_clears_steering_sphere(stage,receiver,stage.now+0.01,
            origin+Vec3::X*20.,-Vec3::Z*3.).is_err());
        let contact = stage.uc1_crew_draws.get_mut(&hull).unwrap()[0].contact.as_mut().unwrap();
        contact.frame.as_mut().unwrap().at -= 0.01;
        assert!(cast_current_passenger(stage, receiver, origin, -Vec3::Z, 3.).is_err());
        stage.uc1_crew_draws.remove(&hull);
    }
    Ok(())
}

#[test]
fn uc1_d1_departure_requires_live_attack_and_keeps_body_snapshot_not_heading() {
    let d1 = sid("pirate-boat-d-1");
    let part = 92;
    let entity = 91;
    let mut stage = Stage { now: 2., ..Default::default() };
    stage.uc1_deck_attachment = Some(crate::uc1_state_object::DiveDeckAttachment {
        object: sid("dive-turret-1"), joint: sid("joint2"), art: "browning30cal.pak",
    });
    stage.spawners.insert(d1, SpawnerRecord { name: "pirate-boat-d-1".into(),
        process_type: 0x3f61_8896, art_group: Some("pirate-boat".into()), flags: 0,
        position: [1.; 3], rotation: [0., 0., 0., 1.], properties: vec![], parent: None });
    stage.entities.insert(d1, vec![entity]);
    let make_pose = |clip: &str| Pose { clip: clip.into(), overlays: Vec::new(), looping: false,
        fps: 15., phase_frames: 37, align: vec![(Vec3::ZERO, Quat::IDENTITY)],
        inverse_first_ap: Mat4::IDENTITY };
    let draw = Draw { entity: part, source: "original.gltf".into(), intro: make_pose("gunner-idle"),
        rise: None, auto_entry: false, director: None, gunner_departure: Some(D1Departure {
            pose: make_pose("pirate-boat-d-gunman-jumps-off-boat"),
            attack: false, pending: false, current: None,
        }), cover: None, boarding: false, depart_at: None, born: None, shown: false,
        requested: None, rising: None, covered: None, contact: None };
    stage.uc1_crew_draws.insert(d1, vec![draw]);
    assert!(World::spawn(&mut stage, d1));
    stage.uc1_hull_sockets.insert(d1, (sid("heading"), Some(Mat4::from_translation(Vec3::X * 3.))));
    let loc = |stage: &mut Stage, world: &mut Vec<serde_json::Value>| {
        world.clear();
        publish(stage, world);
        world.iter().find(|op| op["op"] == "set_transform" && op["id"] == part)
            .map(|value| value["transform"]["translation"].clone())
    };
    let mut world = Vec::new();
    World::place(&mut stage, d1, [8., 2., 3.], Quat::IDENTITY.to_array());
    receive(&mut stage, d1, sid("jump-off"), &[]);
    assert_eq!(loc(&mut stage, &mut world), Some(json!([11., 2., 3.])));
    receive(&mut stage, d1, sid("go-attack"), &[]);
    receive(&mut stage, d1, sid("jump-off"), &[1]);
    assert_eq!(loc(&mut stage, &mut world), Some(json!([11., 2., 3.])));
    receive(&mut stage, d1, sid("jump-off"), &[]);
    assert_eq!(loc(&mut stage, &mut world), Some(json!([8., 2., 3.])));
    let animation = world.iter().find(|op| op["op"] == "set_animation")
        .expect("departure blend published")["animation"].clone();
    let baked: crysirror_scene::components::AnimationState = serde_json::from_value(animation).unwrap();
    assert_eq!((baked.layers[0].clip.as_str(), baked.layers[0].target_weight, baked.layers[0].fade),
        ("gunner-idle", 0., 5.));
    assert_eq!((baked.layers[1].clip.as_str(), baked.layers[1].weight, baked.layers[1].fade),
        ("pirate-boat-d-gunman-jumps-off-boat", 0., 5.));
    stage.now += 0.5;
    World::place(&mut stage, d1, [-1., 2., 3.], Quat::IDENTITY.to_array());
    receive(&mut stage, d1, sid("jump-off"), &[]);
    assert_eq!(loc(&mut stage, &mut world), Some(json!([8., 2., 3.])));
    assert!(!world.iter().any(|op| op["op"] == "set_animation"), "do not restart latched state 7");
    assert!(World::kill(&mut stage, d1));
    assert!(World::spawn(&mut stage, d1));
    receive(&mut stage, d1, sid("jump-off"), &[]);
    assert!(stage.uc1_crew_draws[&d1][0].gunner_departure.as_ref().unwrap().current.is_none());
}

#[cfg(test)]
#[test]
fn uc1_crew_transitions_are_owner_scoped_and_do_not_outlive_the_hull() {
    let mut stage = Stage::default();
    let a = sid("boat-a");
    let b = sid("boat-b");
    let make_pose = |clip: &str| Pose {
        clip: clip.into(),
        overlays: Vec::new(),
        looping: false,
        fps: 15.,
        phase_frames: 41,
        align: vec![(Vec3::ZERO, Quat::IDENTITY)],
        inverse_first_ap: Mat4::IDENTITY,
    };
    for (owner, entity) in [(a, 11), (b, 12)] {
        stage.uc1_crew_draws.insert(
            owner,
            vec![Draw {
                entity,
                source: "test.glb".into(),
                intro: make_pose("intro"),
                rise: Some(make_pose("rise")),
                auto_entry: false, director: None, gunner_departure: None,
                boarding: false,
                depart_at: None,
                cover: Some(make_pose("cover")),
                born: Some(1.),
                shown: true,
                requested: None,
                rising: None,
                covered: None, contact: None,
            }],
        );
        stage.visible.insert(owner);
    }
    let rise = stage.uc1_crew_draws[&a][0].rise.as_ref().unwrap();
    assert!(!rise.finished(40. / 15.));
    assert!(rise.finished(41. / 15.));
    receive(&mut stage, a, sid("attack-cmd"), &[1]);
    assert!(stage.uc1_crew_draws[&a][0].requested.is_none());
    receive(&mut stage, a, sid("attack-cmd"), &[]);
    assert!(stage.uc1_crew_draws[&a][0].requested.is_some() && stage.uc1_crew_draws[&b][0].requested.is_none());
    retire(&mut stage, a);
    retire(&mut stage, a);
    assert!(stage.uc1_crew_draws[&a][0].born.is_none() && stage.uc1_crew_draws[&a][0].requested.is_none());
    assert!(stage.uc1_crew_draws[&b][0].born.is_some());
    assert_eq!(
        stage.ops,
        [json!({"op":"set_visible", "id":11, "visible":false})]
    );
    // Start B's request with a heading gap and cross the original end
    // phase while its render object is hidden. It must reappear in
    // cover, at the old controller's elapsed clock, not restart rise.
    stage.now = 3.;
    receive(&mut stage, b, sid("attack-cmd"), &[]);
    stage.visible.remove(&b);
    let mut world = Vec::new();
    publish(&mut stage, &mut world);
    assert_eq!(stage.uc1_crew_draws[&b][0].rising, Some(3.));
    stage.now = 6.;
    publish(&mut stage, &mut world);
    assert_eq!(stage.uc1_crew_draws[&b][0].covered, Some(6.));
    stage.now = 6.5;
    stage.visible.insert(b);
    stage.poses.insert(b, Mat4::IDENTITY);
    stage.uc1_hull_sockets.insert(b, (sid("heading"), Some(Mat4::IDENTITY)));
    publish(&mut stage, &mut world);
    assert!(world.iter().any(|op| op["op"] == "set_animation" && op["id"] == 12
        && op["animation"]["layers"][0]["clip"] == "cover"
        && op["animation"]["layers"][0]["time"] == 0.5));
}

#[cfg(test)]
#[test]
fn uc1_diver_boarding_snapshots_only_its_live_heading() {
    let mut stage = Stage::default();
    let board = sid("board-cmd");
    let boat = sid("pirate-boat-c-1");
    let other = sid("pirate-boat-c-2");
    let heading = sid("heading");
    let pose = |clip: &str| Pose {
        clip: clip.into(),
        overlays: Vec::new(),
        looping: false,
        fps: 15.,
        phase_frames: 150,
        align: vec![(Vec3::ZERO, Quat::IDENTITY)],
        inverse_first_ap: Mat4::IDENTITY,
    };
    for (owner, entity) in [(boat, 11), (other, 12)] {
        stage.visible.insert(owner);
        stage.poses.insert(owner, Mat4::from_translation(Vec3::new(1., 3., 5.)));
        stage.uc1_hull_sockets.insert(owner, (heading, None));
        stage.uc1_crew_draws.insert(owner, vec![Draw {
            entity, source: "test.glb".into(), intro: pose("diver-idle"),
            rise: Some(pose("diver-jump")), auto_entry: false, director: None, gunner_departure: None, boarding: true,
            depart_at: None, cover: None, born: Some(1.), shown: true,
            requested: None, rising: None, covered: None, contact: None,
        }]);
    }
    stage.uc1_boarding_hulls.insert(boat);
    let at = Vec3::new(2., 4., 6.);
    stage.now = 13.;
    receive(&mut stage, boat, board, &[]);
    assert!(stage.uc1_crew_draws[&boat][0].requested.is_none(), "no live heading pose");
    for owner in [boat, other] {
        stage.uc1_hull_sockets.get_mut(&owner).unwrap().1 = Some(Mat4::from_translation(at));
    }
    receive(&mut stage, boat, board, &[1]);
    receive(&mut stage, boat, sid("attack-cmd"), &[]);
    receive(&mut stage, other, board, &[]);
    assert!(stage.uc1_crew_draws.values().all(|v| v[0].requested.is_none()));
    receive(&mut stage, boat, board, &[]);
    let anchor = stage.uc1_crew_draws[&boat][0].depart_at.unwrap();
    assert_eq!(anchor.w_axis.truncate(), Vec3::new(3., 7., 11.));
    stage.poses.insert(boat, Mat4::from_translation(Vec3::new(123., 99., 7.)));
    let mut world = Vec::new();
    publish(&mut stage, &mut world);
    assert!(world.iter().any(|op| op["id"] == 11 && op["op"] == "set_transform"
        && op["transform"]["translation"] == json!([3., 7., 11.])));
    assert!(world.iter().any(|op| op["id"] == 11 && op["op"] == "set_animation"
        && op["animation"]["layers"][0]["clip"] == "diver-jump"));
    // A published hull bone may be temporarily unavailable; the earlier
    // controller snapshots a locator, not a reference to a future bone.
    stage.uc1_hull_sockets.get_mut(&boat).unwrap().1 = None;
    stage.now += 0.25;
    world.clear();
    publish(&mut stage, &mut world);
    assert!(world.iter().any(|op| op["id"] == 11 && op["op"] == "set_transform"
        && op["transform"]["translation"] == json!([3., 7., 11.])));
    assert!(world.iter().all(|op| op["id"] != 11 || op["op"] != "set_animation"));
    stage.visible.remove(&boat);
    world.clear();
    publish(&mut stage, &mut world);
    assert_eq!(world.iter().filter(|op| op["id"] == 11).collect::<Vec<_>>(),
        [&json!({"op":"set_visible", "id":11, "visible":false})]);
    stage.visible.insert(boat);
    stage.now += 0.25;
    world.clear();
    publish(&mut stage, &mut world);
    assert!(world.iter().any(|op| op["id"] == 11 && op["op"] == "set_animation"
        && op["animation"]["layers"][0]["clip"] == "diver-jump"
        && op["animation"]["layers"][0]["time"] == 0.5));
    receive(&mut stage, boat, board, &[]);
    assert_eq!(stage.uc1_crew_draws[&boat][0].depart_at, Some(anchor));
    assert!(stage.uc1_crew_draws[&boat][0].requested.is_none(), "replays may not overwrite the AP");
    retire(&mut stage, boat);
    assert!(stage.uc1_crew_draws[&boat][0].depart_at.is_none());
    assert!(stage.uc1_crew_draws[&other][0].rising.is_none(), "unproven C2 cannot consume C1 events");
}
