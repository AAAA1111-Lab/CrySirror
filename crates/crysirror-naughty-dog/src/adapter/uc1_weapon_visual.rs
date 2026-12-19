// SPDX-License-Identifier: MPL-2.0
//! Original UC1 weapon drawable and the sidearm's resolved holster and wrist frames.
//! This module does not create a weapon controller or grant a weapon.
use super::*;
use crysirror_asset::interchange::glb::{Document, Node};
use glam::{Mat4, Quat, Vec3};

/// Drake's 2c120c..2c1240 registers gun_holster as an identity
/// transform on this joint. WeaponController::HolsterWeapon
/// 32abb4..32abdc passes that alias and the profile locator; its other
/// attachment states select different aliases, not this one.
pub(super) const HIP: &str = "l_gun_holster_a";
pub(super) const WRIST: &str = "r_wrist";
// ProcessNpc 3b20f4..3b2128 registers the rightHand virtual
// locator on this joint via 468f0 (identity local frame).
pub(super) const PIRATE_HAND: &str = "r_hand_prop_attachment";

#[derive(Clone, Copy)]
pub(super) enum Mount {
    Hip(crate::uc1_weapons::PlayerSettings),
    DrawnPistol,
    PirateHand,
}

impl Mount {
    pub(super) fn source(self) -> &'static str {
        match self { Self::Hip(_) => HIP, Self::DrawnPistol => WRIST, Self::PirateHand => PIRATE_HAND }
    }

    pub(super) fn offset(self) -> Mat4 {
        match self {
            Self::Hip(profile) => Mat4::from_rotation_translation(Quat::from_array(profile.holster_rotation),
                Vec3::from_array(profile.holster_translation)),
            Self::PirateHand => Mat4::IDENTITY,
            Self::DrawnPistol => {
                let frame = |q: [u32; 4], t: [u32; 3]| Mat4::from_rotation_translation(
                    Quat::from_array(q.map(f32::from_bits)).normalize(), Vec3::from_array(t.map(f32::from_bits)));
                // 2c0f74 selects r_wrist. 2c1194..2c1204 creates the
                // 'gun' alias with a local offset, via 478d0. To attach
                // the pistol after GrabWeapon, 31c7a8 uses that alias
                // and the 32-byte slot-2 locator written 315900..31591c.
                // These are two distinct frames and neither is rightHand.
                let gun_alias = frame([0xbf3e_ab8a, 0xbe87_c2ec, 0xbf14_91d1, 0xbe48_8052],
                    [0xbd8b_acf7, 0x3c44_9ba6, 0xbde0_75f7]);
                let pistol = frame([0x3f1d_cab0, 0xbe8c_b48d, 0xbea5_f938, 0x3f29_b5a6],
                    [0x3d34_3958, 0x3c75_c28f, 0x3d95_8106]);
                gun_alias * pistol
            }
        }
    }

    fn prefix(self) -> &'static str {
        match self { Self::Hip(_) => "uc1-holstered:", Self::DrawnPistol => "uc1-held:", Self::PirateHand => "uc1-pirate-held:" }
    }
}


pub(super) fn drawable(actors: &ArchiveMount, weapon: &crate::uc1_weapons::Weapon,
    texture_size: u32) -> Result<Option<(Document, crate::skeleton::Skeleton)>> {
    let Some(art) = weapon.visual.as_deref() else { return Ok(None) };
    let reader = actors.open(&format!("{art}.pak"))?;
    let package = crate::mesh::Loaded::read(reader.as_ref(), PACKAGE_LIMIT)?;
    let mut meshes = scene::meshes_of(&package, &package.directory)?;
    ensure!(meshes.iter().any(|mesh| mesh.fragments.iter().any(|f| !f.triangles.is_empty())),
        "UC1 weapon art group contains no drawable geometry");
    scene::place_art_group(&mut meshes);
    let rig = crate::skeleton::of_package(&package)?.context("UC1 weapon rig")?;
    let mut clips = Vec::new();
    for name in [weapon.fire_clip.as_deref(), weapon.empty_clip.as_deref()].into_iter().flatten() {
        if clips.iter().any(|c: &crate::anim::Clip| c.name == name) { continue; }
        let (_, payload) = crate::anim::items(&package).find(|(n, _)| *n == name)
            .with_context(|| format!("missing UC1 weapon clip {name} in {art}"))?;
        ensure!(crate::anim::controller_clip_binds(&package, payload, &rig)?,
            "UC1 weapon animation controller binding");
        let clip = crate::anim::decode(&package, payload, name, rig.animated)?;
        ensure!(clip.phase_frames > 0 && clip.fps.is_finite() && clip.unsupported.is_empty(),
            "unsupported UC1 weapon clip {name}");
        clips.push(clip);
    }
    let doc = scene::document_lit(art, &meshes, reader.as_ref(), &package.directory,
        texture_size, None, Some(&scene::Rig { skeleton: &rig, clips: &clips }))?;
    ensure!(doc.nodes.iter().any(|node| node.mesh.is_some() && node.skin.is_some()),
        "UC1 weapon package did not produce an instantiated skinned drawable");
    Ok(Some((doc, rig)))
}

fn rest_global(rig: &crate::skeleton::Skeleton, joint: &str) -> Option<Mat4> {
    let mut index = rig.names.iter().position(|name| name == joint)?;
    let mut out = Mat4::IDENTITY;
    for _ in 0..rig.parents.len() {
        let (t, q, s) = rig.rest.get(index).copied()?;
        out = Mat4::from_scale_rotation_translation(s, q, t) * out;
        match rig.parents.get(index)? {
            Some(parent) => index = *parent,
            None => return out.is_finite().then_some(out),
        }
    }
    None
}

pub(super) fn bind_mount(doc: &mut Document, owner: &crate::skeleton::Skeleton,
    weapon: &crate::skeleton::Skeleton, mount_point: Mount) -> Result<()> {
    let socket = rest_global(owner, mount_point.source()).context("UC1 owner has no original weapon joint")?;
    let root = rest_global(weapon, "root").context("UC1 weapon has no original rig root")?;
    let locator = mount_point.offset();
    // The shared renderer applies the live joint DELTA, not the absolute
    // bone transform. Store the rest absolute frame here once; cancel the
    // weapon's nonidentity rest root so its frame is joint * locator.
    let bind = socket * locator * root.inverse();
    ensure!(bind.is_finite() && bind.determinant().abs() > 1e-8, "invalid UC1 weapon attachment");
    let (scale, rotation, translation) = bind.to_scale_rotation_translation();
    for node in &mut doc.nodes {
        node.name.insert_str(0, mount_point.prefix());
    }
    let mut mount = Node::named(format!("{}mount", mount_point.prefix()));
    mount.translation = translation.to_array();
    mount.rotation = rotation.normalize().to_array();
    mount.scale = scale.to_array();
    mount.children = std::mem::take(&mut doc.roots);
    doc.roots.push(doc.nodes.len());
    doc.nodes.push(mount);
    Ok(())
}

#[derive(Default)]
pub(super) struct PlayerVisual {
    pub(super) instance: Option<(u32, u32, u64)>,
    unavailable: bool,
    pub(super) visible: bool,
    transform: Option<serde_json::Value>,
}

/// Already-selected current MoveSequencer action for the pending
/// sidearm switch. It cannot be constructed from a pad sample alone.
/// BCUS98103 f8320/f9548 select lane 1's current owned action.
/// 31ff24 and 31ffd8 enqueue tags 1 and 2 via f8948/f88b8. The +8
/// tag is separate from +4 playback state (fa034/fa078). 31be04
/// reads the tag, not sampled animation time or completion.
#[derive(Clone, Copy, Debug)]
pub(super) struct DrawAction {
    pub(super) owner: crate::uc1_aimed_fire::SwitchOwner,
    pub(super) lane: u32,
    pub(super) tag: u32,
}
impl DrawAction {
    fn attaches(self, current: crate::uc1_aimed_fire::SwitchOwner) -> bool {
        self.lane == 1 && self.tag == 2 && self.owner == current
    }
}

