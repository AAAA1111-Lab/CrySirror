// SPDX-License-Identifier: MPL-2.0
//! Static scenes from early format-5 files, using the shared GLB importer.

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
        "CrySirror Unity format 5",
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
            ensure!(file.format == 5, "Unity asset {name} is not format 5");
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
        let fields = match obj.class_id {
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
        let fields = self.fields(file, path_id, class_id::MESH)?;
        let decoded = if fields.get("m_IndexBuffer").is_some() {
            let source = self.file(file)?.context("missing Unity mesh source")?;
            ensure!(
                source.big_endian,
                "Unity format-5 indexed mesh requires the original byte order"
            );
            mesh20::decode(&fields)?
        } else {
            decode_mesh(&fields)?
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
            let mesh = assets.mesh(&file, path)?;
            assert_eq!(mesh.positions.len(), vertices);
            assert_eq!(mesh.normals.len(), vertices);
            assert_eq!(mesh.tangents.len(), vertices);
            assert_eq!(mesh.uv[0].len(), vertices);
            assert_eq!(mesh.indices.len(), triangles * 3);
        }
        let referenced = assets.mesh(&file, id)?;
        assert_eq!(referenced.name, "polySurface2");
        assert_eq!(
            index_digest(&referenced),
            "25bcd102fbd8369c1ec48af749f0001fa36f64f40458c2aa50e87ef6e7e35d52"
        );
        Ok(())
    }
}
