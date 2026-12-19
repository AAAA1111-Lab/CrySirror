// SPDX-License-Identifier: MPL-2.0
//! Test-only serialized Unity 2017 archive, material and generated texture.
//! No scene, game code or commercial artwork is loaded.
use super::*;
use crate::{
    ObjectInfo, SerializedType,
    native::{bind, loader, session},
};
use crysirror_dotnet::clr::{Runtime, Value};

const VERSION: &str = "2017.4.24f1";
fn words(buf: &mut Vec<u8>, data: &[u32]) {
    for n in data {
        buf.extend(n.to_le_bytes())
    }
}
fn blob(buf: &mut Vec<u8>, data: &[u8]) {
    words(buf, &[data.len() as u32]);
    buf.extend(data);
    buf.resize(buf.len().next_multiple_of(4), 0);
}

fn fixture() -> SerializedFile {
    // SBAM: 4x2 uniform node with a float4 expression reading UID 42.
    let mut sbam = vec![0; 0x34];
    sbam[..4].copy_from_slice(b"SBAM");
    sbam[6] = 7;
    sbam[0x2c] = 44;
    words(
        &mut sbam,
        &[
            32,
            36,
            0,
            0,
            0x0200120d,
            24,
            1 | ((2 | (7 << 6) | (2 << 10)) << 16),
            42,
            16,
            0,
            0,
            0x10001,
            97,
            3,
            42,
            1,
            32,
            36,
            0,
        ],
    );
    let mut archive = vec![];
    blob(&mut archive, b"archive");
    blob(&mut archive, &sbam);
    let one = 1f32.to_bits();
    let mut m = vec![];
    blob(&mut m, b"material");
    words(&mut m, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 1]); // shader through TexEnvs.size
    blob(&mut m, b"_MainTex");
    words(
        &mut m,
        &[
            0, 3, 0, one, one, 0, 0, 0, 0, 4, 2, 1, 1, 0, 3, 0, 0, 1, 0, 1, 0, 1,
        ],
    );
    for s in ["tint", "Tint", "Main", ""] {
        blob(&mut m, s.as_bytes())
    }
    words(
        &mut m,
        &[
            6, one, 0, 0, one, 0, 0, 0, 0, 3, 0, 42, 0, 0, one, 0, 0, 0, 0,
        ],
    );
    blob(&mut m, b"sample");
    words(&mut m, &[0; 5]);
    let mut t = vec![];
    blob(&mut t, b"diffuse");
    words(&mut t, &[0, 0, 0, 2, 0, 97, 0, 1, 0, 0, 0, 0, 0, 4]);
    words(&mut t, &[0; 11]); // GLTextureSettings, baked data length and parameters
    words(&mut t, &[4, 2, 1, 4, 0, 1]);
    let mut types = vec![];
    let mut objects = vec![];
    let mut all = vec![];
    let trees = crate::layouts::for_version(VERSION);
    for (i, buf) in [archive, m, t].into_iter().enumerate() {
        let class_id = 184 + i as i32;
        let tree = trees.iter().find(|p| p.0 == class_id).unwrap().1.clone();
        tree.decode_with(&buf, &[])
            .unwrap_or_else(|e| panic!("class {class_id}: {e:#}"));
        types.push(SerializedType {
            class_id,
            script_type_index: -1,
            script_id: None,
            type_hash: [0; 16],
            tree: Some(Arc::new(tree)),
        });
        objects.push(ObjectInfo {
            path_id: i as i64 + 1,
            offset: all.len() as u64,
            size: buf.len() as u32,
            type_id: i as i32,
            class_id,
            type_index: Some(i),
        });
        all.extend(buf);
    }
    SerializedFile {
        unity_version: VERSION.into(),
        platform: 5,
        format: 17,
        big_endian: false,
        types,
        ref_types: vec![],
        objects,
        externals: vec![],
        external_guids: vec![],
        by_path: HashMap::from([(1, 0), (2, 1), (3, 2)]),
        source: crysirror_resource::io::memory(all),
    }
}

#[test]
fn substance_objects_decode() {
    let file = fixture();
    let f = file.types[1]
        .tree
        .as_ref()
        .unwrap()
        .decode_with(&file.bytes(&file.objects[1]).unwrap(), &[])
        .unwrap();
    assert_eq!(f.pptr("m_SubstancePackage").unwrap().path_id, 1);
    assert_eq!(f.array("m_Inputs").unwrap().len(), 1);
}

