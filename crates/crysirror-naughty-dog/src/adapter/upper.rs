// SPDX-License-Identifier: MPL-2.0
//! Standing Soldier posture, BCAS20097. This is animation layer ownership,
//! including the sweep axes, not a shot notification or locomotion change.
use super::*;
use glam::{Quat, Vec3};

#[derive(Default)]
pub(super) struct Controller {
    active: bool,
    value: f32,
    velocity: f32,
    arm_axes: gaze::Axes,
}

impl Controller {
    // D69148 slots +40/+44 = 238208/238EC4 select a target and a
    // frequency. A change in direction does not reset the spring.
    // 2387DC -> 9244A0: ten trapezoidal integration steps, unlike 172D78.
    fn advance(&mut self, enabled: bool, dt: f32) {
        self.active = enabled;
        let target = f32::from(enabled);
        let rate = if enabled { 17.0_f32 } else { 4.0 };
        let step = dt * 0.1;
        for _ in 0..10 {
            let delta = target - self.value;
            let old = self.velocity;
            let accel = (-rate).mul_add(old + old, delta * (rate * rate));
            self.velocity = step.mul_add(accel, old);
            let travel = (step * 0.5) * (old + self.velocity);
            self.value += travel.abs().min(delta.abs()).copysign(travel);
            if travel.abs() > delta.abs() {
                self.velocity = 0.;
            }
        }
    }

    // 1AB490 -> 1AAC50 -> 1A9184 runs BEFORE 2063B8 steps
    // the slot-five spring. The command has already selected its
    // target. Its 23813C residual uses the still-presented value.
    fn feedback_ready(&self, enabled: bool) -> bool {
        enabled && (1. - self.value).abs() <= 0.1
    }

    // 1A9184 checks 238200 and 23813C before the head feedback branch.
    pub(super) fn overrides_feedback(&self) -> bool {
        self.active || self.value.abs() > 0.1
    }

    pub(super) fn apply(&self, inputs: &mut crate::anim_tree::Inputs) {
        // 206178 -> F3704 -> 2D2BB8. anim-npc.bin tree 6340 consumes
        // the current weight via 1949C. 2055C8 updates the existing
        // +92/+96 fields consumed by 344E8/2DE08/25928.
        inputs.info.push((80, self.value));
        for (k, v) in [92, 96].into_iter().zip(self.arm_axes.phases()) {
            if let Some(slot) = inputs.info.iter_mut().find(|p| p.0 == k) {
                slot.1 = v;
            }
        }
    }
}

// 1CAB78 takes the first eligible skill. Only accept the audited
// ordinary, unoccupied branch (tools/replay_nd_entry_patrol.py).
// Unknown higher-priority candidates are not assumed to be ineligible.
fn supported(skills: u64) -> bool {
    const EARLIER: u64 = (1 << 2) | (1 << 7) | (1 << 14) | (1 << 15) | (1 << 16);
    const SLOT: u64 = 1 << 18;
    skills & SLOT != 0 && skills & (SLOT - 1) & !EARLIER == 0
}

// 1949C belongs to the actual armed combat idle controller. In the
// adapter the independent anim_gunout override is normally *absent*
// on Soldiers (unlike SecurityGuard). Demeanor 1 may be retained
// when the controller switches from aware to combat on acquisition.
// The caller has already established an explicit gunout birth.
pub(super) fn controller_requests_pose(a: &crate::npc::Agent) -> bool {
    a.in_combat() && sid(&npc_state(a)) == 0x9edc_41ef
}

// 1DA9C0 / 292424: a pending query is not a clear result. A completed
// trace uses the fraction of the full segment, including exactly 3/4.
fn accepted(hit: Option<f32>) -> bool {
    hit.is_none_or(|f| f >= 0.75)
}

// 52996C registers spined with no local displacement as targChest;
// F6D80 -> 172890 selects it as slot zero. 171F98 stores the posed
// world point. Only model the ordinary ground branch of 2519D0 here.
// This point belongs to the *report*, not the frame a skill reads it.
pub(super) fn ordinary_player(session: &Session) -> bool {
    session.death.is_none()
        && session.player.as_ref().is_some_and(|p| {
            p.controls
                && p.anim
                    .as_ref()
                    .zip(session.anim_table.as_ref())
                    .is_some_and(|(anim, table)| anim.mode(table) == crate::player::Mode::Ground)
        })
}

