// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session::empty_engine_for_target};
use anyhow::{Context, Result};
use crysirror_dotnet::clr::TypeHandle;
use std::{fs, path::PathBuf};

const RT: &str = "UnityEngine.RenderSettings";
const LT: &str = "UnityEngine.Light";
const GL: &str = "UnityEngine.GL";
const SHADER: &str = "UnityEngine.Shader";

fn f(v: f32) -> String {
    if v == 0. {
        return "0".to_owned();
    }
    format!("{v:.6}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn format_vector(v: Vec4) -> String {
    v.to_array().map(f).join(",")
}

fn load_scene(vm: &mut Runtime, version: &str, m: usize, e: &Engine) -> Result<[Value; 3]> {
    let mat = e
        .layouts
        .make(vm, "UnityEngine.Color", &[0.2, 0.4, 0.6, 1.])?;
    vm.invoke_static(m, RT, "set_ambientLight", &[mat])?;
    let light_ty = vm.find_type(m, LT)?;
    let mut make = |typ, position: Vec3, intensity, cr: [f32; 4]| -> Result<Value> {
        let go = bind::core::create_game_object(e, vm, None, "VertexLight", false)?;
        let tr = e.world()?.transform_of(go)?;
        e.world()?.set_world_position(tr, position)?;
        let id = bind::core::add_component(e, vm, go, &light_ty)?;
        let l = e.world()?.wrapper(id)?;
        let color = e.layouts.make(vm, "UnityEngine.Color", &cr)?;
        for (api, v) in [
            ("set_type", Value::I32(typ)),
            ("set_range", Value::F32(10.)),
            ("set_spotAngle", Value::F32(60.)),
            ("set_intensity", Value::F32(intensity)),
            ("set_color", color),
        ] {
            let setter = vm.find_method(m, LT, api, 1)?;
            vm.invoke(setter, &[l.clone(), v])?;
        }
        Ok(l)
    };
    let lights = [
        make(2, Vec3::new(1., 2., 3.), 1.5, [0., 1., 0., 1.])?,
        make(1, Vec3::new(4., 5., 6.), 2., [1., 0., 0., 1.])?,
        make(0, Vec3::new(8., 9., 10.), 0.5, [0., 0., 1., 1.])?,
    ];
    assert!(matches!(version, "5.6.2f1" | "5.6.7f1"));
    Ok(lights)
}

fn verify(version: &str) -> Result<()> {
    let managed =
        PathBuf::from(std::env::var_os("UNITY_LEGACY_DATA").context("legacy Player Data")?)
            .join("Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(managed.join("mscorlib.dll"))?)?;
    let m = vm.load_assembly(&fs::read(managed.join("UnityEngine.dll"))?)?;
    let e = empty_engine_for_target(version, [320, 180], Some(19));
    e.settings()?.quality.color_space = 1;
    bind::install(&mut vm, &e);
    let inputs = load_scene(&mut vm, version, m, &e)?;
    let ty = vm.find_type(m, LT)?;
    let shader = vm.find_type(m, SHADER)?;
    let name = [TypeHandle::builtin(14)];
    let vector = vm.find_method_by_signature(&shader, "GetGlobalVector", &name)?;
    let array = vm.find_method_by_signature(&shader, "GetGlobalVectorArray", &name)?;
    let setter = vm.find_method(m, "UnityEngine.Graphics", "SetupVertexLights", 1)?;
    let bounds = |vm: &mut Runtime, slots: &[Value], translation: Vec3| -> Result<()> {
        let world = Mat4::from_translation(translation);
        let mat = e
            .layouts
            .make(vm, "UnityEngine.Matrix4x4", &world.to_cols_array())?;
        vm.invoke_static(m, GL, "set_modelview", &[mat])?;
        let data = Value::Object(vm.new_array(ty.clone(), slots.to_vec())?);
        vm.invoke(setter.clone(), &[data])?;
        Ok(())
    };
    let uniform = |vm: &mut Runtime, property: &str| -> Result<Vec4> {
        let s = Value::Object(vm.string(property)?);
        let v = vm.invoke(vector.clone(), &[s])?.context("shader vector")?;
        Ok(e.layouts.vec4(vm, &v)?)
    };
    let snap = |vm: &mut Runtime, key: &str, expected: [[Vec4; 4]; 4], amb: Vec4| -> Result<()> {
        for (i, name) in [POSITION, COLOR, ATTEN, SPOT].into_iter().enumerate() {
            let k = Value::Object(vm.string(name)?);
            assert!(
                vm.invoke(array.clone(), &[k])?.is_some_and(|v| v.is_null()),
                "{name} array"
            );
            let mut s = String::from("null");
            for (j, slot) in [0, 1, 2, 7].into_iter().enumerate() {
                let v = uniform(vm, &format!("{name}{slot}"))?;
                assert!(
                    (v - expected[i][j]).abs().max_element() < 0.00003,
                    "{key} {name}{slot}: {v:?} != {:?}",
                    expected[i][j]
                );
                s.push_str(&format!(";{slot}={}", format_vector(v)));
            }
            println!("CRYSVL56:{key}.{name}={s}");
        }
        let a = uniform(vm, AMBIENT)?;
        assert!((a - amb).abs().max_element() < 0.00003, "{a:?} != {amb:?}");
        println!("CRYSVL56:{key}.ambient={}", format_vector(a));
        let p = uniform(vm, "unity_4LightPosX0")?;
        assert_eq!(p, Vec4::ZERO);
        println!("CRYSVL56:{key}.pointpos={}", format_vector(p));
        Ok(())
    };
    let z = Vec4::ZERO;
    let clear_pos = Vec4::Z;
    snap(
        &mut vm,
        "initial",
        [[Vec4::X; 4], [z; 4], [z; 4], [z; 4]],
        z,
    )?;
    let points = [
        Vec4::new(1., 2., 3., 1.),
        -Vec4::Z,
        Vec4::new(8., 9., 10., 1.),
        clear_pos,
    ];
    let colors = [
        Vec4::new(0., 2.440062, 0., 1.5),
        Vec4::new(4.594794, 0., 0., 2.),
        Vec4::new(0., 0., 0.214041, 0.5),
        z,
    ];
    let attens = [
        Vec4::new(-1., 1., 0.25, 100.),
        Vec4::new(-1., 1., 0., 100.),
        Vec4::new(0.866025, 10.00997, 0.25, 100.),
        z,
    ];
    let spots = [Vec4::Z, Vec4::Z, -Vec4::Z, z];
    let ambient = Vec4::new(0.016552, 0.066434, 0.159273, 0.5);
    bounds(&mut vm, &inputs, Vec3::ZERO)?;
    snap(&mut vm, "set", [points, colors, attens, spots], ambient)?;
    let shift = Vec3::new(10., 20., 30.);
    let mut shifted = points;
    for i in [0, 2] {
        shifted[i] += shift.extend(0.);
    }
    bounds(&mut vm, &inputs, shift)?;
    snap(
        &mut vm,
        "translated",
        [shifted, colors, attens, spots],
        ambient,
    )?;
    let one_color = [colors[2], z, z, z];
    let one_atten = [attens[2], attens[1], attens[2], z];
    let one_spot = [spots[2], spots[1], spots[2], z];
    bounds(&mut vm, &inputs[2..], Vec3::ZERO)?;
    snap(
        &mut vm,
        "one",
        [
            [points[2], clear_pos, clear_pos, clear_pos],
            one_color,
            one_atten,
            one_spot,
        ],
        ambient,
    )?;
    bounds(&mut vm, &[], Vec3::ZERO)?;
    snap(
        &mut vm,
        "clear",
        [[clear_pos; 4], [z; 4], one_atten, one_spot],
        ambient,
    )?;
    vm.invoke_static(
        m,
        SETTINGS,
        "set_lightsUseLinearIntensity",
        &[Value::I32(1)],
    )?;
    bounds(&mut vm, &inputs, Vec3::ZERO)?;
    let linear_colors = [
        Vec4::new(0., 1.5, 0., 1.5),
        Vec4::new(2., 0., 0., 2.),
        Vec4::new(0., 0., 0.5, 0.5),
        z,
    ];
    snap(
        &mut vm,
        "linear",
        [points, linear_colors, attens, spots],
        ambient,
    )?;
    Ok(())
}

#[test]
#[ignore = "set UNITY_LEGACY_DATA to exact Windows x64 Unity 5.6.2f1 framework"]
fn unity_562_win64_vertex_lights_match_original() -> Result<()> {
    verify("5.6.2f1")
}

#[test]
#[ignore = "set UNITY_LEGACY_DATA to exact Windows x64 Unity 5.6.7f1 framework"]
fn unity_567_win64_vertex_lights_match_original() -> Result<()> {
    verify("5.6.7f1")
}
