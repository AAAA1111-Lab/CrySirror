// SPDX-License-Identifier: MPL-2.0
//! Scripted look requests in the ordinary unparented Soldier graph.
//! This is not weapon aim. +92/+96 and the actor's navigation yaw are not
//! written by the head controller. Addresses refer to BCAS20097.
use super::*;
use crate::{camera_rail::damp, ss::LookTarget};
use glam::{Mat4, Quat, Vec2, Vec3};

/// 1A2C88/1A2D60 write actor+5696+80*slot. 1A721C picks slot one first.
/// Keep the binding generation, not a world position captured at request time.
#[derive(Default)]
pub(super) struct Controller {
    slots: [Option<(LookTarget, u64)>; 2],
    focus: Option<Vec3>,
    velocity: Vec3,
    axes: Axes,
    presenting: bool,
}

pub(super) struct Axes {
    phase: Vec2,
    velocity: Vec2,
}
impl Default for Axes {
    fn default() -> Self {
        Self {
            phase: Vec2::splat(0.5),
            velocity: Vec2::ZERO,
        }
    }
}

impl Controller {
    pub(super) fn assign(&mut self, slot: u32, target: Option<LookTarget>, generation: u64) {
        if let Some(dest) = self.slots.get_mut(slot as usize) {
            *dest = target.map(|t| (t, generation));
        }
    }

    fn selected(&mut self, stage: &Stage) -> Option<LookTarget> {
        for slot in &mut self.slots {
            if let Some((LookTarget::Object { name, .. }, stamp)) = *slot
                && stage.binding_generation(name) != stamp
            {
                *slot = None;
            }
        }
        self.slots.iter().rev().flatten().next().map(|(t, _)| *t)
    }

    // 1A72C4 → 172D78. When no request is valid 1A6FE0 writes the
    // rest point, not a zero world position or a reset of the velocity.
    fn track(&mut self, eye: Vec3, forward: Vec3, target: Option<Vec3>, dt: f32) -> Vec3 {
        let rest = eye + neutral(forward);
        let p = self.focus.get_or_insert(rest);
        if let Some(t) = target {
            for i in 0..3 {
                p[i] = damp(&mut self.velocity[i], p[i], t[i], dt, 7.);
            }
        } else {
            *p = rest;
        }
        *p
    }

    pub(super) fn apply(&self, inputs: &mut crate::anim_tree::Inputs) {
        if !self.presenting {
            return;
        }
        for (offset, value) in [140, 144, 148, 152].into_iter().zip(self.axes.values()) {
            if let Some(pair) = inputs.info.iter_mut().find(|v| v.0 == offset) {
                pair.1 = value;
            } else {
                inputs.info.push((offset, value));
            }
        }
    }
}

fn neutral(direction: Vec3) -> Vec3 {
    let Some(flat) = direction.with_y(0.).try_normalize() else {
        return direction;
    };
    let pitch = direction.y.clamp(-1., 1.).asin();
    let residual = (pitch.abs() - 0.866020_f32.acos()).max(0.).copysign(pitch);
    flat * residual.cos() + Vec3::Y * residual.sin()
}

// 20587C. Head sweep phases are measured relative to body +Z. A
// direction directly behind or vertical takes the nonnegative yaw branch.
fn angles(direction: Vec3, body: Vec3) -> Vec2 {
    let flat = direction.with_y(0.).normalize_or_zero();
    let front = body.with_y(0.).normalize_or(Vec3::Z);
    let yaw = flat.dot(front).clamp(-1., 1.).acos();
    let yaw = if Vec3::Y.cross(front).dot(flat) > 0. {
        -yaw
    } else {
        yaw
    };
    Vec2::new(
        yaw.to_degrees(),
        -direction
            .normalize_or_zero()
            .y
            .clamp(-1., 1.)
            .asin()
            .to_degrees(),
    )
}

