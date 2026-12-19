// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{loader, math::f32_arg};
use anyhow::{Context, ensure};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "exact original Unity 5.5.6f1 CPU Material UV oracle; UNITY_555_MATERIAL_UV_ORACLE"]
fn unity_555_material_texture_uv_owned_cpu_state_matches_stock() -> anyhow::Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_555_MATERIAL_UV_ORACLE").context("stock fixture")?);
    let managed = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(fixture.join("material-uv-stock.txt"))?;
    let bcl = fs::read(managed.join("mscorlib.dll"))?;
    let module = fs::read(managed.join("UnityEngine.dll"))?;
    let code = fs::read(managed.join("Assembly-CSharp.dll"))?;
    for target in [Some(5), None, Some(19), Some(19)] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], target);
        assert!(verified(&vm, &e).is_none());
        vm.load_assembly(&bcl)?;
        vm.load_assembly(&module)?;
        let probe = vm.load_assembly(&code)?;
        let exact = target == Some(19);
        assert_eq!(verified(&vm, &e).is_some(), exact);
        crate::native::session::mount_test_assets(&e, &managed, "old555-material-uv")?;
        let (manager, catalog) = {
            let mut files = e.files()?;
            let index = files.player_file("globalgamemanagers")?;
            let file = &files.files[index].file;
            let info = file
                .objects
                .iter()
                .find(|o| o.class_id == 147)
                .context("author manager")?;
            (
                index,
                crate::classes::resource_container_64(&file.bytes(info)?)?,
            )
        };
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].0, "crys/legacy-uv");
        assert_eq!(catalog[0].1.file_id, 0);
        let scene = e
            .world()?
            .new_scene("MaterialUvFixture", "MaterialUvFixture.unity", 0);
        e.world()?.active_scene = scene;
        crate::native::bind::install(&mut vm, &e);
        for (_, slot, _) in SLOTS {
            assert_eq!(vm.has_any_binding(OWNER, slot, 3, true), exact, "{slot}");
        }
        // The asset bytes are official. Use the normal resource loader on the
        // caller's authored catalog pointer to avoid an unrelated compact
        // RuntimeTypeHandle path in Resources.Load(Type) on the host.
        let shader = loader::load_pptr(&e, &mut vm, manager, catalog[0].1)?;
        let sid = e.world()?.id(&shader)?;
        let info = super::super::shader_info(&e, sid)?;
        assert_eq!(info.properties.len(), 2);
        assert!(
            info.properties
                .iter()
                .any(|p| p.name == "_MainTex" && p.ty == 4)
        );
        assert!(
            info.properties
                .iter()
                .any(|p| p.name == "_Color" && p.ty == 0)
        );
        let got = vm.invoke_static(probe, "LifecycleSmoke", "Probe", &[shader]);
        if !exact {
            let err = got
                .expect_err("no implicit ABI alias to a different profile")
                .to_string();
            ensure!(
                err.contains("Material::Internal_GetTextureScaleAndOffset"),
                "{err}"
            );
            println!("negative target {target:?}: {err}");
            continue;
        }

        let got = vm.array_values(
            &got.context("public old Material CIL and its UV calls")?
                .context("probe returned rows")?,
        )?;
        assert_eq!(got.len(), 53 * 7);
        let mut oracle = stock.lines();
        assert_eq!(
            oracle.next(),
            Some("CRYSMATERIALUV555:shader:GUI/Text Shader")
        );
        for (index, row) in got.chunks_exact(7).enumerate() {
            let record = oracle.next().context("original UV record")?;
            let parts = record.split(':').collect::<Vec<_>>();
            assert_eq!(parts.len(), 9, "{record}");
            assert_eq!(parts[0], "CRYSMATERIALUV555");
            assert_eq!(parts[1].parse::<usize>()?, index);
            for (lane, (actual, expected)) in row.iter().zip(&parts[2..]).enumerate() {
                assert_eq!(
                    f32_arg(actual)?.to_bits(),
                    u32::from_str_radix(expected, 16)?,
                    "{record} lane {lane}"
                );
            }
        }
        assert_eq!(oracle.next(), Some("CRYSMATERIALUV555:exit:OK"));
        assert!(oracle.next().is_none());
        println!("53 rows x 7 stock lanes, typed UV snapshot and clone state");
    }
    Ok(())
}
