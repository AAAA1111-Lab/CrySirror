// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::value::ManagedByRef;
use glam::Vec3;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires the exact original 2023 / Unity 6 Linux Mono camera declarations"]
fn original_physical_camera_drives_projection_and_gate_queries() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for f in ["mscorlib.dll", "netstandard.dll"] {
        if dir.join(f).is_file() {
            vm.load_assembly(&fs::read(dir.join(f))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let rejected = session::empty_engine_for_target(&version, [1280, 720], Some(19));
    install(&mut vm, &rejected);
    assert!(!vm.has_any_binding(C, "set_usePhysicalProperties_Injected", 2, true));
    let e = session::empty_engine_for_target(&version, [1280, 720], Some(24));
    bind::install(&mut vm, &e);
    assert!(e.gfx()?.cameras.exact_physical_lens);
    let scene = e
        .world()?
        .new_scene("Physical Camera", "PhysicalCamera.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Photographic Camera", false)?;
    let ty = vm.find_type(core, C)?;
    let id = bind::core::add_component(&e, &mut vm, go, &ty)?;
    let object = e.world()?.wrapper(id)?;
    let invoke = |vm: &mut Runtime, name: &str, args: &[Value]| -> anyhow::Result<Option<Value>> {
        let h = vm.find_method(core, C, name, args.len())?;
        assert!(
            vm.assembly(core)?.method(h.token)?.body.is_some(),
            "original CIL {name}"
        );
        let a = std::iter::once(object.clone())
            .chain(args.iter().cloned())
            .collect::<Vec<_>>();
        Ok(vm.invoke(h, &a)?)
    };
    let get = |vm: &mut Runtime, name: &str| -> anyhow::Result<Value> {
        invoke(vm, name, &[])?.with_context(|| name.to_owned())
    };
    let put = |vm: &mut Runtime, name: &str, value: Value| -> anyhow::Result<()> {
        assert_eq!(invoke(vm, name, &[value])?, None, "{name}");
        Ok(())
    };
    let check = |vm: &mut Runtime, api: &str, expected: f32| -> anyhow::Result<()> {
        let Value::F32(value) = get(vm, api)? else {
            anyhow::bail!("{api} did not return f32")
        };
        assert!(
            (value - expected).abs() < 4e-5,
            "{version}: {api} {value} != {expected}"
        );
        Ok(())
    };
    let close = |a: f32, b: f32| assert!((a - b).abs() < 3e-6, "{a} != {b}");
    let matrix = |vm: &mut Runtime| -> anyhow::Result<Mat4> {
        let v = get(vm, "get_projectionMatrix")?;
        Ok(e.layouts.mat4(vm, &v)?)
    };
    let gate = |vm: &mut Runtime, mode: i32| -> anyhow::Result<()> {
        put(vm, "set_gateFit", Value::I32(mode))?;
        assert_eq!(get(vm, "get_gateFit")?, Value::I32(mode));
        Ok(())
    };
    let mode = |vm: &mut Runtime, expected: i32| -> anyhow::Result<()> {
        assert_eq!(get(vm, "get_projectionMatrixMode")?, Value::I32(expected));
        assert_eq!(
            get(vm, "get_usePhysicalProperties")?,
            Value::I32(i32::from(expected == 2))
        );
        Ok(())
    };
    let unfit_fov = 18.924644;
    let (sensor, shift) = (
        e.layouts.new_vec2(&mut vm, Vec2::new(40.0, 20.0))?,
        e.layouts.new_vec2(&mut vm, Vec2::new(0.1, -0.2))?,
    );
    mode(&mut vm, 1)?;
    check(&mut vm, "get_focalLength", 50.0)?;
    put(&mut vm, "set_sensorSize", sensor.clone())?;
    put(&mut vm, "set_lensShift", shift.clone())?;
    put(&mut vm, "set_focalLength", Value::F32(60.0))?;
    check(&mut vm, "get_fieldOfView", 60.0)?;
    check(&mut vm, "GetGateFittedFieldOfView", 60.0)?;
    let effective = get(&mut vm, "GetGateFittedLensShift")?;
    assert_eq!(e.layouts.vec2(&mut vm, &effective)?, Vec2::ZERO);
    gate(&mut vm, 2)?;
    put(&mut vm, "set_usePhysicalProperties", Value::I32(1))?;
    mode(&mut vm, 2)?;
    check(&mut vm, "get_fieldOfView", unfit_fov)?;
    check(&mut vm, "GetGateFittedFieldOfView", 21.23931)?;
    let eff = get(&mut vm, "GetGateFittedLensShift")?;
    assert!(
        e.layouts
            .vec2(&mut vm, &eff)?
            .abs_diff_eq(Vec2::new(0.1, -0.17777778), 2e-6)
    );
    let h = matrix(&mut vm)?;
    close(h.x_axis.x, 3.0);
    close(h.y_axis.y, 5.3333333);
    close(h.z_axis.x, 0.2);
    close(h.z_axis.y, -0.35555556);
    let center = e.layouts.new_vec3(&mut vm, Vec3::new(0.0, 0.0, 6.0))?;
    let example = invoke(&mut vm, "WorldToScreenPoint", &[center])?.context("w2s")?;
    assert!(
        e.layouts
            .vec3(&mut vm, &example)?
            .abs_diff_eq(Vec3::new(512.0, 488.0, 6.0), 2e-4)
    );
    let culling = get(&mut vm, "get_cullingMatrix")?;
    let view = get(&mut vm, "get_worldToCameraMatrix")?;
    assert!(
        e.layouts
            .mat4(&mut vm, &culling)?
            .abs_diff_eq(h * e.layouts.mat4(&mut vm, &view)?, 2e-6)
    );

    put(&mut vm, "set_aspect", Value::F32(2.5))?;
    for (fit, x, y, shift_x, shift_y) in [
        (0, 3.0, 6.0, 0.2, -0.4),
        (1, 2.4, 6.0, 0.16, -0.4),
        (2, 3.0, 7.5, 0.2, -0.5),
        (3, 3.0, 7.5, 0.2, -0.5),
        (4, 2.4, 6.0, 0.16, -0.4),
    ] {
        gate(&mut vm, fit)?;
        let p = matrix(&mut vm)?;
        for (actual, expected) in [
            (p.x_axis.x, x),
            (p.y_axis.y, y),
            (p.z_axis.x, shift_x),
            (p.z_axis.y, shift_y),
        ] {
            close(actual, expected);
        }
    }

    // Same original x64 branch calculation with no Camera receiver.
    let matrix_type = vm.find_type(core, "UnityEngine.Matrix4x4")?;
    let v = e.layouts.make(
        &mut vm,
        "UnityEngine.Matrix4x4",
        &Mat4::ZERO.to_cols_array(),
    )?;
    let out_array = vm.new_array(matrix_type, vec![v])?;
    let out = Value::ByRef(ManagedByRef::ArrayElement {
        array: out_array,
        index: 0,
    });
    let calc = vm.find_method(
        core,
        C,
        "CalculateProjectionMatrixFromPhysicalPropertiesInternal",
        8,
    )?;
    assert!(vm.assembly(core)?.method(calc.token)?.body.is_some());
    assert_eq!(
        vm.invoke(
            calc,
            &[
                out.clone(),
                Value::F32(60.0),
                sensor,
                shift,
                Value::F32(0.5),
                Value::F32(20.0),
                Value::F32(2.5),
                Value::I32(1)
            ]
        )?,
        None
    );
    let p = e.layouts.mat4(&mut vm, &out)?;
    close(p.x_axis.x, 2.4);
    close(p.y_axis.y, 6.0);
    close(p.z_axis.x, 0.16);
    close(p.z_axis.y, -0.4);
    close(p.z_axis.z, -20.5 / 19.5);
    close(p.w_axis.z, -20.0 / 19.5);
    assert_eq!(p.z_axis.w, -1.0);

    put(&mut vm, "set_fieldOfView", Value::F32(45.0))?;
    check(&mut vm, "get_focalLength", 24.142136)?;
    let vv = e.layouts.new_vec2(&mut vm, Vec2::new(0.01, 10.0))?;
    put(&mut vm, "set_sensorSize", vv)?;
    let got = get(&mut vm, "get_sensorSize")?;
    assert!(
        e.layouts
            .vec2(&mut vm, &got)?
            .abs_diff_eq(Vec2::new(0.1, 10.0), 1e-6)
    );
    check(&mut vm, "get_fieldOfView", 23.40184)?;

    let manual = Mat4::perspective_rh_gl(0.9, 1.2, 0.5, 20.0);
    let manual_v = e
        .layouts
        .make(&mut vm, "UnityEngine.Matrix4x4", &manual.to_cols_array())?;
    put(&mut vm, "set_projectionMatrix", manual_v)?;
    mode(&mut vm, 0)?;
    put(&mut vm, "set_usePhysicalProperties", Value::I32(0))?;
    assert_eq!(matrix(&mut vm)?, manual);
    mode(&mut vm, 0)?;
    put(&mut vm, "set_usePhysicalProperties", Value::I32(1))?;
    mode(&mut vm, 2)?;
    assert_ne!(matrix(&mut vm)?, manual);
    assert_eq!(invoke(&mut vm, "ResetProjectionMatrix", &[])?, None);
    mode(&mut vm, 1)?;

    println!(
        "{version}: exact Camera physical mode, gate fit, lens shifts, projection, and explicit reset"
    );
    Ok(())
}
