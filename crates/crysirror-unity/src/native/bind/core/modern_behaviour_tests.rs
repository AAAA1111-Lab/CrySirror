// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact recent Linux Mono original Behaviour and authored callback fixture"]
fn original_behaviour_enables_and_disables_real_managed_callbacks() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let probe =
        PathBuf::from(env::var_os("UNITY_BEHAVIOUR_FIXTURE").context("UNITY_BEHAVIOUR_FIXTURE")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(name).is_file() {
            vm.load_assembly(&fs::read(dir.join(name))?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let script_asm = vm.load_assembly(&fs::read(probe)?)?;
    let script_ty = vm.find_type(script_asm, "CrySirrorBehaviourGate")?;
    let negative = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &negative);
    assert!(!vm.has_any_binding(TYPE, "set_enabled_Injected", 2, true));
    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Activation", "Activation.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Activation Probe", false)?;
    let id = bind::core::add_component(&e, &mut vm, go, &script_ty)?;
    let script = e.world()?.wrapper(id)?;
    let obj = script.as_object()?;

    let set = vm.find_method(core, TYPE, "set_enabled", 1)?;
    let get = vm.find_method(core, TYPE, "get_enabled", 0)?;
    let active = vm.find_method(core, TYPE, "get_isActiveAndEnabled", 0)?;
    for h in [&set, &get, &active] {
        assert!(vm.assembly(core)?.method(h.token)?.body.is_some());
    }
    let read =
        |vm: &mut Runtime, enabled: bool, live: bool, callbacks: [i32; 3]| -> anyhow::Result<()> {
            assert_eq!(vm.invoke(get.clone(), &[script.clone()])?, boolean(enabled));
            assert_eq!(vm.invoke(active.clone(), &[script.clone()])?, boolean(live));
            for (name, n) in ["Awakes", "Enables", "Disables"].into_iter().zip(callbacks) {
                assert_eq!(vm.get_field(obj, name)?, Value::I32(n), "{version}: {name}");
            }
            assert_eq!(vm.get_field(obj, "IllegalCallbackState")?, Value::I32(0));
            Ok(())
        };
    read(&mut vm, true, true, [1, 1, 0])?;
    vm.invoke(set.clone(), &[script.clone(), Value::I32(1)])?;
    read(&mut vm, true, true, [1, 1, 0])?;
    vm.invoke(set.clone(), &[script.clone(), Value::I32(0)])?;
    read(&mut vm, false, false, [1, 1, 1])?;
    bind::core::set_active(&e, &mut vm, go, false)?;
    vm.invoke(set.clone(), &[script.clone(), Value::I32(1)])?;
    read(&mut vm, true, false, [1, 1, 1])?;
    bind::core::set_active(&e, &mut vm, go, true)?;
    read(&mut vm, true, true, [1, 2, 1])?;
    bind::core::set_active(&e, &mut vm, go, false)?;
    read(&mut vm, true, false, [1, 2, 2])?;

    let native = vm.find_method(core, TYPE, "set_enabled_Injected", 2)?;
    let transform = e.world()?.transform_of(go)?;
    for addr in [0, isize::MAX, transform as isize] {
        assert!(
            vm.invoke(native.clone(), &[Value::NativeInt(addr), Value::I32(0)])
                .is_err()
        );
    }
    vm.set_field(obj, "m_CachedPtr", Value::NativeInt(0))?;
    assert!(
        vm.invoke(native, &[Value::NativeInt(id as isize), Value::I32(0)])
            .is_err()
    );
    vm.set_field(obj, "m_CachedPtr", Value::NativeInt(id as isize))?;
    read(&mut vm, true, false, [1, 2, 2])?;
    println!(
        "{version}: real Behaviour flags through enable, inactive and resume, script callbacks 1/2/2"
    );
    Ok(())
}
