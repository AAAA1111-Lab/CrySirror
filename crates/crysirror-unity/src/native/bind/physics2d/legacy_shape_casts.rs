// SPDX-License-Identifier: MPL-2.0
//! Win64 4.5–5.5 Mono shape casts against retained Physics2D primitives.
use super::*;

#[derive(Clone, Copy)]
enum Output {
    Out,
    All,
    NonAlloc,
}
#[derive(Clone, Copy)]
enum Shape {
    Circle,
    Box,
    Capsule,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !legacy_rays::verified(vm, e) || matches!(e.unity_version.as_str(), "4.3.4" | "4.3.4f1") {
        return;
    }
    for (shape, names, direction_at) in [
        (
            Shape::Circle,
            [
                "INTERNAL_CALL_Internal_CircleCast",
                "INTERNAL_CALL_CircleCastAll",
                "INTERNAL_CALL_CircleCastNonAlloc",
            ],
            2,
        ),
        (
            Shape::Box,
            [
                "INTERNAL_CALL_Internal_BoxCast",
                "INTERNAL_CALL_BoxCastAll",
                "INTERNAL_CALL_BoxCastNonAlloc",
            ],
            3,
        ),
        (
            Shape::Capsule,
            [
                "INTERNAL_CALL_Internal_CapsuleCast",
                "INTERNAL_CALL_CapsuleCastAll",
                "INTERNAL_CALL_CapsuleCastNonAlloc",
            ],
            4,
        ),
    ] {
        if matches!(shape, Shape::Capsule) && e.unity_version != "5.5.6f1" {
            continue;
        }
        for (name, result) in names
            .into_iter()
            .zip([Output::Out, Output::All, Output::NonAlloc])
        {
            let buffer = matches!(result, Output::NonAlloc);
            let distance_at = direction_at + 1 + usize::from(buffer);
            let arity = distance_at + 4 + usize::from(matches!(result, Output::Out));
            on(vm, e, P2, &[name], arity, true, move |e, vm, a| {
                let centre = e.layouts.vec2(vm, &a[0])?;
                let direction = e.layouts.vec2(vm, &a[direction_at])?;
                let max = f32_arg(&a[distance_at])?;
                let f = legacy_rays::mask_depth(e, &a[distance_at + 1..])?;
                let cols = colliders(e)?;
                let mut hits = match shape {
                    Shape::Circle => {
                        let radius = f32_arg(&a[1])?;
                        cast(&cols, &f, centre, direction, max, radius)
                    }
                    Shape::Box => {
                        let size = e.layouts.vec2(vm, &a[1])?;
                        let angle = f32_arg(&a[2])?;
                        let p = queries::rotated_box(centre, size, angle);
                        queries::sweep(&cols, &f, &p, direction, max)
                    }
                    Shape::Capsule => {
                        let size = e.layouts.vec2(vm, &a[1])?;
                        let align = a[2].as_i32()?;
                        let angle = f32_arg(&a[3])?;
                        if size.min_element() <= 0.0001 {
                            Vec::new()
                        } else {
                            let p = legacy_overlaps::capsule(centre, size, align, angle);
                            queries::sweep(&cols, &f, &p, direction, max)
                        }
                    }
                };
                if !flag2d(e, "m_QueriesStartInColliders", true)? {
                    hits.retain(|h| h.distance > 0.0);
                }
                match result {
                    Output::Out => {
                        let v = hit_value(e, vm, hits.first())?;
                        write_out(vm, &a[distance_at + 4], v)?;
                        Ok(None)
                    }
                    Output::All | Output::NonAlloc => {
                        let items = hits
                            .iter()
                            .map(|h| hit_value(e, vm, Some(h)))
                            .collect::<R<Vec<_>>>()?;
                        if buffer {
                            fill_buffer(vm, &a[direction_at + 1], items)
                        } else {
                            array(e, vm, HIT, items)
                        }
                    }
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{bind, session};
    use anyhow::Context;
    use crysirror_dotnet::clr::MethodHandle;
    use std::{env, fs, path::PathBuf};

    #[test]
    #[ignore = "requires exact original Win64 4.5–5.5 Mono assemblies"]
    fn original_early_physics2d_shape_casts_sweep_retained_collider_geometry() -> anyhow::Result<()>
    {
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
        let scene = e.world()?.new_scene("Shape Sweep", "Shape Sweep.unity", 0);
        e.world()?.active_scene = scene;
        let ty = vm.find_type(asm, "UnityEngine.CircleCollider2D")?;
        let add = |vm: &mut Runtime, name, layer, position| -> anyhow::Result<Value> {
            let go = bind::core::create_game_object(&e, vm, None, name, false)?;
            let mut w = e.world()?;
            let tr = w.transform_of(go)?;
            w.go_mut(go)?.layer = layer;
            w.set_world_position(tr, position)?;
            drop(w);
            let id = bind::core::add_component(&e, vm, go, &ty)?;
            Ok(e.world()?.wrapper(id)?)
        };
        let near = add(&mut vm, "near", 4, Vec3::new(2.0, 0.0, -2.0))?;
        let far = add(&mut vm, "far", 4, Vec3::new(6.0, 0.0, 3.0))?;
        let _other = add(&mut vm, "other layer", 5, Vec3::new(1.0, 0.0, 0.0))?;
        let hit_ty = vm.find_type(asm, HIT)?;
        let owner = vm.find_method(asm, HIT, "get_collider", 0)?;
        let hit = |vm: &mut Runtime,
                   v: &Value,
                   expected: &Value,
                   at: f32,
                   requested_distance: f32|
         -> anyhow::Result<()> {
            let object = vm
                .invoke(owner.clone(), &[v.clone()])?
                .context("original hit collider getter")?;
            assert_eq!(object, *expected);
            let distance = member(vm, v, "m_Distance")?.as_f32()?;
            let fraction = member(vm, v, "m_Fraction")?.as_f32()?;
            let centre = member(vm, v, "m_Centroid")?;
            let point = member(vm, v, "m_Point")?;
            let normal = member(vm, v, "m_Normal")?;
            assert!((distance - at).abs() < 3e-4, "distance {distance} vs {at}");
            assert!((fraction - at / requested_distance).abs() < 3e-4);
            assert!(e.layouts.vec2(vm, &centre)?.distance(Vec2::new(at, 0.0)) < 4e-4);
            assert!(
                e.layouts
                    .vec2(vm, &point)?
                    .distance(Vec2::new(at + 0.25, 0.0))
                    < 8e-4
            );
            assert!(e.layouts.vec2(vm, &normal)?.distance(Vec2::NEG_X) < 2e-3);
            Ok(())
        };
        let method = |vm: &Runtime, name, arity| -> anyhow::Result<MethodHandle> {
            let h = vm.find_method(asm, P2, name, arity)?;
            assert!(
                vm.assembly(asm)?.method(h.token)?.body.is_some(),
                "{name} original CIL"
            );
            Ok(h)
        };
        let o = e.layouts.new_vec2(&mut vm, Vec2::ZERO)?;
        let d = e.layouts.new_vec2(&mut vm, Vec2::new(3.0, 0.0))?;
        let size = e.layouts.new_vec2(&mut vm, Vec2::new(0.5, 0.75))?;
        let mut groups = vec![
            (
                ["CircleCast", "CircleCastAll", "CircleCastNonAlloc"],
                vec![o.clone(), Value::F32(0.25), d.clone()],
            ),
            (
                ["BoxCast", "BoxCastAll", "BoxCastNonAlloc"],
                vec![o.clone(), size.clone(), Value::F32(0.0), d.clone()],
            ),
        ];
        if version == "5.5.6f1" {
            groups.push((
                ["CapsuleCast", "CapsuleCastAll", "CapsuleCastNonAlloc"],
                vec![o, size, Value::I32(0), Value::F32(0.0), d],
            ));
        }
        for (names, prefix) in groups {
            let n = prefix.len();
            let one = method(&vm, names[0], n + 4)?;
            let all = method(&vm, names[1], n + 4)?;
            let buf = method(&vm, names[2], n + 5)?;
            let args = [
                prefix.clone(),
                vec![
                    Value::F32(10.0),
                    Value::I32(1 << 4),
                    Value::F32(-4.0),
                    Value::F32(4.0),
                ],
            ]
            .concat();
            let before = vm.invoke(one.clone(), &args)?.context("first shape hit")?;
            hit(&mut vm, &before, &near, 1.25, 10.0)?;
            let both = vm.invoke(all, &args)?.context("all shape hits")?;
            let two = vm.array_values(&both)?.to_vec();
            assert_eq!(two.len(), 2);
            hit(&mut vm, &two[1], &far, 5.25, 10.0)?;
            let args = [
                prefix.clone(),
                vec![
                    Value::F32(10.0),
                    Value::I32(1 << 4),
                    Value::F32(2.0),
                    Value::F32(4.0),
                ],
            ]
            .concat();
            let only_far = vm.invoke(one, &args)?.context("only high depth")?;
            hit(&mut vm, &only_far, &far, 5.25, 10.0)?;
            let output = Value::Object(vm.new_array(hit_ty.clone(), vec![two[1].clone(); 2])?);
            let _out = vm.root(output.as_object()?)?;
            let args = [
                prefix,
                vec![
                    output.clone(),
                    Value::F32(4.0),
                    Value::I32(1 << 4),
                    Value::F32(-4.0),
                    Value::F32(4.0),
                ],
            ]
            .concat();
            assert_eq!(vm.invoke(buf, &args)?, Some(Value::I32(1)));
            let written = vm.array_values(&output)?.to_vec();
            hit(&mut vm, &written[0], &near, 1.25, 4.0)?;
            assert_eq!(written[1], two[1]);
        }
        eprintln!(
            "{version}: actual original shape casts returned live colliders, accurate contact/centroid/depth, and bounded arrays"
        );
        Ok(())
    }
}
