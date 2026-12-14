// SPDX-License-Identifier: MPL-2.0
//! Bake the renderer's current polyline into an ordinary mutable mesh.
//! Width and gradient sample distance, independent of texture repetition.
use super::*;
use crate::native::{
    bind::{camera, values},
    gfx::{MeshData, SubMesh},
    math::bool_arg,
};
use glam::{Mat4, Vec4};

struct Ribbon {
    width: f32,
    curve: values::Curve,
    color: GradientData,
    mode: i32,
    closed: bool,
    light: bool,
    caps: usize,
    round: usize,
}
impl Ribbon {
    fn read(f: &Fields, trail: bool) -> Self {
        let parameters = f.fields("m_Parameters");
        let n = |name: &str, d: f64| {
            let mut pascal = name.to_owned();
            pascal[..1].make_ascii_uppercase();
            props::num(f.get(&format!("m_{pascal}")))
                .or_else(|| props::num(parameters.and_then(|p| p.get(name))))
                .unwrap_or(d)
        };
        let curve = parameters
            .and_then(|p| p.fields("widthCurve"))
            .map(values::curve_from_fields)
            .unwrap_or_default();
        let color = parameters
            .and_then(|p| p.fields("colorGradient"))
            .map(values::gradient_from_fields)
            .unwrap_or_default();
        Self {
            width: n("widthMultiplier", 1.) as f32,
            curve,
            color,
            mode: n("textureMode", 0.) as i32,
            closed: !trail && f.bool("m_Loop").unwrap_or(false),
            light: n("generateLightingData", 0.) != 0.,
            caps: n("numCapVertices", 0.).clamp(0., 256.) as usize,
            round: n("numCornerVertices", 0.).clamp(0., 256.) as usize,
        }
    }
    fn mesh(&self, mut pts: Vec<Vec3>, facing: Vec3, transform: Mat4) -> R<MeshData> {
        let mut data = MeshData::default();
        if pts.iter().any(|p| !p.is_finite()) || !transform.is_finite() {
            return Err(host("invalid line geometry"));
        }
        pts.dedup_by(|a, b| a.distance_squared(*b) <= 1e-12);
        if pts.len() < 2 {
            return Ok(data);
        }
        if self.closed && pts.last() != pts.first() {
            pts.push(pts[0]);
        }
        let segments = pts.len() - 1;
        let mut length = vec![0.];
        for pair in pts.windows(2) {
            length.push(length.last().unwrap() + pair[0].distance(pair[1]));
        }
        let span = length[segments];
        if !span.is_finite() || span <= 0. {
            return Err(host("invalid ribbon span"));
        }
        let mut indices = vec![];
        let mut previous: Option<u32> = None;
        if pts.len().saturating_mul(1 + self.round) > 1_048_576 {
            return Err(host("line tessellation too large"));
        }
        for i in 0..=segments {
            let point = pts[i];
            let t = length[i] / span;
            let u = match self.mode {
                1 => length[i],
                2 => i as f32 / segments as f32,
                3 => i as f32,
                _ => t,
            };
            let dir = |j: usize| (pts[j + 1] - pts[j]).normalize_or_zero();
            let before = if i > 0 {
                dir(i - 1)
            } else if self.closed {
                dir(segments - 1)
            } else {
                dir(0)
            };
            let after = if i < segments {
                dir(i)
            } else if self.closed {
                dir(0)
            } else {
                before
            };
            let width = self.width
                * 0.5
                * if self.curve.keys.is_empty() {
                    1.
                } else {
                    self.curve.evaluate(t)
                };
            let color = self.color.evaluate(t);
            let start = i == 0 && !self.closed;
            let end = i == segments && !self.closed;
            let caps = (start || end) && self.caps > 0;
            let steps = if caps {
                self.caps + 1
            } else if !start && !end && self.round > 0 {
                self.round + 1
            } else {
                0
            };
            for j in 0..=steps {
                let s = if steps == 0 {
                    0.5
                } else {
                    j as f32 / steps as f32
                };
                let tangent = before.lerp(after, s).try_normalize().unwrap_or(after);
                let side = facing
                    .cross(tangent)
                    .try_normalize()
                    .unwrap_or_else(|| tangent.any_orthonormal_vector());
                let angle = if caps {
                    (if start { s - 1. } else { s }) * std::f32::consts::FRAC_PI_2
                } else {
                    0.
                };
                let center = point + tangent * (angle.sin() * width);
                let half = side * (angle.cos() * width);
                let base = data.positions.len() as u32;
                for (pos, v) in [(center - half, 0.), (center + half, 1.)] {
                    data.positions.push(transform.transform_point3(pos));
                    data.colors.push(color);
                    data.uv[0].push(Vec4::new(u, v, 0., 0.));
                    if self.light {
                        let d = transform.transform_vector3(tangent).normalize_or_zero();
                        let normal = d
                            .cross(transform.transform_vector3(side))
                            .normalize_or_zero();
                        data.normals.push(normal);
                        data.tangents.push(d.extend(1.));
                    }
                }
                if let Some(l) = previous {
                    indices.extend([l, base, l + 1, l + 1, base, base + 1]);
                }
                previous = Some(base);
            }
        }
        data.index_format = i32::from(data.positions.len() > 65535);
        data.submeshes.push(SubMesh {
            indices,
            ..Default::default()
        });
        data.recalculate_bounds();
        Ok(data)
    }
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    for ty in [LR, TR] {
        on(vm, e, ty, &["BakeMesh"], 3, false, move |e, _, a| {
            let (id, mesh, matrix, cam) = {
                let w = e.world()?;
                let id = w.id(&a[0])?;
                let mesh = w.id(&a[1])?;
                if w.obj(mesh)?.class != 43 {
                    return Err(host("BakeMesh requires a Mesh"));
                }
                let tr = w.transform_of(w.owner(id)?)?;
                (id, mesh, w.world_matrix(tr)?, w.try_id(&a[2]))
            };
            let (f, _) = props::component_fields(e, id)?;
            let absolute = ty == TR || f.bool("m_UseWorldSpace").unwrap_or(true);
            let use_transform = bool_arg(&a[3])?;
            let mut rs = matrix;
            rs.w_axis = Vec4::W;
            let data = Ribbon::read(&f, ty == TR);
            let align = f
                .int("m_Alignment")
                .or_else(|| f.fields("m_Parameters")?.int("alignment"))
                .unwrap_or(0);
            let face = if align == 1 {
                rs.transform_vector3(Vec3::Z)
            } else {
                let camera =
                    cam.ok_or_else(|| host("camera required to bake a view-aligned line"))?;
                camera::view(e, camera)?
                    .world_to_camera
                    .inverse()
                    .transform_vector3(Vec3::Z)
            };
            let normal = if absolute {
                face
            } else {
                rs.inverse().transform_vector3(face)
            }
            .normalize_or_zero();
            let transform = match (absolute, use_transform) {
                (true, false) => matrix.inverse(),
                (true, true) => Mat4::from_translation(-matrix.w_axis.truncate()),
                (false, false) => Mat4::IDENTITY,
                (false, true) => rs,
            };
            let output = data.mesh(positions(e, id)?, normal, transform)?;
            e.gfx()?.store_mesh(mesh, output);
            Ok(None)
        });
    }
}
#[test]
fn geometry_width_gradient_and_seams() -> anyhow::Result<()> {
    let mut r = Ribbon::read(&Fields::default(), false);
    r.width = 2.;
    r.light = true;
    r.color.colors = vec![([1., 0., 0.], 0.), ([0., 1., 0.], 1.)];
    let pts = vec![Vec3::ZERO, Vec3::X, Vec3::X * 4.];
    let d = r.mesh(pts.clone(), Vec3::Z, Mat4::IDENTITY)?;
    assert_eq!(d.positions[0], -Vec3::Y);
    assert_eq!(d.positions[5], Vec3::new(4., 1., 0.));
    assert_eq!(d.colors[2], [0.75, 0.25, 0., 1.]);
    assert_eq!(d.normals[0], Vec3::Z);
    assert_eq!(d.uv[0][2].x, 0.25);
    assert_eq!(d.submeshes[0].indices.len(), 12);
    r.mode = 1;
    r.caps = 2;
    let rounded = r.mesh(pts, Vec3::Z, Mat4::IDENTITY)?;
    assert_eq!(rounded.bounds.0.x - rounded.bounds.1.x, -1.);
    assert_eq!(rounded.bounds.0.x + rounded.bounds.1.x, 5.);
    assert_eq!(rounded.uv[0].last().unwrap().x, 4.);
    Ok(())
}
