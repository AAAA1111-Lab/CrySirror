// SPDX-License-Identifier: MPL-2.0
//! Expand a client-scoped CPU emitter to dynamic float4 program inputs.
//! Draw six vertices directly, with no transient package or per-frame asset.
use super::*;
use crysirror_scene::model::Camera;
use crysirror_vfx::{
    AnimatedSprite, BillboardChannel as Channel, BillboardProgram, EmitterFrame, RenderSpec,
    SimulationSpace, SpriteCoverage,
};
use glam::{Mat4, Vec3};

pub(super) struct Source<'a> {
    emitter: &'a EmitterFrame,
    animation: &'a AnimatedSprite,
    layout: &'a BillboardProgram,
    columns: u32,
    rows: u32,
}
pub(super) fn sources(scene: &crysirror_scene::view::PbrScene) -> Result<HashMap<u64, Source<'_>>> {
    let mut result = HashMap::new();
    if let Some(snapshot) = &scene.vfx {
        for e in &snapshot.emitters {
            let RenderSpec::Sprite {
                columns,
                rows,
                triplanar_coverage: Some(SpriteCoverage::Animated(a)),
                ..
            } = &e.render
            else {
                continue;
            };
            let Some(layout) = &a.program else { continue };
            let key = (u64::from(e.client) << 32) | u64::from(layout.entity);
            let src = Source {
                emitter: e,
                animation: a,
                layout,
                columns: *columns,
                rows: *rows,
            };
            ensure!(
                result.insert(key, src).is_none(),
                "duplicate emitter for program draw {key}"
            );
        }
    }
    Ok(result)
}

impl Source<'_> {
    fn vertices(&self, camera: &Camera) -> Result<Vec<[f32; 4]>> {
        let e = self.emitter;
        let channels = &self.layout.channels;
        ensure!(
            self.columns > 0
                && self.rows > 0
                && self.columns <= 256
                && self.rows <= 256
                && (1..=8).contains(&channels.len())
                && e.particles.len() <= 65536,
            "billboard vertex budget"
        );
        let to_world = if e.space == SimulationSpace::Local {
            Mat4::from_cols_array_2d(&e.transform)
        } else {
            Mat4::IDENTITY
        };
        let eye = Vec3::from(camera.eye);
        let forward = (Vec3::from(camera.target) - eye).normalize_or(-Vec3::Z);
        let right = forward.cross(Vec3::from(camera.up)).normalize_or(Vec3::X);
        let up = right.cross(forward);
        let axis = if self.layout.mirror_x {
            Vec3::new(-1., 1., 1.)
        } else {
            Vec3::ONE
        };
        let n = e.particles.len() * 6;
        let mut streams = vec![[0.; 4]; n * channels.len()];
        let mut indices = (0..e.particles.len()).collect::<Vec<_>>();
        let center = |i: usize| to_world.transform_point3(Vec3::from(e.particles[i].position));
        indices.sort_by(|&a, &b| center(b).dot(forward).total_cmp(&center(a).dot(forward)));
        for (i, index) in indices.into_iter().enumerate() {
            let p = &e.particles[index];
            let origin = center(index);
            // The same velocity basis as ordinary sprites. Position and
            // velocity are both local for local-space simulation. Do not
            // apply the emitter translation to a direction.
            let (right, up, height) = if matches!(
                &e.render,
                RenderSpec::Sprite {
                    facing: crysirror_vfx::FacingMode::Velocity,
                    ..
                }
            ) {
                let velocity = to_world.transform_vector3(Vec3::from(p.velocity));
                let vertical = velocity.normalize_or(up);
                let horizontal = vertical.cross(eye - origin).normalize_or(right);
                let [length, speed] = self.layout.velocity_stretch.unwrap_or([1., 0.]);
                let height = (p.size[1] * length + velocity.length() * speed).max(0.);
                (horizontal, vertical, height)
            } else {
                (right, up, p.size[1])
            };
            let (sin, cos) = p.rotation.sin_cos();
            let cells = self.animation.cells(p, self.columns, self.rows);
            for (k, (x, y)) in [
                (-1., -1.),
                (-1., 1.),
                (1., -1.),
                (1., -1.),
                (-1., 1.),
                (1., 1.),
            ]
            .into_iter()
            .enumerate()
            {
                let dx = x * p.size[0] * 0.5;
                let dy = y * height * 0.5;
                let pos = origin + right * (cos * dx - sin * dy) + up * (sin * dx + cos * dy);
                let uv = |cell: u32| {
                    let u = if cells.flip[0] { -x } else { x };
                    let v = if cells.flip[1] { -y } else { y };
                    [
                        ((cell % self.columns) as f32 + 0.5 + 0.5 * u) / self.columns as f32,
                        1. - ((cell / self.columns) as f32 + 0.5 - 0.5 * v) / self.rows as f32,
                    ]
                };
                let [s, t] = uv(cells.first);
                let [u, v] = uv(cells.next);
                for (j, c) in channels.iter().enumerate() {
                    streams[j * n + i * 6 + k] = match c {
                        Channel::Position => (pos * axis).extend(1.).to_array(),
                        Channel::Normal => (-forward * axis).extend(0.).to_array(),
                        Channel::Color => p.color,
                        Channel::Uv => [s, t, u, v],
                        Channel::NextUvBlend => [u, v, cells.blend, 0.],
                    };
                }
            }
        }
        Ok(streams)
    }
}
pub(super) struct Batch {
    pub buffer: wgpu::Buffer,
    pub count: u32,
}
impl Instance {
    pub(super) fn stream(
        &mut self,
        gpu: &Gpu,
        src: Option<&Source<'_>>,
        camera: &Camera,
    ) -> Result<bool> {
        let Some(src) = src else {
            self.billboards = None;
            return Ok(true);
        };
        if src.emitter.particles.is_empty() {
            return Ok(false);
        }
        ensure!(
            self.package.skin.is_none()
                && self.package.streams.len() == src.layout.channels.len()
                && self
                    .package
                    .streams
                    .iter()
                    .all(|(_, stride, attrs)| *stride == 16
                        && attrs.len() == 1
                        && attrs[0].offset == 0
                        && attrs[0].format == wgpu::VertexFormat::Float32x4),
            "billboard program requires one float4 per stream"
        );
        let streams = src.vertices(camera)?;
        let bytes = bytemuck::cast_slice(&streams);
        let required = (bytes.len() as u64).next_power_of_two();
        ensure!(
            required <= gpu.device.limits().max_buffer_size,
            "billboard stream exceeds device limit"
        );
        if self
            .billboards
            .as_ref()
            .is_none_or(|b| b.buffer.size() < required)
        {
            self.billboards = Some(Batch {
                count: 0,
                buffer: gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("billboard program streams"),
                    size: required,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
            });
        }
        let batch = self.billboards.as_mut().unwrap();
        batch.count = src.emitter.particles.len() as u32 * 6;
        gpu.queue.write_buffer(&batch.buffer, 0, bytes);
        Ok(true)
    }
}
