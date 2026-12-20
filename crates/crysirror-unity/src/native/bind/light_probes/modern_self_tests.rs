// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    managed::{Fields, Value as Field},
    native::{bind, lifecycle, session},
};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

fn fixture(positions: usize, tetrahedra: usize) -> Fields {
    Fields(vec![(
        "m_Data".into(),
        Field::Struct(Fields(vec![
            (
                "m_Positions".into(),
                Field::Array(
                    (0..positions)
                        .map(|i| Field::Floats(vec![i as f32, 1.0, 2.0]))
                        .collect(),
                ),
            ),
            (
                "m_Tetrahedralization".into(),
                Field::Struct(Fields(vec![(
                    "m_Tetrahedra".into(),
                    Field::Array(
                        (0..tetrahedra)
                            .map(|i| {
                                Field::Struct(Fields(vec![("id".into(), Field::Int(i as i64))]))
                            })
                            .collect(),
                    ),
                )])),
            ),
        ])),
    )])
}

#[test]
#[ignore = "requires exact original Linux Mono metadata and wrappers"]
fn original_light_probes_self_counts_read_only_owned_asset_data() -> anyhow::Result<()> {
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
    assert!(!vm.has_any_binding(LP, COUNT, 1, true));
    assert!(!vm.has_any_binding(LP, CELLS, 1, true));

    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    let ty = vm.find_type(asm, LP)?;
    let get = vm.find_method(asm, LP, "get_countSelf", 0)?;
    let cells = vm.find_method(asm, LP, "get_cellCountSelf", 0)?;
    assert!(vm.assembly(asm)?.method(get.token)?.body.is_some());
    assert!(vm.assembly(asm)?.method(cells.token)?.body.is_some());
    let mut rows = Vec::new();
    for (positions, tets) in [(4, 1), (7, 3), (0, 0)] {
        let o = vm.new_object(&ty)?;
        let id =
            bind::material::new_asset(&e, &mut vm, o, CLASS, "Probes", fixture(positions, tets))?;
        let value = e.world()?.wrapper(id)?;
        rows.push((id, value));
    }
    for ((id, v), (positions, tets)) in rows.iter().zip([(4, 1), (7, 3), (0, 0)]) {
        assert_eq!(
            vm.invoke(get.clone(), std::slice::from_ref(v))?,
            Some(Value::I32(positions))
        );
        assert_eq!(
            vm.invoke(cells.clone(), std::slice::from_ref(v))?,
            Some(Value::I32(tets))
        );
        assert_eq!(e.world()?.id(v)?, *id);
    }
    let native = vm.find_method(asm, LP, COUNT, 1)?;
    let other = vm.find_type(asm, "UnityEngine.Texture2D")?;
    let t = vm.new_object(&other)?;
    let wrong_type = bind::material::new_asset(&e, &mut vm, t, 28, "Not probes", fixture(10, 9))?;
    for bad in [
        Value::NativeInt(0),
        Value::NativeInt(wrong_type as isize),
        Value::I32(rows[0].0),
    ] {
        assert!(vm.invoke(native.clone(), &[bad]).is_err());
    }
    let id = rows[0].0;
    lifecycle::destroy_now(&e, &mut vm, id)?;
    assert!(vm.invoke(native, &[Value::NativeInt(id as isize)]).is_err());
    assert_eq!(vm.invoke(get, &[rows[1].1.clone()])?, Some(Value::I32(7)));
    println!(
        "{version}: original LightProbes self getters read each asset's baked data; unrelated and retired receivers refused"
    );
    Ok(())
}
