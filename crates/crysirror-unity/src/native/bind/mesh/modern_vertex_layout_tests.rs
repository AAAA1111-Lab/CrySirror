// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    managed::Value as M,
    native::{
        bind, lifecycle, session,
        world::{Asset, Kind},
    },
};
use anyhow::Context;
use crysirror_dotnet::clr::MethodHandle;
use std::{env, fs, path::PathBuf};

#[test]
#[ignore = "requires exact recent standalone Mono managed modules"]
fn original_mesh_layout_cil_uses_owned_and_imported_vertex_slots() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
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
    let official_core = fs::read(dir.join("UnityEngine.CoreModule.dll"))?;
    let core = vm.load_assembly(&official_core)?;
    let e = session::empty_engine_for_target(&version, [640, 480], Some(24));
    if matches!(version.as_str(), "6000.6.12f1" | "6000.7.0f1") {
        let mut missing_companion = Runtime::with_game_config(Default::default());
        missing_companion.load_assembly(&official_core)?;
        install(&mut missing_companion, &e);
        assert!(missing_companion.has_any_binding(
            OWNER,
            "GetVertexAttributeCountImpl_Injected",
            1,
            true
        ));
        assert!(!missing_companion.has_any_binding(OWNER, CONFIGURE, 3, true));
    }
    let wrong = session::empty_engine_for_target(&version, [640, 480], Some(19));
    install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(OWNER, "GetVertexBufferStride_Injected", 2, true));
    bind::install(&mut vm, &e);
    let owner = vm.find_type(core, OWNER)?;
    let ty = vm.find_type(core, DESC)?;
    let empty = Value::Object(vm.new_object(&owner)?);
    let ctor = vm.find_method(core, OWNER, ".ctor", 0)?;
    vm.invoke(ctor, std::slice::from_ref(&empty))?;
    let id = e.world()?.id(&empty)?;
    let getter = |vm: &Runtime, name, arity| vm.find_method(core, OWNER, name, arity);
    let integer = vm.builtin("System.Int32");
    let descriptor_array = vm.signature_type(
        core,
        &TypeSig::SzArray(Box::new(TypeSig::ValueType(ty.token))),
        &[],
        &[],
    )?;
    let set = vm.find_method_by_signature(
        &owner,
        "SetVertexBufferParams",
        &[integer, descriptor_array],
    )?;
    let all = getter(&vm, "GetVertexAttributes", 0)?;
    let at = getter(&vm, "GetVertexAttribute", 1)?;
    let count = getter(&vm, "get_vertexAttributeCount", 0)?;
    let has = getter(&vm, "HasVertexAttribute", 1)?;
    let dimension = getter(&vm, "GetVertexAttributeDimension", 1)?;
    let format = getter(&vm, "GetVertexAttributeFormat", 1)?;
    let stream = getter(&vm, "GetVertexAttributeStream", 1)?;
    let offset = getter(&vm, "GetVertexAttributeOffset", 1)?;
    let stride = getter(&vm, "GetVertexBufferStride", 1)?;
    for h in [
        &set, &all, &at, &count, &has, &dimension, &format, &stream, &offset, &stride,
    ] {
        assert!(vm.assembly(core)?.method(h.token)?.body.is_some());
    }
    let mk = |vm: &mut Runtime, x: &[f32; 4]| e.layouts.make(vm, DESC, x);
    // Supply canonical attribute names out of order, with two distinct
    // format widths in stream 1. No raw host pointer is provided.
    let attrs = [
        [4.0, 1.0, 2.0, 1.0],
        [3.0, 2.0, 4.0, 1.0],
        [0.0, 0.0, 3.0, 0.0],
    ];
    let a = attrs
        .iter()
        .map(|x| mk(&mut vm, x))
        .collect::<R<Vec<_>>>()?;
    let arr = Value::Object(vm.new_array(ty.clone(), a)?);
    let n = |vm: &mut Runtime, h: &MethodHandle, obj: &Value, i: i32| -> anyhow::Result<i32> {
        Ok(vm
            .invoke(h.clone(), &[obj.clone(), Value::I32(i)])?
            .context("Mesh scalar result")?
            .as_i32()?)
    };
    let desc = |vm: &mut Runtime, x: &Value| -> anyhow::Result<Vec<f32>> {
        Ok(e.layouts.read(vm, DESC, x)?)
    };
    assert_eq!(
        vm.invoke(count.clone(), std::slice::from_ref(&empty))?,
        Some(Value::I32(0))
    );
    assert_eq!(n(&mut vm, &stream, &empty, 4)?, -1);
    assert_eq!(n(&mut vm, &offset, &empty, 4)?, -1);
    assert_eq!(n(&mut vm, &dimension, &empty, 4)?, 0);
    assert_eq!(n(&mut vm, &format, &empty, 4)?, 0);
    assert_eq!(n(&mut vm, &has, &empty, 4)?, 0);
    vm.invoke(set.clone(), &[empty.clone(), Value::I32(2), arr])?;
    assert_eq!(mesh(&e, id)?.positions.len(), 2);
    assert_eq!(
        vm.invoke(count.clone(), std::slice::from_ref(&empty))?,
        Some(Value::I32(3))
    );
    let array = vm
        .invoke(all.clone(), std::slice::from_ref(&empty))?
        .context("Mesh descriptor array")?;
    let a = vm.array_values(&array)?;
    assert_eq!(a.len(), 3);
    let expected = [attrs[2], attrs[1], attrs[0]];
    for (i, item) in a.iter().enumerate() {
        assert_eq!(desc(&mut vm, item)?, expected[i]);
        let r = vm
            .invoke(at.clone(), &[empty.clone(), Value::I32(i as i32)])?
            .context("Mesh descriptor")?;
        assert_eq!(desc(&mut vm, &r)?, expected[i]);
    }
    assert_eq!(n(&mut vm, &has, &empty, 3)?, 1);
    assert_eq!(n(&mut vm, &dimension, &empty, 3)?, 4);
    assert_eq!(n(&mut vm, &format, &empty, 3)?, 2);
    assert_eq!(n(&mut vm, &stream, &empty, 4)?, 1);
    assert_eq!(n(&mut vm, &offset, &empty, 4)?, 4);
    assert_eq!(n(&mut vm, &stride, &empty, 0)?, 12);
    assert_eq!(n(&mut vm, &stride, &empty, 1)?, 8);
    assert_eq!(n(&mut vm, &stride, &empty, 9)?, 0);

    let item = mk(&mut vm, &attrs[2])?;
    let bad = Value::Object(vm.new_array(ty, vec![item.clone(), item])?);
    assert!(
        vm.invoke(set, &[empty.clone(), Value::I32(3), bad])
            .is_err()
    );
    assert_eq!(mesh(&e, id)?.positions.len(), 2);
    assert_eq!(n(&mut vm, &offset, &empty, 4)?, 4);

    // The serialized fixture has a real gap before the second stream's
    // packed UV and a format that cannot be recovered from decoded floats.
    // Fields below use the normal mesh decode/ownership path, not a
    // parallel test-only layout registry.
    fn channel(stream: i64, offset: i64, format: i64, dim: i64) -> M {
        M::Struct(Fields(vec![
            ("stream".into(), M::Int(stream)),
            ("offset".into(), M::Int(offset)),
            ("format".into(), M::Int(format)),
            ("dimension".into(), M::Int(dim)),
        ]))
    }
    let mut data = vec![0u8; 48];
    for (i, x) in [1.0f32, 2.0, 3.0].into_iter().enumerate() {
        data[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes());
    }
    let channels = vec![
        channel(0, 0, 0, 3),
        channel(0, 0, 0, 0),
        channel(0, 0, 0, 0),
        channel(0, 12, 2, 4),
        channel(1, 4, 1, 2),
    ];
    let fields = Fields(vec![(
        "m_VertexData".into(),
        M::Struct(Fields(vec![
            ("m_VertexCount".into(), M::Int(2)),
            ("m_Channels".into(), M::Array(channels)),
            ("m_DataSize".into(), M::Bytes(data)),
        ])),
    )]);
    let obj = vm.new_object(&owner)?;
    let imported = {
        let mut w = e.world()?;
        let t = w.allocate_id(false);
        w.insert(
            &mut vm,
            t,
            obj,
            CLASS_MESH,
            owner.clone(),
            "Packed fixture".into(),
            Kind::Asset(Asset {
                source: None,
                fields: Some(fields),
            }),
        )?;
        t
    };
    let borrowed = e.world()?.wrapper(imported)?;
    assert_eq!(
        mesh(&e, imported)?.positions[0],
        glam::Vec3::new(1.0, 2.0, 3.0)
    );
    assert_eq!(
        vm.invoke(count, std::slice::from_ref(&borrowed))?,
        Some(Value::I32(3))
    );
    assert_eq!(n(&mut vm, &format, &borrowed, 3)?, 2);
    assert_eq!(n(&mut vm, &format, &borrowed, 4)?, 1);
    assert_eq!(n(&mut vm, &offset, &borrowed, 3)?, 12);
    assert_eq!(n(&mut vm, &offset, &borrowed, 4)?, 4);
    assert_eq!(n(&mut vm, &stride, &borrowed, 0)?, 16);
    assert_eq!(n(&mut vm, &stride, &borrowed, 1)?, 8);
    super::super::update(&e, imported, |m| m.positions.clear())?;
    assert!(vm.invoke(all, std::slice::from_ref(&borrowed)).is_err());
    lifecycle::destroy_now(&e, &mut vm, id)?;
    lifecycle::destroy_now(&e, &mut vm, imported)?;
    assert!(!e.gfx()?.meshes.contains_key(&imported));
    println!(
        "{version}: original Mesh layout CIL: typed setter, descriptor arrays, exact stream strides and imported packed channel offsets"
    );
    Ok(())
}
