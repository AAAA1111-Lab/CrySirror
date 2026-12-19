// SPDX-License-Identifier: MPL-2.0
//! Stock Linux 6.7 Scene.GetRootGameObjects fills caller-owned arrays and lists.
use super::handle::{HANDLE, SCENE, SceneHandleLayout};
use crate::native::{R, Shared, bind::props::mono6::matches_call, host};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, heap::ObjectData, metadata::TypeSig, runtime::MethodKey,
    value::ManagedByRef,
};
use std::sync::Arc;

const CORE_MVID: u128 = 0x11e8b35fc869ae884484aa3113cf12a7;
const GAME: &str = "UnityEngine.GameObject";
const PUBLIC: &str = "GetRootGameObjects";
const BRIDGE: &str = "GetRootGameObjectsInternalArray";
const IMPORT: &str = "GetRootGameObjectsInternalArray_Injected";

fn method(row: u32) -> u32 {
    0x0600_0000 | row
}

fn profile(vm: &Runtime, e: &Shared) -> Option<(usize, TypeHandle, SceneHandleLayout)> {
    if e.unity_version != "6000.7.0f1" {
        return None;
    }
    let settings = e.bundles().ok()?.resource_file?;
    if e.files().ok()?.files.get(settings)?.file.platform != 24 {
        return None;
    }
    let (module, a) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && u128::from_le_bytes(a.module_version_id) == CORE_MVID
    })?;
    let scene = vm.find_type(module, SCENE).ok()?;
    let game = vm.find_type(module, GAME).ok()?;
    let (_, Some(handle)) = SceneHandleLayout::from_scene(vm, &scene).ok()? else {
        return None;
    };
    if [scene.assembly, game.assembly, handle.ty.assembly] != [module; 3] {
        return None;
    }
    let array = TypeSig::SzArray(Box::new(TypeSig::Class(game.token)));
    let shape = TypeSig::ValueType(handle.ty.token);
    let out = [TypeSig::ByRef(Box::new(shape.clone())), array.clone()];
    let imported = a.method(method(12032)).ok()?;
    let managed = a.method(method(11987)).ok()?;
    let public = a.method(method(12009)).ok()?;
    let bridge_call = [
        &[0x0f, 0x00, 0x03, 0x28][..],
        &imported.token.to_le_bytes(),
        &[0x2a],
    ]
    .concat();
    let public_call = [&[0x28][..], &managed.token.to_le_bytes()].concat();
    if [imported.owner, managed.owner, public.owner] != [scene.token; 3]
        || imported.name != IMPORT
        || imported.flags & 7 != 1
        || !matches_call(imported, &out, &TypeSig::Void)
        || managed.name != BRIDGE
        || managed.flags & 7 != 1
        || managed.signature.has_this
        || managed.signature.params != [shape, array.clone()]
        || managed.signature.return_type != TypeSig::Void
        || !managed
            .body
            .as_ref()
            .is_some_and(|il| il.code == bridge_call)
        || public.name != PUBLIC
        || public.flags & 7 != 6
        || !public.signature.has_this
        || !public.signature.params.is_empty()
        || public.signature.return_type != array
        || !public
            .body
            .as_ref()
            .is_some_and(|il| il.code.windows(5).any(|w| w == public_call))
    {
        return None;
    }
    Some((module, game, handle))
}

const LIST_IMPORT: &str = "GetRootGameObjectsInternalList_Injected";
const LIST_BRIDGE: &str = "GetRootGameObjectsInternalList";
const LIST: &str = "System.Collections.Generic.List`1";

fn list_call(
    vm: &Runtime,
    module: usize,
    game: &TypeHandle,
    handle: &SceneHandleLayout,
) -> Option<TypeSig> {
    let a = vm.assembly(module).ok()?;
    let scene = vm.find_type(module, SCENE).ok()?;
    let list = TypeSig::GenericInst {
        is_value_type: false,
        base: 0x0100_002f,
        args: vec![TypeSig::Class(game.token)],
    };
    if a.type_name(0x0100_002f).ok()?.as_str() != LIST {
        return None;
    }
    let shape = TypeSig::ValueType(handle.ty.token);
    let out = [TypeSig::ByRef(Box::new(shape.clone())), list.clone()];
    let imported = a.method(method(12031)).ok()?;
    let managed = a.method(method(11986)).ok()?;
    let public = a.method(method(12010)).ok()?;
    let bridge_call = [
        &[0x0f, 0x00, 0x03, 0x28][..],
        &imported.token.to_le_bytes(),
        &[0x2a],
    ]
    .concat();
    let public_call = [&[0x28][..], &managed.token.to_le_bytes()].concat();
    if [imported.owner, managed.owner, public.owner] != [scene.token; 3]
        || imported.name != LIST_IMPORT
        || imported.flags & 7 != 1
        || !matches_call(imported, &out, &TypeSig::Void)
        || managed.name != LIST_BRIDGE
        || managed.flags & 7 != 1
        || managed.signature.has_this
        || managed.signature.params != [shape, list.clone()]
        || managed.signature.return_type != TypeSig::Void
        || !managed
            .body
            .as_ref()
            .is_some_and(|il| il.code == bridge_call)
        || public.name != PUBLIC
        || public.flags & 7 != 6
        || !public.signature.has_this
        || public.signature.params != [list.clone()]
        || public.signature.return_type != TypeSig::Void
        || !public
            .body
            .as_ref()
            .is_some_and(|il| il.code.windows(5).any(|w| w == public_call))
    {
        return None;
    }
    Some(list)
}

