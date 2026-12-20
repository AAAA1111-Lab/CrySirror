// SPDX-License-Identifier: MPL-2.0
//! Typed Unity Mono 2D collider properties for the proven circle and box
//! types. Setters change the same fields the physics world reads.
use super::*;

const COLL: &str = "UnityEngine.Collider2D";
const BOX: &str = "UnityEngine.BoxCollider2D";
const CIRCLE: &str = "UnityEngine.CircleCollider2D";
const BOUNDS: &str = "UnityEngine.Bounds";
const BOX_CLASS: i32 = 61;
const CIRCLE_CLASS: i32 = 58;
const MIN_DIM: f32 = 0.0001;

#[derive(Clone, Copy)]
enum Property {
    Bounds,
    Offset,
    Trigger,
    Radius,
    Size,
    EdgeRadius,
}

impl Property {
    fn key(self) -> &'static str {
        match self {
            Self::Offset => "m_Offset",
            Self::Trigger => "m_IsTrigger",
            Self::Radius => "m_Radius",
            Self::Size => "m_Size",
            Self::EdgeRadius => "m_EdgeRadius",
            Self::Bounds => unreachable!("computed geometry, not a stored property"),
        }
    }
}

#[derive(Clone)]
struct ColliderTypes {
    circle: TypeHandle,
    rect: TypeHandle,
    vector: TypeHandle,
    bounds: TypeHandle,
}

impl ColliderTypes {
    fn receiver(&self, e: &Engine, vm: &mut Runtime, owner: &str, raw: &Value) -> R<(i32, i32)> {
        let Value::NativeInt(ptr) = raw else {
            return Err(host("Collider2D expected an IntPtr receiver"));
        };
        if *ptr == 0 {
            return Err(crate::native::world::null_reference());
        }
        let id = i32::try_from(*ptr).map_err(|_| crate::native::world::destroyed())?;
        let class = e.world()?.obj(id)?.class;
        let ty = match (class, owner) {
            (CIRCLE_CLASS, COLL | CIRCLE) => &self.circle,
            (BOX_CLASS, COLL | BOX) => &self.rect,
            _ => return Err(host("Collider2D receiver not supported by this profile")),
        };
        let _live = mono6::component_receiver(e, vm, ty, class, raw)?;
        Ok((id, class))
    }
}

