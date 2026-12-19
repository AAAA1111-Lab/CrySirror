// SPDX-License-Identifier: MPL-2.0
//! Exact recent Mono Camera injection: reuse the Player view, not a GPU
//! readback or a host pointer. Only the verified Mono eye is supported.
use super::{C, CLASS_CAMERA, CONVERSIONS, Vec2, ray_from_screen, view};
use crate::native::{
    R, Shared,
    bind::props::mono6::{component_receiver, matches_call, valid_reference, verified_linux_core},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const CORE: &str = "UnityEngine.CoreModule";
const EYE: &str = "UnityEngine.Camera+MonoOrStereoscopicEye";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm
        .assemblies()
        .find(|(_, a)| a.name == CORE && verified_linux_core(e, a.module_version_id))
    else {
        return;
    };
    let (Ok(ty), Ok(eye), Ok(vec2), Ok(vec3), Ok(ray)) = (
        vm.find_type(asm, C),
        vm.find_type(asm, EYE),
        vm.find_type(asm, "UnityEngine.Vector2"),
        vm.find_type(asm, "UnityEngine.Vector3"),
        vm.find_type(asm, "UnityEngine.Ray"),
    ) else {
        return;
    };
    let Ok(eye_name) = vm.type_name(&eye) else {
        return;
    };
    let valid_ray_layout = e
        .layouts
        .get(vm, "UnityEngine.Ray")
        .ok()
        .is_some_and(|layout| {
            let fields = layout
                .fields
                .iter()
                .map(|f| {
                    vm.assembly(f.assembly)
                        .and_then(|a| a.field(f.token))
                        .ok()
                        .map(|field| (field.name.as_str(), field.ty.clone()))
                })
                .collect::<Vec<_>>();
            fields
                == [
                    Some(("m_Origin", TypeSig::ValueType(vec3.token))),
                    Some(("m_Direction", TypeSig::ValueType(vec3.token))),
                ]
        });
    for (name, conv, select_eye, viewport) in CONVERSIONS
        .into_iter()
        .map(|item| (item.injected, Some(item.convert), item.eye, false))
        .chain([
            ("ScreenPointToRay_Injected", None, true, false),
            ("ViewportPointToRay_Injected", None, true, true),
        ])
    {
        if conv.is_none() && !valid_ray_layout {
            continue;
        }
        let (input, output, arg, ret) = if conv.is_some() {
            (&vec3, &vec3, "UnityEngine.Vector3&", "UnityEngine.Vector3&")
        } else {
            (&vec2, &ray, "UnityEngine.Vector2&", "UnityEngine.Ray&")
        };
        let mut names = vec!["System.IntPtr".to_owned(), arg.to_owned()];
        let mut sig = vec![
            TypeSig::I,
            TypeSig::ByRef(Box::new(TypeSig::ValueType(input.token))),
        ];
        if select_eye {
            names.push(eye_name.clone());
            sig.push(TypeSig::ValueType(eye.token));
        }
        names.push(ret.to_owned());
        sig.push(TypeSig::ByRef(Box::new(TypeSig::ValueType(output.token))));
        let Ok(method) = vm.find_method(asm, C, name, sig.len()) else {
            continue;
        };
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(method.token)) else {
            continue;
        };
        if !matches_call(def, &sig, &TypeSig::Void) || vm.has_any_binding(C, name, sig.len(), true)
        {
            continue;
        }
        let (engine, ty, input, output) = (e.clone(), ty.clone(), input.clone(), output.clone());
        vm.bind(
            MethodKey {
                type_name: C.to_owned(),
                name: name.to_owned(),
                parameter_types: names,
                is_static: true,
            },
            move |vm, args| -> R<Option<Value>> {
                let (ptr, pos, out) = match args {
                    [ptr, pos, out] if !select_eye => (ptr, pos, out),
                    [ptr, pos, Value::I32(2), out] if select_eye => (ptr, pos, out),
                    [_, _, _, _] if select_eye => {
                        return Err(host("stereoscopic Camera conversion is unverified"));
                    }
                    _ => return Err(host("wrong Camera conversion ABI")),
                };
                let object = component_receiver(&engine, vm, &ty, CLASS_CAMERA, ptr)?;
                if !valid_reference(vm, pos, Some(&input))?
                    || !valid_reference(vm, out, Some(&output))?
                {
                    return Err(host("wrong typed Camera input or output reference"));
                }
                let id = engine.world()?.id(&object)?;
                if let Some(conv) = conv {
                    let target = view(&engine, id)?;
                    let point = engine.layouts.vec3(vm, pos)?;
                    engine.layouts.put_vec3(vm, out, conv(&target, point))?;
                    Ok(None)
                } else {
                    let xy: Vec2 = engine.layouts.vec2(vm, pos)?;
                    ray_from_screen(&engine, vm, id, &view(&engine, id)?, xy, out, viewport)
                }
            },
        );
    }
}

