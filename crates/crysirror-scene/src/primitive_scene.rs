// SPDX-License-Identifier: MPL-2.0
//! Bounded primitive scenes for worker-side offscreen capture. Clip space,
//! perspective interpolation and edge ownership use the shared image rasterizer.
use anyhow::{Context, Result, ensure};
use crysirror_image::{
    ImageSurface,
    clip_triangle::{Cull, Vertex, rasterize},
    mip_sampler::bilinear_at,
    rgba_len,
};
use crysirror_puppet::cpu_snapshot::SnapshotTexture;
use glam::{EulerRot, Mat4, Quat, Vec3};
#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: [f32; 3],
}
impl Transform {
    fn matrix(self) -> Mat4 {
        let [x, y, z] = self.rotation;
        Mat4::from_scale_rotation_translation(
            self.scale.into(),
            Quat::from_euler(EulerRot::XYZ, x, y, z),
            self.position.into(),
        )
    }
}
#[derive(Clone, Copy)]
pub enum Lens {
    Perspective {
        degrees: f32,
        aspect: f32,
    },
    Orthographic {
        left: f32,
        right: f32,
        top: f32,
        bottom: f32,
    },
}
pub struct Camera {
    pub lens: Lens,
    pub transform: Transform,
    pub target: Option<[f32; 3]>,
    pub near: f32,
    pub far: f32,
}
impl Camera {
    fn matrix(&self) -> Result<Mat4> {
        let (n, f) = (self.near, self.far);
        ensure!(f > n, "camera depth range");
        let projection = match self.lens {
            Lens::Perspective { degrees, aspect } => {
                ensure!(
                    degrees > 0. && degrees < 180. && aspect > 0. && n > 0.,
                    "camera perspective"
                );
                Mat4::perspective_rh_gl(degrees.to_radians(), aspect, n, f)
            }
            Lens::Orthographic {
                left,
                right,
                top,
                bottom,
            } => {
                ensure!(left != right && top != bottom, "camera bounds");
                Mat4::orthographic_rh_gl(left, right, bottom, top, n, f)
            }
        };
        let view = if let Some(target) = self.target {
            let eye = Vec3::from(self.transform.position);
            let dir = Vec3::from(target) - eye;
            ensure!(
                dir.cross(Vec3::Y).length_squared() > 1e-12,
                "degenerate camera target"
            );
            Mat4::look_at_rh(eye, target.into(), Vec3::Y)
        } else {
            self.transform.matrix().inverse()
        };
        ensure!(
            view.is_finite() && projection.is_finite(),
            "invalid camera transform"
        );
        Ok(projection * view)
    }
}
#[derive(Clone, Copy)]
pub enum Shape {
    Box([f32; 3]),
    Plane([f32; 2]),
    Sphere { radius: f32, segments: [usize; 2] },
}
pub struct Primitive {
    pub shape: Shape,
    pub chain: Vec<Transform>,
    pub color: [u8; 3],
    pub opacity: f32,
    pub lit: bool,
    pub texture: Option<SnapshotTexture>,
}
pub struct Light {
    pub direction: Option<[f32; 3]>,
    pub color: [u8; 3],
    pub intensity: f32,
}
pub struct Scene {
    pub camera: Camera,
    pub lights: Vec<Light>,
    pub objects: Vec<Primitive>,
    pub clear: [u8; 4],
}
type Corner = (Vec3, [f32; 2]);
fn triangles(shape: Shape, mut emit: impl FnMut([Corner; 3]) -> Result<()>) -> Result<()> {
    match shape {
        Shape::Sphere {
            radius,
            segments: [nx, ny],
        } => {
            ensure!(
                (3..=128).contains(&nx) && (2..=128).contains(&ny) && radius > 0.,
                "sphere geometry"
            );
            let point = |i: usize, j: usize| {
                let u = i as f32 / nx as f32;
                let v = j as f32 / ny as f32;
                let (s, c) = (std::f32::consts::TAU * u).sin_cos();
                let (t, z) = (std::f32::consts::PI * v).sin_cos();
                (Vec3::new(-c * t, z, s * t) * radius, [u, v])
            };
            for j in 0..ny {
                for i in 0..nx {
                    let q = [
                        point(i, j),
                        point(i + 1, j),
                        point(i + 1, j + 1),
                        point(i, j + 1),
                    ];
                    emit([q[0], q[2], q[1]])?;
                    emit([q[0], q[3], q[2]])?;
                }
            }
        }
        _ => {
            let (extent, count) = match shape {
                Shape::Plane([w, h]) => (Vec3::new(w, h, 0.), 1),
                Shape::Box(s) => (Vec3::from(s), 6),
                _ => unreachable!(),
            };
            ensure!(
                extent.is_finite() && extent.min_element() >= 0.,
                "geometry extent"
            );
            for (normal, x, y) in [
                (Vec3::Z, Vec3::X, Vec3::Y),
                (-Vec3::Z, -Vec3::X, Vec3::Y),
                (Vec3::X, -Vec3::Z, Vec3::Y),
                (-Vec3::X, Vec3::Z, Vec3::Y),
                (Vec3::Y, Vec3::X, -Vec3::Z),
                (-Vec3::Y, Vec3::X, Vec3::Z),
            ]
            .into_iter()
            .take(count)
            {
                let q = [[0f32, 0.], [1., 0.], [1., 1.], [0., 1.]].map(|[u, v]| {
                    (
                        (normal + x * (2. * u - 1.) + y * (1. - 2. * v)) * extent * 0.5,
                        [u, v],
                    )
                });
                emit([q[0], q[2], q[1]])?;
                emit([q[0], q[3], q[2]])?;
            }
        }
    }
    Ok(())
}
impl Scene {
    pub fn render(&self, [w, h]: [u32; 2], check: &dyn Fn() -> Result<()>) -> Result<ImageSurface> {
        check()?;
        let n = rgba_len(w, h)? / 4;
        ensure!(
            self.objects.len() <= 512 && self.lights.len() <= 32,
            "scene size limit"
        );
        let vp = self.camera.matrix()?;
        let mut depth = vec![1f32; n];
        let mut pixels = self.clear.repeat(n);
        let mut remaining = 65536usize;
        for obj in &self.objects {
            if let Some(t) = &obj.texture {
                t.validate()?;
            }
            let model = obj.chain.iter().fold(Mat4::IDENTITY, |m, t| m * t.matrix());
            ensure!(
                model.is_finite() && obj.opacity.is_finite(),
                "nonfinite mesh"
            );
            let base = Vec3::from(obj.color.map(|v| v as f32 / 255.));
            triangles(obj.shape, |tri| {
                check()?;
                remaining = remaining.checked_sub(1).context("triangle budget")?;
                let world = tri.map(|(p, uv)| (model.transform_point3(p), uv));
                let mut color = base;
                if obj.lit {
                    let normal = (world[1].0 - world[0].0)
                        .cross(world[2].0 - world[0].0)
                        .normalize_or_zero();
                    let mut light = Vec3::ZERO;
                    for l in &self.lights {
                        let weight = l.direction.map_or(1., |d| {
                            normal.dot(Vec3::from(d).normalize_or_zero()).max(0.)
                        });
                        light +=
                            Vec3::from(l.color.map(|n| n as f32 / 255.)) * weight * l.intensity;
                    }
                    color *= light;
                }
                let vertices = world.map(|(p, uv)| Vertex {
                    clip: (vp * p.extend(1.)).to_array(),
                    attributes: uv,
                });
                rasterize(
                    vertices,
                    w as usize,
                    h as usize,
                    Cull::None,
                    |idx, z, [u, v], _, _| {
                        if z >= depth[idx] {
                            return;
                        }
                        let mut rgba = [255.; 4];
                        if let Some(t) = &obj.texture {
                            let [tw, th] = t.size;
                            rgba = bilinear_at(u * tw as f32 - 0.5, v * th as f32 - 0.5, |x, y| {
                                let at = ((y.clamp(0, th as i32 - 1) as u32 * tw
                                    + x.clamp(0, tw as i32 - 1) as u32)
                                    * 4) as usize;
                                std::array::from_fn(|i| t.rgba[at + i] as f32)
                            });
                        }
                        let alpha = (rgba[3] * obj.opacity / 255.).clamp(0., 1.);
                        if alpha <= 0. {
                            return;
                        }
                        let dest = &mut pixels[idx * 4..idx * 4 + 4];
                        let under = dest[3] as f32 / 255. * (1. - alpha);
                        for k in 0..3 {
                            dest[k] = ((rgba[k] * color[k] * alpha + dest[k] as f32 * under)
                                / (alpha + under))
                                .round() as u8;
                        }
                        dest[3] = ((alpha + under) * 255.).round() as u8;
                        depth[idx] = z;
                    },
                );
                Ok(())
            })?;
        }
        Ok(ImageSurface {
            width: w,
            height: h,
            rgba: pixels,
        })
    }
}
