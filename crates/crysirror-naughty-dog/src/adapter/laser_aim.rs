// SPDX-License-Identifier: MPL-2.0
//! Ordinary Soldier laser motion and shot authority (BCAS20097 D692D8).
//! Neither a seen point, a presented aiming pose nor a prepared weapon
//! alone is a shot. Callers own their own skill-selection gates.
use super::*;
use crate::combat::LaserAimProfile;
use glam::Vec3;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
enum Mode {
    #[default]
    Off,
    Initial,
    Search,
    Acquire,
    Charge,
    Track,
    Ready,
    Shot,
    Lost,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Controller {
    mode: Mode,
    clock: u32,
    revision: u64,
    from: Vec3,
    aim: Vec3,
    settle: f32,
    recovery_end: i32,
    lost_point: Vec3,
    lost_velocity: Vec3,
}

#[derive(Clone, Copy)]
struct Focus {
    revision: u64,
    /// Distinct from script's nrctl contact status (<contact>+16). This
    /// is the host's live sight and posed-sample boundary corresponding
    /// to 252B74 → 1D6FE0 +20, not a port of the sensor/SPU scheduler.
    seen: bool,
    report: Vec3,
    posed: Vec3,
    root: Vec3,
    evade_since: Option<u32>,
}

impl Focus {
    fn recent_evade(self, now: u32) -> bool {
        // The caller already resolved active ordinary Player, including the
        // actual class bit and state 4, not Circle key-down or invulnerability.
        self.evade_since
            .is_some_and(|t| now.wrapping_sub(t) as i32 <= 150)
    }
}

fn elapsed(now: u32, start: u32) -> f32 {
    now.wrapping_sub(start) as i32 as f32 * (1. / 300.)
}

fn ease(x: f32) -> f32 {
    // 2EBCE0 selector four, including its saturated result.
    let x = x.clamp(0., 1.);
    (x * x * x * (-1.5_f32).mul_add(x * x, 2.5)).clamp(0., 1.)
}

fn aim_settle(from: Vec3, to: Vec3) -> f32 {
    // 24B208..24B290: the interval depends on the stored-versus-live
    // focal separation, not on how long the tutorial hint is displayed.
    let p = ((from.distance(to) - 5.) * (1. / 45.)).clamp(0., 1.);
    (1. - p).mul_add(1.65, p * 2.5)
}

fn aligned(eye: Vec3, forward: Vec3, point: Vec3) -> bool {
    // Stock 1BB350 and 2057E8 default slot-six sectors. This actor's
    // ordinary standing perch has an upright motion reference frame.
    // Keep direction in the ground plane, with the original 60° cutoff.
    let delta = point - eye;
    let Some(h) = delta.with_y(0.).try_normalize() else {
        return false;
    };
    let Some(front) = forward.with_y(0.).try_normalize() else {
        return false;
    };
    h.dot(front) >= 60.0_f32.to_radians().cos()
        && delta.normalize_or_zero().y <= 90.0_f32.to_radians().sin()
}

impl Controller {
    fn change(&mut self, mode: Mode, now: u32) {
        if self.mode != mode {
            self.mode = mode;
            self.clock = now;
        }
    }

    fn take_focus(&mut self, focus: Focus, now: u32) {
        // 24B068 binds the generation and records a stationary reference
        // rather than restarting a common elapsed-time gate on every update.
        self.revision = focus.revision;
        self.from = self.aim;
        self.settle = aim_settle(self.from, focus.posed);
        self.change(Mode::Acquire, now);
    }

