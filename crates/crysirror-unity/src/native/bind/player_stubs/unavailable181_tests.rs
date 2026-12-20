// SPDX-License-Identifier: MPL-2.0
use super::{known_native_unavailable, unavailable562::TOKENS};
use crate::native::{bind, session::empty_engine_for_target};
use anyhow::{Context, Result};
use crysirror_dotnet::clr::{
    metadata::TypeSig, value::ManagedByRef, Error, MethodHandle, Runtime, Value,
};
use std::{fs, path::PathBuf};

#[test]
#[ignore = "UNITY_181_ANDROID_ORACLE points to the exact original Win64 Player probe directory"]
fn native_unavailable_181_typed_and_all_tokens() -> Result<()> {
    let dir = PathBuf::from(
        std::env::var_os("UNITY_181_ANDROID_ORACLE").context("Win64 .18.1 native probe")?,
    );
    let md = dir.join("probe/LayoutGate_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(md.join("mscorlib.dll"))?)?;
    let module = vm.load_assembly(&fs::read(md.join("UnityEngine.CoreModule.dll"))?)?;
    vm.load_assembly(&fs::read(md.join("UnityEngine.dll"))?)?;
    let probe = vm.load_assembly(&fs::read(md.join("Assembly-CSharp.dll"))?)?;
    let e = empty_engine_for_target("2018.1.9f2", [64, 64], Some(19));
    bind::install(&mut vm, &e);
    let caught = vm
        .invoke_static(probe, "LifecycleSmoke", "Typed", &[])?
        .context("typed exception bits")?
        .as_i32()?;
    assert_eq!(caught, 15);
    let mvid = vm.assembly(module)?.module_version_id;
    let win32 = empty_engine_for_target("2018.1.9f2", [64, 64], Some(5));
    let predecessor = empty_engine_for_target("2018.1.9f1", [64, 64], Some(19));
    for token in TOKENS {
        let sig = vm.assembly(module)?.method(token)?.signature.clone();
        assert!(!sig.has_this);
        assert!(known_native_unavailable(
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
                let init = Value::NativeInt(0x1234); // a guest output value, not a live host pointer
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
        for (r, init) in refs {
            assert_eq!(vm.read_byref(&r)?, init, "{token:08x} changed byref");
        }
    }
    println!("2018.1.9f2 Win64: all 146 original unavailable reproduce managed behavior, typed catches {caught}");
    Ok(())
}
