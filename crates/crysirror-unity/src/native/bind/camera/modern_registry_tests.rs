// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact recent Linux Mono Camera assemblies"]
fn original_camera_registry_orders_screen_before_render_texture_and_clears_tail()
-> anyhow::Result<()> {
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
    let native = if version == "2023.1.22f1" {
        "GetAllCamerasImpl"
    } else {
        "GetAllCamerasImpl_Injected"
    };
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(C, native, 1, true));

    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(C, native, 1, true));
    let scene = e
        .world()?
        .new_scene("Camera Registry", "Camera Registry.unity", 0);
    e.world()?.active_scene = scene;
    let camera_ty = vm.find_type(core, C)?;
    let set_depth = vm.find_method(core, C, "set_depth", 1)?;
    let set_texture = vm.find_method(core, C, "set_targetTexture", 1)?;
    let all = vm.find_method(core, C, "get_allCameras", 0)?;
    let count = vm.find_method(core, C, "get_allCamerasCount", 0)?;
    let get = vm.find_method(core, C, "GetAllCameras", 1)?;
    let internal = vm.find_method(core, C, native, 1)?;
    for method in [&all, &count, &get] {
        assert!(vm.assembly(core)?.method(method.token)?.body.is_some());
    }
    let make_camera = |vm: &mut Runtime, name: &str, depth: f32| -> anyhow::Result<(i32, Value)> {
        let go = bind::core::create_game_object(&e, vm, None, name, false)?;
        let id = bind::core::add_component(&e, vm, go, &camera_ty)?;
        let wrapper = e.world()?.wrapper(id)?;
        vm.invoke(set_depth.clone(), &[wrapper.clone(), Value::F32(depth)])?;
        Ok((go, wrapper))
    };
    let (_, screen12) = make_camera(&mut vm, "Screen 12", 12.0)?;
    let (_, target8) = make_camera(&mut vm, "Texture 8", 8.0)?;
    let (_, screen2) = make_camera(&mut vm, "Screen 2", 2.0)?;
    let (_, targetm4) = make_camera(&mut vm, "Texture -4", -4.0)?;
    let (hidden_go, hidden) = make_camera(&mut vm, "Inactive", -8.0)?;
    bind::core::set_active(&e, &mut vm, hidden_go, false)?;

    let texture_ty = vm.find_type(core, "UnityEngine.RenderTexture")?;
    let texture = vm.new_object(&texture_ty)?;
    bind::material::new_asset(
        &e,
        &mut vm,
        texture,
        CLASS_RENDER_TEXTURE,
        "Registry Target",
        bind::rendertexture::defaults(32, 16),
    )?;
    for camera in [&targetm4, &target8] {
        assert_eq!(
            vm.invoke(
                set_texture.clone(),
                &[camera.clone(), Value::Object(texture)]
            )?,
            None
        );
    }
    let observe = |vm: &mut Runtime, expected: &[Value]| -> anyhow::Result<()> {
        let value = vm
            .invoke(all.clone(), &[])?
            .context("original camera array return")?;
        assert_eq!(
            vm.array_values(&value)?,
            expected,
            "{version}: wrong active camera order"
        );
        assert_eq!(
            vm.invoke(count.clone(), &[])?,
            Some(Value::I32(expected.len() as i32))
        );
        let filled = Value::Object(
            vm.new_array(camera_ty.clone(), vec![hidden.clone(); expected.len() + 2])?,
        );
        assert_eq!(
            vm.invoke(get.clone(), &[filled.clone()])?,
            Some(Value::I32(expected.len() as i32))
        );
        let mut all = expected.to_vec();
        all.extend([Value::Null, Value::Null]);
        assert_eq!(
            vm.array_values(&filled)?,
            all,
            "{version}: past-count slots must be null"
        );
        Ok(())
    };
    observe(
        &mut vm,
        &[
            screen2.clone(),
            screen12.clone(),
            targetm4.clone(),
            target8.clone(),
        ],
    )?;

    let enabled = vm.find_method(core, "UnityEngine.Behaviour", "set_enabled", 1)?;
    vm.invoke(enabled, &[screen2.clone(), Value::I32(0)])?;
    bind::core::set_active(&e, &mut vm, hidden_go, true)?;
    vm.invoke(set_texture, &[targetm4.clone(), Value::Null])?;
    observe(&mut vm, &[hidden.clone(), targetm4, screen12, target8])?;

    let short = Value::Object(vm.new_array(camera_ty, vec![hidden.clone(); 3])?);
    for invalid in [short.clone(), Value::Null] {
        assert!(vm.invoke(get.clone(), &[invalid]).is_err());
    }
    assert_eq!(vm.array_values(&short)?, vec![hidden; 3]);
    let wrong_array = Value::Object(vm.new_array(TypeHandle::builtin(8), vec![Value::I32(9); 4])?);
    assert!(vm.invoke(internal, &[wrong_array.clone()]).is_err());
    assert_eq!(vm.array_values(&wrong_array)?, vec![Value::I32(9); 4]);
    println!(
        "{version}: exact screen/texture depth groups, activation migration and cleared camera-array tail"
    );
    Ok(())
}
