// SPDX-License-Identifier: MPL-2.0
use super::*;
use anyhow::{Context, Result, ensure};
use std::{fs, path::PathBuf};

const WIDTH: usize = 100;
const ROWS: usize = 42;

fn original_output(text: &str) -> Result<(Vec<u32>, Vec<String>)> {
    let mut values = Vec::new();
    let mut diagnostics = Vec::new();
    let mut row = 0;
    let start = "CRYSMATLIST55:begin:Hidden/Internal-Colored";
    let end = "CRYSMATLIST55:exit:OK";
    assert_eq!(text.lines().next(), Some(start));
    assert_eq!(text.lines().last(), Some(end));
    for line in text.lines().filter(|&l| l != start && l != end) {
        if let Some(record) = line.strip_prefix("CRYSMATLIST55:") {
            let (index, fields) = record.split_once(':').context("original instance row")?;
            assert_eq!(index.parse::<usize>()?, row);
            let columns = fields
                .split(':')
                .map(|s| u32::from_str_radix(s, 16))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            assert_eq!(columns.len(), WIDTH);
            values.extend(columns);
            row += 1;
        } else {
            ensure!(
                line.starts_with("Property (") && line.ends_with(". Cap to previous size."),
                "{line}"
            );
            diagnostics.push(line.to_string());
        }
    }
    assert_eq!(row, ROWS);
    assert_eq!(diagnostics.len(), 5);
    assert_eq!(
        &values[13 * WIDTH..13 * WIDTH + 4],
        &[
            1f32.to_bits(),
            1f32.to_bits(),
            2f32.to_bits(),
            2f32.to_bits()
        ]
    );
    Ok((values, diagnostics))
}

#[test]
#[ignore = ".555 exact Win64 Material instance List fixture; UNITY_555_MATERIAL_LIST_ORACLE"]
fn unity_555_material_lists_match_stock_typed_instance_properties() -> Result<()> {
    let root = PathBuf::from(
        std::env::var_os("UNITY_555_MATERIAL_LIST_ORACLE").context("stock donor fixture")?,
    );
    let managed = root.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(root.join("material-verified-a.txt"))?;
    assert_eq!(
        stock,
        fs::read_to_string(root.join("material-verified-b.txt"))?
    );
    let (expected, warnings) = original_output(&stock)?;
    let core = fs::read(managed.join("mscorlib.dll"))?;
    let unity = fs::read(managed.join("UnityEngine.dll"))?;
    let author = fs::read(managed.join("Assembly-CSharp.dll"))?;
    for target in [Some(5), None, Some(19), Some(19)] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], target);
        vm.load_assembly(&core)?;
        let u = vm.load_assembly(&unity)?;
        let f = vm.load_assembly(&author)?;
        crate::native::bind::install(&mut vm, &e);
        let exact = target == Some(19);
        assert_eq!(
            vm.has_any_binding(OWNER, "SetFloatArrayImplList", 2, false),
            exact
        );
        assert_eq!(
            vm.has_any_binding(OWNER, "SetVectorArrayImplList", 2, false),
            exact
        );
        assert!(!vm.has_any_binding(OWNER, "SetMatrixArrayImplList", 2, false));
        if !exact {
            continue;
        }
        assert!(verified(&vm, u));
        crate::native::session::mount_test_assets(&e, &managed, "original555-material-lists")?;
        let (manager, pointer) = {
            let mut files = e.files()?;
            let index = files.player_file("globalgamemanagers")?;
            let file = &files.files[index].file;
            let asset = file
                .objects
                .iter()
                .find(|o| o.class_id == 147)
                .context("authored donor catalog")?;
            let catalog = crate::classes::resource_container_64(&file.bytes(asset)?)?;
            assert_eq!(catalog.len(), 1);
            assert_eq!(catalog[0].0, "crys/legacy-colors");
            assert_eq!(catalog[0].1.file_id, 0);
            (index, catalog[0].1)
        };
        let scene = e
            .world()?
            .new_scene("MaterialLists", "MaterialLists.unity", 0);
        e.world()?.active_scene = scene;
        // The original uses Resources.Load. Read the same serialized
        // Shader object through the ordinary asset loader to isolate the
        // existing compact System.Type limitation outside this API family.
        let shader = super::super::loader::load_pptr(&e, &mut vm, manager, pointer)?;
        let shader_id = e.world()?.id(&shader)?;
        let info = super::super::shader_info(&e, shader_id)?;
        assert_eq!(info.properties.len(), 7);
        assert!(
            info.properties
                .iter()
                .any(|p| p.name == "_SrcBlend" && p.default[0] == 5.0)
        );
        let v = vm
            .invoke_static(f, "LifecycleSmoke", "Probe", &[shader])?
            .context("same original public Material CIL")?;
        let got = vm
            .array_values(&v)?
            .iter()
            .map(|v| f32_arg(v).map(f32::to_bits))
            .collect::<R<Vec<_>>>()?;
        assert_eq!(expected.len(), got.len());
        let diff = got
            .iter()
            .zip(&expected)
            .enumerate()
            .filter_map(|(i, (&actual, &want))| {
                (actual != want).then_some((i / WIDTH, i % WIDTH, want, actual))
            })
            .collect::<Vec<_>>();
        assert!(
            diff.is_empty(),
            "original Material CIL row, column, stock, host: {diff:#x?}"
        );
        let log = crate::native::lock(&e.log, "Material List capacity diagnostics")?;
        let got_warnings = log
            .iter()
            .filter(|l| l.contains("exceeds previous array size"))
            .filter_map(|l| l.find("Property (").map(|start| l[start..].to_string()))
            .collect::<Vec<_>>();
        assert_eq!(warnings, got_warnings);
        drop(log);
        assert!(
            e.gfx()?.materials.is_empty(),
            "retired Material instance arrays survived"
        );
        println!(
            "{ROWS} exact Material instance cases, 4 typed rejections, {} capacity diagnostics",
            got_warnings.len()
        );
    }
    Ok(())
}