/// Executing, owned lane-1 switch for the installed retail stationary
/// pistol graph. The selected tag and the animation sample may advance
/// on different ticks. Tag 3 is handed off, not treated as fire-ready.
pub(super) struct LiveDraw {
    owner: crate::uc1_aimed_fire::SwitchOwner,
    queue: crate::uc1_aimed_fire::StockSwitch,
    previous: Option<crate::uc1_aimed_fire::StockSwitchAction>,
    leaf: Option<crate::uc1_aimed_fire::OneShotDrawMotion>,
    observation: Option<(u32, u32, f32)>,
    /// Native envelope shared by the two stationary Grab lanes, which
    /// have separate GRAF leaf animation clocks.
    grab_tt: crate::uc1_aimed_fire::LayerTt,
    draw_offset_fade: crate::uc1_aimed_fire::DrawOffsetFade,
    partial_route: Option<crate::uc1_aimed_fire::DrawGraphRoute>,
    after_draw: Option<crate::uc1_aimed_fire::StationaryAfterDraw>,
    after_draw_suspended: bool,
    aim_hold: Option<crate::uc1_aimed_fire::AimHoldAction>,
    /// Time in the admitted, unchanged stationary AimIdle move graph;
    /// unsupported directional input withdraws its neutral controller.
    neutral_aim_clock: Option<f32>,
    neutral_aim_observation: Option<(f64, f32)>,
    /// Actual input request from the owned ordinary Aiming tick.
    /// It neither resolves the camera target nor modifies inventory.
    trigger_request: Option<(f64, crate::uc1_aimed_fire::AimedRequest)>,
    // 31ef88 installs -10f after the successful ordinary slot switch.
    trigger_cooldown: f32,
    zoom_birth: Option<crate::uc1_aim_camera::ZoomBirth>,
    zoom_travel: Option<crate::uc1_aim_camera::ZoomTravel>,
    zoom_sample: Option<(f64, Vec3, f32)>,
    zoom_start: Option<i64>,
    zoom_packet: Option<crate::uc1_camera::FixedPacket>,
    /// 517f58 stores the continuously carried direction on this Zoom owner.
    zoom_angular: crate::uc1_aim_settings::StockAxisHistory,
    zoom_direction: Option<Vec3>,
    preceding_aim_pose: Option<PosedEmitter>,
    moved_aim_observation: Option<(f64, f32, [f32; 2])>,
    previous_composed_zoom: Option<glam::Quat>,
    shot_in_zoom_owner: bool,
    zoom_block: Option<&'static str>,
}

impl LiveDraw {
    pub(super) fn moved_aim_observation(&self) -> Option<(f64, f32, [f32; 2])> {
        self.moved_aim_observation
    }

    pub(super) fn moved_aim_inputs(&self, now: f64, seconds: f32) -> Option<PosedEmitter> {
        self.zoom_direction?;
        let prior = self.preceding_aim_pose?;
        (prior.owner == self.owner && prior.at < now
            && ((now - prior.at) - f64::from(seconds)).abs() < 0.002)
            .then_some(prior)
    }

    pub(super) fn zoom_birth(&self) -> Option<crate::uc1_aim_camera::ZoomBirth> { self.zoom_birth }
    pub(super) fn record_composed_zoom(&mut self, rotation: glam::Quat) {
        self.previous_composed_zoom = rotation.is_normalized().then_some(rotation);
    }
    pub(super) fn zoom_block(&self) -> Option<&'static str> { self.zoom_block }
    pub(super) fn zoom_sample(&self) -> Option<(f64, Vec3, f32)> { self.zoom_sample }

    pub(super) fn zoom_layer(&self, stage: &Stage)
        -> Option<(crate::uc1_camera::FixedPacket, f32)>
    {
        let (at, _, _) = self.zoom_sample?;
        if at != stage.now { return None; }
        let elapsed = (stage.now * 300.).round() as i64 - self.zoom_start?;
        // CamControl type 10 defaults to 150 ticks and mode 0
        // (2dcf04..2dcf0c -> 2dd0b8). Lower stays live per 50350c.
        Some((self.zoom_packet?, crate::uc1_camera::fixed_weight(elapsed, 150)))
    }

    pub(super) fn sample_zoom(&mut self, stage: &Stage, root: Vec3, seconds: f32) {
        self.zoom_sample = None;
        self.zoom_packet = None;
        self.zoom_block = None;
        let sample = (|| {
            let birth = self.zoom_birth.ok_or("no generation-owned prior camera")?;
            if stage.uc1_fixed_view.active() || stage.camera_transition.is_some()
                || stage.restore_camera_pending || !stage.uc1_camera_shake.is_empty()
            { return Err("other camera modifier owns the frame"); }
            let profile = stage.uc1_aim_camera.as_ref().ok_or("no retail Zoom profile")?;
            let fov = stage.uc1_weapons.as_ref()
                .and_then(|bank| bank.settings.get(&self.owner.weapon))
                .ok_or("equipped original weapon profile unavailable")?.aim_hfov;
            let raw = stage.player_pad().right;
            let existing_direction = self.zoom_direction.unwrap_or(birth.direction);
            let direction = if let Some(aim) = stage.uc1_aim_settings.as_ref() {
                let aim = aim.select(None);
                let sample = self.zoom_angular.advance(aim, raw, [false; 2], seconds)
                    .ok_or("unsupported ordinary Aim3 axis sample")?;
                if raw != [0.; 2] && (self.aim_hold.is_none() || self.shot_in_zoom_owner) {
                    // The original 2cf7c0 post-fire angle has not been
                    // ported. It is zero in the before-shot history.
                    return Err("directional camera requires a before-shot AimIdle owner");
                }
                if sample.shaped == [0.; 2] {
                    existing_direction
                } else {
                    let prior = self.previous_composed_zoom.unwrap_or(birth.prior_rotation);
                    let rates = aim.ordinary_angular_rates(stage.uc1_sensitivity.value())
                        .ok_or("unavailable original Aim3 rates")?;
                    let rates = std::array::from_fn(|i| rates[i] * sample.shaped[i]);
                    let proposed = crate::uc1_aim_settings::ordinary_turn_candidate(existing_direction,
                        prior * Vec3::X, rates, 0., seconds).ok_or("invalid authored Aim3 direction")?;
                    if crate::uc1_aim_settings::primary_pitch_limit(existing_direction, proposed, 40., 40.) != Some(true) {
                        return Err("original Aim3 pitch-limited recomposition unavailable");
                    }
                    proposed
                }
            } else if raw == [0.; 2] && self.zoom_direction.is_none() {
                birth.direction
            } else {
                return Err("original Aim3 profile unavailable");
            };
            let ocean = stage.uc1_ocean_camera.then(|| (stage.now * 300.).round() as u64);
            let stock = profile.stationary_probe(root, direction, ocean)
                .ok_or("no ordinary Zoom candidate")?;
            let mut reason = None;
            self.zoom_travel.as_mut().ok_or("no continuous Zoom history")?
                .compose_obstruction(stock.eye, stock.rotation, stock.look, stock.obstruction_reference,
                    seconds, |cast| match NaughtyDogVm::uc1_zoom_world_probe(stage, cast) {
                        Ok(value) => Some(value),
                        Err(cause) => { reason = Some(cause); None }
                    })
                .map(|(eye, close)| (direction, (stage.now, eye, close), crate::uc1_camera::FixedPacket {
                    position: eye.to_array(), rotation: stock.rotation.to_array(), fov,
                }))
                .ok_or_else(|| reason.unwrap_or("invalid corrected Zoom lens"))
        })();
        self.zoom_block = sample.as_ref().err().copied();
        let sample = sample.ok();
        if sample.is_none() {
            // Unknown geometry or another owner loses history rather
            // than resuming a stale curve on a later live frame.
            self.zoom_travel = None;
        }
        if let Some((direction, receipt, packet)) = sample {
            self.zoom_direction = (direction != self.zoom_birth.unwrap().direction).then_some(direction);
            self.zoom_sample = Some(receipt);
            self.zoom_packet = Some(packet);
        }
    }

