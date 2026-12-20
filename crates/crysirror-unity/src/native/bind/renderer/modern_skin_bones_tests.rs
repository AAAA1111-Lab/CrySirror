// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact recent original Unity Linux Mono modules"]
fn original_skinned_renderer_bone_array_preserves_order_and_identity() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let path = dir.join(name);
        if path.is_file() {
            vm.load_assembly(&fs::read(path)?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let transform = vm.find_type(asm, TRANSFORM)?;
    let renderer = vm.find_type(asm, OWNER)?;
    let scene = e.world()?.new_scene("Rig", "Rig.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Skin", false)?;
    let id = bind::core::add_component(&e, &mut vm, go, &renderer)?;
    let instance = e.world()?.wrapper(id)?;
    let mut bones = Vec::new();
    for name in ["Bone A", "Bone B"] {
        let go = bind::core::create_game_object(&e, &mut vm, None, name, false)?;
        let world = e.world()?;
        bones.push(world.wrapper(world.transform_of(go)?)?);
    }
    bones.insert(1, Value::Null);
    let array = Value::Object(vm.new_array(transform, bones.clone())?);
    let setter = vm.find_method(asm, OWNER, "set_bones", 1)?;
    let getter = vm.find_method(asm, OWNER, "get_bones", 0)?;
    for method in [&setter, &getter] {
        assert!(vm.assembly(asm)?.method(method.token)?.body.is_some());
    }
    vm.invoke(setter.clone(), &[instance.clone(), array])?;
    let first = vm
        .invoke(getter.clone(), std::slice::from_ref(&instance))?
        .context("original returned Transform array")?;
    assert_eq!(vm.array_values(&first)?, bones);
    let _root = vm.root(first.as_object()?)?;
    vm.collect_garbage()?;
    let second = vm
        .invoke(getter.clone(), std::slice::from_ref(&instance))?
        .context("original returned Transform array after GC")?;
    assert_ne!(first, second);
    assert_eq!(vm.array_values(&second)?, bones);
    vm.invoke(setter, &[instance.clone(), Value::Null])?;
    let empty = vm.invoke(getter, &[instance])?.context("empty bones")?;
    assert!(vm.array_values(&empty)?.is_empty());
    Ok(())
}
