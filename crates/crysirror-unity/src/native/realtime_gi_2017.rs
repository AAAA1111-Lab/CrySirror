// SPDX-License-Identifier: MPL-2.0
//! Unity 2017.4 streamed Enlighten data. Owns authored renderer-to-system
//! registration and resolves archived system data; it does not solve
//! radiosity or advertise DynamicGI.SetEmissive.
use super::{
    Engine, R,
    assets::{LoadedFile, Source},
    world::Kind,
};
use crate::managed::{Fields, Value};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::AssetReader;
use std::{collections::BTreeMap, sync::Arc};

type Hash128 = [u8; 16];
const SUFFIXES: [&str; 6] = ["caw", "ecm", "iws.sse", "rgb", "rsc.sse", "vis"];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Receiver {
    pub system: usize,
    pub st_in_system: [f32; 4],
    pub instance_hash: Hash128,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Atlas {
    pub size: u32,
    pub hash: Hash128,
    pub first_system: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct RadiositySystem {
    pub input_hash: Hash128,
    pub radiosity_hash: Hash128,
    pub atlas: usize,
    pub offset: [u32; 2],
    chunk_paths: [String; 6],
    // Atlas/wrapper registration is independent of a usable source bundle.
    pub source: Result<SourceTextureHeader, String>,
}

#[derive(Clone, Debug)]
pub(crate) struct SceneGi {
    pub source_file: usize,
    pub receivers: BTreeMap<i32, Receiver>,
    pub systems: Vec<RadiositySystem>,
    pub atlases: Vec<Atlas>,
    global_atlas: Option<u16>,
}

fn hash(f: &Fields, key: &str) -> Result<Hash128> {
    let f = f.fields(key).with_context(|| format!("missing {key}"))?;
    let mut out = [0; 16];
    for (i, e) in out.iter_mut().enumerate() {
        *e = f
            .int(&format!("bytes[{i}]"))
            .and_then(|x| x.try_into().ok())
            .with_context(|| format!("invalid {key} byte {i}"))?;
    }
    Ok(out)
}

fn hex(hash: Hash128) -> String {
    hash.iter().map(|x| format!("{x:02x}")).collect()
}

fn num<T: TryFrom<i64>>(f: &Fields, key: &str) -> Result<T> {
    f.int(key)
        .and_then(|x| x.try_into().ok())
        .with_context(|| format!("invalid {key}"))
}

fn rows<'a>(map: &'a Fields, name: &str) -> Result<Vec<&'a Fields>> {
    map.array(name)
        .with_context(|| format!("missing {name}"))?
        .iter()
        .map(|v| {
            if let Value::Struct(f) = v {
                Ok(f)
            } else {
                anyhow::bail!("invalid {name} row")
            }
        })
        .collect()
}

fn read_exact(source: &dyn AssetReader, at: u64, out: &mut [u8]) -> Result<()> {
    let mut done = 0;
    while done < out.len() {
        let got = source
            .read_at(at + done as u64, &mut out[done..])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        ensure!(
            got > 0 && got <= out.len() - done,
            "truncated Enlighten chunk"
        );
        done += got;
    }
    Ok(())
}

