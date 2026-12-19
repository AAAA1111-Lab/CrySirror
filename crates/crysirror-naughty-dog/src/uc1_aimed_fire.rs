// SPDX-License-Identifier: MPL-2.0
//! Original UC1 Aiming tick's R1 request and stock firing admission.
//! Live draw ownership, native aim geometry and initial ProcessWeapon discharge.
#![allow(dead_code)] // The original live aiming controller is the next caller.

use crate::pad::{Pad, uc1_native_buttons};
use crate::uc1_weapons::{Sidearm, Weapon};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TriggerEdge { Press, AutomaticHold }

/// Original Aiming updating the same held-weapon incarnation. This is
/// established by its owning live state, never constructed from L1 alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AimingTick {
    pub(crate) player_birth: u64,
    pub(crate) weapon_id: u32,
    /// Aiming instance +0x14: LookAround mode from native held L2
    /// (1ebae0/1ece40 -> 2ade50), not a weapon draw or camera fade.
    pub(crate) look_around: bool,
    pub(crate) controller: FireGate,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AimedRequest {
    pub(crate) source: TriggerEdge,
    pub(crate) player_birth: u64,
    pub(crate) weapon: u32,
}

impl AimingTick {
    /// 1ed3c0..1ed40c/1ed8d0: native filtered pressed field first; only
    /// an automatic live primary-mode WeaponDef (+0x18 == 1; 3129e0
    /// -> 617968) can continue from the separate held field. 317870
    /// consults the controller before entering the aimed fire route. A
    /// request here still needs the original muzzle, event and contacts.
    pub(crate) fn request(self, pad: Pad, owner: Sidearm, definition: &Weapon)
        -> Option<AimedRequest>
    {
        const R1: u32 = 0x400;
        if self.look_around || self.player_birth == 0 || self.player_birth != owner.player_birth
            || self.weapon_id == 0 || self.weapon_id != owner.weapon
            || self.weapon_id != crate::dc::sid(&definition.name) || !self.controller.accepts()
        {
            return None;
        }
        let source = if uc1_native_buttons(pad.pressed) & R1 != 0 {
            TriggerEdge::Press
        } else if uc1_native_buttons(pad.held) & R1 != 0 && definition.primary_automatic {
            TriggerEdge::AutomaticHold
        } else { return None; };
        Some(AimedRequest { source, player_birth: self.player_birth, weapon: self.weapon_id })
    }
}

#[test]
fn stock_aimed_trigger_separates_press_hold_same_owner_and_lookaround() {
    use crate::{dc::sid, pad::{R1, L1, R2}, uc1_weapons::Rounds};
    let rounds = Rounds { loaded: 0, reserve: 16 };
    let semi = Weapon { name: "pistol-semi-a".into(), shot_kind: 0, action_family: 0,
        primary_automatic: false, visual: None, fire_clip: None, empty_clip: None };
    let automatic = Weapon { name: "pistol-full-b".into(), shot_kind: 0, action_family: 3,
        primary_automatic: true, ..semi.clone() };
    let current = Sidearm { player_birth: 7, weapon: sid(&semi.name), rounds };
    let controller = FireGate { selected_slot: 2, cooldown: 0., state: 0, guarded_state: None };
    let aim = AimingTick { player_birth: 7, weapon_id: current.weapon, look_around: false, controller };
    let held = Pad { held: R1 | L1, ..Pad::default() };
    let pressed = Pad { pressed: R1 | L1, ..held };
    assert_eq!(aim.request(pressed, current, &semi), Some(AimedRequest {
        source: TriggerEdge::Press, player_birth: 7, weapon: current.weapon,
    }), "an admitted press may later reach the separate empty-gun branch");
    assert!(aim.request(held, current, &semi).is_none());
    assert!(aim.request(Pad { pressed: R2, ..held }, current, &semi).is_none());
    assert!(AimingTick { look_around: true, ..aim }.request(pressed, current, &semi).is_none());
    assert!(AimingTick { controller: FireGate { cooldown: 0.05, ..controller }, ..aim }
        .request(pressed, current, &semi).is_none());
    assert!(aim.request(pressed, Sidearm { player_birth: 8, ..current }, &semi).is_none());
    assert!(aim.request(pressed, current, &automatic).is_none());
    let owner = Sidearm { weapon: sid(&automatic.name), ..current };
    let live = AimingTick { weapon_id: owner.weapon, ..aim };
    assert_eq!(live.request(held, owner, &automatic).map(|x| x.source),
        Some(TriggerEdge::AutomaticHold));
    assert_eq!(live.request(pressed, owner, &automatic).map(|x| x.source),
        Some(TriggerEdge::Press));
}


/// These are already-computed values from the *current* controller.
/// State/control data without a current owner is not a valid snapshot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FireGate {
    /// WeaponController +0x48: slot selector, not weapon family or fire mode.
    pub(crate) selected_slot: u32,
    /// WeaponController +0x88. Active update owns advance; this only reads.
    pub(crate) cooldown: f32,
    /// WeaponController +0x98. Read the native value, not a host enum.
    pub(crate) state: u32,
    /// State 6 alone needs this additional owner query. The scalars must
    /// be sampled as a group from the same process used by the controller.
    pub(crate) guarded_state: Option<GuardedState>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GuardedState {
    /// WeaponController +0x94 enables the native global selector query.
    /// Compare its actual result; no guessed difficulty or profile default.
    pub(crate) global_gate: bool,
    pub(crate) global_selector: Option<u32>,
    /// Virtual scalar queries 9352ee46, e2b990b9, 901059d7, in that order.
    pub(crate) scalars: [f32; 3],
}

