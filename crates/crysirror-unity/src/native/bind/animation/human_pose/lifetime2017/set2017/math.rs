// SPDX-License-Identifier: MPL-2.0
//! Verified mode-1 coordinates and the anatomical mass frame for SetHumanPose.
use super::GatheredLocal;
use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

const ROLES: usize = 25;
const HIPS: usize = 0;
const LEFT_UPPER_LEG: usize = 1;
const RIGHT_UPPER_LEG: usize = 2;
const SPINE: usize = 7;
const CHEST: usize = 8;
const UPPER_CHEST: usize = 9;
const NECK: usize = 10;
const LEFT_SHOULDER: usize = 12;
const RIGHT_SHOULDER: usize = 13;
const LEFT_UPPER_ARM: usize = 14;
const RIGHT_UPPER_ARM: usize = 15;

pub(super) struct Anatomy<'a> {
    pub(super) posed: &'a [GatheredLocal],
    pub(super) role_to_node: &'a [i32; ROLES],
    pub(super) masses: &'a [f32; ROLES],
    pub(super) neutral_orientation: Quat,
    pub(super) human_scale: f32,
}

impl Anatomy<'_> {
    fn position(&self, role: usize) -> Option<Vec3> {
        let node = usize::try_from(self.role_to_node[role]).ok()?;
        let p = self.posed.get(node)?.translation;
        p.is_finite().then_some(p)
    }

    fn average<const N: usize>(&self, roles: [usize; N]) -> Option<Vec3> {
        let mut sum = self.position(roles[0])?;
        for role in roles.into_iter().skip(1) {
            sum += self.position(role)?;
        }
        // 1DE720 multiplies by 1/2, 1/3 or 1/4 rather than
        // dividing the individual positions; preserve that ordering.
        Some(sum * (1. / N as f32))
    }

    /// Native 1DE720, jump table 1DEC30 (native anatomy order, not the
    /// managed HumanBodyBones enum). Optional upper-body joints genuinely
    /// change the center point, and a missing joint contributes no mass.
    fn anatomical_point(&self, role: usize) -> Option<Vec3> {
        match role {
            HIPS => self.average([RIGHT_UPPER_LEG, LEFT_UPPER_LEG, SPINE]),
            1 => self.average([1, 3]), // left thigh
            2 => self.average([2, 4]), // right thigh
            3 => self.average([3, 5]), // left shin
            4 => self.average([4, 6]), // right shin
            SPINE if self.role_to_node[CHEST] >= 0 => self.average([SPINE, CHEST]),
            SPINE => Some(
                0.45 * (self.position(LEFT_UPPER_ARM)? + self.position(RIGHT_UPPER_ARM)?)
                    + 0.1 * self.position(SPINE)?,
            ),
            CHEST if self.role_to_node[UPPER_CHEST] >= 0 => self.average([CHEST, UPPER_CHEST]),
            CHEST | UPPER_CHEST
                if [NECK, LEFT_SHOULDER, RIGHT_SHOULDER]
                    .into_iter()
                    .all(|r| self.role_to_node[r] >= 0) =>
            {
                self.average([role, NECK, LEFT_SHOULDER, RIGHT_SHOULDER])
            }
            CHEST | UPPER_CHEST => self.average([role, LEFT_UPPER_ARM, RIGHT_UPPER_ARM]),
            NECK => self.average([10, 11]),
            12 => self.average([12, 14]),
            13 => self.average([13, 15]),
            14 => self.average([14, 16]),
            15 => self.average([15, 17]),
            16 => self.average([14, 18]), // 1DEB1D uses upper arm, unlike role 17.
            17 => self.average([17, 19]),
            _ => self.position(role),
        }
    }

    /// Physical mass weighting; these are serialized authoring data, not
    /// weights estimated from output. The native loop visits all 25 roles.
    pub(super) fn center(&self) -> Option<Vec3> {
        let mut sum = Vec3::ZERO;
        let mut total = 0.;
        for (role, weight) in self.masses.iter().copied().enumerate() {
            if self.role_to_node[role] < 0 {
                continue;
            }
            if !weight.is_finite() || weight < 0. {
                return None;
            }
            sum += self.anatomical_point(role)? * weight;
            total += weight;
        }
        (total.is_finite() && total > 0.).then_some(sum / total)
    }

    /// 1DED50 gets the model axes from bilateral arm/leg centers, then
    /// removes the avatar's authored neutral orientation. The measured
    /// 1EE860 branch has positive trace; other branches remain out of scope.
    pub(super) fn orientation(&self) -> Option<Quat> {
        let l_leg = self.position(LEFT_UPPER_LEG)?;
        let r_leg = self.position(RIGHT_UPPER_LEG)?;
        let l_arm = self.position(LEFT_UPPER_ARM)?;
        let r_arm = self.position(RIGHT_UPPER_ARM)?;
        let up = (0.5 * (r_arm + l_arm) - 0.5 * (r_leg + l_leg)).try_normalize()?;
        let lateral = ((r_arm - l_arm) + (r_leg - l_leg)).try_normalize()?;
        let forward = lateral.cross(up);
        let right = up.cross(forward);
        let trace = right.x + up.y + forward.z;
        if forward.length_squared() < 1e-10 || !trace.is_finite() || trace <= 0. {
            return None;
        }
        let s = 2. * (trace + 1.).sqrt();
        let q = Quat::from_xyzw(
            (up.z - forward.y) / s,
            (forward.x - right.z) / s,
            (right.y - up.x) / s,
            0.25 * s,
        );
        unit(q * self.neutral_orientation.conjugate())
    }
}

