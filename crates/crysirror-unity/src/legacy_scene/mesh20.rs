// SPDX-License-Identifier: MPL-2.0
//! Rigid indexed meshes from the Unity 2.0.0f6 Mac format-5 resources.
use super::{Fields, Mesh6, SubMesh6, Value, structure, vector};
use anyhow::{Context, Result, bail, ensure};

pub(super) fn decode(fields: &Fields) -> Result<Mesh6> {
    let records = |name| {
        fields
            .array(name)
            .with_context(|| format!("Unity 2.0 Mesh.{name}"))
    };
    for name in ["m_Skin", "m_UV1", "m_Colors"] {
        ensure!(
            records(name)?.is_empty(),
            "unsupported Unity 2.0 Mesh.{name}"
        );
    }
    ensure!(
        fields.int("m_Use16BitIndices") == Some(1),
        "unsupported Unity 2.0 Mesh index width"
    );
    let Some(Value::Bytes(raw)) = fields.get("m_IndexBuffer") else {
        bail!("missing Unity 2.0 Mesh index buffer");
    };
    let [part] = records("m_SubMeshes")? else {
        bail!("unsupported Unity 2.0 Mesh submesh count");
    };
    let part = structure(part)?;
    let count = |name| -> Result<usize> {
        usize::try_from(
            part.int(name)
                .with_context(|| format!("Unity 2.0 Mesh submesh {name}"))?,
        )
        .with_context(|| format!("Unity 2.0 Mesh submesh {name} range"))
    };
    let start = count("firstByte")?;
    let indices = count("indexCount")?;
    let triangles = count("triangleCount")?;
    let strip = count("isTriStrip")?;
    ensure!(
        matches!(strip, 0 | 2) && start % 2 == 0,
        "unsupported Unity 2.0 Mesh topology or alignment"
    );
    ensure!(
        indices <= 8 << 20 && triangles <= 2 << 20,
        "Unity 2.0 Mesh index budget"
    );
    let end = start
        .checked_add(2 * indices)
        .context("Unity 2.0 Mesh index buffer range")?;
    let raw = raw
        .get(start..end)
        .context("Unity 2.0 Mesh submesh outside index buffer")?;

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

    let source: Vec<_> = raw
        .chunks_exact(2)
        .map(|pair| u32::from(u16::from_be_bytes([pair[0], pair[1]])))
        .collect();
    ensure!(
        source.iter().all(|&index| (index as usize) < n),
        "Unity 2.0 Mesh index outside vertices"
    );
    if strip == 0 {
        ensure!(
            source.len() == triangles * 3,
            "Unity 2.0 Mesh triangle-list count"
        );
        mesh.indices = source;
    } else {
        mesh.indices.try_reserve_exact(triangles * 3)?;
        // Original strip parity advances even when a repeated index drops a triangle.
        for (at, triple) in source.windows(3).enumerate() {
            let [mut a, mut b, c] = <[u32; 3]>::try_from(triple)?;
            if a == b || b == c || a == c {
                continue;
            }
            ensure!(
                mesh.indices.len() < triangles * 3,
                "Unity 2.0 Mesh strip triangle count"
            );
            if at % 2 == 1 {
                std::mem::swap(&mut a, &mut b);
            }
            mesh.indices.extend([a, b, c]);
        }
        ensure!(
            mesh.indices.len() == triangles * 3,
            "Unity 2.0 Mesh strip triangle count"
        );
    }
    mesh.submeshes.push(SubMesh6 {
        first_index: 0,
        index_count: u32::try_from(mesh.indices.len())?,
        topology: 0,
        base_vertex: 0,
    });
    Ok(mesh)
}