impl FireGate {
    /// BCUS98103 WeaponController vtable 100a9ad8 +0xb0 → descriptor
    /// 7ba970 → 312d08, called by the actual Fire() path at 31b2cc.
    /// The unsigned comparison followed by bf cr7.gt rejects +0x48 <= 1.
    /// Admission is independent of ammo availability or simulation output.
    pub(crate) fn accepts(self) -> bool {
        if self.selected_slot <= 1 || !self.cooldown.is_finite() || self.cooldown > 0. {
            return false;
        }
        match self.state {
            2 | 4 => false,
            6 => {
                let Some(input) = self.guarded_state else { return false; };
                (!input.global_gate || input.global_selector == Some(1))
                    && input.scalars.into_iter().all(|s| s.is_finite() && s <= 0.)
            }
            // 312d7c-312d84 returns true for other native state values;
            // actual callers still require a live, current weapon.
            _ => true,
        }
    }
}

#[test]
fn uc1_fire_gate_obeys_zero_boundary_and_required_state_6_queries() {
    let ready = FireGate { selected_slot: 2, cooldown: 0., state: 0, guarded_state: None };
    assert!(ready.accepts());
    assert!(FireGate { selected_slot: 3, cooldown: -0.25, ..ready }.accepts());
    for slot in [0, 1] {
        assert!(!FireGate { selected_slot: slot, ..ready }.accepts());
    }
    assert!(!FireGate { cooldown: 0.000001, ..ready }.accepts());
    assert!(!FireGate { cooldown: f32::NAN, ..ready }.accepts());
    for state in [2, 4, 6] {
        assert!(!FireGate { state, ..ready }.accepts());
    }
    let input = GuardedState { global_gate: true, global_selector: Some(1), scalars: [-1., 0., -2.] };
    let special = FireGate { state: 6, guarded_state: Some(input), ..ready };
    assert!(special.accepts());
    let set = |guarded_state| FireGate { guarded_state: Some(guarded_state), ..special };
    assert!(!set(GuardedState { global_selector: Some(2), ..input }).accepts());
    assert!(!set(GuardedState { global_selector: None, ..input }).accepts());
    assert!(set(GuardedState { global_gate: false, global_selector: None, ..input }).accepts());
    for i in 0..3 {
        let mut scalars = input.scalars;
        scalars[i] = 0.01;
        assert!(!set(GuardedState { scalars, ..input }).accepts());
    }
}


/// Original player shot targeting selects an *aim point* from the
/// composed native camera. It is not a muzzle ray or a firing receipt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlayerShotTargetProbe {
    pub(crate) start: [f32; 3],
    pub(crate) query_delta: [f32; 3],
    full_forward: [f32; 3],
}

/// First query in optional correction 316920. Its source is neither
/// the camera eye nor the visible gun's muzzle. 2c0f74..2c0fac installs
/// targRWrist as an identity attachment on the original r_wrist input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlayerAimCorrectionProbe {
    pub(crate) start: [f32; 3],
    pub(crate) delta: [f32; 3],
}
impl PlayerAimCorrectionProbe {
    pub(crate) const RADIUS: f32 = 1.;
    pub(crate) const MASK: u16 = 0x90;

    pub(crate) fn for_posed_right_wrist(ray: PlayerShotTargetProbe, wrist: [f32; 3]) -> Option<Self> {
        if !wrist.into_iter().all(f32::is_finite) { return None; }
        // 316ae4..316b10 uses 0.2 and 0.8 of the same quaternion
        // forward-times-50 lanes as the first aim target query.
        Some(Self { start: std::array::from_fn(|i|ray.full_forward[i].mul_add(0.2,wrist[i])),
            delta: ray.full_forward.map(|v|v*0.8) })
    }
}

impl PlayerShotTargetProbe {
    pub(crate) const MASK: u16 = 0x0f12;
    pub(crate) const FLAGS: u16 = 0x0200;
    pub(crate) const EPSILON: f32 = f32::from_bits(0x3b03_126f);

    /// 316d38..316e84 reads the native camera global +0 / +0x10, not
    /// OldPlayer's +0xa0 support locator or the stock gun emitter. The
    /// caller must already own the current native camera packet. The
    /// retained 50x forward differs from the 45x 301500 query delta.
    pub(crate) fn from_current_camera(origin: [f32; 3], rotation: [f32; 4]) -> Option<Self> {
        if !origin.into_iter().chain(rotation).all(f32::is_finite) { return None; }
        let [x, y, z, w] = rotation;
        // Neither this boundary nor the original camera call normalizes
        // a zero or invalid quaternion into a plausible aiming vector.
        let norm = rotation.into_iter().map(|a| a*a).sum::<f32>();
        if (norm-1.).abs() > 1e-4 { return None; }
        let full_forward = [
            x.mul_add(z, w*y)*100.,
            z.mul_add(y, -(x*w))*100.,
            x.mul_add(x, y*y).mul_add(-2., 1.)*50.,
        ];
        Some(Self {
            start: std::array::from_fn(|i| full_forward[i].mul_add(0.1, origin[i])),
            query_delta: full_forward.map(|x| x*0.9),
            full_forward,
        })
    }

