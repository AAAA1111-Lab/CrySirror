// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original standalone Linux x64 Mono Physics2D and Core modules"]
fn original_mono_physics2d_owned_body_count_and_matrix() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for f in ["mscorlib.dll", "netstandard.dll"] {
        if dir.join(f).is_file() {
            vm.load_assembly(&fs::read(dir.join(f))?)?;
        }
    }
    vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.Physics2DModule.dll"))?)?;
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    e.clock
        .lock()
        .map_err(|_| anyhow::anyhow!("fixture clock"))?
        .fixed_delta = 0.02;
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("BodyOwner", "BodyOwner.unity", 0);
    e.world()?.active_scene = scene;
    let main = bind::core::create_game_object(&e, &mut vm, None, "Physics owner", false)?;
    let child = bind::core::create_game_object(&e, &mut vm, None, "Trigger child", false)?;
    let separate = bind::core::create_game_object(&e, &mut vm, None, "Other body", false)?;
    let body_type = vm.find_type(asm, RB)?;
    let circle_type = vm.find_type(asm, "UnityEngine.CircleCollider2D")?;
    let box_type = vm.find_type(asm, "UnityEngine.BoxCollider2D")?;
    let rb_id = bind::core::add_component(&e, &mut vm, main, &body_type)?;
    let other_id = bind::core::add_component(&e, &mut vm, separate, &body_type)?;
    let box_id = bind::core::add_component(&e, &mut vm, main, &box_type)?;
    let circle_id = bind::core::add_component(&e, &mut vm, child, &circle_type)?;
    let (tr, child_tr, other_tr, rb, other, bx, circle) = {
        let w = e.world()?;
        (
            w.transform_of(main)?,
            w.transform_of(child)?,
            w.transform_of(separate)?,
            w.wrapper(rb_id)?,
            w.wrapper(other_id)?,
            w.wrapper(box_id)?,
            w.wrapper(circle_id)?,
        )
    };
    {
        let mut w = e.world()?;
        w.set_parent(child_tr, Some(tr), false)?;
        w.set_world_position(tr, Vec3::new(2.0, -3.0, 9.0))?;
        w.set_world_rotation(tr, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))?;
        w.tr_mut(tr)?.scale = Vec3::new(2.0, 3.0, 4.0);
    }
    let write = |vm: &mut Runtime, owner, name, args: &[Value]| -> anyhow::Result<()> {
        let m = vm.find_method(asm, owner, name, args.len() - 1)?;
        assert!(
            vm.assembly(asm)?.method(m.token)?.body.is_some(),
            "{version} {name}"
        );
        assert_eq!(vm.invoke(m, args)?, None);
        Ok(())
    };
    write(
        &mut vm,
        "UnityEngine.BoxCollider2D",
        "set_edgeRadius",
        &[bx.clone(), Value::F32(0.25)],
    )?;
    write(
        &mut vm,
        COLLIDER,
        "set_isTrigger",
        &[circle.clone(), Value::I32(1)],
    )?;
    bind::props::update_fields(&e, rb_id, |f| {
        bind::props::set_field(f, "m_GravityScale", managed::Value::Float(0.0));
    })?;
    let public = |vm: &mut Runtime, ty, name, arg: &Value| -> anyhow::Result<Value> {
        let h = vm.find_method(asm, ty, name, 0)?;
        assert!(
            vm.assembly(asm)?.method(h.token)?.body.is_some(),
            "original CIL: {version} {name}"
        );
        vm.invoke(h, &[arg.clone()])?
            .context("missing public return")
    };
    let attachment =
        |vm: &mut Runtime, obj: &Value| public(vm, COLLIDER, "get_attachedRigidbody", obj);
    let count = |vm: &mut Runtime, obj: &Value| -> anyhow::Result<i32> {
        Ok(public(vm, RB, "get_attachedColliderCount", obj)?.as_i32()?)
    };
    let matrix = |vm: &mut Runtime, obj: &Value| -> anyhow::Result<Mat4> {
        let v = public(vm, RB, "get_localToWorldMatrix", obj)?;
        Ok(e.layouts.mat4(vm, &v)?)
    };

    assert_eq!(attachment(&mut vm, &bx)?, rb);
    assert_eq!(attachment(&mut vm, &circle)?, rb);
    assert_eq!((count(&mut vm, &rb)?, count(&mut vm, &other)?), (2, 0));
    let private_count = vm.find_method(asm, RB, "GetAttachedColliderCount_Internal_Injected", 2)?;
    let n = vm.invoke(
        private_count,
        &[Value::NativeInt(rb_id as isize), Value::I32(0)],
    )?;
    assert_eq!(n, Some(Value::I32(1)));

    let m = matrix(&mut vm, &rb)?;
    let near = |actual: Vec3, expected: Vec3| {
        assert!(
            actual.distance(expected) < 2e-5,
            "{version}: {actual:?} != {expected:?}"
        );
    };
    near(m.transform_point3(Vec3::ZERO), Vec3::new(2.0, -3.0, 0.0));
    near(m.transform_vector3(Vec3::X), Vec3::Y);
    near(m.transform_vector3(Vec3::Y), Vec3::NEG_X);
    near(m.transform_vector3(Vec3::Z), Vec3::Z);
    let xy = e.layouts.new_vec2(&mut vm, Vec2::new(7.0, 1.0))?;
    write(&mut vm, RB, "set_position", &[rb.clone(), xy])?;
    write(
        &mut vm,
        RB,
        "set_rotation",
        &[rb.clone(), Value::F32(180.0)],
    )?;
    let m = matrix(&mut vm, &rb)?;
    near(m.transform_point3(Vec3::ZERO), Vec3::new(7.0, 1.0, 0.0));
    near(m.transform_vector3(Vec3::X), Vec3::NEG_X);
    // The returned matrix is not the still-unpublished GameObject transform.
    near(e.world()?.world_position(tr)?, Vec3::new(2.0, -3.0, 9.0));

    e.world()?.set_parent(child_tr, Some(other_tr), false)?;
    assert_eq!(attachment(&mut vm, &circle)?, other);
    assert_eq!((count(&mut vm, &rb)?, count(&mut vm, &other)?), (1, 1));
    bind::props::update_fields(&e, circle_id, |f| {
        bind::props::set_field(f, "m_Enabled", managed::Value::Bool(false));
    })?;
    assert_eq!(attachment(&mut vm, &circle)?, other);
    assert_eq!(count(&mut vm, &other)?, 0);

    if version != "2023.1.22f1" {
        let injected = vm.find_method(asm, COLLIDER, "get_attachedRigidbody_Injected", 1)?;
        let Some(Value::NativeInt(handle)) =
            vm.invoke(injected.clone(), &[Value::NativeInt(circle_id as isize)])?
        else {
            anyhow::bail!("expected original GCHandle-sized return");
        };
        assert_ne!(handle, 0);
        vm.collect_garbage()?;
        assert_eq!(attachment(&mut vm, &circle)?, other);
        assert!(vm.gc_handle_targets(handle, other.as_object()?));
        assert!(
            vm.invoke(injected.clone(), &[Value::NativeInt(rb_id as isize)])
                .is_err()
        );
        assert!(
            vm.invoke(injected.clone(), &[Value::NativeInt(isize::MAX)])
                .is_err()
        );
        e.world()?.forget(&mut vm, other_id)?;
        assert!(vm.materialize_gc_handle(handle).is_err());
        assert_eq!(attachment(&mut vm, &circle)?, Value::Null);
        e.world()?.forget(&mut vm, circle_id)?;
        assert!(
            vm.invoke(injected, &[Value::NativeInt(circle_id as isize)])
                .is_err()
        );
    } else {
        vm.collect_garbage()?;
        assert_eq!(attachment(&mut vm, &circle)?, other);
        e.world()?.forget(&mut vm, other_id)?;
        assert_eq!(attachment(&mut vm, &circle)?, Value::Null);
    }
    println!(
        "{version}: exact original CIL returns the owning body, unique active-collider count and unscaled solver XY matrix"
    );
    Ok(())
}
