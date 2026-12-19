// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind, session};
use anyhow::Context;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact recent standalone Mono modules and authored component lookup fixture"]
fn original_typed_component_lookup_returns_live_transform_owner_and_interface() -> anyhow::Result<()>
{
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let probe = PathBuf::from(env::var_os("UNITY_LOOKUP_FIXTURE").context("UNITY_LOOKUP_FIXTURE")?);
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
    let script_ty = vm.find_type(script_asm, "CrySirrorComponentLookupGate")?;
    let iface_ty = vm.find_type(script_asm, "ICrySirrorLookupMarker")?;
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(GAME_OBJECT, "GetComponent_Injected", 2, true));
    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let scene = e
        .world()?
        .new_scene("Component reference", "Reference.unity", 0);
    e.world()?.active_scene = scene;

    let go_ty = vm.find_type(core, GAME_OBJECT)?;
    let component_ty = vm.find_type(core, COMPONENT)?;
    let camera_ty = vm.find_type(core, "UnityEngine.Camera")?;
    let light_ty = vm.find_type(core, "UnityEngine.Light")?;
    let reflection = vm.builtin("System.Type");
    let by_go =
        vm.find_method_by_signature(&go_ty, "GetComponent", std::slice::from_ref(&reflection))?;
    let by_component = vm.find_method_by_signature(&component_ty, "GetComponent", &[reflection])?;
    let go_transform = vm.find_method(core, GAME_OBJECT, "get_transform", 0)?;
    let component_transform = vm.find_method(core, COMPONENT, "get_transform", 0)?;
    let component_go = vm.find_method(core, COMPONENT, "get_gameObject", 0)?;
    for h in [
        &by_go,
        &by_component,
        &go_transform,
        &component_transform,
        &component_go,
    ] {
        assert!(vm.assembly(core)?.method(h.token)?.body.is_some());
    }

    let id = bind::core::create_game_object(&e, &mut vm, None, "Lookup Owner", false)?;
    let other = bind::core::create_game_object(&e, &mut vm, None, "Lookup Negative", false)?;
    let camera = bind::core::add_component(&e, &mut vm, id, &camera_ty)?;
    let script = bind::core::add_component(&e, &mut vm, id, &script_ty)?;
    let (go_value, other_value, transform, cam_value, script_value, transform_id) = {
        let w = e.world()?;
        let tr = w.transform_of(id)?;
        (
            w.wrapper(id)?,
            w.wrapper(other)?,
            w.wrapper(tr)?,
            w.wrapper(camera)?,
            w.wrapper(script)?,
            tr,
        )
    };
    let camera_type = Value::Object(vm.type_object(&camera_ty)?);
    let light_type = Value::Object(vm.type_object(&light_ty)?);
    let interface = Value::Object(vm.type_object(&iface_ty)?);
    assert_eq!(
        vm.invoke(go_transform.clone(), std::slice::from_ref(&go_value))?,
        Some(transform.clone())
    );
    for receiver in [&cam_value, &transform, &script_value] {
        assert_eq!(
            vm.invoke(component_transform.clone(), std::slice::from_ref(receiver))?,
            Some(transform.clone())
        );
        assert_eq!(
            vm.invoke(component_go.clone(), std::slice::from_ref(receiver))?,
            Some(go_value.clone())
        );
    }
    assert_eq!(
        vm.invoke(by_go.clone(), &[go_value.clone(), camera_type.clone()])?,
        Some(cam_value.clone())
    );
    assert_eq!(
        vm.invoke(
            by_component.clone(),
            &[transform.clone(), camera_type.clone()]
        )?,
        Some(cam_value.clone())
    );
    assert_eq!(
        vm.invoke(by_go.clone(), &[go_value.clone(), interface.clone()])?,
        Some(script_value.clone())
    );
    assert_eq!(
        vm.invoke(by_component.clone(), &[cam_value.clone(), interface])?,
        Some(script_value.clone())
    );
    assert_eq!(
        vm.get_field(script_value.as_object()?, "AwakeCount")?,
        Value::I32(1)
    );
    assert_eq!(
        vm.invoke(by_go.clone(), &[other_value, camera_type.clone()])?,
        Some(Value::Null)
    );
    assert_eq!(
        vm.invoke(by_component, &[cam_value.clone(), light_type])?,
        Some(Value::Null)
    );

    let set_enabled = vm.find_method(core, "UnityEngine.Behaviour", "set_enabled", 1)?;
    vm.invoke(set_enabled, &[cam_value.clone(), Value::I32(0)])?;
    assert_eq!(
        vm.invoke(by_go, &[go_value.clone(), camera_type])?,
        Some(cam_value)
    );
    let native_get = vm.find_method(core, GAME_OBJECT, "get_transform_Injected", 1)?;
    let native_owner = vm.find_method(core, COMPONENT, "get_gameObject_Injected", 1)?;
    for addr in [0, isize::MAX, transform_id as isize] {
        assert!(
            vm.invoke(native_get.clone(), &[Value::NativeInt(addr)])
                .is_err()
        );
    }
    assert!(
        vm.invoke(native_owner, &[Value::NativeInt(id as isize)])
            .is_err()
    );
    let private = vm
        .invoke(native_get.clone(), &[Value::NativeInt(id as isize)])?
        .context("native transform result")?;
    if version == "2023.1.22f1" {
        assert_eq!(private, transform);
    } else {
        let handle = private.as_native_int()?;
        assert!(vm.gc_handle_targets(handle, transform.as_object()?));
        assert_eq!(
            vm.invoke(native_get, &[Value::NativeInt(id as isize)])?,
            Some(private)
        );
        let unrelated = vm.create_rooted_gc_handle(go_value.as_object()?)?;
        assert!(
            e.world()?
                .resolve_marshal_handle(&mut vm, unrelated)
                .is_err()
        );
        vm.free_gc_handle(unrelated)?;

        let other_transform = e.world()?.transform_of(other)?;
        let old_wrapper = e.world()?.wrapper(other_transform)?.as_object()?;
        let old_handle = e.world()?.marshal_handle(&mut vm, other_transform)?;
        let rect = vm.find_type(core, "UnityEngine.RectTransform")?;
        assert_eq!(
            bind::core::add_component(&e, &mut vm, other, &rect)?,
            other_transform
        );
        assert!(!vm.gc_handle_targets(old_handle, old_wrapper));
        assert!(
            e.world()?
                .resolve_marshal_handle(&mut vm, old_handle)
                .is_err()
        );
        let new_wrapper = e.world()?.wrapper(other_transform)?.as_object()?;
        let new_handle = e.world()?.marshal_handle(&mut vm, other_transform)?;
        assert_ne!(old_handle, new_handle);
        assert!(vm.gc_handle_targets(new_handle, new_wrapper));

        crate::native::lifecycle::destroy_now(&e, &mut vm, id)?;
        assert!(!vm.gc_handle_targets(handle, transform.as_object()?));
        assert!(e.world()?.resolve_marshal_handle(&mut vm, handle).is_err());
    }
    println!(
        "{version}: typed lookup honors owner, transform, interface, absent and disabled components; exact return identity"
    );
    Ok(())
}