    pub(super) fn observed(&self) -> Option<(u32, u32, f32)> { self.observation }
    pub(super) fn selected(&self) -> Option<u32> {
        self.aim_hold.is_none().then_some(self.queue.action() as u32)
    }

    pub(super) fn pending_aim_hold(&self) -> bool {
        self.aim_hold.is_some() && self.neutral_aim_observation.is_none() && self.moved_aim_observation.is_none()
    }

    pub(super) fn neutral_aim_observation(&self) -> Option<(f64, f32)> {
        self.neutral_aim_observation
    }
    pub(super) fn trigger_request(&self, now: f64)
        -> Option<(crate::uc1_aimed_fire::SwitchOwner, crate::uc1_aimed_fire::AimedRequest)>
    {
        let (at, request) = self.trigger_request?;
        (at == now).then_some((self.owner, request))
    }

    pub(super) fn commit_instant_birth(&mut self, owner:crate::uc1_aimed_fire::SwitchOwner,
        now:f64, settings:crate::uc1_weapons::PrimaryFireSettings,
        rounds:&mut crate::uc1_weapons::Rounds)->bool
    {
        use crate::uc1_aimed_fire::{PrimaryDischarge,commit_loaded_discharge};
        if self.trigger_request(now).map(|(live,_)| live)!=Some(owner) { return false; }
        let accepted = commit_loaded_discharge(self.owner,PrimaryDischarge {owner,fire_mode:0},
            settings,rounds,&mut self.trigger_cooldown);
        self.shot_in_zoom_owner |= accepted;
        accepted
    }

    pub(super) fn inspect_trigger_request(&self, now: f64) -> Option<serde_json::Value> {
        let (_, request) = self.trigger_request(now)?;
        let at = now;
        let edge = match request.source {
            crate::uc1_aimed_fire::TriggerEdge::Press => "press",
            crate::uc1_aimed_fire::TriggerEdge::AutomaticHold => "automatic-hold",
        };
        Some(json!({"at":at,"edge":edge,"player_birth":request.player_birth,
            "weapon_birth":self.owner.weapon_birth,"weapon":request.weapon}))
    }

    pub(super) fn grab_tt(&self) -> Option<f32> {
        self.observation.filter(|(tag, _, _)| *tag == 1).map(|_| self.grab_tt.current)
    }

    pub(super) fn draw_offset_mix(&self) -> Option<[f32; 2]> {
        self.observation.and_then(|(tag, life, _)| match tag {
            2 => Some([self.draw_offset_fade.incoming(), self.grab_tt.current]),
            3 if life != 3 => Some([self.draw_offset_fade.incoming(), self.after_draw?.additive.current]),
            _ => None,
        })
    }

    pub(super) fn inspect_after_draw(&self) -> Option<serde_json::Value> {
        let current=self.after_draw?;
        Some(json!({"alternate":current.replacement.key(),"tt":current.alternate.current,
            "additive_tt":current.additive.current,"retire_routes":current.retiring()}))
    }

    pub(super) fn owns_current_slot(&self, s: &Session) -> bool {
        // A player birth and real ProcessWeapon generation must survive
        // together. A script may also move the same pistol out of this
        // switch without constructing a replacement (explicit holster).
        Some(self.owner.player_birth) == s.stage.primary_death.live
            && Some(self.owner.weapon_birth) == s.uc1_sidearm_birth
            && s.uc1_sidearm.is_some_and(|gun| gun.player_birth == self.owner.player_birth
                && gun.weapon == self.owner.weapon)
            && s.game.as_ref().is_some_and(|game| {
                let inventory = &game.rt.inner;
                inventory.current_weapon == Some(self.owner.weapon)
                    && inventory.weapons.contains_key(&self.owner.weapon)
                    && inventory.holstered != self.queue.wrist_mounted()
            })
            && s.stage.player_health.value > 0. && s.death.is_none()
    }

    fn new(owner: crate::uc1_aimed_fire::SwitchOwner) -> Option<Self> {
        Some(Self { owner, queue: crate::uc1_aimed_fire::StockSwitch::start_aiming(owner, 2, 0)?,
            previous: None, leaf: None, observation: None,
            grab_tt: crate::uc1_aimed_fire::LayerTt {current: 0., goal: 0., duration: 0.},
            draw_offset_fade: Default::default(), partial_route:None, after_draw:None,
            after_draw_suspended:false, aim_hold:None,
            neutral_aim_clock:None, neutral_aim_observation:None,
            trigger_request:None, trigger_cooldown:-10., zoom_birth: None, zoom_travel: None, zoom_sample: None, zoom_start: None, zoom_packet: None, zoom_angular: Default::default(), zoom_direction: None, preceding_aim_pose: None, moved_aim_observation: None, previous_composed_zoom: None, shot_in_zoom_owner: false, zoom_block: None })
    }

    fn sample(&mut self, action: crate::uc1_aimed_fire::StockSwitchAction,
        seconds: f32, original_leaf: crate::uc1_aimed_fire::OneShotDrawMotion,
        definition: &crate::uc1_weapons::Weapon,
    ) -> Option<(crate::uc1_aimed_fire::SwitchGraphSample, Option<crate::uc1_aimed_fire::SwitchEffect>)> {
        use crate::uc1_aimed_fire::{StockSwitchAction as Tag, SwitchGraphSample, draw_completes_lifecycle};
        if !seconds.is_finite() || seconds <= 0.
            || action != self.queue.action() || action == Tag::AfterDraw {
            return None;
        }
        // New selection publishes its authored phase zero, while an
        // existing leaf advances on the current simulation clock.
        if self.previous == Some(action) {
            if !self.leaf.as_mut()?.update(seconds) { return None; }
            if !self.grab_tt.step(seconds) { return None; }
            if action == Tag::Draw && !self.draw_offset_fade.advance(seconds) { return None; }
        } else {
            self.leaf = Some(original_leaf);
            self.previous = Some(action);
            if action == Tag::Grab {
                // A fresh unmounted who has no existing sidearm action
                // owns neither arm bank initially. 311058's -1 priority,
                // absent TT and absent child use real miss values.
                self.partial_route = crate::uc1_aimed_fire::current_draw_graph_routes(
                    u32::MAX, |_| Some(-1.), |_| Some(false)).map(|x|x.0);
                // 323ae0 (partial) / 323b3c (additive) use FadeInLayer
                // at 0.2 seconds. LocoAnimContext initializes both TT
                // slots to zero (377cf0), not full opacity.
                self.grab_tt.retarget(1., f32::from_bits(0x3e4c_cccd));
            }
        }
        let (phase, done) = self.leaf?.motiontree();
        let lifecycle = match action {
            Tag::Grab => if done == 1. { 3 } else { 1 },
            Tag::Draw => draw_completes_lifecycle(1, phase, Some(definition))?,
            Tag::AfterDraw => return None,
        };
        let sample = SwitchGraphSample { owner: self.owner, action,
            lifecycle, result_08: phase, result_0c: done };
        self.observation = Some((action as u32, lifecycle, phase));
        let effect = self.queue.advance(self.owner, sample);
        Some((sample, effect))
    }