impl Axes {
    // 205CC8 uses the absolute target; 205B30 adds the *error* between
    // desired and previous eye angles to the previous signed phases.
    fn update(&mut self, desired: Vec3, body: Vec3, feedback: Option<Vec3>, dt: f32) {
        self.update_at(desired, body, feedback, dt, 14.);
    }

    // Slot 6 (20573C, D68408) uses the same angular helpers as
    // slot 7 but keeps its own history and a different time constant.
    pub(super) fn sweep(&mut self, desired: Vec3, feedback: Option<Vec3>, dt: f32) {
        self.update_at(desired, Vec3::Z, feedback, dt, 7.);
    }
    pub(super) fn phases(&self) -> [f32; 2] {
        self.phase.to_array()
    }

    fn update_at(&mut self, desired: Vec3, body: Vec3, feedback: Option<Vec3>, dt: f32, rate: f32) {
        let target = angles(desired, body);
        let limits = Vec2::new(60., 90.);
        let signed = if let Some(eye) = feedback {
            let delta = ((target - angles(eye, body)) / limits).clamp(-Vec2::ONE, Vec2::ONE);
            self.phase * 2. - Vec2::ONE + delta
        } else {
            target / limits
        };
        let goal = signed.clamp(-Vec2::ONE, Vec2::ONE) * 0.5 + Vec2::splat(0.5);
        for i in 0..2 {
            self.phase[i] =
                damp(&mut self.velocity[i], self.phase[i], goal[i], dt, rate).clamp(0., 1.);
        }
    }
    // 21F044 writes both sweep axes and the two asymmetric yaw outputs.
    fn values(&self) -> [f32; 4] {
        let side = self.phase.x * 2. - 1.;
        [self.phase.x, self.phase.y, (-side).max(0.), side.max(0.)]
    }
}

// 52996C/466314 and 1B56B4 register different aliases. The target is the
// player's posed targHead point, not the Soldier eye orientation or chest.
fn player_head(stage: &Stage) -> Option<Vec3> {
    let (pos, rotation) = stage.player_locator?;
    let pose = stage.foot_pose.as_ref()?;
    if pose.layers.is_empty() {
        return None;
    }
    let joint = pose.snow_joints()[13]?;
    Some(Quat::from_array(rotation) * joint + Vec3::from_array(pos))
}