    /// 316e90..316ef0 uses the returned scalar with the *retained*
    /// vector. A negative return takes 316f30's t=1 branch. The extra
    /// correction callback at 316f38 can only run when no actor SID
    /// was returned. Unknown correction state is not equivalent to off.
    pub(crate) fn resolve_uncorrected(
        self, fraction: f32, actor: Option<u32>, fallback_correction: Option<bool>,
    ) -> Option<[f32; 3]> {
        if !fraction.is_finite() { return None; }
        let has_actor = fraction >= 0. && actor.is_some_and(|actor| actor != 0);
        if !has_actor && fallback_correction != Some(false) { return None; }
        let t = if fraction < 0. { 1. } else { fraction };
        let point = std::array::from_fn(|i| self.full_forward[i].mul_add(t, self.start[i]));
        point.into_iter().all(f32::is_finite).then_some(point)
    }
}

#[test]
fn stock_player_shot_target_distinguishes_query_segment_and_returned_point() {
    let p = PlayerShotTargetProbe::from_current_camera([4.,20.,-10.], [0.,0.,0.,1.]).unwrap();
    assert_eq!(p.start, [4.,20.,-5.]);
    assert_eq!(p.query_delta, [0.,0.,45.]);
    assert_eq!(p.resolve_uncorrected(-1., None, Some(false)), Some([4.,20.,45.]));
    assert_eq!(p.resolve_uncorrected(0.5, Some(1), None), Some([4.,20.,20.]));
    assert_eq!(p.resolve_uncorrected(-1., Some(1), None), None);
    assert_eq!(p.resolve_uncorrected(0.5, None, Some(true)), None);
    assert_eq!(p.resolve_uncorrected(0.5, Some(0), None), None);
    assert_eq!(p.resolve_uncorrected(f32::NAN, Some(1), Some(false)), None);
    let q = std::f32::consts::FRAC_1_SQRT_2;
    let east = PlayerShotTargetProbe::from_current_camera([0.;3], [0.,q,0.,q]).unwrap();
    assert!((east.query_delta[0] - 45.).abs() < 1e-5 && east.query_delta[2].abs() < 1e-5);
    assert!(PlayerShotTargetProbe::from_current_camera([0.;3], [0.;4]).is_none());
}

/// Stock ordinary aimed projectile launch frame, not a created shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PrimaryLaunchFrame {
    pub(crate) point:[f32;3],
    pub(crate) origin:[f32;3],
    pub(crate) delta:[f32;3],
}

impl PrimaryLaunchFrame {
    /// 317a9c passes the live camera position into 619ea8's +816
    /// optional vector. 6191a0..619288 projects the current muzzle onto
    /// that aim axis, clamps the projection to the forward ray and
    /// moves backwards by authored 0.3. 6187f8 separately forms delta.
    pub(crate) fn ordinary_aimed(camera:[f32;3],point:[f32;3],muzzle:[f32;3])->Option<Self> {
        let (eye,target,muzzle)=(glam::Vec3::from_array(camera),glam::Vec3::from_array(point),glam::Vec3::from_array(muzzle));
        if !eye.is_finite() || !target.is_finite() || !muzzle.is_finite() { return None; }
        let forward=target-eye;
        let length2=forward.length_squared();
        if !length2.is_finite() || length2<=f32::from_bits(0x0da2_4260) { return None; }
        let t=((muzzle-eye).dot(forward)/length2).max(0.);
        let origin=forward.mul_add(glam::Vec3::splat(t),eye)
            -(forward/length2.sqrt())*f32::from_bits(0x3e99_999a);
        let delta=target-origin;
        (origin.is_finite() && delta.is_finite() && delta.dot(forward)>0.)
            .then_some(Self {point,origin:origin.to_array(),delta:delta.to_array()})
    }
}

#[test]
fn uc1_ordinary_primary_launch_uses_projection_and_not_muzzle_origin() {
    let frame=PrimaryLaunchFrame::ordinary_aimed([0.,0.,0.],[0.,0.,10.],[2.,0.,4.]).unwrap();
    assert_eq!(frame.origin,[0.,0.,3.7]);
    assert_eq!(frame.delta,[0.,0.,6.3]);
    let behind=PrimaryLaunchFrame::ordinary_aimed([0.,0.,0.],[0.,0.,10.],[0.,2.,-1.]).unwrap();
    assert_eq!(behind.origin,[0.,0.,-0.3]);
    assert_eq!(behind.delta,[0.,0.,10.3]);
    assert!(PrimaryLaunchFrame::ordinary_aimed([0.;3],[0.;3],[0.;3]).is_none());
}

/// 618ac0..618ad8: primary pistol's instant branch passes the exact
/// mode-independent Aiming scalar (1ed8fc) through request setup (26dd3c)
/// and consumes the shared float stream twice (6157d8, 6159d4).
/// The continuous math is evaluated as rotations, not a sequel 2D cone.
pub(crate) fn ordinary_primary_spread(delta:[f32;3], rng:&mut crate::uc1_encounter::GroupRandom)
    -> Option<glam::Vec3>
{
    use glam::{Quat,Vec3};
    let direction=Vec3::from_array(delta);
    let pitch_axis=Vec3::Y.cross(direction).try_normalize()?;
    let degrees=f32::from_bits(0x40a0_0000);
    let radians=f32::from_bits(0x3c8e_fa35);
    let sample=|rng:&mut crate::uc1_encounter::GroupRandom| (2.*degrees).mul_add(rng.unit_float(),-degrees)*radians;
    let yaw=Quat::from_rotation_y(sample(rng));
    let pitch=Quat::from_axis_angle(pitch_axis,sample(rng));
    let spread=(yaw*pitch)*direction;
    spread.is_finite().then_some(spread)
}

