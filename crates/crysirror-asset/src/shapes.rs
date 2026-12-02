// SPDX-License-Identifier: MPL-2.0
//! Parametric shapes laid out as three.js builds them (`BoxGeometry`,
//! `PlaneGeometry`, `SphereGeometry`, `CylinderGeometry`; the algorithms of
//! three.js r117 and r132, MIT): the same vertex order, normals, texture
//! coordinates, triangle winding and material groups, so engines that place
//! textures and pick faces by those layouts render the same surfaces.
//!
//! Texture coordinates are three.js's (v up, images flipped on upload);
//! `Shape::to_primitives` writes them for glTF (v down).
use crate::interchange::glb;

/// An indexed triangle list with three.js material groups.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// three.js texture coordinates (origin bottom left).
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    /// Optional per-vertex linear RGBA (written as the `_AUX` stream).
    pub colors: Vec<[f32; 4]>,
    /// (first index, index count, material index).
    pub groups: Vec<(usize, usize, usize)>,
}

impl Shape {
    /// One glTF primitive per group whose material exists (three.js draws
    /// nothing for a group without a material); `materials` maps a group's
    /// material index to a document material. Without groups the whole
    /// list uses material 0.
    pub fn to_primitives(&self, materials: &[Option<usize>]) -> Vec<glb::Primitive> {
        let groups = if self.groups.is_empty() { vec![(0, self.indices.len(), 0)] } else { self.groups.clone() };
        let uvs: Vec<[f32; 2]> = self.uvs.iter().map(|t| [t[0], 1. - t[1]]).collect();
        let mut out = Vec::new();
        for (start, count, material) in groups {
            let Some(Some(material)) = materials.get(material) else { continue };
            let end = (start + count).min(self.indices.len());
            if start >= end {
                continue;
            }
            out.push(glb::Primitive {
                positions: self.positions.clone(),
                normals: self.normals.clone(),
                uvs: uvs.clone(),
                indices: self.indices[start..end].to_vec(),
                aux: if self.colors.len() == self.positions.len() { self.colors.clone() } else { Vec::new() },
                material: Some(*material),
                ..Default::default()
            });
        }
        out
    }

    /// Axis-aligned bounds of the vertices.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &self.positions {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        (lo, hi)
    }
}

/// Segment count as the r117 constructors read it: `floor(n) || default`
/// (NaN and 0 take the default).
fn legacy_count(n: f64, default: f64) -> f64 {
    let n = n.floor();
    if n.is_nan() || n == 0. { default } else { n }
}

/// `BoxGeometry(width, height, depth, widthSegments, heightSegments,
/// depthSegments)`; groups 0–5 are +x, −x, +y, −y, +z, −z.
pub fn box_geometry(width: f64, height: f64, depth: f64, segments: [f64; 3]) -> Shape {
    let [ws, hs, ds] = segments.map(f64::floor);
    let mut s = Shape::default();
    let mut start = 0;
    // (u, v, w axes, u/v directions, plane width, height, depth, grid, material)
    let planes: [([usize; 3], f64, f64, f64, f64, f64, f64, f64, usize); 6] = [
        ([2, 1, 0], -1., -1., depth, height, width, ds, hs, 0),
        ([2, 1, 0], 1., -1., depth, height, -width, ds, hs, 1),
        ([0, 2, 1], 1., 1., width, depth, height, ws, ds, 2),
        ([0, 2, 1], 1., -1., width, depth, -height, ws, ds, 3),
        ([0, 1, 2], 1., -1., width, height, depth, ws, hs, 4),
        ([0, 1, 2], -1., -1., width, height, -depth, ws, hs, 5),
    ];
    for ([u, v, w], udir, vdir, pw, ph, pd, gx, gy, material) in planes {
        let first = s.positions.len() as u32;
        let (sw, sh) = (pw / gx, ph / gy);
        let (gx1, gy1) = (gx as i64 + 1, gy as i64 + 1);
        for iy in 0..gy1.max(0) {
            let y = iy as f64 * sh - ph / 2.;
            for ix in 0..gx1.max(0) {
                let x = ix as f64 * sw - pw / 2.;
                let mut p = [0f32; 3];
                p[u] = (x * udir) as f32;
                p[v] = (y * vdir) as f32;
                p[w] = (pd / 2.) as f32;
                s.positions.push(p);
                let mut n = [0f32; 3];
                n[w] = if pd > 0. { 1. } else { -1. };
                s.normals.push(n);
                s.uvs.push([(ix as f64 / gx) as f32, (1. - iy as f64 / gy) as f32]);
            }
        }
        let mut count = 0;
        for iy in 0..(gy as i64).max(0) {
            for ix in 0..(gx as i64).max(0) {
                let at = |x: i64, y: i64| first + (x + gx1 * y) as u32;
                let (a, b, c, d) = (at(ix, iy), at(ix, iy + 1), at(ix + 1, iy + 1), at(ix + 1, iy));
                s.indices.extend([a, b, d, b, c, d]);
                count += 6;
            }
        }
        s.groups.push((start, count, material));
        start += count;
    }
    s
}

