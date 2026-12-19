// SPDX-License-Identifier: MPL-2.0
//! Win64 4.3–5.5 Mono direct-mask/depth point, circle and area queries.
use super::*;

const COLLIDER: &str = "UnityEngine.Collider2D";

#[derive(Clone, Copy)]
enum ResultForm {
    First,
    All,
    Buffer,
}

#[derive(Clone, Copy)]
enum Shape {
    Point,
    Circle,
    Area,
    Box,
    Capsule,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !legacy_rays::verified(vm, e) {
        return;
    }
    for (shape, names, shape_arity) in [
        (
            Shape::Point,
            [
                "INTERNAL_CALL_OverlapPoint",
                "INTERNAL_CALL_OverlapPointAll",
                "INTERNAL_CALL_OverlapPointNonAlloc",
            ],
            1,
        ),
        (
            Shape::Circle,
            [
                "INTERNAL_CALL_OverlapCircle",
                "INTERNAL_CALL_OverlapCircleAll",
                "INTERNAL_CALL_OverlapCircleNonAlloc",
            ],
            2,
        ),
        (
            Shape::Area,
            [
                "INTERNAL_CALL_OverlapArea",
                "INTERNAL_CALL_OverlapAreaAll",
                "INTERNAL_CALL_OverlapAreaNonAlloc",
            ],
            2,
        ),
        (
            Shape::Box,
            ["INTERNAL_CALL_OverlapBox", "INTERNAL_CALL_OverlapBoxAll", "INTERNAL_CALL_OverlapBoxNonAlloc"],
            3,
        ),
        (
            Shape::Capsule,
            ["INTERNAL_CALL_OverlapCapsule", "INTERNAL_CALL_OverlapCapsuleAll", "INTERNAL_CALL_OverlapCapsuleNonAlloc"],
            4,
        ),
    ] {
        match shape {
            Shape::Box if !matches!(e.unity_version.as_str(), "5.4.6f3" | "5.5.6f1") => continue,
            Shape::Capsule if e.unity_version != "5.5.6f1" => continue,
            _ => {}
        }
        for (name, result) in
            names
                .into_iter()
                .zip([ResultForm::First, ResultForm::All, ResultForm::Buffer])
        {
            let buffer = matches!(result, ResultForm::Buffer);
            let mask_at = shape_arity + usize::from(buffer);
            on(vm, e, P2, &[name], mask_at + 3, true, move |e, vm, a| {
                let p = e.layouts.vec2(vm, &a[0])?;
                let query = match shape {
                    Shape::Point => Prim::Capsule(p, p, 0.0),
                    Shape::Circle => Prim::Capsule(p, p, f32_arg(&a[1])?),
                    Shape::Area => {
                        let q = e.layouts.vec2(vm, &a[1])?;
                        let (lo, hi) = (p.min(q), p.max(q));
                        Prim::Poly(vec![lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)])
                    }
                    Shape::Box => queries::rotated_box(p, e.layouts.vec2(vm, &a[1])?, f32_arg(&a[2])?),
                    Shape::Capsule => capsule(p, e.layouts.vec2(vm, &a[1])?, a[2].as_i32()?, f32_arg(&a[3])?),
                };
                let f = legacy_rays::mask_depth(e, &a[mask_at..])?;
                let mut cols = colliders(e)?;
                // Old native one-result queries return the lowest world Z;
                // All/NonAlloc visit the same increasing-depth contacts.
                // Keep collider order as a deterministic tie-breaker.
                cols.sort_by(|c, d| c.z.total_cmp(&d.z));
                let ids = queries::overlap(&cols, &f, &query, None);
                let values = {
                    let w = e.world()?;
                    ids.into_iter()
                        .map(|id| w.wrapper(id))
                        .collect::<R<Vec<_>>>()?
                };
                match result {
                    ResultForm::First => Ok(Some(values.into_iter().next().unwrap_or(Value::Null))),
                    ResultForm::All => array(e, vm, COLLIDER, values),
                    ResultForm::Buffer => fill_buffer(vm, &a[shape_arity], values),
                }
            });
        }
    }
}

/// The exact 5.5 native capsule path selects length/radius using the
/// direction enum, but starts from local Y for either value. Its explicit
/// angle rotates that axis. Newer query ABIs are not enrolled here.
pub(super) fn capsule(centre: Vec2, size: Vec2, direction: i32, angle: f32) -> Prim {
    let (width, height) = if direction == 0 { (size.x, size.y) } else { (size.y, size.x) };
    let width = width.max(0.0001);
    let height = height.max(0.0001);
    let half = (height - width).max(0.0001) * 0.5;
    let (s, c) = angle.to_radians().sin_cos();
    let axis = Vec2::new(-s, c) * half;
    Prim::Capsule(centre - axis, centre + axis, width * 0.5)
}

