// SPDX-License-Identifier: MPL-2.0
//! Windows standalone Unity 3.0.0f5, 3.1.0f4 and Win64 3.5.7f6.
//! These use mainData and narrow PPtrs. The serialized envelope alone is
//! insufficient to select the player layout.
#[path = "player_legacy3/audio.rs"]
pub(crate) mod audio;

use super::{Config, DisplayClears, Prepared, StartupScene};
use crate::{
    PPtr, Reader, SerializedFile, TreeRegistry, class_id as id,
    managed::{Fields, Value},
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{AssetReader, ClientStorage},
};
use crysirror_dotnet::clr::{ResourceLimits, RuntimeConfig};
use crysirror_tasks::Cancellation;
use std::sync::Arc;

const MAX_ROWS: usize = 65_536;

pub(crate) fn exact_release(version: &str) -> bool {
    matches!(version, "3.0.0f5" | "3.1.0f4")
}

pub(crate) const UNITY_35: &str = "3.5.7f6";

pub(crate) fn matches_main_data(file: &SerializedFile, version: &str) -> bool {
    let layout = match version {
        "3.0.0f5" | "3.1.0f4" => (8, 5),
        UNITY_35 => (9, 19),
        _ => return false,
    };
    !file.big_endian && file.unity_version == version && (file.format, file.platform) == layout
}

fn rows(r: &mut Reader<'_>, width: usize, context: &str) -> Result<usize> {
    let n = r.count(width)?;
    ensure!(n <= MAX_ROWS, "Unity format-8 {context} exceeds row budget");
    Ok(n)
}
fn align(r: &mut Reader<'_>) -> Result<()> {
    r.take((4 - r.position() % 4) % 4)?;
    Ok(())
}
fn bytes<'a>(r: &mut Reader<'a>) -> Result<&'a [u8]> {
    let count = r.count(1)?;
    let raw = r.take(count)?;
    align(r)?;
    Ok(raw)
}
fn string(r: &mut Reader<'_>) -> Result<String> {
    let raw = bytes(r)?;
    ensure!(raw.len() <= 16 * 1024, "Unity format-8 string bound");
    Ok(std::str::from_utf8(raw)
        .context("invalid Unity format-8 UTF-8")?
        .to_owned())
}
fn strings(r: &mut Reader<'_>, context: &str) -> Result<Vec<String>> {
    (0..rows(r, 4, context)?).map(|_| string(r)).collect()
}
fn end(r: &Reader<'_>, record: &str) -> Result<()> {
    ensure!(
        r.remaining() == 0,
        "unexpected Unity format-8 {record} tail: {} B",
        r.remaining()
    );
    Ok(())
}
fn manager(main: &SerializedFile, class: i32) -> Result<Vec<u8>> {
    let mut found = main.objects.iter().filter(|o| o.class_id == class);
    let one = found
        .next()
        .with_context(|| format!("Unity format-8 manager {class} missing"))?;
    ensure!(
        found.next().is_none(),
        "duplicate Unity format-8 manager {class}"
    );
    ensure!(one.size <= 16 << 20, "Unity format-8 manager {class} size");
    main.bytes(one)
}

// The original native BuildSettings transfers the vector first, followed by
// seven flags (eight in 3.1, adding isEducationalBuild), version and auth text.
fn build_scenes(main: &SerializedFile) -> Result<Vec<String>> {
    let b = manager(main, id::BUILD_SETTINGS)?;
    let mut r = Reader::new(&b);
    let paths = strings(&mut r, "BuildSettings.levels")?;
    ensure!(
        !paths.is_empty() && paths.iter().all(|p| !p.trim().is_empty()),
        "empty Unity format-8 scene path"
    );
    let count = match main.unity_version.as_str() {
        "3.1.0f4" => 8,
        UNITY_35 => 10,
        _ => 7,
    };
    ensure!(
        r.take(count)?.iter().all(|&flag| flag <= 1),
        "invalid Unity format-8 BuildSettings flag"
    );
    align(&mut r)?;
    let _version = string(&mut r)?;
    bytes(&mut r)?;
    if main.unity_version == UNITY_35 {
        let count = rows(&mut r, 8, "BuildSettings map")?;
        r.take(count * 8)?;
    }
    end(&r, "BuildSettings")?;
    Ok(paths)
}

