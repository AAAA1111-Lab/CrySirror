//! Wall-rope acquisition and the reach from a held rope to an edge.
use super::{Grip, Ground, Property, SpawnerRecord, Stage, TYPE_WALL_ROPE, WallRopeHold};
use crate::collision::{EDGE_CAN_HANG, EDGE_LADDER};
use anyhow::Result;
use glam::Vec3;

fn enabled(record: &SpawnerRecord, key: u32) -> bool {
    record
        .properties
        .iter()
        .find(|(k, _)| *k == key)
        .is_some_and(|(_, v)| matches!(v, Property::Int(i) if *i != 0))
}

// 17C118: +757 is the inverse of this authored bit. This is not the
// interaction lock (+593), nor the temporary character collision mask.
pub(super) fn allow_top_exit(record: &SpawnerRecord) -> bool {
    !enabled(record, 0x6c4b_0d04)
}

// 6A0938 -> 17B494 / 2BE1C: the upright grab frame faces the
// opposite of the rope process's local +Z. The incoming point supplies
// height, not heading. A throw can replace the original spawner frame.
pub(super) fn grab_yaw(live: Option<&glam::Mat4>, rotation: [f32; 4], previous: f32) -> f32 {
    let axis = live.map_or_else(
        || glam::Quat::from_array(rotation) * Vec3::Z,
        |frame| frame.z_axis.truncate(),
    );
    (-axis)
        .with_y(0.)
        .try_normalize()
        .map_or(previous, |v| v.x.atan2(v.z))
}

impl Stage {
    pub(super) fn wall_rope_locked(&self, id: u32, record: &SpawnerRecord) -> bool {
        // 1068B8 -> 6A0D94. Test the current value, not just initial data.
        self.wall_rope_lock
            .get(&id)
            .copied()
            .unwrap_or_else(|| enabled(record, 0x0c96_ce4a))
    }

    pub(super) fn wall_rope_event(&mut self, target: u32, event: u32) {
        // 103B10: activate is a distinct message to +592. Do not allow
        // the hand-over during the preceding toss/animate sequence.
        let locked = match event {
            0x299b_f93f => false,
            0x35b5_1789 => true,
            _ => return,
        };
        if self
            .spawners
            .get(&target)
            .is_some_and(|r| r.process_type == TYPE_WALL_ROPE)
        {
            self.wall_rope_lock.insert(target, locked);
        }
    }
}

impl WallRopeHold {
    pub(super) fn at_top(self) -> bool {
        self.hold_point().y >= self.top.y
    }

    pub(super) fn can_exit_top(self, ground: &Ground) -> bool {
        // 69FE88: +757 is permission, not evidence of a landing.
        // 69CCE0 requires reaching the fixed point. 69F6F8 then calls
        // 50C4A8 at the hand frame with f1=0.25, not Continue's 0.5.
        self.allow_top_exit
            && self.at_top()
            && super::nearest_feature_grip(ground, self.hold_point(), 0.25).is_some()
    }

    pub(super) fn climb_input(self, stick: f32, can_exit: bool) -> i8 {
        if self.swing.abs() >= 0.15
            || stick.abs() <= 0.45
            || (stick > 0. && !can_exit && self.at_top())
        {
            return 0;
        }
        stick.signum() as i8
    }
}