#[test]
fn uc1_shared_random_stream_and_spread_do_not_change_range() {
    let mut rng=crate::uc1_encounter::GroupRandom::default();
    let mut second=crate::uc1_encounter::GroupRandom::default();
    let before=[3.,1.,-5.];
    let shown=ordinary_primary_spread(before,&mut rng).unwrap();
    let angle=|value:f32| (10.*value-5.).to_radians();
    let yaw=angle(second.unit_float());
    let pitch=angle(second.unit_float());
    let dir=glam::Vec3::from_array(before);
    assert!(shown.abs_diff_eq(
        glam::Quat::from_rotation_y(yaw)*glam::Quat::from_axis_angle(glam::Vec3::Y.cross(dir).normalize(),pitch)*dir,1e-6));
    assert!((shown.length()-dir.length()).abs()<1e-5);
    assert!(shown.distance(dir)>0.01);
    assert_eq!(rng.draw(),second.draw());
}

/// Initial native collision process for the ordinary single-pellet
/// starter pistol. Scope: one zero-radius segment, no continuation,
/// ProcessDamage, impact feedback, or tutorial event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PrimaryInstantProbe {
    pub(crate) origin: glam::Vec3,
    pub(crate) velocity: glam::Vec3,
    pub(crate) delta: glam::Vec3,
}

impl PrimaryInstantProbe {
    pub(crate) const CLASS: u32 = 0xe1a7_c9ab;
    pub(crate) const CATEGORY: u32 = 0x0fb6;
    pub(crate) const EXCLUDED_PAT: u32 = 0x0200;

    pub(crate) fn create(launch:PrimaryLaunchFrame, play_delta:f32,
        rng:&mut crate::uc1_encounter::GroupRandom)->Option<Self>
    {
        // 618c28..618c44 creates ProjectileBulletInstant, whose
        // 6253fc..62543c normalizes the perturbed vector and submits
        // velocity * current play delta to the first collision probe.
        if !play_delta.is_finite() || play_delta<=0. { return None; }
        let spread=ordinary_primary_spread(launch.delta,rng)?;
        let velocity=spread.try_normalize()? * f32::from_bits(0x459c_4000);
        let origin=glam::Vec3::from_array(launch.origin);
        let delta=velocity*play_delta;
        (origin.is_finite() && delta.is_finite()).then_some(Self {origin,velocity,delta})
    }
}

/// The controller records a ProcessWeapon weak-reference generation,
/// which is not the WeaponDef ID. A freshly constructed same-name gun
/// must not finish the prior gun's switch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SwitchOwner {
    pub(crate) player_birth: u64,
    pub(crate) weapon: u32,
    pub(crate) weapon_birth: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StockSwitchAction {
    Grab = 1,
    Draw = 2,
    AfterDraw = 3,
}

/// Current lane selected by f8320 -> f9548. A host should produce this
/// from the actual dedicated motion graph, not from wall time, input
/// arrival, or matching the name of a currently visible animation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SwitchGraphSample {
    pub(crate) owner: SwitchOwner,
    pub(crate) action: StockSwitchAction,
    /// Original action +4: MoveSequencer lifecycle, not the action tag.
    pub(crate) lifecycle: u32,
    /// Bytes +8 and +12 returned by 36c680 for "motiontree".
    pub(crate) result_08: f32,
    pub(crate) result_0c: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct StockSwitch {
    owner: SwitchOwner,
    action: StockSwitchAction,
    attached: bool,
}

/// Distinct WeaponController successor: vtable 100a9ca8, native
/// update 3256d8. This is an ownership receipt, not an animation or a
/// fire-ready receipt. 31c0d4 initializes its entry parameter to -1.0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AimHoldAction {
    owner: SwitchOwner,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SwitchEffect {
    AttachToWrist(SwitchOwner),
    BeginAfterDraw(SwitchOwner),
}

impl StockSwitch {
    /// Aiming::Enter 1ebb80 -> 31b0d8 -> 31a788 -> 31a9b4 requests
    /// SwitchToWeapon(2, true) with the current sidearm handle. State 0's
    /// 31ff10 branch enqueues the grab and draw on lane 1, not slot 1.
    pub(crate) fn start_aiming(
        owner: SwitchOwner, requested_slot: u32, controller_state: u32,
    ) -> Option<Self> {
        (owner.player_birth != 0 && owner.weapon != 0 && owner.weapon_birth != 0
            && requested_slot == 2 && controller_state == 0).then_some(Self {
                owner, action: StockSwitchAction::Grab, attached: false,
            })
    }

    pub(crate) fn action(self) -> StockSwitchAction { self.action }
    pub(crate) fn wrist_mounted(self) -> bool { self.attached }

    /// 31c03c..31c0f8 removes the actually selected tag 3 on
    /// lifecycle 2/3 and queues a fresh motion action. The integer
    /// argument to f88b8 is not that new action's visible tag.
    pub(crate) fn hand_off_after_draw(self, current: SwitchOwner, sample: SwitchGraphSample)
        -> Option<AimHoldAction>
    {
        (self.action == StockSwitchAction::AfterDraw && self.attached
            && current == self.owner && sample.owner == current
            && sample.action == self.action && matches!(sample.lifecycle, 2 | 3)
            && sample.result_08.is_finite() && sample.result_0c.is_finite())
            .then_some(AimHoldAction { owner: current })
    }

