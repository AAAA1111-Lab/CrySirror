// SPDX-License-Identifier: MPL-2.0
//! Stock Unity 2017 inverse HumanPose for finite direct mode-one body rigs.
use super::*;
use crysirror_dotnet::clr::value::ManagedByRef;

// Native body-role parents, not managed HumanBodyBones ordinals. Restrict
// this path to the measured direct skeleton, including direct twist limbs.
const PARENT_ROLE: [usize; 22] = [
    0, 0, 0, 1, 2, 3, 4, 0, 7, 8, 9, 10, 9, 9, 12, 13, 14, 15, 16, 17, 5, 6,
];
const RESTRICT: [usize; 10] = [12, 13, 14, 15, 1, 2, 16, 17, 3, 4];
const PROXIMAL: [(usize, usize); 4] = [(14, 16), (15, 17), (1, 3), (2, 4)];
const ENDPOINTS: [(usize, usize); 4] = [(1, 5), (2, 6), (14, 18), (15, 19)];
const RESTORE: [usize; 5] = [18, 19, 5, 6, 11];
const DISTAL: [(usize, usize); 4] = [(16, 18), (17, 19), (3, 5), (4, 6)];

fn read_error(cause: &str) -> crysirror_dotnet::clr::Error {
    host(format!("Unity 2017 GetHumanPose unsupported: {cause}"))
}

fn rotation(q: Quat) -> Option<Quat> {
    let len2 = q.length_squared();
    (len2.is_finite() && len2 > 1e-20).then_some(q / len2.sqrt())
}

fn arc(from: Vec3, to: Vec3) -> Option<Quat> {
    let size = (from.length_squared() * to.length_squared()).sqrt();
    if !size.is_finite() || size <= 1e-12 {
        return None;
    }
    let v = from.cross(to);
    rotation(Quat::from_xyzw(v.x, v.y, v.z, size + from.dot(to)))
}

fn align(q: Quat, desired: Quat, authored_post: Quat) -> Option<Quat> {
    let now = rotation(q * authored_post)? * Vec3::X;
    let goal = rotation(desired * authored_post)? * Vec3::X;
    rotation(arc(now, goal)? * q)
}

fn tangents(q: Quat, axes: Axes) -> Option<Vec3> {
    let q = rotation(axes.pre.conjugate() * (q * axes.post))?;
    let w = if q.w.abs() < 1e-6 { 1e-6 } else { q.w };
    let Vec3 { x, y, z } = Vec3::new(q.x, q.y, q.z) / w;
    let d = 1. + x * x;
    let t = Vec3::new(x, (y - x * z) / d, (z + x * y) / d);
    t.is_finite().then_some(t)
}

fn basis(shape: Quat, axes: Axes) -> Option<Quat> {
    rotation(axes.pre * (shape * axes.post.conjugate()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sweep {
    Proximal,
    Distal,
}

// 1DF840 and 1DF0A0 share bounded skeleton transport only. The former
// suppresses Y and uses a 10x worsening window; the latter suppresses X,
// seeds authored neutral at the first correction, and tests worsening
// only after its first two passes. Inputs and outputs are adjacent locals,
// so the intermediate global frame has the proximal's parent as identity.
fn solve_pair(
    mut proximal: Quat,
    mut distal: Quat,
    near: Axes,
    far: Axes,
    sweep: Sweep,
) -> Option<(Quat, Quat)> {
    let original_proximal = proximal;
    let distal_goal = proximal * distal;
    let mut prev = 360.;
    let cap = if sweep == Sweep::Proximal { 10 } else { 5 };
    for pass in 0..cap {
        let t = tangents(distal, far)?;
        let degree = (2. * if sweep == Sweep::Proximal { t.y } else { t.x }.atan())
            .to_degrees()
            .abs();
        let can_stop_on_worsening = match sweep {
            Sweep::Proximal => degree < 1.,
            Sweep::Distal => pass > 1,
        };
        if degree < 0.1 || (can_stop_on_worsening && degree > prev) {
            break;
        }
        let shape = match sweep {
            Sweep::Proximal => Quat::from_xyzw(t.x, t.x * t.z, t.z, 1.),
            Sweep::Distal if pass == 0 => {
                proximal = basis(Quat::IDENTITY, near)?;
                Quat::IDENTITY
            }
            Sweep::Distal => Quat::from_xyzw(0., t.y, t.z, 1.),
        };
        distal = basis(rotation(shape)?, far)?;
        let projected = proximal * distal;
        let candidate = rotation((distal_goal * projected.conjugate()) * proximal)?;
        proximal = align(candidate, original_proximal, near.post)?;
        distal = rotation(proximal.conjugate() * distal_goal)?;
        prev = degree;
    }
    Some((proximal, distal))
}

fn coordinates(muscles: &[f32; 95], role: usize) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|axis| {
        crate::humanoid::muscle_from_bone(role, axis).map_or(0., |i| muscles[i])
    }))
}