    fn sample_after_draw(&mut self, seconds: f32, ports: ([u32;2],f32)) -> Option<f32> {
        use crate::uc1_aimed_fire::{DrawGraphRoute, StationaryAfterDraw, current_draw_graph_routes};
        if !seconds.is_finite() || seconds <= 0. || self.after_draw_suspended { return None; }
        if let Some(tail) = self.after_draw.as_mut() {
            if !tail.advance(seconds) || !self.leaf.as_mut()?.update(seconds)
                || !self.draw_offset_fade.advance(seconds) {
                // Keep the diagnostic record, never reuse an old pose.
                self.observation = None;
                return None;
            }
            if tail.retiring().is_some() {
                // Native 312bc4 lifecycle edge is reached. Its follow-on
                // pass (31c03c→31c0f8) and fully composed AimIdle are not
                // this child-fade slice: don't use the previous muzzle.
                let (phase,_)=self.leaf?.motiontree();
                self.observation=Some((3,3,phase));
                return None;
            }
        } else {
            // Native tag3 init is only on the immediately preceding
            // live Draw output, not after Q withdrawal or another pose.
            if self.observation.is_none_or(|(tag,_,_)| tag!=2) { return None; }
            let prior = self.partial_route?;
            let (current,_) = current_draw_graph_routes(
                if prior == DrawGraphRoute::E2b990b9 { 0xc4 } else { u32::MAX },
                |lane| Some(if prior==lane {1.} else {-1.}),
                |lane| Some(prior==lane))?;
            self.after_draw=Some(StationaryAfterDraw::new(current,self.grab_tt,ports.0,ports.1)?);
            // Tag3 changes the layer controllers, not Draw's CD child
            // clock. Continue sampling that same resident instance.
            self.leaf.as_mut()?.update(seconds);
            self.draw_offset_fade.advance(seconds);
        }
        let (phase,_)=self.leaf?.motiontree();
        self.observation=Some((3,1,phase));
        Some(phase)
    }
}

#[derive(Clone, Copy)]
struct SwitchPose<'a> {
    base: &'a str,
    partial: &'a crate::anim::Clip,
    delta: &'a crate::anim::Clip,
    leaf: crate::uc1_aimed_fire::OneShotDrawMotion,
    art_duration: f32,
}

impl<'a> SwitchPose<'a> {
    fn read(s: &'a Session, action: crate::uc1_aimed_fire::StockSwitchAction)
        -> Option<Self>
    {
        use crate::{uc1_aimed_fire::StockSwitchAction as Tag, uc1_player_graph::PistolPose as Motion};
        let (partial, delta) = match action {
            Tag::Grab => (Motion::GrabTwoArms, Motion::GrabFastAdd),
            Tag::Draw => (Motion::DrawTwoArms, Motion::DrawAddTwoArms),
            Tag::AfterDraw => return None,
        };
        if !s.uc1_stationary_draw_ports { return None; }
        let (rig, clips) = s.player_rig.as_ref()?.as_ref()?;
        let lookup = |motion| {
            let (_, name) = s.uc1_pistol_motions.iter().find(|(m,_)| *m == motion)?;
            clips.iter().find(|c| &c.name == name && c.hierarchy == rig.hash
                && c.unsupported.is_empty() && !c.looping && c.phase_frames > 0
                && c.fps.is_finite() && c.fps > 0.)
        };
        let (partial, delta) = (lookup(partial)?, lookup(delta)?);
        if partial.additive || !delta.additive || partial.phase_frames != delta.phase_frames
            || partial.fps != delta.fps {
            return None;
        }
        let graph = &s.stage.uc1_aim_locomotion.as_ref()?.idle;
        let base = clips.iter().find(|c|c.name == graph.base && c.hierarchy == rig.hash
            && !c.additive && c.unsupported.is_empty())?;
        // 43cf0 supplies the truncated 30 Hz native duration; the GLB
        // still samples against its exact CD n-1 frame endpoint.
        let art_duration = partial.phase_frames as f32 / partial.fps;
        let leaf = crate::uc1_aimed_fire::OneShotDrawMotion::new(u16::try_from(partial.frames).ok()?, partial.fps)?;
        Some(Self { base: &base.name, partial, delta, leaf, art_duration })
    }
}

// Only the five already-owned stationary switch animations and the
// ancestors of r_wrist. This snapshot is not an AimReady/Fire receipt.
pub(super) struct WristPoseLibrary {
    model: crysirror_asset::pbr::PbrModel,
    wrist: usize,
    head: usize,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PosedEmitter {
    owner: crate::uc1_aimed_fire::SwitchOwner,
    at: f64,
    wrist: Mat4,
    muzzle: Vec3,
    aim_head: Vec3,
    actor_forward: Vec3,
}

impl PosedEmitter {
    pub(super) fn owned_at(self, owner: crate::uc1_aimed_fire::SwitchOwner, at: f64) -> bool {
        self.owner == owner && self.at == at
    }
    pub(super) fn primary_muzzle(self)->[f32;3] { self.muzzle.to_array() }
    pub(super) fn aim_head(self) -> [f32; 3] { self.aim_head.to_array() }
    pub(super) fn actor_forward(self) -> [f32; 3] { self.actor_forward.to_array() }
    pub(super) fn correction_wrist(self) -> [f32;3] {
        // Native targRWrist is the identity offset attachment on this
        // posed r_wrist; the separate muzzle vector is not this query origin.
        self.wrist.w_axis.truncate().to_array()
    }
    pub(super) fn inspect(self) -> serde_json::Value {
        json!({"birth":self.owner.player_birth,"weapon":self.owner.weapon,
            "weapon_birth":self.owner.weapon_birth,"at":self.at,
            "wrist":self.wrist.w_axis.truncate().to_array(),"muzzle":self.muzzle.to_array(),
            "aim_head":self.aim_head,"actor_forward":self.actor_forward})
    }
}

impl WristPoseLibrary {
    fn new(rig: &crate::skeleton::Skeleton, clips: &[crate::anim::Clip],
        names: &[&str]) -> Result<Self> {
        let mut keep = vec![false; rig.names.len()];
        for name in [WRIST, "headb"] {
            let mut joint = rig.names.iter().position(|node| node == name).context("original aim joint")?;
            let mut visited = std::collections::HashSet::new();
            loop {
                ensure!(visited.insert(joint), "cyclic original aim joint hierarchy");
                *keep.get_mut(joint).context("original aim parent")? = true;
                match *rig.parents.get(joint).context("original aim parent entry")? {
                    Some(parent) => joint = parent,
                    None => break,
                }
            }
        }
        let clips: Vec<_> = names.iter().map(|&name| {
            let mut clips = clips.iter().filter(|c|c.name == name && c.hierarchy == rig.hash);
            let clip=clips.next().context("wrist source animation")?;
            ensure!(clips.next().is_none(),"ambiguous wrist source animation");
            Ok(clip.clone())
        }).collect::<Result<_>>()?;
        let doc = scene::tracked_animation_library(&scene::Rig{ skeleton:rig, clips:&clips },Some(&keep));
        let model = crysirror_asset::pbr::load_geometry(&doc.to_glb()?,
            |_|anyhow::bail!("unexpected external wrist animation reference"))?;
        let mut wrists=model.nodes.iter().enumerate().filter(|(_,node)|node.name == WRIST);
        let (wrist,_)=wrists.next().context("published wrist node")?;
        ensure!(wrists.next().is_none(),"ambiguous skinned wrist");
        let mut heads = model.nodes.iter().enumerate().filter(|(_,node)|node.name == "headb");
        let (head, _) = heads.next().context("published aim source head node")?;
        ensure!(heads.next().is_none(), "ambiguous skinned aim source head");
        Ok(Self {model,wrist,head})
    }

