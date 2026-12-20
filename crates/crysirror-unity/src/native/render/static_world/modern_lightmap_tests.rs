// SPDX-License-Identifier: MPL-2.0
use super::atlas;
use crate::{
    PPtr,
    managed::{Fields, Value as Field},
    native::{bind, bind::props, session},
};
use anyhow::Context;
use crysirror_dotnet::clr::{Runtime, Value};
use std::{env, fs, path::PathBuf};

const OWNER: &str = "UnityEngine.Renderer";
const STATIC: &str = "UnityEngine.LightmapSettings";
const GET_NATIVE_INDEX: &str = "GetLightmapIndex_Injected";

#[test]
#[ignore = "requires exact original Linux Mono managed framework"]
fn original_renderer_lightmaps_update_real_atlas_receiver() -> anyhow::Result<()> {
    let version = env::var("UNITY_FRAMEWORK_VERSION")?;
    let dir = PathBuf::from(env::var_os("UNITY_FRAMEWORK_DIR").context("UNITY_FRAMEWORK_DIR")?);
    let mut vm = Runtime::with_game_config(Default::default());
    for name in [
        "mscorlib.dll",
        "netstandard.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let file = dir.join(name);
        if file.is_file() {
            vm.load_assembly(&fs::read(file)?)?;
        }
    }
    let asm = vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let wrong = session::empty_engine_for_target(&version, [320, 180], Some(19));
    bind::install(&mut vm, &wrong);
    assert!(!vm.has_any_binding(OWNER, GET_NATIVE_INDEX, 2, true));
    let e = session::empty_engine_for_target(&version, [320, 180], Some(24));
    bind::install(&mut vm, &e);
    for (method, argc) in [
        (GET_NATIVE_INDEX, 2),
        ("SetLightmapIndex_Injected", 3),
        ("GetLightmapST_Injected", 3),
        ("SetLightmapST_Injected", 3),
        ("SetStaticLightmapST_Injected", 2),
    ] {
        assert!(vm.has_any_binding(OWNER, method, argc, true), "{method}");
    }

    let scene = e.world()?.new_scene("Atlas", "Atlas.unity", 0);
    e.world()?.active_scene = scene;
    let go = bind::core::create_game_object(&e, &mut vm, None, "Lightmapped", false)?;
    let ty = vm.find_type(asm, "UnityEngine.MeshRenderer")?;
    let id = bind::core::add_component(&e, &mut vm, go, &ty)?;
    let object = e.world()?.wrapper(id)?;
    let texture_ty = vm.find_type(asm, "UnityEngine.Texture2D")?;
    let colors = (0..3)
        .map(|n| -> anyhow::Result<i32> {
            let o = vm.new_object(&texture_ty)?;
            Ok(bind::material::new_asset(
                &e,
                &mut vm,
                o,
                28,
                &format!("Lightmap atlas {n}"),
                Fields::default(),
            )?)
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let ptr = |id: i32| {
        Field::PPtr(PPtr {
            file_id: props::INSTANCE_FILE,
            path_id: i64::from(id),
        })
    };
    bind::auto::static_fields(&e, STATIC)?;
    bind::auto::store(
        &e,
        STATIC,
        None,
        "m_Lightmaps",
        Field::Array(vec![
            Field::Struct(Fields(vec![("m_Lightmap".into(), ptr(colors[0]))])),
            Field::Struct(Fields(vec![
                ("m_Lightmap".into(), ptr(colors[1])),
                ("m_DirLightmap".into(), ptr(colors[2])),
            ])),
        ]),
    )?;
    let get = vm.find_method(asm, OWNER, "get_lightmapIndex", 0)?;
    let set = vm.find_method(asm, OWNER, "set_lightmapIndex", 1)?;
    let get_rt = vm.find_method(asm, OWNER, "get_realtimeLightmapIndex", 0)?;
    let set_rt = vm.find_method(asm, OWNER, "set_realtimeLightmapIndex", 1)?;
    let get_st = vm.find_method(asm, OWNER, "get_lightmapScaleOffset", 0)?;
    let set_st = vm.find_method(asm, OWNER, "set_lightmapScaleOffset", 1)?;
    let set_rt_st = vm.find_method(asm, OWNER, "set_realtimeLightmapScaleOffset", 1)?;
    let get_rt_st = vm.find_method(asm, OWNER, "get_realtimeLightmapScaleOffset", 0)?;
    assert!(vm.assembly(asm)?.method(set.token)?.body.is_some());
    assert!(vm.assembly(asm)?.method(set_st.token)?.body.is_some());
    assert_eq!(
        vm.invoke(get.clone(), &[object.clone()])?,
        Some(Value::I32(-1))
    );

    let mut maps = atlas::List::default();
    let atlas_fields = |vm: &mut Runtime| -> anyhow::Result<Option<atlas::Receiver>> {
        let (f, _) = props::component_fields(&e, id)?;
        // A fresh List at frame start, or reuse of a live positive source
        // table when the same frame selects a different renderer atlas.
        let mut atlas = atlas::List::default();
        atlas.receiver(&e, vm, &f)
    };
    assert!(atlas_fields(&mut vm)?.is_none());
    vm.invoke(set.clone(), &[object.clone(), Value::I32(0)])?;
    let (f, _) = props::component_fields(&e, id)?;
    assert_eq!(
        maps.receiver(&e, &mut vm, &f)?.context("atlas zero")?.color,
        colors[0]
    );
    let a = [0.5, 0.25, 0.125, 0.75];
    let rt = [0.75, 0.5, -0.25, 0.375];
    let av = e.layouts.make(&mut vm, "UnityEngine.Vector4", &a)?;
    let rv = e.layouts.make(&mut vm, "UnityEngine.Vector4", &rt)?;
    vm.invoke(set_st.clone(), &[object.clone(), av])?;
    vm.invoke(set_rt_st, &[object.clone(), rv])?;
    vm.invoke(set_rt, &[object.clone(), Value::I32(17)])?;
    vm.invoke(set.clone(), &[object.clone(), Value::I32(1)])?;
    let st = vm
        .invoke(get_st.clone(), &[object.clone()])?
        .context("stock atlas scale/offset")?;
    let rt_st = vm
        .invoke(get_rt_st, &[object.clone()])?
        .context("stock realtime UV state")?;
    assert_eq!(e.layouts.vec4(&mut vm, &st)?.to_array(), a);
    assert_eq!(e.layouts.vec4(&mut vm, &rt_st)?.to_array(), rt);
    assert_eq!(vm.invoke(get_rt, &[object.clone()])?, Some(Value::I32(17)));
    let (f, _) = props::component_fields(&e, id)?;
    let observed = maps.receiver(&e, &mut vm, &f)?.context("atlas one")?;
    assert_eq!(
        observed,
        atlas::Receiver {
            color: colors[1],
            direction: Some(colors[2]),
            st: a
        }
    );

    // The native public setter warns on a static batch, but still writes the
    // property. The actual renderer may not apply it a second time to baked UV.
    props::update_fields(&e, id, |f| {
        props::set_field(
            f,
            "m_StaticBatchInfo",
            Field::Struct(Fields(vec![
                ("firstSubMesh".into(), Field::Int(0)),
                ("subMeshCount".into(), Field::Int(1)),
            ])),
        )
    })?;
    let shifted = [0.25, 0.125, 0.75, 0.25];
    let shifted_value = e.layouts.make(&mut vm, "UnityEngine.Vector4", &shifted)?;
    vm.invoke(set_st, &[object.clone(), shifted_value])?;
    let actual = vm
        .invoke(get_st, &[object.clone()])?
        .context("published batch scale/offset")?;
    assert_eq!(e.layouts.vec4(&mut vm, &actual)?.to_array(), shifted);
    assert_eq!(
        atlas_fields(&mut vm)?.context("baked atlas")?.st,
        [1., 1., 0., 0.]
    );
    assert!(
        e.log
            .lock()
            .unwrap()
            .iter()
            .any(|s| s.contains("The renderer Lightmapped is a part of a static batch."))
    );

    // 65534 is exposed without sign-extension, but is not a drawn atlas.
    vm.invoke(set.clone(), &[object.clone(), Value::I32(65534)])?;
    assert_eq!(
        vm.invoke(get.clone(), &[object.clone()])?,
        Some(Value::I32(65534))
    );
    assert!(atlas_fields(&mut vm)?.is_none());
    vm.invoke(set.clone(), &[object.clone(), Value::I32(65535)])?;
    assert_eq!(
        vm.invoke(get.clone(), &[object.clone()])?,
        Some(Value::I32(-1))
    );
    vm.invoke(set.clone(), &[object.clone(), Value::I32(1)])?;
    vm.invoke(set, &[object.clone(), Value::I32(65536)])?;
    assert_eq!(vm.invoke(get, &[object.clone()])?, Some(Value::I32(-1)));
    assert!(atlas_fields(&mut vm)?.is_none());
    assert!(
        e.log
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "Lightmap index must be less than 65535")
    );

    props::update_fields(&e, id, |f| {
        props::set_field(f, "m_LightmapTilingOffsetDynamic", Field::Floats(vec![5.]));
    })?;
    let malformed = vm.find_method(asm, OWNER, "get_realtimeLightmapScaleOffset", 0)?;
    let st = vm
        .invoke(malformed, &[object.clone()])?
        .context("bounded malformed ST")?;
    assert_eq!(e.layouts.vec4(&mut vm, &st)?.to_array(), [1., 1., 0., 0.]);

    let raw = vm.get_field(object.as_object()?, "m_CachedPtr")?;
    let native = vm.find_method(asm, OWNER, GET_NATIVE_INDEX, 2)?;
    assert!(vm.invoke(native, &[raw, Value::I32(2)]).is_err());
    println!(
        "{version}: exact original lightmap CIL drives the real CPU atlas record and signed sentinel"
    );
    Ok(())
}
