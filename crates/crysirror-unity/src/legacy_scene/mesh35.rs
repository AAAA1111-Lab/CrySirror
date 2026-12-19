// SPDX-License-Identifier: MPL-2.0
//! Interleaved VertexData introduced by the sampled Unity 3.5.7f6 assets.

use super::{
    Fields, Mesh6, Value,
    mesh20::{IndexedPart, read_skin},
    structure,
};
use crate::{Reader, SerializedFile, classes::HistoricalMesh};
use anyhow::{Context, Result, ensure};

const CORE_CHANNELS: u32 = 0b101011;
const COLOR: u32 = 1 << 2;
const UV1: u32 = 1 << 4;

pub(crate) fn matches_stock(file: &SerializedFile) -> bool {
    (file.format, file.platform, file.big_endian) == (9, 5, false)
        && file.unity_version == "3.5.3f3"
        && file.types.is_empty()
}

fn number(fields: &Fields, key: &str) -> Result<u32> {
    u32::try_from(
        fields
            .int(key)
            .with_context(|| format!("Unity 3.5 Mesh field {key}"))?,
    )
    .with_context(|| format!("Unity 3.5 Mesh field {key} range"))
}

fn array<'a>(fields: &'a Fields, key: &str) -> Result<&'a [Value]> {
    fields
        .array(key)
        .with_context(|| format!("Unity 3.5 Mesh array {key}"))
}

fn bytes<'a>(fields: &'a Fields, key: &str) -> Result<&'a [u8]> {
    match fields.get(key) {
        Some(Value::Bytes(bytes)) => Ok(bytes),
        _ => anyhow::bail!("missing Unity 3.5 Mesh data {key}"),
    }
}

fn read_vertices(
    mesh: &mut Mesh6,
    channels: u32,
    count: u32,
    streams: [[u32; 4]; 4],
    bytes: &[u8],
) -> Result<()> {
    ensure!(
        channels & CORE_CHANNELS == CORE_CHANNELS && channels & !(CORE_CHANNELS | COLOR | UV1) == 0,
        "unsupported Unity 3.5 Mesh vertex channels"
    );
    ensure!(
        (1..=65536).contains(&count),
        "Unity 3.5 Mesh outside UInt16 vertex space"
    );
    let has_color = channels & COLOR != 0;
    let has_uv1 = channels & UV1 != 0;
    let width = 48 + u32::from(has_color) * 4 + u32::from(has_uv1) * 8;
    let [active, spare_a, spare_b, spare_c] = streams;
    ensure!(
        active == [channels, 0, width, 16] && [spare_a, spare_b, spare_c] == [[0, 0, 0, 16]; 3],
        "unverified Unity 3.5 Mesh vertex stream layout"
    );
    ensure!(
        bytes.len() == (count * width) as usize,
        "Unity 3.5 Mesh vertex byte count"
    );
    for row in bytes.chunks_exact(width as usize) {
        let mut r = Reader::new(row);
        mesh.positions.push(finite(&mut r)?);
        mesh.normals.push(finite(&mut r)?);
        if has_color {
            let color: [u8; 4] = r.take(4)?.try_into()?;
            mesh.colors
                .push(color.map(|channel| f32::from(channel) / 255.));
        }
        mesh.uv[0].push(finite(&mut r)?);
        if has_uv1 {
            mesh.uv[1].push(finite(&mut r)?);
        }
        mesh.tangents.push(finite(&mut r)?);
    }
    Ok(())
}

fn finite<const N: usize>(r: &mut Reader<'_>) -> Result<[f32; N]> {
    let row = r.f32s::<N>()?;
    ensure!(
        row.iter().all(|x| x.is_finite()),
        "nonfinite Unity 3.5 Mesh attribute"
    );
    Ok(row)
}