/// 69BCAC supplies the wall-rope component's +192 hold transform, *not*
/// the visual root or a ledge-hang pose. 53C194 rows 55/56 (mask 8):
/// 7732DF0B / 08FDB8EC probe half a metre sideways and half a metre down.
pub(super) fn wall_rope_edge(
    ground: &Ground,
    rope: WallRopeHold,
    side_input: f32,
) -> Result<Option<Grip>> {
    let facing = rope.facing();
    let side = facing.cross(Vec3::Y);
    let probe = rope.hold_point() + side * (side_input.signum() * 0.5) - Vec3::Y * 0.5;
    // 53DCC8 -> 50A548: closest segment point; test each axis of the
    // local error separately. The circumscribed sphere is broad phase only.
    let edges = ground.feature_edges_near(probe, 0.25 * 3.0f32.sqrt(), |e| {
        e.flags & (EDGE_CAN_HANG | EDGE_LADDER) != 0
    });
    let mut best: Option<(f32, Grip)> = None;
    for (index, edge, body) in edges {
        let normal = Vec3::new(edge.n1.x, 0., edge.n1.z).normalize_or_zero();
        if -normal.dot(facing) < 50f32.to_radians().cos() {
            continue;
        }
        let span = edge.p1 - edge.p0;
        let axis = span.normalize_or_zero();
        if axis == Vec3::ZERO {
            continue;
        }
        let s = (probe - edge.p0).dot(axis).clamp(0., span.length());
        let point = edge.p0 + axis * s;
        let error = point - probe;
        if error.y.abs() >= 0.25 || error.dot(side).abs() >= 0.25 || error.dot(facing).abs() >= 0.25
        {
            continue;
        }
        // 4F69D8 / 53DCC8: clearance is scaled along the downward
        // component of the sweep. Exactly 1.45 m is admissible.
        let down =
            ground.sphere_cast(point + 0.30 * edge.n1, 2.68 * edge.n1 - 10. * Vec3::Y, 0.15)?;
        if 0.25 + 10. * down.map_or(1., |h| h.t) < 1.45 {
            continue;
        }
        // Preserve deterministic host ordering for multiple valid grips.
        let distance = error.length_squared();
        if best.is_none_or(|(old, grip)| {
            distance
                .total_cmp(&old)
                .then_with(|| body.cmp(&grip.body))
                .then_with(|| index.cmp(&grip.edge))
                .is_lt()
        }) {
            best = Some((
                distance,
                Grip {
                    body,
                    edge: index,
                    s,
                },
            ));
        }
    }
    Ok(best.map(|(_, g)| g))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::{Edge, Triangle};
    use crate::ss::World;

    fn hold() -> WallRopeHold {
        WallRopeHold {
            allow_top_exit: false,
            top: Vec3::new(-215.8237, 24.517191, 70.587708),
            length: 8.,
            below: 0.,
            yaw: -std::f32::consts::FRAC_PI_2,
            swing: 0.,
            rate: 0.,
            turned: false,
            left: false,
        }
    }

    fn ledge() -> Edge {
        Edge {
            p0: Vec3::new(-215.946014, 23.945072, 70.491),
            p1: Vec3::new(-215.946014, 23.945072, 69.573),
            n0: Vec3::Y,
            n1: Vec3::X,
            prev: None,
            next: None,
            flags: 0x8004,
        }
    }

    #[test]
    fn rope_ownership_and_top_exit_are_independent() {
        let mut st = Stage::default();
        let id = 0xf13a_5d00;
        let rec = SpawnerRecord {
            name: "belltower-rope-1".into(),
            process_type: TYPE_WALL_ROPE,
            art_group: None,
            flags: 0,
            position: hold().top.to_array(),
            rotation: glam::Quat::IDENTITY.to_array(),
            parent: None,
            properties: vec![
                (0x0c96_ce4a, Property::Int(1)),
                (0x6c4b_0d04, Property::Int(1)),
            ],
        };
        st.spawners.insert(id, rec);
        let locked = |stage: &Stage| stage.wall_rope_locked(id, &stage.spawners[&id]);
        assert!(locked(&st));
        st.native_event(id, 0x971e_51ca, &[]);
        assert!(locked(&st));
        st.native_event(id, 0x299b_f93f, &[]);
        assert!(!locked(&st));
        assert!(!allow_top_exit(&st.spawners[&id]));
        st.native_event(id, 0x35b5_1789, &[]);
        assert!(locked(&st));
        st.native_event(id, 0x299b_f93f, &[]);
        st.kill(id);
        assert!(locked(&st));
        let at_top = hold();
        assert!(!at_top.can_exit_top(&st.ground));
        assert_eq!(at_top.climb_input(1., false), 0);
        assert_eq!(at_top.climb_input(-1., false), -1);
        assert_eq!(
            WallRopeHold {
                below: 0.1,
                ..at_top
            }
            .climb_input(1., false),
            1
        );
        let allowed = WallRopeHold {
            allow_top_exit: true,
            ..at_top
        };
        assert!(!allowed.can_exit_top(&st.ground));
        assert_eq!(allowed.climb_input(1., false), 0);
    }

    #[test]
    fn grab_uses_rope_heading_and_needs_a_real_top_grip() {
        let rotation = glam::Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2).to_array();
        assert!((grab_yaw(None, rotation, 0.) - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        let mut live = glam::Mat4::IDENTITY;
        live.z_axis = glam::Vec4::new(-0.9977341, -0.021612478, -0.063712835, 0.);
        let yaw = grab_yaw(Some(&live), rotation, 0.);
        let w = WallRopeHold {
            allow_top_exit: true,
            yaw,
            top: Vec3::new(-147.37715, 27.602133, 87.0627),
            ..hold()
        };
        assert!(w.facing().distance(Vec3::new(0.997967, 0., 0.063728)) < 1e-5);
        assert_eq!(grab_yaw(Some(&glam::Mat4::ZERO), rotation, 1.25), 1.25);
        let mut ground = Ground::default();
        ground.add_edges(&[Edge {
            p0: Vec3::new(-148.75, 28.75, 83.25453),
            p1: Vec3::new(-148.75, 28.75, 90.74465),
            n0: Vec3::new(-0.164399, 0.986394, 0.),
            n1: Vec3::new(-0.986394, -0.164399, 0.),
            flags: 0x8016,
            ..ledge()
        }]);
        assert!(!w.can_exit_top(&ground));
        let near = WallRopeHold {
            top: Vec3::new(-148.51, 28.75, 87.),
            ..w
        };
        assert!(near.can_exit_top(&ground));
        assert_eq!(near.climb_input(1., true), 1);
        assert!(
            !WallRopeHold {
                below: 0.01,
                ..near
            }
            .can_exit_top(&ground)
        );
        assert!(
            !WallRopeHold {
                allow_top_exit: false,
                ..near
            }
            .can_exit_top(&ground)
        );
        let far = WallRopeHold {
            top: Vec3::new(-148.49, 28.75, 87.),
            ..w
        };
        assert!(!far.can_exit_top(&ground));
        assert!(super::super::continue_grip(&ground, far.top).is_some());
    }

    #[test]
    fn original_right_reach_uses_hold_and_face_not_standing_root() -> Result<()> {
        let mut ground = Ground::default();
        let edge = ledge();
        ground.add_edges(&[
            Edge {
                n1: -Vec3::X,
                ..edge
            },
            Edge { flags: 0, ..edge },
        ]);
        assert!(wall_rope_edge(&ground, hold(), 1.)?.is_none());
        ground.add_edges(&[edge]);
        let g = wall_rope_edge(&ground, hold(), 1.)?.unwrap();
        assert_eq!(g.edge, 2);
        assert!((g.s - 0.403292).abs() < 0.001);
        assert!(wall_rope_edge(&ground, hold(), -1.)?.is_none());
        assert!(
            wall_rope_edge(
                &ground,
                WallRopeHold {
                    below: 0.47,
                    ..hold()
                },
                1.
            )?
            .is_none()
        );
        let post = WallRopeHold {
            top: Vec3::new(-215.7610, 24.3811, 70.6938),
            yaw: -0.9805,
            ..hold()
        };
        assert_eq!(wall_rope_edge(&ground, post, 1.)?.unwrap().edge, 2);
        Ok(())
    }

    #[test]
    fn original_transfer_tests_each_axis_and_downward_clearance() -> Result<()> {
        let mut ground = Ground::default();
        let edge = ledge();
        ground.add_edges(&[edge]);
        let h = WallRopeHold {
            top: edge.p0 + Vec3::new(0.24, 0.74, 0.20),
            ..hold()
        };
        assert!(wall_rope_edge(&ground, h, 1.)?.is_some());
        assert!(
            wall_rope_edge(
                &ground,
                WallRopeHold {
                    top: h.top + Vec3::X * 0.02,
                    ..h
                },
                1.
            )?
            .is_none()
        );
        let pos = edge.p0 - Vec3::Y * 0.8;
        ground.add_collision(&[Triangle {
            vertices: [
                pos + Vec3::new(-3., 0., -3.),
                pos + Vec3::new(0., 0., 3.),
                pos + Vec3::new(3., 0., -3.),
            ],
            pat: 0,
        }]);
        ground.prepare();
        assert!(wall_rope_edge(&ground, h, 1.)?.is_none());
        Ok(())
    }
}
