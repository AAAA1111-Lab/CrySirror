// SPDX-License-Identifier: MPL-2.0
use super::model;
use crate::{
    managed::Fields,
    native::{bind, gfx::MaterialData, lifecycle, session},
};
use anyhow::{Context, ensure};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, value::ObjectData};
use glam::Vec4;
use std::{env, fs, path::PathBuf};

const OWNER: &str = "UnityEngine.Renderer";
const MATERIAL: &str = "UnityEngine.Material";
const SHARED: &str = "GetSharedMaterial_Injected";

#[test]
#[ignore = "requires exact recent standalone Linux Mono CoreModule, optional ScriptingModule"]
fn original_renderer_shared_material_cil_reaches_real_ordered_draw_slots() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for file in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let p = dir.join(file);
        if p.is_file() {
            vm.load_assembly(&fs::read(p)?)?;
        }
    }
    let core = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [320, 180], Some(19));
    bind::install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(OWNER, SHARED, 1, true));
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, SHARED, 1, true));

    let scene = e
        .world()?
        .new_scene("RendererSlots", "RendererSlots.unity", 0);
    e.world()?.active_scene = scene;
    let renderer = vm.find_type(core, OWNER)?;
    let derived = vm.find_type(core, "UnityEngine.MeshRenderer")?;
    let material = vm.find_type(core, MATERIAL)?;
    let array = vm.sz_array_type(&material)?;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Renderer", false)?;
    let renderer_id = bind::core::add_component(&e, &mut vm, go, &derived)?;
    let object = e.world()?.wrapper(renderer_id)?;
    let ptr = vm.get_field(object.as_object()?, "m_CachedPtr")?;
    let another = bind::core::create_game_object(&e, &mut vm, None, "Other", false)?;
    let skinned = vm.find_type(core, "UnityEngine.SkinnedMeshRenderer")?;
    let second = bind::core::add_component(&e, &mut vm, another, &skinned)?;
    let other = e.world()?.wrapper(second)?;
    let mut make_material = |name, rgba| -> anyhow::Result<Value> {
        let obj = vm.new_object(&material)?;
        let id = bind::material::new_asset(
            &e,
            &mut vm,
            obj,
            bind::material::CLASS_MATERIAL,
            name,
            Fields::default(),
        )?;
        let mut data = MaterialData::default();
        data.colors.insert("_Color".into(), rgba);
        e.gfx()?.materials.insert(id, data.into());
        Ok(Value::Object(obj))
    };
    let colors = [
        Vec4::new(1., 0., 0., 1.),
        Vec4::new(0., 0., 1., 1.),
        Vec4::new(0., 1., 0., 1.),
    ];
    let red = make_material("Red", colors[0])?;
    let blue = make_material("Blue", colors[1])?;
    let green = make_material("Green", colors[2])?;
    let call = |vm: &mut Runtime, name, param: &[crysirror_dotnet::clr::TypeHandle]| {
        vm.find_method_by_signature(&renderer, name, param)
    };
    let get = call(&mut vm, "get_sharedMaterial", &[])?;
    let set = call(
        &mut vm,
        "set_sharedMaterial",
        std::slice::from_ref(&material),
    )?;
    let get_array = call(&mut vm, "get_sharedMaterials", &[])?;
    let set_array = call(&mut vm, "set_sharedMaterials", std::slice::from_ref(&array))?;
    let mut list_ty = vm.builtin("System.Collections.Generic.List`1");
    list_ty.generic_args = vec![material.clone()].into();
    let get_list = call(
        &mut vm,
        "GetSharedMaterials",
        std::slice::from_ref(&list_ty),
    )?;
    let set_list = call(
        &mut vm,
        "SetSharedMaterials",
        std::slice::from_ref(&list_ty),
    )?;
    for method in [&get, &set, &get_array, &set_array, &get_list, &set_list] {
        assert!(vm.assembly(core)?.method(method.token)?.body.is_some());
    }
    let count = vm.find_method(core, OWNER, "GetMaterialCount_Injected", 1)?;
    let copies = vm.find_method(core, OWNER, "CopySharedMaterialArray_Injected", 2)?;
    let set_native = vm.find_method(core, OWNER, "SetMaterialArray_Injected", 3)?;
    let current = |vm: &mut Runtime| -> anyhow::Result<Vec<Value>> {
        let x = vm
            .invoke(get_array.clone(), std::slice::from_ref(&object))?
            .context("shared array")?;
        Ok(vm.array_values(&x)?)
    };
    assert_eq!(
        vm.invoke(get.clone(), std::slice::from_ref(&object))?,
        Some(Value::Null)
    );
    assert!(current(&mut vm)?.is_empty());
    vm.invoke(set.clone(), &[other.clone(), green.clone()])?;
    let order = vec![red.clone(), Value::Null, blue.clone()];
    let input = Value::Object(vm.new_array(material.clone(), order.clone())?);
    let _input = vm.root(input.as_object()?)?;
    vm.invoke(set_array.clone(), &[object.clone(), input.clone()])?;
    assert_eq!(current(&mut vm)?, order);
    assert_eq!(
        vm.invoke(count.clone(), std::slice::from_ref(&ptr))?,
        Some(Value::I32(3))
    );
    assert_eq!(
        vm.invoke(get.clone(), std::slice::from_ref(&object))?,
        Some(red.clone())
    );
    assert_eq!(
        vm.invoke(get.clone(), std::slice::from_ref(&other))?,
        Some(green.clone())
    );
    let actual = model::materials(&e, &mut vm, renderer_id)?;
    assert_eq!(
        actual
            .iter()
            .map(|m| m.as_ref().map(|m| m.name.as_str()))
            .collect::<Vec<_>>(),
        [Some("Red"), None, Some("Blue")]
    );
    assert_eq!(
        actual[2].as_ref().unwrap().colors["_Color"],
        colors[1].to_array()
    );

    // Original getters copy into new Material[] wrappers, but preserve the
    // references. Mutating either returned array cannot change the renderer.
    let a = vm
        .invoke(get_array.clone(), std::slice::from_ref(&object))?
        .unwrap();
    let _a = vm.root(a.as_object()?)?;
    let b = vm
        .invoke(get_array.clone(), std::slice::from_ref(&object))?
        .unwrap();
    assert_ne!(a, b);
    let ObjectData::Array { elements, .. } = vm.heap.get_mut(a.as_object()?)? else {
        anyhow::bail!("Material[] expected");
    };
    elements.set(0, green.clone())?;
    assert_eq!(current(&mut vm)?, order);

    // Private bounded copy must leave a caller-owned tail alone; the public
    // List helper can grow/reuse the backing and publishes exact Count.
    let dst = Value::Object(vm.new_array(material.clone(), vec![green.clone(); 5])?);
    let _dst = vm.root(dst.as_object()?)?;
    vm.invoke(copies.clone(), &[ptr.clone(), dst.clone()])?;
    assert_eq!(
        vm.array_values(&dst)?,
        [order.clone(), vec![green.clone(); 2]].concat()
    );
    for capacity in [0, 5] {
        let list = vm.new_list(&list_ty, vec![green.clone(); capacity])?;
        let _list = vm.root(list)?;
        let (before, _) = vm.list_backing(list)?;
        let _before = vm.root(before)?;
        vm.invoke(get_list.clone(), &[object.clone(), Value::Object(list)])?;
        let (after, count) = vm.list_backing(list)?;
        assert_eq!(count, 3);
        assert_eq!(before == after, capacity >= 3);
        let out = vm.array_values(&Value::Object(after))?;
        assert_eq!(&out[..count], order);
        assert!(out[count..].iter().all(Value::is_null));
    }

    let list = vm.new_list(
        &list_ty,
        vec![blue.clone(), green.clone(), red.clone(), red.clone()],
    )?;
    let _list = vm.root(list)?;
    vm.list_resize(list, 2)?;
    vm.invoke(set_list, &[object.clone(), Value::Object(list)])?;
    assert_eq!(current(&mut vm)?, [blue, green.clone()]);
    vm.invoke(set, &[object.clone(), Value::Null])?;
    assert_eq!(current(&mut vm)?, [Value::Null, green.clone()]);
    assert_eq!(
        vm.invoke(get, std::slice::from_ref(&object))?,
        Some(Value::Null)
    );

    // Invalid private calls cannot alias a different type, write a
    // short output buffer, or mutate the material array after range failure.
    let short = Value::Object(vm.new_array(material.clone(), vec![red.clone()])?);
    let _short = vm.root(short.as_object()?)?;
    assert!(vm.invoke(copies, &[ptr.clone(), short.clone()]).is_err());
    assert_eq!(vm.array_values(&short)?, [red]);
    assert!(
        vm.invoke(set_native, &[ptr.clone(), short, Value::I32(2)])
            .is_err()
    );
    let before = current(&mut vm)?;
    assert_eq!(before, [Value::Null, green]);
    let wrong_ptr = vm.get_field(e.world()?.wrapper(go)?.as_object()?, "m_CachedPtr")?;
    assert!(vm.invoke(count.clone(), &[wrong_ptr]).is_err());
    assert_eq!(current(&mut vm)?, before);
    let empty = Value::Object(vm.new_array(material, vec![])?);
    vm.invoke(set_array, &[object, empty])?;
    assert!(model::materials(&e, &mut vm, renderer_id)?.is_empty());
    lifecycle::destroy_now(&e, &mut vm, renderer_id)?;
    assert!(vm.invoke(count, &[ptr]).is_err());
    ensure!(
        vm.assembly(core)?
            .method(vm.find_method(core, OWNER, SHARED, 1)?.token)?
            .signature
            .params
            == [TypeSig::I]
    );
    println!(
        "{version}: original Renderer shared material CIL uses ordered CPU draw slots, typed List reuse, exact prefix assignment and stale receiver rejection"
    );
    Ok(())
}
