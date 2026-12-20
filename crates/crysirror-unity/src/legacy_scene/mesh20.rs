// SPDX-License-Identifier: MPL-2.0
//! Indexed meshes from the Unity 2.x and early Unity 3.x recursive type trees.
use super::{Fields, Mesh6, SubMesh6, Value, structure, vector};
use anyhow::{Context, Result, bail, ensure};

pub(super) fn decode(fields: &Fields, format: u32, big_endian: bool) -> Result<Mesh6> {
    // Unity 2.6 keeps the format-6 envelope while storing normals and tangents
    // in individual arrays beside the optional compressed mesh.
    let separate_basis = format == 8 || (format == 6
        && fields.fields("m_CompressedMesh").is_some()
        && fields.array("m_Normals").is_some()
        && fields.array("m_Tangents").is_some());
    if separate_basis {
        ensure!((format != 8 || !big_endian) && fields.int("m_MeshCompression") == Some(0),
            "unsupported early Unity Mesh vertex encoding");
    }
    let records = |name| {
        fields
            .array(name)
            .with_context(|| format!("early Unity Mesh.{name}"))
    };
    ensure!(separate_basis || records("m_UV1")?.is_empty(), "unsupported early Unity Mesh.m_UV1");
    ensure!(
        fields.int("m_Use16BitIndices") == Some(1),
        "unsupported early Unity Mesh index width"
    );
    let Some(Value::Bytes(raw)) = fields.get("m_IndexBuffer") else {
        bail!("missing early Unity Mesh index buffer");
    };
    let xyz = ["x", "y", "z"];
    let vertices = records("m_Vertices")?;
    let n = vertices.len();
    ensure!(n <= 65536, "early Unity Mesh exceeds UInt16 vertex space");
    let mut mesh = Mesh6 {
        name: fields.string("m_Name").unwrap_or("").to_owned(),
        positions: vertices
            .iter()
            .map(|p| vector(structure(p)?, xyz))
            .collect::<Result<_>>()?,
        ..Default::default()
    };
    let colors = records("m_Colors")?;
    ensure!(colors.is_empty() || (matches!(format, 6 | 8) && !big_endian && colors.len() == n),
        "unsupported early Unity Mesh.m_Colors layout");
    if separate_basis {
        mesh.normals = vertex_channel(records("m_Normals")?, xyz, n)?;
        mesh.tangents = vertex_channel(records("m_Tangents")?, ["x", "y", "z", "w"], n)?;
        mesh.uv[1] = vertex_channel(records("m_UV1")?, ["x", "y"], n)?;
    } else {
        let basis = records("m_TangentSpace")?;
        ensure!(basis.is_empty() || basis.len() == n, "early Unity Mesh tangent space count mismatch");
        for record in basis {
            let frame = structure(record)?;
            mesh.normals.push(vector(
                frame.fields("normal").context("Unity 2.0 Mesh normal")?,
                xyz,
            )?);
            let [x, y, z] = vector(
                frame.fields("tangent").context("Unity 2.0 Mesh tangent")?,
                xyz,
            )?;
            let [w] = vector(frame, ["handedness"])?;
            mesh.tangents.push([x, y, z, w]);
        }
    }
    mesh.uv[0] = vertex_channel(records("m_UV")?, ["x", "y"], n)?;
    for record in colors {
        let packed = structure(record)?.int("rgba").context("early Unity packed vertex color")?;
        let channels = u32::try_from(packed)?.to_le_bytes();
        mesh.colors.push(channels.map(|channel| f32::from(channel) / 255.));
    }
    let bounds = fields
        .fields("m_LocalAABB")
        .context("Unity 2.0 Mesh bounds")?;
    vector(
        bounds
            .fields("m_Center")
            .context("Unity 2.0 Mesh bounds center")?,
        xyz,
    )?;
    let extent = vector(
        bounds
            .fields("m_Extent")
            .context("Unity 2.0 Mesh bounds extent")?,
        xyz,
    )?;
    ensure!(
        extent.iter().all(|axis| *axis >= 0.),
        "negative Unity 2.0 Mesh extent"
    );

    let parts = records("m_SubMeshes")?;
    ensure!(!parts.is_empty() && (format != 5 || parts.len() == 1), "unsupported early Unity Mesh submesh count");
    let skin = records("m_Skin")?;
    if !skin.is_empty() {
        ensure!(matches!(format, 6 | 8), "unsupported early Unity Mesh.m_Skin");
        read_skin(&mut mesh, skin, records("m_BindPose")?)?;
    }
    for part in parts {
        IndexedPart::from_fields(structure(part)?)?.append(&mut mesh, raw, big_endian)?;
    }
    Ok(mesh)
}

fn vertex_channel<const N: usize>(records: &[Value], keys: [&str; N], count: usize) -> Result<Vec<[f32; N]>> {
    ensure!(records.is_empty() || records.len() == count, "early Unity Mesh vertex channel count mismatch");
    records.iter().map(|record| vector(structure(record)?, keys)).collect()
}

