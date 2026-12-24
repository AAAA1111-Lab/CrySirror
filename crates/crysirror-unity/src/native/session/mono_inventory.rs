// SPDX-License-Identifier: MPL-2.0
//! Scan one standalone Mono framework, without running player or game code.
//! Version and platform are supplied by the package manifest, not inferred
//! from UnityEngine's AssemblyVersion (often 0.0.0.0).
use super::{Runtime, bind, empty_engine_for_target, icall_report};
use anyhow::{Context, Result, bail, ensure};
use std::{collections::BTreeSet, env, fs, path::PathBuf};

fn standalone_target(backend: &str, platform: &str) -> Result<i32> {
    ensure!(
        backend == "mono",
        "IL2CPP metadata is not a Mono binding inventory"
    );
    Ok(match platform {
        "win32" => 5,
        "win64" => 19,
        "linux64" => 24,
        "macos" => 27,
        _ => bail!("unsupported standalone platform {platform}"),
    })
}

#[test]
fn reject_non_mono_profiles() {
    assert_eq!(standalone_target("mono", "win64").unwrap(), 19);
    assert!(standalone_target("il2cpp", "win64").is_err());
    assert!(standalone_target("mono", "editor").is_err());
}

/// Keep the pinned framework_icall_inventory test and its assertions separate.
/// A row is a registration candidate, never an assertion of ABI or behavior.
#[test]
#[ignore = "requires a standalone Unity Mono framework directory"]
fn standalone_framework() -> Result<()> {
    let get = |key| env::var(key).context(key);
    let version = get("UNITY_FRAMEWORK_VERSION")?;
    let target = standalone_target(
        &get("UNITY_FRAMEWORK_BACKEND")?,
        &get("UNITY_FRAMEWORK_TARGET")?,
    )?;
    let input = PathBuf::from(get("UNITY_FRAMEWORK_DIR")?);
    let output = PathBuf::from(get("UNITY_FRAMEWORK_OUT")?);
    let mut names = BTreeSet::new();
    for file in fs::read_dir(&input)? {
        let file = file?;
        let name = file.file_name();
        let Some(name) = name.to_str() else { continue };
        if name == "UnityEngine.dll"
            || (name.starts_with("UnityEngine.") && name.ends_with("Module.dll"))
        {
            ensure!(
                file.file_type()?.is_file(),
                "expected a regular file: {name}"
            );
            names.insert(name.to_owned());
        }
    }
    let modular = names.contains("UnityEngine.CoreModule.dll");
    ensure!(
        modular || (names.len() == 1 && names.contains("UnityEngine.dll")),
        "missing UnityEngine.dll or CoreModule"
    );
    let mut vm = Runtime::with_game_config(Default::default());
    // Optional second pass with the matching compact Mono library. Keep
    // the framework-only baseline and MethodDef denominator unchanged.
    if env::var_os("UNITY_FRAMEWORK_WITH_CORELIB").is_some() {
        let core = vm.load_assembly(&fs::read(input.join("mscorlib.dll"))?)?;
        ensure!(vm.assembly(core)?.name == "mscorlib", "expected mscorlib");
        vm.select_core_library_types(core, crate::native::CORLIB_IL_TYPES)?;
    }
    let mut seen = BTreeSet::new();
    for name in &names {
        let id = vm
            .load_assembly(&fs::read(input.join(name))?)
            .with_context(|| name.clone())?;
        let asm = vm.assembly(id)?;
        ensure!(
            asm.module_name == *name && format!("{}.dll", asm.name) == *name,
            "assembly mismatch: {name}"
        );
        ensure!(
            seen.insert(asm.module_version_id),
            "duplicate module identity: {name}"
        );
        if modular && name == "UnityEngine.dll" {
            ensure!(
                asm.types
                    .iter()
                    .flat_map(|ty| &ty.methods)
                    .all(|token| asm.method(*token).is_ok_and(|m| m.impl_flags & 0x1000 == 0)),
                "non-facade UnityEngine.dll mixed with modules"
            );
        }
    }
    let engine = empty_engine_for_target(&version, [640, 480], Some(target));
    crate::player_bindings::install_platform(&mut vm, target);
    crate::player_objects::install_legacy_constructor(&mut vm, &version)?;
    crate::player_objects::install_early_2017_constructor(&mut vm, &version, target)?;
    crate::player_prefs::install(&mut vm, engine.storage.clone(), "Harness", "Inventory")?;
    crate::player_paths::install(&mut vm, "Harness_Data", engine.storage.clone());
    crate::burst::install(&mut vm);
    crate::scene_utility::install(&mut vm, engine.build_scenes.clone());
    bind::install(&mut vm, &engine);
    fs::create_dir(&output).context("use a fresh inventory output directory")?;
    let matrix = output.join("bindings.tsv");
    icall_report(&vm, &engine, Some(&output.join("missing.txt")), Some(&matrix))?;
    let rows = fs::read_to_string(matrix)?;
    ensure!(rows.lines().count() > 1, "no Mono internal calls");
    Ok(())
}