/// `PlaneGeometry(width, height, widthSegments, heightSegments)` in the
/// XY plane facing +z.
pub fn plane_geometry(width: f64, height: f64, segments: [f64; 2]) -> Shape {
    let [gx, gy] = segments.map(f64::floor);
    let (gx1, gy1) = (gx as i64 + 1, gy as i64 + 1);
    let (sw, sh) = (width / gx, height / gy);
    let mut s = Shape::default();
    for iy in 0..gy1.max(0) {
        let y = iy as f64 * sh - height / 2.;
        for ix in 0..gx1.max(0) {
            let x = ix as f64 * sw - width / 2.;
            s.positions.push([x as f32, -y as f32, 0.]);
            s.normals.push([0., 0., 1.]);
            s.uvs.push([(ix as f64 / gx) as f32, (1. - iy as f64 / gy) as f32]);
        }
    }
    for iy in 0..(gy as i64).max(0) {
        for ix in 0..(gx as i64).max(0) {
            let at = |x: i64, y: i64| (x + gx1 * y) as u32;
            let (a, b, c, d) = (at(ix, iy), at(ix, iy + 1), at(ix + 1, iy + 1), at(ix + 1, iy));
            s.indices.extend([a, b, d, b, c, d]);
        }
    }
    s
}

/// `SphereGeometry(radius, widthSegments, heightSegments, phiStart,
/// phiLength, thetaStart, thetaLength)`. `legacy` reads arguments as r117
/// (`radius || 1`, `floor(n) || 8/6`); r132 floors them as given.
pub fn sphere_geometry(radius: f64, segments: [f64; 2], phi: [f64; 2], theta: [f64; 2], legacy: bool) -> Shape {
    let radius = if legacy && (radius == 0. || radius.is_nan()) { 1. } else { radius };
    let (ws, hs) = if legacy {
        (legacy_count(segments[0], 8.).max(3.), legacy_count(segments[1], 6.).max(2.))
    } else {
        (segments[0].floor().max(3.), segments[1].floor().max(2.))
    };
    let (phi_start, phi_length) = (phi[0], phi[1]);
    let (theta_start, theta_length) = (theta[0], theta[1]);
    let theta_end = (theta_start + theta_length).min(std::f64::consts::PI);
    let mut s = Shape::default();
    if ws.is_nan() || hs.is_nan() {
        return s;
    }
    let (w, h) = (ws as usize, hs as usize);
    let mut grid = Vec::new();
    let mut index = 0u32;
    for iy in 0..=h {
        let v = iy as f64 / hs;
        let u_offset = if iy == 0 && theta_start == 0. {
            0.5 / ws
        } else if iy == h && theta_end == std::f64::consts::PI {
            -0.5 / ws
        } else {
            0.
        };
        let mut row = Vec::new();
        for ix in 0..=w {
            let u = ix as f64 / ws;
            let p = [
                -radius * (phi_start + u * phi_length).cos() * (theta_start + v * theta_length).sin(),
                radius * (theta_start + v * theta_length).cos(),
                radius * (phi_start + u * phi_length).sin() * (theta_start + v * theta_length).sin(),
            ];
            s.positions.push(p.map(|c| c as f32));
            let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            s.normals.push(if l > 0. { p.map(|c| (c / l) as f32) } else { [0.; 3] });
            s.uvs.push([(u + u_offset) as f32, (1. - v) as f32]);
            row.push(index);
            index += 1;
        }
        grid.push(row);
    }
    for iy in 0..h {
        for ix in 0..w {
            let (a, b, c, d) = (grid[iy][ix + 1], grid[iy][ix], grid[iy + 1][ix], grid[iy + 1][ix + 1]);
            if iy != 0 || theta_start > 0. {
                s.indices.extend([a, b, d]);
            }
            if iy != h - 1 || theta_end < std::f64::consts::PI {
                s.indices.extend([b, c, d]);
            }
        }
    }
    s
}