pub(super) fn decode_editor(fields: &Fields) -> Result<Mesh6> {
    ensure!(
        number(fields, "m_MeshCompression")? == 0,
        "unsupported Unity 3.5 Mesh compression"
    );
    let data = fields
        .fields("m_VertexData")
        .context("missing Unity 3.5 Mesh vertex data")?;
    let mut streams = [[0; 4]; 4];
    for (i, words) in streams.iter_mut().enumerate() {
        let stream = data
            .fields(&format!("m_Streams[{i}]"))
            .context("missing Unity 3.5 Mesh stream")?;
        for (dst, key) in words
            .iter_mut()
            .zip(["channelMask", "offset", "stride", "align"])
        {
            *dst = number(stream, key)?;
        }
    }
    let mut mesh = Mesh6 {
        name: fields.string("m_Name").unwrap_or("").to_owned(),
        ..Default::default()
    };
    read_vertices(
        &mut mesh,
        number(data, "m_CurrentChannels")?,
        number(data, "m_VertexCount")?,
        streams,
        bytes(data, "m_DataSize")?,
    )?;
    let influences = array(fields, "m_Skin")?;
    if !influences.is_empty() {
        read_skin(&mut mesh, influences, array(fields, "m_BindPose")?)?;
    }
    let indices = bytes(fields, "m_IndexBuffer")?;
    for part in array(fields, "m_SubMeshes")? {
        IndexedPart::from_fields(structure(part)?)?.append(&mut mesh, indices, false)?;
    }
    Ok(mesh)
}

pub(crate) fn decode_stock(bytes: &[u8]) -> Result<HistoricalMesh> {
    let mut r = Reader::new(bytes);
    let mut geometry = Mesh6 {
        name: r.string()?,
        ..Default::default()
    };
    let n = r.count(48)?;
    ensure!(
        (1..=4096).contains(&n),
        "Unity 3.5 stock Mesh submesh count"
    );
    let mut parts = Vec::with_capacity(n);
    for _ in 0..n {
        let start = r.u32()? as usize;
        let indices = r.u32()? as usize;
        let strip = r.u32()? as usize;
        let triangles = r.u32()? as usize;
        let first_vertex = r.u32()?;
        let vertices = r.u32()?;
        let vertex_end = first_vertex
            .checked_add(vertices)
            .context("Unity 3.5 stock Mesh vertex range")?;
        finite::<6>(&mut r)?;
        parts.push((
            IndexedPart {
                start,
                indices,
                triangles,
                strip,
            },
            vertex_end,
        ));
    }
    ensure!(r.u8()? == 0, "packed Unity 3.5 stock Mesh unsupported");
    r.align()?;
    let indices = r.bytes()?;
    ensure!(
        r.u32()? == 0 && r.u32()? == 0,
        "unexpected skin in rigid Unity 3.5 stock Mesh"
    );
    let channels = r.u32()?;
    let vertices = r.u32()?;
    let mut streams = [[0; 4]; 4];
    for stream in &mut streams {
        for value in stream {
            *value = r.u32()?;
        }
    }
    read_vertices(&mut geometry, channels, vertices, streams, r.bytes()?)?;
    // The original uncompressed form still carries five float and six int packs.
    ensure!(
        r.take(5 * 20 + 6 * 12)?.iter().all(|&byte| byte == 0),
        "unexpected packed Unity 3.5 stock Mesh data"
    );
    let center = finite(&mut r)?;
    let extent: [f32; 3] = finite(&mut r)?;
    ensure!(
        extent.iter().all(|&v| v >= 0.),
        "Unity 3.5 stock Mesh extent"
    );
    r.u32()?; // m_MeshUsageFlags
    ensure!(r.remaining() == 0, "trailing Unity 3.5 stock Mesh data");
    for (part, end) in parts {
        ensure!(
            end <= vertices,
            "Unity 3.5 stock submesh outside vertex range"
        );
        part.append(&mut geometry, indices, false)?;
    }
    Ok(HistoricalMesh {
        geometry,
        center,
        extent,
        readable: true,
    })
}