#[test]
#[ignore = "requires the official Mono CoreModule from an approved Unity 2023 or Unity 6 profile"]
fn recent_camera_mono_projection_and_ray_run_original_wrappers() -> anyhow::Result<()> {
    use crate::native::{bind, session};
    use glam::Vec3;
    use std::{env, fs, path::PathBuf};
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine_for_target(&version, [1280, 720], Some(24));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Camera", "Camera.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Projection Camera", false)?;
    let camera = vm.find_type(core, C)?;
    let id = bind::core::add_component(&e, &mut vm, go, &camera)?;
    let object = e.world()?.wrapper(id)?;
    let set = |vm: &mut Runtime, key: &str, value: Value| -> anyhow::Result<()> {
        let method = vm.find_method(core, C, &format!("set_{key}"), 1)?;
        assert_eq!(vm.invoke(method, &[object.clone(), value])?, None);
        Ok(())
    };
    set(&mut vm, "fieldOfView", Value::F32(90.0))?;
    set(&mut vm, "nearClipPlane", Value::F32(0.5))?;
    let call = |vm: &mut Runtime, name: &str, p: Vec3| -> anyhow::Result<Value> {
        let method = vm.find_method(core, C, name, 1)?;
        assert!(vm.assembly(core)?.method(method.token)?.body.is_some());
        let value = e.layouts.new_vec3(vm, p)?;
        Ok(vm.invoke(method, &[object.clone(), value])?.unwrap())
    };
    let get = |vm: &mut Runtime, name: &str, p: Vec3| -> anyhow::Result<Vec3> {
        let value = call(vm, name, p)?;
        Ok(e.layouts.vec3(vm, &value)?)
    };
    let close = |left: Vec3, right: Vec3| {
        assert!(left.abs_diff_eq(right, 2e-3), "{left:?} versus {right:?}");
    };
    let world = Vec3::new(1., 1., 4.);
    let screen = Vec3::new(730., 450., 4.);
    let viewport = Vec3::new(730. / 1280., 450. / 720., 4.);
    for (api, input, output) in [
        ("WorldToScreenPoint", world, screen),
        ("WorldToViewportPoint", world, viewport),
        ("ScreenToWorldPoint", screen, world),
        ("ViewportToWorldPoint", viewport, world),
        ("ScreenToViewportPoint", screen, viewport),
        ("ViewportToScreenPoint", viewport, screen),
    ] {
        close(get(&mut vm, api, input)?, output);
    }
    for (api, input) in [
        ("ScreenPointToRay", Vec3::new(640.0, 360.0, 99.0)),
        ("ViewportPointToRay", Vec3::new(0.5, 0.5, -97.0)),
    ] {
        let ray = call(&mut vm, api, input)?;
        for (prop, v) in [
            ("get_origin", Vec3::new(0.0, 0.0, 0.5)),
            ("get_direction", Vec3::Z),
        ] {
            let method = vm.find_method(core, "UnityEngine.Ray", prop, 0)?;
            let real = vm.invoke(method, std::slice::from_ref(&ray))?.unwrap();
            close(e.layouts.vec3(&mut vm, &real)?, v);
        }
    }
    set(&mut vm, "orthographic", Value::I32(1))?;
    set(&mut vm, "orthographicSize", Value::F32(10.0))?;
    close(
        get(&mut vm, "WorldToScreenPoint", Vec3::new(2.0, 4.0, 5.0))?,
        Vec3::new(712.0, 504.0, 5.0),
    );
    // The exact non-stereo contract must not silently accept the other eye.
    let specific_eye = vm.find_method(core, C, "WorldToScreenPoint", 2)?;
    let p = e.layouts.new_vec3(&mut vm, world)?;
    let rejected = vm.invoke(specific_eye, &[object, p, Value::I32(0)]);
    assert!(
        rejected.is_err(),
        "unsupported stereo input must not use Mono"
    );
    eprintln!(
        "camera-mono-space\t{version}\tperspective, orthographic, near-plane rays and unsupported eye"
    );
    Ok(())
}