    /// Only advance when the executing motion graph produced this exact
    /// lane/owner's new sample. Attachment and clip completion are not
    /// interchangeable. Later tag-3 graphs are outside this translation.
    pub(crate) fn advance(
        &mut self, current_slot_owner: SwitchOwner, sample: SwitchGraphSample,
    ) -> Option<SwitchEffect> {
        if current_slot_owner != self.owner || sample.owner != self.owner || sample.action != self.action
            || !sample.result_08.is_finite() || !sample.result_0c.is_finite()
        {
            return None;
        }
        match self.action {
            StockSwitchAction::Grab => {
                // 312c74..312c88 marks tag 1 complete only at exact 1.
                // The next selected action is tag 2; it has not ticked yet.
                if sample.result_0c == 1. { self.action = StockSwitchAction::Draw; }
            }
            StockSwitchAction::Draw if !self.attached => {
                // 31be04..31c7a4 attaches when tag 2 becomes current
                // and the original pending right-slot weak handle is live.
                self.attached = true;
                return Some(SwitchEffect::AttachToWrist(self.owner));
            }
            StockSwitchAction::Draw => {
                // UpdateState 31becc..31bee4 checks the still-selected
                // tag 2 and only admits action lifecycle 2 or 3.
                // The action's graph phase is not this lifecycle.
                if matches!(sample.lifecycle, 2 | 3) {
                    self.action = StockSwitchAction::AfterDraw;
                    return Some(SwitchEffect::BeginAfterDraw(self.owner));
                }
            }
            StockSwitchAction::AfterDraw => (),
        }
        None
    }
}

/// The LocoAnimContext step at 3779ec..377abc advances layer TT,
/// independently from each child's GRAF phase. SetLayerGoal(…,0) writes
/// the goal directly, while nonzero blends use dt/max(duration,1e-5).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LayerTt {
    pub(crate) current: f32,
    pub(crate) goal: f32,
    pub(crate) duration: f32,
}

impl LayerTt {
    pub(crate) fn retarget(&mut self, goal: f32, duration: f32) -> bool {
        if !self.current.is_finite() || !goal.is_finite()
            || !duration.is_finite() || duration < 0. { return false; }
        self.goal = goal;
        self.duration = duration;
        if duration == 0. { self.current = goal; }
        true
    }

    pub(crate) fn step(&mut self, seconds: f32) -> bool {
        if !self.current.is_finite() || !self.goal.is_finite()
            || !self.duration.is_finite() || self.duration < 0.
            || !seconds.is_finite() || seconds < 0. { return false; }
        let delta = self.goal - self.current;
        let step = (seconds / self.duration.max(f32::from_bits(0x3727_c5ac))).max(0.);
        self.current += if delta < 0. { delta.max(-step) } else { delta.min(step) };
        true
    }
}

#[test]
fn native_draw_layer_tt_is_a_bounded_rate_not_the_motiontree_phase() {
    let mut tt = LayerTt {current: 0., goal: 0., duration: 0.};
    assert!(tt.retarget(1., 0.2));
    assert_eq!(tt.current,0.);
    assert!(tt.step(0.08));
    assert!((tt.current-0.4).abs() < 1e-6);
    assert!(tt.retarget(0., 0.2));
    assert!(tt.step(0.02));
    assert!((tt.current-0.3).abs() < 1e-6);
    assert!(tt.step(0.5));
    assert_eq!(tt.current,0.);
    assert!(tt.retarget(1., 0.));
    assert_eq!(tt.current,1.);
    assert!(!tt.step(f32::NAN));
    assert_eq!(tt.current,1.);
}

/// The Draw's local additive leaf replacement uses LocoFadeNode, distinct
/// from the outer LocoAnimContext layer TT. 323750 passes [.066, -1, 0];
/// 37ddb4..37dde4 copies it, 378548 starts the pose channel at zero, and
/// 378928 advances it against the native simulation delta.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DrawOffsetFade {
    phase: f32,
}

impl DrawOffsetFade {
    const DURATION: f32 = f32::from_bits(0x3d87_2b02);

    pub(crate) fn advance(&mut self, seconds: f32) -> bool {
        if !seconds.is_finite() || seconds < 0. { return false; }
        self.phase += (1. - self.phase).min(seconds * (1. / Self::DURATION));
        true
    }

    pub(crate) fn incoming(self) -> f32 {
        // Descriptor word 2 is zero, so 378a20 chooses 378fc0..378ff4.
        // 37ce98 receives this cubic for the outgoing/incoming pose pair.
        let p = self.phase;
        let p2 = p * p;
        (p2 * p).mul_add(-2., 3. * p2)
    }
}

#[test]
fn draw_offset_fade_has_its_own_native_clock_and_cubic() {
    let mut fade = DrawOffsetFade::default();
    assert_eq!(fade.incoming(), 0.);
    assert!(fade.advance(DrawOffsetFade::DURATION * 0.25));
    assert_eq!(fade.incoming(), 0.15625);
    assert!(!fade.advance(f32::NAN));
    assert_eq!(fade.incoming(), 0.15625);
    assert!(fade.advance(DrawOffsetFade::DURATION * 0.25));
    assert_eq!(fade.incoming(), 0.5);
    assert!(fade.advance(1.));
    assert_eq!(fade.incoming(), 1.);
}

/// Native outputs shared by Draw (3235c0) and AfterDraw (325728).
/// These are live animator routes, not animation asset names.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DrawGraphRoute { E2b990b9, R901059d7 }
impl DrawGraphRoute {
    pub(crate) const fn key(self) -> u32 {
        match self { Self::E2b990b9 => 0xe2b9_90b9, Self::R901059d7 => 0x9010_59d7 }
    }
    fn other(self) -> Self {
        match self { Self::E2b990b9 => Self::R901059d7, Self::R901059d7 => Self::E2b990b9 }
    }
}