fn spine_world(pos: [f32; 3], rot: [f32; 4], joints: &[Option<Vec3>; 14]) -> Option<[f32; 3]> {
    let point = Vec3::from_array(pos) + Quat::from_array(rot) * joints[5]?;
    point.is_finite().then_some(point.to_array())
}

pub(super) fn sighted_player(session: &Session) -> Option<[f32; 3]> {
    if !ordinary_player(session) {
        return None;
    }
    posed_player(&session.stage)
}

pub(super) fn posed_player(stage: &Stage) -> Option<[f32; 3]> {
    let (pos, rot) = stage.player_locator?;
    let pose = stage.foot_pose.as_ref()?;
    if pose.layers.is_empty() {
        return None;
    }
    spine_world(pos, rot, &pose.snow_joints())
}

/// Post-Flynn standing light Soldier, BCAS20097. 1B56B4/1B0814
/// publish the posed head's targEye position; 2519D0/F36E4 requests
/// the Player's grounded slot zero (targChest), not a capsule point.
/// This supplies the endpoints only; it does not recreate the native
/// vision scheduler, acquisition timings or other Soldier variants.
pub(super) fn first_train_sight_scope(session: &Session, name: u32, agent: &crate::npc::Agent) -> bool {
    if name != sid("ai-propane-guy-1") || agent.bound.is_some() || agent.ap.is_some() {
        return false;
    }
    let Some(game) = &session.game else {return false;};
    let Some((node, sub)) = game.rt.inner.task else {return false;};
    !game.rt.dc.uc1 && !game.rt.dc.uc3
        && game.rt.inner.tasks.nodes.get(node).and_then(|n| n.subnodes.get(sub))
            .is_some_and(|sub| sub.id == sid("train-wreck-flaming-boxcar"))
        && session.stage.spawners.get(&name)
            .is_some_and(|s| s.process_type == sid("Soldier") && s.art_group.as_deref() == Some("npc-normal-base"))
}

pub(super) fn first_train_sight_segment(session: &Session, name: u32, agent: &crate::npc::Agent) -> Option<(Vec3, Vec3)> {
    let stage = &session.stage;
    let birth = stage.binding_generation(name);
    let head = session.npcs.iter().filter(|npc| npc.name == name && !npc.guardian
            && npc.birth.as_ref().and_then(|b| b.last_generation) == Some(birth)
            && stage.entities.get(&name).is_some_and(|all| all.contains(&npc.entity)))
        .find_map(|npc| npc.sensor_head)?;
    let body = glam::Mat4::from_rotation_translation(Quat::from_rotation_y(agent.yaw), agent.position.into());
    let eye = (body * head).transform_point3(Vec3::Z * 0.07);
    let chest = Vec3::from_array(sighted_player(session)?);
    (eye.is_finite() && chest.is_finite() && eye.distance_squared(chest) > 1e-8).then_some((eye, chest))
}

