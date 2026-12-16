// SPDX-License-Identifier: MPL-2.0
//! The Unity 2017.4.24f1 Mono forward HumanPose path for checked mode-1 rigs.
use super::*;
use crate::native::{math::boolean, world::World};
mod get2017;
mod math;
mod tdof;
use math::{Anatomy, Axes, compose};

pub(in crate::native::bind::animation::human_pose) fn avatar_bind_anatomy(
    local: &[GatheredLocal],
    parents: &[i32],
    roles: &[i32; 25],
    masses: &[f32; 25],
) -> Option<(Vec<GatheredLocal>, Vec3, Quat)> {
    let global = compose(local, parents)?;
    let (center, orientation) = {
        let anatomy = Anatomy {
            posed: &global,
            role_to_node: roles,
            masses,
            neutral_orientation: Quat::IDENTITY,
            human_scale: 1.,
        };
        (anatomy.center()?, anatomy.orientation()?)
    };
    Some((global, center, orientation))
}

const HUMAN: &str = "m_Avatar.m_Human.data";
const SKELETON: &str = "m_Skeleton.data";
// UnityPlayer RVA 1185EB0 in XYZ order, each offset is relative to
// that finger's spread and three stretches. Shared by 7FFD90 and 8000C0.
const FINGER_LANES: [[Option<usize>; 3]; 3] = [
    [None, Some(1), Some(0)],
    [None, None, Some(2)],
    [None, None, Some(3)],
];
const TWIST_ROLES: [(usize, usize, usize); 8] = [
    (16, 18, 1),
    (14, 16, 0),
    (17, 19, 1),
    (15, 17, 0),
    (3, 5, 3),
    (1, 3, 2),
    (4, 6, 3),
    (2, 4, 2),
];

fn unsupported(cause: &str) -> crysirror_dotnet::clr::Error {
    host(format!("Unity 2017 SetHumanPose unsupported: {cause}"))
}

fn fields(value: &F) -> Option<&Fields> {
    if let F::Struct(value) = value {
        Some(value)
    } else {
        None
    }
}

fn field_array<'a>(f: &'a Fields, path: &str) -> Option<&'a [F]> {
    if let Some(F::Array(data)) = props::field(f, path) {
        Some(data)
    } else {
        None
    }
}

