// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::loader;
use anyhow::{Context, ensure};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "original CPU-only .555 Win64 Material texture identity; UNITY_555_MATERIAL_TEXTURE_ORACLE"]
fn unity_555_material_texture_identity_and_lifetime_matches_stock() -> anyhow::Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_555_MATERIAL_TEXTURE_ORACLE").context("stock fixture")?,
    );
    let managed = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(fixture.join("material-texture-stock.txt"))?;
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
        crate::native::session::mount_test_assets(&e, &managed, "old555-material-texture")?;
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
            .new_scene("MaterialTexture", "MaterialTexture.unity", 0);
        e.world()?.active_scene = scene;
        crate::native::bind::install(&mut vm, &e);
        assert_eq!(vm.has_any_binding(OWNER, "SetTexture", 2, false), exact);
        assert_eq!(vm.has_any_binding(OWNER, "GetTexture", 1, false), exact);
        // Obtain the official Shader through the real asset decoder, not the
        // separately open compact CLR Resources.Load(Type) wrapper.
        let shader = loader::load_pptr(&e, &mut vm, manager, catalog[0].1)?;
        let sid = e.world()?.id(&shader)?;
        let info = super::super::shader_info(&e, sid)?;
        assert_eq!(info.properties.len(), 2);
        assert!(
            info.properties
                .iter()
                .any(|p| p.name == "_MainTex" && p.ty == 4 && p.texture_dim == 2)
        );
        assert!(
            info.properties
                .iter()
                .any(|p| p.name == "_Color" && p.ty == 0)
        );
        if !exact {
            let err = vm
                .invoke_static(probe, "LifecycleSmoke", "DefaultMain", &[shader])
                .expect_err("must not use Win64 Material leaf on another profile")
                .to_string();
            ensure!(err.contains("Material::GetTexture"), "{err}");
            println!("negative target {target:?}: {err}");
            continue;
        }
        let got = vm
            .invoke_static(probe, "LifecycleSmoke", "Probe", &[shader])
            .context("original public Material texture CIL")?
            .context("probe returned no observations")?;
        let got = vm.array_values(&got)?;
        assert_eq!(got.len(), 37 * 12);
        let mut oracle = stock.lines();
        assert_eq!(oracle.next(), Some("CRYSMATTEX555:shader:GUI/Text Shader"));
        for (index, row) in got.chunks_exact(12).enumerate() {
            let record = oracle
                .next()
                .context("missing official identity observation")?;
            let parts = record.split(':').collect::<Vec<_>>();
            assert_eq!(parts.len(), 14, "{record}");
            assert_eq!(parts[0], "CRYSMATTEX555");
            assert_eq!(parts[1].parse::<usize>()?, index);
            for (lane, (actual, expected)) in row.iter().zip(&parts[2..]).enumerate() {
                assert_eq!(
                    actual.as_i32()?,
                    expected.parse::<i32>()?,
                    "{record} lane {lane}"
                );
            }
        }
        assert_eq!(oracle.next(), Some("CRYSMATTEX555:exit:OK"));
        assert!(oracle.next().is_none());
        println!(
            "37 rows x 12 stock observations: same-domain identity, stale/null policy and UV retention"
        );
    }
    Ok(())
}