#[cfg(test)]
#[path = "legacy_volume_tests.rs"]
mod volume_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{bind, session};
    use anyhow::Context;
    use crysirror_dotnet::clr::MethodHandle;
    use std::{env, fs, path::PathBuf};

    #[test]
    #[ignore = "requires exact original Win64 4.3–5.5 Mono assemblies"]
    fn original_early_physics2d_overlaps_order_by_actual_world_depth() -> anyhow::Result<()> {
        let version = env::var("UNITY_FRAMEWORK_VERSION")?;
        let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
        let mut vm = Runtime::with_game_config(Default::default());
        let bcl = dir.join("mscorlib.dll");
        if bcl.is_file() {
            vm.load_assembly(&fs::read(bcl)?)?;
        }
        let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.dll"))?)?;
        let e = session::empty_engine_for_target(&version, [320, 180], Some(19));
        assert!(legacy_rays::verified(&vm, &e));
        bind::install(&mut vm, &e);
        let scene = e
            .world()?
            .new_scene("Overlap Depth", "Overlap Depth.unity", 0);
        e.world()?.active_scene = scene;
        let circle = vm.find_type(asm, "UnityEngine.CircleCollider2D")?;
        let add = |vm: &mut Runtime, name: &str, layer, at: Vec3| -> anyhow::Result<Value> {
            let go = bind::core::create_game_object(&e, vm, None, name, false)?;
            let mut w = e.world()?;
            w.go_mut(go)?.layer = layer;
            let tr = w.transform_of(go)?;
            w.set_world_position(tr, at)?;
            drop(w);
            let id = bind::core::add_component(&e, vm, go, &circle)?;
            Ok(e.world()?.wrapper(id)?)
        };
        let high = add(&mut vm, "high; created first", 4, Vec3::new(0.0, 0.0, 3.0))?;
        let low = add(&mut vm, "low; created second", 4, Vec3::new(0.0, 0.0, -2.0))?;
        let side = add(&mut vm, "to the side", 4, Vec3::new(0.8, 0.0, 1.0))?;
        let excluded = add(&mut vm, "excluded layer", 7, Vec3::new(0.0, 0.0, -4.0))?;
        let origin = e.layouts.new_vec2(&mut vm, Vec2::ZERO)?;
        let a = e.layouts.new_vec2(&mut vm, Vec2::new(0.95, 0.25))?;
        let b = e.layouts.new_vec2(&mut vm, Vec2::new(0.35, -0.25))?;
        let output_type = vm.find_type(asm, COLLIDER)?;
        let form = |vm: &Runtime, name: &str, arity| -> anyhow::Result<MethodHandle> {
            let h = vm.find_method(asm, P2, name, arity)?;
            assert!(
                vm.assembly(asm)?.method(h.token)?.body.is_some(),
                "{name} must use the original CIL"
            );
            Ok(h)
        };

        for (names, prefix, expected) in [
            (
                ["OverlapPoint", "OverlapPointAll", "OverlapPointNonAlloc"],
                vec![origin.clone()],
                vec![low.clone(), high.clone()],
            ),
            (
                ["OverlapCircle", "OverlapCircleAll", "OverlapCircleNonAlloc"],
                vec![origin.clone(), Value::F32(0.5)],
                vec![low.clone(), side.clone(), high.clone()],
            ),
            (
                ["OverlapArea", "OverlapAreaAll", "OverlapAreaNonAlloc"],
                vec![a, b],
                vec![low.clone(), side.clone(), high.clone()],
            ),
        ] {
            let n = prefix.len();
            let one = form(&vm, names[0], n + 3)?;
            let all = form(&vm, names[1], n + 3)?;
            let non_alloc = form(&vm, names[2], n + 4)?;
            let default_range = [
                Value::I32(1 << 4),
                Value::F32(f32::NEG_INFINITY),
                Value::F32(f32::INFINITY),
            ];
            let args = [prefix.clone(), default_range.to_vec()].concat();
            assert_eq!(vm.invoke(one.clone(), &args)?, Some(low.clone()));
            let batch = vm
                .invoke(all, &args)?
                .context("old original array result")?;
            assert_eq!(
                vm.array_values(&batch)?.to_vec(),
                expected,
                "{} sorts by depth rather than creation",
                names[1]
            );
            let choose_high = [
                prefix.clone(),
                vec![Value::I32(1 << 4), Value::F32(2.0), Value::F32(4.0)],
            ]
            .concat();
            assert_eq!(vm.invoke(one.clone(), &choose_high)?, Some(high.clone()));
            let no_layers = [
                prefix.clone(),
                vec![Value::I32(0), Value::F32(-5.0), Value::F32(5.0)],
            ]
            .concat();
            assert_eq!(vm.invoke(one, &no_layers)?, Some(Value::Null));
            let buffer =
                Value::Object(vm.new_array(output_type.clone(), vec![excluded.clone(); 2])?);
            let _buf = vm.root(buffer.as_object()?)?;
            let args = [prefix.clone(), vec![buffer.clone()], default_range.to_vec()].concat();
            assert_eq!(vm.invoke(non_alloc.clone(), &args)?, Some(Value::I32(2)));
            assert_eq!(vm.array_values(&buffer)?.to_vec(), expected[..2]);
            let args = [
                prefix,
                vec![
                    buffer.clone(),
                    Value::I32(1 << 4),
                    Value::F32(2.0),
                    Value::F32(4.0),
                ],
            ]
            .concat();
            assert_eq!(vm.invoke(non_alloc, &args)?, Some(Value::I32(1)));
            assert_eq!(
                vm.array_values(&buffer)?.to_vec(),
                [high.clone(), expected[1].clone()],
                "unwritten suffix must survive"
            );
        }
        eprintln!(
            "{version}: all nine original overlap queries preserved real depth placement, layer controls, normalized area corners, and bounded output arrays"
        );
        Ok(())
    }
}