fn list_i32<const N: usize>(f: &Fields, path: &str) -> Option<[i32; N]> {
    field_array(f, path)?
        .iter()
        .map(|v| match v {
            F::Int(v) => i32::try_from(*v).ok(),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()
}

fn list_f32<const N: usize>(f: &Fields, path: &str) -> Option<[f32; N]> {
    let field = props::field(f, path)?;
    if let F::Array(values) = field {
        values
            .iter()
            .map(|v| props::num(Some(v)).map(|x| x as f32))
            .collect::<Option<Vec<_>>>()?
            .try_into()
            .ok()
    } else {
        props::floats(Some(field), N)?.try_into().ok()
    }
}

fn vec3(f: &Fields, path: &str) -> Option<Vec3> {
    let v = props::floats(props::field(f, path), 3)?;
    Some(Vec3::from_array(v.get(..3)?.try_into().ok()?))
}

fn quat(f: &Fields, path: &str) -> Option<Quat> {
    Some(Quat::from_array(list_f32(f, path)?))
}

fn pose_row(row: &F) -> Option<GatheredLocal> {
    let row = fields(row)?;
    Some(GatheredLocal {
        translation: vec3(row, "t")?,
        rotation: quat(row, "q")?,
        scale: vec3(row, "s")?,
    })
}

fn unit(q: Quat) -> bool {
    (q.length_squared() - 1.).abs() <= 1e-4
}
fn valid_trs(x: GatheredLocal) -> bool {
    x.translation.is_finite()
        && unit(x.rotation)
        && x.scale.is_finite()
        && x.scale.min_element() > 1e-6
}

/// The compact→source scatter must agree with the serialized stable skeleton
/// IDs. Do not infer a layout from role ordinals or from current object names.
struct SetMapping {
    human_to_local: Vec<usize>,
}

impl SetMapping {
    fn from_authored(source: &Fields, target_count: usize) -> Option<Self> {
        let src = field_array(source, "m_Avatar.m_AvatarSkeleton.data.m_ID")?;
        let full_nodes = field_array(source, "m_Avatar.m_AvatarSkeleton.data.m_Node")?;
        let human = field_array(source, "m_Avatar.m_Human.data.m_Skeleton.data.m_ID")?;
        let map = field_array(source, "m_Avatar.m_HumanSkeletonIndexArray")?;
        if human.len() != map.len()
            || src.len() != target_count
            || full_nodes.len() != src.len()
            || fields(full_nodes.first()?)?.int("m_ParentId") != Some(-1)
            || map.first() != Some(&F::Int(0))
        {
            return None;
        }
        let id = |f: &F| {
            let F::Int(n) = *f else { return None };
            u32::try_from(n)
                .ok()
                .or_else(|| i32::try_from(n).ok().map(|n| n as u32))
        };
        let mut ids = HashMap::with_capacity(src.len());
        for (i, key) in src.iter().enumerate() {
            if ids.insert(id(key)?, i).is_some() {
                return None;
            }
        }
        let mut seen = vec![false; src.len()];
        let mut human_to_local = Vec::with_capacity(map.len());
        for (key, row) in human.iter().zip(map) {
            let i = *ids.get(&id(key)?)?;
            if seen[i] || row != &F::Int(i as i64) {
                return None;
            }
            seen[i] = true;
            human_to_local.push(i);
        }
        Some(Self { human_to_local })
    }
}

struct Rig {
    authored: Vec<GatheredLocal>,
    parents: Vec<i32>,
    axes: Vec<Option<Axes>>,
    roles: [i32; 25],
    hands: Option<[[i32; 15]; 2]>,
    masses: [f32; 25],
    scale: f32,
    neutral: Quat,
    twist: [f32; 4],
    tdof: bool,
}

impl Rig {
    fn read(source: &Fields, compact: &SetMapping) -> R<Self> {
        let human = props::field(source, HUMAN)
            .and_then(fields)
            .ok_or_else(|| unsupported("missing authored human data"))?;
        let tdof = match props::field(human, "m_HasTDoF") {
            Some(F::Bool(v)) => *v,
            Some(F::Int(0)) => false,
            Some(F::Int(1)) => true,
            _ => return Err(unsupported("invalid authored translation-degree flag")),
        };
        let rig = Self::decode(human, compact, tdof)
            .ok_or_else(|| unsupported("unverified authored skeleton, role adjacency or axes"))?;
        if tdof && !tdof::matches_supported_profile(&rig.parents, &rig.roles, &rig.axes) {
            return Err(unsupported(
                "missing or unsupported translation-degree reference",
            ));
        }
        Ok(rig)
    }

    fn decode(human: &Fields, compact: &SetMapping, tdof: bool) -> Option<Self> {
        let rows = field_array(human, "m_SkeletonPose.data.m_X")?;
        let nodes = field_array(human, &format!("{SKELETON}.m_Node"))?;
        let raw_axes = field_array(human, &format!("{SKELETON}.m_AxesArray"))?;
        if rows.len() != nodes.len() || rows.len() != compact.human_to_local.len() {
            return None;
        }
        let authored = rows.iter().map(pose_row).collect::<Option<Vec<_>>>()?;
        let mut parents = Vec::with_capacity(rows.len());
        let mut axes = Vec::with_capacity(rows.len());
        for (i, entry) in nodes.iter().enumerate() {
            let entry = fields(entry)?;
            let parent = i32::try_from(entry.int("m_ParentId")?).ok()?;
            if (i == 0 && parent != -1)
                || (i > 0 && (parent < 0 || parent as usize >= i))
                || !valid_trs(authored[i])
            {
                return None;
            }
            parents.push(parent);
            let axis = entry.int("m_AxesId")?;
            if axis < 0 {
                axes.push(None);
                continue;
            }
            let raw = fields(raw_axes.get(axis as usize)?)?;
            let mode = i32::try_from(raw.int("m_Type")?).ok()?;
            if mode != 1 {
                return None;
            }
            axes.push(Some(Axes {
                pre: quat(raw, "m_PreQ")?,
                post: quat(raw, "m_PostQ")?,
                sign: vec3(raw, "m_Sgn")?,
                min: vec3(raw, "m_Limit.m_Min")?,
                max: vec3(raw, "m_Limit.m_Max")?,
                mode,
            }));
        }
        let roles: [i32; 25] = list_i32(human, "m_HumanBoneIndex")?;
        if roles[0] != 1 || parents.get(1) != Some(&0) || roles[22..] != [-1; 3] {
            return None;
        }
        let hands = match (human.bool("m_HasLeftHand")?, human.bool("m_HasRightHand")?) {
            (false, false) => None,
            (true, true) => Some([
                list_i32(human, "m_LeftHand.data.m_HandBoneIndex")?,
                list_i32(human, "m_RightHand.data.m_HandBoneIndex")?,
            ]),
            _ => return None,
        };
        let present = roles[..22].iter().filter(|&&i| i >= 0).count();
        let required = 1 + present + if hands.is_some() { 30 } else { 0 };
        // Retain the previously verified complete-body guard for TDoF,
        // nonadjacent rigs and the active finger solver.
        if present != 22 && (tdof || hands.is_some()) {
            return None;
        }
        if roles[..22]
            .iter()
            .enumerate()
            .any(|(i, &j)| (j < 0 && crate::humanoid::required(i)) || j < -1)
        {
            return None;
        }
        if rows.len() < required || rows.len() > required + if tdof { 2 } else { 0 } {
            return None;
        }
        let mut seen = vec![false; rows.len()];
        seen[0] = true;
        for &node in roles[..22]
            .iter()
            .filter(|&&j| j >= 0)
            .chain(hands.iter().flatten().flatten())
        {
            let slot = seen.get_mut(usize::try_from(node).ok()?)?;
            if *slot || axes.get(node as usize)?.is_none() {
                return None;
            }
            *slot = true;
        }
        if seen
            .iter()
            .zip(&axes)
            .any(|(&mapped, axis)| !mapped && axis.is_some())
            || TWIST_ROLES
                .iter()
                .any(|&(a, b, _)| parents[roles[b] as usize] != roles[a])
        {
            return None;
        }
        if present != 22 && !get2017::direct_body_hierarchy(&parents, &roles) {
            return None;
        }
        let masses: [f32; 25] = list_f32(human, "m_HumanBoneMass")?;
        let scale = human.float("m_Scale")? as f32;
        let neutral = quat(human, "m_RootX.q")?;
        let twist = [
            human.float("m_ArmTwist")? as f32,
            human.float("m_ForeArmTwist")? as f32,
            human.float("m_UpperLegTwist")? as f32,
            human.float("m_LegTwist")? as f32,
        ];
        if !scale.is_finite()
            || scale <= 0.
            || !unit(neutral)
            || !twist.iter().all(|v| (0. ..=1.).contains(v))
            || !masses.iter().all(|v| v.is_finite() && *v >= 0.)
        {
            return None;
        }
        Some(Self {
            authored,
            parents,
            axes,
            roles,
            hands,
            masses,
            scale,
            neutral,
            twist,
            tdof,
        })
    }

    // 7FFD90: disabled hands leave their rows alone; a valid complete
    // map uses the same mode-one signed limits as body roles.
    fn apply_finger_muscles(&self, pose: &mut [GatheredLocal], muscles: &[f32; 95]) -> Option<()> {
        if let Some(hands) = self.hands {
            for (side, map) in hands.into_iter().enumerate() {
                for (j, bone) in map.into_iter().enumerate() {
                    let base = 55 + 20 * side + 4 * (j / 3);
                    let lanes = FINGER_LANES[j % 3];
                    let d = Vec3::from_array(
                        lanes.map(|lane| lane.map_or(0., |lane| muscles[base + lane])),
                    );
                    let b = bone as usize;
                    pose[b].rotation = self.axes[b]?.mode1_rotation(d)?;
                }
            }
        }
        Some(())
    }

    fn resolve_absent_body_muscles(&self, muscle: &[f32; 95]) -> [f32; 95] {
        let mut lanes = *muscle;
        // 1E1810, before 1DE330 decodes the pose, routes absent neck
        // channels to head, half of UpperChest to Chest, then Chest to
        // Spine. Shoulder channels enter corresponding upper arm lanes.
        for (role, from, to, count, factor) in [
            (10, 9, 12, 3, [1.; 3]),
            (9, 6, 3, 3, [0.5; 3]),
            (8, 3, 0, 3, [1.; 3]),
            (12, 37, 39, 2, [0.15, 0.28125, 0.]),
            (13, 46, 48, 2, [0.15, 0.28125, 0.]),
        ] {
            if self.roles[role] < 0 {
                for i in 0..count {
                    lanes[to + i] += lanes[from + i] * factor[i];
                    lanes[from + i] = 0.;
                }
            }
        }
        lanes
    }

    fn solve(
        &self,
        root: GatheredLocal,
        body: GatheredLocal,
        muscle: &[f32; 95],
    ) -> Option<Vec<GatheredLocal>> {
        if !valid_trs(root) || !valid_trs(body) || !muscle.iter().all(|v| v.is_finite()) {
            return None;
        }
        let mut pose = self.authored.clone();
        let lanes = self.resolve_absent_body_muscles(muscle);
        // 1DE330 → 1DE400 → 1EE740. Axes are in native anatomy order.
        for (role, &bone) in self.roles[1..22].iter().enumerate() {
            if bone < 0 {
                continue;
            }
            let index = bone as usize;
            let m = Vec3::from_array(std::array::from_fn(|axis| {
                crate::humanoid::muscle_from_bone(role + 1, axis).map_or(0., |i| lanes[i])
            }));
            pose[index].rotation = self.axes[index]?.mode1_rotation(m)?;
        }
        self.apply_finger_muscles(&mut pose, &lanes)?;
        if self.tdof {
            tdof::apply_public_rest_offsets(
                &mut pose,
                &self.authored,
                &self.parents,
                &self.roles,
                &self.axes,
            )?;
        }
        let solved_world = compose(&pose, &self.parents)?;
        let anatomy = Anatomy {
            posed: &solved_world,
            role_to_node: &self.roles,
            masses: &self.masses,
            neutral_orientation: self.neutral,
            human_scale: self.scale,
        };
        let inverse = anatomy.orientation()?.conjugate();
        let hips = self.roles[0] as usize;
        pose[hips].translation = inverse * (solved_world[hips].translation - anatomy.center()?);
        pose[hips].rotation = inverse * solved_world[hips].rotation;
        pose[0] = multiply(
            root,
            GatheredLocal {
                translation: body.translation * self.scale,
                ..body
            },
        );
        for (prole, crole, t) in TWIST_ROLES {
            let p = self.roles[prole] as usize;
            let c = self.roles[crole] as usize;
            let axes = self.axes[p]?;
            let old = pose[p].rotation;
            let child_world = old * pose[c].rotation;
            let mut a = axes.mode1_coordinates(old)?;
            a.x *= self.twist[t];
            let attenuated = axes.mode1_rotation(a)?;
            let u = (attenuated * axes.post * Vec3::X).try_normalize()?;
            let v = (old * axes.post * Vec3::X).try_normalize()?;
            let axis = u.cross(v);
            let q = Quat::from_xyzw(axis.x, axis.y, axis.z, 1. + u.dot(v));
            if !q.is_finite() || q.length_squared() <= 1e-6 {
                return None;
            }
            let corrected = (q.normalize() * attenuated).normalize();
            pose[p].rotation = corrected;
            pose[c].rotation = (corrected.conjugate() * child_world).normalize();
        }
        // Only compact Hips is converted through desired body-world and then
        // back relative to actual root-world. Other compact locals stay local.
        let global = multiply(pose[0], pose[hips]);
        let q = root.rotation.conjugate();
        pose[hips] = GatheredLocal {
            translation: (q * (global.translation - root.translation)) / root.scale,
            rotation: (q * global.rotation).normalize(),
            scale: global.scale / root.scale,
        };
        pose[0] = root;
        pose.iter().copied().all(valid_trs).then_some(pose)
    }
}

fn multiply(a: GatheredLocal, b: GatheredLocal) -> GatheredLocal {
    GatheredLocal {
        translation: a.translation + a.rotation * (a.scale * b.translation),
        rotation: (a.rotation * b.rotation).normalize(),
        scale: a.scale * b.scale,
    }
}

fn world_root(world: &World, id: i32) -> R<GatheredLocal> {
    let mat = world.world_matrix(id)?;
    let rotation = world.world_rotation(id)?;
    // 548020 projects each actual scaled column onto the corresponding
    // world-rotation axis. Neither column length nor a hierarchy scale
    // product is equivalent for rotated nonuniform ancestors.
    let scale = Vec3::new(
        mat.x_axis.truncate().dot(rotation * Vec3::X),
        mat.y_axis.truncate().dot(rotation * Vec3::Y),
        mat.z_axis.truncate().dot(rotation * Vec3::Z),
    );
    Ok(GatheredLocal {
        translation: mat.w_axis.truncate(),
        rotation,
        scale,
    })
}

fn stock_rotation(q: Quat) -> Quat {
    // 54B4E0: divide by lane-local norm from two adjacent-pair sums.
    let raw = q.to_array();
    let sum = raw.map(|a| a * a);
    let pair: [f32; 4] = std::array::from_fn(|i| sum[i] + sum[(i + 1) & 3]);
    Quat::from_array(std::array::from_fn(|i| {
        let norm = pair[i] + pair[(i + 2) & 3];
        if norm > 1e-30 {
            raw[i] / norm.sqrt()
        } else {
            if i == 3 { 1. } else { 0. }
        }
    }))
}

fn set(e: &Engine, vm: &mut Runtime, args: &[Value]) -> R<Option<Value>> {
    if args[0].is_null() {
        return Ok(boolean(false));
    }
    let key = vm
        .get_field(args[0].as_object()?, "m_Ptr")?
        .as_native_int()?;
    if key == 0 {
        // Retail 8092AB returns false; the installed wrapper logs the warning.
        return Ok(boolean(false));
    }
    let body = GatheredLocal {
        translation: e.layouts.vec3(vm, &args[1])?,
        rotation: e.layouts.quat(vm, &args[2])?,
        scale: Vec3::ONE,
    };
    let muscle: [f32; 95] = vm
        .array_values(&args[3])?
        .iter()
        .map(f32_arg)
        .collect::<R<Vec<_>>>()?
        .try_into()
        .map_err(|_| host("HumanPose muscle buffer has incorrect length"))?;
    let mut world = e.world()?;
    let resources = e.animators()?;
    let handler = resources
        .poses_2017
        .get(&key)
        .ok_or_else(|| host("Unknown HumanPoseHandler handle"))?;
    let compact = SetMapping::from_authored(&handler.source, handler.transforms.len())
        .ok_or_else(|| unsupported("missing authored compact mapping"))?;
    let rig = Rig::read(&handler.source, &compact)?;
    let (all, any) =
        compact
            .human_to_local
            .iter()
            .skip(1)
            .fold((true, false), |(all, any), &source| {
                let present = handler.transforms[source].is_some();
                (all && present, any || present)
            });
    if any && !all {
        return Err(unsupported("partially bound target hierarchy"));
    }
    let mut unique = std::collections::HashSet::new();
    unique.insert(handler.root);
    let mut pending = Vec::new();
    for (n, &source) in compact.human_to_local.iter().enumerate().skip(1) {
        let Some(id) = handler.transforms[source] else {
            continue;
        };
        let tr = world.tr(id)?;
        let parent = handler.transforms[compact.human_to_local[rig.parents[n] as usize]];
        if !unique.insert(id) || tr.rect.is_some() || tr.parent != parent {
            return Err(unsupported("non-matching live Transform hierarchy"));
        }
        pending.push((n, id));
    }
    let pose = rig
        .solve(world_root(&world, handler.root)?, body, &muscle)
        .ok_or_else(|| unsupported("non-finite, degenerate, or unverified body-frame solve"))?;
    // No world mutation occurs until validation and pose computation both
    // succeeded. 1EB970 scatters via the owned mapping; 7CAE10 skips slot 0
    // and null links, and writes local position and rotation, never scale.
    for (n, id) in pending {
        let tr = world.tr_mut(id)?;
        let next_q = stock_rotation(pose[n].rotation);
        if tr.position != pose[n].translation || tr.rotation != next_q {
            tr.position = pose[n].translation;
            tr.rotation = next_q;
            world.mark_changed(id);
        }
    }
    Ok(boolean(true))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    get2017::install(vm, e);
    on(
        vm,
        e,
        POSE,
        &["INTERNAL_CALL_Internal_SetHumanPose"],
        4,
        true,
        set,
    );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
