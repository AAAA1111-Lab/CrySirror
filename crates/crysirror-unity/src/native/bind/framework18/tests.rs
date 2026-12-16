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


#[test]
#[ignore = "requires the original EC 2017.4.24f1 modules in UNITY_MODULES_2017"]
fn installed_ec_render_buffer_actions_through_managed_properties() -> anyhow::Result<()> {
    use crysirror_dotnet::clr::value::ManagedByRef;
    let dir = PathBuf::from(std::env::var("UNITY_MODULES_2017")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(dir.join("mscorlib.dll"))?)?;
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine("2017.4.24f1", [640, 480]);
    bind::install(&mut vm, &e);
    let rt = "UnityEngine.RenderTexture";
    let obj = vm.new_object(&e.managed_type(&vm, rt)?)?;
    let _root = vm.root(obj)?;
    let ty = vm.find_type(core, BUFFER)?;
    let mut make = |name| -> anyhow::Result<_> {
        let h = vm.find_method(core, rt, name, 0)?;
        let buffer = vm.invoke(h, &[Value::Object(obj)])?.expect("render buffer");
        Ok(vm.box_value(buffer, &ty)?.as_object()?)
    };
    let color = make("get_colorBuffer")?;
    let depth = make("get_depthBuffer")?;
    let alias = make("get_colorBuffer")?;
    let (_color, _depth, _alias) = (vm.root(color)?, vm.root(depth)?, vm.root(alias)?);
    let mut action = |obj, name: &str, value: Option<i32>| -> anyhow::Result<_> {
        let mut args = vec![Value::ByRef(ManagedByRef::Boxed(obj))];
        if let Some(value) = value {
            args.push(Value::I32(value));
        }
        let h = vm.find_method(core, BUFFER, name, usize::from(value.is_some()))?;
        Ok(vm.invoke(h, &args)?.unwrap_or(Value::Null))
    };
    action(color, "set_loadAction", Some(0x102))?;
    action(depth, "set_storeAction", Some(1))?;
    assert_eq!(action(alias, "get_loadAction", None)?.as_i32()?, 2);
    assert_eq!(action(depth, "get_loadAction", None)?.as_i32()?, 0);
    assert_eq!(action(alias, "get_storeAction", None)?.as_i32()?, 0);
    assert_eq!(action(depth, "get_storeAction", None)?.as_i32()?, 1);
    let color_ptr = action(color, "GetNativeRenderBufferPtr", None)?.as_native_int()?;
    assert_ne!(color_ptr, 0);
    assert_eq!(action(alias, "GetNativeRenderBufferPtr", None)?.as_native_int()?, color_ptr);
    assert_ne!(action(depth, "GetNativeRenderBufferPtr", None)?.as_native_int()?, color_ptr);
    let bad_ptr = Value::NativeInt(1);
    assert!(vm.invoke_static(core, "UnityEngine.RenderBufferHelper", "GetNativeRenderBufferPtr", &[bad_ptr]).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the original EC 2017.4.24f1 modules in UNITY_MODULES_2017"]
fn installed_ec_unity_log_writer_normalizes_console_output() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var("UNITY_MODULES_2017")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(dir.join("mscorlib.dll"))?)?;
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine("2017.4.24f1", [640, 480]);
    bind::install(&mut vm, &e);
    let owner = "UnityEngine.UnityLogWriter";
    let method = "WriteStringToUnityLog";
    vm.invoke_static(core, owner, method, &[Value::Null])?;
    for specimen in ["\r", "雪\r\n第二行", "x\ry", "prefix\0not printed"] {
        let arg = e.string(&mut vm, specimen)?.unwrap();
        vm.invoke_static(core, owner, method, &[arg])?;
    }
    assert_eq!(&*e.log.lock().unwrap(), &["雪\n第二行", "x\ry", "prefix"]);
    Ok(())
}

#[test]
#[ignore = "requires the original EC UnityConnect framework module"]
fn installed_ec_ads_platform_gate_is_not_the_enabled_flag() -> anyhow::Result<()> {
    let modules = PathBuf::from(std::env::var("UNITY_MODULES_2017")?);
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(modules.join("mscorlib.dll"))?)?;
    vm.load_assembly(&fs::read(modules.join("UnityEngine.CoreModule.dll"))?)?;
    let connect = vm.load_assembly(&fs::read(modules.join("UnityEngine.UnityConnectModule.dll"))?)?;
    let e = session::empty_engine("2017.4.24f1", [640, 480]);
    bind::install(&mut vm, &e);
    assert_eq!(vm.invoke_static(connect, ADS, "get_enabled", &[])?.unwrap().as_i32()?, 0);
    for platform in [2, 8, 11, -1] {
        assert_eq!(vm.invoke_static(connect, ADS, "IsPlatformEnabled", &[Value::I32(platform)])?.unwrap().as_i32()?, 1);
    }
    Ok(())
}
