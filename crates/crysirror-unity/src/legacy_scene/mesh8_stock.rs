// SPDX-License-Identifier: MPL-2.0
//! Stripped UInt16 rigid Mesh records from early Unity 3 Windows stock resources.

use crate::{Reader, classes::HistoricalMesh, unity6::{Mesh6, SubMesh6}};
use anyhow::{Context, Result, ensure};

struct Part {
    start: usize,
    elements: usize,
    strip: u32,
    triangles: usize,
    first_vertex: usize,
    vertices: usize,
}
fn floats<const N: usize>(r: &mut Reader<'_>) -> Result<[f32; N]> {
    let words = r.f32s::<N>()?;
    ensure!(
        words.iter().all(|x| x.is_finite()),
        "nonfinite Unity format-8 Mesh geometry"
    );
    Ok(words)
}
fn channel<const N: usize>(r: &mut Reader<'_>, vertices: usize) -> Result<Vec<[f32; N]>> {
    let n = r.count(4 * N)?;
    ensure!(n == 0 || n == vertices, "Unity format-8 Mesh channel count");
    (0..n).map(|_| floats::<N>(r)).collect()
}
fn vector<'a>(r: &mut Reader<'a>, max: usize) -> Result<&'a [u8]> {
    let bytes = r.bytes()?;
    ensure!(bytes.len() <= max, "Unity format-8 Mesh vector exceeds budget");
    Ok(bytes)
}

/// Native GetTriangles selects the UInt16 strip branch when isTriStrip
/// is nonzero. Its window advances on degenerates and swaps the first
/// pair only on odd windows. The sampled original templates carry flag 2.
pub(crate) fn decode(bytes: &[u8]) -> Result<HistoricalMesh> {
    let mut r = Reader::new(bytes);
    let name = std::str::from_utf8(vector(&mut r, 16 * 1024)?)
        .context("Unity format-8 Mesh name")?.to_owned();
    ensure!(
        r.u32()? == 1,
        "unverified Unity format-8 32-bit index buffer"
    );
    let n = r.count(48)?;
    ensure!(n <= 4096, "Unity format-8 Mesh submesh count");
    let mut parts = Vec::with_capacity(n);
    for _ in 0..n {
        parts.push(Part {
            start: r.u32()? as usize,
            elements: r.u32()? as usize,
            strip: r.u32()?,
            triangles: r.u32()? as usize,
            first_vertex: r.u32()? as usize,
            vertices: r.u32()? as usize,
        });
        floats::<6>(&mut r)?; // exact local submesh AABB
    }
    ensure!(r.u8()? == 0, "packed Unity format-8 Mesh unsupported");
    r.align()?;
    let index = vector(&mut r, 16 << 20)?;
    let n = r.count(12)?;
    ensure!(n <= 65536, "too many Unity format-8 UInt16 Mesh vertices");
    let positions = (0..n)
        .map(|_| floats::<3>(&mut r))
        .collect::<Result<_>>()?;
    ensure!(
        r.u32()? == 0 && r.u32()? == 0,
        "Unity format-8 skin and bind pose unsupported"
    );
    let uv0 = channel::<2>(&mut r, n)?;
    let uv1 = channel::<2>(&mut r, n)?;
    let tangents = channel::<4>(&mut r, n)?;
    let normals = channel::<3>(&mut r, n)?;
    // Five empty float packs (20 B each) and five empty integer
    // packs (12 B each), as transferred even with no compression.
    ensure!(
        r.take(160)?.iter().all(|&b| b == 0),
        "unexpected packed channels in rigid Unity format-8 Mesh"
    );
    let center = floats::<3>(&mut r)?;
    let extent = floats::<3>(&mut r)?;
    ensure!(
        extent.iter().all(|&axis| axis >= 0.),
        "negative Unity format-8 Mesh bounds"
    );
    ensure!(
        r.u32()? == 0,
        "unverified serialized Unity format-8 vertex colors"
    );
    let collision = r.count(4)?;
    r.take(collision * 4)?;
    r.take(8)?; // collision vertex count, mesh usage flags: not render indices
    ensure!(
        r.remaining() == 0,
        "Unity format-8 Mesh has trailing fields"
    );
    let mut submeshes = Vec::with_capacity(parts.len());
    let mut indices_all = Vec::new();
    for part in parts {
        ensure!(
            part.first_vertex
                .checked_add(part.vertices)
                .is_some_and(|end| end <= n)
                && part.start % 2 == 0,
            "invalid Unity format-8 submesh vertex/index range"
        );
        ensure!(
            part.triangles <= 2 << 20 && part.elements <= 8 << 20,
            "Unity format-8 submesh exceeds budget"
        );
        let count = part.triangles * 3;
        let first_index = indices_all.len();
        ensure!(first_index + count <= 8 << 20, "Unity format-8 Mesh triangle budget");
        let index_end = part
            .start
            .checked_add(part.elements * 2)
            .context("Unity format-8 index range overflow")?;
        let indices = index
            .get(part.start..index_end)
            .context("Unity format-8 submesh outside index buffer")?
            .chunks_exact(2)
            .map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
            .collect::<Vec<_>>();
        ensure!(
            indices.iter().all(|x| (*x as usize) < n),
            "Unity format-8 index outside vertex array"
        );
        let indices = if part.strip == 0 {
            indices
        } else {
            let mut tris = Vec::with_capacity(count);
            for (window, triangle) in indices.windows(3).enumerate() {
                let mut a = triangle[0];
                let mut b = triangle[1];
                let c = triangle[2];
                if a == b || a == c || b == c {
                    continue;
                }
                if window & 1 != 0 {
                    std::mem::swap(&mut a, &mut b);
                }
                tris.extend([a, b, c]);
            }
            tris
        };
        ensure!(
            indices.len() == count,
            "Unity format-8 actual triangle count mismatch"
        );
        submeshes.push(SubMesh6 {
            first_index: first_index as u32,
            index_count: count as u32,
            topology: 0,
            base_vertex: 0,
        });
        indices_all.extend(indices);
    }
    Ok(HistoricalMesh {
        geometry: Mesh6 {
            name,
            positions,
            normals,
            tangents,
            uv: [uv0, uv1, Vec::new(), Vec::new()],
            submeshes,
            indices: indices_all,
            ..Default::default()
        },
        center,
        extent,
        readable: true,
    })
}
