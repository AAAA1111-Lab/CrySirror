// SPDX-License-Identifier: MPL-2.0
//! The main, dynamic character slot, separate from gadgetry. The owner is
//! handed off once by the death state; a dead NPC is neither a live combat
//! controller nor a static prop that should reset to its spawner transform.
use crate::{ground::Ground, prop_motion::Sim};
use anyhow::{Context, Result, ensure};
use crysirror_physics::{
    BodyDesc, BodyHandle, BodyKey, BodyKind, ColliderDesc, MassOverride, Pose, Shape,
};
use glam::{Mat4, Quat, Vec3};
use std::collections::{BTreeMap, HashSet};

pub(crate) struct Capsule {
    pub map: Option<(usize, Mat4)>,
    pub bind: Mat4,
    pub mass: f32,
    pub inertia: Vec3,
    pub center: Vec3,
    pub ends: [Vec3; 2],
    pub radius: f32,
    pub friction: f32,
    pub restitution: f32,
    pub damping: [f32; 2],
}
pub(crate) enum Limit {
    Hinge([f32; 2]),
    Cone {
        twist: [f32; 2],
        swing: f32,
        plane: [f32; 2],
    },
}
pub(crate) struct Link {
    pub child: usize,
    pub parent: usize,
    pub frames: [Mat4; 2],
    pub limit: Limit,
}
pub(crate) struct Rig {
    pub bodies: Vec<Capsule>,
    pub links: Vec<Link>,
    pub spans: Vec<(usize, usize, usize)>,
    pub parents: Vec<Option<usize>>,
    pub names: Vec<String>,
}
pub(crate) struct Library {
    pub rig: Rig,
    pub animation: crate::gadget::PoseLibrary,
}

fn pose(m: Mat4) -> Pose {
    let (_, r, t) = m.to_scale_rotation_translation();
    Pose {
        rotation: r.normalize(),
        translation: t,
    }
}
fn matrix(p: Pose) -> Mat4 {
    Mat4::from_rotation_translation(p.rotation, p.translation)
}
impl Rig {
    // hkaSkeletonMapperData simple entries hold A-from-B, where A is
    // ragdoll space and B the animation rig. Only unmapped intermediates
    // on a declared chain use the embedded chain direction.
    pub(crate) fn seed(&self, actor: Mat4, global: &[Mat4]) -> Result<Vec<Mat4>> {
        ensure!(
            global.len() >= self.parents.len(),
            "short actor animation palette"
        );
        let mut out = self
            .bodies
            .iter()
            .map(|b| {
                b.map
                    .map_or(Mat4::IDENTITY, |(j, m)| actor * global[j] * m.inverse())
            })
            .collect::<Vec<_>>();
        for &(i, a, b) in &self.spans {
            let start = self.bodies[a].bind;
            let rel = start.inverse();
            let from = rel
                .transform_point3(self.bodies[b].bind.w_axis.truncate())
                .try_normalize()
                .context("empty bind span")?;
            let to = out[a]
                .inverse()
                .transform_point3(out[b].w_axis.truncate())
                .try_normalize()
                .context("empty posed span")?;
            out[i] = out[a]
                * Mat4::from_quat(Quat::from_rotation_arc(from, to))
                * rel
                * self.bodies[i].bind;
        }
        ensure!(
            out.iter().all(|m| m.is_finite()),
            "nonfinite actor physics seed"
        );
        Ok(out)
    }
}

