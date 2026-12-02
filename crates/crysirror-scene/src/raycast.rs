// SPDX-License-Identifier: MPL-2.0
//! Ray picking against triangle lists, as WebGL engines pick meshes: every
//! triangle the ray crosses is a hit (not only the nearest), faces are culled
//! by the material's side, and distances are measured in world space after
//! the object's transform.
use glam::{Mat4, Vec3};

/// Which faces a ray can hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Faces {
    /// Counter-clockwise faces only.
    Front,
    /// Clockwise faces only.
    Back,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// World distance from the ray origin.
    pub distance: f32,
    pub point: Vec3,
    /// Index of the triangle (first index / 3).
    pub triangle: usize,
}

/// Möller–Trumbore with an optional back-face cull; `t` along `dir`.
fn triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3, cull: bool) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let n = e1.cross(e2);
    // Signed determinant: positive when the ray meets the front face.
    let mut ddn = dir.dot(n);
    let sign;
    if ddn > 0. {
        if cull {
            return None;
        }
        sign = 1.;
    } else if ddn < 0. {
        sign = -1.;
        ddn = -ddn;
    } else {
        return None;
    }
    let diff = origin - a;
    let dq2 = sign * dir.dot(diff.cross(e2));
    if dq2 < 0. {
        return None;
    }
    let dq1 = sign * dir.dot(e1.cross(diff));
    if dq1 < 0. || dq2 + dq1 > ddn {
        return None;
    }
    let qn = -sign * diff.dot(n);
    if qn < 0. {
        return None;
    }
    Some(qn / ddn)
}

/// Every hit of the world ray on the triangles (positions in object space,
/// placed by `matrix`) between `near` and `far`, unsorted.
pub fn triangles(origin: Vec3, dir: Vec3, positions: &[[f32; 3]], indices: &[u32], matrix: Mat4, faces: Faces, near: f32, far: f32) -> Vec<Hit> {
    let mut out = Vec::new();
    if matrix.determinant() == 0. {
        return out;
    }
    let inv = matrix.inverse();
    let lo = inv.transform_point3(origin);
    let ld = inv.transform_vector3(dir);
    for (k, t) in indices.chunks_exact(3).enumerate() {
        let Some(p) = t.iter().map(|i| positions.get(*i as usize).map(|v| Vec3::from_array(*v))).collect::<Option<Vec<Vec3>>>() else { continue };
        let hit = match faces {
            Faces::Back => triangle(lo, ld, p[2], p[1], p[0], true),
            Faces::Front => triangle(lo, ld, p[0], p[1], p[2], true),
            Faces::Both => triangle(lo, ld, p[0], p[1], p[2], false),
        };
        let Some(t) = hit else { continue };
        let point = matrix.transform_point3(lo + ld * t);
        let distance = origin.distance(point);
        if distance >= near && distance <= far {
            out.push(Hit { distance, point, triangle: k });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_faces_cull_and_distances_are_world() {
        // A unit quad facing +z at z = 0, scaled ×10 and moved to z = -5.
        let p = [[-1., -1., 0.], [1., -1., 0.], [1., 1., 0.], [-1., 1., 0.]];
        let i = [0, 1, 2, 0, 2, 3];
        let m = Mat4::from_translation(Vec3::new(0., 0., -5.)) * Mat4::from_scale(Vec3::splat(10.));
        let from_front = triangles(Vec3::new(3., -2., 10.), Vec3::NEG_Z, &p, &i, m, Faces::Front, 0., f32::INFINITY);
        assert_eq!(from_front.len(), 1);
        assert!((from_front[0].distance - 15.).abs() < 1e-4);
        let from_back = triangles(Vec3::new(3., -2., -10.), Vec3::Z, &p, &i, m, Faces::Front, 0., f32::INFINITY);
        assert!(from_back.is_empty());
        assert_eq!(triangles(Vec3::new(3., -2., -10.), Vec3::Z, &p, &i, m, Faces::Back, 0., f32::INFINITY).len(), 1);
        assert!(triangles(Vec3::new(3., -2., 10.), Vec3::NEG_Z, &p, &i, m, Faces::Both, 0., 10.).is_empty());
    }
}