    fn sample(&self, owner: crate::uc1_aimed_fire::SwitchOwner, at: f64,
        leader: u32, root: &serde_json::Value, motion: &serde_json::Value,
        catalog: &crate::uc1_weapons::Catalog, loaded_weapon_root: bool,
    ) -> Option<PosedEmitter> {
        use crysirror_asset::anim::{PoseLayer,global_pose,local_pose_with_joint_delta_mixes};
        if !at.is_finite() || !loaded_weapon_root || motion["id"].as_u64()? != u64::from(leader) {
            return None;
        }
        let native=catalog.muzzles.get(&owner.weapon)?;
        // The stock pistol's resolved native emitter is root. A named
        // emitter or animated weapon would require its own full pose.
        if native.joint.is_some() { return None; }
        let root:crysirror_scene::world::Transform=serde_json::from_value(root.clone()).ok()?;
        root.validate().ok()?;
        let root=root.matrix();
        let mut layers=Vec::new();
        let mut offsets=Vec::new();
        let mut mixes=Vec::new();
        for value in motion["animation"]["layers"].as_array()? {
            let name=value["clip"].as_str()?;
            let clip=self.model.animations.iter().find(|c|c.name == name)?;
            let time=value["time"].as_f64()? as f32;
            let weight=value["weight"].as_f64()? as f32;
            if !time.is_finite() || !weight.is_finite() { return None; }
            if value["joint_delta"].as_bool()? {
                if let Some(mix) = value.get("joint_delta_mix") {
                    mixes.push((layers.len(), serde_json::from_value::<[f32;2]>(mix.clone()).ok()?));
                }
                offsets.push(layers.len());
            }
            layers.push(PoseLayer { clip,time,weight,looping:value["looping"].as_bool()?,
                layer:u32::try_from(value["blend_layer"].as_u64()?).ok()?,
                additive:value["additive"].as_bool()? });
        }
        let global=global_pose(&self.model,&local_pose_with_joint_delta_mixes(&self.model,&layers,&offsets,&mixes));
        let wrist=root * *global.get(self.wrist)?;
        let current_weapon_root = wrist * Mount::DrawnPistol.offset();
        let muzzle=native.point_on(&["root".to_owned()],&[current_weapon_root])?;
        // OldPlayer 2c0bf0..2c0cbc registers targHead on headb with an
        // explicit local Z .07 offset; the NPC target mapper is different.
        let aim_head = (root * *global.get(self.head)?)
            .transform_point3(Vec3::Z * f32::from_bits(0x3d8f_5c29));
        let forward = root.z_axis.truncate();
        let actor_forward = Vec3::new(forward.x, 0., forward.z).try_normalize()?;
        Some(PosedEmitter {owner,at,wrist,muzzle,aim_head,actor_forward})
    }
}

impl NaughtyDogVm {
    pub(super) fn step_uc1_stationary_draw(&self, s: &mut Session, seconds: f32,
        ops: &mut Vec<serde_json::Value>, moved_projection: Option<crate::uc1_player_graph::AimProjection>) {
        use crate::uc1_aimed_fire::{SwitchEffect, SwitchOwner};
        if self.config.title().id != "uc1" { return; }
        let current = (|| {
            let (player_birth, weapon) = s.uc1_ground_aim_offer?;
            let id = s.player.as_ref()?.entity?;
            let owner = SwitchOwner { player_birth, weapon, weapon_birth:s.uc1_sidearm_birth? };
            let definition = s.stage.uc1_weapons.as_ref()?.weapons.get(&weapon)?;
            let source = s.rig_libraries.get("Player")?;
            // A directed/current externally controlled animation cannot
            // be replaced by this stationary action lane.
            if ops.iter().any(|op|op["id"] == id && op["op"] == "set_animation") { return None; }
            Some((owner, id, definition.clone(), source.clone()))
        })();
        let before = s.uc1_live_draw.take().filter(|old|old.owns_current_slot(s));
        let Some((owner, id, definition, source)) = current else {
            if let Some(mut resident) = before {
                // The original Aiming exit (1eaf44..64, +0x64 of
                // 100a9ad8 → 318f48) does not cancel states 1/2/3.
                // StopAiming branches only on 4 and 6. Suspend our
                // stationary aim-graph publication when that graph no
                // longer owns pose; do not dequeue or reattach. Which
                // *idle* replacement graph takes the live routes is a
                // separate native blend/retirement contract.
                if resident.after_draw.is_some() { resident.after_draw_suspended=true; }
                resident.neutral_aim_clock = None;
                resident.trigger_request = None;
                if seconds.is_finite() && seconds >= 0. { resident.trigger_cooldown -= seconds; }
                let held_pose = resident.neutral_aim_observation.take().is_some()
                    || resident.moved_aim_observation.take().is_some();
                resident.zoom_birth = None;
                resident.zoom_travel = None;
                resident.zoom_sample = None;
                resident.zoom_start = None;
                resident.zoom_packet = None;
                resident.zoom_angular = Default::default();
                resident.zoom_direction = None;
                resident.preceding_aim_pose = None;
                resident.moved_aim_observation = None;
                resident.previous_composed_zoom = None;
                resident.shot_in_zoom_owner = false;
                resident.zoom_block = None;
                if resident.observation.take().is_some() || held_pose {
                    Self::retire_uc1_stationary_presentation(s, ops);
                }
                s.uc1_live_draw = Some(resident);
            }
            return;
        };
        let Some(mut active) = before.filter(|active|active.owner == owner)
            .or_else(|| s.game.as_ref().filter(|g|g.rt.inner.holstered).and_then(|_|LiveDraw::new(owner)))
        else { return; };
        use crate::uc1_aimed_fire::StockSwitchAction as Tag;
        // Native type 10 is selected by Aiming's new input ownership
        // (1ecfa0..1ecfd4), not a newly constructed ProcessWeapon. A
        // different Aiming activation may reuse the same live arm queue,
        // but it must seed a separate camera from the immediately prior
        // Follow2 output. Never reseed during one continuously held aim.
        let new_camera_activation = active.previous.is_none()
            || s.stage.player_pad().pressed & crate::pad::L1 != 0;
        let pad = s.stage.player_pad();
        let neutral = pad.left == [0.;2] && pad.right == [0.;2];
        let directed_ports = moved_projection.and_then(|projection| {
            let packet = s.stage.uc1_aim_camera.as_ref()?.select(0, false);
            projection.ordinary_idle_pitch_ports(packet.pitch_limits)
        });
        active.neutral_aim_observation = None;
        active.moved_aim_observation = None;
        active.trigger_request = None;
        if seconds.is_finite() && seconds >= 0. { active.trigger_cooldown -= seconds; }
        if (neutral && active.zoom_direction.is_none() || directed_ports.is_some())
            && seconds.is_finite() && seconds >= 0. {
            if new_camera_activation {
                active.neutral_aim_clock = Some(0.);
            } else if let Some(t) = &mut active.neutral_aim_clock {
                *t += seconds;
            }
        } else {
            active.neutral_aim_clock = None;
        }
        if active.zoom_birth.is_none() && new_camera_activation {
            active.zoom_birth = s.uc1_zoom_birth_offer.filter(|(birth, weapon, _)|
                *birth == owner.player_birth && *weapon == owner.weapon).map(|(_, _, zoom)| zoom);
            active.zoom_travel = active.zoom_birth
                .and_then(|seed| crate::uc1_aim_camera::ZoomTravel::new(seed.target_offset));
            active.zoom_start = active.zoom_birth.map(|_| (s.stage.now * 300.).round() as i64);
        }
        if active.aim_hold.is_some() {
            // The non-moving, still-neutral physical activation can
            // finally expose the underlying Move graph. Native
            // SwitchWeapon slot2 sets the family bank at 31ef4c.
            // Initial AimControl uses 1e9b10 -> 1e7f50, setting
            // GRAF outputs 0 and 9 to zero (1e803c/4c). Subsequent
            // non-neutral stick input needs its own live producer;
            // recentering mid-hold cannot recreate the reset outputs.
            active.observation = None;
            if definition.action_family == 0 && active.queue.wrist_mounted()
                && let Some(time) = active.neutral_aim_clock.filter(|time| time.is_finite())
                && let Some(graph) = &s.stage.uc1_aim_locomotion
                && graph.initial_graph([0.;3]) == Some("*aim-idle*")
                && let Some(stack) = graph.idle.layers(1, directed_ports.unwrap_or([0.;2]))
            {
                let layer = |clip: &str, weight: f32, delta: bool|
                    json!({"clip":clip,"source":source,"time":time,"speed":0.,
                        "weight":weight,"target_weight":weight,"blend_layer":0,
                        "additive":delta,"joint_delta":delta,"looping":true});
                let mut layers = vec![layer(stack.base,1.,false)];
                for (clip, weight) in stack.additive {
                    if weight == 0. { continue; }
                    let full = layer(clip,1.,true);
                    if weight == 1. {
                        layers.push(full);
                    } else {
                        // A pitch port is one weighted inner joint-local
                        // delta, not an independent outer layer. The
                        // existing sibling pair selects the same pitch
                        // delta at 100%, then applies its port strength
                        // against identity before composing with base.
                        let mut weighted = full.clone();
                        weighted["joint_delta_mix"] = json!([1.,weight]);
                        layers.extend([full,weighted]);
                    }
                }
                ops.push(json!({"op":"set_animation","id":id,"animation":{"layers":layers}}));
                if let Some(ports) = directed_ports {
                    active.moved_aim_observation = Some((s.stage.now, time, ports));
                } else {
                    active.neutral_aim_observation = Some((s.stage.now, time));
                }
                // Consumes the current physical Pad (not menu or script).
                // 31bfbc transitioned this same, now-wrist-mounted
                // controller to state 3; 31be18 selected requested slot 2.
                // Next: 316d38 needs the composed native camera and
                // 619ea8 needs its target before ProcessWeapon can fire.
                if let Some(sidearm) = s.uc1_sidearm {
                    let tick = crate::uc1_aimed_fire::AimingTick {
                        player_birth:owner.player_birth, weapon_id:owner.weapon,
                        look_around:false, controller:crate::uc1_aimed_fire::FireGate {
                            selected_slot:2, cooldown:active.trigger_cooldown, state:3, guarded_state:None,
                        }
                    };
                    active.trigger_request = tick.request(pad, sidearm, &definition)
                        .map(|request|(s.stage.now,request));
                }
            }
            s.uc1_live_draw = Some(active);
            return;
        }
        if active.observation.is_some_and(|(tag, life, _)| tag == 3 && matches!(life, 2 | 3))
            && let Some((phase, done)) = active.leaf.map(|leaf| leaf.motiontree())
            && let Some((_, lifecycle, _)) = active.observation
            && let Some(next) = active.queue.hand_off_after_draw(owner,
                crate::uc1_aimed_fire::SwitchGraphSample { owner, action:Tag::AfterDraw,
                    lifecycle, result_08:phase, result_0c:done })
        {
            active.aim_hold = Some(next);
            active.observation = None;
            s.uc1_live_draw = Some(active);
            return;
        }
        let selected = active.queue.action();
        let pose_action = if selected == Tag::AfterDraw { Tag::Draw } else { selected };
        let outgoing = if pose_action == Tag::Draw {
            let Some(outgoing) = SwitchPose::read(s, Tag::Grab) else {
                // Do not attach or replace the clip without the authored
                // outgoing child of this stationary graph.
                active.observation = None;
                s.uc1_live_draw = Some(active);
                return;
            };
            Some(outgoing)
        } else { None };
        if let Some(pose) = SwitchPose::read(s, pose_action)
            && let Some((phase,effect)) = if selected == Tag::AfterDraw {
                let result = s.uc1_stationary_after_draw
                    .and_then(|ports| active.sample_after_draw(seconds,ports))
                    .map(|phase|(phase,None));
                if result.is_none() && active.after_draw.is_none() { active.observation=None; }
                result
            } else {
                active.sample(selected, seconds, pose.leaf, &definition)
                    .map(|(sample,effect)|(sample.result_08,effect))
            } {
            // The authored no-arms base lies below the selected arm
            // track and its original joint-local CD1.6 offset. The
            // wider aim pitch stack stays unowned here.
            let time = phase * pose.art_duration;
            let arm_weight = active.grab_tt().unwrap_or(1.);
            let layer = |clip: &str, sample: f32, blend_layer: u32, weight: f32, additive: bool, joint_delta: bool, looping: bool|
                json!({"clip":clip,"source":source,"time":sample,"speed":0.,
                    "weight":weight,"target_weight":weight,"blend_layer":blend_layer,"additive":additive,
                    "joint_delta":joint_delta,"looping":looping});
            let mut layers = vec![layer(pose.base, 0., 0, 1., false, false, true)];
            if let (Some(mix), Some(outgoing)) = (active.draw_offset_mix(), outgoing) {
                // 323728 snaps only the partial TT to 1. 323750 creates
                // a child fader inside the already fading additive layer.
                // The latter still uses its independent 0.2s Grab TT.
                let mut incoming = layer(&pose.delta.name, time, 1, 1., true, true, false);
                incoming["joint_delta_mix"] = json!(mix);
                layers.extend([
                    layer(&pose.partial.name, time, 1, 1., false, false, false),
                    layer(&outgoing.delta.name, outgoing.art_duration, 1, 1., true, true, false),
                    incoming,
                ]);
            } else {
                layers.extend([
                    layer(&pose.partial.name, time, 1, arm_weight, false, false, false),
                    layer(&pose.delta.name, time, 1, arm_weight, true, true, false),
                ]);
            }
            ops.push(json!({"op":"set_animation","id":id,"animation":{"layers":layers}}));
            if let Some(SwitchEffect::AttachToWrist(owner)) = effect {
                s.uc1_draw_action = Some(DrawAction { owner, lane: 1, tag: selected as u32 });
            }
        }
        s.uc1_live_draw = Some(active);
    }