fn roots(e: &Shared, game: &TypeHandle, scene: i32) -> R<Vec<Value>> {
    let w = e.world()?;
    let scene_info = w
        .scene(scene)
        .ok_or_else(|| host("Scene roots: unknown scene"))?;
    if !scene_info.loaded {
        return Err(host("Scene roots: scene not loaded"));
    }
    scene_info
        .roots
        .iter()
        .map(|&id| {
            if w.go(id)?.scene != scene
                || w.tr(w.transform_of(id)?)?.parent.is_some()
                || &w.obj(id)?.ty != game
            {
                return Err(host("Scene roots: inconsistent root membership"));
            }
            w.wrapper(id)
        })
        .collect()
}

fn fill(
    vm: &mut Runtime,
    e: &Shared,
    game: &TypeHandle,
    handle: &SceneHandleLayout,
    args: &[Value],
) -> R<Option<Value>> {
    let [id, destination] = args else {
        return Err(host("Scene roots array requires two arguments"));
    };
    let scene = handle.read_ref(vm, id)?;
    let destination = destination.as_object()?;
    let roots = roots(e, game, scene)?;
    let ObjectData::Array {
        element_type,
        lengths,
        lower_bounds,
        elements,
    } = vm.heap.get(destination)?
    else {
        return Err(host("Scene roots: GameObject[] output required"));
    };
    if element_type != game
        || lengths.as_slice() != [roots.len()]
        || lower_bounds.as_slice() != [0]
        || elements.len() != roots.len()
    {
        return Err(host(
            "Scene roots: caller array does not match the exact element type and root count",
        ));
    }
    for (index, root) in roots.into_iter().enumerate() {
        vm.write_byref(
            &ManagedByRef::ArrayElement {
                array: destination,
                index,
            },
            root,
        )?;
    }
    Ok(None)
}

fn fill_list(
    vm: &mut Runtime,
    e: &Shared,
    game: &TypeHandle,
    handle: &SceneHandleLayout,
    args: &[Value],
) -> R<Option<Value>> {
    let [id, destination] = args else {
        return Err(host("Scene roots list requires two arguments"));
    };
    let scene = handle.read_ref(vm, id)?;
    let roots = roots(e, game, scene)?;
    // The original managed wrapper has no null guard. Its native output
    // marshaler discards its temporary result if there is no list.
    if *destination != Value::Null {
        vm.list_replace_reference_output(destination.as_object()?, game, roots)?;
    }
    Ok(None)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((module, game, handle)) = profile(vm, e) else {
        return;
    };
    let handle_param = format!("{HANDLE}&");
    let handle = Arc::new(handle);
    if !vm.has_any_binding(SCENE, IMPORT, 2, true) {
        let (e, game, handle) = (e.clone(), game.clone(), handle.clone());
        vm.bind(
            MethodKey::new(
                SCENE,
                IMPORT,
                &[&handle_param, "UnityEngine.GameObject[]"],
                true,
            ),
            move |vm, args| fill(vm, &e, &game, &handle, args),
        );
    }
    if vm.has_any_binding(SCENE, LIST_IMPORT, 2, true) {
        return;
    }
    let Some(list) = list_call(vm, module, &game, &handle) else {
        return;
    };
    let Ok(list) = vm.signature_type(module, &list, &[], &[]) else {
        return;
    };
    let Ok(label) = vm.type_name(&list) else {
        return;
    };
    if label != format!("{LIST}[{GAME}]") {
        return;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(SCENE, LIST_IMPORT, &[&handle_param, &label], true),
        move |vm, args| fill_list(vm, &e, &game, &handle, args),
    );
}

