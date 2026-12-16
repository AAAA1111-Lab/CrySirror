// SPDX-License-Identifier: MPL-2.0
//! PhysicsModule RaycastCommand and RaycastHit are blittable structs in
//! 2018.2. Finish predecessors first. Publish results only after validating
//! every command and the entire destination; return an already-complete job.
use super::*;
use crate::native::bind::jobs;
const CMD: &str = "UnityEngine.RaycastCommand";
const INPUT: usize = 36;
const OUTPUT: usize = 44;
fn word(s: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(s[offset..offset + 4].try_into().unwrap())
}
fn scalar(s: &[u8], offset: usize) -> f32 {
    f32::from_bits(word(s, offset) as u32)
}
fn vec(s: &[u8], offset: usize) -> Vec3 {
    Vec3::new(
        scalar(s, offset),
        scalar(s, offset + 4),
        scalar(s, offset + 8),
    )
}
fn hit(dst: &mut [u8], id: i32, h: &SurfaceHit) {
    let (face, weights) = h.triangle.unwrap_or((u32::MAX, [1., 0., 0.]));
    for (base, v) in [(0, h.point), (12, h.normal)] {
        for (i, c) in v.to_array().into_iter().enumerate() {
            let p = base + i * 4;
            dst[p..p + 4].copy_from_slice(&c.to_le_bytes());
        }
    }
    dst[24..28].copy_from_slice(&face.to_le_bytes());
    dst[28..32].copy_from_slice(&h.distance.to_le_bytes());
    dst[32..36].copy_from_slice(&weights[1].to_le_bytes());
    dst[36..40].copy_from_slice(&weights[2].to_le_bytes());
    dst[40..44].copy_from_slice(&id.to_le_bytes());
}
fn plan(src: &[u8], capacity: usize) -> R<usize> {
    let mut size = 0usize;
    for cmd in src.chunks_exact(INPUT) {
        let n = word(cmd, 32);
        if n <= 0
            || !vec(cmd, 0).is_finite()
            || !vec(cmd, 12).is_finite()
            || scalar(cmd, 24).is_nan()
        {
            return Err(host("invalid RaycastCommand"));
        }
        size = size
            .checked_add(n as usize)
            .filter(|n| *n <= capacity)
            .ok_or_else(|| host("raycast result buffer too small"))?;
    }
    Ok(size)
}
/// A 2019 sweep command layout: byte size and the offsets of direction,
/// distance and layer mask (maxHits follows the mask).
#[derive(Clone, Copy)]
enum Sweep {
    Sphere,
    Capsule,
    Box,
}
impl Sweep {
    fn layout(self) -> (&'static str, usize, usize) {
        match self {
            Sweep::Sphere => ("UnityEngine.SpherecastCommand", 40, 16),
            Sweep::Capsule => ("UnityEngine.CapsulecastCommand", 52, 28),
            Sweep::Box => ("UnityEngine.BoxcastCommand", 64, 40),
        }
    }
    fn query(self, cmd: &[u8]) -> R<ShapeQuery> {
        match self {
            Sweep::Sphere => ShapeQuery::new(&Shape::Ball { radius: scalar(cmd, 12) }, Pose::at(vec(cmd, 0))).map_err(anyhow_err),
            Sweep::Capsule => geometry::capsule(vec(cmd, 0), vec(cmd, 12), scalar(cmd, 24)),
            Sweep::Box => {
                let q = glam::Quat::from_xyzw(scalar(cmd, 24), scalar(cmd, 28), scalar(cmd, 32), scalar(cmd, 36));
                ShapeQuery::new(&Shape::Cuboid { half_extents: vec(cmd, 12) }, Pose { translation: vec(cmd, 0), rotation: q })
                    .map_err(anyhow_err)
            }
        }
    }
}
/// Sphere/capsule/box cast batches (2019.4 B37B40/B27E90/B27800): each
/// command writes up to maxHits RaycastHits nearest first; the job is
/// complete on return like the raycast batch.
fn sweep_batch(e: &Engine, vm: &mut Runtime, a: &[Value], kind: Sweep) -> R<Option<Value>> {
    let (name, input, direction_at) = kind.layout();
    let length = |v: &Value| -> R<usize> {
        usize::try_from(v.as_i32()?).ok().filter(|&n| n <= 1_048_576).ok_or_else(|| host("invalid cast batch length"))
    };
    let n = length(&a[2])?;
    let capacity = length(&a[4])?;
    if length(&a[5])? == 0 {
        return Err(host("minCommandsPerJob must be positive"));
    }
    for (ty, size) in [(name, input), (HIT, OUTPUT)] {
        let handle = e.managed_type(vm, ty)?;
        if vm.unmanaged_size(&handle)? != Some(size) {
            return Err(host(format!("unsupported {ty} batch layout")));
        }
    }
    jobs::complete_all(e, vm)?;
    if n > 0 {
        let src = vm.read_native(a[1].as_native_int()? as usize, n * input)?;
        let mut total = 0usize;
        for cmd in src.chunks_exact(input) {
            let max = word(cmd, direction_at + 20);
            if max <= 0 || !vec(cmd, direction_at).is_finite() || scalar(cmd, direction_at + 12).is_nan() {
                return Err(host(format!("invalid {name}")));
            }
            total = total.checked_add(max as usize).filter(|n| *n <= capacity).ok_or_else(|| host("cast result buffer too small"))?;
        }
        let dest = a[3].as_native_int()? as usize;
        vm.check_guest_range(dest, total * OUTPUT)?;
        let mut bytes = vec![0; total * OUTPUT];
        let include = auto::physics_flag(e, vm, "m_QueriesHitTriggers", true)?;
        let mut base = 0;
        for cmd in src.chunks_exact(input) {
            let direction = vec(cmd, direction_at);
            let distance = scalar(cmd, direction_at + 12);
            let mask = word(cmd, direction_at + 16);
            let max = word(cmd, direction_at + 20) as usize;
            let mut found = vec![];
            if distance >= 0. && direction.try_normalize().is_some() {
                let query = kind.query(cmd)?;
                for id in geometry::eligible(e, mask, include)? {
                    if let Some(target) = geometry::placed(e, vm, id)?
                        && let Some(h) = query.sweep(direction, distance, &target).map_err(anyhow_err)?
                    {
                        found.push((id, h));
                    }
                }
            }
            found.sort_by(|a, b| a.1.distance.total_cmp(&b.1.distance).then(a.0.cmp(&b.0)));
            for (slot, (id, h)) in found.into_iter().take(max).enumerate() {
                let offset = base + slot * OUTPUT;
                hit(&mut bytes[offset..offset + OUTPUT], id, &h)
            }
            base += max * OUTPUT;
        }
        vm.write_native(dest, &bytes)?;
    }
    let ty = e.managed_type(vm, "Unity.Jobs.JobHandle")?;
    let done = vm.default_value(&ty)?;
    put(vm, &a[6], done)?;
    Ok(None)
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for (name, kind) in [
        ("UnityEngine.SpherecastCommand", Sweep::Sphere),
        ("UnityEngine.CapsulecastCommand", Sweep::Capsule),
        ("UnityEngine.BoxcastCommand", Sweep::Box),
    ] {
        let method = format!("Schedule{}castBatch_Injected", &name[12..name.len() - 11]);
        on(vm, e, name, &[&method], 7, true, move |e, vm, a| sweep_batch(e, vm, a, kind));
    }
    on(
        vm,
        e,
        CMD,
        &["ScheduleRaycastBatch_Injected"],
        7,
        true,
        |e, vm, a| {
            let length = |v: &Value| -> R<usize> {
                usize::try_from(v.as_i32()?)
                    .ok()
                    .filter(|&n| n <= 1_048_576)
                    .ok_or_else(|| host("invalid raycast batch length"))
            };
            let n = length(&a[2])?;
            let capacity = length(&a[4])?;
            let per_job = length(&a[5])?;
            if per_job == 0 {
                return Err(host("minCommandsPerJob must be positive"));
            }
            for (name, size) in [(CMD, INPUT), (HIT, OUTPUT)] {
                let ty = e.managed_type(vm, name)?;
                if vm.unmanaged_size(&ty)? != Some(size) {
                    return Err(host(format!("unsupported {name} batch layout")));
                }
            }
            jobs::complete_all(e, vm)?;
            if n > 0 {
                let src = vm.read_native(a[1].as_native_int()? as usize, n * INPUT)?;
                let dest = a[3].as_native_int()? as usize;
                let len = plan(&src, capacity)? * OUTPUT;
                vm.check_guest_range(dest, len)?;
                let mut bytes = vec![0; len];
                let mut base = 0;
                let include = auto::physics_flag(e, vm, "m_QueriesHitTriggers", true)?;
                let backfaces = auto::physics_flag(e, vm, "m_QueriesHitBackfaces", false)?;
                for group in src.chunks(per_job * INPUT) {
                    for cmd in group.chunks_exact(INPUT) {
                        let origin = vec(cmd, 0);
                        let direction = vec(cmd, 12).normalize_or_zero();
                        let distance = scalar(cmd, 24);
                        let mask = word(cmd, 28);
                        let max = word(cmd, 32) as usize;
                        let mut found = vec![];
                        if distance >= 0. && direction != Vec3::ZERO {
                            for id in geometry::eligible(e, mask, include)? {
                                if let Some(h) = geometry::placed(e, vm, id)?.and_then(|s| {
                                    s.ray_from_outside(origin, direction, distance, backfaces)
                                }) {
                                    found.push((id, h))
                                }
                            }
                        }
                        found.sort_by(|a, b| {
                            a.1.distance.total_cmp(&b.1.distance).then(a.0.cmp(&b.0))
                        });
                        for (slot, (id, h)) in found.into_iter().take(max).enumerate() {
                            let offset = base + slot * OUTPUT;
                            hit(&mut bytes[offset..offset + OUTPUT], id, &h)
                        }
                        base += max * OUTPUT;
                    }
                }
                vm.write_native(dest, &bytes)?;
            }
            let ty = e.managed_type(vm, "Unity.Jobs.JobHandle")?;
            let done = vm.default_value(&ty)?;
            put(vm, &a[6], done)?;
            Ok(None)
        },
    );
}
#[test]
fn hit_offsets_and_multi_command_bounds() -> anyhow::Result<()> {
    let mut buf = [0; INPUT * 2];
    buf[32] = 2;
    buf[INPUT + 32] = 1;
    assert!(plan(&buf, 2).is_err());
    assert_eq!(plan(&buf, 3)?, 3);
    let mut out = [0; OUTPUT];
    hit(
        &mut out,
        27,
        &SurfaceHit {
            point: Vec3::X,
            normal: Vec3::Y,
            distance: 3.5,
            triangle: Some((17, [0.2, 0.5, 0.3])),
        },
    );
    assert_eq!(vec(&out, 0), Vec3::X);
    assert_eq!(vec(&out, 12), Vec3::Y);
    assert_eq!(word(&out, 24), 17);
    assert_eq!(scalar(&out, 28), 3.5);
    assert_eq!(scalar(&out, 36), 0.3);
    assert_eq!(word(&out, 40), 27);
    Ok(())
}