/// Exact projection of 311058..3111f0. The caller must query its native
/// animation layer (+a8 priority, +8c GetLayerTT and +64 child lookup)
/// in order; an unknown owner/answer is not the native absent layer.
/// GetLayerTT 36da30 reads logical context +0x220+4*index or -1 if
/// absent. It is not GetLayerGoal 36d848 or a motiontree phase.
pub(crate) fn current_draw_graph_routes(
    priority_e2b: u32,
    layer_tt: impl FnOnce(DrawGraphRoute) -> Option<f32>,
    has_child: impl FnOnce(DrawGraphRoute) -> Option<bool>,
) -> Option<(DrawGraphRoute, DrawGraphRoute)> {
    use DrawGraphRoute::*;
    let mut active = if priority_e2b == 0xc0 { R901059d7 } else { E2b990b9 };
    let level = layer_tt(active)?;
    if !level.is_finite() { return None; }
    if level < f32::from_bits(0x38d1_b717) { active = active.other(); }
    if !has_child(active)? { active = active.other(); }
    // 3111b0..c0 swaps once, without doing another lookup here.
    Some((active, active.other())) // original action +0x24, +0x28
}

/// AfterDraw's update 312aa0..312bc4 asks the animator for the
/// GetLayerTT of the selected primary route. The float is promoted for
/// a strict comparison to the original *double*; f32 0.99 is slightly
/// larger than that double. This does not itself set WeaponController
/// state or supply a firing pose.
pub(crate) fn after_draw_retirement(
    primary_route: DrawGraphRoute, its_layer_tt: f32, authored_blend_seconds: f32,
) -> Option<([u32; 2], f32)> {
    (its_layer_tt.is_finite() && f64::from(its_layer_tt) > 0.99
        && authored_blend_seconds.is_finite() && authored_blend_seconds >= 0.)
        .then_some(([primary_route.other().key(), 0x93c2_91a0], authored_blend_seconds))
}

/// One ordinary no-replacement tag-3 incarnation. A nonzero but
/// unbound partial SID does not manufacture a new motion: 325b40
/// creates/fades the alternate layer even if AttachState fails.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StationaryAfterDraw {
    pub(crate) replacement: DrawGraphRoute,
    pub(crate) additive: LayerTt,
    pub(crate) alternate: LayerTt,
    fade_seconds: f32,
    retire: Option<[u32; 2]>,
}

impl StationaryAfterDraw {
    pub(crate) fn new(previous: DrawGraphRoute, additive: LayerTt,
        replacement_words: [u32; 2], fade_seconds: f32) -> Option<Self> {
        // [none, unresolved] is only for the mounted stationary reset;
        // override/ledge/run requests must execute their own clip routes.
        if replacement_words != [0,u32::MAX] || !fade_seconds.is_finite() || fade_seconds <= 0. {
            return None;
        }
        let mut this = Self { replacement: previous.other(), additive,
            alternate: LayerTt { current:0., goal:0., duration:0. }, fade_seconds, retire:None };
        // 3258ac fades the prior additive; 325b40 fades an empty slot up.
        if !this.additive.retarget(0.,fade_seconds) || !this.alternate.retarget(1.,fade_seconds) { return None; }
        Some(this)
    }

    pub(crate) fn advance(&mut self, delta: f32) -> bool {
        if self.retire.is_some() { return false; }
        if !self.additive.step(delta) || !self.alternate.step(delta) { return false; }
        self.retire = after_draw_retirement(self.replacement, self.alternate.current, self.fade_seconds)
            .map(|(routes,_)| routes);
        true
    }

    pub(crate) fn retiring(self) -> Option<[u32;2]> { self.retire }
}

#[test]
fn native_tag3_with_unbound_child_uses_alternate_tt_for_retirement() {
    use DrawGraphRoute::*;
    let tt=LayerTt { current:0.4,goal:1.,duration:0.2 };
    assert!(StationaryAfterDraw::new(E2b990b9,tt,[0,0],0.25).is_none());
    let mut x=StationaryAfterDraw::new(E2b990b9,tt,[0,u32::MAX],0.25).unwrap();
    assert_eq!(x.replacement,R901059d7);
    assert_eq!(x.alternate.current,0.);
    assert_eq!(x.additive.current,0.4);
    assert!(x.advance(0.08) && x.advance(0.08));
    assert_eq!(x.additive.current,0.);
    assert!(x.retiring().is_none());
    assert!(x.advance(0.09));
    assert_eq!(x.retiring(),Some([E2b990b9.key(),0x93c2_91a0]));
    assert!(!x.advance(1.));
}

#[test]
fn native_draw_graph_uses_current_priority_then_layer_tt_then_child() {
    use DrawGraphRoute::*;
    let eps = f32::from_bits(0x38d1_b717);
    assert_eq!(current_draw_graph_routes(0xc0, |r| { assert_eq!(r, R901059d7); Some(eps) },
        |r| { assert_eq!(r, R901059d7); Some(true) }), Some((R901059d7, E2b990b9)));
    assert_eq!(current_draw_graph_routes(0xbf, |r| { assert_eq!(r, E2b990b9); Some(eps) },
        |r| { assert_eq!(r, E2b990b9); Some(false) }), Some((R901059d7, E2b990b9)));
    assert_eq!(current_draw_graph_routes(0xc0, |r| { assert_eq!(r, R901059d7); Some(f32::from_bits(eps.to_bits()-1)) },
        |r| { assert_eq!(r, E2b990b9); Some(true) }), Some((E2b990b9, R901059d7)));
    assert_eq!(current_draw_graph_routes(0xc0, |_| None, |_| panic!("unknown layer TT queried child")), None);
    assert_eq!(current_draw_graph_routes(0xc0, |_| Some(1.), |_| None), None);
}

