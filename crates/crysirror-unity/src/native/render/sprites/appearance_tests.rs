// SPDX-License-Identifier: MPL-2.0
use super::emit;
use crate::{
    managed::{Fields, Value as Field},
    native::{bind, bind::props, lifecycle, session},
};
use anyhow::Context;
use crysirror_dotnet::clr::Runtime;
use glam::{Vec2, Vec3};
use std::{env, fs, path::PathBuf};

const OWNER: &str = "UnityEngine.SpriteRenderer";
const COLOR: &str = "UnityEngine.Color";
const GET: &str = "get_color_Injected";
const SET: &str = "set_color_Injected";

#[test]
#[ignore = "requires exact original Linux Mono SpriteRenderer metadata"]
fn original_sprite_renderer_tint_reaches_projected_draw_parts() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let f = dir.join(name);
        if f.is_file() {
            vm.load_assembly(&fs::read(f)?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [320, 180], Some(19));
    bind::install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(OWNER, GET, 2, true));
    assert!(!vm.has_any_binding(OWNER, SET, 2, true));
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, GET, 2, true));
    assert!(vm.has_any_binding(OWNER, SET, 2, true));
    assert!(!vm.has_any_binding(OWNER, "get_color", 0, false));
    assert!(!vm.has_any_binding(OWNER, "set_color", 1, false));

    let scene = e.world()?.new_scene("Sprite Tint", "Tint.unity", 0);
    e.world()?.active_scene = scene;
    let camera_go = bind::core::create_game_object(&e, &mut vm, None, "Camera", false)?;
    let camera_class = vm.find_type(asm, "UnityEngine.Camera")?;
    let camera = bind::core::add_component(&e, &mut vm, camera_go, &camera_class)?;
    {
        let mut w = e.world()?;
        let tr = w.transform_of(camera_go)?;
        w.set_local_position(tr, Vec3::new(0., 0., -10.))?;
    }
    props::update_fields(&e, camera, |f| {
        props::set_field(f, "orthographic", Field::Bool(true));
        props::set_field(f, "orthographic size", Field::Float(4.));
    })?;

    // Seed the normal renderer-owned default material without a stock shader
    // search in this intentionally empty test asset universe.
    let material_class = vm.find_type(asm, "UnityEngine.Material")?;
    let wrapper = vm.new_object(&material_class)?;
    let id = bind::material::new_asset(
        &e,
        &mut vm,
        wrapper,
        21,
        "Sprites-Default",
        Fields::default(),
    )?;
    e.gfx()?.materials.insert(id, Default::default());
    let sprite_class = vm.find_type(asm, "UnityEngine.Sprite")?;
    let wrapper = vm.new_object(&sprite_class)?;
    let sprite = bind::material::new_asset(
        &e,
        &mut vm,
        wrapper,
        213,
        "Sprite",
        Fields(vec![
            ("m_Rect".into(), Field::Floats(vec![0., 0., 100., 100.])),
            ("m_PixelsToUnits".into(), Field::Float(100.)),
        ]),
    )?;
    let sprite = e.world()?.wrapper(sprite)?;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Sprite", false)?;
    let renderer_class = vm.find_type(asm, OWNER)?;
    let renderer = bind::core::add_component(&e, &mut vm, go, &renderer_class)?;
    props::set_object(&e, renderer, "m_Sprite", &sprite)?;
    let actor = e.world()?.wrapper(renderer)?;
    let get = vm.find_method(asm, OWNER, "get_color", 0)?;
    let set = vm.find_method(asm, OWNER, "set_color", 1)?;
    assert!(vm.assembly(asm)?.method(get.token)?.body.is_some());
    assert!(vm.assembly(asm)?.method(set.token)?.body.is_some());

    let read = |vm: &mut Runtime| -> anyhow::Result<[f32; 4]> {
        let value = vm
            .invoke(get.clone(), std::slice::from_ref(&actor))?
            .context("original Color wrapper returned no value")?;
        Ok(e.layouts.color(vm, &value)?)
    };
    let write = |vm: &mut Runtime, rgba: [f32; 4]| -> anyhow::Result<()> {
        let value = e.layouts.make(vm, COLOR, &rgba)?;
        assert!(vm.invoke(set.clone(), &[actor.clone(), value])?.is_none());
        assert_eq!(read(vm)?.map(f32::to_bits), rgba.map(f32::to_bits));
        Ok(())
    };
    type Geometry = (Vec<[f32; 4]>, Vec<u32>);
    let draw = |vm: &mut Runtime, rgba: Option<[f32; 4]>| -> anyhow::Result<Option<Geometry>> {
        let mut groups = Vec::new();
        emit(&e, vm, Vec2::new(320., 180.), &mut groups)?;
        let parts: Vec<_> = groups.iter().flat_map(|g| &g.parts).collect();
        let Some(rgba) = rgba else {
            assert!(parts.is_empty(), "zero alpha must suppress this CPU packet");
            return Ok(None);
        };
        let [p] = parts.as_slice() else {
            anyhow::bail!("expected one sprite packet")
        };
        assert!(!p.part.vertices.is_empty() && !p.part.indices.is_empty());
        assert!(p.part.vertices.iter().all(|v| v.color == rgba));
        Ok(Some((
            p.part.vertices.iter().map(|v| v.position).collect(),
            p.part.indices.clone(),
        )))
    };
    assert_eq!(read(&mut vm)?, [1.; 4]);
    let default_geometry = draw(&mut vm, Some([1.; 4]))?;
    let tint = [1.5, 0.125, 0.5, 0.625];
    write(&mut vm, tint)?;
    assert_eq!(draw(&mut vm, Some(tint))?, default_geometry);
    let second = [-0.25, 0.75, 0.25, 0.25];
    write(&mut vm, second)?;
    assert_eq!(draw(&mut vm, Some(second))?, default_geometry);
    write(&mut vm, [-0.0, 0.5, 0.25, 0.0])?;
    assert_eq!(draw(&mut vm, None)?, None);

    let native_get = vm.find_method(asm, OWNER, GET, 2)?;
    let raw = vm.get_field(actor.as_object()?, "m_CachedPtr")?;
    let color = e.layouts.make(&mut vm, COLOR, &[0.; 4])?;
    assert!(
        vm.invoke(native_get, &[raw, color]).is_err(),
        "a by-value Color is not an out slot"
    );
    lifecycle::destroy_now(&e, &mut vm, go)?;
    assert!(
        read(&mut vm).is_err(),
        "retired receiver must not read a tint"
    );
    println!(
        "{version}: original SpriteRenderer RGBA reaches actual CPU draw packets without changing geometry"
    );
    Ok(())
}