    pub(super) fn publish_uc1_posed_emitter(&self, s: &mut Session, ops: &[serde_json::Value]) {
        if self.config.title().id != "uc1" { return; }
        s.uc1_posed_emitter=None;
        let Some(draw)=s.uc1_live_draw.as_ref().filter(|draw| draw.owns_current_slot(s)
            && (draw.observed().is_some_and(|(tag,life,_)|tag == 2 || (tag==3 && life==1))
                || draw.neutral_aim_observation().is_some_and(|(at,_)|at==s.stage.now)
                || draw.moved_aim_observation().is_some_and(|(at,_,_)|at==s.stage.now))) else { return; };
        let Some((wrist,hero,birth))=s.uc1_wrist.instance.filter(|_|s.uc1_wrist.visible) else { return; };
        let owner=draw.owner;
        if birth!=owner.player_birth || s.player.as_ref().and_then(|p|p.entity)!=Some(hero) {
            return;
        }
        let Some(command)=ops.iter().rev().find(|op|op["id"]==hero && op["op"]=="set_animation") else { return; };
        let Some(pose_layers)=command["animation"]["layers"].as_array() else { return; };
        let Some(root)=ops.iter().rev().find(|op|op["id"]==hero && op["op"]=="set_transform")
            .map(|op|&op["transform"]) else { return; };
        if ops.iter().any(|op|op["id"]==hero && op["op"]=="set_node_pose")
            || ops.iter().any(|op|op["id"]==wrist && op["op"]=="set_node_pose") {
            // Do not use a pre-override CPU skeleton for the emitter.
            return;
        }
        let Some(source)=s.rig_libraries.get("Player") else { return; };
        let neutral_aim = draw.neutral_aim_observation().is_some_and(|(at,_)|at==s.stage.now);
        let moved_aim = draw.moved_aim_observation().is_some_and(|(at,_,_)|at==s.stage.now);
        if !(moved_aim && matches!(pose_layers.len(), 2..=4)
            || matches!((neutral_aim,pose_layers.len()), (false,3 | 4) | (true,2)))
            || pose_layers.iter().any(|layer|layer["source"].as_str()!=Some(source.as_str())) {
            return;
        }
        let Some(mut names) = pose_layers.iter().map(|layer| layer["clip"].as_str()).collect::<Option<Vec<_>>>() else {return;};
        names.dedup();
        if (neutral_aim || moved_aim) && let Some(triple) = s.stage.uc1_aim_locomotion.as_ref().and_then(|g|g.idle.lane(1)) {
            for name in triple {
                if !names.contains(&name) { names.push(name); }
            }
        }
        if s.uc1_wrist_pose.as_ref().is_none_or(|cache|
            names.iter().any(|name| !cache.model.animations.iter().any(|clip| clip.name == *name)))
        {
            let result=(||->Result<_>{
                let (rig,clips)=s.player_rig.as_ref().and_then(|r|r.as_ref()).context("playing wrist rig")?;
                WristPoseLibrary::new(rig,clips,&names)
            })();
            match result {
                Ok(rig)=>s.uc1_wrist_pose=Some(rig),
                Err(error)=>{s.stage.log(format!("UC1 posed sidearm: {error:#}"));return;}
            }
        }
        if let Some(rig)=&s.uc1_wrist_pose && let Some(catalog)=&s.stage.uc1_weapons {
            // A visible wrist instance already proved the original weapon
            // drawable has its rig root; no weapon motion is running here.
            s.uc1_posed_emitter=rig.sample(owner,s.stage.now,hero,root,command,catalog,true);
            if (neutral_aim || moved_aim) && let Some(draw) = s.uc1_live_draw.as_mut() {
                draw.preceding_aim_pose = s.uc1_posed_emitter;
            }
        }
    }

