// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

fn words(x: &[f32]) -> Vec<u8> {
    x.iter().flat_map(|c| c.to_le_bytes()).collect()
}

#[test]
#[ignore = "requires exact original recent Linux Mono Unity framework"]
fn original_mesh_channel_lists_copy_typed_values_into_the_same_array() -> anyhow::Result<()> {
    let v = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(name).is_file() {
            vm.load_assembly(&fs::read(dir.join(name))?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let mismatched = session::empty_engine_for_target(&v, [320, 180], Some(19));
    bind::install(&mut vm, &mismatched);
    assert!(!vm.has_any_binding(MESH, GET, 5, true));
    let e = session::empty_engine_for_target(&v, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(MESH, GET, 5, true));
    let ty = vm.find_type(asm, MESH)?;
    let obj = Value::Object(vm.new_object(&ty)?);
    let _obj = vm.root(obj.as_object()?)?;
    let ctor = vm.find_method(asm, MESH, ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&obj))?;
    let int = vm.builtin("System.Int32");
    for (set, get, attr, format, element, mut expected) in [
        (
            "set_vertices",
            "GetVertices",
            0,
            0,
            "UnityEngine.Vector3",
            vec![
                words(&[1., 2., 3.]),
                words(&[-4., 0.25, 7.]),
                words(&[0., 19., -10.]),
            ],
        ),
        (
            "set_uv",
            "GetUVs",
            4,
            0,
            "UnityEngine.Vector2",
            vec![words(&[0.125, 0.25]), words(&[0.5, 0.75]), words(&[1., 0.])],
        ),
        (
            "set_colors32",
            "GetColors",
            3,
            2,
            "UnityEngine.Color32",
            vec![
                vec![0, 127, 255, 255],
                vec![64, 32, 16, 255],
                vec![192, 244, 200, 128],
            ],
        ),
    ] {
        let element = vm.find_type(asm, element)?;
        let mut list_ty = vm.builtin("System.Collections.Generic.List`1");
        list_ty.generic_args = vec![element.clone()].into();
        let seed = vm.default_value(&element)?;
        let list = vm.new_list(&list_ty, vec![seed.clone(); 8])?;
        let _list = vm.root(list)?;
        let (back, _) = vm.list_backing(list)?;
        let _back = vm.root(back)?;
        let getter = if get == "GetUVs" {
            vm.find_method_by_signature(&ty, get, &[int.clone(), list_ty])?
        } else {
            vm.find_method_by_signature(&ty, get, &[list_ty])?
        };
        let setter = vm.find_method(asm, MESH, set, 1)?;
        assert!(vm.assembly(asm)?.method(setter.token)?.body.is_some());
        assert!(vm.assembly(asm)?.method(getter.token)?.body.is_some());
        for _ in 0..2 {
            let rows = expected
                .iter()
                .map(|b| vm.native_value_from_image(&element, b))
                .collect::<Result<Vec<_>, _>>()?;
            let array = Value::Object(vm.new_array(element.clone(), rows)?);
            vm.invoke(setter.clone(), &[obj.clone(), array])
                .with_context(|| format!("original {set}"))?;
            let mut args = vec![obj.clone()];
            if get == "GetUVs" {
                args.push(Value::I32(0));
            }
            args.push(Value::Object(list));
            vm.invoke(getter.clone(), &args)
                .with_context(|| format!("original {get}"))?;
            let (a, n) = vm.list_backing(list)?;
            assert_eq!((a, n), (back, expected.len()));
            let values = vm.array_values(&Value::Object(a))?;
            let image = values
                .iter()
                .take(n)
                .map(|v| vm.native_value_image(&element, v))
                .collect::<Result<Vec<_>, _>>()?;
            assert_eq!(image, expected, "readback of {set}");
            expected.reverse();
        }

        if !matches!(v.as_str(), "6000.5.11f1" | "6000.6.12f1" | "6000.7.0f1") {
            let private = vm.find_method(asm, MESH, "GetArrayFromChannelImpl", 4)?;
            assert!(vm.assembly(asm)?.method(private.token)?.body.is_some());
            let small = Value::Object(vm.new_array(element.clone(), vec![seed.clone()])?);
            let width = (expected[0].len() / if format == 2 { 1 } else { 4 }) as i32;
            assert!(
                vm.invoke(
                    private,
                    &[
                        obj.clone(),
                        Value::I32(attr),
                        Value::I32(format),
                        Value::I32(width),
                        small.clone()
                    ]
                )
                .is_err()
            );
            assert_eq!(vm.array_values(&small)?, [seed]);
        }
    }
    let vec3 = vm.find_type(asm, "UnityEngine.Vector3")?;
    let mut list_ty = vm.builtin("System.Collections.Generic.List`1");
    list_ty.generic_args = vec![vec3.clone()].into();
    let seed = vm.default_value(&vec3)?;
    let list = vm.new_list(&list_ty, vec![seed; 5])?;
    let _list = vm.root(list)?;
    let (back, _) = vm.list_backing(list)?;
    let no_normals = vm.find_method_by_signature(&ty, "GetNormals", &[list_ty])?;
    vm.invoke(no_normals, &[obj, Value::Object(list)])?;
    assert_eq!(vm.list_backing(list)?, (back, 0));
    println!(
        "{v}: original typed vertex, UV and Color32 List readback reuses the same backing after repeat writes and clears an absent channel"
    );
    Ok(())
}