pub(super) fn direct_body_hierarchy(parents: &[i32], roles: &[i32; 25]) -> bool {
    (1..22).all(|role| {
        if roles[role] < 0 {
            return true;
        }
        let mut parent = PARENT_ROLE[role];
        while roles[parent] < 0 {
            parent = PARENT_ROLE[parent];
        }
        parents[roles[role] as usize] == roles[parent]
    })
}

impl Rig {
    fn get_profile(&self) -> bool {
        if !direct_body_hierarchy(&self.parents, &self.roles) {
            return false;
        }
        let present = self.roles[..22].iter().filter(|&&i| i >= 0).count();
        match self.hands {
            None => self.authored.len() == present + 1,
            Some(hands) => {
                self.authored.len() == 53
                    && hands.iter().enumerate().all(|(side, map)| {
                        map.iter().copied().enumerate().all(|(i, bone)| {
                            let expected = if i % 3 == 0 {
                                self.roles[18 + side]
                            } else {
                                map[i - 1]
                            };
                            self.parents[bone as usize] == expected
                        })
                    })
            }
        }
    }

    fn unpack_muscles(&self, buffer: &[GatheredLocal]) -> Option<[f32; 95]> {
        let mut muscles = [0.; 95];
        for (r, &node) in self.roles.iter().enumerate().take(22).skip(1) {
            if node < 0 {
                continue;
            }
            let n = node as usize;
            let q = buffer[n].rotation;
            if !unit(q) {
                return None;
            }
            let a = self.axes[n]?.mode1_coordinates(q)?;
            if !a.is_finite() {
                return None;
            }
            for i in 0..3 {
                if let Some(slot) = crate::humanoid::muscle_from_bone(r, i) {
                    muscles[slot] = a[i];
                }
            }
        }
        // 1E73A0 calls 8000C0 for each present authored side, with
        // zero blend offset on this public path. Decode both passes.
        if let Some(hands) = self.hands {
            for (side, map) in hands.into_iter().enumerate() {
                for (j, bone) in map.into_iter().enumerate() {
                    let n = bone as usize;
                    let q = buffer[n].rotation;
                    if !unit(q) {
                        return None;
                    }
                    let a = self.axes[n]?.mode1_coordinates(q)?;
                    if !a.is_finite() {
                        return None;
                    }
                    let base = 55 + 20 * side + 4 * (j / 3);
                    for (axis, lane) in FINGER_LANES[j % 3].into_iter().enumerate() {
                        if let Some(lane) = lane {
                            muscles[base + lane] = a[axis];
                        }
                    }
                }
            }
        }
        Some(muscles)
    }

    fn rebuild_muscles(&self, buffer: &mut [GatheredLocal], muscles: &[f32; 95]) -> Option<()> {
        for (r, &node) in self.roles.iter().enumerate().take(22).skip(1) {
            if node < 0 {
                continue;
            }
            let n = node as usize;
            buffer[n].rotation = self.axes[n]?.mode1_rotation(coordinates(muscles, r))?;
        }
        self.apply_finger_muscles(buffer, muscles)
    }

