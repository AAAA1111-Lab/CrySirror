// SPDX-License-Identifier: MPL-2.0
use super::*;
use anyhow::{Context, ensure};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "original Win64 Unity 5.5.6f1 global CPU property oracle; UNITY_555_SHADER_GLOBAL_ORACLE"]
fn unity_555_shader_global_typed_state_matches_stock() -> anyhow::Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_555_SHADER_GLOBAL_ORACLE").context("stock fixture")?);
    let managed = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(fixture.join("shader-global-stock.txt"))?;
    let bcl = fs::read(managed.join("mscorlib.dll"))?;
    let engine = fs::read(managed.join("UnityEngine.dll"))?;
    let probe = fs::read(managed.join("Assembly-CSharp.dll"))?;
    for (target, print) in [(Some(5), false), (Some(19), true), (Some(19), false)] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], target);
        assert!(!verified(&vm, &e));
        vm.load_assembly(&bcl)?;
        vm.load_assembly(&engine)?;
        let probe = vm.load_assembly(&probe)?;
        let same = target == Some(19);
        assert_eq!(verified(&vm, &e), same);
        crate::native::bind::install(&mut vm, &e);
        let call = |vm: &mut Runtime, name: &str| {
            vm.invoke_static(probe, "LifecycleSmoke", name, &[])
                .with_context(|| format!("same stock public Shader probe {name}"))?
                .context("probe returned empty VM result")
        };
        assert_eq!(vm.has_any_binding(OWNER, "GetGlobalFloat", 1, true), same);
        if !same {
            let red = format!(
                "{:#}",
                call(&mut vm, "Probe").expect_err("Win32 must not alias")
            );
            ensure!(red.contains("UnityEngine.Shader::GetGlobalFloat"), "{red}");
            println!("negative scope control: {red}");
            continue;
        }

        let mut lines = stock.lines();
        for (method, label, width, rows) in [
            ("Probe", "float", 25, 13),
            ("ProbeArrays", "array", 12, 7),
            ("ProbeInt", "int", 1, 11),
        ] {
            let v = call(&mut vm, method)?;
            let values = vm.array_values(&v)?;
            assert_eq!(values.len(), rows * width);
            for (i, row) in values.chunks_exact(width).enumerate() {
                let line = lines.next().context("truncated stock fixture")?;
                let fields: Vec<_> = line.split(':').collect();
                assert_eq!(fields.len(), width + 3);
                assert_eq!(fields[0], "CRYSSHADER55");
                assert_eq!(fields[1], label);
                assert_eq!(fields[2].parse::<usize>()?, i);
                for (n, (value, expected)) in row.iter().zip(&fields[3..]).enumerate() {
                    if label == "int" {
                        assert_eq!(value.as_i32()?, expected.parse::<i32>()?, "{line}");
                    } else {
                        assert_eq!(
                            f32_arg(value)?.to_bits(),
                            u32::from_str_radix(expected, 16)?,
                            "{line}: component {n}",
                        );
                    }
                }
                if print {
                    println!("{line}");
                }
            }
        }
        assert_eq!(lines.next(), Some("CRYSSHADER55:exit:OK"));
        assert!(lines.next().is_none());
    }
    Ok(())
}
