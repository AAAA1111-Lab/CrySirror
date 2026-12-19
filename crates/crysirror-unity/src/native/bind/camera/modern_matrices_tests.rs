// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use crysirror_dotnet::clr::value::ManagedByRef;
use glam::{Mat4, Quat, Vec3, Vec4};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact official Linux Mono CoreModule of Unity 2023 or Unity 6"]
fn original_camera_matrices_reach_projection_and_culling_consumers() -> anyhow::Result<()> {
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
    super::install(&mut vm, &rejected);
    assert!(!vm.has_any_binding(C, "set_worldToCameraMatrix_Injected", 2, true));
    let e = session::empty_engine_for_target(&version, [1280, 720], Some(24));
    bind::install(&mut vm, &e);
    let scene = e
        .world()?
        .new_scene("Camera matrices", "CameraMatrices.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Verified Camera", false)?;
    let go2 = bind::core::create_game_object(&e, &mut vm, None, "Independent Camera", false)?;
    let ty = vm.find_type(core, C)?;
    let id = bind::core::add_component(&e, &mut vm, go, &ty)?;
    let id2 = bind::core::add_component(&e, &mut vm, go2, &ty)?;
    let (object, other, tr) = {
        let w = e.world()?;
        (w.wrapper(id)?, w.wrapper(id2)?, w.transform_of(go)?)
    };
    let call = |vm: &mut Runtime,
                name: &str,
                receiver: &Value,
                vals: &[Value]|
     -> anyhow::Result<Option<Value>> {
        let original = vm.find_method(core, C, name, vals.len())?;
        assert!(
            vm.assembly(core)?.method(original.token)?.body.is_some(),
            "original CIL: {name}"
        );
        let args = std::iter::once(receiver.clone())
            .chain(vals.iter().cloned())
            .collect::<Vec<_>>();
        Ok(vm.invoke(original, &args)?)
    };
    let get = |vm: &mut Runtime, name: &str, obj: &Value| -> anyhow::Result<Mat4> {
        let v = call(vm, name, obj, &[])?.context(name.to_owned())?;
        Ok(e.layouts.mat4(vm, &v)?)
    };
    let set = |vm: &mut Runtime, name: &str, m: Mat4| -> anyhow::Result<()> {
        let val = e.layouts.make(vm, MATRIX, &m.to_cols_array())?;
        assert_eq!(call(vm, name, &object, &[val])?, None);
        Ok(())
    };
    let screen = |vm: &mut Runtime, pt: Vec3| -> anyhow::Result<Vec3> {
        let val = e.layouts.new_vec3(vm, pt)?;
        let out = call(vm, "WorldToScreenPoint", &object, &[val])?.context("screen coordinates")?;
        Ok(e.layouts.vec3(vm, &out)?)
    };
    let near = |got: Mat4, expected: Mat4| {
        assert!(
            got.abs_diff_eq(expected, 2e-6),
            "{version}: {got:?} != {expected:?}"
        );
    };
    let transparent = Vec3::new(0.0, 0.0, 5.0);
    let base = Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0));
    let original_proj = get(&mut vm, "get_projectionMatrix", &object)?;
    near(get(&mut vm, "get_worldToCameraMatrix", &object)?, base);
    near(get(&mut vm, "get_cameraToWorldMatrix", &object)?, base);
    assert!(screen(&mut vm, transparent)?.distance(Vec3::new(640.0, 360.0, 5.0)) < 1e-3);
    let customized = base * Mat4::from_translation(Vec3::new(-2.0, 0.0, 0.0));
    set(&mut vm, "set_worldToCameraMatrix", customized)?;
    near(
        get(&mut vm, "get_worldToCameraMatrix", &object)?,
        customized,
    );
    near(
        get(&mut vm, "get_cameraToWorldMatrix", &object)?,
        customized.inverse(),
    );
    let uv_before = screen(&mut vm, transparent)?;
    assert!(uv_before.x < 640.0 && (uv_before.z - 5.0).abs() < 1e-6);
    {
        let mut w = e.world()?;
        w.set_world_position(tr, Vec3::new(1.0, 0.0, 2.0))?;
        w.set_world_rotation(tr, Quat::from_rotation_z(0.25))?;
    }
    near(
        get(&mut vm, "get_worldToCameraMatrix", &object)?,
        customized,
    );
    assert_eq!(screen(&mut vm, transparent)?, uv_before);
    near(get(&mut vm, "get_worldToCameraMatrix", &other)?, base);

    let proj = Mat4::perspective_rh_gl(0.9, 1.33, 0.6, 60.0);
    set(&mut vm, "set_projectionMatrix", proj)?;
    let near_depth = call(&mut vm, "get_nearClipPlane", &object, &[])?.context("near clip")?;
    assert_eq!(
        call(&mut vm, "set_fieldOfView", &object, &[Value::F32(44.0)])?,
        None
    );
    near(get(&mut vm, "get_projectionMatrix", &object)?, proj);
    assert_eq!(
        call(&mut vm, "get_nearClipPlane", &object, &[])?,
        Some(near_depth)
    );
    let sc = screen(&mut vm, transparent)?;
    assert!((sc.x - uv_before.x).abs() > 20.0);
    let live = view(&e, id)?;
    near(live.projection, proj);
    near(live.world_to_camera, customized);

    // Real callers of camera::culling are the render frame and offscreen draw.
    let clip_default = get(&mut vm, "get_cullingMatrix", &object)?;
    near(clip_default, proj * customized);
    let override_clip = Mat4::from_translation(Vec3::new(6.0, 0.0, 0.0)) * clip_default;
    set(&mut vm, "set_cullingMatrix", override_clip)?;
    near(get(&mut vm, "get_cullingMatrix", &object)?, override_clip);
    let frame_camera = view(&e, id)?;
    let consumer = props::with_fields(&e, id, |f, _| culling(f, &frame_camera))?;
    // Use a center point in the new view: normal clip accepts it and the
    // independent culling override excludes it without moving screen geometry.
    let point = Vec4::new(2.0, 0.0, 5.0, 1.0);
    let (before, after) = (clip_default * point, consumer * point);
    assert!(before.x.abs() < before.w && after.x.abs() > after.w);
    assert_eq!(screen(&mut vm, transparent)?, sc);

    let injected = vm.find_method(core, C, "set_worldToCameraMatrix_Injected", 2)?;
    let int = vm.builtin("System.Int32");
    let values = vm.new_array(int, vec![Value::I32(314)])?;
    let false_ref = ManagedByRef::ArrayElement {
        array: values,
        index: 0,
    };
    assert!(
        vm.invoke(
            injected,
            &[
                Value::NativeInt(id as isize),
                Value::ByRef(false_ref.clone())
            ]
        )
        .is_err()
    );
    assert_eq!(vm.read_byref(&false_ref)?, Value::I32(314));
    near(
        get(&mut vm, "get_worldToCameraMatrix", &object)?,
        customized,
    );

    for n in [
        "ResetCullingMatrix",
        "ResetProjectionMatrix",
        "ResetWorldToCameraMatrix",
    ] {
        assert_eq!(call(&mut vm, n, &object, &[])?, None);
    }
    let (world, projection) = (
        get(&mut vm, "get_worldToCameraMatrix", &object)?,
        get(&mut vm, "get_projectionMatrix", &object)?,
    );
    let restored = base
        * Mat4::from_rotation_translation(Quat::from_rotation_z(0.25), Vec3::new(1.0, 0.0, 2.0))
            .inverse();
    near(world, restored);
    assert!(!projection.abs_diff_eq(proj, 0.01));
    assert!(!projection.abs_diff_eq(original_proj, 0.01));
    near(
        get(&mut vm, "get_cullingMatrix", &object)?,
        projection * world,
    );
    near(view(&e, id2)?.projection, original_proj);
    println!(
        "{version}: exact original camera view/projection/culling matrices preserve split ownership, screen depth and reset"
    );
    Ok(())
}
