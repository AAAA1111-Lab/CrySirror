// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "Set UNITY_FRAMEWORK_DIR and UNITY_FRAMEWORK_VERSION to an original Unity 6 Mono player"]
fn unity6_camera_properties() -> anyhow::Result<()> {
    let dir = PathBuf::from(std::env::var("UNITY_FRAMEWORK_DIR")?);
    let version = std::env::var("UNITY_FRAMEWORK_VERSION")?;
    let mut vm = Runtime::with_game_config(Default::default());
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine(&version, [1920, 1080]);
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Camera", "Camera.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Main Camera", false)?;
    let camera = vm.find_type(core, C)?;
    let id = bind::core::add_component(&e, &mut vm, go, &camera)?;
    let cam = e.world()?.wrapper(id)?;
    let pair = |vm: &mut Runtime, prop: &str, v: Value| -> R<()> {
        // Enter both original managed methods; each wrapper must marshal
        // m_CachedPtr and take the static InternalCall path.
        let set = vm.find_method(core, C, &format!("set_{prop}"), 1)?;
        let get = vm.find_method(core, C, &format!("get_{prop}"), 0)?;
        assert!(vm.assembly(core)?.method(set.token)?.body.is_some());
        assert!(vm.assembly(core)?.method(get.token)?.body.is_some());
        assert_eq!(vm.invoke(set, &[cam.clone(), v.clone()])?, None);
        assert_eq!(
            vm.invoke(get, std::slice::from_ref(&cam))?,
            Some(v),
            "{prop}"
        );
        Ok(())
    };
    for (prop, value) in [
        ("fieldOfView", 72.),
        ("nearClipPlane", 0.625),
        ("farClipPlane", 536.),
        ("depth", -2.75),
        ("orthographicSize", 7.),
        ("stereoSeparation", 0.0125),
        ("stereoConvergence", 6.5),
    ] {
        pair(&mut vm, prop, Value::F32(value))?;
    }
    for prop in [
        "orthographic",
        "allowHDR",
        "allowMSAA",
        "allowDynamicResolution",
        "clearStencilAfterLightingPass",
        "useOcclusionCulling",
        "forceIntoRenderTexture",
        "useJitteredProjectionMatrixForTransparentRendering",
    ] {
        pair(&mut vm, prop, Value::I32(1))?;
        pair(&mut vm, prop, Value::I32(0))?;
    }
    for (prop, value) in [
        ("targetDisplay", 2),
        ("eventMask", 0x52345678),
        ("cullingMask", i32::MIN | 7),
    ] {
        pair(&mut vm, prop, Value::I32(value))?;
    }
    for (prop, name, value) in [
        (
            "backgroundColor",
            "UnityEngine.Color",
            &[0.125, 0.5, 0.75, 1.0][..],
        ),
        ("rect", "UnityEngine.Rect", &[0.25, 0.0, 0.5, 1.0]),
        ("sensorSize", "UnityEngine.Vector2", &[33., 25.]),
        ("lensShift", "UnityEngine.Vector2", &[-0.2, 0.1]),
        ("transparencySortAxis", "UnityEngine.Vector3", &[0., 1., 0.]),
    ] {
        let v = e.layouts.make(&mut vm, name, value)?;
        pair(&mut vm, prop, v)?;
    }
    // Verify effects outside the property round trip.
    let view = view(&e, id)?;
    assert_eq!(view.pixel, [480., 0., 960., 1080.]);
    assert_eq!(
        view.projection,
        Mat4::perspective_rh_gl(72f32.to_radians(), 960. / 1080., 0.625, 536.)
    );
    let get = vm.find_method(core, C, "get_fieldOfView_Injected", 1)?;
    let set = vm.find_method(core, C, "set_fieldOfView_Injected", 2)?;
    let handle = Value::NativeInt(id as isize);
    assert_eq!(
        vm.invoke(get.clone(), std::slice::from_ref(&handle))?,
        Some(Value::F32(72.))
    );
    let invalid = |vm: &mut Runtime, bad: Value| {
        assert!(vm.invoke(get.clone(), std::slice::from_ref(&bad)).is_err());
        assert!(vm.invoke(set.clone(), &[bad, Value::F32(101.)]).is_err());
    };
    invalid(&mut vm, Value::NativeInt(0));
    invalid(&mut vm, Value::NativeInt(go as isize));
    invalid(&mut vm, Value::NativeInt(isize::MAX));
    #[cfg(target_pointer_width = "64")]
    invalid(&mut vm, Value::NativeInt(id as u32 as isize));
    let object = cam.as_object()?;
    vm.set_field(object, "m_CachedPtr", Value::NativeInt(0))?;
    invalid(&mut vm, handle.clone());
    vm.set_field(object, "m_CachedPtr", handle.clone())?;
    assert_eq!(props::get_num(&e, id, "field of view", 0.)?, 72.);
    e.world()?.forget(&mut vm, id)?;
    invalid(&mut vm, handle);
    Ok(())
}