pub(super) fn step(session: &mut Session, dt: f32) {
    if session.stage.look_at.is_empty() {
        return;
    }
    let Some((graph, table)) = &session.npc_anim else {
        return;
    };
    let mut requests = std::mem::take(&mut session.stage.look_at);
    let stage = &session.stage;
    let mut player_target = None;
    for (&name, controller) in &mut requests {
        controller.presenting = false;
        let slot = controller.selected(stage);
        if stage.npc(name) != Some(false)
            || stage.binding_parent(name).is_some()
            || stage.animations.contains_key(&name)
            || stage.rear_terminal.contains_key(&name)
            || stage.scripted_deaths.contains_key(&name)
        {
            continue;
        }
        let Some(agent) = stage.agents.get(name) else {
            continue;
        };
        if agent.ap.is_some() {
            continue;
        }
        let Some((head, machine)) = session.npcs.iter().find_map(|npc| {
            if npc.name != name
                || npc.birth.as_ref()?.last_generation != Some(stage.binding_generation(name))
            {
                return None;
            }
            Some((npc.sensor_head?, &npc.animator.machine))
        }) else {
            continue;
        };
        let target = match slot {
            Some(LookTarget::Point(p)) => Some(Vec3::from_array(p)),
            Some(LookTarget::Object { name: who, joint })
                if stage.party_actor(who) == sid("player") && joint == sid("targHead") =>
            {
                let Some(point) = *player_target.get_or_insert_with(|| player_head(stage)) else {
                    continue;
                };
                Some(point)
            }
            // Do not substitute the origin for unresolved attachments.
            Some(_) => continue,
            None => None,
        };
        let rotation = Quat::from_rotation_y(agent.yaw);
        let body = rotation * Vec3::Z;
        let world = Mat4::from_rotation_translation(rotation, agent.position.into()) * head;
        let eye = world.transform_point3(Vec3::Z * 0.07);
        let (_, orientation, _) = world.to_scale_rotation_translation();
        // 1FFC68/1A4674 register targEye, 1B0814 caches it. This uses
        // the prior posed head, not another advance for each mesh.
        let forward = orientation * Quat::from_rotation_x(std::f32::consts::FRAC_PI_2) * Vec3::Z;
        if !eye.is_finite() || !forward.is_finite() || target.is_some_and(|p| !p.is_finite()) {
            continue;
        }
        let focus = controller.track(eye, forward, target, dt);
        let desired = if target.is_some() {
            (focus - eye).normalize_or(body)
        } else {
            body
        };
        // 2E3610 copies state+0x0c into layer+120. 2E278C/2EC578
        // sum flagged layer weights; 1A95C4 tests > .5. Use only known
        // homogeneous contributions here. A mixed ownership handoff
        // needs per-job weights, not an assumed animation wall clock.
        let flag = |id| {
            let state = table.get(id)?;
            Some(graph.dc.mem.u32(state.address + 12).ok()? & 0x10000 != 0)
        };
        let Some(mut feedback) = flag(machine.state) else {
            continue;
        };
        if target.is_none()
            || stage
                .upper
                .get(&name)
                .is_some_and(|c| c.overrides_feedback())
        {
            feedback = false;
        } else if let Some((previous, _)) = machine.previous
            && flag(previous) != Some(feedback)
        {
            continue;
        }
        controller
            .axes
            .update(desired, body, feedback.then_some(forward), dt);
        controller.presenting = true;
        if trace_npc_visual(name) {
            eprintln!(
                "nd-look t={:.3} actor={name:08x} state={:08x} feedback={feedback} eye={:.4?} forward={:.4?} target={:.4?} focus={:.4?} phases={:.5?}",
                stage.now,
                machine.state,
                eye,
                forward,
                target,
                focus,
                controller.axes.values()
            );
        }
    }
    session.stage.look_at = requests;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_six_is_slower_and_uses_previous_posed_axis_for_feedback() {
        // replay_nd_upper_axes.py: original 205CC8 / 205B30, 16 ms
        // registers. Small epsilon permits the guest trig approximations.
        let mut arm = Axes::default();
        arm.sweep(Vec3::new(1., 0., 1.), None, 0.016);
        assert!((arm.phase.x - 0.49787036).abs() < 3e-6);
        assert!((arm.phase.y - 0.5).abs() < 3e-6);
        let mut arm = Axes::default();
        arm.sweep(Vec3::new(0., 1., 1.), None, 0.016);
        assert!((arm.phase.y - 0.49858021).abs() < 3e-6);
        let mut arm = Axes {
            phase: Vec2::new(0.3, 0.7),
            ..Default::default()
        };
        for _ in 0..5 {
            arm.sweep(Vec3::new(1., 0., 1.), Some(Vec3::Z), 0.016);
        }
        assert!(
            arm.phase
                .abs_diff_eq(Vec2::new(0.26751915, 0.7000121), 2e-5),
            "{:?}",
            arm.phase
        );
    }
    use glam::vec3;

    // Independent PPU results from tools/replay_nd_npc_look.py, dt=.016.
    #[test]
    fn look_attachment_position_uses_live_socket_and_loses_stale_handle() {
        let mut request = Controller::default();
        let eye = vec3(0.125, 1.75, 0.25);
        let rest = vec3(0.125, 1.75, 1.25);
        for (target, expected) in [
            (None, rest),
            (
                Some(vec3(2., 3., 4.)),
                vec3(0.13564825, 1.7570988, 1.2656174),
            ),
            (
                Some(vec3(-4., 3., 5.)),
                vec3(0.13096714, 1.7766942, 1.3144064),
            ),
            (
                Some(vec3(-4., 3., 5.)),
                vec3(0.08096075, 1.8060617, 1.394691),
            ),
            (None, rest),
        ] {
            let actual = request.track(eye, Vec3::Z, target, 0.016);
            assert!(
                actual.distance(expected) < 0.00001,
                "{actual:?} {expected:?}"
            );
        }
        assert!(
            request
                .velocity
                .distance(vec3(-4.369277, 2.101903, 5.877876))
                < 0.00001
        );
    }

    #[test]
    fn slots_are_independent_and_do_not_rebind_to_reused_name() {
        let mut stage = Stage::default();
        let actor = sid("ai-propane-guy-1");
        let who = sid("player");
        stage.look_at(actor, 0, Some(LookTarget::Point([2., 3., 4.])));
        let high = Some(LookTarget::Object {
            name: who,
            joint: sid("targHead"),
        });
        stage.look_at(actor, 1, high);
        let select = |s: &mut Stage| {
            let mut c = s.look_at.remove(&actor).unwrap();
            let t = c.selected(s);
            s.look_at.insert(actor, c);
            t
        };
        assert!(matches!(
            select(&mut stage),
            Some(LookTarget::Object { .. })
        ));
        stage.look_at(actor, 1, None);
        assert!(matches!(select(&mut stage), Some(LookTarget::Point(_))));
        stage.look_at(actor, 1, high);
        stage.binding_generations.insert(who, 1);
        assert!(matches!(select(&mut stage), Some(LookTarget::Point(_))));
        stage.look_at(actor, 0, None);
        assert!(select(&mut stage).is_none());
    }

    #[test]
    fn ppu_head_sweeps_do_not_advance_per_fragment_or_change_aim() {
        let z = Vec3::Z;
        let x = Vec3::X;
        let mut c = Controller {
            presenting: true,
            ..Default::default()
        };
        // PPU fast trig differs slightly from scalar atan/asin near axes.
        for (target, body, eye, steps, expected) in [
            (z, z, None, 1, [0.5, 0.5, 0., 0.]),
            (x + z, z, None, 1, [0.491987, 0.500002, 0.016026, 0.]),
            (
                vec3(-1., -1., 1.),
                z,
                None,
                1,
                [0.508013, 0.504186, 0., 0.016026],
            ),
            (z, x, None, 1, [0.510684, 0.5, 0., 0.021368]),
            (Vec3::Y, z, None, 1, [0.510684, 0.489316, 0., 0.021368]),
            (x + z, z, Some(z), 5, [0.207801, 0.700036, 0.584399, 0.]),
            (z, z, Some(x + z), 5, [0.422700, 0.699964, 0.154600, 0.]),
            (
                vec3(-1., 1., 1.),
                z,
                Some(x + z),
                5,
                [0.463600, 0.635861, 0.072800, 0.],
            ),
            (
                vec3(-1., 0.2, -1.),
                z,
                Some(vec3(1., -0.2, -1.)),
                5,
                [0.463600, 0.670736, 0.072800, 0.],
            ),
            (
                vec3(0.001, -0.01, 1.),
                x,
                Some(z),
                5,
                [0.299844, 0.701042, 0.400312, 0.],
            ),
        ] {
            c.axes = Axes::default();
            if steps > 1 {
                c.axes.phase = Vec2::new(0.3, 0.7);
            }
            for _ in 0..steps {
                c.axes.update(target, body, eye, 0.016);
            }
            for _ in 0..2 {
                let mut inputs = npc_inputs();
                c.apply(&mut inputs);
                assert_eq!(&inputs.info[..2], &[(92, 0.5), (96, 0.5)]);
                assert_eq!(inputs.info.len(), 6);
                for ((offset, value), (address, want)) in inputs
                    .info
                    .iter()
                    .skip(2)
                    .zip([140, 144, 148, 152].into_iter().zip(expected))
                {
                    assert_eq!(*offset, address);
                    assert!(
                        (*value - want).abs() < 0.00005,
                        "{target:?} {eye:?} {offset}: {value} != {want}"
                    );
                }
            }
        }
    }
}