fn unit(q: Quat) -> Option<Quat> {
    let len = q.length();
    (len.is_finite() && len > 1e-6).then_some(q / len)
}

#[derive(Clone, Copy)]
pub(super) struct Axes {
    pub(super) pre: Quat,
    pub(super) post: Quat,
    pub(super) sign: Vec3,
    pub(super) min: Vec3,
    pub(super) max: Vec3,
    pub(super) mode: i32,
}

impl Axes {
    /// 1EDF70 -> 1E7540 mode 1, at the final extraction *before*
    /// 1E5948 overwrites the inverse-retargeted local rotations.
    pub(super) fn mode1_coordinates(self, local_rotation: Quat) -> Option<Vec3> {
        if self.mode != 1
            || !self.sign.is_finite()
            || !self.min.is_finite()
            || !self.max.is_finite()
            || !near_unit(self.pre)
            || !near_unit(self.post)
        {
            return None;
        }
        let [x, y, z, w] = if local_rotation.to_array().into_iter().all(f32::is_nan) {
            // Observed stock empty target; tracks its NaNs rather than
            // silently treating them as a rest pose.
            [f32::NAN; 4]
        } else if near_unit(local_rotation) {
            (self.pre.conjugate() * (local_rotation * self.post))
                .normalize()
                .to_array()
        } else {
            return None;
        };
        // 1E779D checks magnitude and substitutes positive epsilon,
        // not copysign(epsilon, w). This is tangent, not ZYX Euler.
        let d = if w.abs() < 1e-6 { 1e-6 } else { w };
        let (x, y, z) = (x / d, y / d, z / d);
        let swing_divisor = 1. + x * x;
        let a = [x, (y - x * z) / swing_divisor, (z + x * y) / swing_divisor];
        Some(Vec3::from_array(std::array::from_fn(|i| {
            let angle = 2. * (a[i] * 1.0_f32.copysign(self.sign[i])).atan();
            let limit = if angle < 0. { self.min[i] } else { self.max[i] };
            if (angle < 0. && limit < 0.) || (angle >= 0. && limit > 0.) {
                angle / limit.abs()
            } else if limit == 0. {
                0.
            } else {
                angle
            }
        })))
    }

    pub(super) fn mode1_rotation(self, local_coordinates: Vec3) -> Option<Quat> {
        if self.mode != 1
            || !self.sign.is_finite()
            || !self.min.is_finite()
            || !self.max.is_finite()
            || local_coordinates
                .to_array()
                .into_iter()
                .any(f32::is_infinite)
            || !near_unit(self.pre)
            || !near_unit(self.post)
        {
            return None;
        }
        // 1EC283 -> 7C90E0 -> 7CC440. The sign bias applies to
        // tangent coordinates, after the original remainder and saturation.
        let [x, y, z] = std::array::from_fn(|i| {
            let v = local_coordinates[i];
            let min = self.min[i];
            let max = self.max[i];
            let limit = if v < 0. { min } else { max };
            let radians = if (v < 0. && limit < 0.) || (v >= 0. && limit > 0.) {
                v.abs() * limit
            } else if limit == 0. {
                0.
            } else {
                v
            };
            let half_cap = f32::from_bits(0x3fc90fd3);
            let half = if radians.is_nan() {
                // SSE maxps chooses its second operand for NaN. An empty
                // hierarchy generates NaN muscle lanes but finite stock Qs.
                -half_cap
            } else {
                let shifted = radians.abs() + PI;
                let wrapped = shifted - (shifted / TAU).trunc() * TAU - PI;
                let signed = f32::from_bits(wrapped.to_bits() ^ (radians.to_bits() & 0x8000_0000));
                (0.5 * signed).clamp(-half_cap, half_cap)
            };
            half.tan() * 1.0_f32.copysign(self.sign[i])
        });
        // 1EC2CB, 1EC2CF then 1DBC10 restores the authored basis.
        let q = Quat::from_xyzw(x, y + x * z, z - x * y, 1.).normalize();
        let q = (self.pre * (q * self.post.conjugate())).normalize();
        q.is_finite().then_some(q)
    }
}

fn near_unit(q: Quat) -> bool {
    (q.length_squared() - 1.).abs() <= 1e-4
}

/// 1EABF0 applies the actual authored parent links in stable array order.
/// An external Transform ancestor must never be inserted in this chain.
pub(super) fn compose(local: &[GatheredLocal], parents: &[i32]) -> Option<Vec<GatheredLocal>> {
    if local.len() != parents.len() || parents.first().copied()? != -1 {
        return None;
    }
    let mut world = Vec::<GatheredLocal>::with_capacity(local.len());
    for (i, (&tr, &parent)) in local.iter().zip(parents).enumerate() {
        if !tr.translation.is_finite() || !tr.scale.is_finite() || !near_unit(tr.rotation) {
            return None;
        }
        if i == 0 {
            world.push(tr);
        } else {
            let p = world.get(usize::try_from(parent).ok()?)?;
            world.push(GatheredLocal {
                translation: p.translation + p.rotation * (p.scale * tr.translation),
                rotation: p.rotation * tr.rotation,
                scale: p.scale * tr.scale,
            });
        }
    }
    Some(world)
}
