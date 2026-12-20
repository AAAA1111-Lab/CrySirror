// SPDX-License-Identifier: MPL-2.0
//! Static scenes from early recursive type trees, using the shared GLB importer.

use crate::{
    PPtr, SerializedFile, TreeRegistry, class_id,
    managed::{Fields, Value},
    scene6::Scene6,
    unity6::{Mesh6, SubMesh6, TextureLevel},
    world6::{self, GlbOptions, GlbReport, SceneAssets},
};
use anyhow::{Context, Result, ensure};
use crysirror_core::path::{Mount, VfsPath};
use crysirror_image::ImageSurface;
use std::{collections::HashMap, sync::Arc};

mod mesh20;
pub(crate) mod mesh35;
pub(crate) mod mesh8_stock;
pub(crate) use mesh20::read_bind_poses;

/// Import the static geometry of `name`, including the referenced materials
/// and texture base levels. `open` resolves relative serialized filenames
/// inside the caller's asset root and returns `None` for absent resources.
pub fn import(
    name: &str,
    mut open: impl FnMut(&str) -> Result<Option<SerializedFile>>,
    options: &GlbOptions,
) -> Result<(Vec<Vec<u8>>, GlbReport)> {
    let mut assets = Assets {
        open: &mut open,
        files: HashMap::new(),
        meshes: HashMap::new(),
    };
    let file = assets.file(name)?.context("missing Unity scene")?;
    ensure!(matches!(file.format, 5 | 6 | 8) || (file.format == 9 && file.unity_version.starts_with("3.5.")),
        "unsupported early Unity scene format {}", file.format);
    ensure!(!file.types.is_empty(), "missing early Unity scene type trees");
    let mut scene = Scene6::load(&file, &TreeRegistry::default(), &|_| String::new())?;
    let expected = file
        .objects
        .iter()
        .filter(|obj| obj.class_id == class_id::GAME_OBJECT)
        .count();
    ensure!(
        scene.nodes.len() == expected,
        "incomplete Unity GameObject table"
    );
    let mut pending: Vec<_> = scene.roots.iter().map(|&root| (root, 0)).collect();
    let mut visited = vec![false; scene.nodes.len()];
    while let Some((node, depth)) = pending.pop() {
        ensure!(
            depth < 128 && !std::mem::replace(&mut visited[node], true),
            "invalid Unity scene hierarchy"
        );
        pending.extend(
            scene.nodes[node]
                .children
                .iter()
                .map(|&child| (child, depth + 1)),
        );
    }
    ensure!(
        visited.iter().all(|&node| node),
        "unreachable Unity scene nodes"
    );
    for filter in scene.nodes.iter_mut().flat_map(|node| &mut node.components) {
        if filter.class_id == world6::MESH_FILTER
            && filter.fields.get("m_Mesh").is_none()
            && let Some(mesh) = filter.fields.pptr("m_LodMesh")
        {
            filter.fields.0.push(("m_Mesh".into(), Value::PPtr(mesh)));
        }
    }
    world6::scene_glb(
        &scene,
        name,
        &scene.roots,
        &mut assets,
        options,
        &format!("CrySirror Unity format {}", file.format),
    )
}

struct Assets<'a> {
    open: &'a mut dyn FnMut(&str) -> Result<Option<SerializedFile>>,
    files: HashMap<String, Option<Arc<SerializedFile>>>,
    meshes: HashMap<(String, i64), Arc<Mesh6>>,
}

impl Assets<'_> {
    fn file(&mut self, name: &str) -> Result<Option<Arc<SerializedFile>>> {
        let path = VfsPath::new(Mount::Asset, name)?;
        let name = path.relative();
        if let Some(file) = self.files.get(name) {
            return Ok(file.clone());
        }
        let file = (self.open)(name)?.map(Arc::new);
        if let Some(file) = &file {
            ensure!((5..=9).contains(&file.format), "Unity asset {name} has unsupported early format {}", file.format);
        }
        self.files.insert(name.to_owned(), file.clone());
        Ok(file)
    }

    fn fields(&mut self, file: &str, id: i64, class: i32) -> Result<Fields> {
        let source = self
            .file(file)?
            .with_context(|| format!("missing Unity asset {file}"))?;
        let obj = source
            .object(id)
            .with_context(|| format!("missing Unity object {file}:{id}"))?;
        ensure!(
            obj.class_id == class,
            "unexpected Unity class in {file}:{id}"
        );
        source.decode(obj)
    }
}

