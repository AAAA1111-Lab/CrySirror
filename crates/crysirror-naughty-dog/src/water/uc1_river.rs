// SPDX-License-Identifier: MPL-2.0
//! UC1 Dive Boat's legacy single-layer PhysIngameTest river shape, not
//! the separate WATER_DATA mesh or the WaterUnit's wave displacement.
use anyhow::{Context, Result, ensure};
use glam::Vec3;

use crate::mesh::Loaded;

#[derive(Debug)]
struct Piece {
    vertices: Vec<Vec3>,
    triangles: Vec<Triangle>,
}

#[derive(Debug)]
struct Triangle {
    points: [u16; 3],
    normal: Vec3,
    d: f32,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SurfaceHit {
    pub position: Vec3,
    pub normal: Vec3,
}

#[derive(Debug)]
pub(crate) struct River {
    origin: Vec3,
    grid_min: Vec3,
    reciprocal: Vec3,
    dimensions: [usize; 3],
    strides: [usize; 3],
    cells: Vec<[u16; 2]>,
    references: Vec<u16>,
    pieces: Vec<Piece>,
    registered: bool,
    water_unit: Option<usize>,
}

fn vec3(p: &Loaded, at: usize) -> Result<Vec3> {
    let v = Vec3::new(p.f32(at)?, p.f32(at + 4)?, p.f32(at + 8)?);
    ensure!(v.is_finite(), "UC1 river non-finite vector");
    Ok(v)
}

fn array(p: &Loaded, at: usize, count: usize, stride: usize) -> Result<usize> {
    let offset = p.ptr(at)?;
    let end = count
        .checked_mul(stride)
        .and_then(|n| offset.checked_add(n));
    ensure!(
        end.is_some_and(|n| n <= p.directory.texture_base as usize),
        "UC1 river array outside package"
    );
    Ok(offset)
}

impl River {
    pub(crate) fn read(p: &Loaded, origin: Vec3) -> Result<Self> {
        // The repeated COLLISION_DATA_BACKGROUND names also label PAGED
        // subordinate allocation blocks: only the relocated 0x2001 wrapper
        // is registered by the Level loading path (537190..537414).
        let mut wrappers = p
            .directory
            .items
            .iter()
            .filter(|i| i.kind == "COLLISION_DATA_BACKGROUND")
            .map(|i| i.payload_offset as usize)
            .filter(|&at| p.u32(at).ok() == Some(0x2001));
        let wrapper = wrappers.next().context("UC1 river wrapper")?;
        ensure!(wrappers.next().is_none(), "duplicate UC1 river wrapper");
        let bg = array(p, wrapper + 4, 1, 124)?;
        let header = array(p, wrapper + 12, 1, 32)?;
        ensure!(
            p.u32(bg)? == 5 && p.u32(header)? == 8 && p.u32(header + 4)? == 11,
            "not the original UC1 river background layout"
        );
        let dimensions = [
            p.u32(bg + 28)? as usize,
            p.u32(bg + 32)? as usize,
            p.u32(bg + 36)? as usize,
        ];
        let strides = [
            p.u32(bg + 40)? as usize,
            p.u32(bg + 44)? as usize,
            p.u32(bg + 48)? as usize,
        ];
        let [nx, ny, nz] = dimensions;
        ensure!(
            (1..=512).contains(&nx) && ny == 1 && (1..=512).contains(&nz),
            "UC1 river grid is not single-layer"
        );
        let cell_count = nx * nz;
        ensure!(
            p.u32(bg + 44)? as usize == cell_count && strides == [nz, cell_count, 1],
            "UC1 river grid strides"
        );
        let grid_min = vec3(p, bg + 72)?;
        let reciprocal = vec3(p, bg + 96)?;
        ensure!(
            origin.is_finite() && reciprocal.min_element() > 0.,
            "UC1 river grid transform"
        );

        let reference_count = p.u32(bg + 56)? as usize;
        let piece_count = p.u32(bg + 64)? as usize;
        ensure!(
            (1..=65535).contains(&reference_count) && (1..=32).contains(&piece_count),
            "UC1 river grid references"
        );
        let cell_at = array(p, bg + 52, cell_count, 4)?;
        let reference_at = array(p, bg + 60, reference_count, 2)?;
        let piece_at = array(p, bg + 120, piece_count, 208)?;
        let mut cells = Vec::with_capacity(cell_count);
        for i in 0..cell_count {
            let start = p.u16(cell_at + 4 * i)?;
            let end = p.u16(cell_at + 4 * i + 2)?;
            ensure!(
                start <= end && usize::from(end) <= reference_count,
                "UC1 river invalid cell range"
            );
            cells.push([start, end]);
        }
        let mut references = Vec::with_capacity(reference_count);
        for i in 0..reference_count {
            let part = p.u16(reference_at + 2 * i)?;
            ensure!(
                usize::from(part) < piece_count,
                "UC1 river invalid piece reference"
            );
            references.push(part);
        }

        let mut pieces = Vec::with_capacity(piece_count);
        let mut total_triangles = 0;
        for i in 0..piece_count {
            let at = piece_at + 208 * i;
            let vertex_count = p.u32(at)? as usize;
            let triangle_count = p.u32(at + 4)? as usize;
            ensure!(
                (3..=65536).contains(&vertex_count) && (1..=16384).contains(&triangle_count),
                "UC1 river piece dimensions"
            );
            total_triangles += triangle_count;
            ensure!(
                total_triangles <= 32768 && p.u16(at + 204)? == 100,
                "UC1 river piece material"
            );
            let vertex_at = array(p, at + 20, vertex_count, 12)?;
            let plane_at = array(p, at + 28, triangle_count, 16)?;
            let triangle_at = array(p, at + 36, triangle_count, 18)?;
            let pat_at = array(p, at + 40, triangle_count, 4)?;
            let mut vertices = Vec::with_capacity(vertex_count);
            for j in 0..vertex_count {
                vertices.push(vec3(p, vertex_at + j * 12)?);
            }
            let mut triangles = Vec::with_capacity(triangle_count);
            for j in 0..triangle_count {
                // 676a88 uses the first three halfwords of the 18B record;
                // the other six are edge/support data, not vertex indices.
                let row = triangle_at + j * 18;
                let points = [p.u16(row)?, p.u16(row + 2)?, p.u16(row + 4)?];
                let normal = vec3(p, plane_at + j * 16)?;
                let d = p.f32(plane_at + j * 16 + 12)?;
                ensure!(
                    p.u32(pat_at + j * 4)? == 0x4000
                        && points.iter().all(|&id| usize::from(id) < vertex_count)
                        && (normal.length_squared() - 1.).abs() < 0.001
                        && d.is_finite(),
                    "UC1 river invalid water triangle"
                );
                ensure!(
                    points
                        .iter()
                        .all(|&id| (normal.dot(vertices[usize::from(id)]) + d).abs() < 1e-4),
                    "UC1 river plane does not describe its triangle"
                );
                triangles.push(Triangle { points, normal, d });
            }
            pieces.push(Piece {
                vertices,
                triangles,
            });
        }
        Ok(Self {
            origin,
            grid_min,
            reciprocal,
            dimensions,
            strides,
            cells,
            references,
            pieces,
            registered: true,
            water_unit: None,
        })
    }

