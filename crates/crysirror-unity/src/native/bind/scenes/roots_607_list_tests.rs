// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind::core::create_game_object, session};
use anyhow::{Context, Result};
use crysirror_dotnet::clr::{
    ObjectRef,
    heap::{Heap, HeapConfig},
    value::MethodHandle,
};
use std::path::PathBuf;

fn version(vm: &Runtime, list: ObjectRef) -> Result<i32> {
    let ObjectData::Instance { fields, .. } = vm.heap.get(list)? else {
        anyhow::bail!("fixture lost its caller list");
    };
    Ok(fields
        .iter()
        .find(|(f, _)| f.token == 0xff00_0002)
        .context("actual CLR list version field")?
        .1
        .as_i32()?)
}

fn snapshot(vm: &Runtime, list: ObjectRef) -> Result<(ObjectRef, usize, i32, Vec<Value>)> {
    let (backing, length) = vm.list_backing(list)?;
    Ok((
        backing,
        length,
        version(vm, list)?,
        vm.array_values(&Value::Object(backing))?,
    ))
}

#[test]
fn native_reference_list_publication_rejects_failure_before_mutation() -> Result<()> {
    let mut vm = Runtime::with_game_config(Default::default());
    vm.heap = Heap::with_config(HeapConfig {
        max_objects: Some(2),
    });
    let element = vm.builtin("System.Object");
    let mut ty = vm.builtin(LIST);
    ty.generic_args = vec![element.clone()].into();
    let out = vm.new_list(&ty, vec![Value::Null])?;
    let _out = vm.root(out)?;
    let before = snapshot(&vm, out)?;
    assert!(
        vm.list_replace_reference_output(out, &element, vec![Value::Null; 3])
            .is_err(),
        "an explicitly rejected allocation cannot publish"
    );
    assert_eq!(snapshot(&vm, out)?, before);
    let mut foreign = Runtime::with_game_config(Default::default());
    let other_element = foreign.builtin("System.Object");
    let other = foreign.new_object(&other_element)?;
    assert!(
        vm.list_replace_reference_output(out, &element, vec![Value::Object(other)])
            .is_err()
    );
    assert!(
        vm.list_replace_reference_output(out, &element, vec![Value::NativeInt(1)])
            .is_err()
    );
    assert_eq!(snapshot(&vm, out)?, before);
    vm.list_replace_reference_output(out, &element, vec![])?;
    assert_eq!(snapshot(&vm, out)?, (before.0, 0, before.2 + 1, before.3));
    Ok(())
}

