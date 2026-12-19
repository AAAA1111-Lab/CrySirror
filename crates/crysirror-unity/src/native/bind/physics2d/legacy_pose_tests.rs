// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact official Win64 4.5–5.5 Mono framework"]
fn original_legacy_rigidbody2d_converts_points_and_vectors_using_real_body_pose()
-> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let path = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    let bcl = path.join("mscorlib.dll");
    if bcl.is_file() {
        vm.load_assembly(&fs::read(bcl)?)?;
    }
    let asm = vm.load_assembly(&fs::read(path.join("UnityEngine.dll"))?)?;
    let e = session::empty_engine_for_target(&version, [320, 180], Some(19));
    // Session boot supplies this. The isolated scene fixture is not a
    // prepared Player, and Rapier correctly rejects a zero fixed interval.
    e.clock.lock().map_err(|_| anyhow::anyhow!("fixture clock"))?.fixed_delta = 0.02;
    assert_eq!(e.clock()?.fixed_delta, 0.02);
    assert!(legacy_rays::verified(&vm, &e));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Pose Conversion", "Pose.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Dynamic Pose Body", false)?;
    let body_ty = vm.find_type(asm, RB)?;
    let collider_ty = vm.find_type(asm, "UnityEngine.CircleCollider2D")?;
    let id = bind::core::add_component(&e, &mut vm, go, &body_ty)?;
    bind::core::add_component(&e, &mut vm, go, &collider_ty)?;
    let tr = e.world()?.transform_of(go)?;
    assert!(
        id < 0 && tr < 0,
        "fixture exercises runtime-created world IDs"
    );
    let body = e.world()?.wrapper(id)?;
    let mut pose = |o: Vec2, sign: f32| -> anyhow::Result<()> {
        let mut w = e.world()?;
        w.set_world_position(tr, o.extend(1.0))?;
        w.set_world_rotation(
            tr,
            Quat::from_rotation_z(sign * std::f32::consts::FRAC_PI_2),
        )?;
        // These are rigid-body vectors, not Transform's scaled point getters.
        w.tr_mut(tr)?.scale = Vec3::new(2.0, 3.0, 1.0);
        drop(w);
        assert!(with_body(&e, id, |_, h| Ok(h.is_some()))?);
        let local = Vec2::new(2.0, -1.0);
        let axis = Vec2::new(sign, sign * 2.0);
        let global = o + axis;
        for (name, input, expected) in [
            ("GetPoint", global, local),
            ("GetRelativePoint", local, global),
            ("GetVector", axis, local),
            ("GetRelativeVector", local, axis),
        ] {
            let h = vm.find_method(asm, RB, name, 1)?;
            assert!(
                vm.assembly(asm)?.method(h.token)?.body.is_some(),
                "{name} original managed wrapper"
            );
            let input = e.layouts.new_vec2(&mut vm, input)?;
            let actual = vm
                .invoke(h, &[body.clone(), input])?
                .context("original Vector2 result")?;
            let actual = e.layouts.vec2(&mut vm, &actual)?;
            assert!(
                actual.distance(expected) < 1e-5,
                "{version} {name} {actual:?} != {expected:?}"
            );
        }
        Ok(())
    };
    pose(Vec2::new(3.0, -4.0), 1.0)?;
    pose(Vec2::new(-7.0, 2.0), -1.0)?;
    eprintln!(
        "{version}: all four original point/vector directions follow the live rigid body across two poses, without Transform scale leakage"
    );
    Ok(())
}
