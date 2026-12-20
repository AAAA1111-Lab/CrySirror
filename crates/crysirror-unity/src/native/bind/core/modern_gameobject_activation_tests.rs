// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact modern standalone Linux Mono modules and authored BehaviourGate script"]
fn original_gameobject_parent_activation_keeps_local_state_and_real_callbacks() -> anyhow::Result<()>
{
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
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(OWNER, "SetActive_Injected", 2, true));

    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let scene = e
        .world()?
        .new_scene("Activation Hierarchy", "ActivationHierarchy.unity", 0);
    e.world()?.active_scene = scene;
    let parent = bind::core::create_game_object(&e, &mut vm, None, "Parent", false)?;
    let child = bind::core::create_game_object(&e, &mut vm, None, "Child", false)?;
    let (pt, ct) = {
        let w = e.world()?;
        (w.transform_of(parent)?, w.transform_of(child)?)
    };
    e.world()?.set_parent(ct, Some(pt), false)?;
    let script_id = bind::core::add_component(&e, &mut vm, child, &script_ty)?;
    let script = e.world()?.wrapper(script_id)?.as_object()?;
    let parent_v = e.world()?.wrapper(parent)?;
    let child_v = e.world()?.wrapper(child)?;
    let modern = vm.find_method(core, OWNER, "SetActive", 1)?;
    let legacy = vm.find_method(core, OWNER, "set_active", 1)?;
    let self_bit = vm.find_method(core, OWNER, "get_activeSelf", 0)?;
    let hierarchy = vm.find_method(core, OWNER, "get_activeInHierarchy", 0)?;
    let legacy_get = vm.find_method(core, OWNER, "get_active", 0)?;
    for h in [&modern, &legacy, &self_bit, &hierarchy, &legacy_get] {
        assert!(vm.assembly(core)?.method(h.token)?.body.is_some());
    }

    let observe = |vm: &mut Runtime,
                   local: bool,
                   live: bool,
                   enters: i32,
                   exits: i32|
     -> anyhow::Result<()> {
        assert_eq!(
            vm.invoke(self_bit.clone(), &[child_v.clone()])?,
            boolean(local)
        );
        assert_eq!(
            vm.invoke(hierarchy.clone(), &[child_v.clone()])?,
            boolean(live)
        );
        assert_eq!(
            vm.invoke(legacy_get.clone(), &[child_v.clone()])?,
            boolean(live)
        );
        assert_eq!(vm.get_field(script, "Awakes")?, Value::I32(1));
        assert_eq!(vm.get_field(script, "Enables")?, Value::I32(enters));
        assert_eq!(vm.get_field(script, "Disables")?, Value::I32(exits));
        assert_eq!(vm.get_field(script, "IllegalCallbackState")?, Value::I32(0));
        Ok(())
    };
    observe(&mut vm, true, true, 1, 0)?;
    vm.invoke(modern.clone(), &[parent_v.clone(), Value::I32(0)])?;
    observe(&mut vm, true, false, 1, 1)?;
    vm.invoke(legacy.clone(), &[child_v.clone(), Value::I32(0)])?;
    observe(&mut vm, false, false, 1, 1)?;
    vm.invoke(modern.clone(), &[parent_v, Value::I32(1)])?;
    observe(&mut vm, false, false, 1, 1)?;
    vm.invoke(legacy, &[child_v.clone(), Value::I32(1)])?;
    observe(&mut vm, true, true, 2, 1)?;
    vm.invoke(modern, &[child_v.clone(), Value::I32(1)])?;
    observe(&mut vm, true, true, 2, 1)?;

    let native = vm.find_method(core, OWNER, "SetActive_Injected", 2)?;
    for bad in [0, isize::MAX, ct as isize, script_id as isize] {
        assert!(
            vm.invoke(native.clone(), &[Value::NativeInt(bad), Value::I32(0)])
                .is_err()
        );
    }
    observe(&mut vm, true, true, 2, 1)?;
    println!(
        "{version}: original modern/obsolete GameObject activation through local and inherited bits, callbacks 1/2/1"
    );
    Ok(())
}