fn original_stock8(file: &SerializedFile, name: &str) -> bool {
    name.eq_ignore_ascii_case("library/unity default resources")
        && (file.format, file.platform, file.big_endian) == (8, 5, false)
        && matches!(file.unity_version.as_str(), "3.2.0b3" | "3.4.0f1")
        && file.types.is_empty()
}

fn original_stock35(file: &SerializedFile, name: &str) -> bool {
    name.eq_ignore_ascii_case("library/unity default resources") && mesh35::matches_stock(file)
}

fn legacy_stock_material(bytes: &[u8]) -> Result<Fields> {
    let material = crate::classes::Material::read_legacy_stock(bytes)?;
    let pair = |name, value| Value::Struct(Fields(vec![
        ("first".into(), Value::String(name)),
        ("second".into(), value),
    ]));
    let textures = material.textures.into_iter().map(|(key, texture)| pair(key, Value::Struct(Fields(vec![
        ("m_Texture".into(), Value::PPtr(texture.texture)),
        ("m_Scale".into(), Value::Floats(texture.scale.to_vec())),
        ("m_Offset".into(), Value::Floats(texture.offset.to_vec())),
    ])))).collect();
    let floats = material.floats.into_iter().map(|(key, value)| pair(key, Value::Float(f64::from(value)))).collect();
    let colors = material.colors.into_iter().map(|(key, value)| pair(key, Value::Floats(value.to_vec()))).collect();
    Ok(Fields(vec![
        ("m_Name".into(), Value::String(material.name)),
        ("m_Shader".into(), Value::PPtr(material.shader)),
        ("m_SavedProperties".into(), Value::Struct(Fields(vec![
            ("m_TexEnvs".into(), Value::Array(textures)),
            ("m_Floats".into(), Value::Array(floats)),
            ("m_Colors".into(), Value::Array(colors)),
        ]))),
    ]))
}

impl SceneAssets for Assets<'_> {
    fn object(&mut self, file: &str, p: PPtr) -> Result<Option<(String, i64, i32, Fields)>> {
        if p.is_null() {
            return Ok(None);
        }
        let Some(current) = self.file(file)? else {
            return Ok(None);
        };
        let target = if p.file_id == 0 {
            file
        } else {
            current.external(p.file_id)?
        };
        let Some(source) = self.file(target)? else {
            return Ok(None);
        };
        let Some(obj) = source.object(p.path_id) else {
            return Ok(None);
        };
        let stock = original_stock8(&source, target) || original_stock35(&source, target);
        let fields = match obj.class_id {
            class_id::MATERIAL if stock => legacy_stock_material(&source.bytes(obj)?)?,
            world6::SHADER if stock => {
                let name = crate::classes::shader_name(&source.bytes(obj)?)?;
                Fields(vec![("m_Name".into(), Value::String(name))])
            }
            class_id::MATERIAL | world6::SHADER => source.decode(obj)?,
            _ => Fields::default(),
        };
        Ok(Some((target.to_owned(), obj.path_id, obj.class_id, fields)))
    }

    fn mesh(&mut self, file: &str, path_id: i64) -> Result<Arc<Mesh6>> {
        let key = (file.to_owned(), path_id);
        if let Some(mesh) = self.meshes.get(&key) {
            return Ok(mesh.clone());
        }
        let source = self.file(file)?.context("missing Unity mesh source")?;
        let info = source.object(path_id).context("missing early Unity Mesh")?;
        ensure!(info.class_id == class_id::MESH, "unexpected early Unity Mesh class");
        let decoded = if original_stock8(&source, file) {
            mesh8_stock::decode(&source.bytes(info)?)?.geometry
        } else if original_stock35(&source, file) {
            mesh35::decode_stock(&source.bytes(info)?)?.geometry
        } else {
            let fields = source.decode(info)?;
            if (source.format, source.platform, source.big_endian) == (9, -2, false)
                && source.unity_version.starts_with("3.5.")
            {
                mesh35::decode_editor(&fields)?
            } else if fields.get("m_IndexBuffer").is_some() {
                ensure!(source.format != 5 || source.big_endian,
                    "Unity format-5 indexed mesh requires the original byte order");
                mesh20::decode(&fields, source.format, source.big_endian)?
            } else {
                decode_mesh(&fields)?
            }
        };
        let decoded = Arc::new(decoded);
        self.meshes.insert(key, decoded.clone());
        Ok(decoded)
    }

    fn texture(&mut self, file: &str, path_id: i64) -> Result<ImageSurface> {
        let fields = self.fields(file, path_id, class_id::TEXTURE_2D)?;
        TextureLevel::select(&fields, 0)?.decode_legacy()
    }

    fn texture_size(&mut self, file: &str, path_id: i64) -> Result<(u32, u32)> {
        let fields = self.fields(file, path_id, class_id::TEXTURE_2D)?;
        Ok(TextureLevel::select(&fields, 0)?.dimensions())
    }
}

