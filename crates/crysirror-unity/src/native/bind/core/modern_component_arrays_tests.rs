// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, lifecycle, session};
use anyhow::Context;
use crysirror_dotnet::clr::MethodHandle;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact original standalone Unity Mono managed modules"]
fn original_local_component_arrays_and_lists_share_live_ordered_owner() -> anyhow::Result<()> {
    let v = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(name).is_file() {
            vm.load_assembly(&fs::read(dir.join(name))?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let go = vm.find_type(asm, GAME_OBJECT)?;
    let component = vm.find_type(asm, COMPONENT)?;
    let camera = vm.find_type(asm, "UnityEngine.Camera")?;
    let light = vm.find_type(asm, "UnityEngine.Light")?;
    let owner = session::empty_engine_for_target(&v, [640, 480], Some(24));
    let wrong = session::empty_engine_for_target(&v, [640, 480], Some(19));
    super::super::install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(GAME_OBJECT, GO_QUERY, 7, true));
    assert!(!vm.has_any_binding(COMPONENT, C_LIST, 3, true));
    bind::install(&mut vm, &owner);
    assert!(vm.has_any_binding(GAME_OBJECT, GO_QUERY, 7, true));
    assert!(vm.has_any_binding(COMPONENT, C_LIST, 3, true));
    let scene = owner
        .world()?
        .new_scene("Typed collections", "Owner.unity", 0);
    owner.world()?.active_scene = scene;
    let root = bind::core::create_game_object(&owner, &mut vm, None, "Root", false)?;
    let outsider = bind::core::create_game_object(&owner, &mut vm, None, "Other", false)?;
    let cam = bind::core::add_component(&owner, &mut vm, root, &camera)?;
    let lamp = bind::core::add_component(&owner, &mut vm, root, &light)?;
    let other_cam = bind::core::add_component(&owner, &mut vm, outsider, &camera)?;
    let (go_obj, cam_obj, lamp_obj, tr_obj, other_obj) = {
        let w = owner.world()?;
        (
            w.wrapper(root)?,
            w.wrapper(cam)?,
            w.wrapper(lamp)?,
            w.wrapper(w.transform_of(root)?)?,
            w.wrapper(other_cam)?,
        )
    };
    let state = vm.find_method(asm, GAME_OBJECT, "SetActive", 1)?;
    vm.invoke(state, &[go_obj.clone(), Value::I32(0)])?;
    let all = |vm: &mut Runtime, own: &TypeHandle, ty: &str| -> anyhow::Result<MethodHandle> {
        let t = vm.builtin("System.Type");
        let get = vm.find_method_by_signature(own, "GetComponents", &[t])?;
        assert!(vm.assembly(asm)?.method(get.token)?.body.is_some(), "{ty}");
        Ok(get)
    };
    let c_type = Value::Object(vm.type_object(&component)?);
    let cam_type = Value::Object(vm.type_object(&camera)?);
    let ordered = [tr_obj, cam_obj.clone(), lamp_obj.clone()];
    for (ty, obj, name) in [
        (go.clone(), go_obj.clone(), GAME_OBJECT),
        (component.clone(), lamp_obj.clone(), COMPONENT),
    ] {
        let method = all(&mut vm, &ty, name)?;
        let result = vm
            .invoke(method.clone(), &[obj.clone(), c_type.clone()])?
            .context("original Component[]")?;
        let array_ty = vm.runtime_type(&result)?;
        assert_eq!(vm.array_element_type(&array_ty), Some(component.clone()));
        assert_eq!(vm.array_values(&result)?, ordered);
        let filtered = vm
            .invoke(method, &[obj, cam_type.clone()])?
            .context("original filtered Component[]")?;
        let array_ty = vm.runtime_type(&filtered)?;
        assert_eq!(vm.array_element_type(&array_ty), Some(component.clone()));
        assert_eq!(vm.array_values(&filtered)?, [cam_obj.clone()]);
    }

    let generic = |vm: &Runtime,
                   owner: &TypeHandle,
                   arity: usize,
                   output: bool|
     -> anyhow::Result<MethodHandle> {
        let module = vm.assembly(asm)?;
        let token = module
            .type_def(owner.token)?
            .methods
            .iter()
            .copied()
            .find(|&token| {
                module.method(token).is_ok_and(|d| {
                    d.name == "GetComponents"
                        && d.signature.generic_arity == 1
                        && d.signature.params.len() == arity
                        && d.signature.return_type.is_void() != output
                        && d.body.is_some()
                })
            })
            .context("original closed GetComponents<T>")?;
        let mut m = MethodHandle::new(asm, token);
        m.method_args = vec![camera.clone()].into();
        Ok(m)
    };
    let method = generic(&vm, &go, 0, true)?;
    let typed = vm
        .invoke(method.clone(), std::slice::from_ref(&go_obj))?
        .context("original Camera[]")?;
    let array_ty = vm.runtime_type(&typed)?;
    assert_eq!(vm.array_element_type(&array_ty), Some(camera.clone()));
    assert_eq!(vm.array_values(&typed)?, [cam_obj.clone()]);
    let mut list_type = vm.builtin("System.Collections.Generic.List`1");
    list_type.generic_args = vec![camera.clone()].into();
    let list = vm.new_list(&list_type, vec![other_obj.clone(), other_obj.clone()])?;
    let _list = vm.root(list)?;
    let get_list = generic(&vm, &go, 1, false)?;
    assert_eq!(
        vm.invoke(get_list, &[go_obj.clone(), Value::Object(list)])?,
        None
    );
    let (backing, len) = vm.list_backing(list)?;
    assert_eq!(len, 1);
    assert_eq!(vm.array_values(&Value::Object(backing))?[0], cam_obj);
    // Real Component GameObject owner via the non-generic overload. The
    // separate UnsafeUtility.As generic-list wrapper is not claimed here.
    list_type.generic_args = vec![component.clone()].into();
    let list = vm.new_list(&list_type, vec![other_obj, lamp_obj.clone()])?;
    let _list = vm.root(list)?;
    for (ty, obj) in [(go, go_obj.clone()), (component, lamp_obj.clone())] {
        let module = vm.assembly(asm)?;
        let token = module
            .type_def(ty.token)?
            .methods
            .iter()
            .copied()
            .find(|&t| {
                module.method(t).is_ok_and(|m| {
                    m.name == "GetComponents"
                        && m.signature.generic_arity == 0
                        && m.signature.params.len() == 2
                        && m.signature.return_type.is_void()
                        && m.body.is_some()
                })
            })
            .context("original non-generic GetComponents(Type, List<Component>)")?;
        let method = MethodHandle::new(asm, token);
        assert_eq!(
            vm.invoke(method, &[obj, cam_type.clone(), Value::Object(list)])?,
            None
        );
        let (backing, len) = vm.list_backing(list)?;
        assert_eq!(len, 1);
        assert_eq!(vm.array_values(&Value::Object(backing))?[0], cam_obj);
    }
    lifecycle::destroy_now(&owner, &mut vm, cam)?;
    let typed = vm
        .invoke(method, std::slice::from_ref(&go_obj))?
        .context("empty typed array after retirement")?;
    let array_ty = vm.runtime_type(&typed)?;
    assert_eq!(vm.array_element_type(&array_ty), Some(camera));
    assert!(vm.array_values(&typed)?.is_empty());
    println!(
        "{v}: original local GetComponents CIL preserves exact component order, typed arrays, list identity and live removal"
    );
    Ok(())
}

#[test]
#[ignore = "requires exact original standalone Unity Mono managed modules"]
fn original_recursive_component_collections_follow_real_activity_and_order() -> anyhow::Result<()> {
    let v = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(name).is_file() {
            vm.load_assembly(&fs::read(dir.join(name))?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine_for_target(&v, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let scene = e
        .world()?
        .new_scene("Recursive collections", "Hierarchy.unity", 0);
    e.world()?.active_scene = scene;
    let go = vm.find_type(asm, GAME_OBJECT)?;
    let component = vm.find_type(asm, COMPONENT)?;
    let camera = vm.find_type(asm, "UnityEngine.Camera")?;
    let mut nodes = Vec::new();
    for label in [
        "Active ancestor",
        "Inactive root",
        "Active local child",
        "Deep active",
        "Inactive local branch",
        "Skipped leaf",
    ] {
        nodes.push(bind::core::create_game_object(
            &e, &mut vm, None, label, false,
        )?);
    }
    {
        let mut w = e.world()?;
        for (child, parent) in [(1, 0), (2, 1), (3, 2), (4, 1), (5, 4)] {
            let trg = w.transform_of(nodes[child])?;
            let par = w.transform_of(nodes[parent])?;
            w.set_parent(trg, Some(par), false)?;
        }
    }
    let mut cameras = Vec::new();
    let mut owners = Vec::new();
    for &id in &nodes {
        let c = bind::core::add_component(&e, &mut vm, id, &camera)?;
        cameras.push(e.world()?.wrapper(c)?);
        owners.push(e.world()?.wrapper(id)?);
    }
    let active = vm.find_method(asm, GAME_OBJECT, "SetActive", 1)?;
    vm.invoke(active.clone(), &[owners[1].clone(), Value::I32(0)])?;
    vm.invoke(active, &[owners[4].clone(), Value::I32(0)])?;
    let chosen = Value::Object(vm.type_object(&camera)?);
    let a = vm.builtin("System.Type");
    let b = vm.builtin("System.Boolean");
    let signature = &[a, b];
    for (meth, start, selected, all) in [
        (
            "GetComponentsInChildren",
            1,
            &[1, 2, 3][..],
            &[1, 2, 3, 4, 5][..],
        ),
        ("GetComponentsInParent", 3, &[0][..], &[3, 2, 1, 0][..]),
    ] {
        let direct = vm.find_method_by_signature(&go, meth, signature)?;
        let from_component = vm.find_method_by_signature(&component, meth, signature)?;
        let generic = {
            let module = vm.assembly(asm)?;
            let token = module
                .type_def(go.token)?
                .methods
                .iter()
                .copied()
                .find(|&token| {
                    module.method(token).is_ok_and(|def| {
                        def.name == meth
                            && def.signature.generic_arity == 1
                            && def.signature.params.len() == 2
                            && def.signature.return_type.is_void()
                            && def.body.is_some()
                    })
                })
                .context("original hierarchy list method")?;
            let mut h = MethodHandle::new(asm, token);
            h.method_args = vec![camera.clone()].into();
            h
        };
        let mut lty = vm.builtin("System.Collections.Generic.List`1");
        lty.generic_args = vec![camera.clone()].into();
        let list = vm.new_list(&lty, vec![cameras[0].clone(); 8])?;
        let _list = vm.root(list)?;
        for (flag, indices) in [(0, selected), (1, all)] {
            let expected: Vec<_> = indices.iter().map(|&idx| cameras[idx].clone()).collect();
            for (method, receiver) in [
                (&direct, &owners[start]),
                (&from_component, &cameras[start]),
            ] {
                assert!(vm.assembly(asm)?.method(method.token)?.body.is_some());
                let array = vm
                    .invoke(
                        method.clone(),
                        &[receiver.clone(), chosen.clone(), Value::I32(flag)],
                    )?
                    .context("original recursive component array")?;
                assert_eq!(vm.array_values(&array)?, expected, "{meth} flag={flag}");
            }
            assert_eq!(
                vm.invoke(
                    generic.clone(),
                    &[owners[start].clone(), Value::I32(flag), Value::Object(list)]
                )?,
                None
            );
            let (backing, count) = vm.list_backing(list)?;
            assert_eq!(count, expected.len());
            assert_eq!(
                &vm.array_values(&Value::Object(backing))?[..count],
                expected
            );
        }
    }
    println!(
        "{v}: original recursive component arrays/lists preserve DFS order, root-first behavior, and asymmetric hierarchy activity"
    );
    Ok(())
}