    fn retire_uc1_stationary_presentation(s: &Session, ops: &mut Vec<serde_json::Value>) {
        let Some(id) = s.player.as_ref().and_then(|p| p.entity) else { return; };
        if !s.player.as_ref().is_some_and(|p|p.controls) || s.player_hidden
            || s.journal.is_some() || s.movie_orders.video().is_some() || s.ui.is_some()
            || s.stage.animations.get(&sid("player")).is_some_and(|a|a.owns_primary_skill(s.stage.now))
            || ops.iter().any(|op|op["id"] == id && op["op"] == "set_animation") { return; }
        let Some(idle) = s.uc1_neutral_idle.as_ref() else { return; };
        let Some(source) = s.rig_libraries.get("Player") else { return; };
        ops.push(json!({"op":"set_animation","id":id,"animation":{"layers":[
            {"clip":idle.base,"source":source,"looping":true},
            {"clip":idle.delta,"source":source,"weight":idle.overlay_weight,"target_weight":idle.overlay_weight,
                "additive":true,"joint_delta":true,"looping":true}
        ]}}));
    }
}

impl NaughtyDogVm {
    pub(super) fn publish_uc1_primary_fire_clip(
        s:&Session, ops:&mut Vec<serde_json::Value>,
    ) {
        let Some((at,owner,Ok(_)))=s.uc1_instant_birth else {return};
        let Some((id,leader,player_birth))=s.uc1_wrist.instance else {return};
        if at!=s.stage.now || player_birth!=owner.player_birth || !s.uc1_wrist.visible
            || s.uc1_sidearm_birth!=Some(owner.weapon_birth)
            || s.player.as_ref().and_then(|p|p.entity)!=Some(leader)
        { return; }
        let Some(sidearm)=s.uc1_sidearm.filter(|gun|gun.player_birth==player_birth && gun.weapon==owner.weapon) else { return; };
        let Some(def)=s.stage.uc1_weapons.as_ref().and_then(|cat|cat.weapons.get(&owner.weapon)) else {return};
        // ProcessWeapon +664 drives the visual update after the
        // committed discharge. 61e03c..61e0a8 chooses the mounted
        // weapon rig's clip using the current loaded/mode-0 record.
        // Keep the upright wrist attachment; this is not a player
        // recoil graph, a muzzle flash, or an unowned dry-fire.
        let Some(clip)=((sidearm.rounds.loaded==0).then(||def.empty_clip.as_deref()).flatten()
            .or(def.fire_clip.as_deref()))
        else {return};
        ops.push(json!({"op":"set_animation","id":id,"animation":{"follow":leader,"attach":WRIST,
            "layers":[{"clip":clip,"time":0.,"speed":1.,"weight":1.,"target_weight":1.,"looping":false}]}}));
    }