/// 0x1B9F84..1BA050, after eligibility (type 3, allowed, no delay).
/// Controller 0 is the full-body script; controller 1 must also release.
pub(crate) fn switch_due(ticks: u32, busy: [bool; 2], already: bool) -> bool {
    !already && ticks > 3 && !busy[0] && !busy[1]
}
#[derive(Default)]
pub(crate) struct Death {
    pub ticks: u32,
    pub tracks: Vec<crate::gadget::Track>,
    pub previous: Vec<Mat4>,
    pub sim: Option<Running>,
}
pub(crate) struct Running {
    sim: Sim,
    bodies: Vec<BodyHandle>,
    pieces: BTreeMap<(u32, usize), BodyHandle>,
    terrain: HashSet<[[u32; 3]; 3]>,
    // Preserve the original local pose of all unmapped render joints.
    source: Vec<Mat4>,
    origin: Mat4,
    pelvis: Mat4,
}
impl Running {
    pub(crate) fn start(
        r: &Rig,
        origin: Mat4,
        source: Vec<Mat4>,
        now: &[Mat4],
        previous: &[Mat4],
        dt: f32,
    ) -> Result<Self> {
        ensure!(
            now.len() == r.bodies.len() && !now.is_empty(),
            "invalid actor physics seed"
        );
        let mut sim = Sim::new()?;
        let mut bodies = Vec::with_capacity(now.len());
        for (i, (b, &m)) in r.bodies.iter().zip(now).enumerate() {
            let [a, z] = b.ends;
            let axis = z - a;
            let orientation = axis
                .try_normalize()
                .map_or(Quat::IDENTITY, |n| Quat::from_rotation_arc(Vec3::Y, n));
            let collider = ColliderDesc {
                shape: Shape::Capsule {
                    radius: b.radius,
                    half_height: axis.length() * 0.5,
                },
                local_pose: Pose {
                    translation: (a + z) * 0.5,
                    rotation: orientation,
                },
                friction: b.friction,
                restitution: b.restitution,
                ..Default::default()
            };
            let mut desc = BodyDesc {
                kind: BodyKind::Dynamic,
                pose: pose(m),
                mass: Some(b.mass),
                mass_override: Some(MassOverride {
                    center: Some(b.center),
                    inertia: Some((b.inertia, Quat::IDENTITY)),
                }),
                linear_damping: b.damping[0],
                angular_damping: b.damping[1],
                ccd: true,
                ..Default::default()
            };
            // The incoming keyframe velocities are measured in world space,
            // including movement of its rigid parent. No authored impulse.
            if let Some(&prev) = previous.get(i).filter(|_| dt > 0.) {
                desc.linear_velocity =
                    (m.transform_point3(b.center) - prev.transform_point3(b.center)) / dt;
                let dq = desc.pose.rotation * pose(prev).rotation.conjugate();
                desc.angular_velocity = if dq.w < 0. { -dq } else { dq }.to_scaled_axis() / dt;
            }
            bodies.push(sim.world.upsert(
                BodyKey {
                    id: 0x8000_0000 | i as u32,
                    generation: 1,
                },
                &desc,
                &[collider],
            )?);
        }
        for link in &r.links {
            // Rapier measures the second body in the first body's frame.
            // The pack stores A (child), then B (parent).
            let a = bodies[link.parent];
            let b = bodies[link.child];
            let frame = [pose(link.frames[1]), pose(link.frames[0])];
            match link.limit {
                Limit::Hinge(limits) => {
                    sim.world.create_framed_hinge(a, b, frame, limits)?;
                }
                Limit::Cone {
                    twist,
                    swing,
                    plane,
                } => {
                    use std::f32::consts::FRAC_PI_2;
                    sim.world
                        .create_swing_twist_joint(a, b, frame, twist, swing)?;
                    // The second cone atom (+0x124) uses A.x and B.y,
                    // **perpendicular** zero. BCAS 0x9ce318..0x9ce3d8
                    // measures pi/2 - angle, so reverse the two bounds.
                    // Frame 0 here is B, the parent. The original cone
                    // already enforces [-swing, swing] about any plane.
                    if plane[0] > -swing || plane[1] < swing {
                        let mut axes = frame;
                        axes[0].rotation *= Quat::from_rotation_z(FRAC_PI_2);
                        sim.world.create_angular_distance_limit(
                            a, b, axes, [FRAC_PI_2 - plane[1], FRAC_PI_2 - plane[0]],
                        )?;
                    }
                }
            }
        }
        Ok(Self {
            sim,
            bodies,
            pieces: Default::default(),
            terrain: Default::default(),
            source,
            origin,
            pelvis: now[0],
        })
    }

