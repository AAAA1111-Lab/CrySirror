// SPDX-License-Identifier: MPL-2.0
//! Textures used by the original Uncharted sun-shadow consumer. The owner
//! must supply current-frame stock caster draws, tile matrices, and any
//! native cull scissor; the generic PBR mask is not a substitute.
use crate::Gpu;

pub(super) const CASCADE_EDGE: u32 = 1216;
pub(super) const ATLAS_EDGE: u32 = CASCADE_EDGE * 2;
pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;

pub(crate) struct Frame {
    pub(super) depth: wgpu::TextureView,
    pub(super) lookup: wgpu::TextureView,
}

pub(crate) struct Targets {
    depth: wgpu::TextureView,
    lookup: [(wgpu::Texture, wgpu::TextureView); 3],
    slot: usize,
}

impl Targets {
    pub(crate) fn allocate(gpu: &Gpu) -> Option<Self> {
        let format = gpu.adapter.get_texture_format_features(DEPTH_FORMAT);
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        if !format.allowed_usages.contains(usage)
            || gpu.device.limits().max_texture_dimension_2d < ATLAS_EDGE
            || !gpu
                .device
                .features()
                .contains(wgpu::Features::FLOAT32_FILTERABLE)
        {
            return None;
        }
        let depth = gpu
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("UC1 SunlightShadowMapSampler"),
                size: wgpu::Extent3d {
                    width: ATLAS_EDGE,
                    height: ATLAS_EDGE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let lookup = std::array::from_fn(|_| {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("UC1 SunlightShadowMatrixSampler"),
                size: lookup_size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            (texture, view)
        });
        Some(Self {
            depth,
            lookup,
            slot: 0,
        })
    }

    /// Use both outputs in the same command submission. `draw` applies each
    /// camera's real caster geometry after its atlas viewport is selected.
    /// An invalid controller cannot publish a previously populated frame.
    pub(crate) fn record(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        matrices: [[f32; 4]; 4],
        mut draw: impl FnMut(usize, &mut wgpu::RenderPass<'_>),
    ) -> Option<Frame> {
        if matrices.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        self.slot = (self.slot + 1) % self.lookup.len();
        let (texture, lookup) = &self.lookup[self.slot];
        gpu.queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&matrices),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(64),
                rows_per_image: Some(1),
            },
            lookup_size(),
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("UC1 original sun atlas"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        for i in 0..4 {
            let [x, y] = origin(i);
            pass.set_viewport(
                x as f32,
                y as f32,
                CASCADE_EDGE as f32,
                CASCADE_EDGE as f32,
                0.,
                1.,
            );
            pass.set_scissor_rect(x, y, CASCADE_EDGE, CASCADE_EDGE);
            draw(i, &mut pass);
        }
        drop(pass);
        Some(Frame {
            depth: self.depth.clone(),
            lookup: lookup.clone(),
        })
    }
}

fn lookup_size() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: 4,
        height: 1,
        depth_or_array_layers: 1,
    }
}

fn origin(i: usize) -> [u32; 2] {
    [i as u32 % 2 * CASCADE_EDGE, i as u32 / 2 * CASCADE_EDGE]
}

#[test]
fn uc1_native_sun_texture_layout_uses_four_original_regions() {
    assert_eq!(ATLAS_EDGE, 2432);
    assert_eq!(
        (0..4).map(origin).collect::<Vec<_>>(),
        [[0, 0], [1216, 0], [0, 1216], [1216, 1216]]
    );
    assert_eq!(lookup_size().width * 16, 64);
}

#[test]
#[ignore = "needs actual GPU render and typed compare/readback"]
fn uc1_native_sun_tiles_receive_depth_and_exact_matrix_words() -> anyhow::Result<()> {
    let gpu = pollster::block_on(Gpu::request(&wgpu::Instance::default(), None))?;
    let device = &gpu.device;
    let mut targets = Targets::allocate(&gpu)
        .ok_or_else(|| anyhow::anyhow!("native UC1 texture formats unavailable"))?;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("UC1 sun native-format directed GPU check"),
        source: wgpu::ShaderSource::Wgsl(
            r#"
@vertex fn write_depth(@builtin(vertex_index) i: u32, @builtin(instance_index) tile: u32)
    -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2. - 1., array<f32, 4>(0.19, 0.42, 0.72, 0.82)[tile], 1.);
}
@group(0) @binding(0) var depth: texture_depth_2d;
@group(0) @binding(1) var cmp: sampler_comparison;
@group(0) @binding(2) var matrix: texture_2d<f32>;
@group(0) @binding(3) var linear_s: sampler;
@group(0) @binding(4) var<storage, read_write> output: array<vec4<f32>, 8>;
@compute @workgroup_size(4)
fn read(@builtin(local_invocation_index) i: u32) {
    let uv = vec2<f32>(f32(i % 2u), f32(i / 2u)) * 0.5 + 0.25;
    let z_ref = array<f32, 4>(0.2, 0.4, 0.75, 0.8)[i];
    output[i] = textureSampleLevel(matrix, linear_s, vec2<f32>((f32(i) + 0.5) / 4., 0.5), 0.);
    output[i+4u] = vec4<f32>(textureSampleCompareLevel(depth, cmp, uv, z_ref));
}
"#
            .into(),
        ),
    });
    let write_pso = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("four distinct-depth tiles"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("write_depth"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: None,
        primitive: Default::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let read_pso = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("typed native shadow read"),
        layout: None,
        module: &shader,
        entry_point: Some("read"),
        cache: None,
        compilation_options: Default::default(),
    });
    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sun comparison and exact matrix lanes"),
        size: 128,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let back = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sun resource readback"),
        size: 128,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    });
    let linear = device.create_sampler(&wgpu::SamplerDescriptor {
        min_filter: wgpu::FilterMode::Linear,
        mag_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    let rows = [
        [1., -2., 3., -4.],
        [5., -6., -7., 8.],
        [-9., 10., 11., 12.],
        [13., 14., -15., 16.],
    ];
    let mut invalid = rows;
    invalid[0][3] = f32::NAN;
    assert!(
        targets
            .record(&gpu, &mut encoder, invalid, |_, _| unreachable!())
            .is_none()
    );
    let frame = targets
        .record(&gpu, &mut encoder, rows, |index, pass| {
            pass.set_pipeline(&write_pso);
            pass.draw(0..3, index as u32..1 + index as u32);
        })
        .expect("finite shadow matrices");
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("matrix and shadow compare entered together"),
        layout: &read_pso.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&frame.depth),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&frame.lookup),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&linear),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: output.as_entire_binding(),
            },
        ],
    });
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&read_pso);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &back, 0, 128);
    gpu.queue.submit([encoder.finish()]);
    back.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let data = back.slice(..).get_mapped_range()?;
    let result: &[[f32; 4]] = bytemuck::cast_slice(&data);
    assert_eq!(result[..4], rows);
    assert_eq!(result[4..], [[0.; 4], [1.; 4], [0.; 4], [1.; 4]]);
    eprintln!(
        "{}: 4 authentic-format atlas regions, depth compares [0,1,0,1], 16/16 exact RGBA32F words",
        gpu.adapter.get_info().name
    );
    Ok(())
}