pub(super) struct IndexedPart {
    pub start: usize,
    pub indices: usize,
    pub triangles: usize,
    pub strip: usize,
}

impl IndexedPart {
    pub fn from_fields(part: &Fields) -> Result<Self> {
        let count = |name| -> Result<usize> {
            usize::try_from(part.int(name).with_context(|| format!("early Unity Mesh submesh {name}"))?)
                .with_context(|| format!("early Unity Mesh submesh {name} range"))
        };
        Ok(Self {
            start: count("firstByte")?,
            indices: count("indexCount")?,
            triangles: count("triangleCount")?,
            strip: count("isTriStrip")?,
        })
    }

    pub fn append(self, mesh: &mut Mesh6, buffer: &[u8], big_endian: bool) -> Result<()> {
        let Self { start, indices, triangles, strip } = self;
        ensure!(matches!(strip, 0 | 2) && start % 2 == 0, "unsupported early Unity Mesh topology or alignment");
        ensure!(indices <= 8 << 20 && triangles <= 2 << 20, "early Unity Mesh index budget");
        let end = start.checked_add(2 * indices).context("early Unity Mesh index buffer range")?;
        let raw = buffer.get(start..end).context("early Unity Mesh submesh outside index buffer")?;

        // The format-6 stock templates store the same UInt16 strips in the
        // byte order of each native Player resource file.
        let index = if big_endian { u16::from_be_bytes } else { u16::from_le_bytes };
        let source: Vec<_> = raw
            .chunks_exact(2)
            .map(|pair| u32::from(index([pair[0], pair[1]])))
            .collect();
        ensure!(
            source.iter().all(|&index| (index as usize) < mesh.positions.len()),
            "early Unity Mesh index outside vertices"
        );
        let first_index = mesh.indices.len();
        let expanded = triangles * 3;
        ensure!(first_index + expanded <= 6 << 20, "early Unity Mesh expanded index budget");
        if strip == 0 {
            ensure!(
                source.len() == expanded,
                "early Unity Mesh triangle-list count"
            );
            mesh.indices.extend(source);
        } else {
            mesh.indices.try_reserve(expanded)?;
            // Original strip parity advances even when a repeated index drops a triangle.
            for (at, triple) in source.windows(3).enumerate() {
                let [mut a, mut b, c] = <[u32; 3]>::try_from(triple)?;
                if a == b || b == c || a == c {
                    continue;
                }
                ensure!(
                    mesh.indices.len() - first_index < expanded,
                    "early Unity Mesh strip triangle count"
                );
                if at % 2 == 1 {
                    std::mem::swap(&mut a, &mut b);
                }
                mesh.indices.extend([a, b, c]);
            }
            ensure!(
                mesh.indices.len() - first_index == expanded,
                "early Unity Mesh strip triangle count"
            );
        }
        mesh.submeshes.push(SubMesh6 {
            first_index: u32::try_from(first_index)?,
            index_count: u32::try_from(expanded)?,
            topology: 0,
            base_vertex: 0,
        });
        Ok(())
    }
}

pub(crate) fn read_bind_poses(poses: &[Value]) -> Result<Vec<[f32; 16]>> {
    ensure!(poses.len() <= 65536, "early Unity bind pose count");
    let mut bind_poses = Vec::with_capacity(poses.len());
    for pose in poses {
        let pose = structure(pose)?;
        let mut matrix = [0.; 16];
        for (i, element) in matrix.iter_mut().enumerate() {
            let [value] = vector(pose, [format!("e{}{}", i % 4, i / 4).as_str()])?;
            *element = value;
        }
        bind_poses.push(matrix);
    }
    Ok(bind_poses)
}

pub(super) fn read_skin(mesh: &mut Mesh6, influences: &[Value], poses: &[Value]) -> Result<()> {
    ensure!(influences.len() == mesh.positions.len(), "early Unity skin shape");
    mesh.bind_poses = read_bind_poses(poses)?;
    for influence in influences {
        let influence = structure(influence)?;
        let weights = vector(influence, ["weight[0]", "weight[1]", "weight[2]", "weight[3]"])?;
        ensure!(weights.iter().all(|&weight| weight >= 0.) && (weights.iter().sum::<f32>() - 1.).abs() < 0.002,
            "invalid early Unity skin weights");
        let mut joints = [0; 4];
        for (i, joint) in joints.iter_mut().enumerate() {
            *joint = u16::try_from(influence.int(&format!("boneIndex[{i}]")).context("early Unity joint")?)?;
            ensure!(poses.is_empty() || usize::from(*joint) < poses.len(), "early Unity joint outside bind poses");
        }
        mesh.weights.push(weights);
        mesh.joints.push(joints);
    }
    Ok(())
}
