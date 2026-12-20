// SPDX-License-Identifier: MPL-2.0
use super::*;
use anyhow::{Context, Result, ensure};
use std::{fs, path::PathBuf};

const VALUE_WIDTH: usize = 98;
const RECORDS: usize = 17;

fn stock_table(text: &str) -> Result<(Vec<u32>, Vec<String>)> {
    let mut values = Vec::new();
    let mut diagnostics = Vec::new();
    let mut records = 0;
    assert_eq!(text.lines().next(), Some("CRYSLIST55:begin"));
    assert_eq!(text.lines().last(), Some("CRYSLIST55:exit:OK"));
    for line in text
        .lines()
        .filter(|l| *l != "CRYSLIST55:begin" && *l != "CRYSLIST55:exit:OK")
    {
        if let Some(row) = line.strip_prefix("CRYSLIST55:shader:") {
            let (index, fields) = row.split_once(':').context("original list row id")?;
            assert_eq!(index.parse::<usize>()?, records);
            let cells = fields
                .split(':')
                .map(|v| u32::from_str_radix(v, 16))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            assert_eq!(cells.len(), VALUE_WIDTH);
            values.extend(cells);
            records += 1;
        } else {
            ensure!(
                line.starts_with("Property (_CrysLegacyTypedList")
                    && line.ends_with(". Cap to previous size."),
                "{line}"
            );
            diagnostics.push(line.to_string());
        }
    }
    assert_eq!(records, RECORDS);
    assert_eq!(diagnostics.len(), 6);
    // These cells are guest typed catches: NULL and zero logical count
    // take different paths in each original public overload.
    assert_eq!(
        &values[15 * VALUE_WIDTH..15 * VALUE_WIDTH + 6],
        &[
            1f32.to_bits(),
            1f32.to_bits(),
            1f32.to_bits(),
            2f32.to_bits(),
            2f32.to_bits(),
            2f32.to_bits()
        ]
    );
    Ok((values, diagnostics))
}

#[test]
#[ignore = "exact Win64 5.5.6f1 Mono Shader List oracle; UNITY_555_SHADER_LIST_ORACLE"]
fn unity_555_shader_lists_across_public_array_scalar_routes() -> Result<()> {
    let root = PathBuf::from(
        std::env::var_os("UNITY_555_SHADER_LIST_ORACLE").context("stock fixture directory")?,
    );
    let stock = fs::read_to_string(root.join("shader-stock-a.txt"))?;
    assert_eq!(stock, fs::read_to_string(root.join("shader-stock-b.txt"))?);
    let (values, diagnostics) = stock_table(&stock)?;
    let managed = root.join("CrySirrorLifecycleSmoke_Data/Managed");
    let core = fs::read(managed.join("mscorlib.dll"))?;
    let framework = fs::read(managed.join("UnityEngine.dll"))?;
    let author = fs::read(managed.join("Assembly-CSharp.dll"))?;
    for target in [None, Some(5), Some(19), Some(19)] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], target);
        vm.load_assembly(&core)?;
        let u = vm.load_assembly(&framework)?;
        let f = vm.load_assembly(&author)?;
        crate::native::bind::install(&mut vm, &e);
        let bound = target == Some(19);
        let list_writes = SLOTS.iter().filter(|s| matches!(s.mode, Mode::SetList));
        assert_eq!(list_writes.clone().count(), 3);
        for s in list_writes {
            assert_eq!(
                vm.has_any_binding(OWNER, s.name, 2, true),
                bound,
                "{}",
                s.name
            );
        }
        if !bound {
            continue;
        }
        // Recreate the public property ID and check its actual empty native
        // state before the first boxed List reaches the new overload.
        let name = vm.string("_CrysLegacyTypedListProbe")?;
        let id = vm
            .invoke_static(u, OWNER, "PropertyToID", &[Value::Object(name)])?
            .context("known Shader ID")?;
        let first = vm
            .invoke_static(u, OWNER, "GetGlobalFloatArrayImpl", &[id])?
            .context("read initial array")?;
        assert!(first.is_null());
        let table = vm
            .invoke_static(f, "LifecycleSmoke", "ShaderProbe", &[])?
            .context("same authored .555 typed-list result")?;
        let actual = vm
            .array_values(&table)?
            .iter()
            .map(|v| f32_arg(v).map(f32::to_bits))
            .collect::<R<Vec<_>>>()?;
        assert_eq!(values.len(), actual.len());
        let mismatches = values
            .iter()
            .zip(&actual)
            .enumerate()
            .filter_map(|(index, (&base, &got))| {
                (base != got).then_some((index / VALUE_WIDTH, index % VALUE_WIDTH, base, got))
            })
            .collect::<Vec<_>>();
        assert!(
            mismatches.is_empty(),
            "case, cell, original, host (binary32): {mismatches:#x?}"
        );
        let log = crate::native::lock(&e.log, "shader list overflow diagnostics")?;
        let observed = log
            .iter()
            .filter_map(|line| {
                line.find("Property (_CrysLegacyTypedList")
                    .map(|i| line[i..].to_string())
            })
            .collect::<Vec<_>>();
        assert_eq!(diagnostics, observed);
        println!(
            "{RECORDS} original public typed-list cases, 6 rejection cells and {} capacity warnings",
            observed.len()
        );
    }
    Ok(())
}
