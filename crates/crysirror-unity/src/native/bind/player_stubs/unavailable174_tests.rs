// SPDX-License-Identifier: MPL-2.0
use super::known_native_unavailable;
use crate::native::{bind, session::empty_engine_for_target};
use anyhow::{Context, Result};
use crysirror_dotnet::clr::{
    metadata::TypeSig, value::ManagedByRef, Error, MethodHandle, Runtime, Value,
};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "UNITY_174_ABSENCE_ORACLE points to the exact original Win64 Player probe directory"]
fn native_unavailable_174_runtime_and_exact_profile() -> Result<()> {
    let dir = PathBuf::from(
        std::env::var_os("UNITY_174_ABSENCE_ORACLE").context("Win64 .17.4 native probe")?,
    );
    let md = dir.join("probe-reserved-slot/LayoutGate_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(md.join("mscorlib.dll"))?)?;
    let module = vm.load_assembly(&fs::read(md.join("UnityEngine.CoreModule.dll"))?)?;
    for e in fs::read_dir(&md)? {
        let p = e?.path();
        let name = p.file_name().and_then(|x| x.to_str()).unwrap_or_default();
        if name.starts_with("UnityEngine") && name.ends_with(".dll") && name != "UnityEngine.CoreModule.dll" {
            vm.load_assembly(&fs::read(p)?)?;
        }
    }
    let probe = vm.load_assembly(&fs::read(md.join("Assembly-CSharp.dll"))?)?;
    let e = empty_engine_for_target("2017.4.24f1", [64, 64], Some(19));
    bind::install(&mut vm, &e);
    let caught = vm
        .invoke_static(probe, "LifecycleSmoke", "Typed", &[])?
        .context("typed exception bits")?
        .as_i32()?;
    assert_eq!(caught, 31);
    let mvid = vm.assembly(module)?.module_version_id;
    let win32 = empty_engine_for_target("2017.4.24f1", [64, 64], Some(5));
    let predecessor = empty_engine_for_target("2017.4.23f1", [64, 64], Some(19));
    let oracle = fs::read_to_string(dir.join("native-markers.txt"))?;
    let mut classified = 0;
    let mut verified = 0;
    for line in oracle.lines().filter(|line| line.ends_with(":System.MissingMethodException")) {
        let token = u32::from_str_radix(line.split(':').nth(1).context("method token")?, 16)?;
        let sig = vm.assembly(module)?.method(token)?.signature.clone();
        assert!(!sig.has_this);
        classified += usize::from(known_native_unavailable(
            &e,
            "UnityEngine.CoreModule.dll",
            mvid,
            token
        ));
        assert!(!known_native_unavailable(
            &win32,
            "UnityEngine.CoreModule.dll",
            mvid,
            token
        ));
        assert!(!known_native_unavailable(
            &predecessor,
            "UnityEngine.CoreModule.dll",
            mvid,
            token
        ));
        assert!(!known_native_unavailable(
            &e,
            "UnityEngine.CoreModule.dll",
            [0; 16],
            token
        ));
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
    assert_eq!(verified, 223);
    println!("2017.4.24f1 Win64: {verified} original unavailable reproduced; typed mask {caught}; registry classifies {classified}");
    assert_eq!(classified, verified, "absence bridge must never count as an implemented slot");
    Ok(())
}