fn le(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn chunk(file: &LoadedFile, path: &str) -> Result<Arc<dyn AssetReader>> {
    file.streams
        .get(path)
        .cloned()
        .with_context(|| format!("missing Enlighten chunk {path}"))
}

fn assert_header(file: &LoadedFile, paths: &[String; 6], input_hash: Hash128) -> Result<()> {
    for (i, path) in paths.iter().enumerate() {
        let source = chunk(file, path)?;
        let mut h = [0; 28];
        read_exact(&*source, 0, &mut h)?;
        match i {
            // Serialized system payloads share the original Enlighten header and input hash.
            0 | 2 | 4 => {
                let version = match i {
                    0 => 12,
                    2 => 17,
                    _ => 37,
                };
                ensure!(
                    le(&h, 0) == 0xad105174 && le(&h, 4) == version && h[8..24] == input_hash,
                    "invalid Enlighten header {path}"
                );
            }
            // Visibility payload stores the input hash after its GEVS/version fields.
            5 => ensure!(
                &h[4..8] == b"GEVS" && le(&h, 8) == 5 && h[12..28] == input_hash,
                "invalid Enlighten visibility header {path}"
            ),
            // Validate actual texture container in decode_rgb; .ecm is opaque.
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PackedRgb {
    pub header: SourceTextureHeader,
    /// One original four-byte packed texel per position; channel semantics
    /// and lighting color-space conversion are explicitly not inferred here.
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SourceTextureHeader {
    pub width: u32,
    pub height: u32,
    // Retain the stock GeoRgbxTexture fields; do not infer a display transfer.
    pub format_fields: [u32; 2],
    size: usize,
}
fn source_header(source: &dyn AssetReader) -> Result<SourceTextureHeader> {
    let mut header = [0; 48];
    read_exact(source, 0, &mut header)?;
    let size = source.len().map_err(|e| anyhow::anyhow!("{e}"))?;
    ensure!(
        &header[..4] == b"FORM"
            && u64::from(le(&header, 4)) + 8 == size
            && &header[8..16] == b"RTEXVERS"
            && le(&header, 16) == 4
            && le(&header, 20) == 1
            && &header[24..28] == b"BODY"
            && u64::from(le(&header, 28)) + 32 == size,
        "unsupported Enlighten RGB texture container"
    );
    let (width, height) = (le(&header, 32), le(&header, 36));
    let data = u64::from(width)
        .checked_mul(height.into())
        .and_then(|v| v.checked_mul(4));
    ensure!(
        width > 0
            && height > 0
            && width <= 8192
            && height <= 8192
            && data == size.checked_sub(48)
            && size <= 64 * 1024 * 1024,
        "invalid Enlighten RGB texture extent"
    );
    Ok(SourceTextureHeader {
        width,
        height,
        format_fields: [le(&header, 40), le(&header, 44)],
        size: size as usize - 48,
    })
}

fn decode_rgb(source: &dyn AssetReader) -> Result<PackedRgb> {
    let header = source_header(source)?;
    let mut bytes = vec![0; header.size];
    read_exact(source, 48, &mut bytes)?;
    Ok(PackedRgb { header, bytes })
}

impl SceneGi {
    pub(crate) fn initial_rgb(&self, file: &LoadedFile, system: usize) -> Result<PackedRgb> {
        let system = self
            .systems
            .get(system)
            .context("invalid Enlighten system")?;
        system
            .source
            .as_ref()
            .map_err(|err| anyhow::anyhow!("{err}"))?;
        let texture = decode_rgb(chunk(file, &system.chunk_paths[3])?.as_ref())?;
        let atlas = &self.atlases[system.atlas];
        ensure!(
            system.offset[0]
                .checked_add(texture.header.width)
                .is_some_and(|x| x <= atlas.size)
                && system.offset[1]
                    .checked_add(texture.header.height)
                    .is_some_and(|y| y <= atlas.size),
            "Enlighten RGB placement exceeds atlas"
        );
        Ok(texture)
    }
}

fn decode(
    source_file: usize,
    file: &LoadedFile,
    f: &Fields,
    live: impl Fn(i64) -> Option<i32>,
) -> Result<Option<SceneGi>> {
    let Some(map) = f.fields("m_EnlightenSceneMapping") else {
        return Ok(None);
    };
    let authored = rows(map, "m_Renderers")?;
    let systems = rows(map, "m_Systems")?;
    if systems.is_empty() {
        return Ok(None);
    }
    // Terrain/probesets use different archive records and are outside this import.
    ensure!(
        rows(map, "m_Probesets")?.is_empty() && rows(map, "m_TerrainChunks")?.is_empty(),
        "unsupported Enlighten probe or terrain archive"
    );
    let atlases: Vec<Atlas> = rows(map, "m_SystemAtlases")?
        .into_iter()
        .map(|atlas| {
            Ok(Atlas {
                size: num(atlas, "atlasSize")?,
                hash: hash(atlas, "atlasHash")?,
                first_system: num(atlas, "firstSystemId")?,
            })
        })
        .collect::<Result<_>>()?;
    let mut result = SceneGi {
        source_file,
        receivers: BTreeMap::new(),
        systems: Vec::new(),
        atlases,
        global_atlas: None,
    };
    for (i, system) in systems.iter().enumerate() {
        let input_hash = hash(system, "inputSystemHash")?;
        let radiosity_hash = hash(system, "radiositySystemHash")?;
        let atlas: usize = num(system, "atlasIndex")?;
        let a = result
            .atlases
            .get(atlas)
            .context("invalid Enlighten atlas index")?;
        let offset: [u32; 2] = [num(system, "atlasOffsetX")?, num(system, "atlasOffsetY")?];
        ensure!(
            a.first_system <= i && a.size > 0 && offset.iter().all(|&x| x < a.size),
            "invalid Enlighten atlas location"
        );
        let first: usize = num(system, "rendererIndex")?;
        let count: usize = num(system, "rendererSize")?;
        let entries = first
            .checked_add(count)
            .and_then(|end| authored.get(first..end))
            .context("invalid Enlighten renderer range")?;
        let h = hex(radiosity_hash);
        let path = format!("gi/{}/{}/{h}", file.name, &h[..2]);
        let chunk_paths = SUFFIXES.map(|ext| format!("{path}.{ext}"));
        let source = assert_header(file, &chunk_paths, input_hash)
            .and_then(|()| source_header(chunk(file, &chunk_paths[3])?.as_ref()))
            .and_then(|header| {
                ensure!(
                    offset[0]
                        .checked_add(header.width)
                        .is_some_and(|x| x <= a.size)
                        && offset[1]
                            .checked_add(header.height)
                            .is_some_and(|y| y <= a.size),
                    "Enlighten source placement exceeds atlas"
                );
                Ok(header)
            })
            .map_err(|err| format!("{err:#}"));
        result.systems.push(RadiositySystem {
            input_hash,
            radiosity_hash,
            atlas,
            offset,
            chunk_paths,
            source,
        });
        for entry in entries {
            ensure!(
                num::<usize>(entry, "systemId")? == i,
                "inconsistent Enlighten system id"
            );
            let ptr = entry
                .pptr("renderer")
                .context("missing Enlighten renderer PPtr")?;
            if ptr.is_null() {
                continue;
            }
            ensure!(ptr.file_id == 0, "non-local Enlighten renderer");
            // Only the scene's currently loaded instance. A copied GameObject
            // does not acquire authored GI registration by copying its fields.
            let Some(id) = live(ptr.path_id) else {
                continue;
            };
            let st_in_system: [f32; 4] = entry
                .components("dynamicLightmapSTInSystem")
                .and_then(|x| x.try_into().ok())
                .context("invalid Enlighten chart transform")?;
            ensure!(
                st_in_system.iter().all(|x| x.is_finite()),
                "non-finite Enlighten chart transform"
            );
            let r = Receiver {
                system: i,
                st_in_system,
                instance_hash: hash(entry, "instanceHash")?,
            };
            ensure!(
                result.receivers.insert(id, r).is_none(),
                "duplicate Enlighten renderer"
            );
        }
    }
    // Decode lazily: scene registration does not read/store full texel arrays.
    Ok(Some(result))
}

pub(super) fn register(engine: &Engine, file: usize, scene: i32) -> R<()> {
    if engine.unity_version != "2017.4.24f1" {
        return Ok(());
    }
    let source = {
        let mut files = engine.files()?;
        let f = &files.files[file];
        if f.bundle.is_none()
            || !f.file.unity_version.starts_with("2017.4.")
            || !f.name.starts_with("buildplayer-")
        {
            return Ok(());
        }
        let Some(info) = f.file.objects.iter().find(|i| i.class_id == 157) else {
            return Ok(());
        };
        let fields = files.decode(Source {
            file,
            path_id: info.path_id,
        });
        fields.map(|fields| (files.files[file].clone(), fields))
    };
    let data = source.and_then(|(file_info, fields)| -> Result<_> {
        let live = {
            let loaded = engine
                .loaded
                .lock()
                .map_err(|_| anyhow::anyhow!("loaded objects lock"))?;
            let w = engine.world().map_err(|e| anyhow::anyhow!("{e}"))?;
            let mut live = BTreeMap::new();
            if let Some(entries) = fields
                .fields("m_EnlightenSceneMapping")
                .and_then(|map| map.array("m_Renderers"))
            {
                for row in entries {
                    let Value::Struct(row) = row else { continue };
                    let Some(ptr) = row
                        .pptr("renderer")
                        .filter(|p| p.file_id == 0 && !p.is_null())
                    else {
                        continue;
                    };
                    let Some(&id) = loaded.get(&Source {
                        file,
                        path_id: ptr.path_id,
                    }) else {
                        continue;
                    };
                    let Some(o) = w.objects.get(&id) else {
                        continue;
                    };
                    let Kind::Component(c) = &o.kind else {
                        continue;
                    };
                    if matches!(o.class, 23 | 137) && w.go(c.go).is_ok_and(|g| g.scene == scene) {
                        live.insert(ptr.path_id, id);
                    }
                }
            }
            live
        };
        decode(file, &file_info, &fields, |path_id| {
            live.get(&path_id).copied()
        })
    });
    match data {
        Ok(Some(mut data)) => {
            for system in &data.systems {
                if let Err(err) = &system.source {
                    engine.warn(format!(
                        "Unity 2017 failed loading Enlighten source for {}: {err}",
                        hex(system.radiosity_hash)
                    ));
                }
            }
            let mut world = engine.world()?;
            let next = world
                .scenes
                .iter()
                .filter_map(|s| s.realtime_gi_2017.as_ref()?.global_atlas)
                .count();
            // The verified legacy archive layout has a single atlas per scene.
            // Multi-atlas placement / teardown is not inferred from that case.
            if data.atlases.len() == 1 && next < 65534 {
                let index = next as u16;
                for id in data.receivers.keys().copied() {
                    if let Ok(obj) = world.obj_mut(id)
                        && let Kind::Component(c) = &mut obj.kind
                    {
                        set_index(&mut c.fields, i64::from(index));
                    }
                }
                data.global_atlas = Some(index);
            }
            if let Some(s) = world.scene_mut(scene) {
                s.realtime_gi_2017 = Some(Box::new(data));
            }
        }
        Ok(None) => {}
        Err(err) => engine.warn(format!(
            "Unity 2017 realtime GI archive not imported: {err:#}"
        )),
    }
    Ok(())
}

const DYNAMIC_INDEX: &str = "m_LightmapIndexDynamic";

pub(crate) fn managed_index(value: i64) -> i32 {
    // The retail Renderer getter exposes 0xffff as -1. 0xfffe is distinct.
    if (0..=65534).contains(&value) {
        value as i32
    } else {
        -1
    }
}

fn set_index(fields: &mut Fields, value: i64) {
    super::bind::props::set_field(fields, DYNAMIC_INDEX, Value::Int(value));
}

pub(crate) fn release_scene(engine: &Engine, scene: i32) -> R<()> {
    if engine.unity_version != "2017.4.24f1" {
        return Ok(());
    }
    let mut world = engine.world()?;
    let Some(removed) = world
        .scene_mut(scene)
        .and_then(|s| s.realtime_gi_2017.as_mut()?.global_atlas.take())
    else {
        return Ok(());
    };
    let mut any_left = false;
    for atlas in world
        .scenes
        .iter_mut()
        .filter_map(|s| s.realtime_gi_2017.as_mut()?.global_atlas.as_mut())
    {
        any_left = true;
        if *atlas > removed {
            *atlas -= 1;
        }
    }
    // The player does not rewrite indices when destroying the last
    // realtime atlas. Otherwise it adjusts all surviving renderer fields
    // above the slot, even script-assigned out-of-range indices and clones.
    // Equal values and the 0xfffe/0xffff sentinels are not adjusted.
    if any_left {
        let ids: Vec<_> = world
            .objects
            .iter()
            .filter_map(|(&id, obj)| {
                let Kind::Component(c) = &obj.kind else {
                    return None;
                };
                let index = c.fields.int(DYNAMIC_INDEX)?;
                (index > i64::from(removed) && index < 65534).then_some((id, index))
            })
            .collect();
        for (id, index) in ids {
            if let Kind::Component(c) = &mut world.obj_mut(id)?.kind {
                set_index(&mut c.fields, index - 1);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::{bind, lifecycle, loader, session};
    use crysirror_core::{
        path::{Mount, VfsPath},
        state::ClientId,
    };
    use crysirror_dotnet::clr::Runtime;
    use std::path::PathBuf;

    #[test]
    #[ignore = "requires installed Emotion Creators Unity 2017 player and Karaoke archive"]
    fn installed_ec_2017_authored_enlighten_registration() -> Result<()> {
        let data = PathBuf::from(std::env::var("UNITY_MODULES_2017")?)
            .parent()
            .context("Emotion Creators player data")?
            .to_path_buf();
        let qa = PathBuf::from(std::env::var("UNITY_2017_GI_QA")?);
        let mut vfs =
            crysirror_runtime::vfs::DiskVfs::new(data.parent().context("game root")?, &qa)?;
        let c = ClientId(1);
        vfs.register(c, "unity", "2017-cloned-enlighten")?;
        let storage = vfs.storage(c)?;
        let path = VfsPath::new(Mount::Asset, "abdata/map/scene/00_37.unity3d")?;
        let b = crate::bundle::Bundle::open(storage.open_asset(&path)?)?;
        let e = session::empty_engine("2017.4.24f1", [640, 480]);
        *e.files()? = super::super::assets::Files::new(
            storage,
            data.file_name().unwrap().to_str().unwrap(),
            Default::default(),
        );
        let file = {
            let mut files = e.files()?;
            let bid = files.open_bundle(&path, b)?;
            files.bundles[bid]
                .files
                .iter()
                .copied()
                .find(|&i| files.files[i].name == "buildplayer-karaoke")
                .context("authored scene file")?
        };
        let mut vm = Runtime::with_game_config(Default::default());
        for f in [
            "mscorlib.dll",
            "UnityEngine.CoreModule.dll",
            "UnityEngine.PhysicsModule.dll",
            "UnityEngine.AnimationModule.dll",
            "UnityEngine.dll",
        ] {
            vm.load_assembly(&std::fs::read(data.join("Managed").join(f))?)?;
        }
        bind::install(&mut vm, &e);
        let scene = e.world()?.new_scene("Karaoke", "Karaoke.unity", -1);
        e.world()?.active_scene = scene;
        loader::load_scene(&e, &mut vm, file, scene)?;
        let gi = e
            .world()?
            .scene(scene)
            .and_then(|s| s.realtime_gi_2017.clone())
            .with_context(|| format!("live original registration missing: {:?}", e.log.lock()))?;
        assert_eq!(gi.source_file, file);
        assert_eq!(gi.receivers.len(), 35);
        assert_eq!(gi.systems.len(), 2);
        assert_eq!(gi.atlases.iter().map(|a| a.size).collect::<Vec<_>>(), [128]);
        assert_eq!(
            hex(gi.systems[0].radiosity_hash),
            "64b99ab747399cf57e61465f6f7bae00"
        );
        assert_eq!(
            hex(gi.systems[0].input_hash),
            "2706cc3331727e02cca80052d4eb786e"
        );
        let rgb = gi.initial_rgb(&e.files()?.files[file], 0)?;
        assert_eq!(
            (rgb.header.width, rgb.header.height, rgb.bytes.len()),
            (52, 56, 11648)
        );
        let rgb2 = gi.initial_rgb(&e.files()?.files[file], 1)?;
        assert_eq!(
            (rgb2.header.width, rgb2.header.height, rgb2.bytes.len()),
            (60, 56, 13440)
        );
        assert_eq!(&rgb.bytes[0..8], &[0, 128, 128, 0, 0, 128, 128, 0]);
        assert_eq!(&rgb2.bytes[0..8], &[128, 128, 0, 0, 128, 128, 0, 0]);
        // Fingerprints of every packed texel from the original player's
        // live GeoRgbxTexture resource cache, not an assumed screenshot palette.
        let fnv = |v: &[u8]| {
            v.iter().fold(14695981039346656037u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(1099511628211)
            })
        };
        assert_eq!(rgb.header.format_fields, [0, 0]);
        assert_eq!(rgb2.header.format_fields, [0, 0]);
        assert_eq!(fnv(&rgb.bytes), 0x9d1d25b37eb35b3c);
        assert_eq!(fnv(&rgb2.bytes), 0x79119243cc07b0eb);
        // Wrong extension/container and an unrelated system hash are rejected.
        let f = e.files()?.files[file].clone();
        assert!(decode_rgb(chunk(&f, &gi.systems[0].chunk_paths[1])?.as_ref()).is_err());
        assert!(assert_header(&f, &gi.systems[0].chunk_paths, gi.systems[1].input_hash).is_err());
        // Match original stock source identity, not just a matching lightmap index.
        let wall = gi
            .receivers
            .iter()
            .find_map(|(&id, r)| {
                let w = e.world().ok()?;
                let Kind::Component(c) = &w.objects.get(&id)?.kind else {
                    return None;
                };
                (w.objects.get(&c.go)?.name == "o_koi_map102_kabe00_00").then_some((id, c.go, r))
            })
            .context("original authored wall")?;
        let ty = e.managed_type(&vm, "UnityEngine.MeshRenderer")?;
        let fake = bind::core::create_game_object(&e, &mut vm, None, "GI fake LM0", false)?;
        let fake_renderer = bind::core::add_component(&e, &mut vm, fake, &ty)?;
        // Assign the original dynamic-lightmap index to an invented renderer.
        let mut world = e.world()?;
        if let Kind::Component(c) = &mut world.obj_mut(fake_renderer)?.kind {
            c.fields
                .0
                .push(("m_LightmapIndexDynamic".into(), Value::Int(0)));
        }
        drop(world);
        assert!(!gi.receivers.contains_key(&fake_renderer));
        let (_, clones) = loader::instantiate(&e, &mut vm, wall.1, None, scene)?;
        assert!(!gi.receivers.contains_key(&clones[&wall.0]));
        // The production loader publishes a distinct identity namespace for
        // a second additive instance while sharing original immutable assets.
        let second_file = e
            .files()?
            .scene_instance(file, &std::collections::HashSet::from([file]));
        let other = e.world()?.new_scene("Karaoke", "Karaoke.unity", -1);
        loader::load_scene(&e, &mut vm, second_file, other)?;
        let other_gi = e
            .world()?
            .scene(other)
            .and_then(|s| s.realtime_gi_2017.clone())
            .context("separate registration for additive scene")?;
        assert_eq!(other_gi.receivers.len(), 35);
        assert!(
            other_gi
                .receivers
                .keys()
                .all(|id| !gi.receivers.contains_key(id))
        );
        lifecycle::destroy_now(&e, &mut vm, wall.0)?;
        let world = e.world()?;
        assert!(!world.objects.contains_key(&wall.0));
        assert!(
            !world
                .scene(scene)
                .and_then(|s| s.realtime_gi_2017.as_ref())
                .unwrap()
                .receivers
                .contains_key(&wall.0)
        );
        assert_eq!(
            world
                .scene(other)
                .and_then(|s| s.realtime_gi_2017.as_ref())
                .unwrap()
                .receivers
                .len(),
            35
        );
        drop(world);
        verify_managed_atlas_lifetime(&e, &mut vm, file, second_file, scene, other)?;
        // Stock retains all authored index assignments if only one .rgb is
        // absent. Another system still has the identical source texture.
        let variant = e
            .files()?
            .scene_instance(file, &std::collections::HashSet::from([file, second_file]));
        assert_ne!(variant, file);
        e.files()?.files[variant]
            .streams
            .remove(&gi.systems[0].chunk_paths[3])
            .context("omit only first .rgb")?;
        let partial = e.world()?.new_scene("Karaoke", "Karaoke.unity", -1);
        loader::load_scene(&e, &mut vm, variant, partial)?;
        let state = e
            .world()?
            .scene(partial)
            .and_then(|s| s.realtime_gi_2017.clone())
            .context("missing .rgb erased authored scene")?;
        assert_eq!(state.receivers.len(), 35);
        assert_eq!(state.global_atlas, Some(0));
        assert!(
            state.systems[0]
                .source
                .as_ref()
                .unwrap_err()
                .contains("missing Enlighten chunk")
        );
        assert_eq!(state.systems[1].source.as_ref().unwrap().width, 60);
        assert!(state.initial_rgb(&e.files()?.files[variant], 0).is_err());
        assert_eq!(
            fnv(&state.initial_rgb(&e.files()?.files[variant], 1)?.bytes),
            0x79119243cc07b0eb
        );

        Ok(())
    }
    fn verify_managed_atlas_lifetime(
        e: &Engine,
        vm: &mut Runtime,
        file: usize,
        second_file: usize,
        first: i32,
        second: i32,
    ) -> Result<()> {
        use crysirror_dotnet::clr::{MethodHandle, Value as Managed, metadata::TypeSig};
        let third_file = e
            .files()?
            .scene_instance(file, &std::collections::HashSet::from([file, second_file]));
        let third = e.world()?.new_scene("Karaoke", "Karaoke.unity", -1);
        loader::load_scene(e, vm, third_file, third)?;
        let backdrop = e.world()?.new_scene("Backdrop", "Backdrop.unity", 0);
        {
            let mut world = e.world()?;
            for h in [first, second, third, backdrop] {
                world.scene_mut(h).unwrap().loaded = true;
            }
            world.active_scene = third;
        }
        let class = "UnityEngine.Renderer";
        let ty = e.managed_type(vm, class)?;
        let get = vm.find_method(ty.assembly, class, "get_realtimeLightmapIndex", 0)?;
        let set = vm.find_method(ty.assembly, class, "set_realtimeLightmapIndex", 1)?;
        let baked = vm.find_method(ty.assembly, class, "get_lightmapIndex", 0)?;
        let st = vm.find_method(ty.assembly, class, "get_realtimeLightmapScaleOffset", 0)?;
        let get_index = |vm: &mut Runtime, id| -> Result<i32> {
            let wrapper = e.world()?.wrapper(id)?;
            Ok(vm
                .invoke(get.clone(), &[wrapper])?
                .context("managed getter")?
                .as_i32()?)
        };
        let set_index = |vm: &mut Runtime, id, index| -> Result<()> {
            let wrapper = e.world()?.wrapper(id)?;
            vm.invoke(set.clone(), &[wrapper, Managed::I32(index)])?;
            Ok(())
        };
        let get_wall = |scene| -> Result<i32> {
            let w = e.world()?;
            let gi = &w.scene(scene).context("scene")?.realtime_gi_2017;
            gi.as_ref()
                .context("authored GI")?
                .receivers
                .keys()
                .copied()
                .find(|&id| {
                    let Some(obj) = w.objects.get(&id) else {
                        return false;
                    };
                    let Kind::Component(c) = &obj.kind else {
                        return false;
                    };
                    w.objects
                        .get(&c.go)
                        .is_some_and(|o| o.name == "o_koi_map102_kabe00_00")
                })
                .context("authored wall")
        };
        let (wall2, wall3) = (get_wall(second)?, get_wall(third)?);
        assert_eq!([get_index(vm, wall2)?, get_index(vm, wall3)?], [1, 2]);
        let owner = e.world()?.owner(wall3)?;
        let (_, cloned) = loader::instantiate(e, vm, owner, None, backdrop)?;
        let clone = cloned[&wall3];
        assert_eq!(get_index(vm, clone)?, 2);
        set_index(vm, wall3, 9)?;
        assert_eq!(get_index(vm, wall3)?, 9);
        let wall3_wrapper = e.world()?.wrapper(wall3)?;
        let baked_before = vm
            .invoke(baked.clone(), std::slice::from_ref(&wall3_wrapper))?
            .context("baked index")?
            .as_i32()?;
        assert_eq!(baked_before, 4);
        let st_read = |vm: &mut Runtime| -> Result<[f32; 4]> {
            let v = vm
                .invoke(st.clone(), std::slice::from_ref(&wall3_wrapper))?
                .context("realtime ST")?;
            Ok(e.layouts.vec4(vm, &v)?.to_array())
        };
        let st_before = st_read(vm)?;
        for (v, stock) in st_before
            .into_iter()
            .zip([0.15625_f32, 0.171875, 0.46875, 0.171875])
        {
            assert!(v.to_bits().abs_diff(stock.to_bits()) <= 1);
        }
        let wall_type = e.managed_type(vm, "UnityEngine.MeshRenderer")?;
        e.world()?.active_scene = backdrop;
        let mut extra = Vec::new();
        for supplied in [-2, -1, 0, 1, 2, 3, 7, 65533, 65534, 65535, 65536] {
            let node = bind::core::create_game_object(e, vm, None, "Manual dynamic index", false)?;
            let id = bind::core::add_component(e, vm, node, &wall_type)?;
            set_index(vm, id, supplied)?;
            extra.push(id);
        }
        let indices = |vm: &mut Runtime| -> Result<Vec<i32>> {
            extra.iter().map(|&id| get_index(vm, id)).collect()
        };
        assert_eq!(indices(vm)?, [-1, -1, 0, 1, 2, 3, 7, 65533, 65534, -1, -1]);
        let sm = e.managed_type(vm, "UnityEngine.SceneManagement.SceneManager")?;
        let a = vm.assembly(sm.assembly)?;
        let unload = a
            .type_def(sm.token)?
            .methods
            .iter()
            .copied()
            .find(|&t| {
                a.method(t).is_ok_and(|m| {
                    m.name == "UnloadSceneAsync"
                        && m.signature.params.len() == 1
                        && !matches!(m.signature.params[0], TypeSig::String | TypeSig::I4)
                })
            })
            .context("installed UnloadSceneAsync(Scene)")?;
        let unload = MethodHandle::new(sm.assembly, unload);
        let dispose = |vm: &mut Runtime, h| -> Result<()> {
            let scene = bind::core::scene_value(e, vm, h)?;
            ensure!(
                !vm.invoke(unload.clone(), &[scene])?
                    .context("scene operation")?
                    .is_null(),
                "unload returned no operation"
            );
            bind::scenes::process_requests(e, vm)?;
            assert!(e.world()?.scene(h).is_none());
            Ok(())
        };
        dispose(vm, second)?;
        assert_eq!([get_index(vm, wall3)?, get_index(vm, clone)?], [8, 1]);
        assert_eq!(indices(vm)?, [-1, -1, 0, 1, 1, 2, 6, 65532, 65534, -1, -1]);
        dispose(vm, first)?;
        assert_eq!([get_index(vm, wall3)?, get_index(vm, clone)?], [7, 0]);
        let before_last = [-1, -1, 0, 0, 0, 1, 5, 65531, 65534, -1, -1];
        assert_eq!(indices(vm)?, before_last);
        assert_eq!(st_read(vm)?, st_before);
        assert_eq!(
            vm.invoke(baked, std::slice::from_ref(&wall3_wrapper))?
                .context("baked index")?
                .as_i32()?,
            baked_before
        );
        dispose(vm, third)?;
        assert_eq!(indices(vm)?, before_last);
        Ok(())
    }
}
