// SPDX-License-Identifier: MPL-2.0
use super::emit;
use crate::{
    managed::{Fields, Value as Field},
    native::{bind, bind::props, lifecycle, session},
};
use anyhow::Context;
use crysirror_dotnet::clr::{Runtime, Value};
use crysirror_scene::projected_mesh::Part;
use glam::{Quat, Vec2, Vec3};
use std::{env, fs, path::PathBuf};

const OWNER: &str = "UnityEngine.SpriteRenderer";
const SCREEN: Vec2 = Vec2::new(320., 180.);
const RED: [f32; 4] = [1., 0., 0., 1.];
const BLUE: [f32; 4] = [0., 0., 1., 1.];

#[test]
#[ignore = "requires exact original Linux Mono SpriteRenderer metadata"]
fn original_sprite_flip_mirrors_the_cpu_quad_bounds_and_center_sort() -> anyhow::Result<()> {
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
    for axis in ["X", "Y"] {
        assert!(!vm.has_any_binding(OWNER, &format!("get_flip{axis}_Injected"), 1, true));
        assert!(!vm.has_any_binding(OWNER, &format!("set_flip{axis}_Injected"), 2, true));
    }
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Sprite Flip", "Flip.unity", 0);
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

    let mat_class = vm.find_type(asm, "UnityEngine.Material")?;
    let obj = vm.new_object(&mat_class)?;
    let mat =
        bind::material::new_asset(&e, &mut vm, obj, 21, "Sprites-Default", Fields::default())?;
    e.gfx()?.materials.insert(mat, Default::default());

    let spr = vm.find_type(asm, "UnityEngine.Sprite")?;
    let ren = vm.find_type(asm, OWNER)?;
    let spawn =
        |vm: &mut Runtime, name: &str, pivot: [f32; 2], tint: [f32; 4]| -> anyhow::Result<_> {
            let obj = vm.new_object(&spr)?;
            let sp = bind::material::new_asset(
                &e,
                vm,
                obj,
                213,
                name,
                Fields(vec![
                    ("m_Rect".into(), Field::Floats(vec![0., 0., 400., 100.])),
                    ("m_PixelsToUnits".into(), Field::Float(100.)),
                    ("m_Pivot".into(), Field::Floats(pivot.to_vec())),
                ]),
            )?;
            let sprite = e.world()?.wrapper(sp)?;
            let go = bind::core::create_game_object(&e, vm, None, name, false)?;
            let id = bind::core::add_component(&e, vm, go, &ren)?;
            props::set_object(&e, id, "m_Sprite", &sprite)?;
            props::update_fields(&e, id, |f| {
                props::set_field(f, "m_Color", Field::Floats(tint.to_vec()))
            })?;
            Ok((go, id, e.world()?.wrapper(id)?))
        };
    let (go, rid, actor) = spawn(&mut vm, "Off-pivot", [0.25, 0.25], RED)?;
    let tr = e.world()?.transform_of(go)?;
    let matrix = e.world()?.world_matrix(tr)?;
    let sx = vm.find_method(asm, OWNER, "set_flipX", 1)?;
    let sy = vm.find_method(asm, OWNER, "set_flipY", 1)?;
    let gx = vm.find_method(asm, OWNER, "get_flipX", 0)?;
    let gy = vm.find_method(asm, OWNER, "get_flipY", 0)?;
    for (name, arity, handle) in [
        ("set_flipX", 1, &sx),
        ("set_flipY", 1, &sy),
        ("get_flipX", 0, &gx),
        ("get_flipY", 0, &gy),
    ] {
        assert!(vm.assembly(asm)?.method(handle.token)?.body.is_some());
        assert!(!vm.has_any_binding(OWNER, name, arity, false));
    }

    let flip = |vm: &mut Runtime, x: bool, y: bool| -> anyhow::Result<()> {
        for (set, get, v) in [(&sx, &gx, x), (&sy, &gy, y)] {
            let boxed = Value::I32(i32::from(v));
            assert!(
                vm.invoke(set.clone(), &[actor.clone(), boxed.clone()])?
                    .is_none()
            );
            assert_eq!(
                vm.invoke(get.clone(), std::slice::from_ref(&actor))?,
                Some(boxed)
            );
        }
        Ok(())
    };
    let draw = |vm: &mut Runtime| -> anyhow::Result<Vec<Part>> {
        let mut groups = Vec::new();
        emit(&e, vm, SCREEN, &mut groups)?;
        Ok(groups
            .into_iter()
            .flat_map(|g| g.parts.into_iter().map(|p| p.part))
            .collect())
    };

    let baseline = draw(&mut vm)?.pop().context("texture-free Simple quad")?;
    assert_eq!(baseline.vertices.len(), 4);
    assert_eq!(baseline.indices.len(), 6);
    let (center, extent) = bind::renderer::world_bounds(&e, &mut vm, rid)?;
    assert_eq!(center, Vec3::new(1., 0.25, 0.));
    assert_eq!(extent.truncate(), Vec2::new(2., 0.5));

    for (x, y) in [(true, false), (false, true), (true, true), (false, false)] {
        flip(&mut vm, x, y)?;
        let (actual, after_extent) = bind::renderer::world_bounds(&e, &mut vm, rid)?;
        assert_eq!(
            actual,
            Vec3::new(
                if x { -center.x } else { center.x },
                if y { -center.y } else { center.y },
                0.
            )
        );
        assert_eq!(after_extent, extent);
        assert_eq!(
            e.world()?.world_matrix(tr)?,
            matrix,
            "flip changed the source transform"
        );
        let part = draw(&mut vm)?.pop().context("registered flip quad")?;
        assert_eq!(part.indices, baseline.indices, "quad winding changed");
        assert_eq!(part.vertices.len(), baseline.vertices.len());
        for previous in &baseline.vertices {
            let next = part
                .vertices
                .iter()
                .find(|v| v.uv == previous.uv)
                .context("matching UV corner")?;
            let mut expected = previous.position;
            if x {
                expected[0] = SCREEN.x - expected[0];
            }
            if y {
                expected[1] = SCREEN.y - expected[1];
            }
            assert!(
                next.position
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| (*a - b).abs() < 1e-4),
                "flip ({x},{y}) at UV {:?}: expected {expected:?}, actual {:?}",
                next.uv,
                next.position
            );
            assert_eq!(next.color, previous.color);
        }
    }

    // Asymmetric Simple bounds feed the actual orthographic center-sort
    // path. Tilting the off-center sprite creates a known depth delta.
    let (peer, _, _) = spawn(&mut vm, "Centered peer", [0.5, 0.5], BLUE)?;
    {
        let mut w = e.world()?;
        let t = w.transform_of(peer)?;
        w.set_local_position(t, Vec3::new(0., 0., 0.35))?;
        w.set_local_rotation(tr, Quat::from_rotation_y(-0.7))?;
    }
    let order = |vm: &mut Runtime| -> anyhow::Result<Vec<[f32; 4]>> {
        Ok(draw(vm)?.iter().map(|p| p.vertices[0].color).collect())
    };
    assert_eq!(order(&mut vm)?, [RED, BLUE]);
    flip(&mut vm, true, false)?;
    assert_eq!(order(&mut vm)?, [BLUE, RED]);
    flip(&mut vm, false, false)?;
    assert_eq!(order(&mut vm)?, [RED, BLUE]);

    let raw = vm.get_field(actor.as_object()?, "m_CachedPtr")?;
    let set = vm.find_method(asm, OWNER, "set_flipX_Injected", 2)?;
    assert!(
        vm.invoke(set.clone(), &[raw.clone(), Value::F32(1.)])
            .is_err()
    );
    lifecycle::destroy_now(&e, &mut vm, go)?;
    assert!(vm.invoke(set, &[raw, Value::I32(1)]).is_err());
    assert_eq!(order(&mut vm)?, [BLUE]);
    println!(
        "{version}: flipX/Y preserve UV-corner identity while reflecting Simple quad and world center; actual orthographic order changes and restores"
    );
    Ok(())
}
