// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "exact official Linux x64 Mono modules, 2023.1–2023.2 and 6000.0–6000.7"]
fn original_modern_collider2d_properties_reach_owned_geometry() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for f in ["mscorlib.dll", "netstandard.dll"] {
        if dir.join(f).is_file() {
            vm.load_assembly(&fs::read(dir.join(f))?)?;
        }
    }
    vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.Physics2DModule.dll"))?)?;
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Collider shapes", "Collider.unity", 0);
    e.world()?.active_scene = scene;

    let add = |vm: &mut Runtime,
               name: &str,
               shape: &str,
               position: Vec3,
               angle: f32,
               scale: Vec3|
     -> anyhow::Result<(i32, i32, Value)> {
        let go = bind::core::create_game_object(&e, vm, None, name, false)?;
        let mut w = e.world()?;
        w.go_mut(go)?.layer = 4;
        let tr = w.transform_of(go)?;
        w.set_world_position(tr, position)?;
        w.set_world_rotation(tr, Quat::from_rotation_z(angle.to_radians()))?;
        w.tr_mut(tr)?.scale = scale;
        drop(w);
        let ty = vm.find_type(asm, shape)?;
        let id = bind::core::add_component(&e, vm, go, &ty)?;
        Ok((id, tr, e.world()?.wrapper(id)?))
    };
    let invoke = |vm: &mut Runtime,
                  owner: &str,
                  name: &str,
                  value: &Value,
                  input: Option<Value>|
     -> anyhow::Result<Option<Value>> {
        let h = vm.find_method(asm, owner, name, usize::from(input.is_some()))?;
        assert!(
            vm.assembly(asm)?.method(h.token)?.body.is_some(),
            "{version} {name}: original CIL"
        );
        let mut args = vec![value.clone()];
        args.extend(input);
        Ok(vm.invoke(h, &args)?)
    };
    let vector_write = |vm: &mut Runtime, owner, name, value: &Value, data| -> anyhow::Result<()> {
        let arg = e.layouts.new_vec2(vm, data)?;
        assert_eq!(invoke(vm, owner, name, value, Some(arg))?, None);
        Ok(())
    };
    let vector_read = |vm: &mut Runtime, owner, name, value: &Value| -> anyhow::Result<Vec2> {
        let r = invoke(vm, owner, name, value, None)?.context("original Vector2 return")?;
        Ok(e.layouts.vec2(vm, &r)?)
    };
    let compare_bounds = |vm: &mut Runtime, obj: &Value, p: Vec3, h: Vec3| -> anyhow::Result<()> {
        let v = invoke(vm, COLL, "get_bounds", obj, None)?.context("original bounds return")?;
        let center_value = member(vm, &v, "m_Center")?;
        let extents_value = member(vm, &v, "m_Extents")?;
        let center = e.layouts.vec3(vm, &center_value)?;
        let extents = e.layouts.vec3(vm, &extents_value)?;
        assert!(
            center.distance(p) < 3e-5,
            "{version} center {center:?} expected {p:?}"
        );
        assert!(
            extents.distance(h) < 3e-5,
            "{version} extent {extents:?} expected {h:?}"
        );
        Ok(())
    };
    let read_float = |vm: &mut Runtime, owner, name, obj: &Value| -> anyhow::Result<f32> {
        Ok(invoke(vm, owner, name, obj, None)?
            .context("original float return")?
            .as_f32()?)
    };
    let (_, _, circle) = add(
        &mut vm,
        "Circle",
        CIRCLE,
        Vec3::new(3., -2., 4.),
        90.,
        Vec3::new(2., 3., 1.),
    )?;
    vector_write(&mut vm, COLL, "set_offset", &circle, Vec2::new(0.5, -0.25))?;
    assert_eq!(
        vector_read(&mut vm, COLL, "get_offset", &circle)?,
        Vec2::new(0.5, -0.25)
    );
    assert_eq!(
        invoke(
            &mut vm,
            CIRCLE,
            "set_radius",
            &circle,
            Some(Value::F32(0.4))
        )?,
        None
    );
    assert_eq!(read_float(&mut vm, CIRCLE, "get_radius", &circle)?, 0.4);
    compare_bounds(
        &mut vm,
        &circle,
        Vec3::new(3.75, -1., 4.),
        Vec3::new(1.2, 1.2, 0.),
    )?;
    let id = e.world()?.id(&circle)?;
    let query = Prim::Capsule(Vec2::new(3.75, -1.), Vec2::new(3.75, -1.), 0.);
    let filter = Filter {
        triggers: false,
        mask: Some(1 << 4),
        depth: None,
    };
    assert_eq!(overlap(&colliders(&e)?, &filter, &query, None), [id]);
    assert_eq!(
        invoke(&mut vm, COLL, "set_isTrigger", &circle, Some(Value::I32(1)))?,
        None
    );
    assert_eq!(
        invoke(&mut vm, COLL, "get_isTrigger", &circle, None)?,
        Some(Value::I32(1))
    );
    assert!(overlap(&colliders(&e)?, &filter, &query, None).is_empty());
    assert_eq!(
        overlap(
            &colliders(&e)?,
            &Filter {
                triggers: true,
                ..filter
            },
            &query,
            None
        ),
        [id]
    );
    bind::props::update_fields(&e, id, |f| {
        bind::props::set_field(f, "m_Enabled", managed::Value::Bool(false))
    })?;
    compare_bounds(&mut vm, &circle, Vec3::new(3., -2., 4.), Vec3::ZERO)?;
    for value in [-0.75, 0.] {
        assert_eq!(
            invoke(
                &mut vm,
                CIRCLE,
                "set_radius",
                &circle,
                Some(Value::F32(value))
            )?,
            None
        );
        assert_eq!(read_float(&mut vm, CIRCLE, "get_radius", &circle)?, MIN_DIM);
    }
    let (bid, tr, rect) = add(&mut vm, "Box", BOX, Vec3::new(-4., 8., -1.), 0., Vec3::ONE)?;
    vector_write(&mut vm, COLL, "set_offset", &rect, Vec2::new(0.2, -0.1))?;
    vector_write(&mut vm, BOX, "set_size", &rect, Vec2::new(2., 1.))?;
    assert_eq!(
        vector_read(&mut vm, BOX, "get_size", &rect)?,
        Vec2::new(2., 1.)
    );
    compare_bounds(
        &mut vm,
        &rect,
        Vec3::new(-3.8, 7.9, -1.),
        Vec3::new(1., 0.5, 0.),
    )?;
    assert_eq!(
        invoke(&mut vm, BOX, "set_edgeRadius", &rect, Some(Value::F32(0.1)))?,
        None
    );
    assert_eq!(read_float(&mut vm, BOX, "get_edgeRadius", &rect)?, 0.1);
    compare_bounds(
        &mut vm,
        &rect,
        Vec3::new(-3.8, 7.9, -1.),
        Vec3::new(1., 0.5, 0.),
    )?;
    let p = Vec2::new(-2.75, 7.9);
    let query = Prim::Capsule(p, p, 0.0);
    assert_eq!(overlap(&colliders(&e)?, &filter, &query, None), [bid]);
    e.world()?
        .set_world_rotation(tr, Quat::from_rotation_z(30.0_f32.to_radians()))?;
    compare_bounds(
        &mut vm,
        &rect,
        Vec3::new(-3.77680, 8.01340, -1.),
        Vec3::new(1.11603, 0.93301, 0.),
    )?;
    assert_eq!(
        invoke(
            &mut vm,
            BOX,
            "set_edgeRadius",
            &rect,
            Some(Value::F32(-0.4))
        )?,
        None
    );
    assert_eq!(read_float(&mut vm, BOX, "get_edgeRadius", &rect)?, 0.);
    compare_bounds(
        &mut vm,
        &rect,
        Vec3::new(-3.77680, 8.01340, -1.),
        Vec3::new(1.11603, 0.93301, 0.),
    )?;
    vector_write(&mut vm, BOX, "set_size", &rect, Vec2::new(-2., 0.5))?;
    assert_eq!(
        vector_read(&mut vm, BOX, "get_size", &rect)?,
        Vec2::new(MIN_DIM, 0.5)
    );
    println!(
        "{version}: original collider CIL changed owned geometry, bounds and trigger filtering; margins preserved"
    );
    Ok(())
}
