// SPDX-License-Identifier: MPL-2.0
//! Indexed meshes from the Unity 2.0–2.5 recursive type trees.
use super::{Fields, Mesh6, SubMesh6, Value, structure, vector};
use anyhow::{Context, Result, bail, ensure};

pub(super) fn decode(fields: &Fields, format: u32, big_endian: bool) -> Result<Mesh6> {
    let records = |name| {
        fields
            .array(name)
            .with_context(|| format!("Unity 2.0 Mesh.{name}"))
    };
    ensure!(records("m_UV1")?.is_empty(), "unsupported early Unity Mesh.m_UV1");
    ensure!(
        fields.int("m_Use16BitIndices") == Some(1),
        "unsupported Unity 2.0 Mesh index width"
    );
    let Some(Value::Bytes(raw)) = fields.get("m_IndexBuffer") else {
        bail!("missing Unity 2.0 Mesh index buffer");
    };
    let xyz = ["x", "y", "z"];
    let vertices = records("m_Vertices")?;
    let n = vertices.len();
    ensure!(n <= 65536, "Unity 2.0 Mesh exceeds UInt16 vertex space");
    let mut mesh = Mesh6 {
        name: fields.string("m_Name").unwrap_or("").to_owned(),
        positions: vertices
            .iter()
            .map(|p| vector(structure(p)?, xyz))
            .collect::<Result<_>>()?,
        ..Default::default()
    };
    let basis = records("m_TangentSpace")?;
    let uv = records("m_UV")?;
    let colors = records("m_Colors")?;
    ensure!(colors.is_empty() || (format == 6 && !big_endian && colors.len() == n),
        "unsupported early Unity Mesh.m_Colors layout");
    ensure!(
        (basis.is_empty() || basis.len() == n) && (uv.is_empty() || uv.len() == n),
        "Unity 2.0 Mesh channel count mismatch"
    );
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
    for record in uv {
        mesh.uv[0].push(vector(structure(record)?, ["x", "y"])?);
    }
    for record in colors {
        let packed = structure(record)?.int("rgba").context("Unity format-6 packed vertex color")?;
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
    ensure!(!parts.is_empty() && (format == 6 || parts.len() == 1), "unsupported early Unity Mesh submesh count");
    let skin = records("m_Skin")?;
    if !skin.is_empty() {
        ensure!(format == 6, "unsupported Unity format-5 Mesh.m_Skin");
        read_skin(&mut mesh, skin, records("m_BindPose")?)?;
    }
    for part in parts {
        append_submesh(&mut mesh, structure(part)?, raw, big_endian)?;
    }
    Ok(mesh)
}

fn append_submesh(mesh: &mut Mesh6, part: &Fields, buffer: &[u8], big_endian: bool) -> Result<()> {
    let count = |name| -> Result<usize> {
        usize::try_from(part.int(name).with_context(|| format!("early Unity Mesh submesh {name}"))?)
            .with_context(|| format!("early Unity Mesh submesh {name} range"))
    };
    let start = count("firstByte")?;
    let indices = count("indexCount")?;
    let triangles = count("triangleCount")?;
    let strip = count("isTriStrip")?;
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

fn read_skin(mesh: &mut Mesh6, influences: &[Value], poses: &[Value]) -> Result<()> {
    ensure!(influences.len() == mesh.positions.len(), "Unity format-6 skin shape");
    mesh.bind_poses = read_bind_poses(poses)?;
    for influence in influences {
        let influence = structure(influence)?;
        let weights = vector(influence, ["weight[0]", "weight[1]", "weight[2]", "weight[3]"])?;
        ensure!(weights.iter().all(|&weight| weight >= 0.) && (weights.iter().sum::<f32>() - 1.).abs() < 0.002,
            "invalid Unity format-6 skin weights");
        let mut joints = [0; 4];
        for (i, joint) in joints.iter_mut().enumerate() {
            *joint = u16::try_from(influence.int(&format!("boneIndex[{i}]")).context("Unity format-6 joint")?)?;
            ensure!(poses.is_empty() || usize::from(*joint) < poses.len(), "Unity format-6 joint outside bind poses");
        }
        mesh.weights.push(weights);
        mesh.joints.push(joints);
    }
    Ok(())
}