fn structure(value: &Value) -> Result<&Fields> {
    match value {
        Value::Struct(fields) => Ok(fields),
        _ => anyhow::bail!("expected Unity struct"),
    }
}

fn vector<const N: usize>(fields: &Fields, keys: [&str; N]) -> Result<[f32; N]> {
    let mut out = [0.; N];
    for (slot, key) in out.iter_mut().zip(keys) {
        *slot = fields
            .float(key)
            .with_context(|| format!("missing Unity mesh {key}"))? as f32;
        ensure!(slot.is_finite(), "non-finite Unity mesh {key}");
    }
    Ok(out)
}

fn decode_mesh(fields: &Fields) -> Result<Mesh6> {
    let mut mesh = Mesh6 {
        name: fields.string("m_Name").unwrap_or("").to_owned(),
        ..Default::default()
    };
    let xyz = ["x", "y", "z"];
    let vertices = fields
        .array("m_Vertices")
        .context("missing Unity mesh vertices")?;
    for v in vertices {
        mesh.positions.push(vector(structure(v)?, xyz)?);
    }
    for (index, name) in ["m_UV", "m_UV1"].into_iter().enumerate() {
        for uv in fields.array(name).unwrap_or_default() {
            mesh.uv[index].push(vector(structure(uv)?, ["x", "y"])?);
        }
    }
    // The GLB importer derives tangents from UVs. GooBall ships
    // non-finite tangents for some otherwise valid vertices.
    for basis in fields.array("m_TangentSpace").unwrap_or_default() {
        let basis = structure(basis)?;
        mesh.normals.push(vector(
            basis
                .fields("normal")
                .context("missing Unity mesh normal")?,
            xyz,
        )?);
    }
    let highest = fields
        .array("m_LODData")
        .and_then(|levels| levels.first())
        .context("missing Unity mesh LOD")?;
    let count = vertices.len() as u32;
    let index = |v: i64| -> Result<u32> {
        let v = u32::try_from(v)?;
        ensure!(v < count, "Unity mesh index {v} exceeds {count} vertices");
        Ok(v)
    };
    for part in structure(highest)?
        .array("m_MeshData")
        .context("missing Unity submeshes")?
    {
        let part = structure(part)?;
        let first = u32::try_from(mesh.indices.len())?;
        for face in part.array("faces").context("missing Unity face array")? {
            let face = structure(face)?;
            for key in ["v1", "v2", "v3"] {
                mesh.indices
                    .push(index(face.int(key).context("missing Unity face index")?)?);
            }
        }
        let strip = part.array("strips").context("missing Unity strip array")?;
        let strip: Vec<u32> = strip
            .iter()
            .map(|v| match v {
                Value::Int(v) => index(*v),
                _ => anyhow::bail!("invalid Unity strip index"),
            })
            .collect::<Result<_>>()?;
        for (triangle, window) in strip.windows(3).enumerate() {
            let [a, b, c] = [window[0], window[1], window[2]];
            if a != b && b != c && a != c {
                mesh.indices.extend(if triangle % 2 == 0 {
                    [a, b, c]
                } else {
                    [b, a, c]
                });
            }
        }
        mesh.submeshes.push(SubMesh6 {
            first_index: first,
            index_count: u32::try_from(mesh.indices.len())? - first,
            topology: 0,
            base_vertex: 0,
        });
    }
    Ok(mesh)
}

#[cfg(all(test, feature = "legacy-web"))]
mod tests {
    use super::*;
    use crysirror_core::service::MemoryAssetReader;
    use crysirror_resource::checksum::sha256;
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    fn open(path: &Path) -> Result<SerializedFile> {
        let bytes = fs::read(path).with_context(|| format!("open {}", path.display()))?;
        SerializedFile::open(Arc::new(MemoryAssetReader(bytes.into())))
    }