#[test]
fn native_after_draw_tick_compares_double_and_retires_only_the_other_routes() {
    use DrawGraphRoute::*;
    let just_below = f32::from_bits(0.99_f32.to_bits() - 1);
    assert!(f64::from(just_below) < 0.99);
    assert_eq!(after_draw_retirement(E2b990b9, just_below, 0.2), None);
    assert_eq!(after_draw_retirement(E2b990b9, 0.99, 0.2), Some(([R901059d7.key(), 0x93c2_91a0], 0.2)));
    assert_eq!(after_draw_retirement(R901059d7, 1., 0.), Some(([E2b990b9.key(), 0x93c2_91a0], 0.)));
    assert_eq!(after_draw_retirement(E2b990b9, f32::INFINITY, 0.2), None);
    assert_eq!(after_draw_retirement(E2b990b9, 1., f32::NAN), None);
}

/// Draw action's own callback (314018). Resolve WeaponDef through the
/// exact ProcessWeapon primary slot, then compare +0x14, not its shot
/// factory, fire mode, or arm graph name. This output is applied back to
/// the action lifecycle; UpdateState reads a separate selected action.
pub(crate) fn draw_completes_lifecycle(current: u32, phase: f32,
    definition: Option<&Weapon>) -> Option<u32>
{
    if !phase.is_finite() { return None; }
    if phase > 0.8 || definition.is_some_and(|d| matches!(d.action_family, 0 | 3 | 4)) {
        Some(3)
    } else {
        Some(current)
    }
}

#[test]
fn draw_tick_stock_mode_can_complete_before_motion_phase() {
    let stock = Weapon { name: "pistol-semi-a".into(), shot_kind: 1, action_family: 0,
        primary_automatic: false, visual: None, fire_clip: None, empty_clip: None };
    let distinct = Weapon { action_family: 1, ..stock.clone() };
    assert_eq!(draw_completes_lifecycle(1, 0., Some(&stock)), Some(3));
    assert_eq!(draw_completes_lifecycle(1, 0.8, Some(&distinct)), Some(1));
    assert_eq!(draw_completes_lifecycle(1, f32::from_bits(0.8f32.to_bits()+1), Some(&distinct)), Some(3));
    assert_eq!(draw_completes_lifecycle(1, 0.8, None), Some(1));
    assert_eq!(draw_completes_lifecycle(1, f32::NAN, Some(&stock)), None);
}

#[test]
fn stationary_native_sidearm_grab_then_attach_then_draw_end_are_separate() {
    use StockSwitchAction::*;
    let owner = SwitchOwner { player_birth: 7, weapon: 91, weapon_birth: 42 };
    let stale = SwitchOwner { weapon_birth: 41, ..owner };
    let mut fifo = StockSwitch::start_aiming(owner, 2, 0).unwrap();
    assert!(StockSwitch::start_aiming(owner, 1, 0).is_none());
    assert!(StockSwitch::start_aiming(owner, 2, 1).is_none());
    let mut sample = SwitchGraphSample { owner, action: Grab, lifecycle: 2, result_08: 1., result_0c: 0.99 };
    assert_eq!(fifo.advance(owner, sample), None);
    assert_eq!(fifo.action(), Grab);
    sample.result_0c = 1.;
    assert_eq!(fifo.advance(stale, sample), None);
    assert_eq!(fifo.action(), Grab);
    assert_eq!(fifo.advance(owner, sample), None);
    assert_eq!(fifo.action(), Draw);
    assert_eq!(fifo.advance(owner, sample), None, "old grab sample cannot attach");
    sample = SwitchGraphSample { owner, action: Draw, lifecycle: 1, result_08: 0., result_0c: 1. };
    assert_eq!(fifo.advance(owner, SwitchGraphSample { owner: stale, ..sample }), None);
    assert_eq!(fifo.advance(owner, sample), Some(SwitchEffect::AttachToWrist(owner)));
    assert_eq!(fifo.advance(owner, SwitchGraphSample { result_08: 0.99, ..sample }), None,
        "motion phase is not a substitute for a selected action lifecycle");
    assert_eq!(fifo.action(), Draw);
    assert_eq!(fifo.advance(owner, SwitchGraphSample { lifecycle: 3, result_08: 0., ..sample }),
        Some(SwitchEffect::BeginAfterDraw(owner)));
    assert_eq!(fifo.action(), AfterDraw);
    assert_eq!(fifo.advance(owner, sample), None, "no duplicate attachment or implied fire");
}

/// CD1.6 non-looping leaf projection for the admitted stationary
/// *pistol-ctrl* motions. This supplies the two motiontree numbers to
/// the queue; it does not decide whether OldPlayer may enter Aiming.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OneShotDrawMotion {
    duration: f32,
    phase: f32,
}

impl OneShotDrawMotion {
    pub(crate) fn new(frame_count: u16, fps: f32) -> Option<Self> {
        // 43cf0 truncates a 30 Hz frame count and multiplies by the
        // retail single-precision 1/30. Use the asset's N - 1 samples,
        // not the renderer's playback frame count or duration.
        if frame_count < 2 || !fps.is_finite() || fps <= 0. { return None; }
        let ticks = (f32::from(frame_count - 1) * (30. / fps)).trunc();
        let duration = ticks * f32::from_bits(0x3d08_8889);
        (duration.is_finite() && duration > 0.).then_some(Self { duration, phase: 0. })
    }

