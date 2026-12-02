// SPDX-License-Identifier: MPL-2.0
//! `DrawNode` geometry (3.x `2d/CCDrawNode.cpp`; MIT) as coloured
//! triangles in node space. Upstream shades dots and segment caps round in
//! its fragment shader; here they are tessellated circles and capsules.
//! GL lines (`drawLine`, `drawPoly`, `drawCircle`, beziers) are one-point
//! wide strips.
//!
//! The triangles reach the host as a projected-mesh paint whose plane is
//! the triangles' bounding box.
use crate::math::Vec2;
use serde_json::{Value as J, json};

#[derive(Clone, Copy, Debug)]
pub struct Tri {
    pub p: [Vec2; 3],
    pub c: [[u8; 4]; 3],
}

const LINE_WIDTH: f32 = 1.;

fn tri(a: Vec2, b: Vec2, c: Vec2, color: [u8; 4]) -> Tri {
    Tri { p: [a, b, c], c: [color; 3] }
}

fn perp(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}
fn norm(v: Vec2) -> Vec2 {
    let l = v.length();
    if l > 0. { v * (1. / l) } else { Vec2::ZERO }
}

/// A filled convex polygon (upstream fans polygons from the first vertex).
pub fn fan(points: &[Vec2], color: [u8; 4], out: &mut Vec<Tri>) {
    for i in 1..points.len().saturating_sub(1) {
        out.push(tri(points[0], points[i], points[i + 1], color));
    }
}

pub fn circle_points(center: Vec2, radius: f32, angle: f32, segments: u32, sx: f32, sy: f32) -> Vec<Vec2> {
    let segments = segments.clamp(3, 512);
    let step = std::f32::consts::TAU / segments as f32;
    (0..segments).map(|i| {
        let r = step * i as f32 + angle;
        Vec2::new(r.cos() * radius * sx + center.x, r.sin() * radius * sy + center.y)
    }).collect()
}

/// `drawDot`: a disc.
pub fn dot(pos: Vec2, radius: f32, color: [u8; 4], out: &mut Vec<Tri>) {
    let segs = (radius.abs() * 2.).clamp(12., 64.) as u32;
    fan(&circle_points(pos, radius, 0., segs, 1., 1.), color, out);
}

/// `drawSegment`: a capsule of `radius` around a→b.
pub fn segment(a: Vec2, b: Vec2, radius: f32, color: [u8; 4], out: &mut Vec<Tri>) {
    let n = norm(perp(b - a)) * radius;
    out.push(tri(a - n, b - n, b + n, color));
    out.push(tri(a - n, b + n, a + n, color));
    if radius > 0.5 {
        dot(a, radius, color, out);
        dot(b, radius, color, out);
    }
}

/// A one-point GL line.
pub fn line(a: Vec2, b: Vec2, color: [u8; 4], out: &mut Vec<Tri>) {
    let n = norm(perp(b - a)) * (LINE_WIDTH / 2.);
    out.push(tri(a - n, b - n, b + n, color));
    out.push(tri(a - n, b + n, a + n, color));
}

pub fn polyline(points: &[Vec2], closed: bool, color: [u8; 4], out: &mut Vec<Tri>) {
    for w in points.windows(2) {
        line(w[0], w[1], color, out);
    }
    if closed && points.len() > 2 {
        line(points[points.len() - 1], points[0], color, out);
    }
}

/// `drawPolygon`: fill, then a border of `width` along each edge.
pub fn polygon(points: &[Vec2], fill: [u8; 4], width: f32, border: [u8; 4], out: &mut Vec<Tri>) {
    if fill[3] > 0 {
        fan(points, fill, out);
    }
    if width > 0. && border[3] > 0 {
        let n = points.len();
        for i in 0..n {
            segment(points[i], points[(i + 1) % n], width, border, out);
        }
    }
}

pub fn quad_bezier(o: Vec2, c: Vec2, d: Vec2, segments: u32) -> Vec<Vec2> {
    let segments = segments.max(1);
    (0..=segments).map(|i| {
        let t = i as f32 / segments as f32;
        let u = 1. - t;
        o * (u * u) + c * (2. * u * t) + d * (t * t)
    }).collect()
}

pub fn cubic_bezier(o: Vec2, c1: Vec2, c2: Vec2, d: Vec2, segments: u32) -> Vec<Vec2> {
    let segments = segments.max(1);
    (0..=segments).map(|i| {
        let t = i as f32 / segments as f32;
        let u = 1. - t;
        o * (u * u * u) + c1 * (3. * u * u * t) + c2 * (3. * u * t * t) + d * (t * t * t)
    }).collect()
}

