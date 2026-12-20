// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind::core::create_game_object, session};
use anyhow::{Context, Result};
use crysirror_dotnet::clr::{MethodHandle, value::ManagedByRef};
use std::{path::PathBuf, sync::Arc};

#[test]
#[ignore = "requires exact Unity Mono Linux player modules and serialized target"]
fn unity_mono_move_scene_typed_owner_and_child_guard() -> Result<()> {
    let path = PathBuf::from(std::env::var_os("UNITY_SCENE_MOVE_FIXTURE").context("fixture")?);
    let version = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("version")?;
    let dir = path.join("Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for m in [
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let p = dir.join(m);
        if p.is_file() {
            vm.load_assembly(&std::fs::read(p)?)?;
        }
    }
    let assembly = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let (_, _, _, method) = *PROFILES
        .iter()
        .find(|p| p.0 == version)
        .context("exact profile")?;
    let imported = MethodHandle::new(assembly, 0x0600_0000 | method);
    let e = session::empty_engine(version, [320, 180]);
    session::mount_test_assets(&e, &dir, "scene-move")?;
    let k = e.files()?.player_file("globalgamemanagers")?;
    e.bundles()?.resource_file = Some(k);
    let tag = |raw| -> Result<()> {
        let mut files = e.files()?;
        Arc::get_mut(&mut files.files[k].file)
            .context("test asset")?
            .platform = raw;
        Ok(())
    };
    tag(19)?;
    assert!(original(&vm, &e).is_none());
    install(&mut vm, &e);
    assert!(!vm.has_any_binding(OWNER, IMPORT, 2, true));
    tag(24)?;
    assert!(original(&vm, &e).is_some());
    install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, IMPORT, 2, true));

    let new_scene = |name, loaded, e: &Engine| -> Result<i32> {
        let mut w = e.world()?;
        let id = w.new_scene(name, "", -1);
        w.scene_mut(id).context("scene")?.loaded = loaded;
        w.active_scene = id;
        Ok(id)
    };
    let a = new_scene("A", true, &e)?;
    let parent = create_game_object(&e, &mut vm, None, "moving", false)?;
    let child = create_game_object(&e, &mut vm, None, "nested", false)?;
    let stationary = create_game_object(&e, &mut vm, None, "stays A", false)?;
    let parent_transform = {
        let mut w = e.world()?;
        let p = w.transform_of(parent)?;
        let c = w.transform_of(child)?;
        w.set_parent(c, Some(p), false)?;
        p
    };
    let b = new_scene("B", true, &e)?;
    let unrelated = create_game_object(&e, &mut vm, None, "stays B", false)?;
    let not_loaded = new_scene("Not loaded", false, &e)?;
    let scene_ty = vm.find_type(assembly, SCENE)?;
    let content = [b, not_loaded, 0]
        .into_iter()
        .map(|h| super::super::handle::scene_value(&vm, scene_ty.clone(), h))
        .collect::<R<Vec<_>>>()?;
    let arr = vm.new_array(scene_ty, content)?;
    let _arr = vm.root(arr)?;
    let target = |i| {
        Value::ByRef(ManagedByRef::ArrayElement {
            array: arr,
            index: i,
        })
    };
    let raw = |id: i32| Value::NativeInt(id as isize);
    let stable = || -> Result<()> {
        let w = e.world()?;
        assert_eq!(w.roots(a), vec![parent, stationary]);
        assert_eq!(w.roots(b), vec![unrelated]);
        assert_eq!(w.go(child)?.scene, a);
        assert_eq!(w.active_scene, not_loaded);
        Ok(())
    };

    let child_error = vm
        .invoke(imported.clone(), &[raw(child), target(0)])
        .unwrap_err();
    assert!(
        child_error
            .to_string()
            .contains("Gameobject is not a root in a scene")
    );
    let target_error = vm
        .invoke(imported.clone(), &[raw(parent), target(1)])
        .unwrap_err();
    assert!(
        target_error
            .to_string()
            .contains("Destination scene is not loaded")
    );
    let invalid_error = vm
        .invoke(imported.clone(), &[raw(parent), target(2)])
        .unwrap_err();
    assert!(
        invalid_error
            .to_string()
            .contains("Destination scene is not valid")
    );
    assert!(
        vm.invoke(imported.clone(), &[raw(parent_transform), target(0)])
            .is_err()
    );
    assert!(
        vm.invoke(
            imported.clone(),
            &[raw(parent), Value::NativeInt(b as isize)]
        )
        .is_err()
    );
    let parent_wrapper = e.world()?.wrapper(parent)?.as_object()?;
    vm.set_field(parent_wrapper, "m_CachedPtr", Value::NativeInt(1))?;
    assert!(
        vm.invoke(imported.clone(), &[raw(parent), target(0)])
            .is_err()
    );
    vm.set_field(parent_wrapper, "m_CachedPtr", raw(parent))?;
    stable()?;

    vm.invoke(imported.clone(), &[raw(parent), target(0)])?;
    vm.invoke(imported, &[raw(parent), target(0)])?;
    {
        let w = e.world()?;
        assert_eq!(w.roots(a), vec![stationary]);
        assert_eq!(w.roots(b), vec![unrelated, parent]);
        assert_eq!(w.go(parent)?.scene, b);
        assert_eq!(w.go(child)?.scene, b);
        assert_eq!(w.tr(w.transform_of(child)?)?.parent, Some(parent_transform));
        assert_eq!(w.wrapper(parent)?.as_object()?, parent_wrapper);
        assert_eq!(w.active_scene, not_loaded);
    }
    println!(
        "{version}: exact owner-only transfer, preserved nested roots/wrappers and target, all rejected inputs left state unchanged"
    );
    Ok(())
}