    pub(crate) fn update(&mut self, game_delta: f32) -> bool {
        if !game_delta.is_finite() || game_delta < 0. { return false; }
        // 37193c..371944 integrates phase (authored play-rate 1);
        // the non-looping branch 371b28..371b48 clamps, not wraps.
        self.phase = (self.phase + game_delta / self.duration).min(1.);
        true
    }

    pub(crate) fn motiontree(self) -> (f32, f32) {
        // 371760 -> output+8, 371734/371738 -> output+12.
        (self.phase, if self.phase == 1. { 1. } else { 0. })
    }

    pub(crate) fn time(self) -> f32 { self.phase * self.duration }
}

#[test]
fn stock_draw_clock_uses_cd_last_sample_and_native_completion() {
    let mut grab = OneShotDrawMotion::new(2, 15.).unwrap();
    let mut draw = OneShotDrawMotion::new(17, 15.).unwrap();
    assert_eq!(grab.duration.to_bits(), (2_f32 * f32::from_bits(0x3d08_8889)).to_bits());
    assert_eq!(draw.duration.to_bits(), (32_f32 * f32::from_bits(0x3d08_8889)).to_bits());
    assert_eq!(grab.motiontree(), (0., 0.));
    assert!(!grab.update(f32::NAN));
    assert!(grab.update(1. / 30.));
    assert!((grab.motiontree().0 - 0.5).abs() < 1e-6);
    assert_eq!(grab.motiontree().1, 0.);
    assert!(grab.update(1. / 30.));
    assert_eq!(grab.motiontree(), (1., 1.));
    assert_eq!(grab.time(), grab.duration);
    assert!(draw.update(draw.duration * 0.8));
    assert_eq!(draw.motiontree(), (0.8, 0.));
    assert!(draw.update(draw.duration));
    assert_eq!(draw.motiontree(), (1., 1.));
    assert!(OneShotDrawMotion::new(1, 15.).is_none());
    assert!(OneShotDrawMotion::new(17, f32::INFINITY).is_none());
}

/// Result of the separate 619ea8 call, established by the real ProcessWeapon
/// event producer. An admitted button or a display-only clip is not this receipt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PrimaryDischarge {
    pub(crate) owner: SwitchOwner,
    pub(crate) fire_mode: u32,
}

/// The 31b150 callback commits only after the loaded lane's original
/// event and live weak owner. Reserve stays owned by reload. There is
/// no decrement here for the separate empty branch at 26da30.
pub(crate) fn commit_loaded_discharge(resident: SwitchOwner, event: PrimaryDischarge,
    settings: crate::uc1_weapons::PrimaryFireSettings, rounds: &mut crate::uc1_weapons::Rounds,
    cooldown: &mut f32) -> bool
{
    if resident.player_birth == 0 || resident.weapon_birth == 0 || resident.weapon == 0
        || resident != event.owner || event.fire_mode != 0 || rounds.loaded == 0
        || !cooldown.is_finite() || !settings.cooldown.is_finite() || settings.cooldown < 0.
    {
        return false;
    }
    // 31b378..31b38c first adds, then replaces when the original
    // interval minus the prior counter is strictly greater than zero.
    let initial = *cooldown;
    let next = if settings.cooldown - initial > 0. { settings.cooldown } else { settings.cooldown + initial };
    if !next.is_finite() { return false; }
    if !settings.skip_loaded_debit { rounds.loaded -= 1; }
    *cooldown = next;
    true
}

#[test]
fn uc1_loaded_discharge_never_debits_stale_empty_or_other_mode() {
    use crate::uc1_weapons::{PrimaryFireSettings, Rounds};
    let settings = PrimaryFireSettings { cooldown: 0.35, instant_count: 1, skip_loaded_debit: false };
    let owner = SwitchOwner { player_birth: 4, weapon_birth: 9, weapon: crate::dc::sid("pistol-semi-a") };
    let event = PrimaryDischarge { owner, fire_mode: 0 };
    let mut rounds = Rounds { loaded: 8, reserve: 16 };
    let mut cooldown = -0.01;
    let invalid = [PrimaryDischarge { owner: SwitchOwner { weapon_birth: 7, ..owner }, ..event },
        PrimaryDischarge { fire_mode: 1, ..event }];
    for receipt in invalid {
        assert!(!commit_loaded_discharge(owner, receipt, settings, &mut rounds, &mut cooldown));
    }
    assert_eq!((rounds.loaded, rounds.reserve, cooldown), (8, 16, -0.01));
    assert!(commit_loaded_discharge(owner, event, settings, &mut rounds, &mut cooldown));
    assert_eq!((rounds.loaded, rounds.reserve, cooldown), (7, 16, 0.35));
    assert!(commit_loaded_discharge(owner, event, PrimaryFireSettings { skip_loaded_debit: true, ..settings },
        &mut rounds, &mut cooldown));
    assert_eq!((rounds.loaded, rounds.reserve, cooldown), (7, 16, 0.7));
    rounds.loaded = 0;
    assert!(!commit_loaded_discharge(owner, event, settings, &mut rounds, &mut cooldown));
    assert_eq!((rounds.loaded, rounds.reserve, cooldown), (0, 16, 0.7));
}
