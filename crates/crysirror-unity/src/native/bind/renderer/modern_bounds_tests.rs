// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind,
    gfx::{MeshData, SubMesh},
    lifecycle,
    render::static_world::renderer_override_outside,
    session,
};
use anyhow::Context;
use glam::{Mat4, Quat};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact recent standalone Mono managed modules"]
fn original_renderer_bounds_drive_actual_draw_culling_and_retire() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(name).is_file() {
            vm.load_assembly(&fs::read(dir.join(name))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(RENDERER, "set_bounds_Injected", 2, true));
    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Bounds", "Bounds.unity", 0);
    e.world()?.active_scene = scene;
    let renderer = vm.find_type(core, "UnityEngine.MeshRenderer")?;
    let filter = vm.find_type(core, "UnityEngine.MeshFilter")?;
    let mesh = vm.find_type(core, "UnityEngine.Mesh")?;
    let bounds = vm.find_type(core, BOUNDS)?;
    let vec = vm.find_type(core, "UnityEngine.Vector3")?;
    let layout = Aabb::new(&mut vm, bounds, &vec)?;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Bounds Renderer", false)?;
    let tr = e.world()?.transform_of(go)?;
    let r = bind::core::add_component(&e, &mut vm, go, &renderer)?;
    let f = bind::core::add_component(&e, &mut vm, go, &filter)?;
    let object = Value::Object(vm.new_object(&mesh)?);
    let ctor = vm.find_method(core, "UnityEngine.Mesh", ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&object))?;
    let mesh_id = e.world()?.id(&object)?;
    let mesh_bounds = (Vec3::new(0.125, 0.0, 0.0), Vec3::new(0.125, 0.25, 0.125));
    e.gfx()?.store_mesh(
        mesh_id,
        MeshData {
            positions: vec![
                Vec3::new(0.0, -0.25, -0.125),
                Vec3::new(0.25, -0.25, 0.125),
                Vec3::new(0.125, 0.25, 0.0),
            ],
            submeshes: vec![SubMesh {
                indices: vec![0, 1, 2],
                topology: 0,
                ..Default::default()
            }],
            bounds: mesh_bounds,
            ..Default::default()
        },
    );
    props::set_object(&e, f, "m_Mesh", &object)?;
    let rv = e.world()?.wrapper(r)?;
    let mv = e.world()?.wrapper(go)?;
    let get_world = vm.find_method(core, RENDERER, "get_bounds", 0)?;
    let get_local = vm.find_method(core, RENDERER, "get_localBounds", 0)?;
    let set_world = vm.find_method(core, RENDERER, "set_bounds", 1)?;
    let set_local = vm.find_method(core, RENDERER, "set_localBounds", 1)?;
    let reset_world = vm.find_method(core, RENDERER, "ResetBounds", 0)?;
    let reset_local = vm.find_method(core, RENDERER, "ResetLocalBounds", 0)?;
    for method in [
        &get_world,
        &get_local,
        &set_world,
        &set_local,
        &reset_world,
        &reset_local,
    ] {
        assert!(vm.assembly(core)?.method(method.token)?.body.is_some());
    }
    let has_world = vm
        .find_method(core, RENDERER, "Internal_HasCustomBounds", 0)
        .ok();
    let has_local = vm
        .find_method(core, RENDERER, "Internal_HasCustomLocalBounds", 0)
        .ok();
    assert_eq!(has_world.is_some(), version.starts_with("6000."));
    assert_eq!(has_local.is_some(), version.starts_with("6000."));
    let get =
        |vm: &mut Runtime, h: &crysirror_dotnet::clr::MethodHandle| -> anyhow::Result<BoundsPair> {
            let value = vm
                .invoke(h.clone(), std::slice::from_ref(&rv))?
                .context("Renderer Bounds result")?;
            Ok(layout.unpack(&e, vm, &value)?)
        };
    let flags = |vm: &mut Runtime, want_world: bool, want_local: bool| -> anyhow::Result<()> {
        for (method, want) in [(&has_world, want_world), (&has_local, want_local)] {
            if let Some(method) = method {
                assert_eq!(
                    vm.invoke(method.clone(), std::slice::from_ref(&rv))?,
                    Some(Value::I32(i32::from(want)))
                );
            }
        }
        Ok(())
    };
    let admit = |want| -> anyhow::Result<()> {
        assert_eq!(renderer_override_outside(&e, r, Mat4::IDENTITY)?, want);
        Ok(())
    };
    let compare = |(c, n): BoundsPair, (wc, wn): BoundsPair| {
        assert!((c - wc).abs().max_element() < 0.00001, "{c:?} != {wc:?}");
        assert!((n - wn).abs().max_element() < 0.00001, "{n:?} != {wn:?}");
    };
    let state_local = (Vec3::new(0.25, 0.0, 0.0), Vec3::new(0.0625, 0.125, 0.25));
    let state_world = (Vec3::new(4.0, 0.0, 0.0), Vec3::splat(0.125));
    let world_v = layout.pack(&e, &mut vm, state_world)?;
    let local_v = layout.pack(&e, &mut vm, state_local)?;
    flags(&mut vm, false, false)?;
    compare(get(&mut vm, &get_local)?, mesh_bounds);
    compare(get(&mut vm, &get_world)?, mesh_bounds);
    admit(None)?;
    vm.invoke(set_local.clone(), &[rv.clone(), local_v])?;
    compare(get(&mut vm, &get_local)?, state_local);
    flags(&mut vm, false, true)?;
    e.world()?
        .set_local_position(tr, Vec3::new(0.5, 0.0, 0.0))?;
    e.world()?
        .set_local_rotation(tr, Quat::from_rotation_z(std::f32::consts::FRAC_PI_2))?;
    let rotated = (Vec3::new(0.5, 0.25, 0.0), Vec3::new(0.125, 0.0625, 0.25));
    compare(get(&mut vm, &get_world)?, rotated);
    admit(Some(false))?;
    vm.invoke(set_world.clone(), &[rv.clone(), world_v.clone()])?;
    compare(get(&mut vm, &get_world)?, state_world);
    compare(get(&mut vm, &get_local)?, state_local);
    flags(&mut vm, true, true)?;
    admit(Some(true))?;

    // Real shared CPU draw-culling selection must ignore object movement
    // until the world override is reset.
    e.world()?
        .set_local_position(tr, Vec3::new(-0.5, 0.0, 0.0))?;
    compare(get(&mut vm, &get_world)?, state_world);
    admit(Some(true))?;
    vm.invoke(reset_world.clone(), std::slice::from_ref(&rv))?;
    compare(
        get(&mut vm, &get_world)?,
        (Vec3::new(-0.5, 0.25, 0.0), rotated.1),
    );
    flags(&mut vm, false, true)?;
    admit(Some(false))?;
    vm.invoke(set_world.clone(), &[rv.clone(), world_v.clone()])?;
    vm.invoke(reset_local, std::slice::from_ref(&rv))?;
    flags(&mut vm, true, false)?;
    compare(get(&mut vm, &get_world)?, state_world);
    compare(get(&mut vm, &get_local)?, mesh_bounds);
    admit(Some(true))?;
    vm.invoke(reset_world, std::slice::from_ref(&rv))?;
    compare(
        get(&mut vm, &get_world)?,
        (Vec3::new(-0.5, 0.125, 0.0), Vec3::new(0.25, 0.125, 0.125)),
    );
    admit(None)?;

    let native_reset = vm.find_method(core, RENDERER, "ResetBounds_Injected", 1)?;
    let foreign = vm.get_field(mv.as_object()?, "m_CachedPtr")?;
    assert!(vm.invoke(native_reset, &[foreign]).is_err());
    vm.invoke(set_world, &[rv, world_v])?;
    assert!(e.gfx()?.renderer_bounds.contains_key(&r));
    lifecycle::destroy_now(&e, &mut vm, r)?;
    assert!(!e.gfx()?.renderer_bounds.contains_key(&r));
    println!(
        "{version}: original Renderer Bounds CIL: local/world precedence, transform, draw culling, independent reset and retirement"
    );
    Ok(())
}