    fn restrict_and_align(
        &self,
        live_world: &[GatheredLocal],
        pose: &mut [GatheredLocal],
    ) -> Option<()> {
        let mut cached: Vec<_> = live_world.iter().map(|r| r.rotation).collect();
        // 1EE390 copies Q only; the pose still carries captured live T/S.
        for (n, &parent) in self.parents.iter().enumerate() {
            pose[n].rotation = if parent < 0 {
                cached[n]
            } else {
                rotation(cached[parent as usize].conjugate() * cached[n])?
            };
        }
        for r in RESTRICT {
            if self.roles[r] < 0 {
                continue;
            }
            let n = self.roles[r] as usize;
            let parent = self.parents[n] as usize;
            let a = self.axes[n]?;
            let mut c = a.mode1_coordinates(pose[n].rotation)?;
            for i in 0..3 {
                if crate::humanoid::muscle_from_bone(r, i).is_none() {
                    c[i] = 0.;
                }
            }
            let candidate_world = cached[parent] * a.mode1_rotation(c)?;
            // 1DE610 updates this target's cached Q only, not descendants.
            cached[n] = align(candidate_world, live_world[n].rotation, a.post)?;
            pose[n].rotation = rotation(cached[parent].conjugate() * cached[n])?;
        }
        Some(())
    }

    fn compensate_limb_endpoints(
        &self,
        pose: &mut [GatheredLocal],
        live: &[GatheredLocal],
    ) -> Option<()> {
        let mut corrected = compose(pose, &self.parents)?;
        for (a, b) in ENDPOINTS {
            let a = self.roles[a] as usize;
            let b = self.roles[b] as usize;
            let at = corrected[a].translation;
            let turn = arc(corrected[b].translation - at, live[b].translation - at)?;
            let desired = rotation(turn * corrected[a].rotation)?;
            pose[a].rotation =
                rotation(corrected[self.parents[a] as usize].rotation.conjugate() * desired)?;
            // These four verified branches are disjoint. Recomputing FK is
            // equivalent on their shared (unchanged) parent inputs.
            corrected = compose(pose, &self.parents)?;
        }
        for r in RESTORE {
            let n = self.roles[r] as usize;
            corrected[n].rotation = live[n].rotation;
            pose[n].rotation = rotation(
                corrected[self.parents[n] as usize].rotation.conjugate() * corrected[n].rotation,
            )?;
        }
        Some(())
    }

    fn inverse_pose(&self, compact: &[GatheredLocal]) -> Option<(Vec3, Quat, [f32; 95])> {
        if !self.get_profile() || !compact.iter().copied().all(valid_trs) {
            return None;
        }
        let live = compose(compact, &self.parents)?;
        let mut pose = compact.to_vec();
        self.restrict_and_align(&live, &mut pose)?;
        for (a, b) in PROXIMAL {
            let a = self.roles[a] as usize;
            let b = self.roles[b] as usize;
            (pose[a].rotation, pose[b].rotation) = solve_pair(
                pose[a].rotation,
                pose[b].rotation,
                self.axes[a]?,
                self.axes[b]?,
                Sweep::Proximal,
            )?;
        }
        let first = self.unpack_muscles(&pose)?;
        self.rebuild_muscles(&mut pose, &first)?;
        self.compensate_limb_endpoints(&mut pose, &live)?;
        for (a, b) in DISTAL {
            let a = self.roles[a] as usize;
            let b = self.roles[b] as usize;
            (pose[a].rotation, pose[b].rotation) = solve_pair(
                pose[a].rotation,
                pose[b].rotation,
                self.axes[a]?,
                self.axes[b]?,
                Sweep::Distal,
            )?;
        }
        let muscles = self.unpack_muscles(&pose)?;
        // 1E5948 resets to authored locals before reconstructing the body
        // frame. Reusing the live-scale work rows here is not equivalent.
        let mut articulated = self.authored.clone();
        self.rebuild_muscles(&mut articulated, &muscles)?;
        // Public wrapper 7CF461 supplies no destination for inverse TDoF.
        // Its initialized hidden vectors remain zero, but the active flag
        // still invokes 1E6F90 here to rebase the reconstructed rest locals.
        if self.tdof {
            super::tdof::apply_public_rest_offsets(
                &mut articulated,
                &self.authored,
                &self.parents,
                &self.roles,
                &self.axes,
            )?;
        }
        let modeled = compose(&articulated, &self.parents)?;
        let anatomy = Anatomy {
            posed: &modeled,
            role_to_node: &self.roles,
            masses: &self.masses,
            neutral_orientation: self.neutral,
            human_scale: self.scale,
        };
        let hips = self.roles[0] as usize;
        let assumed = modeled[hips];
        let current = live[hips];
        let inverse = assumed.rotation.conjugate();
        let centered = inverse * (anatomy.center()? - assumed.translation) / assumed.scale;
        let position = (current.translation + current.rotation * (current.scale * centered))
            / anatomy.human_scale;
        let orientation = rotation(current.rotation * (inverse * anatomy.orientation()?))?;
        position
            .is_finite()
            .then_some((position, orientation, muscles))
    }
}

