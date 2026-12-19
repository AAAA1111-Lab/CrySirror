// SPDX-License-Identifier: MPL-2.0
use crate::Gpu;

const SOURCE: &str = include_str!("native_primary.wgsl");
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub(super) struct Targets {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniform: wgpu::Buffer,
    images: Option<(wgpu::Extent3d, [wgpu::TextureView; 2])>,
}

impl Targets {
    pub(super) fn new(gpu: &Gpu) -> Self {
        let d = &gpu.device;
        let tex = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
        };
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("UC1 opaque target transfer"),
            entries: &[
                tex(0, wgpu::TextureSampleType::Float { filterable: false }),
                tex(1, wgpu::TextureSampleType::Depth),
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, count: None,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false, min_binding_size: wgpu::BufferSize::new(32) } },
            ],
        });
        let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("UC1 LogLuv and metric-depth transfer"), source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("UC1 opaque target transfer"), bind_group_layouts: &[Some(&layout)], immediate_size: 0,
        });
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            cache: None, label: Some("UC1 opaque target transfer"), layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_main"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some("fs_main"),
                targets: &[Some(COLOR.into()), Some(DEPTH.into())], compilation_options: Default::default() }),
            primitive: Default::default(), depth_stencil: None, multisample: Default::default(), multiview_mask: None,
        });
        let uniform = d.create_buffer(&wgpu::BufferDescriptor { label: Some("UC1 primary lens"), size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        Self { pipeline, layout, uniform, images: None }
    }

    pub(super) fn render(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView, depth: &wgpu::TextureView, size: wgpu::Extent3d,
        projection: glam::Mat4, far: f32,
    ) -> [wgpu::TextureView; 2] {
        let d = &gpu.device;
        if self.images.as_ref().is_none_or(|(prior, _)| *prior != size) {
            let target = |label, format| d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label), size, mip_level_count: 1, sample_count: 1,
                dimension: wgpu::TextureDimension::D2, format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
                    | if cfg!(test) { wgpu::TextureUsages::COPY_SRC } else { wgpu::TextureUsages::empty() },
                view_formats: &[],
            }).create_view(&Default::default());
            self.images = Some((size, [target("UC1 primary LogLuv", COLOR), target("UC1 primary metric depth", DEPTH)]));
        }
        let output = &self.images.as_ref().expect("primary targets").1;
        let s = projection.z_axis;
        let t = projection.w_axis;
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&[s.z, t.z, s.w, t.w, far, 0., 0., 0.]));
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("UC1 original shader input production"), layout: &self.layout, entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(color) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(depth) },
                wgpu::BindGroupEntry { binding: 2, resource: self.uniform.as_entire_binding() },
            ],
        });
        let attachment = |view| Some(wgpu::RenderPassColorAttachment { view, depth_slice: None,
            resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store } });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("UC1 LogLuv HDR and eye-space depth"), color_attachments: &[attachment(&output[0]), attachment(&output[1])],
            depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
        output.clone()
    }
}

#[test]
fn uc1_native_primary_shader_validates() {
    crate::effect::validate(SOURCE, "UC1 opaque target transfer").unwrap();
}

#[test]
#[ignore = "requires a native GPU for real render-pass readback"]
fn uc1_native_primary_metal_transfers_real_attachments() -> anyhow::Result<()> {
    let gpu = pollster::block_on(Gpu::request(&wgpu::Instance::default(), None))?;
    let size = wgpu::Extent3d { width: 2, height: 2, depth_or_array_layers: 1 };
    let image = |label, format| gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label), size, mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    }).create_view(&Default::default());
    let color = image("opaque author-test HDR", wgpu::TextureFormat::Rgba16Float);
    let depth = image("opaque author-test depth", wgpu::TextureFormat::Depth32Float);
    let proj = glam::Mat4::perspective_rh(0.9, 1., 0.1, 150.);
    let w = 3.5;
    let clip = proj * glam::Vec4::new(0., 0., -w, 1.);
    let raw = glam::Vec3::new(0.17, 0.71, 2.1);
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    {
        let cc = wgpu::Color { r: raw.x as f64, g: raw.y as f64, b: raw.z as f64, a: 1. };
        let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("source attachments, finite positive depth and HDR"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(cc), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth, stencil_ops: None,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(clip.z / clip.w), store: wgpu::StoreOp::Store }) }),
            timestamp_writes: None, occlusion_query_set: None, multiview_mask: None,
        });
    }
    let mut converter = Targets::new(&gpu);
    let output = converter.render(&gpu, &mut encoder, &color, &depth, size, proj, 150.);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("UC1 primary transfer readback"),
        size: 1024, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    for (i, source) in output.iter().enumerate() {
        encoder.copy_texture_to_buffer(source.texture().as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: i as u64 * 512, bytes_per_row: Some(256), rows_per_image: Some(2) } }, size);
    }
    let submitted = gpu.queue.submit([encoder.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    let _ = submitted;
    gpu.device.poll(wgpu::PollType::wait_indefinitely())?;
    let data = buf.slice(..).get_mapped_range()?;
    let rgba = data[..4].iter().map(|&x| f32::from(x)/255.).collect::<Vec<_>>();
    let x = rgba[0]*5.59765625 + 0.0012197495;
    let y = rgba[1]*2.48828125 + 0.0012197495;
    let z = 0.66650390625*x - 4.*y + 12.;
    let basis = glam::Vec3::new(x/y, 1., z/y) * (rgba[2] + 255.*rgba[3] - 64.).exp2();
    let r = basis.dot(glam::Vec3::new(3.103515625,-0.86181640625,-0.4140625));
    let g = basis.dot(glam::Vec3::new(-1.06640625,1.93359375,0.04400634765625));
    let b = basis.dot(glam::Vec3::new(-1.1015625,-1.38671875,1.1630859375));
    let rgb = glam::Vec3::new(r,g,b);
    assert!(rgb.abs_diff_eq(raw, 0.055), "original FP decode {rgb:?} did not recover recorded HDR pixel {raw:?}");
    let got_w = half::f16::from_bits(u16::from_le_bytes(data[518..520].try_into()?)).to_f32();
    assert!((got_w - w).abs() <= 0.002, "GPU primary depth is more than one half-float ULP from perspective W: {got_w}");
    eprintln!("native ocean inputs: bytes={:?}; decoded={rgb:?}; alpha W={got_w}", &data[..4]);
    Ok(())
}
