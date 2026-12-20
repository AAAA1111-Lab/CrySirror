// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::loader;
use anyhow::{Context, ensure};
use crysirror_dotnet::clr::MethodHandle;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "original CPU-only .555 Win64 Shader texture identity; UNITY_555_SHADER_TEXTURE_ORACLE"]
fn unity_555_shader_global_texture_identity_and_lifetime_matches_stock() -> anyhow::Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_555_SHADER_TEXTURE_ORACLE").context("stock fixture")?,
    );
    let managed = fixture.join("CrySirrorLifecycleSmoke_Data/Managed");
    let stock = fs::read_to_string(fixture.join("shader-texture-stock.txt"))?;
    let bcl = fs::read(managed.join("mscorlib.dll"))?;
    let module = fs::read(managed.join("UnityEngine.dll"))?;
    let code = fs::read(managed.join("Assembly-CSharp.dll"))?;
    for target in [Some(5), None, Some(19), Some(19)] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = crate::native::session::empty_engine_for_target("5.5.6f1", [80, 45], target);
        assert!(verified(&vm, &e).is_none());
        vm.load_assembly(&bcl)?;
        let original = vm.load_assembly(&module)?;
        let probe = vm.load_assembly(&code)?;
        let exact = target == Some(19);
        assert_eq!(verified(&vm, &e).is_some(), exact);
        crate::native::session::mount_test_assets(&e, &managed, "old555-shader-texture")?;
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
            .new_scene("ShaderTexture", "ShaderTexture.unity", 0);
        e.world()?.active_scene = scene;
        crate::native::bind::install(&mut vm, &e);
        assert_eq!(
            vm.has_any_binding(OWNER, "SetGlobalTexture", 2, true),
            exact
        );
        assert_eq!(
            vm.has_any_binding(OWNER, "GetGlobalTexture", 1, true),
            exact
        );
        if !exact {
            let err = vm
                .invoke(MethodHandle::new(original, GET), &[Value::I32(0)])
                .expect_err("Win64 method leaked to another target")
                .to_string();
            ensure!(err.contains("Shader::GetGlobalTexture"), "{err}");
            println!("negative target {target:?}: {err}");
            continue;
        }
        // Load the actual stock Shader bytes with the asset decoder. On
        // the host this avoids the separately open Resources.Load(Type) path.
        let shader = loader::load_pptr(&e, &mut vm, manager, catalog[0].1)?;
        let sid = e.world()?.id(&shader)?;
        let info = super::super::shader_info(&e, sid)?;
        assert!(
            info.properties
                .iter()
                .any(|p| p.name == "_MainTex" && p.ty == 4)
        );
        let probe_out = vm.invoke_static(probe, "LifecycleSmoke", "Probe", &[shader.clone()]);
        let got = vm.array_values(
            &probe_out
                .context("original public Shader global texture CIL")?
                .context("probe returned no observations")?,
        )?;
        assert_eq!(got.len(), 32 * 11);
        let mut oracle = stock.lines();
        assert_eq!(
            oracle.next(),
            Some("CRYSSHADERTEX555:shader:GUI/Text Shader")
        );
        for (index, row) in got.chunks_exact(11).enumerate() {
            let record = oracle
                .next()
                .context("missing official texture observation")?;
            let parts = record.split(':').collect::<Vec<_>>();
            assert_eq!(parts.len(), 13, "{record}");
            assert_eq!(parts[0], "CRYSSHADERTEX555");
            assert_eq!(parts[1].parse::<usize>()?, index);
            for (lane, (actual, expected)) in row.iter().zip(&parts[2..]).enumerate() {
                assert_eq!(
                    actual.as_i32()?,
                    expected.parse::<i32>()?,
                    "{record} lane {lane}"
                );
            }
        }
        assert_eq!(oracle.next(), Some("CRYSSHADERTEX555:exit:OK"));
        assert!(oracle.next().is_none());

        // Host-side policy controls, not claimed as stock behavior:
        // reject a raw unknown key or a non-Texture wrapper without mutation.
        let before = e.gfx()?.global_textures.clone();
        let main = e.gfx()?.property_ids["_MainTex"];
        let set = MethodHandle::new(original, SET);
        let err = vm
            .invoke(set.clone(), &[Value::I32(i32::MAX), Value::Null])
            .expect_err("unregistered property write")
            .to_string();
        ensure!(err.contains("registered Shader property ID"), "{err}");
        let err = vm
            .invoke(set, &[Value::I32(main), shader])
            .expect_err("typed non-Texture write")
            .to_string();
        ensure!(
            err.contains("requires a Texture") || err.contains("type mismatch"),
            "{err}"
        );
        assert_eq!(e.gfx()?.global_textures, before);
        println!("32 rows x 11 official observations, invalid key/type writes leave slots intact");
    }
    Ok(())
}