#[test]
#[ignore = "requires the exact original Linux 6.7 framework and serialized BuildTarget"]
fn unity607_scene_root_list_typed_ownership_and_version() -> Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_SCENE_ROOT_LIST_FIXTURE").context("fixture")?);
    assert_eq!(
        fixture.file_name().and_then(|s| s.to_str()),
        Some("6000.7.0f1")
    );
    let dir = fixture.join("Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for file in [
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let p = dir.join(file);
        if p.is_file() {
            vm.load_assembly(&std::fs::read(p)?)?;
        }
    }
    let module = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine("6000.7.0f1", [1280, 720]);
    session::mount_test_assets(&e, &dir, "scene-list-607")?;
    let index = e.files()?.player_file("globalgamemanagers")?;
    e.bundles()?.resource_file = Some(index);
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(SCENE, LIST_IMPORT, 2, true));

    let scene_ty = vm.find_type(module, SCENE)?;
    let game_ty = vm.find_type(module, GAME)?;
    let mut list_ty = vm.builtin(LIST);
    list_ty.generic_args = vec![game_ty.clone()].into();
    let scene = |name, e: &Shared| -> Result<i32> {
        let mut w = e.world()?;
        let id = w.new_scene(name, "", -1);
        w.scene_mut(id).context("scene")?.loaded = true;
        w.active_scene = id;
        Ok(id)
    };
    let a = scene("Root A", &e)?;
    let parent = create_game_object(&e, &mut vm, None, "parent", false)?;
    let child = create_game_object(&e, &mut vm, None, "child", false)?;
    let sibling = create_game_object(&e, &mut vm, None, "sibling", false)?;
    {
        let mut w = e.world()?;
        let p = w.transform_of(parent)?;
        let c = w.transform_of(child)?;
        w.set_parent(c, Some(p), false)?;
        assert_eq!(w.roots(a), vec![parent, sibling]);
    }
    let b = scene("Root B", &e)?;
    let isolated = create_game_object(&e, &mut vm, None, "other scene", false)?;
    let empty = scene("Empty", &e)?;
    let values = |raw: &[i32]| -> Result<Vec<Value>> {
        let w = e.world()?;
        raw.iter().map(|&id| Ok(w.wrapper(id)?)).collect()
    };
    let owner_values = values(&[parent, sibling])?;
    let nested = values(&[child])?.remove(0);
    let other = values(&[isolated])?.remove(0);
    let public = MethodHandle::new(module, method(12010));
    let imported = MethodHandle::new(module, method(12031));
    let call_s = |vm: &mut Runtime, id| super::super::handle::scene_value(vm, scene_ty.clone(), id);
    let value_a = call_s(&mut vm, a)?;
    let value_b = call_s(&mut vm, b)?;
    let value_empty = call_s(&mut vm, empty)?;

    let short = vm.new_list(&list_ty, vec![nested.clone()])?;
    let _short = vm.root(short)?;
    let prev = snapshot(&vm, short)?;
    vm.invoke(public.clone(), &[value_a.clone(), Value::Object(short)])?;
    let grown = snapshot(&vm, short)?;
    assert_ne!(grown.0, prev.0);
    assert_eq!(grown.1, 2);
    assert_eq!(grown.2, prev.2 + 1);
    assert_eq!(grown.3, owner_values);
    let list = vm.new_list(&list_ty, vec![nested; 5])?;
    let _list = vm.root(list)?;
    let old = snapshot(&vm, list)?;
    vm.invoke(public.clone(), &[value_b.clone(), Value::Object(list)])?;
    let shrunk = snapshot(&vm, list)?;
    assert_eq!(
        shrunk,
        (
            old.0,
            1,
            old.2 + 1,
            vec![
                other.clone(),
                Value::Null,
                Value::Null,
                Value::Null,
                Value::Null
            ]
        )
    );
    // Put a valid guest reference beyond Count; the actual native converter
    // clears to Capacity, not merely the previous logical Count.
    vm.write_byref(
        &ManagedByRef::ArrayElement {
            array: old.0,
            index: 4,
        },
        other.clone(),
    )?;
    vm.invoke(public.clone(), &[value_a.clone(), Value::Object(list)])?;
    let after = snapshot(&vm, list)?;
    assert_eq!(
        after,
        (
            old.0,
            2,
            old.2 + 2,
            [owner_values, vec![Value::Null; 3]].concat()
        )
    );
    vm.invoke(public.clone(), &[value_empty, Value::Object(list)])?;
    assert_eq!(snapshot(&vm, list)?, after, "stock public zero-count guard");
    let invalid = call_s(&mut vm, 0)?;
    assert!(
        vm.invoke(public.clone(), &[invalid, Value::Object(list)])
            .is_err()
    );
    assert_eq!(snapshot(&vm, list)?, after);
    assert!(
        vm.invoke(
            imported.clone(),
            &[Value::NativeInt(a as isize), Value::Object(list)]
        )
        .is_err()
    );
    assert_eq!(snapshot(&vm, list)?, after);

    let handle_method = vm.find_method(module, SCENE, "get_handle", 0)?;
    let b_handle = vm
        .invoke(handle_method, &[value_b])?
        .context("original typed SceneHandle")?;
    let holder = vm.new_array(vm.find_type(module, HANDLE)?, vec![b_handle])?;
    let _holder = vm.root(holder)?;
    let byref = Value::ByRef(ManagedByRef::ArrayElement {
        array: holder,
        index: 0,
    });
    let mut wrong_ty = vm.builtin(LIST);
    wrong_ty.generic_args = vec![vm.builtin("System.Object")].into();
    let wrong = vm.new_list(&wrong_ty, vec![other])?;
    let _wrong = vm.root(wrong)?;
    let wrong_before = snapshot(&vm, wrong)?;
    assert!(
        vm.invoke(imported.clone(), &[byref.clone(), Value::Object(wrong)])
            .is_err()
    );
    assert_eq!(snapshot(&vm, wrong)?, wrong_before);
    e.world()?.scenes.retain(|s| s.handle != b);
    assert!(vm.invoke(imported, &[byref, Value::Object(list)]).is_err());
    assert_eq!(snapshot(&vm, list)?, after);
    println!(
        "exact backing identity/capacity; single version per fill; entire spare tail cleared; invalid Scene, List<T> and raw handle never publish"
    );
    Ok(())
}