    pub(crate) fn step(&mut self, r: &Rig, ground: &mut Ground, dt: f32) -> Result<()> {
        if dt < 1e-5 {
            return Ok(());
        }
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = -lo;
        for (b, &h) in r.bodies.iter().zip(&self.bodies) {
            let s = self.sim.world.state(h)?;
            let radius = b.radius + b.ends[0].length().max(b.ends[1].length());
            let from = s.pose.translation;
            let to = from + dt * s.linear_velocity;
            lo = lo.min(from.min(to) - Vec3::splat(radius));
            hi = hi.max(from.max(to) + Vec3::splat(radius));
        }
        let mut removed = vec![];
        for (&(id, group), &h) in &self.pieces {
            if let Some(m) = ground.registered_piece(id, group) {
                self.sim.world.set_kinematic_target(h, pose(m))?;
            } else {
                self.sim.world.remove(self.sim.world.key(h)?)?;
                removed.push((id, group));
            }
        }
        for k in removed {
            self.pieces.remove(&k);
        }
        let tris =
            ground.articulated_contacts(lo, hi, &mut self.terrain, |id, i, m, local, pat| {
                if self.pieces.contains_key(&(id, i)) {
                    return Ok(());
                }
                let tris = local
                    .iter()
                    .zip(pat)
                    .filter(|(_, p)| {
                        **p & (crate::collision::PAT_PASS_THRU | crate::collision::PAT_WATER) == 0
                    })
                    .map(|(t, _)| t.map(Vec3::from_array))
                    .collect::<Vec<_>>();
                if !tris.is_empty() {
                    let h = self.sim.add(
                        BodyDesc {
                            pose: pose(m),
                            kind: BodyKind::KinematicPosition,
                            ..Default::default()
                        },
                        &tris,
                    )?;
                    self.pieces.insert((id, i), h);
                }
                Ok(())
            })?;
        self.sim.fixed(&tris)?;
        self.sim.world.step_fixed(dt)?;
        Ok(())
    }

    /// Diagnostic only: after handoff the static locator (and the nearest
    /// walkable height under it) no longer determines contact.
    pub(crate) fn capsules(&self, r: &Rig) -> Result<Vec<([[f32; 3]; 2], f32)>> {
        r.bodies.iter().zip(&self.bodies).map(|(b, &h)| {
            let m = matrix(self.sim.world.state(h)?.pose);
            Ok((b.ends.map(|p| m.transform_point3(p).to_array()), b.radius))
        }).collect()
    }

    pub(crate) fn presented(&self, r: &Rig) -> Result<(Mat4, Vec<(usize, Mat4)>)> {
        let motion = matrix(self.sim.world.state(self.bodies[0])?.pose) * self.pelvis.inverse();
        let frame = motion * self.origin;
        let mut target = vec![None; r.names.len()];
        for (c, &h) in r.bodies.iter().zip(&self.bodies) {
            if let Some((joint, offset)) = c.map {
                target[joint] =
                    Some(frame.inverse() * matrix(self.sim.world.state(h)?.pose) * offset);
            }
        }
        let mut edits = Vec::with_capacity(self.bodies.len());
        for (j, value) in target.iter().enumerate() {
            let Some(m) = value else { continue };
            let mut p = r.parents[j];
            let mut parent = p.map_or(Mat4::IDENTITY, |i| self.source[i]);
            while let Some(i) = p {
                if let Some(t) = target[i] {
                    parent = t * self.source[i].inverse() * parent;
                    break;
                }
                p = r.parents[i];
            }
            edits.push((j, parent.inverse() * *m));
        }
        Ok((frame, edits))
    }
}
