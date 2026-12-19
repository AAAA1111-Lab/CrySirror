// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{self, bind, lifecycle, session};
use crysirror_core::service::MemoryAssetReader;
use std::{env, fs, path::PathBuf};

fn original_domain() -> Result<(Runtime, usize)> {
    let root = PathBuf::from(env::var("UNITY_ORIGINAL_COMPACT3")?);
    let dir = VfsPath::new(Mount::Asset, "Game_Data/Managed")?;
    let root_files = [
        "System.Core.dll",
        "System.Xml.dll",
        "System.dll",
        "mscorlib.dll",
    ]
    .map(str::to_owned);
    let (mut vm, script) = load_player_domain(
        &dir,
        "Assembly-CSharp.dll",
        &root_files,
        RuntimeConfig::default(),
        ResourceLimits::default(),
        |v| {
            let name = v
                .relative()
                .strip_prefix("Game_Data/Managed/")
                .context("outside Managed")?;
            Ok(Arc::new(MemoryAssetReader(Arc::from(fs::read(
                root.join(name),
            )?))))
        },
    )?;
    let assembly = |vm: &Runtime, name: &str| -> Result<usize> {
        vm.assemblies()
            .find(|(_, a)| a.name == name)
            .map(|(id, _)| id)
            .with_context(|| format!("missing {name}"))
    };
    let corlib = assembly(&vm, "mscorlib")?;
    let id = vm.assembly(corlib)?.identity()?;
    let before = vm.resolve_assembly_identity(&id)?;
    assert_eq!(before.assembly_id(), Some(corlib));
    assert!(!before.is_intrinsic());
    vm.select_core_library_types(corlib, native::CORLIB_IL_TYPES)?;
    assert!(vm.resolve_assembly_identity(&id)?.is_intrinsic());
    assert_eq!(
        vm.resolve_assembly_identity(&vm.assembly(assembly(&vm, "System")?)?.identity()?)?
            .assembly_id(),
        Some(assembly(&vm, "System")?)
    );
    Ok((vm, script))
}

#[test]
#[ignore = "set UNITY_ORIGINAL_COMPACT3 to the original 3.0.0f5 or 3.1.0f4 Win32 Mono Managed directory, with Compact30.dll as Assembly-CSharp.dll"]
fn original_compact3_player_domain() -> Result<()> {
    let (mut vm, script) = original_domain()?;
    let trace = vm
        .invoke_static(script, "Compact30", "ReadTrace", &[])?
        .context("trace")?;
    assert_eq!(native::text(&vm, &trace)?, "");
    eprintln!("loaded exact original compact 2.0.5.0 dependency closure and ran C# CIL");
    Ok(())
}

#[test]
#[ignore = "set UNITY_ORIGINAL_COMPACT3 and UNITY_COMPACT3_VERSION to the exact original Win32 Mono profile plus corresponding Compact30.dll as Assembly-CSharp.dll"]
fn original_compact3_component_lifecycle() -> Result<()> {
    let (mut vm, script) = original_domain()?;
    let version = env::var("UNITY_COMPACT3_VERSION")?;
    let other = match version.as_str() {
        "3.0.0f5" => "3.1.0f4",
        "3.1.0f4" => "3.0.0f5",
        _ => anyhow::bail!("expected a verified release tag"),
    };
    crate::player_objects::install_legacy_constructor(&mut vm, other)?;
    assert!(!vm.has_any_binding("UnityEngine.MonoBehaviour", ".ctor", 0, false));
    crate::player_objects::install_legacy_constructor(&mut vm, &version)?;
    assert!(vm.has_any_binding("UnityEngine.MonoBehaviour", ".ctor", 0, false));
    let e = session::empty_engine(&version, [640, 480]);
    bind::install(&mut vm, &e);
    use crysirror_core::service::{InputFrame, buttons};
    vm.invoke_static(script, "Compact30", "Spawn", &[])?;
    let check = |vm: &mut Runtime, expected: &str| -> Result<()> {
        let marker = vm
            .invoke_static(script, "Compact30", "ReadTrace", &[])?
            .context("trace")?;
        ensure!(native::text(vm, &marker)? == expected);
        Ok(())
    };
    check(&mut vm, "AE")?;
    for (n, mask, expected) in [(1, 0, "AESU"), (2, buttons::SPACE, "AESUUK")] {
        e.clock.lock().unwrap().frame = n;
        e.input()?.receive(
            InputFrame {
                buttons_down: mask,
                buttons_pressed: mask,
                ..Default::default()
            },
            480.0,
        );
        lifecycle::frame(&e, &mut vm)?;
        check(&mut vm, expected)?;
    }
    vm.invoke_static(script, "Compact30", "Stop", &[])?;
    check(&mut vm, "AESUUKD")?;
    e.clock.lock().unwrap().frame = 3;
    lifecycle::frame(&e, &mut vm)?;
    check(&mut vm, "AESUUKDX")?;
    eprintln!(
        "{version}: public GameObject/AddComponent → Awake, OnEnable, Start, Update ×2, Space, OnDisable, OnDestroy (AESUUKDX)"
    );
    if let Some(msg) = e
        .log
        .lock()
        .unwrap()
        .iter()
        .find(|s| s.contains("InternalCall"))
    {
        anyhow::bail!("unbound startup call {msg}");
    }
    Ok(())
}

#[test]
#[ignore = "set UNITY_ORIGINAL_COMPACT3 to the original 3.0.0f5 compact Managed directory"]
fn compact3_rejects_generic_or_modified_core_and_facades() -> Result<()> {
    use crysirror_dotnet::clr::metadata::AssemblyIdentity;
    let root = PathBuf::from(env::var("UNITY_ORIGINAL_COMPACT3")?);
    let mut vm = Runtime::with_game_config(Default::default());
    let core = fs::read(root.join("mscorlib.dll"))?;
    let system = fs::read(root.join("System.dll"))?;
    let id = crysirror_dotnet::clr::Assembly::parse(&core)?.identity()?;
    assert!(vm.resolve_assembly_identity(&id).is_err());
    assert_eq!(id.version, [2, 0, 5, 0]);
    let mut mutated = core.clone();
    mutated[2] ^= 1; // retains exact identity but is not the original image
    let fake_id = vm.load_assembly(&mutated)?;
    assert_eq!(vm.assembly(fake_id)?.identity()?, id);
    assert!(
        vm.select_core_library_types(fake_id, native::CORLIB_IL_TYPES)
            .is_err()
    );

    let mut vm = Runtime::with_game_config(Default::default());
    let loaded = vm.load_assembly(&core)?;
    let valid = vm.load_assembly(&system)?;
    assert!(vm.is_original_unity3_managed_facade(valid)?);
    vm.select_core_library_types(loaded, native::CORLIB_IL_TYPES)?;
    let good = vm.resolve_assembly_identity(&id)?;
    assert!(good.is_intrinsic() && good.requested() == good.effective());
    let version_mismatch = AssemblyIdentity {
        version: [2, 0, 6, 0],
        ..id.clone()
    };
    assert!(vm.resolve_assembly_identity(&version_mismatch).is_err());

    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&core)?;
    let mut mutated = system;
    mutated[2] ^= 1;
    let fake = vm.load_assembly(&mutated)?;
    assert!(!vm.is_original_unity3_managed_facade(fake)?);
    assert!(vm.select_managed_framework_assembly(fake).is_err());
    Ok(())
}