fn collider_bounds(e: &Engine, id: i32, class: i32) -> R<(Vec3, Vec3)> {
    let Some(c) = colliders(e)?.into_iter().find(|c| c.id == id) else {
        let w = e.world()?;
        let tr = w.transform_of(w.owner(id)?)?;
        // Disabled collider's empty AABB remains at the Transform, not at
        // the offset shape or at the unrelated world origin.
        return Ok((w.world_position(tr)?, Vec3::ZERO));
    };
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = Vec2::splat(f32::NEG_INFINITY);
    for prim in c.prims {
        match prim {
            Prim::Poly(v) => {
                for p in v {
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            Prim::Capsule(a, b, radius) if class == CIRCLE_CLASS => {
                lo = lo.min(a.min(b) - Vec2::splat(radius));
                hi = hi.max(a.max(b) + Vec2::splat(radius));
            }
            // Native BoxCollider2D.bounds ignores the edge radius; it is
            // still part of point/contact queries. Keep those paths intact.
            Prim::Capsule(..) => {}
        }
    }
    if lo.x > hi.x || lo.y > hi.y {
        let w = e.world()?;
        let tr = w.transform_of(w.owner(id)?)?;
        return Ok((w.world_position(tr)?, Vec3::ZERO));
    }
    Ok((((lo + hi) * 0.5).extend(c.z), ((hi - lo) * 0.5).extend(0.0)))
}

fn read(
    e: &Engine,
    vm: &mut Runtime,
    types: &ColliderTypes,
    id: i32,
    class: i32,
    field: Property,
    rest: &[Value],
) -> R<Option<Value>> {
    match (field, rest) {
        (Property::Bounds, [out]) if mono6::valid_reference(vm, out, Some(&types.bounds))? => {
            let (p, h) = collider_bounds(e, id, class)?;
            let center = e.layouts.new_vec3(vm, p)?;
            let extents = e.layouts.new_vec3(vm, h)?;
            let bounds = crate::native::bind::physics::named(
                e, vm, BOUNDS, &[("m_Center", center), ("m_Extents", extents)],
            )?;
            crate::native::math::put(vm, out, bounds)?;
            Ok(None)
        }
        (Property::Offset | Property::Size, [out])
            if mono6::valid_reference(vm, out, Some(&types.vector))? =>
        {
            let v = {
                let w = e.world()?;
                let Kind::Component(c) = &w.obj(id)?.kind else {
                    return Err(crate::native::world::destroyed());
                };
                v2(
                    &c.fields,
                    field.key(),
                    if matches!(field, Property::Size) {
                        Vec2::ONE
                    } else {
                        Vec2::ZERO
                    },
                )
            };
            e.layouts.put_vec2(vm, out, v)?;
            Ok(None)
        }
        (Property::Radius | Property::EdgeRadius, []) => {
            let w = e.world()?;
            let Kind::Component(c) = &w.obj(id)?.kind else {
                return Err(crate::native::world::destroyed());
            };
            Ok(Some(Value::F32(c.fields.float(field.key()).unwrap_or(
                if matches!(field, Property::Radius) {
                    0.5
                } else {
                    0.0
                },
            ) as f32)))
        }
        (Property::Trigger, []) => {
            let w = e.world()?;
            let Kind::Component(c) = &w.obj(id)?.kind else {
                return Err(crate::native::world::destroyed());
            };
            Ok(boolean(c.fields.bool(field.key()).unwrap_or(false)))
        }
        _ => Err(host("invalid typed Collider2D getter")),
    }
}

fn write(
    e: &Engine,
    vm: &mut Runtime,
    types: &ColliderTypes,
    id: i32,
    field: Property,
    rest: &[Value],
) -> R<Option<Value>> {
    let v = match (field, rest) {
        (Property::Radius | Property::EdgeRadius, [Value::F32(v)]) if v.is_finite() => {
            managed::Value::Float(v.max(if matches!(field, Property::Radius) {
                MIN_DIM
            } else {
                0.0
            }) as f64)
        }
        (Property::Offset | Property::Size, [r])
            if mono6::valid_reference(vm, r, Some(&types.vector))? =>
        {
            let v = e.layouts.vec2(vm, r)?;
            if !v.is_finite() {
                return Err(host("nonfinite Collider2D vector"));
            }
            let v = if matches!(field, Property::Size) {
                v.max(Vec2::splat(MIN_DIM))
            } else {
                v
            };
            managed::Value::Floats(v.to_array().to_vec())
        }
        (Property::Trigger, [v @ Value::I32(_)]) => managed::Value::Bool(bool_arg(v)?),
        _ => return Err(host("invalid typed Collider2D setter")),
    };
    crate::native::bind::props::update_fields(e, id, |f| {
        crate::native::bind::props::set_field(f, field.key(), v)
    })?;
    Ok(None)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, abi: &TypedAbi) {
    let (Ok(circle), Ok(rect), Ok(bounds)) = (
        vm.find_type(abi.asm, CIRCLE),
        vm.find_type(abi.asm, BOX),
        vm.find_type(abi.core, BOUNDS),
    ) else {
        return;
    };
    let types = ColliderTypes {
        circle,
        rect,
        vector: abi.vector.clone(),
        bounds,
    };
    for (owner, field, getter, setter, get_args, in_arg, ret) in [
        (
            COLL,
            Property::Bounds,
            "get_bounds_Injected",
            None,
            &[Arg::Bounds][..],
            None,
            TypeSig::Void,
        ),
        (
            COLL,
            Property::Offset,
            "get_offset_Injected",
            Some("set_offset_Injected"),
            &[Arg::Vector][..],
            Some(Arg::Vector),
            TypeSig::Void,
        ),
        (
            COLL,
            Property::Trigger,
            "get_isTrigger_Injected",
            Some("set_isTrigger_Injected"),
            &[][..],
            Some(Arg::Bool),
            TypeSig::Bool,
        ),
        (
            CIRCLE,
            Property::Radius,
            "get_radius_Injected",
            Some("set_radius_Injected"),
            &[][..],
            Some(Arg::Scalar),
            TypeSig::R4,
        ),
        (
            BOX,
            Property::Size,
            "get_size_Injected",
            Some("set_size_Injected"),
            &[Arg::Vector][..],
            Some(Arg::Vector),
            TypeSig::Void,
        ),
        (
            BOX,
            Property::EdgeRadius,
            "get_edgeRadius_Injected",
            Some("set_edgeRadius_Injected"),
            &[][..],
            Some(Arg::Scalar),
            TypeSig::R4,
        ),
    ] {
        let Some(g) = abi.find_call_for(vm, owner, getter, get_args, &ret) else {
            continue;
        };
        let s = if let (Some(set), Some(arg)) = (setter, in_arg) {
            let Some(key) = abi.find_call_for(vm, owner, set, &[arg], &TypeSig::Void) else {
                continue;
            };
            Some(key)
        } else {
            None
        };
        let (e1, t1) = (e.clone(), types.clone());
        vm.bind(g, move |vm, a| {
            let (raw, args) = a
                .split_first()
                .ok_or_else(|| host("missing Collider2D receiver"))?;
            let (id, class) = t1.receiver(&e1, vm, owner, raw)?;
            read(&e1, vm, &t1, id, class, field, args)
        });
        if let Some(s) = s {
            let (e2, t2) = (e.clone(), types.clone());
            vm.bind(s, move |vm, a| {
                let (raw, args) = a
                    .split_first()
                    .ok_or_else(|| host("missing Collider2D receiver"))?;
                let (id, _) = t2.receiver(&e2, vm, owner, raw)?;
                write(&e2, vm, &t2, id, field, args)
            });
        }
    }
}

#[cfg(test)]
#[path = "modern_collider_tests.rs"]
mod tests;
