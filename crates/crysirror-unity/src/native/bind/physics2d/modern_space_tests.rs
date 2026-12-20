// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original 2023.1–2023.2 or 6000.0–6000.7 Linux x64 Mono assemblies"]
fn original_modern_rigidbody2d_point_space_uses_live_body() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for f in ["mscorlib.dll", "netstandard.dll"] {
        if dir.join(f).is_file() {
            vm.load_assembly(&fs::read(dir.join(f))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.Physics2DModule.dll"))?)?;
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    e.clock
        .lock()
        .map_err(|_| anyhow::anyhow!("fixture clock"))?
        .fixed_delta = 0.02;
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Typed Physics2D", "Pose.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Live typed Rigidbody2D", false)?;
    let body = vm.find_type(asm, RB)?;
    let vector = vm.find_type(core, VECTOR2)?;
    let circle = vm.find_type(asm, "UnityEngine.CircleCollider2D")?;
    let id = bind::core::add_component(&e, &mut vm, go, &body)?;
    let col = bind::core::add_component(&e, &mut vm, go, &circle)?;
    let (tr, obj) = {
        let w = e.world()?;
        (w.transform_of(go)?, w.wrapper(id)?)
    };
    bind::props::update_fields(&e, col, |f| {
        bind::props::set_field(f, "m_Offset", managed::Value::Floats(vec![0.75, -0.25]));
        bind::props::set_field(f, "m_Radius", managed::Value::Float(0.75));
    })?;
    let velocity = Vec2::new(1.5, -2.25);
    for (o, sign, offset, ref_origin, ref_world) in [
        (
            Vec2::new(12.0, -7.0),
            1.0,
            Vec2::new(0.25, 0.75),
            Vec2::new(2.67810, -2.64270),
            Vec2::new(-0.46350, -1.07190),
        ),
        (
            Vec2::new(-8.0, 4.0),
            -1.0,
            Vec2::new(-0.25, -0.75),
            Vec2::new(0.32190, -1.85730),
            Vec2::new(3.46350, -3.42810),
        ),
    ] {
        let angle = std::f32::consts::FRAC_PI_2;
        let mut w = e.world()?;
        w.set_world_position(tr, o.extend(0.0))?;
        w.set_world_rotation(tr, Quat::from_rotation_z(sign * angle))?;
        drop(w);
        with_body(&e, id, |s, h| {
            let h = h.ok_or_else(|| host("missing test body"))?;
            s.world
                .set_velocity(h, velocity.extend(0.0), Vec3::Z * angle, true)
                .map_err(anyhow_err)
        })?;
        let local = Vec2::new(2.0, -1.0);
        let axis = Vec2::new(sign, sign * 2.0);
        for (name, p, expected) in [
            ("GetPoint", Some(o + axis), local),
            ("GetRelativePoint", Some(local), o + axis),
            ("GetVector", Some(axis), local),
            ("GetRelativeVector", Some(local), axis),
            ("get_worldCenterOfMass", None, o + offset),
            ("GetPointVelocity", Some(o + offset), velocity),
            ("GetPointVelocity", Some(o), ref_origin),
            ("GetPointVelocity", Some(o + axis), ref_world),
            ("GetRelativePointVelocity", Some(local), ref_world),
        ] {
            let h = vm.find_method(asm, RB, name, usize::from(p.is_some()))?;
            assert!(
                vm.assembly(asm)?.method(h.token)?.body.is_some(),
                "original managed wrapper"
            );
            let mut args = vec![obj.clone()];
            if let Some(p) = p {
                args.push(e.layouts.new_vec2(&mut vm, p)?);
            }
            let ret = vm.invoke(h, &args)?.context("typed Vector2 result")?;
            let ret = e.layouts.vec2(&mut vm, &ret)?;
            assert!(
                ret.distance(expected) < 2e-5,
                "{version} {name}: {ret:?} != {expected:?}"
            );
        }
    }
    // Fail closed for an existing but wrong component, an unrepresentable
    // pointer, and a null pointer before dereferencing output storage.
    let bad = [0, tr as isize, isize::MAX];
    for raw in bad {
        assert!(
            query(
                &e,
                &mut vm,
                &body,
                &vector,
                Action::WorldMassCenter,
                &[Value::NativeInt(raw), Value::Null]
            )
            .is_err()
        );
    }
    // Even a genuine id does not admit an untyped output slot.
    assert!(
        query(
            &e,
            &mut vm,
            &body,
            &vector,
            Action::WorldMassCenter,
            &[Value::NativeInt(id as isize), Value::Null]
        )
        .is_err()
    );
    println!(
        "{version}: original typed wrappers preserved live pose, mass center and point velocity across two states"
    );
    Ok(())
}