    /// 396d20 mutates only the selected WaterUnit and lazily caches
    /// its PhysBackground at +92. 52c8c0 searches registered rivers
    /// by the nonzero piece ID at +204 (100 in every Dive Boat piece).
    /// Once absent, a different unit cannot find that river in the registry.
    pub(crate) fn water_state_change(&mut self, unit: usize, id: u32, enabled: bool) {
        if id != 100 {
            return;
        }
        if self.water_unit == Some(unit) || self.registered {
            self.water_unit = Some(unit);
            self.registered = enabled;
        }
    }

    /// Finds the nearest upward triangle from a point in the single native
    /// cell layer. Test encoded edges with the PPC sign-bit rule (6adbf0),
    /// and use the authored plane coefficient for the reported contact.
    /// This is the CPU equivalent for this stock water-only grid, not the
    /// general PhysBackground OBB/tree implementation.
    pub(crate) fn surface_above(&self, world_probe: Vec3) -> Option<SurfaceHit> {
        if !self.registered {
            return None;
        }
        let p = world_probe - self.origin;
        let mut cell = (p - self.grid_min) * self.reciprocal;
        cell.y = cell.y.max(0.);
        let limit = Vec3::from_array(self.dimensions.map(|n| n as f32));
        if !p.is_finite() || !cell.cmpge(Vec3::ZERO).all() || !cell.cmplt(limit).all() {
            return None;
        }
        let [x, y, z] = cell.to_array().map(|v| v as usize);
        let [sx, sy, sz] = self.strides;
        let [first, last] = self.cells[x * sx + y * sy + z * sz].map(usize::from);
        let mut seen = 0u32;
        let mut limit = f32::from_bits(0x77f6_84df);
        let mut hit = None;
        for &part_id in &self.references[first..last] {
            let visited = 1 << part_id;
            if seen & visited != 0 {
                continue;
            }
            seen |= visited;
            let part = &self.pieces[usize::from(part_id)];
            for triangle in &part.triangles {
                let [a, b, c] = triangle.points.map(|i| part.vertices[usize::from(i)] - p);
                let n = triangle.normal;
                if n.y.abs() < f32::from_bits(0x3586_37bd) {
                    continue;
                }
                let delta = a.z.mul_add(n.z, a.x.mul_add(n.x, a.y * n.y)) / n.y;
                if !(delta > 0. && delta < limit) {
                    continue;
                }
                let ab = a.x.mul_add(b.z, -(a.z * b.x));
                let bc = b.x.mul_add(c.z, -(b.z * c.x));
                let ca = c.x.mul_add(a.z, -(c.z * a.x));
                if ab.is_sign_negative() != bc.is_sign_negative()
                    || bc.is_sign_negative() != ca.is_sign_negative()
                {
                    continue;
                }
                let y = (-n.x).mul_add(p.x, -n.z.mul_add(p.z, triangle.d)) / n.y;
                hit = Some(SurfaceHit {
                    position: Vec3::new(p.x, y, p.z) + self.origin,
                    normal: n,
                });
                limit = delta;
            }
        }
        // 5a4ef4 rejects a non-upward selected plane, not a second-best hit.
        hit.filter(|hit| hit.normal.y > 0.)
    }

