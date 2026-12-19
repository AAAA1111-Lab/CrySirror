// SPDX-License-Identifier: MPL-2.0
use super::emit;
use crate::{
    managed::{Fields, Value as Field},
    native::{bind, bind::props, lifecycle, session},
};
use anyhow::Context;
use crysirror_dotnet::clr::{Runtime, Value};
use glam::{Quat, Vec2, Vec3};
use std::{env, fs, path::PathBuf};

const OWNER: &str = "UnityEngine.SpriteRenderer";
const GET: &str = "get_spriteSortPoint_Injected";
const RED: [f32; 4] = [1., 0., 0., 1.];
const BLUE: [f32; 4] = [0., 0., 1., 1.];

#[test]
#[ignore = "requires exact original Linux Mono SpriteRenderer metadata"]
fn original_sprite_sort_point_reorders_actual_projected_packets() -> anyhow::Result<()> {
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
    assert!(!vm.has_any_binding(OWNER, GET, 1, true));
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, GET, 1, true));
    assert!(vm.has_any_binding(OWNER, "set_spriteSortPoint_Injected", 2, true));

    let scene = e.world()?.new_scene("Sprite Sort", "Sort.unity", 0);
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

    // The empty test engine has no asset directory. Seed the same
    // owned CPU Sprites-Default material used by renderer_sorting_tests
    // so AddComponent does not search original shader resources.
    let material_class = vm.find_type(asm, "UnityEngine.Material")?;
    let material = vm.new_object(&material_class)?;
    let material_id = bind::material::new_asset(
        &e, &mut vm, material, 21, "Sprites-Default", Fields::default()
    )?;
    e.gfx()?.materials.insert(material_id, Default::default());

    let sprite_class = vm.find_type(asm, "UnityEngine.Sprite")?;
    let actor = vm.find_type(asm, OWNER)?;
    let spawn = |vm: &mut Runtime,
                 name,
                 pivot_x,
                 color: [f32; 4],
                 z,
                 rotation|
     -> anyhow::Result<(i32, Value)> {
        let sprite = vm.new_object(&sprite_class)?;
        let id = bind::material::new_asset(
            &e,
            vm,
            sprite,
            213,
            name,
            Fields(vec![
                // Use the adapter's existing standard 100 pixels per unit.
                // A 400-pixel-wide sprite has the intended four world units.
                ("m_Rect".into(), Field::Floats(vec![0., 0., 400., 100.])),
                ("m_PixelsToUnits".into(), Field::Float(100.)),
                ("m_Pivot".into(), Field::Floats(vec![pivot_x, 0.5])),
            ]),
        )?;
        let sprite = e.world()?.wrapper(id)?;
        let go = bind::core::create_game_object(&e, vm, None, name, false)?;
        let rend = bind::core::add_component(&e, vm, go, &actor)?;
        props::set_object(&e, rend, "m_Sprite", &sprite)?;
        props::update_fields(&e, rend, |f| {
            props::set_field(f, "m_Color", Field::Floats(color.to_vec()))
        })?;
        let mut world = e.world()?;
        let tr = world.transform_of(go)?;
        world.set_local_position(tr, Vec3::new(0., 0., z))?;
        world.set_local_rotation(tr, Quat::from_rotation_y(rotation))?;
        Ok((go, world.wrapper(rend)?))
    };
    let (a_go, a) = spawn(&mut vm, "Offset, tilted", 0., RED, 0., -0.7)?;
    let (_, b) = spawn(&mut vm, "Centered", 0.5, BLUE, 0.6, 0.)?;

    let set = vm.find_method(asm, OWNER, "set_spriteSortPoint", 1)?;
    let get = vm.find_method(asm, OWNER, "get_spriteSortPoint", 0)?;
    assert!(vm.assembly(asm)?.method(set.token)?.body.is_some());
    assert!(vm.assembly(asm)?.method(get.token)?.body.is_some());

    type Geometry = (Vec<[f32; 4]>, Vec<u32>);
    let draw = |vm: &mut Runtime, expected: &[[f32; 4]]| -> anyhow::Result<Vec<Geometry>> {
        let mut groups = Vec::new();
        emit(&e, vm, Vec2::new(320., 180.), &mut groups)?;
        let parts: Vec<_> = groups.iter().flat_map(|group| &group.parts).collect();
        assert_eq!(parts.len(), expected.len());
        let mut geometry = Vec::new();
        for (part, color) in parts.into_iter().zip(expected) {
            assert!(!part.part.indices.is_empty() && !part.part.vertices.is_empty());
            let actual = part.part.vertices.iter().map(|v| v.color).collect::<Vec<_>>();
            assert!(
                actual.iter().all(|v| v == color),
                "packet {:?}: expected {color:?}, actual {actual:?}",
                part.label,
            );
            geometry.push((
                part.part.vertices.iter().map(|v| v.position).collect(),
                part.part.indices.clone(),
            ));
        }
        Ok(geometry)
    };
    assert_eq!(vm.invoke(get.clone(), &[a.clone()])?, Some(Value::I32(0)));
    let (aid, bid) = {
        let w = e.world()?;
        (w.id(&a)?, w.id(&b)?)
    };
    let av = bind::renderer::world_bounds(&e, &mut vm, aid)?.0;
    let bv = bind::renderer::world_bounds(&e, &mut vm, bid)?.0;
    let camera_view = bind::camera::view(&e, camera)?;
    let depth = |p: Vec3| -(camera_view.world_to_camera * p.extend(1.0)).z;
    assert!(
        depth(av) > depth(bv),
        "the offset center must be farther than its peer: {av:?}, {bv:?}, {} vs {}",
        depth(av),
        depth(bv),
    );
    let before = draw(&mut vm, &[RED, BLUE])?;
    vm.invoke(set.clone(), &[a.clone(), Value::I32(1)])?;
    assert_eq!(vm.invoke(get.clone(), &[a.clone()])?, Some(Value::I32(1)));
    assert_eq!(vm.invoke(get.clone(), &[b.clone()])?, Some(Value::I32(0)));
    let mut after = draw(&mut vm, &[BLUE, RED])?;
    after.reverse();
    assert_eq!(
        before, after,
        "sort point should not change draw vertices or indices"
    );
    // The original native setter stores the entire field. Only exactly 1
    // selects the pivot in the original sorting consumer.
    vm.invoke(set, &[a.clone(), Value::I32(-7)])?;
    assert_eq!(vm.invoke(get, &[a.clone()])?, Some(Value::I32(-7)));
    assert_eq!(before, draw(&mut vm, &[RED, BLUE])?);
    // Perspective and custom sorting remain on the previous route.
    props::update_fields(&e, camera, |f| {
        props::set_field(f, "orthographic", Field::Bool(false))
    })?;
    draw(&mut vm, &[BLUE, RED])?;
    props::update_fields(&e, camera, |f| {
        props::set_field(f, "orthographic", Field::Bool(true))
    })?;
    assert_eq!(before, draw(&mut vm, &[RED, BLUE])?);
    props::update_fields(&e, camera, |f| {
        props::set_field(f, "crysirror.transparencySortMode", Field::Int(3))
    })?;
    draw(&mut vm, &[BLUE, RED])?;
    props::update_fields(&e, camera, |f| {
        props::set_field(f, "crysirror.transparencySortMode", Field::Int(0))
    })?;
    assert_eq!(before, draw(&mut vm, &[RED, BLUE])?);

    let getter = vm.find_method(asm, OWNER, GET, 1)?;
    let other = e.world()?.wrapper(camera)?;
    let bad = vm.get_field(other.as_object()?, "m_CachedPtr")?;
    let raw = vm.get_field(a.as_object()?, "m_CachedPtr")?;
    assert!(vm.invoke(getter.clone(), &[bad]).is_err());
    lifecycle::destroy_now(&e, &mut vm, a_go)?;
    assert!(vm.invoke(getter, &[raw]).is_err());
    draw(&mut vm, &[BLUE])?;
    println!(
        "{version}: original SpriteRenderer Center/Pivot toggles reorder two real CPU-projected sprite packets without changing geometry"
    );
    Ok(())
}
