// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use glam::Vec3;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "uses exact original Linux Mono CoreModule from Unity 2023 / 6"]
fn original_camera_surface_uses_clipped_target_and_independent_aspect() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for f in ["mscorlib.dll", "netstandard.dll"] {
        if dir.join(f).is_file() {
            vm.load_assembly(&fs::read(dir.join(f))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let denied = session::empty_engine_for_target(&version, [100, 80], Some(19));
    install(&mut vm, &denied);
    assert!(!vm.has_any_binding(C, "get_aspect_Injected", 1, true));
    assert!(!denied.gfx()?.cameras.exact_surface_geometry);
    let e = session::empty_engine_for_target(&version, [100, 80], Some(24));
    bind::install(&mut vm, &e);
    assert!(e.gfx()?.cameras.exact_surface_geometry);
    let scene = e
        .world()?
        .new_scene("Camera Surface", "CameraSurface.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Viewport Camera", false)?;
    let other = bind::core::create_game_object(&e, &mut vm, None, "Other Camera", false)?;
    let camera = vm.find_type(core, C)?;
    let id = bind::core::add_component(&e, &mut vm, go, &camera)?;
    let other = bind::core::add_component(&e, &mut vm, other, &camera)?;
    let object = e.world()?.wrapper(id)?;
    let call = |vm: &mut Runtime, key: &str, args: &[Value]| -> anyhow::Result<Option<Value>> {
        let orig = vm.find_method(core, C, key, args.len())?;
        assert!(
            vm.assembly(core)?.method(orig.token)?.body.is_some(),
            "{key}"
        );
        let a = std::iter::once(object.clone())
            .chain(args.iter().cloned())
            .collect::<Vec<_>>();
        Ok(vm.invoke(orig, &a)?)
    };
    let aspect = |vm: &mut Runtime, wanted: f32| -> anyhow::Result<()> {
        let got = call(vm, "get_aspect", &[])?.context("Camera aspect")?;
        let Value::F32(a) = got else {
            anyhow::bail!("not a Single: {got:?}")
        };
        assert!((wanted - a).abs() < 1e-5, "{version}: {a} != {wanted}");
        let proj = call(vm, "get_projectionMatrix", &[])?.context("Camera projection")?;
        let mat = e.layouts.mat4(vm, &proj)?;
        assert!((mat.y_axis.y / mat.x_axis.x - wanted).abs() < 1e-5);
        Ok(())
    };
    let rect = |vm: &mut Runtime, which: &str| -> anyhow::Result<[f32; 4]> {
        let out = call(vm, &format!("get_{which}"), &[])?.context(which.to_owned())?;
        Ok(e.layouts.rect(vm, &out)?)
    };
    let set_rect = |vm: &mut Runtime, which: &str, vals: [f32; 4]| -> anyhow::Result<()> {
        let r = e.layouts.new_rect(vm, vals)?;
        assert_eq!(call(vm, &format!("set_{which}"), &[r])?, None);
        Ok(())
    };
    let near_rect = |a: [f32; 4], b: [f32; 4]| {
        assert!(
            a.into_iter().zip(b).all(|(l, r)| (l - r).abs() < 2e-4),
            "{a:?} != {b:?}"
        );
    };
    let size = |vm: &mut Runtime, w: i32, h: i32| -> anyhow::Result<()> {
        assert_eq!(call(vm, "get_pixelWidth", &[])?, Some(Value::I32(w)));
        assert_eq!(call(vm, "get_pixelHeight", &[])?, Some(Value::I32(h)));
        Ok(())
    };

    aspect(&mut vm, 1.25)?;
    set_rect(&mut vm, "rect", [-0.25, 0.25, 0.75, 1.0])?;
    near_rect(rect(&mut vm, "pixelRect")?, [0.0, 20.0, 50.0, 60.0]);
    near_rect(rect(&mut vm, "rect")?, [-0.25, 0.25, 0.75, 1.0]);
    aspect(&mut vm, 5.0 / 6.0)?;
    size(&mut vm, 50, 60)?;
    let world_point = e.layouts.new_vec3(&mut vm, Vec3::new(0.0, 0.0, 5.0))?;
    let p = call(&mut vm, "WorldToScreenPoint", &[world_point])?.context("visible point")?;
    assert_eq!(e.layouts.vec3(&mut vm, &p)?, Vec3::new(25.0, 50.0, 5.0));
    // A fractional origin distinguishes endpoint rounding from rounding size.
    set_rect(&mut vm, "pixelRect", [10.26, 16.26, 30.26, 25.26])?;
    near_rect(rect(&mut vm, "pixelRect")?, [10.26, 16.26, 30.26, 25.26]);
    size(&mut vm, 31, 26)?;
    aspect(&mut vm, 30.26 / 25.26)?;
    let second = super::super::view(&e, other)?;
    assert_eq!(second.pixel, [0.0, 0.0, 100.0, 80.0]);

    assert_eq!(call(&mut vm, "set_aspect", &[Value::F32(2.0)])?, None);
    set_rect(&mut vm, "rect", [0.25, 0.25, 0.5, 0.5])?;
    aspect(&mut vm, 2.0)?;
    let target_type = vm.find_type(core, RT)?;
    let rt = vm.new_object(&target_type)?;
    let target = bind::material::new_asset(
        &e,
        &mut vm,
        rt,
        CLASS_RENDER_TEXTURE,
        "Indexed Target",
        bind::rendertexture::defaults(64, 16),
    )?;
    assert_eq!(call(&mut vm, "get_targetTexture", &[])?, Some(Value::Null));
    assert_eq!(
        call(&mut vm, "set_targetTexture", &[Value::Object(rt)])?,
        None
    );
    assert_eq!(
        call(&mut vm, "get_targetTexture", &[])?,
        Some(Value::Object(rt))
    );
    near_rect(rect(&mut vm, "pixelRect")?, [16.0, 4.0, 32.0, 8.0]);
    size(&mut vm, 32, 8)?;
    aspect(&mut vm, 2.0)?;
    assert_eq!(call(&mut vm, "ResetAspect", &[])?, None);
    aspect(&mut vm, 4.0)?;
    set_rect(&mut vm, "pixelRect", [8.0, 2.0, 16.0, 8.0])?;
    near_rect(rect(&mut vm, "rect")?, [0.125, 0.125, 0.25, 0.5]);
    near_rect(rect(&mut vm, "pixelRect")?, [8.0, 2.0, 16.0, 8.0]);
    aspect(&mut vm, 2.0)?;
    let framed = super::super::view_on_render_texture(&e, id, [64, 16])?;
    assert_eq!(framed.pixel, [8.0, 2.0, 16.0, 8.0]);
    assert!((framed.projection.y_axis.y / framed.projection.x_axis.x - 2.0).abs() < 1e-6);
    // Exercise the production software render-target pass with the same
    // object and verify its full-surface clear, including outside the rect.
    let color = e
        .layouts
        .make(&mut vm, "UnityEngine.Color", &[0.25, 0.75, 0.5, 1.0])?;
    assert_eq!(call(&mut vm, "set_backgroundColor", &[color])?, None);
    props::update_fields(&e, id, |f| {
        props::set_field(f, "m_ClearFlags", managed::Value::Int(2))
    })?;
    super::super::render_target(&e, &mut vm, id)?;
    {
        let gfx = e.gfx()?;
        let image = &gfx.textures[&target];
        assert_eq!((image.width, image.height), (64, 16));
        assert_eq!(&image.rgba[..4], &[64, 191, 128, 255]);
        assert!(image.rgba.chunks_exact(4).all(|p| p == &image.rgba[..4]));
        assert_eq!(gfx.active_render_texture, None);
    }

    let false_rt = vm.find_method(core, C, "set_targetTexture_Injected", 2)?;
    assert!(
        vm.invoke(
            false_rt,
            &[
                Value::NativeInt(id as isize),
                Value::NativeInt(other as isize)
            ]
        )
        .is_err()
    );
    assert_eq!(
        call(&mut vm, "get_targetTexture", &[])?,
        Some(Value::Object(rt))
    );
    assert_eq!(call(&mut vm, "set_targetTexture", &[Value::Null])?, None);
    assert_eq!(call(&mut vm, "get_targetTexture", &[])?, Some(Value::Null));
    near_rect(rect(&mut vm, "pixelRect")?, [12.5, 10.0, 25.0, 40.0]);
    aspect(&mut vm, 0.625)?;
    set_rect(&mut vm, "rect", [0.0, 0.5, 1.0, 0.0])?;
    size(&mut vm, 100, 0)?;
    aspect(&mut vm, 1.0)?;
    println!(
        "{version}: exact clipped Camera surface, endpoint pixel rounding, RenderTexture owner/pass and independent aspect"
    );
    Ok(())
}