pub(super) fn step(session: &mut Session, dt: f32) {
    let mut state = std::mem::take(&mut session.stage.upper);
    let stage = &session.stage;
    let ordinary = ordinary_player(session);
    let mut updated = HashSet::new();
    for npc in &session.npcs {
        let name = npc.name;
        // Only the authoritative mesh carries the prior pose. Birth stamp
        // and explicit owners take priority over the standing controller.
        let Some(shoulder) = npc.sensor_shoulder else {
            continue;
        };
        if npc.birth.as_ref().and_then(|b| b.last_generation)
            != Some(stage.binding_generation(name))
            || !npc.gunout
            || npc.guardian
            || !stage.visible.contains(&name)
            || stage.npc(name) != Some(false)
            || stage.binding_parent(name).is_some()
            || stage.animations.contains_key(&name)
            || stage.rear_terminal.contains_key(&name)
            || stage.scripted_deaths.contains_key(&name)
        {
            continue;
        }
        let Some(a) = stage.agents.get(name) else {
            continue;
        };
        let perch_stance = ordinary_ap::owns_stance(stage, name, a);
        if a.defunct
            || a.health <= 0.
            || a.grappled
            || a.bound.is_some()
            || a.ap.is_some()
            || a.order.is_some()
            || a.entry_patrol.is_some()
            || a.speed != 0.
            || a.anim_gunout == Some(false)
            || !a.weapon_visible
            || a.weapon_lowered
            || !(perch_stance || supported(a.config.skills))
        {
            continue;
        }
        let Some(spawn) = stage.spawners.get(&name) else {
            continue;
        };
        let Some(data) = stage.combat.as_deref() else {
            continue;
        };
        let Some((_, Some(skill), Some(_))) = data.npc_weapon(a.archetype) else {
            continue;
        };
        if soldier_anim_profile(spawn, Some(data)).is_none()
            || spawn.properties.iter().any(|(k, _)| *k == 0x5c51_4121)
            || !updated.insert(name)
        {
            continue;
        }
        let player = sid("player");
        let eligible = !stage.player_focus_ignored
            && controller_requests_pose(a)
            && a.prefer_target.is_none_or(|target| target == player)
            && a.has_confirmed_contact(player);
        let from =
            Vec3::from_array(a.position) + Quat::from_rotation_y(a.yaw) * shoulder + Vec3::Y * 0.25;
        // 291458 -> 23A808 -> 29B6C reads the saved primary
        // contact +64 (252040 -> 1D6FE0 -> 23A97C -> 29AF4).
        // No report means unknown, not a clear line, and we never
        // resample a now-occluded player's pose between reports.
        let target = a.player_sight_point.filter(|_| eligible && ordinary);
        // 297AE0 -> 296CE4 publishes the stored report after
        // movement completion. It reaches the same slot-five spring
        // without first taking 291458/292424 (the slot-18 query).
        let hit = if perch_stance {
            None
        } else {
            target
                .filter(|_| from.is_finite())
                .map(|end| stage.ground.raycast(from.to_array(), end))
        };
        let enabled = if perch_stance {
            target.is_some()
        } else {
            hit.is_some_and(accepted)
        };
        if !enabled && !state.contains_key(&name) {
            if trace_npc_visual(name) && a.in_combat() {
                eprintln!(
                    "nd-posture-check t={:.3} actor={name:08x} eligible={eligible} mode={:?} confirmed={} preferred={:?} point={target:.3?} fraction={hit:.3?} perch={perch_stance}",
                    stage.now,
                    session
                        .player
                        .as_ref()
                        .and_then(|p| Some(p.anim.as_ref()?.mode(session.anim_table.as_ref()?))),
                    a.has_confirmed_contact(player),
                    a.prefer_target
                );
            }
            continue;
        }
        let ctl = state.entry(name).or_default();
        if let Some(end) = target {
            // 1A7980 converts the stored point to actor space. 1A9184
            // subtracts +5376 directly (the query's extra Y belongs
            // only to its obstruction test). No actor yaw or damage
            // is written here.
            let local = Quat::from_rotation_y(-a.yaw)
                * (Vec3::from_array(end) - Vec3::from_array(a.position));
            let desired = (local - shoulder).try_normalize();
            if let Some(direction) = desired {
                // 1A94A4 / 1A9690: require the ordinary idle layer,
                // its 0x8000 flag and no remaining transition owner.
                // Do not infer a mixed layer's weight from wall time.
                let flagged = npc.animator.unmixed_state() == Some(0x9edc_41ef)
                    && session.npc_anim.as_ref().is_some_and(|(graph, table)| {
                        table
                            .get(0x9edc_41ef)
                            .and_then(|s| graph.dc.mem.u32(s.address + 12).ok())
                            .is_some_and(|mask| mask & 0x8000 != 0)
                    });
                let feedback = if flagged && ctl.feedback_ready(enabled) {
                    // 86E148 -> 2A204 -> 1D710 reads posed +Z in
                    // actor space. A missing prop takes 205CC8.
                    session.carried.previous_root_axis(
                        data,
                        skill.weapon,
                        npc.entity,
                        npc.sensor_socket,
                    )
                } else {
                    None
                };
                ctl.arm_axes.sweep(direction, feedback, dt);
                if trace_npc_visual(name) {
                    eprintln!(
                        "nd-sweep t={:.3} actor={name:08x} feedback={feedback:.6?} desired={direction:.6?} phases={:.7?} prior={:.6}",
                        stage.now,
                        ctl.arm_axes.phases(),
                        ctl.value
                    );
                }
            }
        }
        ctl.advance(enabled, dt);
        if trace_npc_visual(name) {
            eprintln!(
                "nd-posture t={:.3} actor={name:08x} active={enabled} weight={:.7} shoulder={from:.3?} point={target:.3?} fraction={hit:.3?} perch={perch_stance}",
                stage.now, ctl.value
            );
        }
    }
    state.retain(|name, _| updated.contains(name));
    session.stage.upper = state;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_slot_five_weight_and_release_retain_velocity() {
        let mut c = Controller::default();
        assert!(!c.overrides_feedback());
        // BCAS20097 original 295458 / 2387DC, 16 ms clock.
        for (on, n, value, velocity) in [
            (true, 1, 0.031647906, 3.601988),
            (true, 1, 0.10596694, 5.459974),
            (true, 1, 0.2004613, 6.2094703),
            (true, 17, 0.9722117, 0.39474112),
            (true, 35, 0.99999356, 0.00009834587),
            (false, 1, 0.99802047, -0.24151643),
            (false, 19, 0.63278073, -1.4251564),
        ] {
            for _ in 0..n {
                c.advance(on, 0.016);
            }
            assert!((c.value - value).abs() < 1e-6, "{}", c.value);
            assert!((c.velocity - velocity).abs() < 1e-5, "{}", c.velocity);
            assert!(c.overrides_feedback());
        }
        let mut inputs = npc_inputs();
        c.apply(&mut inputs);
        assert_eq!(inputs.info.iter().find(|p| p.0 == 80).unwrap().1, c.value);
        assert!(inputs.info.contains(&(92, 0.5)) && inputs.info.contains(&(96, 0.5)));
        for _ in 0..60 {
            c.advance(false, 0.016);
        }
        assert!(!c.overrides_feedback());
    }
    #[test]
    fn ordinary_sight_uses_the_posed_spine_not_a_fresh_body_sample() {
        // replay_nd_upper_axes.py: 2519D0 slot 0 returns [2,5,7]
        // rather than the alternate player slot [4,2,3].
        let mut joints = [None; 14];
        joints[13] = Some(Vec3::new(4., 2., 3.));
        let rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2).to_array();
        assert_eq!(crate::snow_contact::JOINTS[5], "spined");
        assert!(spine_world([1., 3., 8.], rot, &joints).is_none());
        joints[5] = Some(Vec3::new(1., 2., 1.));
        let point = spine_world([1., 3., 8.], rot, &joints).unwrap();
        joints[5] = Some(Vec3::NAN);
        assert!(spine_world([1., 3., 8.], rot, &joints).is_none());
        assert!(Vec3::from_array(point).abs_diff_eq(Vec3::new(2., 5., 7.), 1e-6));
    }
    #[test]
    fn sweep_uses_pre_update_residual_and_a_separate_info_pair() {
        let mut c = Controller::default();
        for _ in 0..15 {
            assert!(!c.feedback_ready(true));
            c.advance(true, 0.016);
        }
        assert!((c.value - 0.9153158).abs() < 1e-6);
        assert!(c.feedback_ready(true));
        assert!(!c.feedback_ready(false));
        c.arm_axes.sweep(Vec3::new(1., 0., 1.), None, 0.016);
        let mut inputs = npc_inputs();
        c.apply(&mut inputs);
        let read = |key| {
            inputs
                .info
                .iter()
                .filter(|p| p.0 == key)
                .map(|p| p.1)
                .collect::<Vec<_>>()
        };
        assert_eq!(read(92), [c.arm_axes.phases()[0]]);
        assert!(read(92)[0] < 0.5);
        assert_eq!(read(140), [0.5]);
    }
    #[test]
    fn contact_threshold_and_audited_priority_scope() {
        let mask = 0x1a405c084;
        assert!(supported(mask));
        assert!(!supported(mask & !(1 << 18)));
        assert!(!supported(mask | (1 << 4)));
        assert!(accepted(None));
        assert!(accepted(Some(1.5 / 2.)));
        assert!(!accepted(Some(1.49 / 2.)));
    }
}
