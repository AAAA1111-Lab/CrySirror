// SPDX-License-Identifier: MPL-2.0
//! The desktop 1.6.2 player caches and dispatches Main before Start.
//! Its coroutine return handler also calls GetEnumerator for enumerable
//! returns such as the compiler-generated UnityScript Start generator.
use super::{Engine, ObjectRef, R, Runtime, Value, find_method, guarded, host};
use crysirror_dotnet::clr::metadata::TypeSig;

pub(super) fn enabled(engine: &Engine, vm: &Runtime) -> bool {
    const UNITY_16_MVID: [u8; 16] = [
        0xf1, 0x83, 0xb7, 0x18, 0x18, 0x16, 0xbf, 0x4c, 0xb4, 0xdc, 0x5d, 0x14, 0x8b, 0x65, 0x4c,
        0xf3,
    ];
    engine.unity_version == "1.6.2"
        && vm
            .assemblies()
            .any(|(_, a)| a.name == "UnityEngine" && a.module_version_id == UNITY_16_MVID)
}

pub(super) fn enumerator(
    engine: &Engine,
    vm: &mut Runtime,
    value: ObjectRef,
) -> R<Option<ObjectRef>> {
    let _keep = vm.root(value)?;
    let ty = vm.runtime_type(&Value::Object(value))?;
    if find_method(vm, &ty, &["MoveNext"])?.is_some() {
        return Ok(Some(value));
    }
    let Some(method) = find_method(
        vm,
        &ty,
        &[
            "GetEnumerator",
            "System.Collections.IEnumerable.GetEnumerator",
        ],
    )?
    else {
        return Err(host(
            "legacy coroutine returned neither an enumerator nor an enumerable",
        ));
    };
    let result = vm
        .assembly(method.assembly)?
        .method(method.token)?
        .signature
        .return_type
        .clone();
    let TypeSig::Class(token) = result else {
        return Err(host(
            "legacy coroutine GetEnumerator did not declare IEnumerator",
        ));
    };
    let declared = vm.resolve_type(method.assembly, token, &method.type_args, &[])?;
    if vm.type_name(&declared)? != "System.Collections.IEnumerator" {
        return Err(host(
            "legacy coroutine GetEnumerator did not declare IEnumerator",
        ));
    }
    let r = guarded(engine, vm, "legacy coroutine GetEnumerator", |vm| {
        vm.invoke(method, &[Value::Object(value)])
    })?;
    let Some(Value::Object(iter)) = r else {
        return Ok(None);
    };
    let actual = vm.runtime_type(&Value::Object(iter))?;
    if !vm.type_assignable(&actual, &declared)?
        || find_method(vm, &actual, &["MoveNext"])?.is_none()
    {
        return Err(host(
            "legacy coroutine GetEnumerator did not return an IEnumerator",
        ));
    }
    Ok(Some(iter))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{bind, lifecycle, session, text};
    use anyhow::{Context, Result, ensure};
    use std::{env, fs, path::PathBuf};

    fn probe_root() -> Result<PathBuf> {
        Ok(PathBuf::from(env::var("UNITY_16_FORMAT5")?))
    }

    #[test]
    #[ignore = "set UNITY_16_FORMAT5 to exact original 1.6.2 Managed plus the compiled Lifecycle16 probe"]
    fn original_16_delayed_main_and_enumerable_start() -> Result<()> {
        let root = probe_root()?;
        let mut vm = Runtime::with_game_config(Default::default());
        vm.load_assembly(&fs::read(root.join("mscorlib.dll"))?)?;
        vm.load_assembly(&fs::read(root.join("Boo.Lang.dll"))?)?;
        vm.load_assembly(&fs::read(root.join("UnityEngine.dll"))?)?;
        let id = vm.load_assembly(&fs::read(root.join("Lifecycle16.dll"))?)?;
        let engine = session::empty_engine("1.6.2", [640, 480]);
        ensure!(enabled(&engine, &vm), "unexpected UnityEngine image");
        bind::install(&mut vm, &engine);
        let go = bind::core::create_game_object(&engine, &mut vm, None, "MainBeforeStart", false)?;
        let ty = vm.find_type(id, "Lifecycle16")?;
        bind::core::add_component(&engine, &mut vm, go, &ty)?;
        let check = |vm: &mut Runtime, expected: &str| -> Result<()> {
            let observed = vm
                .invoke_static(id, "Lifecycle16", "ReadTrace", &[])?
                .context("trace result")?;
            assert_eq!(text(vm, &observed)?, expected);
            Ok(())
        };
        check(&mut vm, "AE")?;
        lifecycle::run_starts(&engine, &mut vm)?;
        check(&mut vm, "AEMSGN")?;
        lifecycle::broadcast(&engine, &mut vm, "Update")?;
        check(&mut vm, "AEMSGNU")?;
        engine.clock.lock().unwrap().frame = 1;
        lifecycle::run_starts(&engine, &mut vm)?;
        lifecycle::run_coroutines(&engine, &mut vm, lifecycle::CoroutinePhase::Update)?;
        check(&mut vm, "AEMSGNUN")?;
        let other = session::empty_engine("1.6.1", [640, 480]);
        assert!(!enabled(&other, &vm));
        Ok(())
    }

    #[test]
    #[ignore = "set UNITY_16_FORMAT5 to original desktop framework and editor Tutorial script caches"]
    fn original_16_musicplayer_returns_a_boo_enumerable() -> Result<()> {
        let root = probe_root()?;
        // Independently supported by the tutorial's source and MonoScript
        // cache: Format5's test validates the serialized binding separately.
        let class = "MusicPlayer";
        let mut vm = Runtime::with_game_config(Default::default());
        for file in [
            "mscorlib.dll",
            "Boo.Lang.dll",
            "UnityScript.Lang.dll",
            "UnityEngine.dll",
        ] {
            vm.load_assembly(&fs::read(root.join(file))?)?;
        }
        let id = vm.load_assembly(&fs::read(
            root.join("SplashRefs/5-Assembly - UnityScript.dll"),
        )?)?;
        let engine = session::empty_engine("1.6.2", [640, 480]);
        bind::install(&mut vm, &engine);
        let ty = vm.find_type(id, class)?;
        let wrapper = vm.new_object(&ty)?;
        let _keep = vm.root(wrapper)?;
        let ctor = vm.find_method(id, class, ".ctor", 0)?;
        vm.invoke(ctor, &[Value::Object(wrapper)])?;
        let generator = vm.find_method(id, class, "Start", 0)?;
        let result = vm
            .invoke(generator, &[Value::Object(wrapper)])?
            .context("Start generator")?
            .as_object()?;
        let gty = vm.runtime_type(&Value::Object(result))?;
        assert_eq!(vm.type_name(&gty)?, "CompilerGenerated.Start___generator3");
        assert!(find_method(&mut vm, &gty, &["MoveNext"])?.is_none());
        let iter = enumerator(&engine, &mut vm, result)?.context("Boo enumerator")?;
        let iter_ty = vm.runtime_type(&Value::Object(iter))?;
        assert_eq!(
            vm.type_name(&iter_ty)?,
            "CompilerGenerated.Start___generator3_Enumerator"
        );
        // Don't substitute native AudioClip playback to advance this original
        // enumerator. Its first MoveNext requires the loaded source/clip graph.
        Ok(())
    }
}