    fn update(&mut self, profile: LaserAimProfile, focus: Focus, now: u32, dt: f32) {
        let valid = self.revision == focus.revision;
        let age = elapsed(now, self.clock);
        let rolling = focus.recent_evade(now);
        match self.mode {
            Mode::Off => {
                // 24AC70 / 24AAF0 runs on the enabling dispatch alone.
                self.aim = focus.report;
                self.change(Mode::Initial, now);
            }
            Mode::Initial => {
                // 24D55C selects 24A600, then only the following dispatch
                // may read the contact in 24B768.
                self.change(Mode::Search, now);
            }
            Mode::Search => {
                if focus.seen {
                    self.take_focus(focus, now);
                }
            }
            Mode::Acquire | Mode::Charge | Mode::Track | Mode::Ready if !valid => {
                self.change(Mode::Search, now);
            }
            // 24BBE0: a fully prepared shot must still have report authority.
            Mode::Ready if !focus.seen => self.change(Mode::Search, now),
            Mode::Acquire | Mode::Charge | Mode::Track | Mode::Ready if rolling => {
                self.lost_point = self.aim;
                self.lost_velocity = Vec3::ZERO;
                self.change(Mode::Lost, now);
            }
            Mode::Acquire => {
                // 24C100..24C094 is the ordinary state-4-clear branch.
                // The true target pose and prior pose-derived aim are
                // required; advancing the clock by itself cannot lock.
                self.aim = self.from.lerp(focus.posed, ease(age / self.settle));
                if self.aim.distance_squared(focus.posed) < 0.1_f32.powi(2) {
                    self.change(Mode::Charge, now);
                }
            }
            Mode::Charge if age > profile.parameters[0] => self.change(Mode::Track, now),
            Mode::Track if age > profile.parameters[1] => self.change(Mode::Ready, now),
            Mode::Charge | Mode::Track | Mode::Ready => {
                self.aim = focus.posed;
            }
            Mode::Shot => {
                // 24A960 checks generation and the exact authored
                // weapon's signed +4C/+50 recovery result separately.
                if !valid || now.wrapping_sub(self.clock) as i32 > self.recovery_end {
                    self.change(Mode::Search, now);
                }
            }
            Mode::Lost => {
                if !valid {
                    self.change(Mode::Search, now);
                    return;
                }
                // 24B6B8 uses the moving player's root and the native
                // 1.3 m Y offset during recent ordinary evade. Else +0x30.
                let desired = if rolling {
                    focus.root + Vec3::Y * 1.3
                } else {
                    focus.posed
                };
                self.lost_point = self.lost_point.lerp(desired, (5. * dt).min(1.));
                for i in 0..3 {
                    self.aim[i] = crate::camera_rail::damp(
                        &mut self.lost_velocity[i],
                        self.aim[i],
                        self.lost_point[i],
                        dt,
                        20.,
                    );
                }
                // 24B554..24B650 reacquires via 24B068 only when the
                // real contact query succeeds AND recent roll ends.
                if focus.seen && !rolling {
                    self.take_focus(focus, now);
                } else if age > profile.parameters[2] {
                    self.change(Mode::Initial, now);
                }
            }
        }
    }