/// The triangles as a projected-mesh layer: the paint and the layer rect
/// and local matrix placing its y-down plane into y-up node space.
pub fn mesh_layer(tris: &[Tri], uv: Option<(&str, [[f32; 2]; 3], usize)>) -> Option<(J, [f32; 4], [f32; 16])> {
    let mut lo = Vec2::new(f32::MAX, f32::MAX);
    let mut hi = Vec2::new(f32::MIN, f32::MIN);
    for t in tris {
        for p in t.p {
            lo = Vec2::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Vec2::new(hi.x.max(p.x), hi.y.max(p.y));
        }
    }
    let (w, h) = ((hi.x - lo.x).max(1.0e-3), (hi.y - lo.y).max(1.0e-3));
    if tris.is_empty() || !w.is_finite() || !h.is_finite() || w > 16384. || h > 16384. {
        return None;
    }
    let mut vertices = Vec::with_capacity(tris.len() * 3);
    for (ti, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let p = t.p[k];
            let c = t.c[k].map(|v| f32::from(v) / 255.);
            let tex = match uv {
                Some((_, uvs, per)) if per > 0 => uvs[k % 3],
                _ => [0., 0.],
            };
            let _ = ti;
            vertices.push(json!({"position": [p.x - lo.x, hi.y - p.y, 0., 1.], "uv": tex, "color": c}));
        }
    }
    let indices: Vec<u32> = (0..vertices.len() as u32).collect();
    let mut part = json!({"vertices": vertices, "indices": indices});
    if let Some((asset, _, _)) = uv {
        part["texture"] = json!(asset);
    }
    let paint = json!({"kind": "projected_mesh", "frame": {"size": [w, h], "parts": [part]}});
    let m = [1., 0., 0., 0., 0., -1., 0., 0., 0., 0., 1., 0., lo.x, hi.y, 0., 1.];
    Some((paint, [0., 0., w, h], m))
}

/// Textured triangles (radial progress): positions with their texture
/// coordinates.
pub fn textured_layer(asset: &str, tris: &[([Vec2; 3], [[f32; 2]; 3])], tint: [u8; 4]) -> Option<(J, [f32; 4], [f32; 16])> {
    let mut lo = Vec2::new(f32::MAX, f32::MAX);
    let mut hi = Vec2::new(f32::MIN, f32::MIN);
    for (p, _) in tris {
        for q in p {
            lo = Vec2::new(lo.x.min(q.x), lo.y.min(q.y));
            hi = Vec2::new(hi.x.max(q.x), hi.y.max(q.y));
        }
    }
    let (w, h) = ((hi.x - lo.x).max(1.0e-3), (hi.y - lo.y).max(1.0e-3));
    if tris.is_empty() || !w.is_finite() || !h.is_finite() {
        return None;
    }
    let c = tint.map(|v| f32::from(v) / 255.);
    let mut vertices = Vec::new();
    for (p, uv) in tris {
        for k in 0..3 {
            vertices.push(json!({"position": [p[k].x - lo.x, hi.y - p[k].y, 0., 1.], "uv": uv[k], "color": c}));
        }
    }
    let indices: Vec<u32> = (0..vertices.len() as u32).collect();
    let paint = json!({"kind": "projected_mesh", "frame": {"size": [w, h], "parts": [{"vertices": vertices, "indices": indices, "texture": asset}]}});
    Some((paint, [0., 0., w, h], [1., 0., 0., 0., 0., -1., 0., 0., 0., 0., 1., 0., lo.x, hi.y, 0., 1.]))
}

/// `LayerGradient::updateColor`: corner colours (bl, br, tl, tr).
pub fn gradient_corners(start: [u8; 4], start_opacity: u8, end: [u8; 4], end_opacity: u8, displayed_opacity: u8, along: Vec2, compressed: bool) -> Option<[[u8; 4]; 4]> {
    let h = along.length();
    if h == 0. {
        return None;
    }
    let c = 2f32.sqrt();
    let mut u = Vec2::new(along.x / h, along.y / h);
    if compressed {
        let h2 = 1. / (u.x.abs() + u.y.abs());
        u = u * (h2 * c);
    }
    let o = f32::from(displayed_opacity) / 255.;
    let s = [f32::from(start[0]), f32::from(start[1]), f32::from(start[2]), f32::from(start_opacity) * o];
    let e = [f32::from(end[0]), f32::from(end[1]), f32::from(end[2]), f32::from(end_opacity) * o];
    let mix = |f: f32| -> [u8; 4] { std::array::from_fn(|i| (e[i] + (s[i] - e[i]) * f).clamp(0., 255.) as u8) };
    Some([
        mix((c + u.x + u.y) / (2. * c)),
        mix((c - u.x + u.y) / (2. * c)),
        mix((c + u.x - u.y) / (2. * c)),
        mix((c - u.x - u.y) / (2. * c)),
    ])
}

/// The radial progress sector of a rectangle: from 12 o'clock clockwise
/// (counter-clockwise when reversed) by `fraction`, around `mid` (0–1 of
/// the rectangle), as triangles of the rectangle's local coordinates.
pub fn radial_sector(w: f32, h: f32, mid: Vec2, fraction: f32, reverse: bool) -> Vec<[Vec2; 3]> {
    let f = fraction.clamp(0., 1.);
    if f <= 0. {
        return Vec::new();
    }
    let center = Vec2::new(w * mid.x, h * mid.y);
    // Walk the boundary in fine angular steps and project onto the rect.
    let steps = ((f * 128.).ceil() as usize).max(2);
    let point = |angle: f32| -> Vec2 {
        let dir = Vec2::new(angle.sin(), angle.cos());
        let mut t = f32::MAX;
        if dir.x > 1.0e-6 {
            t = t.min((w - center.x) / dir.x);
        } else if dir.x < -1.0e-6 {
            t = t.min(-center.x / dir.x);
        }
        if dir.y > 1.0e-6 {
            t = t.min((h - center.y) / dir.y);
        } else if dir.y < -1.0e-6 {
            t = t.min(-center.y / dir.y);
        }
        center + dir * t
    };
    let total = std::f32::consts::TAU * f * if reverse { -1. } else { 1. };
    let mut out = Vec::new();
    let mut prev = point(0.);
    for i in 1..=steps {
        let p = point(total * i as f32 / steps as f32);
        out.push([center, prev, p]);
        prev = p;
    }
    out
}
