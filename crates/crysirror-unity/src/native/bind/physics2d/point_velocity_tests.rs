// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original Unity Win64 Mono 4.5–5.6 or 2017.4 assemblies"]
fn original_rigidbody2d_point_velocity_uses_live_center_of_mass() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let path = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    let bcl = path.join("mscorlib.dll");
    if bcl.is_file() {
        vm.load_assembly(&fs::read(bcl)?)?;
    }
    let monolithic = !path.join("UnityEngine.Physics2DModule.dll").is_file();
    if !monolithic {
        vm.load_assembly(&fs::read(path.join("UnityEngine.CoreModule.dll"))?)?;
    }
    let asm = vm.load_assembly(&fs::read(path.join(if monolithic {
        "UnityEngine.dll"
    } else {
        "UnityEngine.Physics2DModule.dll"
    }))?)?;
    let e = session::empty_engine_for_target(&version, [320, 180], Some(19));
    e.clock.lock().map_err(|_| anyhow::anyhow!("fixture clock"))?.fixed_delta = 0.02;
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Point Velocity", "Pose.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Dynamic COM body", false)?;
    let rbt = vm.find_type(asm, RB)?;
    let circt = vm.find_type(asm, "UnityEngine.CircleCollider2D")?;
    let body = bind::core::add_component(&e, &mut vm, go, &rbt)?;
    let collider = bind::core::add_component(&e, &mut vm, go, &circt)?;
    let obj = e.world()?.wrapper(body)?;
    let tr = e.world()?.transform_of(go)?;
    bind::props::update_fields(&e, collider, |f| {
        // Matches the actual 5.6.2 Win64 oracle; automatic mass center is
        // computed from the non-centered CircleCollider2D, not a fake offset
        // supplied directly to the point-velocity routine.
        bind::props::set_field(f, "m_Offset", managed::Value::Floats(vec![0.75, -0.25]));
        bind::props::set_field(f, "m_Radius", managed::Value::Float(0.75));
    })?;
    let velocity = Vec2::new(1.5, -2.25);
    for (o, sign, com_offset, reference_origin, reference_world) in [
        (Vec2::new(12.0, -7.0), 1.0, Vec2::new(0.25, 0.75),
            Vec2::new(2.67810, -2.64270), Vec2::new(-0.46350, -1.07190)),
        (Vec2::new(-8.0, 4.0), -1.0, Vec2::new(-0.25, -0.75),
            Vec2::new(0.32190, -1.85730), Vec2::new(3.46350, -3.42810)),
    ] {
        let mut w = e.world()?;
        w.set_world_position(tr, o.extend(0.0))?;
        let angle = std::f32::consts::FRAC_PI_2;
        w.set_world_rotation(tr, Quat::from_rotation_z(sign * angle))?;
        drop(w);
        let recorded_com = with_body(&e, body, |s, h| {
            let h = h.ok_or_else(|| host("test body was not registered"))?;
            s.world.set_velocity(h, velocity.extend(0.0), Vec3::Z * angle, true).map_err(anyhow_err)?;
            s.world.center_of_mass(h).map(Vec3::truncate).map_err(anyhow_err)
        })?;
        assert!(recorded_com.distance(o + com_offset) < 1e-5, "{version} COM {recorded_com:?}");
        assert!(recorded_com.distance(o) > 0.5);
        let world = o + Vec2::new(sign, sign * 2.0);
        for (what, name, input, reference) in [
            ("mass center", "GetPointVelocity", o + com_offset, velocity),
            ("body origin", "GetPointVelocity", o, reference_origin),
            ("world point", "GetPointVelocity", world, reference_world),
            ("local point", "GetRelativePointVelocity", Vec2::new(2.0, -1.0), reference_world),
        ] {
            let method = vm.find_method(asm, RB, name, 1)?;
            assert!(vm.assembly(asm)?.method(method.token)?.body.is_some(), "original CIL");
            let arg = e.layouts.new_vec2(&mut vm, input)?;
            let ret = vm.invoke(method, &[obj.clone(), arg])?.context("Vector2 result")?;
            let ret = e.layouts.vec2(&mut vm, &ret)?;
            assert!(ret.distance(reference) < 2e-5, "{version} {what} {ret:?} != {reference:?}");
        }
    }
    println!("{version}: eight original managed point-velocity comparisons match the native COM reference");
    Ok(())
}
