// SPDX-License-Identifier: MPL-2.0
use super::known_native_unavailable;
use crate::native::{bind, session::empty_engine_for_target};
use anyhow::{Context, Result};
use crysirror_dotnet::clr::{
    Error, MethodHandle, Runtime, Value, metadata::TypeSig, value::ManagedByRef,
};
use std::{fs, path::PathBuf};

fn run(version: &str, fixture: &str, assembly: &str, expected: usize, typed: i32) -> Result<()> {
    let dir = PathBuf::from(
        std::env::var_os("UNITY_EARLY17_ABSENCE_ORACLE")
            .context("exact original Win64 .17 early probes")?,
    )
    .join(version);
    run_fixture(
        &dir,
        version,
        fixture,
        "native-markers.txt",
        assembly,
        expected,
        typed,
    )
}

fn run_fixture(
    dir: &std::path::Path,
    version: &str,
    fixture: &str,
    oracle: &str,
    assembly: &str,
    expected: usize,
    typed: i32,
) -> Result<()> {
    let md = dir.join(fixture).join("EarlyGate_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(md.join("mscorlib.dll"))?)?;
    let module = vm.load_assembly(&fs::read(md.join(assembly))?)?;
    for e in fs::read_dir(&md)? {
        let p = e?.path();
        let name = p.file_name().and_then(|x| x.to_str()).unwrap_or_default();
        if name.starts_with("UnityEngine") && name.ends_with(".dll") && name != assembly {
            vm.load_assembly(&fs::read(p)?)?;
        }
    }
    let probe = vm.load_assembly(&fs::read(md.join("Assembly-CSharp.dll"))?)?;
    let e = empty_engine_for_target(version, [64, 64], Some(19));
    bind::install(&mut vm, &e);
    let caught = vm
        .invoke_static(probe, "LifecycleSmoke", "Typed", &[])?
        .context("typed exception bits")?
        .as_i32()?;
    assert_eq!(caught, typed);
    let mvid = vm.assembly(module)?.module_version_id;
    let win32 = empty_engine_for_target(version, [64, 64], Some(5));
    let predecessor = empty_engine_for_target("2017.0.0f1", [64, 64], Some(19));
    {
        // Managed JNI helper wrappers are not native-unavailable rows.
        let asm = vm.assembly(module)?;
        for (idx, ty) in asm.types.iter().enumerate() {
            let name = asm.type_name(0x0200_0001 + idx as u32)?;
            if name == "UnityEngine.AndroidJNI" || name == "UnityEngine.AndroidJNIHelper" {
                for &token in &ty.methods {
                    if asm.method(token)?.body.is_some() {
                        assert!(!known_native_unavailable(&e, assembly, mvid, token));
                    }
                }
            }
        }
    }
    let oracle = fs::read_to_string(dir.join(oracle))?;
    let mut classified = 0;
    let mut verified = 0;
    for line in oracle
        .lines()
        .filter(|line| line.ends_with(":System.MissingMethodException"))
    {
        let token = u32::from_str_radix(line.split(':').nth(1).context("method token")?, 16)?;
        let sig = vm.assembly(module)?.method(token)?.signature.clone();
        assert!(!sig.has_this);
        classified += usize::from(known_native_unavailable(&e, assembly, mvid, token));
        assert!(!known_native_unavailable(&win32, assembly, mvid, token));
        assert!(!known_native_unavailable(
            &predecessor,
            assembly,
            mvid,
            token
        ));
        assert!(!known_native_unavailable(&e, assembly, [0; 16], token));
        let mut roots = vec![];
        let mut refs = vec![];
        let mut args = vec![];
        for p in &sig.params {
            if let TypeSig::ByRef(ty) = p {
                let ty = vm.signature_type(module, ty, &[], &[])?;
                let default = vm.default_value(&ty)?;
                let init = match default {
                    Value::NativeInt(_) => Value::NativeInt(0x1234),
                    Value::I32(_) => Value::I32(0x1234),
                    x => x,
                };
                let o = vm.box_value(init.clone(), &ty)?.as_object()?;
                roots.push(vm.root(o)?);
                let r = ManagedByRef::Boxed(o);
                args.push(Value::ByRef(r.clone()));
                refs.push((r, init));
            } else {
                let ty = vm.signature_type(module, p, &[], &[])?;
                args.push(vm.default_value(&ty)?);
            }
        }
        let got = vm
            .invoke(MethodHandle::new(module, token), &args)
            .unwrap_err();
        assert!(
            matches!(got,Error::Managed{ref type_name,..} if type_name=="System.MissingMethodException"),
            "{token:08x}: {got}"
        );
        verified += 1;
        for (r, init) in refs {
            assert_eq!(vm.read_byref(&r)?, init, "{token:08x} changed byref");
        }
    }
    assert_eq!(verified, expected);
    println!(
        "{version} Win64: {verified} original unavailable reproduced; typed mask {caught}; registry classifies {classified}"
    );
    assert_eq!(
        classified, verified,
        "absence bridge must never count as an implemented slot"
    );
    Ok(())
}

#[test]
#[ignore = "UNITY_EARLY17_ABSENCE_ORACLE points to original Win64 fixtures"]
fn native_unavailable_early17_171() -> Result<()> {
    run("2017.1.5f1", "reserved", "UnityEngine.dll", 75, 16)
}

#[test]
#[ignore = "UNITY_EARLY17_ABSENCE_ORACLE points to original Win64 fixtures"]
fn native_unavailable_early17_172() -> Result<()> {
    run("2017.2.5f1", "first", "UnityEngine.CoreModule.dll", 75, 16)
}

#[test]
#[ignore = "UNITY_EARLY17_ABSENCE_ORACLE points to original Win64 fixtures"]
fn native_unavailable_early17_173() -> Result<()> {
    run(
        "2017.3.1f1",
        "reserved",
        "UnityEngine.CoreModule.dll",
        223,
        31,
    )
}

#[test]
#[ignore = "UNITY_1712_JNI_ORACLE points to old and new original Mono JNI probes"]
fn native_unavailable_1712_jni_exact_profiles() -> Result<()> {
    let dir = PathBuf::from(
        std::env::var_os("UNITY_1712_JNI_ORACLE").context("exact original Win64 JNI probes")?,
    );
    for (version, assembly) in [
        ("2017.1.5f1", "UnityEngine.dll"),
        ("2017.2.5f1", "UnityEngine.CoreModule.dll"),
    ] {
        let profile = dir.join(version);
        for (fixture, marker) in [
            ("absent", "absence-markers.txt"),
            ("absent-latest", "latest-markers.txt"),
        ] {
            run_fixture(&profile, version, fixture, marker, assembly, 146, 31)?;
        }
    }
    Ok(())
}
