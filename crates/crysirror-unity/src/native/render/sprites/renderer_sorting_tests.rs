// SPDX-License-Identifier: MPL-2.0
use super::emit;
use crate::{
    managed::{Fields, Value as Field},
    native::{bind, bind::props, lifecycle, session},
};
use anyhow::Context;
use crysirror_dotnet::clr::{Runtime, Value};
use glam::{Vec2, Vec3};
use std::{env, fs, path::PathBuf, sync::Arc};

const OWNER: &str = "UnityEngine.Renderer";
const BACK: i32 = 0xc000_00f2_u32 as i32;
const FRONT: i32 = 17;
const RED: [f32; 4] = [1., 0., 0., 1.];
const BLUE: [f32; 4] = [0., 0., 1., 1.];

#[test]
#[ignore = "requires exact official Linux Mono framework"]
fn original_renderer_sorting_drives_real_sprite_packets() -> anyhow::Result<()> {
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
    assert!(!vm.has_any_binding(OWNER, "get_sortingOrder_Injected", 1, true));
    let mut e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    let enabled_layer = version != "2023.2.22f1";
    // Same TagManager order that the draw path reads. The first unique ID
    // has its high bit set, so numeric IDs cannot be mistaken for layer ranks.
    Arc::get_mut(&mut e)
        .expect("unshared Engine")
        .sorting_layers = vec![
        ("Back".into(), BACK as u32),
        ("Default".into(), 0),
        ("Front".into(), FRONT as u32),
    ];
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, "get_sortingOrder_Injected", 1, true));
    assert_eq!(
        vm.has_any_binding(OWNER, "get_sortingLayerID_Injected", 1, true),
        enabled_layer
    );

    let scene = e.world()?.new_scene("Sorting", "Sorting.unity", 0);
    e.world()?.active_scene = scene;
    let camera_go = bind::core::create_game_object(&e, &mut vm, None, "Camera", false)?;
    let camera_ty = vm.find_type(asm, "UnityEngine.Camera")?;
    let camera = bind::core::add_component(&e, &mut vm, camera_go, &camera_ty)?;
    {
        let mut w = e.world()?;
        let tr = w.transform_of(camera_go)?;
        w.set_local_position(tr, Vec3::new(0., 0., -10.))?;
    }
    props::update_fields(&e, camera, |f| {
        props::set_field(f, "orthographic", Field::Bool(true));
        props::set_field(f, "orthographic size", Field::Float(4.));
    })?;

    // A valid authored Sprite/Material pair. No GPU or proprietary bytes.
    let material_class = vm.find_type(asm, "UnityEngine.Material")?;
    let material = vm.new_object(&material_class)?;
    let material_id = bind::material::new_asset(
        &e,
        &mut vm,
        material,
        21,
        "Sprites-Default",
        Fields::default(),
    )?;
    e.gfx()?.materials.insert(material_id, Default::default());
    let sprite_ty = vm.find_type(asm, "UnityEngine.Sprite")?;
    let sprite = vm.new_object(&sprite_ty)?;
    let sprite_id = bind::material::new_asset(
        &e,
        &mut vm,
        sprite,
        213,
        "Order Witness",
        Fields(vec![
            ("m_Rect".into(), Field::Floats(vec![0., 0., 30., 30.])),
            ("m_PixelsToUnits".into(), Field::Float(30.)),
        ]),
    )?;
    let sprite = e.world()?.wrapper(sprite_id)?;
    let sr = vm.find_type(asm, "UnityEngine.SpriteRenderer")?;
    let make = |vm: &mut Runtime, name: &str, color: [f32; 4]| -> anyhow::Result<(i32, Value)> {
        let go = bind::core::create_game_object(&e, vm, None, name, false)?;
        let id = bind::core::add_component(&e, vm, go, &sr)?;
        props::set_object(&e, id, "m_Sprite", &sprite)?;
        props::update_fields(&e, id, |f| {
            props::set_field(f, "m_Color", Field::Floats(color.to_vec()));
        })?;
        Ok((go, e.world()?.wrapper(id)?))
    };
    let (_, a) = make(&mut vm, "A", RED)?;
    let (b_go, b) = make(&mut vm, "B", BLUE)?;

    let get_order = vm.find_method(asm, OWNER, "get_sortingOrder", 0)?;
    let set_order = vm.find_method(asm, OWNER, "set_sortingOrder", 1)?;
    let raw_get = vm.find_method(asm, OWNER, "get_sortingOrder_Injected", 1)?;
    for h in [&get_order, &set_order] {
        assert!(vm.assembly(asm)?.method(h.token)?.body.is_some());
    }
    assert_eq!(
        vm.invoke(get_order.clone(), &[a.clone()])?,
        Some(Value::I32(0))
    );
    let draw = |vm: &mut Runtime, expected: &[[f32; 4]]| -> anyhow::Result<()> {
        let mut groups = Vec::new();
        emit(&e, vm, Vec2::new(320., 180.), &mut groups)?;
        let parts: Vec<_> = groups.iter().flat_map(|g| &g.parts).collect();
        assert_eq!(parts.len(), expected.len());
        for (p, color) in parts.into_iter().zip(expected) {
            assert!(!p.part.indices.is_empty());
            assert!(p.part.vertices.iter().all(|v| v.color == *color));
        }
        Ok(())
    };

    vm.invoke(set_order.clone(), &[a.clone(), Value::I32(-7)])?;
    vm.invoke(set_order.clone(), &[b.clone(), Value::I32(9)])?;
    draw(&mut vm, &[RED, BLUE])?;
    vm.invoke(set_order.clone(), &[a.clone(), Value::I32(3)])?;
    vm.invoke(set_order.clone(), &[b.clone(), Value::I32(65535)])?;
    assert_eq!(
        vm.invoke(get_order.clone(), &[b.clone()])?,
        Some(Value::I32(-1))
    );
    draw(&mut vm, &[BLUE, RED])?;
    vm.invoke(set_order.clone(), &[a.clone(), Value::I32(32768)])?;
    assert_eq!(
        vm.invoke(get_order.clone(), &[a.clone()])?,
        Some(Value::I32(-32768))
    );
    draw(&mut vm, &[RED, BLUE])?;

    if enabled_layer {
        let get = vm.find_method(asm, OWNER, "get_sortingLayerID", 0)?;
        let set = vm.find_method(asm, OWNER, "set_sortingLayerID", 1)?;
        assert!(vm.assembly(asm)?.method(set.token)?.body.is_some());
        vm.invoke(set.clone(), &[a.clone(), Value::I32(FRONT)])?;
        vm.invoke(set.clone(), &[b.clone(), Value::I32(BACK)])?;
        assert_eq!(
            vm.invoke(get.clone(), &[b.clone()])?,
            Some(Value::I32(BACK))
        );
        draw(&mut vm, &[BLUE, RED])?;
        vm.invoke(set.clone(), &[b.clone(), Value::I32(FRONT)])?;
        draw(&mut vm, &[RED, BLUE])?;
        // Index 1 is Default in this TagManager, but is not a unique ID.
        vm.invoke(set.clone(), &[b.clone(), Value::I32(1)])?;
        assert_eq!(
            vm.invoke(get.clone(), &[b.clone()])?,
            Some(Value::I32(FRONT))
        );
        assert!(
            e.log
                .lock()
                .unwrap()
                .iter()
                .any(|x| x.contains("Invalid layer id. Please use the unique id of the layer"))
        );
        draw(&mut vm, &[RED, BLUE])?;
        vm.invoke(set, &[b.clone(), Value::I32(0)])?;
        assert_eq!(vm.invoke(get, &[b.clone()])?, Some(Value::I32(0)));
        draw(&mut vm, &[BLUE, RED])?;
    }

    let non_renderer = e.world()?.wrapper(b_go)?;
    let invalid = vm.get_field(non_renderer.as_object()?, "m_CachedPtr")?;
    assert!(vm.invoke(raw_get.clone(), &[invalid]).is_err());
    let dead = vm.get_field(b.as_object()?, "m_CachedPtr")?;
    lifecycle::destroy_now(&e, &mut vm, b_go)?;
    assert!(vm.invoke(raw_get, &[dead]).is_err());
    draw(&mut vm, &[RED])?;
    println!(
        "{version}: exact Renderer order CIL reorders live projected sprite packets; typed layer-ID route: {enabled_layer}"
    );
    Ok(())
}