/// `CylinderGeometry(radiusTop, radiusBottom, height, radialSegments,
/// heightSegments, openEnded, thetaStart, thetaLength)`; groups 0 torso,
/// 1 top cap, 2 bottom cap. `legacy` reads `height || 1`,
/// `floor(n) || 8/1` (r117).
pub fn cylinder_geometry(radius: [f64; 2], height: f64, segments: [f64; 2], open_ended: bool, theta: [f64; 2], legacy: bool) -> Shape {
    let [top, bottom] = radius;
    let height = if legacy && (height == 0. || height.is_nan()) { 1. } else { height };
    let (rs, hs) = if legacy {
        (legacy_count(segments[0], 8.), legacy_count(segments[1], 1.))
    } else {
        (segments[0].floor(), segments[1].floor())
    };
    let mut s = Shape::default();
    if rs.is_nan() || hs.is_nan() || rs < 0. || hs < 0. {
        return s;
    }
    let (r, h) = (rs as usize, hs as usize);
    let half = height / 2.;
    let (theta_start, theta_length) = (theta[0], theta[1]);
    let mut start = 0;
    // Torso.
    let slope = (bottom - top) / height;
    let mut rows = Vec::new();
    for y in 0..=h {
        let v = y as f64 / hs;
        let radius = v * (bottom - top) + top;
        let mut row = Vec::new();
        for x in 0..=r {
            let u = x as f64 / rs;
            let t = u * theta_length + theta_start;
            let (sin, cos) = t.sin_cos();
            s.positions.push([(radius * sin) as f32, (-v * height + half) as f32, (radius * cos) as f32]);
            let l = (sin * sin + slope * slope + cos * cos).sqrt();
            s.normals.push([(sin / l) as f32, (slope / l) as f32, (cos / l) as f32]);
            s.uvs.push([u as f32, (1. - v) as f32]);
            row.push(s.positions.len() as u32 - 1);
        }
        rows.push(row);
    }
    let mut count = 0;
    for x in 0..r {
        for y in 0..h {
            let (a, b, c, d) = (rows[y][x], rows[y + 1][x], rows[y + 1][x + 1], rows[y][x + 1]);
            s.indices.extend([a, b, d, b, c, d]);
            count += 6;
        }
    }
    s.groups.push((start, count, 0));
    start += count;
    if !open_ended {
        for (is_top, radius) in [(true, top), (false, bottom)] {
            if radius <= 0. {
                continue;
            }
            let sign = if is_top { 1. } else { -1. };
            let center = s.positions.len() as u32;
            for _ in 1..=r {
                s.positions.push([0., (half * sign) as f32, 0.]);
                s.normals.push([0., sign as f32, 0.]);
                s.uvs.push([0.5, 0.5]);
            }
            let ring = s.positions.len() as u32;
            for x in 0..=r {
                let u = x as f64 / rs;
                let t = u * theta_length + theta_start;
                let (sin, cos) = t.sin_cos();
                s.positions.push([(radius * sin) as f32, (half * sign) as f32, (radius * cos) as f32]);
                s.normals.push([0., sign as f32, 0.]);
                s.uvs.push([(cos * 0.5 + 0.5) as f32, (sin * 0.5 * sign + 0.5) as f32]);
            }
            let mut count = 0;
            for x in 0..r as u32 {
                let (c, i) = (center + x, ring + x);
                if is_top {
                    s.indices.extend([i, i + 1, c]);
                } else {
                    s.indices.extend([i + 1, i, c]);
                }
                count += 3;
            }
            s.groups.push((start, count, if is_top { 1 } else { 2 }));
            start += count;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn a_unit_box_has_six_faces_facing_out() {
        let b = box_geometry(2., 4., 6., [1., 1., 1.]);
        assert_eq!(b.positions.len(), 24);
        assert_eq!(b.indices.len(), 36);
        assert_eq!(b.groups.iter().map(|g| g.2).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5]);
        // +x face: first vertex at (1, 2, 3) (u = z reversed, v = y reversed).
        assert_eq!(b.positions[0], [1., 2., 3.]);
        assert_eq!(b.normals[0], [1., 0., 0.]);
        assert_eq!(b.uvs[0], [0., 1.]);
        // The first triangle winds counter-clockwise seen from +x.
        let [a, bb, c] = [0, 1, 2].map(|i| b.positions[b.indices[i] as usize]);
        let e1 = [bb[0] - a[0], bb[1] - a[1], bb[2] - a[2]];
        let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        assert!(e1[1] * e2[2] - e1[2] * e2[1] > 0.);
        assert_eq!(b.bounds(), ([-1., -2., -3.], [1., 2., 3.]));
    }

    #[test]
    fn spheres_offset_pole_uvs_and_skip_degenerate_pole_triangles() {
        let s = sphere_geometry(300., [30., 30.], [1., 2. * PI], [0., PI], false);
        assert_eq!(s.positions.len(), 31 * 31);
        assert_eq!(s.indices.len(), 30 * 29 * 2 * 3);
        assert!((s.uvs[0][0] - 0.5 / 30.).abs() < 1e-6);
        assert!((s.positions[0][1] - 300.).abs() < 1e-3);
        let legacy = sphere_geometry(300., [f64::NAN, 0.], [0., 2. * PI], [0., PI], true);
        assert_eq!(legacy.positions.len(), 9 * 7);
    }

    #[test]
    fn cylinders_have_torso_and_caps() {
        let c = cylinder_geometry([5., 5.], 20., [10., 1.], false, [0., 2. * PI], false);
        assert_eq!(c.groups.iter().map(|g| (g.1, g.2)).collect::<Vec<_>>(), [(60, 0), (30, 1), (30, 2)]);
        assert_eq!(c.positions[0], [0., 10., 5.]);
        let p = plane_geometry(4., 2., [1., 1.]);
        assert_eq!(p.positions, [[-2., 1., 0.], [2., 1., 0.], [-2., -1., 0.], [2., -1., 0.]]);
        assert_eq!(p.indices, [0, 2, 1, 2, 3, 1]);
        let prims = p.to_primitives(&[Some(0)]);
        assert_eq!(prims[0].uvs[0], [0., 0.]);
    }
}
