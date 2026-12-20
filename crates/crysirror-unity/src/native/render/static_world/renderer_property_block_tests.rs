// SPDX-License-Identifier: MPL-2.0
use super::model;
use crate::{
    managed::Fields,
    native::{bind, gfx::MaterialData, lifecycle, session},
};
use anyhow::Context;
use crysirror_dotnet::clr::{Runtime, Value};
use std::{env, fs, path::PathBuf};

const RENDERER: &str = "UnityEngine.Renderer";
const BLOCK: &str = "UnityEngine.MaterialPropertyBlock";
const PROP: &str = "_Cutoff";

#[test]
#[ignore = "requires exact audited Linux Mono CoreModule"]
fn original_renderer_property_blocks_control_owned_draw_slots_and_retire() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let fp = dir.join(name);
        if fp.is_file() {
            vm.load_assembly(&fs::read(fp)?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [320, 180], Some(19));
    bind::install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(RENDERER, "HasPropertyBlock_Injected", 1, true));
    assert!(vm.has_any_binding(BLOCK, "CreateImpl", 0, true));
    assert!(vm.has_any_binding(BLOCK, "DestroyImpl", 1, true));
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(RENDERER, "HasPropertyBlock_Injected", 1, true));

    let scene = e.world()?.new_scene("MPB", "MPB.unity", 0);
    e.world()?.active_scene = scene;
    let rend_ty = vm.find_type(asm, RENDERER)?;
    let block_ty = vm.find_type(asm, BLOCK)?;
    let mat_ty = vm.find_type(asm, "UnityEngine.Material")?;
    let mut renderers = Vec::new();
    for n in [
        "UnityEngine.MeshRenderer",
        "UnityEngine.SkinnedMeshRenderer",
    ] {
        let t = vm.find_type(asm, n)?;
        let go = bind::core::create_game_object(&e, &mut vm, None, n, false)?;
        renderers.push(bind::core::add_component(&e, &mut vm, go, &t)?);
    }
    let (r, other_id) = (renderers[0], renderers[1]);
    let ren = e.world()?.wrapper(r)?;
    let other = e.world()?.wrapper(other_id)?;
    let new = |vm: &mut Runtime, x, name| -> anyhow::Result<Value> {
        let obj = vm.new_object(&mat_ty)?;
        let id = bind::material::new_asset(
            &e,
            vm,
            obj,
            bind::material::CLASS_MATERIAL,
            name,
            Fields::default(),
        )?;
        let mut m = MaterialData::default();
        m.floats.insert(PROP.into(), x);
        e.gfx()?.materials.insert(id, m.into());
        Ok(Value::Object(obj))
    };
    let red = new(&mut vm, 0.125, "first")?;
    let blue = new(&mut vm, 0.25, "second")?;
    let arr = vm.sz_array_type(&mat_ty)?;
    let set_materials = vm.find_method_by_signature(&rend_ty, "set_sharedMaterials", &[arr])?;
    let assign = |vm: &mut Runtime, to: &Value, values| -> anyhow::Result<()> {
        let array = Value::Object(vm.new_array(mat_ty.clone(), values)?);
        vm.invoke(set_materials.clone(), &[to.clone(), array])?;
        Ok(())
    };
    assign(&mut vm, &ren, vec![red.clone(), blue.clone()])?;
    assign(&mut vm, &other, vec![blue.clone(), red.clone()])?;

    let key = Value::I32(e.gfx()?.property_id(PROP));
    let (int, float) = (vm.builtin("System.Int32"), vm.builtin("System.Single"));
    let ctor = vm.find_method(asm, BLOCK, ".ctor", 0)?;
    let dispose = vm.find_method(asm, BLOCK, "Dispose", 0)?;
    let set_float = vm.find_method_by_signature(&block_ty, "SetFloat", &[int.clone(), float])?;
    let get_float = vm.find_method_by_signature(&block_ty, "GetFloat", &[int.clone()])?;
    let set_all = vm.find_method_by_signature(&rend_ty, "SetPropertyBlock", &[block_ty.clone()])?;
    let get_all = vm.find_method_by_signature(&rend_ty, "GetPropertyBlock", &[block_ty.clone()])?;
    let set_i = vm.find_method_by_signature(
        &rend_ty,
        "SetPropertyBlock",
        &[block_ty.clone(), int.clone()],
    )?;
    let get_i =
        vm.find_method_by_signature(&rend_ty, "GetPropertyBlock", &[block_ty.clone(), int])?;
    let has = vm.find_method(asm, RENDERER, "HasPropertyBlock", 0)?;
    for method in [
        &ctor, &dispose, &set_float, &get_float, &set_all, &get_all, &set_i, &get_i, &has,
    ] {
        assert!(vm.assembly(asm)?.method(method.token)?.body.is_some());
    }
    let mut values = Vec::new();
    let mut roots = Vec::new();
    for _ in 0..3 {
        let obj = Value::Object(vm.new_object(&block_ty)?);
        roots.push(vm.root(obj.as_object()?)?);
        vm.invoke(ctor.clone(), std::slice::from_ref(&obj))?;
        values.push(obj);
    }
    let (global, at1, out) = (&values[0], &values[1], &values[2]);
    let put = |vm: &mut Runtime, dest: &Value, v| {
        vm.invoke(
            set_float.clone(),
            &[dest.clone(), key.clone(), Value::F32(v)],
        )
    };
    let get =
        |vm: &mut Runtime, src: &Value| vm.invoke(get_float.clone(), &[src.clone(), key.clone()]);
    let draw = |vm: &mut Runtime, id| -> anyhow::Result<Vec<f32>> {
        Ok(model::materials(&e, vm, id)?
            .iter()
            .map(|m| m.as_ref().unwrap().floats[PROP])
            .collect())
    };
    assert_eq!(
        vm.invoke(has.clone(), std::slice::from_ref(&ren))?,
        Some(Value::I32(0))
    );
    assert_eq!(draw(&mut vm, r)?, [0.125, 0.25]);
    put(&mut vm, global, 0.5625)?;
    {
        let raw = vm.get_field(global.as_object()?, "m_Ptr")?;
        let mut separate = Runtime::with_game_config(Default::default());
        let foreign_asm =
            separate.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        bind::install(&mut separate, &e);
        let get = separate.find_method(foreign_asm, BLOCK, "GetFloatImpl_Injected", 2)?;
        let error = separate.invoke(get, &[raw, key.clone()]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("released or foreign MaterialPropertyBlock handle"),
            "{error}"
        );
    }
    vm.invoke(set_all.clone(), &[ren.clone(), global.clone()])?;
    put(&mut vm, global, 0.93)?;
    put(&mut vm, at1, 0.875)?;
    vm.invoke(set_i.clone(), &[ren.clone(), at1.clone(), Value::I32(1)])?;
    assert_eq!(
        vm.invoke(has.clone(), std::slice::from_ref(&ren))?,
        Some(Value::I32(1))
    );
    assert_eq!(draw(&mut vm, r)?, [0.5625, 0.875]);
    assert_eq!(draw(&mut vm, other_id)?, [0.25, 0.125]);
    assert_eq!(
        vm.invoke(has.clone(), std::slice::from_ref(&other))?,
        Some(Value::I32(0))
    );

    vm.invoke(get_i.clone(), &[ren.clone(), out.clone(), Value::I32(1)])?;
    assert_eq!(get(&mut vm, out)?, Some(Value::F32(0.875)));
    put(&mut vm, out, 0.75)?;
    vm.invoke(get_i.clone(), &[ren.clone(), out.clone(), Value::I32(-1)])?;
    assert_eq!(get(&mut vm, out)?, Some(Value::F32(0.75)));
    vm.invoke(set_i.clone(), &[ren.clone(), out.clone(), Value::I32(2)])?;
    assert_eq!(draw(&mut vm, r)?, [0.5625, 0.875]);
    vm.invoke(get_i, &[ren.clone(), out.clone(), Value::I32(0)])?;
    // Indexed reads don't borrow the renderer-wide block; draw binding does.
    assert_eq!(get(&mut vm, out)?, Some(Value::F32(0.)));
    vm.invoke(get_all, &[ren.clone(), out.clone()])?;
    assert_eq!(get(&mut vm, out)?, Some(Value::F32(0.5625)));

    let retired = vm.get_field(at1.as_object()?, "m_Ptr")?.as_native_int()?;
    for _ in 0..2 {
        vm.invoke(dispose.clone(), std::slice::from_ref(at1))?;
    }
    assert!(e.native_get(retired).is_err());
    assert_eq!(
        vm.get_field(at1.as_object()?, "m_Ptr")?,
        Value::NativeInt(0)
    );
    assert_eq!(draw(&mut vm, r)?, [0.5625, 0.875]);

    assign(&mut vm, &ren, vec![red.clone()])?;
    assert_eq!(draw(&mut vm, r)?, [0.5625]);
    assign(&mut vm, &ren, vec![red, blue])?;
    assert_eq!(draw(&mut vm, r)?, [0.5625, 0.5625]);
    vm.invoke(set_i, &[ren.clone(), out.clone(), Value::I32(1)])?;
    vm.invoke(set_all, &[ren.clone(), Value::Null])?;
    assert_eq!(draw(&mut vm, r)?, [0.125, 0.5625]);
    assert_eq!(
        vm.invoke(has.clone(), std::slice::from_ref(&ren))?,
        Some(Value::I32(1))
    );
    lifecycle::destroy_now(&e, &mut vm, r)?;
    assert!(
        !e.gfx()?
            .property_blocks
            .keys()
            .any(|(owner, _)| *owner == r)
    );
    assert!(vm.invoke(has, &[ren]).is_err());
    vm.invoke(dispose, &[global.clone()])?;
    println!(
        "{version}: original PropertyBlock CIL reaches real CPU material slots, independent snapshots, exact clearing and retirement"
    );
    Ok(())
}
