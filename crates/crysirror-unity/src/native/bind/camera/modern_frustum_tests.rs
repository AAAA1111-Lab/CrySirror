// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
fn frustum_geometry_preserves_orthographic_depth_scaling_and_corner_order() -> anyhow::Result<()> {
    let subrect = [0.25, 0.25, 0.5, 0.5];
    let perspective = Mat4::perspective_rh_gl(std::f32::consts::FRAC_PI_2, 2.0, 1.0, 9.0);
    let correct = [
        Vec3::new(-4.0, -2.0, 4.0),
        Vec3::new(-4.0, 2.0, 4.0),
        Vec3::new(4.0, 2.0, 4.0),
        Vec3::new(4.0, -2.0, 4.0),
    ];
    for (actual, expected) in corners(perspective, subrect, 4.0)?.into_iter().zip(correct) {
        assert!(actual.abs_diff_eq(expected, 3e-6), "{actual:?}");
    }
    let orthographic = Mat4::orthographic_rh_gl(-4.0, 4.0, -2.0, 2.0, 1.0, 9.0);
    let scale = 4.0 / 8.8;
    let expected = Vec3::new(-2.0 * scale, -scale, 4.0);
    let actual = corners(orthographic, subrect, 4.0)?[0];
    assert!(actual.abs_diff_eq(expected, 3e-6), "{actual:?}");
    assert!(corners(Mat4::ZERO, subrect, 4.0).is_err());
    Ok(())
}

#[test]
#[ignore = "requires original recent Linux Mono Camera and managed array marshaller"]
fn original_frustum_corners_fill_only_the_verified_pinned_vectors() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for f in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(f).is_file() {
            vm.load_assembly(&fs::read(dir.join(f))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [1280, 720], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(C, CALL, 5, true));
    let e = session::empty_engine_for_target(&version, [1280, 720], Some(24));
    bind::install(&mut vm, &e);
    assert!(
        vm.has_any_binding(C, CALL, 5, true),
        "expected exact {version} binding"
    );
    let scene = e.world()?.new_scene("Frustum", "Frustum.unity", 0);
    e.world()?.active_scene = scene;
    let transform = bind::core::create_game_object(&e, &mut vm, None, "Frustum Camera", false)?;
    let ty = vm.find_type(core, C)?;
    let id = bind::core::add_component(&e, &mut vm, transform, &ty)?;
    let object = e.world()?.wrapper(id)?;
    let set_matrix = vm.find_method(core, C, "set_projectionMatrix", 1)?;
    let query = vm.find_method(core, C, "CalculateFrustumCorners", 4)?;
    let internal = vm.find_method(core, C, "CalculateFrustumCornersInternal", 4)?;
    assert!(vm.assembly(core)?.method(query.token)?.body.is_some());
    assert!(vm.assembly(core)?.method(internal.token)?.body.is_some());
    let vector = vm.find_type(core, VECTOR)?;
    let depth = 4.0;
    let subrect = e.layouts.make(&mut vm, RECT, &[0.25, 0.25, 0.5, 0.5])?;
    let sentinel = e.layouts.make(&mut vm, VECTOR, &[99.0, 98.0, 97.0])?;
    let array = Value::Object(vm.new_array(vector.clone(), vec![sentinel.clone(); 5])?);
    // Pinning checks also exercise the runtime host API separately from
    // the original managed conversions below. Preserve the typed array.
    let Value::Object(array_object) = array else {
        unreachable!()
    };
    let (pin, address) = vm.pin_gc_object(array_object)?;
    let address = address as usize;
    assert_eq!(
        vm.resolve_pinned_vector(address, &vector, 5, 12)?,
        array_object
    );
    assert!(vm.resolve_pinned_vector(address, &vector, 4, 12).is_err());
    assert!(
        vm.resolve_pinned_vector(address + 12, &vector, 4, 12)
            .is_err()
    );
    assert!(vm.resolve_pinned_vector(address, &vector, 5, 4).is_err());
    assert!(
        vm.resolve_pinned_vector(address, &vm.find_type(core, "UnityEngine.Vector2")?, 5, 12)
            .is_err()
    );
    vm.free_gc_handle(pin)?;
    assert!(vm.resolve_pinned_vector(address, &vector, 5, 12).is_err());
    let multidim = vm.new_md_array(vector.clone(), &[2, 2], vec![sentinel.clone(); 4])?;
    let (md_pin, md_address) = vm.pin_gc_object(multidim)?;
    assert!(
        vm.resolve_pinned_vector(md_address as usize, &vector, 4, 12)
            .is_err()
    );
    vm.free_gc_handle(md_pin)?;
    let native = vm.allocate_domain_storage(48, 4)?;
    assert!(vm.resolve_pinned_vector(native, &vector, 4, 12).is_err());
    vm.release_domain_storage(native)?;
    assert_eq!(vm.array_values(&array)?, vec![sentinel.clone(); 5]);

    let observe = |vm: &mut Runtime, projection: Mat4, x: f32, y: f32| -> anyhow::Result<()> {
        let input = e
            .layouts
            .make(vm, "UnityEngine.Matrix4x4", &projection.to_cols_array())?;
        vm.invoke(set_matrix.clone(), &[object.clone(), input])?;
        vm.invoke(
            query.clone(),
            &[
                object.clone(),
                subrect.clone(),
                Value::F32(depth),
                Value::I32(2),
                array.clone(),
            ],
        )?;
        let values = vm.array_values(&array)?;
        let corners = [
            Vec3::new(-x, -y, depth),
            Vec3::new(-x, y, depth),
            Vec3::new(x, y, depth),
            Vec3::new(x, -y, depth),
        ];
        for (actual, expected) in values[..4].iter().zip(corners) {
            let actual = e.layouts.vec3(vm, actual)?;
            assert!(
                actual.abs_diff_eq(expected, 4e-6),
                "{version}: {actual:?} ≠ {expected:?}"
            );
        }
        assert_eq!(values[4], sentinel);
        Ok(())
    };
    observe(
        &mut vm,
        Mat4::perspective_rh_gl(std::f32::consts::FRAC_PI_2, 2.0, 1.0, 9.0),
        4.0,
        2.0,
    )?;
    observe(
        &mut vm,
        Mat4::orthographic_rh_gl(-4.0, 4.0, -2.0, 2.0, 1.0, 9.0),
        8.0 / 8.8,
        4.0 / 8.8,
    )?;
    let saved = vm.array_values(&array)?;
    assert!(
        vm.invoke(
            query.clone(),
            &[
                object.clone(),
                subrect.clone(),
                Value::F32(depth),
                Value::I32(0),
                array.clone()
            ]
        )
        .is_err()
    );
    assert_eq!(vm.array_values(&array)?, saved);
    let short = Value::Object(vm.new_array(vector, vec![sentinel.clone(); 3])?);
    for invalid in [short.clone(), Value::Null] {
        assert!(
            vm.invoke(
                query.clone(),
                &[
                    object.clone(),
                    subrect.clone(),
                    Value::F32(depth),
                    Value::I32(2),
                    invalid
                ]
            )
            .is_err()
        );
    }
    assert_eq!(vm.array_values(&short)?, vec![sentinel; 3]);
    println!(
        "{version}: exact frustum order, projection depth, untouched tail and typed array negatives"
    );
    Ok(())
}