    fn authorizes(&self, origin: Vec3, forward: Vec3, predicted: Vec3) -> bool {
        // 24C438 → 1BB350 → 24C3D8, never a global miss/HP override.
        self.mode == Mode::Ready && aligned(origin, forward, predicted)
    }
}

/// The verified parsed controller row shared by the two Soldier skills.
/// Other assets can use different, not-yet-validated controller variants.
pub(super) fn installed_profile(profile: Option<LaserAimProfile>) -> Option<LaserAimProfile> {
    profile.filter(|p| p.id == 0x762a_7e18)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Instance {
    pub(super) name: u32,
    pub(super) generation: u64,
}

/// 1BBCBC identifies the chosen live target; the owner is the actual
/// actor running 24D070, not the task, a current transform or art ID.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Binding {
    pub(super) owner: Instance,
    pub(super) target: Instance,
}
impl Binding {
    pub(super) fn for_player(stage: &Stage, owner: u32) -> Self {
        let instance = |name| Instance { name, generation: stage.binding_generation(name) };
        Self { owner: instance(owner), target: instance(sid("player")) }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Observation {
    pub(super) seen: bool,
    pub(super) report: Vec3,
    pub(super) posed: Vec3,
    pub(super) root: Vec3,
    pub(super) evade_since: Option<u32>,
}

#[derive(Clone, Copy)]
pub(super) enum AimPoint {
    /// The perched skill tests the current posed target against 1BB350.
    Live,
    /// The measured stationary assault uses its published held aim.
    Held,
}

#[derive(Clone, Copy)]
pub(super) struct Check {
    pub(super) origin: Vec3,
    pub(super) facing: Vec3,
    pub(super) aim: AimPoint,
    /// Skill-specific authority outside the driver. A true value is
    /// necessary, never by itself sufficient to authorize this request.
    pub(super) skill_permits: bool,
}

/// One checked dispatch for the active object, target and update. No
/// shot was made until the caller consumes it after Gun::step succeeds.
pub(super) struct ShotReceipt {
    binding: Binding,
    dispatch: u64,
}
pub(super) enum Permit {
    Unmanaged,
    Denied,
    Ready(ShotReceipt),
}
impl Permit {
    pub(super) fn allows_ordinary_step(&self) -> bool {
        !matches!(self, Self::Denied)
    }
}

struct BoundDriver {
    binding: Binding,
    profile: u32,
    state: Controller,
    ready: Option<(u64, u32)>,
}

#[derive(Default)]
pub(super) struct Authority {
    by_actor: std::collections::HashMap<u32, BoundDriver>,
    serial: u64,
}

impl Authority {
    /// Invalidate either end of the original object/target association.
    /// A later actor with the same script SID must start a new receipt.
    pub(super) fn forget(&mut self, object: u32) {
        self.by_actor.retain(|name, d| *name != object && d.binding.target.name != object);
    }

    fn driver(&mut self, binding: Binding, profile: u32) -> &mut BoundDriver {
        let reset = || BoundDriver { binding, profile, state: Controller::default(), ready: None };
        let d = self.by_actor.entry(binding.owner.name).or_insert_with(reset);
        if (d.binding, d.profile) != (binding, profile) { *d = reset(); }
        d
    }

    pub(super) fn reject(&mut self, binding: Binding, profile: u32, search_at: Option<u32>) -> Permit {
        if let Some(now) = search_at {
            let d = self.driver(binding, profile);
            d.ready = None;
            d.state.change(Mode::Search, now);
        } else if let Some(d) = self.by_actor.get_mut(&binding.owner.name) {
            d.ready = None;
        }
        Permit::Denied
    }

    pub(super) fn update(
        &mut self, binding: Binding, profile: LaserAimProfile, sample: Observation,
        check: Check, now: u32, dt: f32,
    ) -> (Permit, u8, u8) {
        // Uniqueness across every check; a second sample replaces the
        // previous same-frame receipt, including a rejected second check.
        self.serial = self.serial.wrapping_add(1);
        let dispatch = self.serial;
        let d = self.driver(binding, profile.id);
        let before = d.state.mode as u8;
        let focus = Focus {
            revision: binding.target.generation, seen: sample.seen,
            report: sample.report, posed: sample.posed, root: sample.root, evade_since: sample.evade_since,
        };
        d.state.update(profile, focus, now, dt);
        let after = d.state.mode as u8;
        let point = match check.aim { AimPoint::Live => sample.posed, AimPoint::Held => d.state.aim };
        d.ready = None;
        let permit = if check.skill_permits && d.state.authorizes(check.origin, check.facing, point) {
            d.ready = Some((dispatch, now));
            Permit::Ready(ShotReceipt { binding, dispatch })
        } else {
            Permit::Denied
        };
        (permit, before, after)
    }

    pub(super) fn commit(&mut self, actor: Binding, permit: Permit, clock: u32, hold: f32) -> bool {
        let Permit::Ready(receipt) = permit else { return false };
        if receipt.binding != actor {return false;}
        let Some(d) = self.by_actor.get_mut(&actor.owner.name) else {return false;};
        if d.binding != actor || d.ready != Some((receipt.dispatch, clock)) {return false;}
        d.ready = None;
        // 24C328 publishes phase 7 only after actual 1C5D00 submission.
        // Keep the original signed +4C/+50 recovery result.
        d.state.recovery_end = (hold * 300.) as i32;
        d.state.change(Mode::Shot, clock);
        true
    }
}

pub(super) fn player_roll(stage: &mut Stage, player: &Player, clock: u32) {
    if player
        .anim
        .as_ref()
        .is_some_and(|controller| controller.ground_evade_active())
    {
        stage.laser_evade_since.get_or_insert(clock);
    } else {
        stage.laser_evade_since = None;
    }
}

/// Enable only the original, actually owned AP with the known ordinary
/// profile and held item. A script report supplies the initial point, but
/// never substitutes for the live controller's central report here.
pub(super) fn manages_perch(actor: u32) -> bool {
    // Move the explicit authored scope here rather than making the shared
    // driver or the weapon simulation understand encounter identifiers.
    actor == ordinary_ap::ACTOR
}

pub(super) fn dispatch_from_perch(
    session: &mut Session, actor: u32, profile: Option<LaserAimProfile>, sees: bool,
    target: Option<[f32; 3]>, clock: u32, dt: f32,
) -> Permit {
    if !manages_perch(actor) { return Permit::Unmanaged; }
    let (Some(a), Some(profile)) = (session.stage.agents.get(actor), installed_profile(profile))
        else { return Permit::Unmanaged; };
    let Some(report) = a.player_sight_point.map(Vec3::from_array) else { return Permit::Unmanaged; };
    let owns = ordinary_ap::owns_stance(&session.stage, actor, a);
    if !owns || a.weapon_lowered || !a.weapon_visible || a.config.shooting_disabled {
        session.stage.laser_authority.forget(actor);
        return Permit::Unmanaged;
    }
    let Some(player) = session.player.as_ref() else { return Permit::Unmanaged; };
    let binding = Binding::for_player(&session.stage, actor);
    let point = target.or_else(|| upper::posed_player(&session.stage))
        .map(Vec3::from_array).filter(|p| p.is_finite());
    let Some(point) = point.filter(|_| report.is_finite()) else {
        return session.stage.laser_authority.reject(binding, profile.id, Some(clock));
    };
    let sample = Observation {
        seen: sees, report, posed: point, root: Vec3::from_array(player.position),
        evade_since: session.stage.laser_evade_since,
    };
    let check = Check {
        origin: Vec3::from_array(a.position),
        facing: glam::Quat::from_rotation_y(a.yaw) * Vec3::Z,
        aim: AimPoint::Live, skill_permits: true,
    };
    let (permit, before, after) = session.stage.laser_authority.update(binding, profile, sample, check, clock, dt);
    let allow = matches!(permit, Permit::Ready(_));
    if (before != after || allow) && std::env::var_os("ND_TRACE_LASER_AIM").is_some() {
        let mode = |m| ["Off","Initial","Search","Acquire","Charge","Track","Ready","Shot","Lost"][m as usize];
        eprintln!(
            "nd-laser-aim t={:.3} actor={actor:08x} {}->{} contact={sees} evade={} permitted={allow}",
            session.stage.now, mode(before), mode(after),
            sample.evade_since.is_some_and(|t| clock.wrapping_sub(t) as i32 <= 150)
        );
    }
    permit
}

#[cfg(test)]
mod tests {
    use super::*;
    const PROFILE: LaserAimProfile = LaserAimProfile {
        id: 0x762a_7e18,
        parameters: [1., 3., 6., 5.5, 5.5, 5.5, 5.5],
    };
    fn sample(seen: bool) -> Focus {
        Focus {
            revision: 1,
            seen,
            report: Vec3::new(-8., 2., 35.),
            posed: Vec3::new(-8., 2., 35.),
            root: Vec3::new(-8., 0., 35.),
            evade_since: None,
        }
    }
    fn bound(owner: u32, generation: u64, target: u32, revision: u64) -> Binding {
        Binding {owner:Instance {name:owner,generation},target:Instance{name:target,generation:revision}}
    }

    fn observed() -> Observation {
        Observation {seen:true, report:Vec3::Z*35., posed:Vec3::Z*35., root:Vec3::Z*35., evade_since:None}
    }

    fn check(aim: AimPoint, skill_permits: bool) -> Check {
        Check {origin:Vec3::ZERO,facing:Vec3::Z,aim,skill_permits}
    }

    #[test]
    fn independently_owned_perch_and_standing_receipts_never_cross_actors() {
        let mut a = Authority::default();
        let p = bound(0xd195_fae8, 8, 0xcde4_b742, 2);
        let q = bound(0x37be_1fdf, 8, 0xcde4_b742, 2);
        // Identical arbitrary lifetime counters are not actor identity.
        // Project both native motion checks against the same head target,
        // but grant only the independently verified skill's permission.
        for t in 0..300 {
            a.update(p, PROFILE, observed(), check(AimPoint::Live, true), 5*t, 0.016);
            a.update(q, PROFILE, observed(), check(AimPoint::Held, false), 5*t, 0.016);
        }
        let (permit, _, phase) = a.update(p, PROFILE, observed(), check(AimPoint::Live, true), 1500, 0.016);
        assert_eq!(phase, Mode::Ready as u8);
        assert!(matches!(permit,Permit::Ready(_)));
        assert!(!a.commit(q,permit,1500,-1.));
        assert!(matches!(a.update(q, PROFILE, observed(), check(AimPoint::Held,false),1500,0.016).0, Permit::Denied));
        let (permit,_,_) = a.update(p,PROFILE,observed(),check(AimPoint::Live,true),1500,0.016);
        assert!(a.commit(p,permit,1500,-1.));
        let (permit,_,phase) = a.update(q,PROFILE,observed(),check(AimPoint::Held,true),1505,0.016);
        assert_eq!(phase,Mode::Ready as u8);
        assert!(a.commit(q,permit,1505,-1.));
        assert_eq!(a.by_actor[&p.owner.name].state.mode,Mode::Shot);
        assert_eq!(a.by_actor[&q.owner.name].state.mode,Mode::Shot);
    }

    #[test]
    fn after_actor_rebind_retarget_or_new_observation_no_stale_shot_can_commit() {
        for (new,drop) in [
            (bound(2,2,1,1),None),  // reused NPC name, distinct runtime object
            (bound(2,1,1,2),None),  // same player name, actual new generation
            (bound(2,1,1,1),Some(1)), // target removed before the weapon step
        ] {
            let mut a=Authority::default(); let old=bound(2,1,1,1);
            for t in 0..300 {a.update(old,PROFILE,observed(),check(AimPoint::Live,true),5*t,0.016);}
            let (permit,_,_) = a.update(old,PROFILE,observed(),check(AimPoint::Live,true),1500,0.016);
            assert!(matches!(permit,Permit::Ready(_)));
            if let Some(id)=drop {a.forget(id);}
            let (initial,_,mode)=a.update(new,PROFILE,observed(),check(AimPoint::Live,true),1500,0.016);
            assert!(matches!(initial,Permit::Denied));
            assert_eq!(mode,Mode::Initial as u8);
            assert!(!a.commit(old,permit,1500,-1.));
        }
        let mut a=Authority::default();let b=bound(1,1,2,1);
        for t in 0..300{a.update(b,PROFILE,observed(),check(AimPoint::Held,true),5*t,0.016);}
        let (permit,_,_) = a.update(b,PROFILE,observed(),check(AimPoint::Held,true),1500,0.016);
        assert!(matches!(permit,Permit::Ready(_)));
        assert!(matches!(a.reject(b,PROFILE.id,None),Permit::Denied));
        assert!(!a.commit(b,permit,1500,-1.));
        let (old,_,_) = a.update(b,PROFILE,observed(),check(AimPoint::Held,true),1500,0.016);
        let (latest,_,_) = a.update(b,PROFILE,observed(),check(AimPoint::Held,true),1500,0.016);
        assert!(!a.commit(b,old,1500,-1.));
        assert!(a.commit(b,latest,1500,-1.));
    }

    #[test]
    fn script_contact_does_not_lock_and_roll_restarts_real_aim() {
        let mut c = Controller::default();
        let dt = 0.016;
        let mut f = sample(false);
        for n in 0..400 {
            c.update(PROFILE, f, 5 * n, dt);
        }
        assert_eq!(c.mode, Mode::Search);
        assert!(!c.authorizes(Vec3::ZERO, Vec3::Z, f.posed));
        f.seen = true;
        c.update(PROFILE, f, 2000, dt);
        assert_eq!(c.mode, Mode::Acquire);
        c.update(PROFILE, f, 2005, dt);
        assert_eq!(c.mode, Mode::Charge);
        f.evade_since = Some(2245);
        c.update(PROFILE, f, 2245, dt);
        assert_eq!(c.mode, Mode::Lost);
        c.update(PROFILE, f, 2395, dt);
        assert_eq!(c.mode, Mode::Lost);
        c.update(PROFILE, f, 2400, dt);
        assert_eq!(c.mode, Mode::Acquire);
        assert!(!c.authorizes(Vec3::ZERO, Vec3::Z, f.posed));
    }

    #[test]
    fn matched_native_minimum_controls_and_real_rejection() {
        let mut c = Controller::default();
        let f = sample(true);
        let dt = 0.016;
        for n in 0..245 {
            c.update(PROFILE, f, 17767 + 5 * n, dt);
            assert!(!c.authorizes(Vec3::ZERO, Vec3::Z, f.posed));
        }
        c.update(PROFILE, f, 18992, dt);
        assert_eq!(c.mode, Mode::Ready);
        assert!(c.authorizes(Vec3::ZERO, Vec3::Z, f.posed));
        assert!(!c.authorizes(Vec3::ZERO, -Vec3::Z, f.posed));
        let mut stale = f;
        stale.revision += 1;
        c.update(PROFILE, stale, 18997, dt);
        assert!(!c.authorizes(Vec3::ZERO, Vec3::Z, stale.posed));
    }

    #[test]
    fn sector_matches_original_ordinary_slot_six_samples() {
        for (h, v, want) in [
            (0., 0., true),
            (65., 0., false),
            (59., 0., true),
            (61., 0., false),
            (-65., 0., false),
            (-60., 0., true),
            (-59., 0., true),
            (0., 89., true),
            (0., -89., true),
            (180., 0., false),
            (59., 61., true),
            (60., 60., true),
            (15., -69., true),
        ] {
            let (h, v) = (f32::to_radians(h), f32::to_radians(v));
            let p = Vec3::new(h.sin() * v.cos(), v.sin(), h.cos() * v.cos());
            assert_eq!(aligned(Vec3::ZERO, Vec3::Z, p), want, "{h} {v}");
        }
    }
}
