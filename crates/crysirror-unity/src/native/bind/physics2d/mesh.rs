// SPDX-License-Identifier: MPL-2.0
//! `Collider2D.CreateMesh` (2019.4, BAD190): the union of the collider's
//! shapes as a triangle mesh. As in the player, circles and the ends of
//! rounded segments are 60-gons, every outline is snapped to the 1e7
//! fixed-point grid (BAF240/BAF400), overlapping outlines are merged with
//! the non-zero rule and the result is tessellated; the player uses
//! Clipper and libtess2, here the shared lyon fill tessellator, so the
//! covered area matches while the triangle layout may differ.
//! Zero-radius segments have no area and add nothing. Shapes are in the
//! body frame, with the body position and rotation applied on request.
//! The mesh is named "Mesh #<xxh32 of the shapes>" (the player hashes its
//! raw shape records with the same seed).
use super::{Collider2, Prim};
use crate::native::gfx::{MeshData, SubMesh};
use glam::{Vec2, Vec3};
use lyon_tessellation::{BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, VertexBuffers, path::Path};

const SCALE: f32 = 1e7;
const SEED: u32 = 0x8F37_154B;

fn snap(p: Vec2) -> Vec2 {
    Vec2::new((p.x * SCALE) as i32 as f32 / SCALE, (p.y * SCALE) as i32 as f32 / SCALE)
}

fn circle(c: Vec2, r: f32) -> Vec<Vec2> {
    let step = std::f32::consts::TAU / 60.;
    let mut out = Vec::with_capacity(60);
    let mut a = 0f32;
    while a < std::f32::consts::TAU {
        out.push(snap(Vec2::new(a.cos() * r + c.x, a.sin() * r + c.y)));
        a += step;
    }
    out
}

/// The outlines of one shape (BAF400 for a rounded segment).
fn outlines(p: &Prim) -> Vec<Vec<Vec2>> {
    match *p {
        Prim::Poly(ref v) => vec![v.iter().map(|&x| snap(x)).collect()],
        Prim::Capsule(a, b, r) if r > 0. && a == b => vec![circle(a, r)],
        Prim::Capsule(a, b, r) if r > 0. => {
            let d = (b - a).normalize_or_zero();
            let n = Vec2::new(-d.y, d.x) * r;
            vec![circle(a, r), circle(b, r), vec![snap(b - n), snap(b + n), snap(a + n), snap(a - n)]]
        }
        Prim::Capsule(..) => Vec::new(),
    }
}

/// The mesh of `c` with world shapes mapped into its body frame by `to`.
pub(super) fn build(c: &Collider2, to: impl Fn(Vec2) -> Vec2) -> anyhow::Result<Option<(String, MeshData)>> {
    let mut builder = Path::builder();
    let mut hash = Vec::new();
    let mut any = false;
    for prim in &c.prims {
        for mut outline in outlines(&match prim {
            Prim::Poly(v) => Prim::Poly(v.iter().map(|&p| to(p)).collect()),
            Prim::Capsule(a, b, r) => Prim::Capsule(to(*a), to(*b), *r),
        }) {
            outline.dedup();
            if outline.len() < 3 {
                continue;
            }
            // Counter-clockwise, so overlaps add under the non-zero rule.
            let area: f32 = (0..outline.len()).map(|i| outline[i].perp_dot(outline[(i + 1) % outline.len()])).sum();
            if area < 0. {
                outline.reverse();
            }
            builder.begin(lyon_tessellation::math::point(outline[0].x, outline[0].y));
            for p in &outline[1..] {
                builder.line_to(lyon_tessellation::math::point(p.x, p.y));
            }
            builder.end(true);
            for p in &outline {
                hash.extend(p.x.to_le_bytes());
                hash.extend(p.y.to_le_bytes());
            }
            any = true;
        }
    }
    if !any {
        return Ok(None);
    }
    let path = builder.build();
    let mut buffers: VertexBuffers<Vec2, u32> = VertexBuffers::new();
    FillTessellator::new().tessellate_path(
        &path,
        &FillOptions::tolerance(1e-4).with_fill_rule(FillRule::NonZero),
        &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| Vec2::new(v.position().x, v.position().y)),
    )?;
    if buffers.indices.is_empty() {
        return Ok(None);
    }
    let mut indices = buffers.indices;
    for t in indices.chunks_exact_mut(3) {
        let (a, b, cc) = (buffers.vertices[t[0] as usize], buffers.vertices[t[1] as usize], buffers.vertices[t[2] as usize]);
        if (b - a).perp_dot(cc - a) < 0. {
            t.swap(1, 2);
        }
    }
    let mut data = MeshData { positions: buffers.vertices.iter().map(|p| Vec3::new(p.x, p.y, 0.)).collect(), ..Default::default() };
    data.index_format = i32::from(data.positions.len() > 65535);
    data.submeshes.push(SubMesh { indices, ..Default::default() });
    data.recalculate_bounds();
    Ok(Some((format!("Mesh #{}", xxhash_rust::xxh32::xxh32(&hash, SEED)), data)))
}

#[test]
fn overlapping_shapes_merge_into_one_area() -> anyhow::Result<()> {
    let square = |o: Vec2| Prim::Poly(vec![o, o + Vec2::X, o + Vec2::ONE, o + Vec2::Y]);
    let c = Collider2 { id: 1, body: None, layer: 0, trigger: false, z: 0., prims: vec![square(Vec2::ZERO), square(Vec2::new(0.5, 0.)), Prim::Capsule(Vec2::ZERO, Vec2::X, 0.)] };
    let (name, mesh) = build(&c, |p| p)?.expect("mesh");
    assert!(name.starts_with("Mesh #"));
    let area: f32 = mesh.submeshes[0].indices.chunks_exact(3).map(|t| {
        let p = |i: u32| mesh.positions[i as usize].truncate();
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        assert!((b - a).perp_dot(c - a) >= 0.);
        (b - a).perp_dot(c - a) / 2.
    }).sum();
    assert!((area - 1.5).abs() < 1e-4, "{area}");
    let disc = Collider2 { prims: vec![Prim::Capsule(Vec2::ZERO, Vec2::ZERO, 1.)], ..c };
    let (_, mesh) = build(&disc, |p| p)?.expect("disc");
    // The area of a unit 60-gon.
    let area: f32 = mesh.submeshes[0].indices.chunks_exact(3).map(|t| {
        let p = |i: u32| mesh.positions[i as usize].truncate();
        (p(t[1]) - p(t[0])).perp_dot(p(t[2]) - p(t[0])) / 2.
    }).sum();
    assert!((area - 30. * (std::f32::consts::TAU / 60.).sin()).abs() < 1e-3, "{area}");
    Ok(())
}