    pub(super) fn serve_uc1_player_sidearm(&self, host: &mut dyn HostServices, s: &mut Session,
        ops: &mut Vec<serde_json::Value>) -> Result<()> {
        if self.config.title().id != "uc1" { return Ok(()) }
        let current=s.uc1_draw_action.take();
        let form = (|| {
            // Proven domain: the opening sequence's stock pistol controller,
            // its living primary Player, and the registered diving-suit rig.
            // 2c1ca4 -> 329eb0 creates the original weak weapon handles.
            // 32a588 reads the primary row; 32a6ec births its weapon and
            // 32a758/32a75c retain its weak handle at controller +0x24/28.
            // 32a3c8..32abdc applies the gun_holster frame to that pistol
            // starting path. No visual is synthesized from another slot.
            let inventory = &s.game.as_ref()?.rt.inner;
            let p = s.player.as_ref()?;
            let owner = s.stage.primary_death.live?;
            let sidearm = s.uc1_sidearm.filter(|gun| gun.player_birth == owner)?;
            let weapon = sidearm.weapon;
            if inventory.current_weapon != Some(weapon)
                || !inventory.weapons.contains_key(&weapon)
                || !p.controls || s.player_hidden || s.stage.player_health.value <= 0.
                || s.journal.is_some() || s.movie_orders.video().is_some() || s.ui.is_some()
                || s.plan.as_ref()?.level != "dive-boat" || s.death.is_some()
                || s.stage.animations.get(&sid("player")).is_some_and(|a| a.owns_primary_skill(s.stage.now))
            {
                return None;
            }
            let leader = p.entity?;
            let root = ops.iter().rev().find(|op| op["op"] == "set_transform" && op["id"] == leader)
                .map(|op| op["transform"].clone())
                .unwrap_or_else(|| json!({"translation":p.position,
                    "rotation_degrees":[0., p.yaw.to_degrees(), 0.], "scale":[1.,1.,1.]}));
            let live_slot = crate::uc1_aimed_fire::SwitchOwner {
                player_birth: owner, weapon, weapon_birth: s.uc1_sidearm_birth?,
            };
            let attach = inventory.holstered && current.is_some_and(|action| action.attaches(live_slot));
            Some((weapon, leader, owner, root, inventory.holstered && !attach, attach))
        })();
        let hide = |visual: &mut PlayerVisual, ops: &mut Vec<serde_json::Value>| {
            if let Some((id, _, _)) = visual.instance && visual.visible {
                ops.push(json!({"op":"set_visible","id":id,"visible":false}));
                visual.visible = false;
            }
        };
        let Some((weapon, leader, owner, root, holstered, attach)) = form else {
            hide(&mut s.uc1_hip, ops);
            hide(&mut s.uc1_wrist, ops);
            return Ok(());
        };
        if attach {
            // Publish the completed ownership transition before HUD or pose
            // consumers. An absent/wrong current action leaves it stowed.
            s.game.as_mut().expect("checked living UC1 player game owner").rt.inner.holstered=false;
        }
        let visual = if holstered {
            hide(&mut s.uc1_wrist, ops);
            &mut s.uc1_hip
        } else {
            hide(&mut s.uc1_hip, ops);
            &mut s.uc1_wrist
        };
        if visual.unavailable { return Ok(()); }
        let joint = if holstered { HIP } else { WRIST };
        let name = if holstered { "uc1-hip:9mm-shooter" } else { "uc1-wrist:9mm-shooter" };
        let attach = |id| json!({"op":"set_animation","id":id,"animation":{
            "follow":leader, "attach":joint, "layers":[] }});
        let id = if let Some((id, old_leader, birth)) = visual.instance {
            if (old_leader, birth) != (leader, owner) {
                ops.push(attach(id));
                visual.instance = Some((id, leader, owner));
            }
            if !visual.visible {
                ops.push(json!({"op":"set_visible","id":id,"visible":true}));
            }
            id
        } else {
            let asset = (|| -> Result<VfsPath> {
                let (rig, _) = s.player_rig.as_ref().and_then(|r| r.as_ref())
                    .context("UC1 live player rig")?;
                let defs = s.stage.uc1_weapons.as_ref().context("UC1 native weapon table")?;
                let source = defs.weapons.get(&weapon).context("UC1 player pistol definition")?;
                let profile = *defs.settings.get(&weapon).context("UC1 player pistol profile")?;
                let (mut doc, weapon_rig) = drawable(&s.actors, source, MAX_TEXTURE)?
                    .context("UC1 player pistol has no art group")?;
                let mount = if holstered { Mount::Hip(profile) } else { Mount::DrawnPistol };
                bind_mount(&mut doc, rig, &weapon_rig, mount)?;
                let bytes = doc.to_glb()?;
                ensure!(bytes.len() <= MODEL_LIMIT, "UC1 player pistol GLB too large");
                s.next_model += 1;
                Ok(host.upload_model(self.client, 0x4e44_0000 + s.next_model, &bytes)?)
            })();
            let asset = match asset {
                Ok(asset) => asset,
                Err(e) => {
                    s.stage.log(format!("UC1 player pistol presentation: {e:#}"));
                    visual.unavailable = true;
                    return Ok(());
                }
            };
            s.next_model += 1;
            let id = 0x100 + s.next_model;
            ops.push(json!({"op":"spawn","entity":{"id":id,"name":name,
                "transform":root, "geometry":{"kind":"scene","asset":asset.relative()}}}));
            ops.push(attach(id));
            s.entities.push((id, asset));
            visual.instance = Some((id, leader, owner));
            id
        };
        if visual.transform.as_ref() != Some(&root) {
            ops.push(json!({"op":"set_transform","id":id,"transform":root}));
            visual.transform = Some(root);
        }
        visual.visible = true;
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct PirateVisual {
    instance: Option<(u32, u32, u64)>,
    visible: bool,
    unavailable: bool,
    transform: Option<serde_json::Value>,
}

impl NaughtyDogVm {
    pub(super) fn serve_uc1_pirate_weapons(&self, host: &mut dyn HostServices, s: &mut Session,
        ops: &mut Vec<serde_json::Value>) -> Result<()> {
        if self.config.title().id != "uc1" { return Ok(()) }
        // Only these audited ProcessNpc births are mounted. The retail
        // class-1 pirate models do not register the class-5/6 holster
        // (3ae220..3ae764 followed by 3b21b0..3b21d4); 3cf658 then takes
        // its non-holstered branch and 3cf7c0 names rightHand. This is not
        // Drake's socket, or a request to put a weapon on dormant templates.
        let actors: std::collections::BTreeSet<_> = s.stage.uc1_swimmer_profiles.keys()
            .chain(s.stage.uc1_jungle_profiles.keys()).chain(s.uc1_pirate_weapons.keys()).copied().collect();
        let mut visuals = std::mem::take(&mut s.uc1_pirate_weapons);
        for actor in actors {
            let form = (|| {
                if !s.stage.uc1_swimmer_profiles.contains_key(&actor)
                    && !s.stage.uc1_jungle_profiles.contains_key(&actor) { return None; }
                let gun = s.stage.uc1_npc_controls.get(&actor)?.initial_weapon?;
                let record = s.stage.spawners.get(&actor)?;
                if gun.id != sid("pistol-semi-a") || record.process_type != sid("pirate")
                    || !s.stage.visible.contains(&actor) || !s.stage.uc1_npc_control_ready(actor)
                { return None; }
                let [leader] = s.stage.entities.get(&actor)?.as_slice() else { return None; };
                if !s.stage.object_navigation.owns(actor, *leader) { return None; }
                let RigRef::Own(art) = s.entity_rigs.get(leader)? else { return None; };
                // Checked set of original class-1 models; do not treat
                // missing evidence for arbitrary NPC outfits as Drawn.
                if !matches!(art.as_str(), "pir-smg-2a" | "pir-smg-2b" | "pir-smg-3a" |
                    "pir-smg-4a" | "pir-smg-6a" | "pir-smg-7a" | "pir-smg-9a" | "pir-smg-10a")
                { return None; }
                let root = ops.iter().rev().find(|op| op["id"] == *leader && op["op"] == "set_transform")
                    .map(|op| op["transform"].clone()).or_else(|| {
                        let (p, q) = s.stage.locator(actor)?;
                        let (x,y,z) = Quat::from_array(q).to_euler(glam::EulerRot::XYZ);
                        Some(json!({"translation":p,"rotation_degrees":[x.to_degrees(),y.to_degrees(),z.to_degrees()],
                            "scale":[1.,1.,1.]}))
                    })?;
                Some((gun.id, *leader, s.stage.binding_generation(actor), art.clone(), record.name.clone(), root))
            })();
            let Some((weapon, leader, generation, art, name, root)) = form else {
                if let Some(v) = visuals.get_mut(&actor)
                    && let Some((id, _, _)) = v.instance && v.visible {
                    ops.push(json!({"op":"set_visible","id":id,"visible":false}));
                    v.visible = false;
                }
                continue;
            };
            let v = visuals.entry(actor).or_default();
            if v.unavailable { continue; }
            let attach = |id| json!({"op":"set_animation","id":id,"animation":{
                "follow":leader,"attach":PIRATE_HAND,"layers":[]}});
            let id = if let Some((id, old_leader, old_generation)) = v.instance {
                if (leader, generation) != (old_leader, old_generation) {
                    ops.push(attach(id));
                    v.instance = Some((id, leader, generation));
                }
                if !v.visible { ops.push(json!({"op":"set_visible","id":id,"visible":true})); }
                id
            } else {
                let loaded = (|| -> Result<VfsPath> {
                    let defs = s.stage.uc1_weapons.as_ref().context("UC1 weapon catalog")?;
                    let gun = defs.weapons.get(&weapon).context("UC1 pirate inventory visual")?;
                    let rig = s.own_rigs.get(&art).context("UC1 pirate own rig")?;
                    let (mut doc, stock) = drawable(&s.actors, gun, MAX_TEXTURE)?
                        .context("UC1 pirate pistol drawable")?;
                    bind_mount(&mut doc, rig, &stock, Mount::PirateHand)?;
                    let bytes = doc.to_glb()?;
                    ensure!(bytes.len() <= MODEL_LIMIT, "UC1 pirate weapon GLB too large");
                    s.next_model += 1;
                    Ok(host.upload_model(self.client, 0x4e44_0000 + s.next_model, &bytes)?)
                })();
                let asset = match loaded {
                    Ok(asset) => asset,
                    Err(e) => {
                        s.stage.log(format!("UC1 {name} hand drawable: {e:#}"));
                        v.unavailable = true;
                        continue;
                    }
                };
                s.next_model += 1;
                let id = 0x100 + s.next_model;
                ops.push(json!({"op":"spawn","entity":{"id":id,"name":format!("uc1-pirate-held/{name}"),
                    "transform":root,"geometry":{"kind":"scene","asset":asset.relative()}}}));
                ops.push(attach(id));
                s.entities.push((id, asset));
                v.instance = Some((id, leader, generation));
                v.transform = Some(root.clone());
                id
            };
            if v.transform.as_ref() != Some(&root) {
                ops.push(json!({"op":"set_transform","id":id,"transform":root}));
                v.transform = Some(root);
            }
            v.visible = true;
        }
        s.uc1_pirate_weapons = visuals;
        Ok(())
    }
}

#[test]
#[ignore = "requires the installed BCUS98103 EBOOT"]
fn uc1_retail_current_action_tag_is_not_the_animation_state() -> Result<()> {
    let disc=std::path::PathBuf::from(std::env::var_os("ND_UC1_MAIN").context("set ND_UC1_MAIN")?);
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileExt;
        let source=std::fs::File::open(disc.join("../../EBOOT.elf"))?;
        for (address,expected) in [
            // Read current action of lane 1 on the owning sequencer.
            (0x31bc98,0x3880_0001u32), (0x31bca4,0x4bdd_c67d),
            (0xf835c,0x4800_11ed), (0xf955c,0x8129_0004),
            // Numbered action tags set before each queue insertion.
            (0x31ff1c,0x3880_0001), (0x31ff24,0x4bdd_8a25),
            (0x31ffc8,0x4bdd_88f1), (0x31ffd4,0x3880_0002), (0x31ffd8,0x4bdd_8971),
            (0xf89b4,0x935f_000c), (0xf8940,0x9169_0008),
            // Compare the queued tag, not +4 where playback state lives.
            (0x31be04,0x8009_0008), (0x31be08,0x2f80_0002),
            (0xfa034,0x917f_0004), (0xfa078,0x917f_0004),
        ] {
            let mut word=[0;4];
            source.read_exact_at(&mut word,address-0x10000)?;
            assert_eq!(u32::from_be_bytes(word),expected,"original draw gate at {address:#x}");
        }
    }
    Ok(())
}