fn get(e: &Engine, vm: &mut Runtime, args: &[Value]) -> R<Option<Value>> {
    if args[0].is_null() {
        return Ok(boolean(false));
    }
    let key = vm
        .get_field(args[0].as_object()?, "m_Ptr")?
        .as_native_int()?;
    if key == 0 {
        return Ok(boolean(false));
    }
    let array = args[3].as_object()?;
    let lanes = vm.array_values(&args[3])?;
    if lanes.len() != 95 || lanes.iter().any(|v| !matches!(v, Value::F32(_))) {
        return Err(read_error("invalid public muscle buffer"));
    }
    // Check both destination shapes before any output is changed.
    e.layouts.vec3(vm, &args[1])?;
    e.layouts.quat(vm, &args[2])?;
    let (rig, compact) = {
        let world = e.world()?;
        let resources = e.animators()?;
        let handler = resources
            .poses_2017
            .get(&key)
            .ok_or_else(|| host("Unknown HumanPoseHandler handle"))?;
        let mapping = SetMapping::from_authored(&handler.source, handler.transforms.len())
            .ok_or_else(|| read_error("missing authored compact mapping"))?;
        let rig = Rig::read(&handler.source, &mapping)
            .map_err(|_| read_error("unverified authored skeleton or axes"))?;
        if !rig.get_profile() {
            return Err(read_error("requires a verified direct mode-one hierarchy"));
        }
        let mut ids = Vec::with_capacity(rig.authored.len());
        let mut compact = Vec::with_capacity(rig.authored.len());
        for (n, &offset) in mapping.human_to_local.iter().enumerate() {
            let id = handler.transforms[offset]
                .ok_or_else(|| read_error("empty or partially bound target hierarchy"))?;
            let tr = world.tr(id)?;
            if (n == 0 && id != handler.root)
                || (n != 0 && tr.parent != Some(ids[rig.parents[n] as usize]))
                || tr.rect.is_some()
                || ids.contains(&id)
            {
                return Err(read_error("unverified target hierarchy"));
            }
            ids.push(id);
            // Same immutable owned pointers as existing 7C5390 gather.
            // Source scale starts and stays one. The root has no authored
            // parent, so use its local pose even under external transforms.
            compact.push(GatheredLocal {
                translation: tr.position,
                rotation: tr.rotation,
                scale: Vec3::ONE,
            });
        }
        (rig, compact)
    };
    let (p, q, muscles) = rig
        .inverse_pose(&compact)
        .ok_or_else(|| read_error("degenerate or non-finite body reconstruction"))?;
    e.layouts.put_vec3(vm, &args[1], p)?;
    e.layouts.put_quat(vm, &args[2], q)?;
    for (index, v) in muscles.into_iter().enumerate() {
        vm.write_byref(&ManagedByRef::ArrayElement { array, index }, Value::F32(v))?;
    }
    Ok(boolean(true))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(
        vm,
        e,
        POSE,
        &["INTERNAL_CALL_Internal_GetHumanPose"],
        4,
        true,
        get,
    );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
