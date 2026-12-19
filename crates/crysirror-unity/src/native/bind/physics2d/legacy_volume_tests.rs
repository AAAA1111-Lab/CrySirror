// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::MethodHandle;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "exact original Unity 5.4.6f3 or 5.5.6f1 Windows x64 Mono assemblies"]
fn original_legacy_overlap_box_and_capsule_preserve_oriented_geometry() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    if dir.join("mscorlib.dll").is_file() {
        vm.load_assembly(&fs::read(dir.join("mscorlib.dll"))?)?;
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.dll"))?)?;
    let e = session::empty_engine_for_target(&version, [320, 180], Some(19));
    assert!(legacy_rays::verified(&vm, &e));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Legacy overlaps", "Overlap.unity", 0);
    e.world()?.active_scene = scene;
    let circle = vm.find_type(asm, "UnityEngine.CircleCollider2D")?;
    let add = |vm: &mut Runtime, name, layer, at| -> anyhow::Result<Value> {
        let g = bind::core::create_game_object(&e, vm, None, name, false)?;
        let mut w = e.world()?;
        w.go_mut(g)?.layer = layer;
        let tr = w.transform_of(g)?;
        w.set_world_position(tr, at)?;
        drop(w);
        let col = bind::core::add_component(&e, vm, g, &circle)?;
        bind::props::update_fields(&e, col, |f| {
            bind::props::set_field(f, "m_Radius", managed::Value::Float(0.15));
        })?;
        Ok(e.world()?.wrapper(col)?)
    };
    let high = add(&mut vm, "high", 4, Vec3::new(0., 0., 3.))?;
    let low = add(&mut vm, "low", 4, Vec3::new(0., 0., -2.))?;
    let side = add(&mut vm, "side", 4, Vec3::new(0.65, 0., 1.))?;
    let tall = add(&mut vm, "tall", 4, Vec3::new(0., 0.65, 0.))?;
    let excluded = add(&mut vm, "excluded", 7, Vec3::new(0., 0., -4.))?;
    let form = |vm: &Runtime, name, arity| -> anyhow::Result<MethodHandle> {
        let h = vm.find_method(asm, P2, name, arity)?;
        assert!(
            vm.assembly(asm)?.method(h.token)?.body.is_some(),
            "{name} original CIL"
        );
        Ok(h)
    };
    let p = e.layouts.new_vec2(&mut vm, Vec2::ZERO)?;
    let boxdim = e.layouts.new_vec2(&mut vm, Vec2::new(1.4, 0.2))?;
    let cap_long = e.layouts.new_vec2(&mut vm, Vec2::new(1.6, 0.25))?;
    let cap_narrow = e.layouts.new_vec2(&mut vm, Vec2::new(0.25, 1.6))?;
    let mut groups = vec![(
        ["OverlapBox", "OverlapBoxAll", "OverlapBoxNonAlloc"],
        vec![p.clone(), boxdim],
        vec![],
        side.clone(),
        tall.clone(),
    )];
    if version == "5.5.6f1" {
        groups.push((
            [
                "OverlapCapsule",
                "OverlapCapsuleAll",
                "OverlapCapsuleNonAlloc",
            ],
            vec![p.clone(), cap_long.clone(), Value::I32(1)],
            vec![p.clone(), cap_narrow, Value::I32(0)],
            tall.clone(),
            side.clone(),
        ));
    }
    let mask = Value::I32(1 << 4);
    let depth = [
        mask.clone(),
        Value::F32(f32::NEG_INFINITY),
        Value::F32(f32::INFINITY),
    ];
    for (names, prefix, other_prefix, horizontal, rotated) in groups {
        let n = prefix.len() + 1;
        let first = form(&vm, names[0], n + 3)?;
        let all = form(&vm, names[1], n + 3)?;
        let buf = form(&vm, names[2], n + 4)?;
        let args = [prefix.clone(), vec![Value::F32(0.0)], depth.to_vec()].concat();
        assert_eq!(vm.invoke(first.clone(), &args)?, Some(low.clone()));
        let all_items = vm
            .invoke(all.clone(), &args)?
            .context("actual Collider2D array")?;
        assert_eq!(
            vm.array_values(&all_items)?,
            [low.clone(), horizontal.clone(), high.clone()]
        );
        if !other_prefix.is_empty() {
            let args = [other_prefix, vec![Value::F32(0.0)], depth.to_vec()].concat();
            let all_items = vm
                .invoke(all.clone(), &args)?
                .context("same angle, vertical dimensions")?;
            assert_eq!(
                vm.array_values(&all_items)?,
                [low.clone(), horizontal, high.clone()]
            );
        }
        let mut angle = prefix.clone();
        angle.push(Value::F32(90.0));
        let args = [angle.clone(), depth.to_vec()].concat();
        let all_items = vm.invoke(all, &args)?.context("rotated Collider2D array")?;
        assert_eq!(
            vm.array_values(&all_items)?,
            [low.clone(), rotated.clone(), high.clone()]
        );
        let args = [
            angle.clone(),
            vec![Value::I32(0), Value::F32(-5.0), Value::F32(5.0)],
        ]
        .concat();
        assert_eq!(vm.invoke(first, &args)?, Some(Value::Null));

        let ty = vm.find_type(asm, COLLIDER)?;
        let output = Value::Object(vm.new_array(ty, vec![excluded.clone(); 2])?);
        let _keep = vm.root(output.as_object()?)?;
        let args = [angle.clone(), vec![output.clone()], depth.to_vec()].concat();
        assert_eq!(vm.invoke(buf.clone(), &args)?, Some(Value::I32(2)));
        assert_eq!(vm.array_values(&output)?, [low.clone(), rotated.clone()]);
        let args = [
            angle,
            vec![
                output.clone(),
                mask.clone(),
                Value::F32(2.0),
                Value::F32(4.0),
            ],
        ]
        .concat();
        assert_eq!(vm.invoke(buf, &args)?, Some(Value::I32(1)));
        assert_eq!(vm.array_values(&output)?, [high.clone(), rotated]);
    }
    if version == "5.5.6f1" {
        let direction = e.layouts.new_vec2(&mut vm, Vec2::X)?;
        let cast_all = form(&vm, "CapsuleCastAll", 9)?;
        let hit_owner = vm.find_method(asm, HIT, "get_collider", 0)?;
        for (angle, expected) in [(0.0, tall), (90.0, side)] {
            let args = [
                vec![
                    p.clone(),
                    cap_long.clone(),
                    Value::I32(1),
                    Value::F32(angle),
                    direction.clone(),
                    Value::F32(0.01),
                ],
                depth.to_vec(),
            ]
            .concat();
            let items = vm
                .invoke(cast_all.clone(), &args)?
                .context("original capsule-cast array")?;
            let mut objects = Vec::new();
            for hit in vm.array_values(&items)?.to_vec() {
                objects.push(
                    vm.invoke(hit_owner.clone(), &[hit])?
                        .context("collider from original hit CIL")?,
                );
            }
            assert_eq!(objects.len(), 3);
            assert!(
                objects.contains(&low) && objects.contains(&high) && objects.contains(&expected)
            );
        }
    }
    println!(
        "{version}: original Box/Capsule paths matched rotation, native legacy axis, layer/Z filters and preserved buffer tails"
    );
    Ok(())
}
