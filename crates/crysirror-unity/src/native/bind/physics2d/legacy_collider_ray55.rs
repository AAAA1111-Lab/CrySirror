// SPDX-License-Identifier: MPL-2.0
//! Exact Windows x64 Unity 5.5.6f1 Collider2D.Raycast. Its query origin
//! and mask/depth ABI predate the later ContactFilter2D member ray.
use super::*;
use crate::native::bind::props::{self, mono6::matches_call};

const OWNER: &str = "UnityEngine.Collider2D";
const LEAF: &str = "INTERNAL_CALL_Raycast";
const TOKEN: u32 = 0x0600_1aa7;
const FALLBACK_DISTANCE: f32 = 100_000.0;

fn exact_abi(vm: &Runtime, e: &Engine) -> bool {
    if e.unity_version != "5.5.6f1" || !legacy_rays::verified(vm, e) {
        return false;
    }
    let Some((id, module)) = vm.assemblies().find(|(_, a)| a.name == "UnityEngine") else {
        return false;
    };
    let (Ok(owner), Ok(vec), Ok(hit), Ok(method)) = (
        vm.find_type(id, OWNER),
        vm.find_type(id, "UnityEngine.Vector2"),
        vm.find_type(id, HIT),
        module.method(TOKEN),
    ) else {
        return false;
    };
    method.owner == owner.token
        && method.name == LEAF
        && matches_call(
            method,
            &[
                TypeSig::Class(owner.token),
                TypeSig::ByRef(Box::new(TypeSig::ValueType(vec.token))),
                TypeSig::SzArray(Box::new(TypeSig::ValueType(hit.token))),
                TypeSig::R4,
                TypeSig::I4,
                TypeSig::R4,
                TypeSig::R4,
            ],
            &TypeSig::I4,
        )
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if exact_abi(vm, e) {
        on(vm, e, OWNER, &[LEAF], 7, true, raycast);
    }
}

fn raycast(e: &Engine, vm: &mut Runtime, args: &[Value]) -> R<Option<Value>> {
    let id = e.world()?.id(&args[0])?;
    let heading = e.layouts.vec2(vm, &args[1])?;
    let distance = f32_arg(&args[3])?;
    let mut filter = legacy_rays::mask_depth(e, &args[4..])?;
    if let Some((lo, hi, _)) = filter.depth.as_mut()
        && *lo > *hi
    {
        std::mem::swap(lo, hi);
    }
    let off = props::get_floats(e, id, "m_Offset", &[0.0, 0.0])?;
    let origin = {
        let world = e.world()?;
        let transform = world.transform_of(world.owner(id)?)?;
        world
            .world_matrix(transform)?
            .transform_point3(Vec3::new(off[0], off[1], 0.0))
            .truncate()
    };
    let infinite = distance == f32::INFINITY;
    if !origin.is_finite() || !heading.is_finite() || !(distance.is_finite() || infinite) {
        return Ok(Some(Value::I32(0)));
    }
    let length = heading.length();
    let unit = if length == 0.0 {
        Vec2::ZERO
    } else {
        heading * length.recip()
    };
    // Stock forms a signed segment. A finite negative distance casts in the
    // opposite direction, with positive output distances/fractions.
    let limit = if infinite {
        FALLBACK_DISTANCE
    } else {
        distance
    };
    let mut segment = origin + unit * limit - origin;
    let mut extent = segment.length();
    if !extent.is_finite() {
        segment = origin + unit * FALLBACK_DISTANCE - origin;
        extent = segment.length();
        if !extent.is_finite() {
            return Ok(Some(Value::I32(0)));
        }
    }
    let candidates = colliders(e)?
        .into_iter()
        .filter(|c| c.id != id)
        .collect::<Vec<_>>();
    // This legacy member explicitly permits initial overlap even when the
    // global QueriesStartInColliders switch is false. Other siblings remain
    // candidates; only the receiving collider is excluded.
    let hits = cast(&candidates, &filter, origin, segment, extent, 0.0);
    let items = hits
        .into_iter()
        .map(|mut hit| {
            if infinite {
                hit.fraction = hit.distance;
            }
            hit_value(e, vm, Some(&hit))
        })
        .collect::<R<Vec<_>>>()?;
    fill_buffer(vm, &args[2], items)
}

#[cfg(test)]
#[path = "legacy_collider_ray55_tests.rs"]
mod tests;