#[test]
#[ignore = "requires UNITY_MODULES_2017, loads only UnityEngine.CoreModule.dll"]
fn substance_2017_framework_material_roundtrip() -> Result<()> {
    let dir = std::path::PathBuf::from(
        std::env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?,
    );
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine(VERSION, [640, 480]);
    bind::install(&mut vm, &e);
    let file = e
        .files()?
        .push("procedural".into(), fixture(), None, HashMap::new());
    let id = loader::load(&e, &mut vm, Source { file, path_id: 2 })?.context("material")?;
    let tid = loader::load(&e, &mut vm, Source { file, path_id: 3 })?.context("texture")?;
    let mat = e.world()?.wrapper(id)?;
    let tex = e.world()?.wrapper(tid)?;
    let call = |vm: &mut Runtime, this: &Value, name: &str, args: &[Value]| -> Result<Value> {
        let ty = if this.as_object()? == mat.as_object()? {
            "UnityEngine.ProceduralMaterial"
        } else {
            "UnityEngine.ProceduralTexture"
        };
        let method = vm.find_method(e.managed_type(vm, ty)?.assembly, ty, name, args.len())?;
        let mut argv = vec![this.clone()];
        argv.extend_from_slice(args);
        Ok(vm.invoke(method, &argv)?.unwrap_or(Value::Null))
    };
    let data = bind::material::material(&e, &mut vm, id)?;
    assert_eq!(data.textures["_MainTex"].texture, Some(tid));
    let initial = bind::material::pixels(&e, tid)?.unwrap();
    assert_eq!(&*initial.rgba, [255, 0, 0, 255].repeat(8));
    let copy = bind::core::clone_object(&e, &mut vm, &mat, None)?;
    let copy_id = e.world()?.id(&copy)?;
    let copy_tex = bind::material::material(&e, &mut vm, copy_id)?.textures["_MainTex"]
        .texture
        .unwrap();
    assert_ne!(copy_tex, tid);
    let name = Value::Object(vm.string("diffuse")?);
    assert_eq!(
        call(&mut vm, &mat, "GetGeneratedTexture", &[name])?.as_object()?,
        tex.as_object()?
    );
    assert_eq!(
        call(&mut vm, &tex, "GetProceduralMaterial", &[])?.as_object()?,
        mat.as_object()?
    );
    let desc = call(&mut vm, &mat, "GetProceduralPropertyDescriptions", &[])?;
    let p = vm.array_values(&desc)?[0].as_object()?;
    assert_eq!(vm.get_field(p, "type")?.as_i32()?, 6);
    let preset = call(&mut vm, &mat, "get_preset", &[])?;
    let _root = vm.root(preset.as_object()?)?;
    let key = Value::Object(vm.string("tint")?);
    let blue = e.layouts.new_color(&mut vm, [0., 0., 1., 1.])?;
    call(&mut vm, &mat, "SetProceduralColor", &[key.clone(), blue])?;
    let tint = call(&mut vm, &mat, "GetProceduralColor", &[key])?;
    assert_eq!(e.layouts.color(&mut vm, &tint)?, [0., 0., 1., 1.]);
    assert_eq!(
        bind::material::pixels(&e, tid)?.unwrap().revision,
        initial.revision
    );
    call(&mut vm, &mat, "RebuildTexturesImmediately", &[])?;
    let after = bind::material::model_pixels(&e, tid)?.unwrap();
    assert_ne!(initial.revision, after.revision);
    assert_eq!(
        bind::material::pixels(&e, copy_tex)?.unwrap().rgba,
        initial.rgba
    );
    let mip = bind::material::mips::published(&e, tid, 1)?;
    assert_eq!((mip.width, mip.height), (2, 1));
    assert_eq!(&*mip.rgba, [0, 0, 255, 255].repeat(2));
    assert_eq!(&*after.rgba, [0, 0, 255, 255].repeat(8));
    call(&mut vm, &mat, "set_isReadable", &[Value::I32(1)])?;
    let block = call(
        &mut vm,
        &tex,
        "GetPixels32",
        &[Value::I32(1), Value::I32(0), Value::I32(2), Value::I32(2)],
    )?;
    let pixels = vm.array_values(&block)?;
    assert_eq!(pixels.len(), 4);
    assert_eq!(
        e.layouts.read(&mut vm, "UnityEngine.Color32", &pixels[0])?,
        [0., 0., 255., 255.]
    );
    call(&mut vm, &mat, "set_preset", &[preset])?;
    call(&mut vm, &mat, "RebuildTextures", &[])?;
    assert_eq!(call(&mut vm, &mat, "get_isProcessing", &[])?.as_i32()?, 1);
    let asm = e
        .managed_type(&vm, "UnityEngine.ProceduralMaterial")?
        .assembly;
    let stop = vm.find_method(asm, "UnityEngine.ProceduralMaterial", "StopRebuilds", 0)?;
    vm.invoke(stop, &[])?;
    bind::substance::poll(&e)?;
    assert_eq!(
        bind::material::pixels(&e, tid)?.unwrap().revision,
        after.revision
    );
    call(&mut vm, &mat, "RebuildTextures", &[])?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while call(&mut vm, &mat, "get_isProcessing", &[])?.as_i32()? != 0 {
        bind::substance::poll(&e)?;
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(bind::material::pixels(&e, tid)?.unwrap().rgba, initial.rgba);
    call(&mut vm, &mat, "ClearCache", &[])?;
    assert_eq!(
        call(&mut vm, &mat, "get_isCachedDataAvailable", &[])?.as_i32()?,
        0
    );
    call(&mut vm, &mat, "FreezeAndReleaseSourceData", &[])?;
    assert_eq!(call(&mut vm, &mat, "get_isFrozen", &[])?.as_i32()?, 1);
    assert_eq!(bind::material::pixels(&e, tid)?.unwrap().rgba, initial.rgba);
    Ok(())
}
