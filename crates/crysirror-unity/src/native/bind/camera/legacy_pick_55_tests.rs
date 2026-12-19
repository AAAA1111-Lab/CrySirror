// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::bind::core::{add_component, create_game_object};
use anyhow::Context;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "stock Win64 5.5.6f1 CPU picking oracle; UNITY_555_PICK_ORACLE"]
fn unity_555_camera_legacy_cpu_picking() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var_os("UNITY_555_PICK_ORACLE").context("stock fixture")?);
    let dlls = dir.join("CrySirrorLifecycleSmoke_Data/Managed");
    let expected = fs::read_to_string(dir.join("camera-markers.txt"))?;
    let expected: Vec<_> = expected.lines().collect();
    assert_eq!(expected.len(), 24);
    let mut vm = Runtime::with_game_config(Default::default());
    let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
    install(&mut vm, &e);
    assert!(!vm.has_any_binding(C, CALL, 5, true));
    vm.load_assembly(&fs::read(dlls.join("mscorlib.dll"))?)?;
    let unity = vm.load_assembly(&fs::read(dlls.join("UnityEngine.dll"))?)?;
    let probe = vm.load_assembly(&fs::read(dlls.join("Assembly-CSharp.dll"))?)?;
    for (version, target) in [("5.5.6f1", Some(5)), ("5.5.7f1", Some(19))] {
        let wrong = crate::native::session::empty_engine_for_target(version, [80, 45], target);
        install(&mut vm, &wrong);
        assert!(!vm.has_any_binding(C, CALL, 5, true));
    }
    let scene = e.world()?.new_scene("Picking", "Picking.unity", 0);
    e.world()?.active_scene = scene;
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(C, CALL, 5, true));
    // Use the same authored collider scene as the stock script, without
    // requiring the 5.5 compact mscorlib's Type.GetTypeFromHandle method.
    let cam_ty = vm.find_type(unity, C)?;
    let box_ty = vm.find_type(unity, "UnityEngine.BoxCollider")?;
    let cam_go = create_game_object(&e, &mut vm, None, "pick-camera", false)?;
    let cam_id = add_component(&e, &mut vm, cam_go, &cam_ty)?;
    let cam = e.world()?.wrapper(cam_id)?;
    let camera_mask = vm.find_method(unity, C, "set_cullingMask", 1)?;
    let event_mask = vm.find_method(unity, C, "set_eventMask", 1)?;
    let both = i32::MIN | (1 << 5);
    vm.invoke(camera_mask.clone(), &[cam.clone(), Value::I32(both)])?;
    vm.invoke(event_mask.clone(), &[cam.clone(), Value::I32(-1)])?;
    let trigger_setter = vm.find_method(unity, "UnityEngine.Collider", "set_isTrigger", 1)?;
    let mut trigger_box = None;
    for (name, z, layer, trigger) in [
        ("solid", 4.5, 5, false),
        ("trigger", 1.5, 31, true),
        ("other-layer", 0.75, 10, false),
        ("ignore-raycast-layer", 0.625, 2, false),
    ] {
        let go = create_game_object(&e, &mut vm, None, name, false)?;
        {
            let mut w = e.world()?;
            let tr = w.transform_of(go)?;
            w.tr_mut(tr)?.position = Vec3::new(12.0, 0.0, z);
            w.go_mut(go)?.layer = layer;
        }
        let id = add_component(&e, &mut vm, go, &box_ty)?;
        let (go, collider) = {
            let w = e.world()?;
            (w.wrapper(go)?, w.wrapper(id)?)
        };
        vm.invoke(
            trigger_setter.clone(),
            &[collider.clone(), Value::I32(i32::from(trigger))],
        )?;
        if trigger {
            trigger_box = Some((go, collider));
        }
    }
    let (trigger_go, trigger_collider) = trigger_box.context("test trigger")?;
    let use_global = vm.find_method(unity, C, "RaycastTry", 3)?;
    let explicit = vm.find_method(unity, C, "RaycastTry", 4)?;
    let global = |vm: &mut Runtime, enabled| {
        vm.invoke_static(
            unity,
            "UnityEngine.Physics",
            "set_queriesHitTriggers",
            &[Value::I32(i32::from(enabled))],
        )
    };
    let solid = 1 << 5;
    let trigger = i32::MIN;
    let mut actual = Vec::new();
    let mut record =
        |vm: &mut Runtime, label: &str, ray, d, mask, query: Option<i32>| -> anyhow::Result<()> {
            let ray = vm
                .invoke_static(probe, "LifecycleSmoke", "MakeRay", &[Value::I32(ray)])?
                .context("ray")?;
            let mut args = vec![cam.clone(), ray, Value::F32(d), Value::I32(mask)];
            let method = if let Some(q) = query {
                args.push(Value::I32(q));
                &explicit
            } else {
                &use_global
            };
            let hit = vm.invoke(method.clone(), &args)?.context("pick result")?;
            let w = e.world()?;
            let name = if hit.is_null() {
                "none"
            } else {
                &w.obj(w.id(&hit)?)?.name
            };
            let marker = format!("CRYSPICK55:{label}:{name}");
            println!("{marker}");
            actual.push(marker);
            Ok(())
        };

    global(&mut vm, true)?;
    record(&mut vm, "global-on-short", 0, 8.0, both, None)?;
    record(&mut vm, "global-on-long", 0, 8.0, both, Some(0))?;
    record(&mut vm, "global-on-ignore", 0, 8.0, both, Some(1))?;
    global(&mut vm, false)?;
    record(&mut vm, "global-off-short", 0, 8.0, both, None)?;
    record(&mut vm, "global-off-long", 0, 8.0, both, Some(0))?;
    record(&mut vm, "global-off-collide", 0, 8.0, both, Some(2))?;
    record(&mut vm, "signed-trigger-mask", 0, 8.0, trigger, Some(2))?;
    record(&mut vm, "explicit-other-layer", 0, 8.0, 1 << 10, Some(1))?;
    record(&mut vm, "empty-mask", 0, 8.0, 0, Some(2))?;
    record(&mut vm, "too-short", 0, 0.5, both, Some(2))?;
    record(&mut vm, "no-direction", 2, 8.0, both, Some(2))?;
    record(&mut vm, "miss-origin", 1, 8.0, both, Some(2))?;
    record(&mut vm, "starts-inside-trigger", 3, 8.0, both, Some(2))?;
    record(&mut vm, "negative-distance", 0, -1.0, both, Some(2))?;
    record(&mut vm, "bad-enum-global-off", 0, 8.0, both, Some(7))?;
    global(&mut vm, true)?;
    record(&mut vm, "bad-enum-global-on", 0, 8.0, both, Some(7))?;
    vm.invoke(event_mask.clone(), &[cam.clone(), Value::I32(solid)])?;
    record(&mut vm, "event-mask", 0, 8.0, both, Some(2))?;
    vm.invoke(event_mask.clone(), &[cam.clone(), Value::I32(0)])?;
    record(&mut vm, "event-mask-zero", 0, 8.0, both, Some(2))?;
    vm.invoke(event_mask, &[cam.clone(), Value::I32(-1)])?;
    vm.invoke(
        camera_mask.clone(),
        &[cam.clone(), Value::I32((1 << 10) | (1 << 2) | both)],
    )?;
    record(&mut vm, "reserved-layer-excluded", 0, 8.0, both, Some(2))?;
    vm.invoke(camera_mask.clone(), &[cam.clone(), Value::I32(trigger)])?;
    record(&mut vm, "camera-layer-collide", 0, 8.0, both, Some(2))?;
    record(&mut vm, "camera-layer-ignore", 0, 8.0, both, Some(1))?;
    vm.invoke(camera_mask, &[cam.clone(), Value::I32(both)])?;
    let set_enabled = vm.find_method(unity, "UnityEngine.Collider", "set_enabled", 1)?;
    let set_active = vm.find_method(unity, "UnityEngine.GameObject", "SetActive", 1)?;
    vm.invoke(
        set_enabled.clone(),
        &[trigger_collider.clone(), Value::I32(0)],
    )?;
    record(&mut vm, "disabled", 0, 8.0, both, Some(2))?;
    vm.invoke(set_enabled, &[trigger_collider, Value::I32(1)])?;
    vm.invoke(set_active.clone(), &[trigger_go.clone(), Value::I32(0)])?;
    record(&mut vm, "inactive", 0, 8.0, both, Some(2))?;
    vm.invoke(set_active, &[trigger_go, Value::I32(1)])?;
    record(&mut vm, "reactivated", 0, 8.0, both, Some(2))?;
    assert_eq!(actual, expected);
    Ok(())
}