#[test]
#[ignore = "requires exact 6000.7 original Linux Mono framework and scene assets"]
fn unity607_scene_root_array_typed_output_and_membership() -> anyhow::Result<()> {
    use crate::native::{bind::core::create_game_object, session};
    use anyhow::Context;
    use std::{path::PathBuf, sync::Arc};
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_SCENE_ROOT_ARRAY_FIXTURE").context("fixture")?);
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
    session::mount_test_assets(&e, &dir, "scene-array-607")?;
    let index = e.files()?.player_file("globalgamemanagers")?;
    e.bundles()?.resource_file = Some(index);
    let target = |platform| -> anyhow::Result<()> {
        let mut files = e.files()?;
        Arc::get_mut(&mut files.files[index].file)
            .context("test owned asset")?
            .platform = platform;
        Ok(())
    };
    target(19)?;
    install(&mut vm, &e);
    assert!(!vm.has_any_binding(SCENE, IMPORT, 2, true));
    assert!(!vm.has_any_binding(SCENE, LIST_IMPORT, 2, true));
    target(24)?;
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(SCENE, IMPORT, 2, true));
    assert!(vm.has_any_binding(SCENE, LIST_IMPORT, 2, true));
    let scene_ty = vm.find_type(module, SCENE)?;
    let game_ty = vm.find_type(module, GAME)?;
    let sh_ty = vm.find_type(module, HANDLE)?;
    let scene = {
        let mut w = e.world()?;
        let h = w.new_scene("Root test", "", -1);
        w.scene_mut(h).unwrap().loaded = true;
        w.active_scene = h;
        h
    };
    let parent = create_game_object(&e, &mut vm, None, "parent", false)?;
    let child = create_game_object(&e, &mut vm, None, "child", false)?;
    let other = create_game_object(&e, &mut vm, None, "other", false)?;
    {
        let mut w = e.world()?;
        let p = w.transform_of(parent)?;
        let c = w.transform_of(child)?;
        w.set_parent(c, Some(p), false)?;
        assert_eq!(w.roots(scene), vec![parent, other]);
    }
    let parent_ref = e.world()?.wrapper(parent)?;
    let other_ref = e.world()?.wrapper(other)?;
    let child_ref = e.world()?.wrapper(child)?;
    let arg = super::handle::scene_value(&vm, scene_ty, scene)?;
    let native = vm.find_method(module, SCENE, IMPORT, 2)?;
    let public = vm.find_method(module, SCENE, PUBLIC, 0)?;
    let handle = vm.find_method(module, SCENE, "get_handle", 0)?;
    let Value::Object(out) = vm
        .invoke(public, std::slice::from_ref(&arg))?
        .context("original root array")?
    else {
        anyhow::bail!("public root query did not return a CLR vector")
    };
    assert_eq!(
        vm.array_values(&Value::Object(out))?,
        vec![parent_ref.clone(), other_ref.clone()]
    );
    let arg = vm
        .invoke(handle, &[arg])?
        .context("original typed scene handle")?;
    let holder = vm.new_array(sh_ty.clone(), vec![arg])?;
    let _h = vm.root(holder)?;
    let byref = Value::ByRef(ManagedByRef::ArrayElement {
        array: holder,
        index: 0,
    });
    let as_value = |x| Value::Object(x);
    let short = vm.new_array(game_ty.clone(), vec![child_ref.clone()])?;
    let _short = vm.root(short)?;
    assert!(
        vm.invoke(native.clone(), &[byref.clone(), as_value(short)])
            .is_err()
    );
    assert_eq!(vm.array_values(&as_value(short))?, vec![child_ref.clone()]);
    let string_type = vm.builtin("System.String");
    let wrong = vm.new_array(string_type, vec![Value::Null; 2])?;
    let _wrong = vm.root(wrong)?;
    assert!(
        vm.invoke(native.clone(), &[byref.clone(), as_value(wrong)])
            .is_err()
    );
    assert_eq!(vm.array_values(&as_value(wrong))?, vec![Value::Null; 2]);
    let valid = vm.new_array(game_ty, vec![child_ref.clone(); 2])?;
    let _valid = vm.root(valid)?;
    assert!(
        vm.invoke(
            native.clone(),
            &[Value::NativeInt(scene as isize), as_value(valid)]
        )
        .is_err()
    );
    assert_eq!(vm.array_values(&as_value(valid))?, vec![child_ref; 2]);
    vm.invoke(native.clone(), &[byref.clone(), as_value(valid)])?;
    assert_eq!(
        vm.array_values(&as_value(valid))?,
        vec![parent_ref.clone(), other_ref.clone()]
    );
    e.world()?.scenes.retain(|s| s.handle != scene);
    assert!(vm.invoke(native, &[byref, as_value(valid)]).is_err());
    assert_eq!(
        vm.array_values(&as_value(valid))?,
        vec![parent_ref, other_ref]
    );
    println!(
        "actual parent/sibling wrappers, child exclusion, exact owned vector, wrong element/size/target and retired scene reject"
    );
    Ok(())
}

#[cfg(test)]
#[path = "roots_607_list_tests.rs"]
mod root_list_607_tests;

#[cfg(test)]
#[path = "roots_607_array_smoke.rs"]
mod array_smoke;

#[cfg(test)]
#[path = "roots_607_list_smoke.rs"]
mod list_smoke;
