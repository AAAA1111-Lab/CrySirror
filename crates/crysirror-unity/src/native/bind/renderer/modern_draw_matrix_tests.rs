// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    managed::Value as Field,
    native::{bind, lifecycle, session},
};
use anyhow::Context;
use crysirror_dotnet::clr::value::ManagedByRef;
use glam::{Quat, Vec3};
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "exact official modern Mono framework via UNITY_FRAMEWORK_DIR and UNITY_FRAMEWORK_VERSION"]
fn original_renderer_matrices_follow_draw_and_static_batch_root() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let file = dir.join(name);
        if file.is_file() {
            vm.load_assembly(&fs::read(file)?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [320, 180], Some(19));
    bind::install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(OWNER, GET_WORLD, 2, true));
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, GET_WORLD, 2, true));

    let scene = e.world()?.new_scene("Draw Matrix", "Draw Matrix.unity", 0);
    e.world()?.active_scene = scene;
    let make = |vm: &mut Runtime, name, p: Vec3| -> anyhow::Result<(i32, i32, Value)> {
        let go = bind::core::create_game_object(&e, vm, None, name, false)?;
        let mut w = e.world()?;
        let t = w.transform_of(go)?;
        w.set_local_position(t, p)?;
        Ok((go, t, w.wrapper(t)?))
    };
    let (go, tr, _) = make(&mut vm, "Mesh", Vec3::new(2., 3., 4.))?;
    let (_, parent, _) = make(&mut vm, "Owner parent", Vec3::new(4., -2., 6.))?;
    let (root_go, root, root_value) = make(&mut vm, "Batch root", Vec3::new(7., 8., 9.))?;
    let r = vm.find_type(asm, "UnityEngine.MeshRenderer")?;
    let id = bind::core::add_component(&e, &mut vm, go, &r)?;
    let object = e.world()?.wrapper(id)?;
    let rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    {
        let mut w = e.world()?;
        w.set_parent(tr, Some(parent), false)?;
        w.set_local_rotation(parent, rotation)?;
        w.tr_mut(parent)?.scale = Vec3::new(2., 3., -1.);
        w.tr_mut(root)?.scale = Vec3::new(1., 0.5, 3.);
    }
    props::set_object(&e, id, "m_StaticBatchRoot", &root_value)?;
    let put_range = |count| {
        props::update_fields(&e, id, |f| {
            props::set_field(
                f,
                "m_StaticBatchInfo",
                Field::Struct(Fields(vec![
                    ("firstSubMesh".into(), Field::Int(0)),
                    ("subMeshCount".into(), Field::Int(count)),
                ])),
            )
        })
    };

    let flag = vm.find_method(asm, OWNER, "get_isPartOfStaticBatch", 0)?;
    let direct_w = vm.find_method(asm, OWNER, "get_localToWorldMatrix", 0)?;
    let direct_i = vm.find_method(asm, OWNER, "get_worldToLocalMatrix", 0)?;
    let private = vm.find_method(asm, OWNER, GET_WORLD, 2)?;
    for method in [&direct_w, &direct_i] {
        assert!(vm.assembly(asm)?.method(method.token)?.body.is_some());
    }
    let assert_pose = |vm: &mut Runtime, wanted: Mat4| -> anyhow::Result<()> {
        let fwd = vm
            .invoke(direct_w.clone(), &[object.clone()])?
            .context("original forward pose")?;
        let inv = vm
            .invoke(direct_i.clone(), &[object.clone()])?
            .context("original inverse pose")?;
        let fwd = e.layouts.mat4(vm, &fwd)?;
        let inv = e.layouts.mat4(vm, &inv)?;
        let (fields, file) = props::component_fields(&e, id)?;
        let draw = draw_matrix(
            &e,
            vm,
            id,
            &fields,
            file,
            static_batch_range(&fields).is_some(),
        )?;
        assert!(fwd.abs_diff_eq(wanted, 5e-5), "{fwd:?} != {wanted:?}");
        assert!(draw.abs_diff_eq(fwd, 5e-5));
        assert!((inv * fwd).abs_diff_eq(Mat4::IDENTITY, 5e-5));
        // An independent point in batch asset space follows the same
        // actual matrix fed to CPU clipping and presentation.
        let sample = Vec3::new(1., -2., 0.5);
        assert!(
            draw.transform_point3(sample)
                .abs_diff_eq(wanted.transform_point3(sample), 5e-5)
        );
        Ok(())
    };

    // A root PPtr alone does not make a renderer part of a static batch.
    put_range(0)?;
    assert_eq!(
        vm.invoke(flag.clone(), &[object.clone()])?,
        Some(Value::I32(0))
    );
    let expected = Mat4::from_scale_rotation_translation(
        Vec3::new(2., 3., -1.),
        rotation,
        Vec3::new(4., -2., 6.),
    ) * Mat4::from_translation(Vec3::new(2., 3., 4.));
    assert_pose(&mut vm, expected)?;
    put_range(1)?;
    assert_eq!(
        vm.invoke(flag.clone(), &[object.clone()])?,
        Some(Value::I32(1))
    );
    let mut expected_batch = Mat4::from_scale_rotation_translation(
        Vec3::new(1., 0.5, 3.),
        Quat::IDENTITY,
        Vec3::new(7., 8., 9.),
    );
    assert_pose(&mut vm, expected_batch)?;
    e.world()?
        .set_local_position(root, Vec3::new(-2., 3., 12.))?;
    expected_batch.w_axis = Vec3::new(-2., 3., 12.).extend(1.);
    assert_pose(&mut vm, expected_batch)?;

    let raw = vm.get_field(object.as_object()?, "m_CachedPtr")?;
    let object_type = vm.builtin("System.Object");
    let wrong = vm.new_object(&object_type)?;
    let wrong = Value::ByRef(ManagedByRef::Boxed(wrong));
    assert!(vm.invoke(private.clone(), &[raw.clone(), wrong]).is_err());
    lifecycle::destroy_now(&e, &mut vm, root_go)?;
    assert_pose(&mut vm, Mat4::IDENTITY)?;
    assert_eq!(vm.invoke(flag, &[object])?, Some(Value::I32(1)));
    lifecycle::destroy_now(&e, &mut vm, go)?;
    assert!(vm.invoke(private, &[raw, Value::Null]).is_err());
    println!(
        "{version}: original Renderer matrices and CPU static batch draw matrix follow the actual live batch root"
    );
    Ok(())
}