fn plain_dll(name: &str) -> bool {
    name.len() > 4
        && name.ends_with(".dll")
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

fn assembly_names(main: &SerializedFile) -> Result<Vec<String>> {
    let b = manager(main, 116)?;
    let mut r = Reader::new(&b);
    let n = rows(&mut r, 8, "MonoManager.m_Scripts")?;
    r.take(n * 8)?; // set<PPtr<MonoScript>>, native Win32 FileID + PathID
    let names = strings(&mut r, "MonoManager.m_AssemblyNames")?;
    end(&r, "MonoManager")?;
    ensure!(
        names.iter().all(|n| plain_dll(n)),
        "invalid Unity format-8 Managed filename"
    );
    Ok(names)
}

fn identity(
    main: &SerializedFile,
    canvas: Option<[u32; 2]>,
) -> Result<(super::PlayerIdentity, [u32; 2])> {
    let b = manager(main, 129)?;
    let mut r = Reader::new(&b);
    if main.unity_version == UNITY_35 {
        flag(&mut r)?;
        align(&mut r)?;
        r.take(5 * 4)?;
    } else {
        bytes(&mut r)?;
        r.take(4 * 4)?;
        flag(&mut r)?;
        align(&mut r)?;
    }
    let company_name = string(&mut r)?;
    let product_name = string(&mut r)?;
    if main.unity_version == UNITY_35 {
        bytes(&mut r)?;
    }
    let default = [r.u32()?, r.u32()?];
    // Later PlayerSettings fields are intentionally not decoded here.
    let dimensions = canvas.unwrap_or(default);
    ensure!(
        dimensions.iter().all(|n| (1..=16384).contains(n)),
        "invalid Unity format-8 render dimensions"
    );
    Ok((
        super::PlayerIdentity {
            unity_version: main.unity_version.clone(),
            company_name,
            product_name,
        },
        dimensions,
    ))
}

/// Recognize the exact framework and standalone mainData bootstrap before
/// selecting this old Windows data layout in the launcher.
pub fn probe_unity3_win32(
    framework: Arc<dyn AssetReader>,
    main: Arc<dyn AssetReader>,
) -> Result<Option<[u32; 2]>> {
    probe(framework, main, false)
}

/// Recognize the original Windows standalone mainData layouts.
pub fn probe_unity3_standalone(
    framework: Arc<dyn AssetReader>,
    main: Arc<dyn AssetReader>,
) -> Result<Option<[u32; 2]>> {
    probe(framework, main, true)
}

fn probe(
    framework: Arc<dyn AssetReader>,
    main: Arc<dyn AssetReader>,
    win64: bool,
) -> Result<Option<[u32; 2]>> {
    let mut format = [0; 4];
    if crate::read_exact(main.as_ref(), 8, &mut format).is_err()
        || (u32::from_be_bytes(format) != 8 && !(win64 && u32::from_be_bytes(format) == 9))
    {
        return Ok(None);
    }
    let main = SerializedFile::open(main)?;
    if !matches_main_data(&main, &main.unity_version) {
        return Ok(None);
    }
    let bytes = crysirror_resource::read_all(framework.as_ref(), 8 << 20)?;
    let Ok(managed) = crysirror_dotnet::clr::metadata::Assembly::parse(&bytes) else {
        return Ok(None);
    };
    if !crate::player_objects::original_unity3_assembly(&managed, &main.unity_version) {
        return Ok(None);
    }
    build_scenes(&main)?;
    assembly_names(&main)?;
    Ok(Some(identity(&main, None)?.1))
}

pub(super) fn prepare(
    config: &Config,
    storage: Arc<dyn ClientStorage>,
    cancel: &Cancellation,
) -> Result<Option<Prepared>> {
    let path = |name: &str| VfsPath::new(Mount::Asset, &format!("{}/{name}", config.data_dir));
    let source = match storage.open_asset(&path("mainData")?) {
        Ok(s) => s,
        Err(Error::NotFound) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    cancel.check()?;
    let mut fmt = [0u8; 4];
    crate::read_exact(source.as_ref(), 8, &mut fmt)?;
    let format = u32::from_be_bytes(fmt);
    if !matches!(format, 8 | 9) {
        return Ok(None);
    }
    let main = SerializedFile::open(source).context("Unity mainData")?;
    // Early postsplit producers of format 9 can coexist with modern
    // globalgamemanagers. Only select the named format-9 revision.
    if format == 9 && main.unity_version != UNITY_35 {
        return Ok(None);
    }
    ensure!(
        matches_main_data(&main, &main.unity_version),
        "unverified Unity format-{format} release {} on target platform {}",
        main.unity_version, main.platform
    );
    let scenes = build_scenes(&main)?;
    let mut scripts = assembly_names(&main)?;
    for assembly in ["mscorlib.dll", "System.dll", "System.Xml.dll"] {
        if !scripts.iter().any(|s| s.eq_ignore_ascii_case(assembly)) {
            scripts.push(assembly.into());
        }
    }
    let mut limits = ResourceLimits::default();
    limits.max_loaded_assemblies = Some(128);
    limits.max_metadata_bytes = Some(128 << 20);
    let (mut vm, _) = crate::managed_runtime::load_player_domain(
        &path("Managed")?,
        "UnityEngine.dll",
        &scripts,
        RuntimeConfig {
            max_steps: Some(1 << 62),
            ..Default::default()
        },
        limits,
        |path| {
            cancel.check()?;
            Ok(storage.open_asset(path)?)
        },
    )?;
    ensure!(
        crate::player_objects::original_unity3_engine(&vm, &main.unity_version).is_some(),
        "mainData does not identify its original Win32 UnityEngine module or Win64 profile"
    );
    let corlib = vm
        .assemblies()
        .find(|(_, a)| a.name == "mscorlib")
        .map(|(id, _)| id)
        .context("original Unity mscorlib missing")?;
    vm.select_core_library_types(corlib, crate::native::CORLIB_IL_TYPES)?;
    crate::player_objects::install_legacy_constructor(&mut vm, &main.unity_version)?;
    vm.set_game_network_interfaces(Vec::new())?;
    let (identity, canvas) = identity(&main, config.canvas)?;
    crate::player_prefs::install(
        &mut vm,
        storage.clone(),
        &identity.company_name,
        &identity.product_name,
    )?;
    let catalog = crate::player_paths::install(&mut vm, &config.data_dir, storage.clone());
    let setup = crate::native::session::Setup {
        catalog,
        storage,
        data_dir: config.data_dir.clone(),
        registry: TreeRegistry::default(),
        build_scenes: scenes.clone(),
        unity_version: identity.unity_version.clone(),
        identity: crate::player_settings::ApplicationInfo {
            product: identity.product_name.clone(),
            company: identity.company_name.clone(),
            version: None,
            cloud_project: None,
            build_guid: None,
            pro_build: None,
        },
        canvas,
        log: Vec::new(),
    };
    Ok(Some(Prepared {
        native: Some(setup),
        display: DisplayClears::default(),
        canvas,
        domain: vm.into_shared(),
        identity,
        scene: StartupScene {
            game_objects: vec![],
            behaviours: vec![],
        },
        build_scenes: scenes,
        callbacks: vec![],
    }))
}

/// The native class 147 transfer contains a string-to-PPtr32 map (not
/// the AssetBundle class 142 preload vector / AssetInfo records).
pub(crate) fn resources(main: &SerializedFile) -> Result<Vec<(String, PPtr)>> {
    if !main
        .objects
        .iter()
        .any(|o| o.class_id == id::RESOURCE_MANAGER)
    {
        return Ok(Vec::new());
    }
    let b = manager(main, id::RESOURCE_MANAGER)?;
    let mut r = Reader::new(&b);
    let names = (0..rows(&mut r, 12, "ResourceManager.m_Container")?)
        .map(|_| Ok((string(&mut r)?.to_ascii_lowercase(), r.pptr()?)))
        .collect::<Result<_>>()?;
    if main.unity_version == UNITY_35 {
        // The additional vector stores an object with its dependent PPtrs.
        // It needs a preload policy before a nonempty vector can be admitted.
        ensure!(
            rows(&mut r, 12, "ResourceManager.m_DependentAssets")? == 0,
            "Unity 3.5 resource dependency preloading unsupported"
        );
    }
    end(&r, "ResourceManager")?;
    Ok(names)
}

fn floats<const N: usize>(r: &mut Reader<'_>) -> Result<Value> {
    let tuple = r.f32s::<N>()?;
    ensure!(
        tuple.iter().all(|v| v.is_finite()),
        "nonfinite Unity format-8 geometry"
    );
    Ok(Value::Floats(tuple.to_vec()))
}
fn scalar(r: &mut Reader<'_>) -> Result<Value> {
    let value = r.f32()?;
    ensure!(value.is_finite(), "nonfinite Unity format-8 float");
    Ok(Value::Float(f64::from(value)))
}
fn flag(r: &mut Reader<'_>) -> Result<Value> {
    let byte = r.u8()?;
    ensure!(byte <= 1, "invalid Unity format-8 boolean");
    Ok(Value::Bool(byte == 1))
}

fn pairs(
    r: &mut Reader<'_>,
    unit: usize,
    label: &str,
    mut value: impl FnMut(&mut Reader<'_>) -> Result<Value>,
) -> Result<Value> {
    let n = rows(r, 4 + unit, label)?;
    let pairs = (0..n)
        .map(|_| {
            Ok(Value::Struct(Fields(vec![
                ("first".into(), Value::String(string(r)?)),
                ("second".into(), value(r)?),
            ])))
        })
        .collect::<Result<_>>()?;
    Ok(Value::Array(pairs))
}

fn property_sheet(r: &mut Reader<'_>) -> Result<Value> {
    let tex = pairs(r, 24, "TexEnv", |r| {
        Ok(Value::Struct(Fields(vec![
            ("m_Texture".into(), Value::PPtr(r.pptr()?)),
            ("m_Scale".into(), floats::<2>(r)?),
            ("m_Offset".into(), floats::<2>(r)?),
        ])))
    })?;
    let scalars = pairs(r, 4, "Float", scalar)?;
    let colors = pairs(r, 16, "Color", floats::<4>)?;
    Ok(Value::Struct(Fields(vec![
        ("m_TexEnvs".into(), tex),
        ("m_Floats".into(), scalars),
        ("m_Colors".into(), colors),
    ])))
}

fn shaderlab_name(script: &[u8]) -> Result<String> {
    let title = std::str::from_utf8(script)
        .context("invalid format-8 ShaderLab UTF-8")?
        .trim_start()
        .strip_prefix("Shader")
        .map(str::trim_start)
        .and_then(|s| s.strip_prefix('"'))
        .and_then(|s| s.split_once('"'))
        .map(|(name, _)| name)
        .context("missing format-8 ShaderLab name")?;
    ensure!(
        !title.is_empty() && title.len() <= 1024 && !title.chars().any(char::is_control),
        "invalid format-8 ShaderLab name"
    );
    Ok(title.to_owned())
}

/// Decode only native field layouts proven in both Player templates, after
/// session admission. Unknown native classes and managed tails stay errors
/// rather than falling through to unrelated modern layouts.
pub(crate) fn decode(class: i32, data: &[u8]) -> Result<Fields> {
    decode_scene_object(class, data, false)
}

pub(crate) fn decode_35(class: i32, data: &[u8]) -> Result<Fields> {
    ensure!(
        matches!(class, id::GAME_OBJECT | id::TRANSFORM | id::MONO_BEHAVIOUR | id::CAMERA | id::MONO_SCRIPT | id::TEXT_ASSET | 81..=83),
        "unsupported Unity 3.5 stripped native class {class}"
    );
    decode_scene_object(class, data, true)
}

fn decode_scene_object(class: i32, data: &[u8], format_9: bool) -> Result<Fields> {
    let mut r = Reader::new(data);
    if class == id::MESH {
        // The rendering and managed Mesh path validates the raw body exactly
        // once on demand. A resource listing needs only the leading name.
        return Ok(Fields(vec![(
            "m_Name".into(),
            Value::String(string(&mut r)?),
        )]));
    }
    let values: Vec<(&str, Value)> = match class {
        id::GAME_OBJECT => {
            let components = (0..rows(&mut r, 12, "GameObject.m_Component")?)
                .map(|_| {
                    let _class = r.i32()?;
                    Ok(Value::PPtr(r.pptr()?))
                })
                .collect::<Result<_>>()?;
            vec![
                ("m_Component", Value::Array(components)),
                ("m_Layer", Value::Int(i64::from(r.u32()?))),
                ("m_Name", Value::String(string(&mut r)?)),
                ("m_Tag", Value::Int(i64::from(r.u16()?))),
                ("m_IsActive", flag(&mut r)?),
            ]
        }
        id::TRANSFORM => {
            let values = vec![
                ("m_GameObject", Value::PPtr(r.pptr()?)),
                ("m_LocalRotation", floats::<4>(&mut r)?),
                ("m_LocalPosition", floats::<3>(&mut r)?),
                ("m_LocalScale", floats::<3>(&mut r)?),
            ];
            let children = (0..rows(&mut r, 8, "Transform.m_Children")?)
                .map(|_| Ok(Value::PPtr(r.pptr()?)))
                .collect::<Result<_>>()?;
            [
                values,
                vec![
                    ("m_Children", Value::Array(children)),
                    ("m_Father", Value::PPtr(r.pptr()?)),
                ],
            ]
            .concat()
        }
        id::MONO_BEHAVIOUR | id::CAMERA => {
            let mut values = vec![
                ("m_GameObject", Value::PPtr(r.pptr()?)),
                ("m_Enabled", flag(&mut r)?),
            ];
            align(&mut r)?;
            if class == id::MONO_BEHAVIOUR {
                values.extend([
                    ("m_Script", Value::PPtr(r.pptr()?)),
                    ("m_Name", Value::String(string(&mut r)?)),
                ]);
            } else {
                values.extend([
                    ("m_ClearFlags", Value::Int(i64::from(r.u32()?))),
                    ("m_BackGroundColor", floats::<4>(&mut r)?),
                    ("m_NormalizedViewPortRect", floats::<4>(&mut r)?),
                    ("near clip plane", scalar(&mut r)?),
                    ("far clip plane", scalar(&mut r)?),
                    ("field of view", scalar(&mut r)?),
                    ("orthographic", flag(&mut r)?),
                ]);
                align(&mut r)?;
                values.extend([
                    ("orthographic size", scalar(&mut r)?),
                    ("m_Depth", scalar(&mut r)?),
                    ("m_CullingMask", Value::Int(i64::from(r.u32()?))),
                    ("m_RenderingPath", Value::Int(i64::from(r.i32()?))),
                    ("m_TargetTexture", Value::PPtr(r.pptr()?)),
                ]);
                if format_9 {
                    values.push(("m_HDR", flag(&mut r)?));
                }
            }
            values
        }
        id::MONO_SCRIPT => {
            let name = string(&mut r)?;
            let order = if format_9 {
                let order = r.i32()?;
                r.take(4)?; // properties word
                order
            } else {
                0
            };
            let values = vec![
                ("m_Name", Value::String(name)),
                ("m_ExecutionOrder", Value::Int(i64::from(order))),
                ("m_ClassName", Value::String(string(&mut r)?)),
                ("m_Namespace", Value::String(string(&mut r)?)),
                ("m_AssemblyName", Value::String(string(&mut r)?)),
            ];
            ensure!(r.u8()? == 0, "editor MonoScript in Win32 Unity Player");
            values
        }
        81 => audio::listener(&mut r)?,
        82 => audio::source(&mut r)?,
        83 if format_9 => audio::clip_35(&mut r)?,
        83 => audio::clip(&mut r)?,
        id::MESH_FILTER => vec![
            ("m_GameObject", Value::PPtr(r.pptr()?)),
            ("m_Mesh", Value::PPtr(r.pptr()?)),
        ],
        id::MESH_RENDERER => {
            let mut fields = vec![
                ("m_GameObject", Value::PPtr(r.pptr()?)),
                ("m_Enabled", flag(&mut r)?),
                ("m_CastShadows", flag(&mut r)?),
                ("m_ReceiveShadows", flag(&mut r)?),
            ];
            let lightmap = r.u8()?;
            // This branch only projects the verified unlightmapped Renderer.
            ensure!(
                lightmap == 255,
                "Unity format-8 baked lightmaps unsupported"
            );
            let lightmap_rect = floats::<4>(&mut r)?;
            let n = rows(&mut r, 8, "Renderer.m_Materials")?;
            let materials = (0..n)
                .map(|_| Ok(Value::PPtr(r.pptr()?)))
                .collect::<Result<_>>()?;
            ensure!(
                r.u32()? == 0 && r.pptr()?.is_null(),
                "Unity format-8 static batching unsupported"
            );
            fields.extend([
                ("m_LightmapIndex", Value::Int(0xffff)),
                ("m_LightmapTilingOffset", lightmap_rect),
                ("m_Materials", Value::Array(materials)),
            ]);
            fields
        }
        id::MATERIAL => vec![
            ("m_Name", Value::String(string(&mut r)?)),
            ("m_Shader", Value::PPtr(r.pptr()?)),
            ("m_SavedProperties", property_sheet(&mut r)?),
        ],
        48 => {
            let original_asset_name = string(&mut r)?;
            let raw = bytes(&mut r)?;
            let name = shaderlab_name(raw)?;
            // Old Shader serializes the ShaderLab string rather than the
            // modern parsed shader object. Preserve the true public name.
            // Compiled programs within this text are not executed.
            let _path_name = string(&mut r)?;
            vec![
                ("m_Name", Value::String(original_asset_name)),
                ("m_Format8ShaderName", Value::String(name)),
                ("m_SavedProperties", property_sheet(&mut r)?),
            ]
        }
        id::TEXT_ASSET => {
            let name = string(&mut r)?;
            let script = bytes(&mut r)?.to_vec();
            let file = string(&mut r)?;
            vec![
                ("m_Name", Value::String(name)),
                ("m_Script", Value::Bytes(script)),
                ("m_PathName", Value::String(file)),
            ]
        }
        _ => bail!("unsupported Unity format-8 Player native class {class}"),
    };
    end(&r, &format!("class {class} (including any managed fields)"))?;
    Ok(Fields(
        values.into_iter().map(|(n, v)| (n.into(), v)).collect(),
    ))
}

#[cfg(test)]
#[path = "player_legacy3_tests.rs"]
mod tests;