#[test]
#[ignore = "requires exact recent standalone Mono modules and authored component lookup fixture"]
fn original_component_hierarchy_lookup_respects_native_activation_order() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let probe = PathBuf::from(env::var_os("UNITY_LOOKUP_FIXTURE").context("UNITY_LOOKUP_FIXTURE")?);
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
    let script_ty = vm.find_type(script_asm, "CrySirrorComponentLookupGate")?;
    let iface_ty = vm.find_type(script_asm, "ICrySirrorLookupMarker")?;
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &wrong);
    for native in [
        "GetComponentInChildren_Injected",
        "GetComponentInParent_Injected",
    ] {
        assert!(!vm.has_any_binding(GAME_OBJECT, native, 3, true));
    }
    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    bind::install(&mut vm, &e);
    let scene = e.world()?.new_scene("Hierarchy", "Lookup.unity", 0);
    e.world()?.active_scene = scene;
    let go_ty = vm.find_type(core, GAME_OBJECT)?;
    let component_ty = vm.find_type(core, COMPONENT)?;
    let camera_ty = vm.find_type(core, "UnityEngine.Camera")?;
    let no_match = vm.find_type(core, "UnityEngine.Light")?;
    let reflection = vm.builtin("System.Type");
    let bool_ty = vm.builtin("System.Boolean");
    let signature = &[reflection.clone(), bool_ty];
    let child = vm.find_method_by_signature(&go_ty, "GetComponentInChildren", signature)?;
    let parent = vm.find_method_by_signature(&go_ty, "GetComponentInParent", signature)?;
    let component_child =
        vm.find_method_by_signature(&component_ty, "GetComponentInChildren", signature)?;
    let component_parent =
        vm.find_method_by_signature(&component_ty, "GetComponentInParent", signature)?;
    let child_default = vm.find_method_by_signature(
        &go_ty,
        "GetComponentInChildren",
        std::slice::from_ref(&reflection),
    )?;
    let parent_default =
        vm.find_method_by_signature(&go_ty, "GetComponentInParent", &[reflection])?;
    for h in [
        &child,
        &parent,
        &component_child,
        &component_parent,
        &child_default,
        &parent_default,
    ] {
        assert!(vm.assembly(core)?.method(h.token)?.body.is_some());
    }
    let set_active = vm.find_method(core, GAME_OBJECT, "SetActive", 1)?;
    let top = bind::core::create_game_object(&e, &mut vm, None, "Top", false)?;
    let near = bind::core::create_game_object(&e, &mut vm, None, "Near", false)?;
    let deeper = bind::core::create_game_object(&e, &mut vm, None, "Deeper", false)?;
    let sibling = bind::core::create_game_object(&e, &mut vm, None, "Sibling", false)?;
    let (tr_top, tr_near, tr_deeper, tr_sibling) = {
        let w = e.world()?;
        (
            w.transform_of(top)?,
            w.transform_of(near)?,
            w.transform_of(deeper)?,
            w.transform_of(sibling)?,
        )
    };
    {
        let mut w = e.world()?;
        w.set_parent(tr_near, Some(tr_top), false)?;
        w.set_parent(tr_deeper, Some(tr_near), false)?;
        w.set_parent(tr_sibling, Some(tr_top), false)?;
    }
    let script_top = bind::core::add_component(&e, &mut vm, top, &script_ty)?;
    let script_near = bind::core::add_component(&e, &mut vm, near, &script_ty)?;
    let cam_deep = bind::core::add_component(&e, &mut vm, deeper, &camera_ty)?;
    let cam_sibling = bind::core::add_component(&e, &mut vm, sibling, &camera_ty)?;
    let w = e.world()?;
    let (top_v, near_v, deeper_v, script_top_v, script_near_v, cam_deep_v, cam_sibling_v) = (
        w.wrapper(top)?,
        w.wrapper(near)?,
        w.wrapper(deeper)?,
        w.wrapper(script_top)?,
        w.wrapper(script_near)?,
        w.wrapper(cam_deep)?,
        w.wrapper(cam_sibling)?,
    );
    drop(w);
    let camera = Value::Object(vm.type_object(&camera_ty)?);
    let marked = Value::Object(vm.type_object(&iface_ty)?);
    let no_match = Value::Object(vm.type_object(&no_match)?);
    let no = Value::I32(0);
    let yes = Value::I32(1);
    let ask = |vm: &mut Runtime,
               h: &crysirror_dotnet::clr::MethodHandle,
               go: &Value,
               t: &Value,
               inactive: &Value| {
        vm.invoke(h.clone(), &[go.clone(), t.clone(), inactive.clone()])
    };
    assert_eq!(
        ask(&mut vm, &child, &top_v, &marked, &no)?,
        Some(script_top_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &child, &top_v, &camera, &no)?,
        Some(cam_deep_v.clone())
    );
    assert_eq!(
        vm.invoke(child_default.clone(), &[top_v.clone(), camera.clone()])?,
        Some(cam_deep_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &component_child, &script_top_v, &camera, &no)?,
        Some(cam_deep_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &component_parent, &cam_deep_v, &marked, &no)?,
        Some(script_near_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &parent, &near_v, &marked, &no)?,
        Some(script_near_v.clone())
    );

    vm.invoke(set_active.clone(), &[near_v.clone(), no.clone()])?;
    assert_eq!(
        ask(&mut vm, &child, &top_v, &camera, &no)?,
        Some(cam_sibling_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &child, &top_v, &camera, &yes)?,
        Some(cam_deep_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &parent, &deeper_v, &marked, &no)?,
        Some(script_top_v.clone())
    );
    assert_eq!(
        vm.invoke(parent_default, &[deeper_v.clone(), marked.clone()])?,
        Some(script_top_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &parent, &deeper_v, &marked, &yes)?,
        Some(script_near_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &child, &near_v, &marked, &no)?,
        Some(script_near_v)
    );
    // Tip and nearer branch are inherited-inactive. The registered native
    // parent-search helper moves past both to the still active ancestor.
    assert_eq!(
        ask(&mut vm, &parent, &near_v, &marked, &no)?,
        Some(script_top_v.clone())
    );

    vm.invoke(set_active.clone(), &[top_v.clone(), no.clone()])?;
    assert_eq!(
        ask(&mut vm, &child, &top_v, &marked, &no)?,
        Some(script_top_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &child, &top_v, &camera, &no)?,
        Some(cam_sibling_v)
    );
    assert_eq!(
        ask(&mut vm, &parent, &top_v, &marked, &no)?,
        Some(Value::Null)
    );
    assert_eq!(
        ask(&mut vm, &parent, &top_v, &marked, &yes)?,
        Some(script_top_v)
    );
    // Restoring only the local bit below a disabled parent must be enough
    // for the relative downward search while the upward search stays inactive.
    vm.invoke(set_active, &[near_v, yes.clone()])?;
    assert_eq!(
        ask(&mut vm, &child, &top_v, &camera, &no)?,
        Some(cam_deep_v.clone())
    );
    assert_eq!(
        ask(&mut vm, &parent, &deeper_v, &marked, &no)?,
        Some(Value::Null)
    );
    assert_eq!(
        ask(&mut vm, &child, &top_v, &no_match, &yes)?,
        Some(Value::Null)
    );
    assert_eq!(
        ask(&mut vm, &parent, &deeper_v, &no_match, &yes)?,
        Some(Value::Null)
    );

    let injected = vm.find_method(core, GAME_OBJECT, "GetComponentInChildren_Injected", 3)?;
    assert!(
        vm.invoke(
            injected.clone(),
            &[
                Value::NativeInt(cam_deep as isize),
                camera.clone(),
                no.clone()
            ]
        )
        .is_err()
    );
    let exact = vm
        .invoke(injected, &[Value::NativeInt(top as isize), camera, no])?
        .context("native hierarchy result")?;
    if version == "2023.1.22f1" {
        assert_eq!(exact, cam_deep_v);
    } else {
        assert!(vm.gc_handle_targets(exact.as_native_int()?, cam_deep_v.as_object()?));
    }
    println!(
        "{version}: original typed hierarchy CIL: depth-first, local child activity, inherited ancestor activity and managed identity"
    );
    Ok(())
}

