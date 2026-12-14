// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "requires the 2018.2 framework modules only"]
fn render_descriptors_and_player_settings() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var_os("UNITY_MODULES_2018").unwrap());
    let mut vm = Runtime::with_game_config(Default::default());
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let connect = vm.load_assembly(&fs::read(dir.join("UnityEngine.UnityConnectModule.dll"))?)?;
    let e = session::empty_engine("2018.2.21f1", [640, 480]);
    bind::install(&mut vm, &e);
    let ty = e.managed_type(&vm, PASS)?;
    let obj = vm.new_object(&ty)?;
    let _root = vm.root(obj)?;
    let pass = |vm: &mut Runtime, name: &str, args: &[Value]| -> anyhow::Result<Value> {
        let h = vm.find_method(core, PASS, name, args.len())?;
        let mut all = vec![Value::Object(obj)];
        all.extend_from_slice(args);
        Ok(vm.invoke(h, &all)?.unwrap_or(Value::Null))
    };
    pass(&mut vm, ".ctor", &[Value::I32(7)])?;
    for (key, n) in [
        ("get_format", 7),
        ("get_loadAction", 2),
        ("get_storeAction", 3),
    ] {
        assert_eq!(pass(&mut vm, key, &[])?.as_i32()?, n);
    }
    let mut target = pass(&mut vm, "get_loadStoreTarget", &[])?;
    let Value::Struct(ref mut s) = target else {
        anyhow::bail!("target")
    };
    for (f, v) in &mut s.fields {
        *v = match vm.assembly(f.assembly)?.field(f.token)?.name.as_str() {
            "m_BufferPointer" => Value::NativeInt(0x1234_5678),
            "m_DepthSlice" => Value::I32(5),
            "m_MipLevel" => Value::I32(3),
            _ => Value::I32(-1),
        }
    }
    pass(
        &mut vm,
        "BindSurface",
        &[target.clone(), Value::I32(1), Value::I32(1)],
    )?;
    assert_eq!(pass(&mut vm, "get_loadAction", &[])?.as_i32()?, 0);
    assert_eq!(pass(&mut vm, "get_storeAction", &[])?.as_i32()?, 0);
    let v = pass(&mut vm, "get_loadStoreTarget", &[])?;
    let fields = capture(&vm, &v)?;
    assert_eq!(fields.int("m_MipLevel"), Some(3));
    assert_eq!(fields.int("m_DepthSlice"), Some(5));
    assert_eq!(fields.int("m_BufferPointer"), Some(0x1234_5678));
    let resolve = pass(&mut vm, "get_resolveTarget", &[])?;
    assert_ne!(capture(&vm, &resolve)?.int("m_DepthSlice"), Some(5));
    pass(&mut vm, "BindResolveSurface", &[target])?;
    assert_eq!(pass(&mut vm, "get_storeAction", &[])?.as_i32()?, 2);
    let rgba = [0.125, 0.25, 0.75, 0.5];
    let color = e.layouts.new_color(&mut vm, rgba)?;
    pass(&mut vm, "Clear", &[color, Value::F32(0.5), Value::I32(-3)])?;
    assert_eq!(pass(&mut vm, "get_loadAction", &[])?.as_i32()?, 1);
    assert_eq!(pass(&mut vm, "get_clearStencil", &[])?.as_i32()?, -3);
    assert_eq!(pass(&mut vm, "get_clearDepth", &[])?.as_f32()?, 0.5);
    let got = pass(&mut vm, "get_clearColor", &[])?;
    assert_eq!(e.layouts.color(&mut vm, &got)?, rgba);

    let rt = "UnityEngine.RenderTexture";
    let obj = vm.new_object(&e.managed_type(&vm, rt)?)?;
    let _rt = vm.root(obj)?;
    let mut buffer = |name| -> anyhow::Result<Value> {
        let h = vm.find_method(core, rt, name, 0)?;
        Ok(vm.invoke(h, &[Value::Object(obj)])?.unwrap())
    };
    let color = buffer("get_colorBuffer")?;
    let depth = buffer("get_depthBuffer")?;
    let alias = buffer("get_colorBuffer")?;
    let mut surface = |name: &str, args: &[Value]| -> anyhow::Result<Value> {
        Ok(vm
            .invoke_static(core, BUFFER, name, args)?
            .unwrap_or(Value::Null))
    };
    surface("SetLoadAction_Injected", &[color.clone(), Value::I32(2)])?;
    surface("SetStoreAction_Injected", &[depth.clone(), Value::I32(1)])?;
    assert_eq!(surface("GetLoadAction_Injected", &[alias])?.as_i32()?, 2);
    assert_eq!(
        surface("GetLoadAction_Injected", std::slice::from_ref(&depth))?.as_i32()?,
        0
    );
    assert_eq!(
        surface("GetStoreAction_Injected", std::slice::from_ref(&depth))?.as_i32()?,
        1
    );
    assert_ne!(
        surface("GetNativeRenderBufferPtr_Injected", &[color])?.as_native_int()?,
        surface("GetNativeRenderBufferPtr_Injected", &[depth])?.as_native_int()?
    );
    for (owner, key, n) in [
        (CONNECT, "enabled", 1),
        (ADS, "enabled", 0),
        (CONNECT, "testMode", 0),
        (ADS, "testMode", 1),
        (ADS, "initializeOnStartup", 1),
        (CONNECT, "testInitMode", 3),
    ] {
        vm.invoke_static(connect, owner, &format!("set_{key}"), &[Value::I32(n)])?;
        assert_eq!(
            vm.invoke_static(connect, owner, &format!("get_{key}"), &[])?
                .unwrap()
                .as_i32()?,
            n
        );
    }
    assert_eq!(
        vm.invoke_static(connect, CONNECT, "get_enabled", &[])?
            .unwrap()
            .as_i32()?,
        1
    );
    for key in ["testEventUrl", "testConfigUrl"] {
        let arg = e.string(&mut vm, key)?.unwrap();
        vm.invoke_static(connect, CONNECT, &format!("set_{key}"), &[arg])?;
        let v = vm
            .invoke_static(connect, CONNECT, &format!("get_{key}"), &[])?
            .unwrap();
        assert_eq!(text(&vm, &v)?, key);
    }
    for n in [2, 11] {
        let name = e.string(&mut vm, &n.to_string())?.unwrap();
        vm.invoke_static(connect, ADS, "SetGameId", &[Value::I32(n), name])?;
    }
    for n in [2, 11] {
        let value = vm
            .invoke_static(connect, ADS, "GetGameId", &[Value::I32(n)])?
            .unwrap();
        assert_eq!(text(&vm, &value)?, n.to_string());
    }
    Ok(())
}