    fn index_digest(mesh: &Mesh6) -> String {
        let indices: Vec<_> = mesh
            .indices
            .iter()
            .flat_map(|index| index.to_le_bytes())
            .collect();
        sha256(&indices)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    fn check_indexed_stock(assets: &mut Assets<'_>, file: &str) -> Result<()> {
        for (path, vertices, triangles) in [
            (10200, 439, 760),
            (10202, 24, 12),
            (10203, 124, 80),
            (10204, 121, 200),
            (10205, 394, 636),
            (10206, 124, 80),
            (10207, 439, 760),
            (10208, 394, 636),
            (10209, 121, 200),
        ] {
            let mesh = assets.mesh(file, path)?;
            assert_eq!(mesh.positions.len(), vertices);
            assert_eq!(mesh.normals.len(), vertices);
            assert_eq!(mesh.tangents.len(), vertices);
            assert_eq!(mesh.uv[0].len(), vertices);
            assert_eq!(mesh.indices.len(), triangles * 3);
        }
        let referenced = assets.mesh(file, 10205)?;
        assert_eq!(referenced.name, "polySurface2");
        assert_eq!(
            index_digest(&referenced),
            "25bcd102fbd8369c1ec48af749f0001fa36f64f40458c2aa50e87ef6e7e35d52"
        );
        Ok(())
    }

    #[test]
    #[ignore = "set UNITY_3_BOOTCAMP_PROJECT and UNITY_3_BOOTCAMP_STOCK to the original 3.2.0f4 or 3.3.0f4 example and resource file"]
    fn original_unity_32_33_bootcamp_exports_static_models() -> Result<()> {
        const SCENE: &str = "Assets/Bootcamp.unity";
        const STOCK: &str = "library/unity default resources";
        let project = PathBuf::from(std::env::var_os("UNITY_3_BOOTCAMP_PROJECT").context("UNITY_3_BOOTCAMP_PROJECT")?);
        let stock = PathBuf::from(std::env::var_os("UNITY_3_BOOTCAMP_STOCK").context("UNITY_3_BOOTCAMP_STOCK")?);
        let mut open_file = |name: &str| {
            let path = if name == STOCK { stock.clone() } else { project.join(name) };
            path.is_file().then(|| open(&path)).transpose()
        };
        let mut assets = Assets { open: &mut open_file, files: HashMap::new(), meshes: HashMap::new() };
        let scene = assets.file(SCENE)?.context("original Bootcamp scene")?;
        assert_eq!((scene.unity_version.as_str(), scene.format, scene.platform), ("3.0.0f2", 8, -2));
        assert_eq!((scene.objects.len(), scene.externals.len()), (20_380, 549));
        let filter = scene.decode(scene.object(6473).context("Bootcamp stock MeshFilter")?)?;
        let (file, path, class, _) = assets.object(SCENE, filter.pptr("m_Mesh").context("MeshFilter.m_Mesh")?)?
            .context("Bootcamp Cube resource")?;
        assert_eq!((file.as_str(), path, class), (STOCK, 10202, class_id::MESH));
        let stock = assets.file(STOCK)?.context("original resource file")?;
        assert!(original_stock8(&stock, STOCK));
        assert_eq!(stock.objects.iter().filter(|object| object.class_id == class_id::MESH).count(), 9);
        for (path, vertices, triangles) in [
            (10200, 439, 760), (10202, 24, 12), (10203, 124, 80), (10204, 121, 200),
            (10205, 410, 670), (10206, 88, 80), (10207, 525, 760), (10208, 412, 670),
            (10209, 121, 200),
        ] {
            let mesh = assets.mesh(STOCK, path)?;
            for len in [mesh.positions.len(), mesh.normals.len(), mesh.tangents.len(), mesh.uv[0].len()] {
                assert_eq!(len, vertices, "stock Mesh {path}");
            }
            assert_eq!(mesh.indices.len(), triangles * 3);
        }
        let cube = assets.mesh(STOCK, 10202)?;
        assert_eq!(index_digest(&cube), "d105b81edc5ed352c7e39b7810c096f710651b32b03300bae8ddbba7bf834d66");
        let (_, _, _, fields) = assets.object(STOCK, PPtr { file_id: 0, path_id: 10302 })?.context("Default-Diffuse")?;
        let (_, _, _, shader) = assets.object(STOCK, fields.pptr("m_Shader").context("Default-Diffuse shader")?)?
            .context("Diffuse shader")?;
        let material = world6::UnityMaterial::decode(&fields, world6::shader_name(&shader));
        assert_eq!(material.name, "Default-Diffuse");
        assert_eq!(material.shader, "Diffuse");
        assert_eq!(material.colors["_Color"], [1., 1., 1., 0.5]);
        drop(assets);

        let (models, report) = import(SCENE, open_file, &GlbOptions::default())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!((report.renderers, report.materials, report.textures), (1089, 56, 80));
        assert_eq!(models.len(), 2);
        let mut skins = 0;
        let mut soldier = false;
        for glb in models {
            assert_eq!(&glb[..4], b"glTF");
            let json_bytes = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
            let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_bytes])?;
            skins += doc["skins"].as_array().context("Bootcamp GLB skin array")?.len();
            soldier |= doc["meshes"].as_array().context("Bootcamp GLB meshes")?.iter().any(|mesh| {
                mesh["name"] == "Soldier" && mesh["primitives"].as_array().is_some_and(|primitives| {
                    primitives.len() == 2 && primitives.iter().all(|p| p["attributes"]["JOINTS_0"].is_number())
                })
            });
        }
        assert_eq!(skins, 11);
        assert!(soldier, "original Soldier skin and two material primitives did not reach the GLB");
        Ok(())
    }

    #[test]
    #[ignore = "set UNITY_3_ANGRYBOTS_PROJECT and UNITY_3_ANGRYBOTS_STOCK to the original 3.4.2f3 or 3.5.7f6 example and resource file"]
    fn original_unity_34_35_angrybots_exports_static_models() -> Result<()> {
        const SCENE: &str = "Assets/AngryBots.unity";
        const STOCK: &str = "library/unity default resources";
        let project = PathBuf::from(std::env::var_os("UNITY_3_ANGRYBOTS_PROJECT").context("UNITY_3_ANGRYBOTS_PROJECT")?);
        let stock = PathBuf::from(std::env::var_os("UNITY_3_ANGRYBOTS_STOCK").context("UNITY_3_ANGRYBOTS_STOCK")?);
        let mut open_file = |name: &str| {
            let path = if name == STOCK { stock.clone() } else { project.join(name) };
            path.is_file().then(|| open(&path)).transpose()
        };
        let mut assets = Assets { open: &mut open_file, files: HashMap::new(), meshes: HashMap::new() };
        let scene = assets.file(SCENE)?.context("original AngryBots scene")?;
        let builtin = assets.file(STOCK)?.context("original resource file")?;
        assert_eq!(scene.format, builtin.format);
        match builtin.format {
            8 => {
                assert_eq!((scene.unity_version.as_str(), scene.objects.len(), scene.externals.len()), ("3.4.0f3", 48_439, 478));
                assert_eq!((builtin.unity_version.as_str(), builtin.objects.len()), ("3.4.0f1", 126));
            }
            9 => {
                assert_eq!((scene.unity_version.as_str(), scene.objects.len(), scene.externals.len()), ("3.5.0f5", 25_218, 475));
                assert_eq!((builtin.unity_version.as_str(), builtin.objects.len()), ("3.5.3f3", 131));
            }
            _ => anyhow::bail!("unexpected original AngryBots resource format {}", builtin.format),
        }
        let stock_meshes: Vec<_> = builtin.objects.iter().filter(|object| object.class_id == class_id::MESH).collect();
        assert_eq!(stock_meshes.len(), 9);
        for object in stock_meshes {
            let mesh = assets.mesh(STOCK, object.path_id)?;
            assert!(!mesh.positions.is_empty() && !mesh.indices.is_empty());
            assert_eq!(mesh.normals.len(), mesh.positions.len());
            assert_eq!(mesh.tangents.len(), mesh.positions.len());
        }
        let cube = assets.mesh(STOCK, 10202)?;
        assert_eq!(cube.positions[0], [0.5, -0.5, 0.5]);
        assert_eq!((cube.positions.len(), cube.indices.len(), cube.uv[1].len()), (24, 36, 24));
        assert_eq!(index_digest(&cube), "d105b81edc5ed352c7e39b7810c096f710651b32b03300bae8ddbba7bf834d66");
        drop(assets);

        let (models, report) = import(SCENE, open_file, &GlbOptions::default())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!((report.renderers, report.materials, report.textures), (3211, 57, 55));
        let [glb] = models.as_slice() else { anyhow::bail!("expected one original AngryBots GLB") };
        let json_bytes = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_bytes])?;
        assert_eq!(doc["skins"].as_array().context("AngryBots GLB skins")?.len(), 1);
        assert!(doc["meshes"].as_array().context("AngryBots GLB meshes")?.iter().any(|mesh| {
            mesh["name"] == "main_player_lorez" && mesh["primitives"].as_array().is_some_and(|primitives| {
                primitives.len() == 2 && primitives.iter().all(|primitive| primitive["attributes"]["JOINTS_0"].is_number())
            })
        }));
        Ok(())
    }

    // Dot's official-lod3d.tsv records the original mesh stream digests.
    #[test]
    #[ignore = "requires the original Unity 1.2.2 builtin resources and authored LodMesh witness"]
    fn original_unity_122_lodmesh_assets_export_static_geometry() -> Result<()> {
        let root = PathBuf::from(
            std::env::var_os("UNITY_12_LODMESH_BOOT").context("UNITY_12_LODMESH_BOOT")?,
        )
        .join("Contents");
        let builtin = root.join("Resources/unity default resources");
        let source = open(&builtin)?;
        assert_eq!(source.format, 5);
        assert_eq!(
            source
                .objects
                .iter()
                .filter(|o| o.class_id == class_id::MESH)
                .count(),
            5
        );
        for (id, vertices, triangles) in [
            (10200, 439, 760),
            (10202, 24, 12),
            (10203, 124, 80),
            (10204, 121, 200),
            (10205, 394, 644),
        ] {
            let mesh = decode_mesh(&source.decode(source.object(id).context("LodMesh")?)?)?;
            assert_eq!(mesh.positions.len(), vertices);
            assert_eq!(mesh.normals.len(), vertices);
            assert_eq!(mesh.uv[0].len(), vertices);
            assert_eq!(mesh.indices.len(), triangles * 3);
            if id == 10202 {
                assert_eq!(
                    index_digest(&mesh),
                    "7f5982614f9d75cefc5c886adb0ef7fd22f50dbd091b173604f517301dc677a6"
                );
            }
        }
        let (models, report) = import(
            "mainData",
            |name| match name {
                "mainData" => Ok(Some(open(&root.join("Data/mainData"))?)),
                "library/unity default resources" => Ok(Some(open(&builtin)?)),
                _ => Ok(None),
            },
            &GlbOptions::default(),
        )?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.renderers, 1);
        assert_eq!(models.len(), 1);
        assert_eq!(&models[0][..4], b"glTF");
        Ok(())
    }

    #[test]
    #[ignore = "requires the original Unity 2.0.0f6 Mac Island example and runtime resources"]
    fn original_unity_200_island_reference_loads_builtin_meshes() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("UNITY_20_SOURCE").context("UNITY_20_SOURCE")?);
        let mut open_file = |name: &str| match name {
            "Islands.unity" => Ok(Some(open(&root.join("reference/Islands.unity"))?)),
            "library/unity default resources" => {
                Ok(Some(open(&root.join("runtime/unity default resources"))?))
            }
            _ => Ok(None),
        };
        let mut assets = Assets {
            open: &mut open_file,
            files: HashMap::new(),
            meshes: HashMap::new(),
        };
        let island = assets.file("Islands.unity")?.context("Island scene")?;
        assert_eq!(island.format, 5);
        let filter = island.decode(island.object(4752).context("original Island MeshFilter")?)?;
        let object = filter
            .pptr("m_Mesh")
            .context("Island MeshFilter reference")?;
        let (file, id, class, _) = assets
            .object("Islands.unity", object)?
            .context("Island mesh")?;
        assert_eq!((id, class), (10205, class_id::MESH));
        let source = assets
            .file(&file)?
            .context("Island builtin resource file")?;
        assert!(source.big_endian);
        assert_eq!(
            source
                .objects
                .iter()
                .filter(|o| o.class_id == class_id::MESH)
                .count(),
            9
        );
        check_indexed_stock(&mut assets, &file)
    }

    fn check_format6_island(
        project: &Path,
        stock: &Path,
        owner: i64,
        filter: i64,
        stock_count: usize,
        check_meshes: impl Fn(&mut Assets<'_>, &str) -> Result<()>,
    ) -> Result<()> {
        for (order, big_endian) in [("little", false), ("big", true)] {
            let builtin = stock.join(format!("unity default resources player {order} endian"));
            let mut open_file = |name: &str| match name {
                "assets/islands.unity" => Ok(Some(open(&project.join("Assets/Islands.unity"))?)),
                "library/unity default resources" => Ok(Some(open(&builtin)?)),
                _ => Ok(None),
            };
            let mut assets = Assets { open: &mut open_file, files: HashMap::new(), meshes: HashMap::new() };
            let scene = assets.file("assets/islands.unity")?.context("original Island scene")?;
            assert_eq!((scene.format, scene.objects.len(), scene.externals.len()), (6, 4802, 87));
            let hier = Scene6::load(&scene, &TreeRegistry::default(), &|_| String::new())?;
            assert_eq!(hier.nodes.len(), 777);
            let node = &hier.nodes[hier.by_game_object[&owner]];
            assert_eq!(node.name, "Graphics");
            let filter = scene.decode(scene.object(filter).context("original Island MeshFilter")?)?;
            let mesh = filter.pptr("m_Mesh").context("original Island MeshFilter.m_Mesh")?;
            let (file, path, class, _) = assets.object("assets/islands.unity", mesh)?.context("original Island mesh")?;
            assert_eq!((path, class), (10205, class_id::MESH));
            let source = assets.file(&file)?.context("original stock resources")?;
            assert_eq!((source.format, source.big_endian, source.objects.len()), (6, big_endian, stock_count));
            check_meshes(&mut assets, &file)?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "set UNITY_25_INSTALLER_EXTRACT to the original 2.5.1 Windows Editor archive extraction"]
    fn original_unity_251_island_uses_format6_meshes_in_both_byte_orders() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("UNITY_25_INSTALLER_EXTRACT").context("UNITY_25_INSTALLER_EXTRACT")?);
        check_format6_island(&root.join("$DOCUMENTS/Unity Projects/Island Demo"),
            &root.join("Data/Resources"), 4748, 4751, 126, check_indexed_stock)
    }

    #[test]
    #[ignore = "set UNITY_21_INSTALLER_EXTRACT to the original 2.1.0f5 Unity and Examples package extraction"]
    fn original_unity_210_island_uses_format6_meshes_in_both_byte_orders() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("UNITY_21_INSTALLER_EXTRACT").context("UNITY_21_INSTALLER_EXTRACT")?);
        let project = root.join("example/Unity/Island Demo");
        check_format6_island(&project, &root.join("original/Unity/Unity.app/Contents/Resources"), 69, 72, 121, check_indexed_stock)?;
        let (models, report) = import("assets/islands.unity", |name| {
            let path = project.join(name);
            path.is_file().then(|| open(&path)).transpose()
        }, &GlbOptions { max_texture: 256, ..Default::default() })?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.renderers, 163, "{report:?}");
        assert_eq!(models.len(), 1);
        let bytes = u32::from_le_bytes(models[0][12..16].try_into()?) as usize;
        let json: serde_json::Value = serde_json::from_slice(&models[0][20..20 + bytes])?;
        assert!(json["skins"].as_array().is_some_and(|skins| skins.iter().any(|skin| {
            skin["joints"].as_array().is_some_and(|joints| joints.len() == 11)
        })), "original 2.1 renderer bind poses did not reach the GLB");
        Ok(())
    }

    #[test]
    #[ignore = "set UNITY_26_INSTALLER_EXTRACT to the original Unity 2.6.1 Windows Editor archive extraction"]
    fn original_unity_261_island_uses_separate_mesh_basis() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("UNITY_26_INSTALLER_EXTRACT").context("UNITY_26_INSTALLER_EXTRACT")?);
        let project = root.join("$DOCUMENTS/Unity Projects/Island Demo");
        check_format6_island(&project, &root.join("Data/Resources"), 4748, 4751, 129, |assets, file| {
            for (path, vertices, triangles) in [
                (10200, 421, 760), (10202, 24, 12), (10203, 106, 80), (10204, 121, 200),
                (10205, 409, 670), (10206, 106, 80), (10207, 421, 760), (10208, 409, 670), (10209, 121, 200),
            ] {
                let mesh = assets.mesh(file, path)?;
                assert_eq!(mesh.positions.len(), vertices);
                assert_eq!(mesh.normals.len(), vertices);
                assert_eq!(mesh.tangents.len(), vertices);
                assert_eq!(mesh.uv[0].len(), vertices);
                assert_eq!(mesh.indices.len(), triangles * 3);
            }
            let referenced = assets.mesh(file, 10205)?;
            assert_eq!(referenced.name, "polySurface2");
            assert_eq!(index_digest(&referenced), "40d616fb6d96ca7ee5cba601264197516a8655066d494d83cece708938313074");
            Ok(())
        })?;

        let (models, report) = import("assets/islands.unity", |name| {
            let path = project.join(name);
            path.is_file().then(|| open(&path)).transpose()
        }, &GlbOptions::default())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!((report.renderers, report.materials, report.textures), (163, 16, 15));
        let [glb] = models.as_slice() else { anyhow::bail!("expected one original Unity 2.6.1 Island GLB") };
        let json_bytes = u32::from_le_bytes(glb[12..16].try_into()?) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + json_bytes])?;
        assert!(doc["meshes"].as_array().context("Island GLB meshes")?.iter().any(|mesh| {
            mesh["name"] == "Seagull" && mesh["primitives"].as_array().is_some_and(|primitives| {
                primitives.iter().any(|primitive| primitive["attributes"]["JOINTS_0"].is_number())
            })
        }));
        Ok(())
    }

    #[test]
    #[ignore = "set UNITY_25_INSTALLER_EXTRACT to the original 2.5.1 archive scene, imported assets and stock resources"]
    fn original_unity_251_island_exports_static_models() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("UNITY_25_INSTALLER_EXTRACT").context("UNITY_25_INSTALLER_EXTRACT")?);
        let project = root.join("$DOCUMENTS/Unity Projects/Island Demo");
        let builtin = root.join("Data/Resources/unity default resources player little endian");
        let mut open_file = |name: &str| {
            let path = if name == "library/unity default resources" { builtin.clone() } else { project.join(name) };
            path.is_file().then(|| open(&path)).transpose()
        };
        let mut assets = Assets { open: &mut open_file, files: HashMap::new(), meshes: HashMap::new() };
        let helicopter = assets.mesh("library/metadata/1c/1c633570899f44905a4b3965c9138d47", 4300006)?;
        assert_eq!(helicopter.colors.len(), 950);
        assert_eq!(helicopter.colors[0], [15., 14., 6., 255.].map(|channel| channel / 255.));
        let (models, report) = import("assets/islands.unity", open_file, &GlbOptions { max_texture: 256, ..Default::default() })?;
        assert_eq!(report.renderers, 163, "{report:?}");
        assert_eq!(report.textures, 15, "{report:?}");
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let mut bridge = false;
        let mut bird = false;
        let mut colored_model = false;
        for model in &models {
            assert_eq!(&model[..4], b"glTF");
            let bytes = u32::from_le_bytes(model[12..16].try_into()?) as usize;
            let json: serde_json::Value = serde_json::from_slice(&model[20..20 + bytes])?;
            for mesh in json["meshes"].as_array().into_iter().flatten() {
                if mesh["name"] == "polySurface1" {
                    let counts = mesh["primitives"].as_array().into_iter().flatten().map(|part| {
                        let index = part["indices"].as_u64().unwrap() as usize;
                        json["accessors"][index]["count"].as_u64().unwrap()
                    }).collect::<Vec<_>>();
                    bridge |= counts == [2038 * 3, 1484 * 3];
                }
                if mesh["name"] == "Seagull" {
                    bird |= mesh["primitives"][0]["attributes"]["JOINTS_0"].is_number()
                        && mesh["primitives"][0]["attributes"]["WEIGHTS_0"].is_number();
                }
                if mesh["name"] == "body" {
                    let part = &mesh["primitives"][0];
                    let index = part["indices"].as_u64().unwrap() as usize;
                    colored_model |= json["accessors"][index]["count"] == 737 * 3;
                }
            }
        }
        assert!(bridge, "original Footbridge_2 submeshes were not exported");
        assert!(bird, "original Seagull skin was not exported");
        assert!(colored_model, "original helicopter body was not exported");
        eprintln!("original Unity 2.5.1 Island static world: {} renderers, {} GLBs, {} reported issues",
            report.renderers, models.len(), report.errors.len());
        Ok(())
    }
}
