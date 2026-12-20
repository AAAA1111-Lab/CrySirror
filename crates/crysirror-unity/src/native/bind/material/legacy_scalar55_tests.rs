// SPDX-License-Identifier: MPL-2.0
use super::*;
use anyhow::{Context, ensure};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "original CPU Win64 Unity 5.5.6f1 stock Material oracle; UNITY_555_MATERIAL_ORACLE"]
fn unity_555_material_scalar_reads_and_saved_copy_match_stock() -> anyhow::Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_555_MATERIAL_ORACLE").context("stock fixture")?);
    let managed = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(fixture.join("material-fields-stock.txt"))?;
    let mut vm = Runtime::with_game_config(Default::default());
    let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], Some(19));
    assert!(!verified(&vm, &e));
    vm.load_assembly(&fs::read(managed.join("mscorlib.dll"))?)?;
    vm.load_assembly(&fs::read(managed.join("UnityEngine.dll"))?)?;
    let probe = vm.load_assembly(&fs::read(managed.join("Assembly-CSharp.dll"))?)?;
    for (version, target) in [
        ("5.5.6f1", Some(5)),
        ("5.6.2f1", Some(19)),
        ("5.5.6f1", None),
    ] {
        let wrong = crate::native::session::empty_engine_for_target(version, [80, 45], target);
        assert!(!verified(&vm, &wrong));
    }
    assert!(verified(&vm, &e));
    crate::native::session::mount_test_assets(&e, &managed, "old555-material-cpu")?;
    let (manager, catalog) = {
        let mut files = e.files()?;
        let index = files.player_file("globalgamemanagers")?;
        let file = &files.files[index].file;
        let info = file
            .objects
            .iter()
            .find(|o| o.class_id == 147)
            .context("fixture ResourceManager")?;
        (
            index,
            crate::classes::resource_container_64(&file.bytes(info)?)?,
        )
    };
    assert_eq!(catalog.len(), 1);
    let (resource_name, shader_pointer) = &catalog[0];
    assert_eq!(resource_name, "crys/legacy-colors");
    assert_eq!(shader_pointer.file_id, 0);
    let scene = e
        .world()?
        .new_scene("MaterialFixture", "MaterialFixture.unity", 0);
    e.world()?.active_scene = scene;
    crate::native::bind::install(&mut vm, &e);
    for slot in &SLOTS {
        assert!(
            vm.has_any_binding(OWNER, slot.name, slot.keys().len(), !slot.instance()),
            "{}",
            slot.name
        );
    }
    let call = |vm: &mut Runtime, method: &str, args: &[Value]| {
        vm.invoke_static(probe, "LifecycleSmoke", method, args)
            .with_context(|| format!("exact original fixture CIL {method}"))
    };
    // The original Player obtained the same resource through its CIL
    // Resources.Load call. Isolate this Material test from the separately
    // open compact BCL RuntimeTypeHandle::get_Value by using the real
    // asset loader and the exact pointer read from the authored catalog.
    let shader = loader::load_pptr(&e, &mut vm, manager, *shader_pointer)?;
    let shader_id = e.world()?.id(&shader)?;
    let info = shader_info(&e, shader_id)?;
    assert_eq!(info.properties.len(), 7);
    assert!(
        info.properties
            .iter()
            .any(|p| p.name == "_SrcBlend" && p.default[0] == 5.0)
    );
    call(&mut vm, "Probe", &[shader])?;
    let count = call(&mut vm, "Count", &[])?
        .context("record count")?
        .as_i32()?;
    assert_eq!(count, 48);
    for (i, ln) in stock.lines().enumerate() {
        if i == count as usize {
            assert_eq!(ln, "CRYSMAT55:exit=OK");
            break;
        }
        let (key, expected) = ln
            .strip_prefix("CRYSMAT55:")
            .and_then(|s| s.split_once('='))
            .context("original record")?;
        let arg = Value::I32(i as i32);
        let tag = call(&mut vm, "Name", &[arg.clone()])?.context("record tag")?;
        assert_eq!(text(&vm, &tag)?, key);
        let lanes = call(&mut vm, "Sample", &[arg])?.context("property values")?;
        let lanes = vm.array_values(&lanes)?;
        ensure!(
            lanes.len() == 52 && expected.split(',').count() == 52,
            "wrong width in {key}"
        );
        for (lane, (actual, expected)) in lanes.iter().zip(expected.split(',')).enumerate() {
            assert_eq!(
                f32_arg(actual)?.to_bits(),
                u32::from_str_radix(expected, 16)?,
                "{key} column {lane}",
            );
        }
        println!("{ln}");
    }
    assert_eq!(stock.lines().count(), count as usize + 1);
    Ok(())
}