#[test]
#[ignore = "2018.2 framework modules only"]
fn active_listener_and_cutoff_curve() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var_os("UNITY_MODULES_2018").unwrap());
    let mut vm = Runtime::with_game_config(Default::default());
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let audio = vm.load_assembly(&fs::read(dir.join("UnityEngine.AudioModule.dll"))?)?;
    let e = session::empty_engine("2018.2.21f1", [640, 480]);
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Sound", "Sound.unity", 0);
    e.world()?.active_scene = scene;
    let actor = bind::core::create_game_object(&e, &mut vm, None, "actor", false)?;
    let listener = |vm: &mut Runtime| {
        vm.invoke_static(
            audio,
            "UnityEngine.AudioExtensionManager",
            "GetAudioListener",
            &[],
        )
    };
    assert_eq!(listener(&mut vm)?, Some(Value::Null));
    let ty = e.managed_type(&vm, "UnityEngine.AudioListener")?;
    let id = bind::core::add_component(&e, &mut vm, actor, &ty)?;
    assert_eq!(listener(&mut vm)?, Some(e.world()?.wrapper(id)?));
    bind::core::set_active(&e, &mut vm, actor, false)?;
    assert_eq!(listener(&mut vm)?, Some(Value::Null));
    bind::core::set_active(&e, &mut vm, actor, true)?;
    let filter = "UnityEngine.AudioLowPassFilter";
    let ty = e.managed_type(&vm, filter)?;
    let id = bind::core::add_component(&e, &mut vm, actor, &ty)?;
    let object = e.world()?.wrapper(id)?;
    let curve = "UnityEngine.AnimationCurve";
    let line = vm
        .invoke_static(core, curve, "Linear", &[0., 0.25, 1., 0.75].map(Value::F32))?
        .unwrap();
    let set = vm.find_method(audio, filter, "set_customCutoffCurve", 1)?;
    vm.invoke(set, &[object.clone(), line.clone()])?;
    let get = vm.find_method(audio, filter, "get_customCutoffCurve", 0)?;
    let copy = vm.invoke(get, &[object])?.unwrap();
    assert_ne!(copy, line);
    let eval = vm.find_method(core, curve, "Evaluate", 1)?;
    let y = vm
        .invoke(eval, &[copy, Value::F32(0.5)])?
        .unwrap()
        .as_f32()?;
    assert!((y - 0.5).abs() < 1e-5);
    let msg = e.string(&mut vm, "Sound ✓")?.unwrap();
    for _ in 0..2 {
        vm.invoke_static(
            core,
            "UnityEngine.UnityLogWriter",
            "WriteStringToUnityLogImpl",
            std::slice::from_ref(&msg),
        )?;
    }
    assert!(
        e.log
            .lock()
            .unwrap()
            .ends_with(&["Sound ✓".to_owned(), "Sound ✓".to_owned()])
    );
    Ok(())
}

#[test]
#[ignore = "2018.2 engine modules and tools/RenderBindings2018.cs"]
fn managed_render_bindings() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var_os("UNITY_MODULES_2018").unwrap());
    let mut vm = Runtime::with_game_config(Default::default());
    for part in ["Core", "Animation", "Physics", "Vehicles", "SpriteShape"] {
        vm.load_assembly(&fs::read(
            dir.join(format!("UnityEngine.{part}Module.dll")),
        )?)?;
    }
    let probe = vm.load_assembly(&fs::read(std::env::var_os("UNITY_RENDER_2018").unwrap())?)?;
    let e = session::empty_engine("2018.2.21f1", [640, 480]);
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Render", "Render.unity", 0);
    e.world()?.active_scene = scene;
    let mut failures = vec![];
    for method in ["Shape", "CameraSettings", "GenericAvatar", "Wheel"] {
        match vm.invoke_static(probe, "RenderBindings2018", method, &[]) {
            Ok(Some(Value::I32(0))) => eprintln!("RenderBindings2018.{method} passed"),
            result => failures.push(format!("{method}: {result:?}")),
        }
    }
    anyhow::ensure!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}
