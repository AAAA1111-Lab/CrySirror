// SPDX-License-Identifier: MPL-2.0
use super::*;
use anyhow::{Context, ensure};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "exact Unity 5.5.6f1 Win64 Mono MaterialPropertyBlock arrays; UNITY_555_MPB_ORACLE"]
fn unity_555_property_block_typed_arrays_match_stock() -> anyhow::Result<()> {
    let fixture = PathBuf::from(std::env::var_os("UNITY_555_MPB_ORACLE").context("stock probe")?);
    let managed = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(fixture.join("stock-markers.txt"))?;
    let mut vm = Runtime::with_game_config(Default::default());
    let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
    assert!(!verified(&vm, &e));
    vm.load_assembly(&fs::read(managed.join("mscorlib.dll"))?)?;
    vm.load_assembly(&fs::read(managed.join("UnityEngine.dll"))?)?;
    let probe = vm.load_assembly(&fs::read(managed.join("Assembly-CSharp.dll"))?)?;
    for (version, target) in [("5.5.6f1", Some(5)), ("5.6.2f1", Some(19))] {
        let wrong = crate::native::session::empty_engine_for_target(version, [80, 45], target);
        assert!(!verified(&vm, &wrong));
    }
    assert!(verified(&vm, &e));
    let scene = e.world()?.new_scene("Block Fixture", "CpuBlock.unity", 0);
    e.world()?.active_scene = scene;
    crate::native::bind::install(&mut vm, &e);
    for slot in SLOTS {
        for (name, arity) in slot.methods.into_iter().zip([1, 2, 2, 2]) {
            assert!(vm.has_any_binding(OWNER, name, arity, false), "{name}");
        }
    }
    let call = |vm: &mut Runtime, method: &str, args: &[Value]| {
        vm.invoke_static(probe, "LifecycleSmoke", method, args)
            .with_context(|| format!("original CIL helper {method} ({args:?})"))
    };
    call(&mut vm, "Setup", &[])?;
    assert_eq!(
        call(&mut vm, "Phases", &[])?.context("phases")?.as_i32()?,
        15
    );
    let mut applied = None;
    let mut rows = 0;
    for line in stock.lines() {
        let p: Vec<&str> = line.split(':').collect();
        ensure!(p[0] == "CRYSBLOCK55", "unexpected original row {line}");
        let integer = |i: usize| -> anyhow::Result<i32> { Ok(p[i].parse()?) };
        let value = |i: usize| Ok::<_, anyhow::Error>(Value::I32(integer(i)?));
        if p[1] != "X" {
            let phase = integer(2)?;
            if applied != Some(phase) {
                call(&mut vm, "Apply", &[Value::I32(phase)])?;
                applied = Some(phase);
            }
        }
        match p[1] {
            "X" => assert_eq!(
                call(&mut vm, "Validate", &[value(2)?])?
                    .context("outcome")?
                    .as_i32()?,
                integer(3)?,
                "{line}"
            ),
            "E" => assert_eq!(
                call(&mut vm, "IsEmpty", &[value(3)?])?
                    .context("empty")?
                    .as_i32()?,
                integer(4)?,
                "{line}"
            ),
            "C" => assert_eq!(
                call(&mut vm, "Capacity", &[value(3)?])?
                    .context("capacity")?
                    .as_i32()?,
                integer(4)?,
                "{line}"
            ),
            "S" | "D" => {
                let (v, from, length) = if p[1] == "S" {
                    (
                        call(&mut vm, "Scalar", &[])?.context("scalar views")?,
                        3,
                        21,
                    )
                } else {
                    (
                        call(&mut vm, "Read", &[value(3)?, value(4)?, value(5)?])?
                            .context("array/list")?,
                        7,
                        integer(6)?,
                    )
                };
                if length < 0 {
                    assert!(v.is_null(), "{line}: absent array should return null");
                } else {
                    let lanes = vm.array_values(&v)?;
                    assert_eq!(lanes.len(), length as usize, "{line}");
                    assert_eq!(p.len() - from, length as usize, "{line}");
                    for (v, bits) in lanes.iter().zip(&p[from..]) {
                        assert_eq!(
                            f32_arg(v)?.to_bits(),
                            u32::from_str_radix(bits, 16)?,
                            "{line}"
                        );
                    }
                }
            }
            _ => anyhow::bail!("unknown original row {line}"),
        }
        rows += 1;
        println!("{line}");
    }
    assert_eq!(rows, 342);
    Ok(())
}