    pub(crate) fn player_entry(&self, feet: Vec3) -> Option<SurfaceHit> {
        // OldPlayer 2faba0 uses +1.4, and 5a4fd0 subtracts 0.2 from that
        // probe. 2fa1b0 rejects steep normals and distances to the projected
        // surface of 8m or more. Registration alone does not activate an IGC.
        self.player_position_probe(feet + Vec3::Y * f32::from_bits(0x3fb3_3333))
    }

    /// SurfaceSwim::Update 2fae88 calls the separate vslot +52
    /// (2fa8e8). It tests water starting 0.5m BELOW the rigid root, and
    /// reports a loss after the same 0.2m offset and physical query.
    /// Do not reuse the +1.4m entry predicate for this active state.
    pub(crate) fn player_keep_contact(&self, feet: Vec3) -> Option<SurfaceHit> {
        self.player_position_probe(feet - Vec3::Y * 0.5)
    }

    fn player_position_probe(&self, anchor: Vec3) -> Option<SurfaceHit> {
        let mut probe = anchor;
        probe.y -= f32::from_bits(0x3e4c_cccd);
        let hit = self.surface_above(probe)?;
        let projected_y = anchor.y - hit.normal.y * hit.normal.dot(anchor - hit.position);
        (hit.normal.y >= f32::from_bits(0x3f4c_cccd) && (projected_y - anchor.y).abs() < 8.)
            .then_some(hit)
    }

    #[cfg(test)]
    pub(crate) fn counts(&self) -> (usize, usize, usize, usize) {
        (
            self.cells.len(),
            self.references.len(),
            self.pieces.len(),
            self.pieces.iter().map(|p| p.triangles.len()).sum(),
        )
    }
}