#[test]
#[ignore = "requires exact recent standalone Mono modules and authored component inventory fixture"]
fn original_component_inventory_counts_indexes_and_try_get_live_objects() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let probe = PathBuf::from(env::var_os("UNITY_INV_FIXTURE").context("UNITY_INV_FIXTURE")?);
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
    let probe_asm = vm.load_assembly(&fs::read(probe)?)?;
    let verify = vm.find_method(probe_asm, "CrySirrorComponentInventoryProbe", "TryGet", 5)?;
    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(GAME_OBJECT, "TryGetComponentInternal_Injected", 2, true));
    assert!(!vm.has_any_binding(GAME_OBJECT, "GetComponentCount_Injected", 1, true));
    bind::install(&mut vm, &e);
    let scene = e
        .world()?
        .new_scene("Component inventory", "Inventory.unity", 0);
    e.world()?.active_scene = scene;
    let owner = bind::core::create_game_object(&e, &mut vm, None, "Owner", false)?;
    let other = bind::core::create_game_object(&e, &mut vm, None, "Other", false)?;
    let camera_ty = vm.find_type(core, "UnityEngine.Camera")?;
    let light_ty = vm.find_type(core, "UnityEngine.Light")?;
    let camera_id = bind::core::add_component(&e, &mut vm, owner, &camera_ty)?;
    let light_id = bind::core::add_component(&e, &mut vm, owner, &light_ty)?;
    let (owner_v, other_v, camera_v, light_v, transform_v, foreign_transform_v) = {
        let w = e.world()?;
        (
            w.wrapper(owner)?,
            w.wrapper(other)?,
            w.wrapper(camera_id)?,
            w.wrapper(light_id)?,
            w.wrapper(w.transform_of(owner)?)?,
            w.wrapper(w.transform_of(other)?)?,
        )
    };
    let camera_type = Value::Object(vm.type_object(&camera_ty)?);
    let neither = vm.find_type(core, "UnityEngine.MeshFilter")?;
    let missing_type = Value::Object(vm.type_object(&neither)?);
    assert_eq!(
        vm.invoke(
            verify.clone(),
            &[
                owner_v.clone(),
                other_v.clone(),
                camera_v.clone(),
                camera_type.clone(),
                missing_type.clone()
            ]
        )?,
        Some(Value::I32(15))
    );
    if !version.starts_with("6000.") {
        assert!(!vm.has_any_binding(GAME_OBJECT, "GetComponentCount_Injected", 1, true));
        println!(
            "{version}: original non-generic TryGetComponent CIL returns identity and clears missing out slots; ordered inventory not declared"
        );
        return Ok(());
    }
    let go_ty = vm.find_type(core, GAME_OBJECT)?;
    let com_ty = vm.find_type(core, COMPONENT)?;
    let count = vm.find_method(core, GAME_OBJECT, "GetComponentCount", 0)?;
    let index_type = vm.builtin("System.Int32");
    let at = vm.find_method_by_signature(&go_ty, "GetComponentAtIndex", &[index_type])?;
    let opposite = vm.find_method_by_signature(&go_ty, "GetComponentIndex", &[com_ty])?;
    let own = vm.find_method(core, COMPONENT, "GetComponentIndex", 0)?;
    for h in [&count, &at, &opposite, &own] {
        assert!(vm.assembly(core)?.method(h.token)?.body.is_some());
    }
    assert_eq!(
        vm.invoke(count.clone(), std::slice::from_ref(&owner_v))?,
        Some(Value::I32(3))
    );
    for (i, v) in [
        (0, transform_v),
        (1, camera_v.clone()),
        (2, light_v.clone()),
    ] {
        assert_eq!(
            vm.invoke(at.clone(), &[owner_v.clone(), Value::I32(i)])?,
            Some(v.clone())
        );
        assert_eq!(
            vm.invoke(opposite.clone(), &[owner_v.clone(), v.clone()])?,
            Some(Value::I32(i))
        );
        assert_eq!(vm.invoke(own.clone(), &[v])?, Some(Value::I32(i)));
    }
    for no in [foreign_transform_v, Value::Null] {
        assert_eq!(
            vm.invoke(opposite.clone(), &[owner_v.clone(), no])?,
            Some(Value::I32(-1))
        );
    }
    for bad in [-1, 3] {
        let err = vm
            .invoke(at.clone(), &[owner_v.clone(), Value::I32(bad)])
            .unwrap_err();
        assert!(
            err.to_string().contains("ArgumentOutOfRangeException"),
            "{err}"
        );
    }
    crate::native::lifecycle::destroy_now(&e, &mut vm, camera_id)?;
    assert_eq!(
        vm.invoke(count, std::slice::from_ref(&owner_v))?,
        Some(Value::I32(2))
    );
    assert_eq!(
        vm.invoke(at, &[owner_v.clone(), Value::I32(1)])?,
        Some(light_v.clone())
    );
    assert_eq!(
        vm.invoke(opposite, &[owner_v, light_v.clone()])?,
        Some(Value::I32(1))
    );
    assert_eq!(vm.invoke(own, &[light_v])?, Some(Value::I32(1)));
    println!(
        "{version}: original non-generic TryGetComponent and ordered inventory CIL: out clearing, reference identity, bounds, owner and removal"
    );
    Ok(())
}
