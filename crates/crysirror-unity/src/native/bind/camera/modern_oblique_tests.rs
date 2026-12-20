// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original 2023 / Unity 6 Linux Mono Camera wrappers"]
fn original_oblique_camera_replaces_existing_tilt_without_mutating_camera() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for f in ["mscorlib.dll", "netstandard.dll"] {
        if dir.join(f).is_file() {
            vm.load_assembly(&fs::read(dir.join(f))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [1280, 720], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(C, "CalculateObliqueMatrix_Injected", 3, true));
    let e = session::empty_engine_for_target(&version, [1280, 720], Some(24));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Oblique", "Oblique.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Clipping Camera", false)?;
    let ty = vm.find_type(core, C)?;
    let id = bind::core::add_component(&e, &mut vm, go, &ty)?;
    let obj = e.world()?.wrapper(id)?;
    let call = |vm: &mut Runtime, name: &str, args: &[Value]| -> anyhow::Result<Option<Value>> {
        let h = vm.find_method(core, C, name, args.len())?;
        assert!(
            vm.assembly(core)?.method(h.token)?.body.is_some(),
            "original CIL {name}"
        );
        let a = std::iter::once(obj.clone())
            .chain(args.iter().cloned())
            .collect::<Vec<_>>();
        Ok(vm.invoke(h, &a)?)
    };
    let project = |vm: &mut Runtime| -> anyhow::Result<Mat4> {
        let out = call(vm, "get_projectionMatrix", &[])?.context("Camera projection")?;
        Ok(e.layouts.mat4(vm, &out)?)
    };
    let put = |vm: &mut Runtime, m: Mat4| -> anyhow::Result<()> {
        let value = e
            .layouts
            .make(vm, "UnityEngine.Matrix4x4", &m.to_cols_array())?;
        assert_eq!(call(vm, "set_projectionMatrix", &[value])?, None);
        Ok(())
    };
    let clip = |vm: &mut Runtime, p: Vec4| -> anyhow::Result<Mat4> {
        let value = e.layouts.make(vm, "UnityEngine.Vector4", &p.to_array())?;
        let out = call(vm, "CalculateObliqueMatrix", &[value])?.context("oblique result")?;
        Ok(e.layouts.mat4(vm, &out)?)
    };
    let matches =
        |a: Mat4, b: Mat4| assert!(a.abs_diff_eq(b, 3e-6), "{version}: {a:?} versus {b:?}");
    let point_on_near = |m: Mat4, point: Vec4| {
        let p = m * point;
        assert!((p.z / p.w + 1.0).abs() < 3e-6, "{point:?} -> {p:?}");
    };
    let reference = |mut m: Mat4, plane: Vec4, x: f32, y: f32| {
        let undo = m.inverse() * Vec4::new(x, y, 1.0, 1.0);
        let replacement = (2.0 / plane.dot(undo)) * plane - m.row(3);
        m.x_axis.z = replacement.x;
        m.y_axis.z = replacement.y;
        m.z_axis.z = replacement.z;
        m.w_axis.z = replacement.w;
        m
    };

    let p0 = project(&mut vm)?;
    let a = Vec4::new(0.25, 0.0, -1.0, -3.0);
    let b = Vec4::new(-0.1, 0.15, -1.0, -2.0);
    let first = clip(&mut vm, a)?;
    matches(first, reference(p0, a, 1.0, 0.0));
    point_on_near(first, Vec4::new(4.0, 0.0, -2.0, 1.0));
    matches(project(&mut vm)?, p0);
    put(&mut vm, first)?;
    let after_tilt = clip(&mut vm, b)?;
    matches(after_tilt, reference(p0, b, -1.0, 1.0));
    point_on_near(after_tilt, Vec4::new(4.0, 2.0, -2.1, 1.0));
    matches(project(&mut vm)?, first);

    // When no depth-row tilt exists, the original does preserve arbitrary
    // image-plane skew. A zero normal component must select corner coordinate
    // zero; selecting +1 instead changes the denominator on this matrix.
    let mut skew = p0;
    skew.x_axis.y = 0.31;
    skew.y_axis.x = -0.19;
    skew.z_axis.x = 0.23;
    put(&mut vm, skew)?;
    let zero = Vec4::new(0.0, 0.24, -1.0, -3.0);
    let expected = reference(skew, zero, 0.0, 1.0);
    assert!(!expected.abs_diff_eq(reference(skew, zero, 1.0, 1.0), 1e-5));
    matches(clip(&mut vm, zero)?, expected);
    matches(project(&mut vm)?, skew);

    assert_eq!(call(&mut vm, "ResetProjectionMatrix", &[])?, None);
    assert_eq!(call(&mut vm, "set_orthographic", &[Value::I32(1)])?, None);
    assert_eq!(
        call(&mut vm, "set_orthographicSize", &[Value::F32(6.0)])?,
        None
    );
    let ortho = project(&mut vm)?;
    let planar = clip(&mut vm, a)?;
    matches(planar, reference(ortho, a, 1.0, 0.0));
    put(&mut vm, planar)?;
    matches(clip(&mut vm, b)?, reference(ortho, b, -1.0, 1.0));
    matches(project(&mut vm)?, planar);

    println!(
        "{version}: exact oblique clip, zero sign, preserved skew, and perspective/orthographic repeat"
    );
    Ok(())
}
