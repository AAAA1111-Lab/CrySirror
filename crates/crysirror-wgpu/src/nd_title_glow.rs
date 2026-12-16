// SPDX-License-Identifier: MPL-2.0
//! Optional ordinary retail-title RGB halo. No work or allocations in
//! renderer instances that never receive the ND opt-in environment.
use crysirror_scene::view::NdTitleGlow;
use wgpu::util::DeviceExt;

const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const FULL: [u32; 2] = [1280, 720];
const HALF: [u32; 2] = [640, 360];
const LOW: [u32; 2] = [160, 90];

pub(crate) fn eligible(
    value: Option<NdTitleGlow>,
    canvas: [u32; 2],
    photo_alpha: bool,
) -> Option<NdTitleGlow> {
    value.filter(|spec| canvas == FULL && !photo_alpha && spec.valid())
}

fn source() -> String {
    format!(
        "{}\n{}\n{}",
        crysirror_shaders::wgsl::ND_BRIGHTPASS,
        crysirror_shaders::wgsl::ND_BLOOM_UPSAMPLE,
        include_str!("nd_title_glow.wgsl")
    )
}

pub(crate) struct Passes {
    cs_seed: wgpu::ComputePipeline,
    cs_horizontal: wgpu::ComputePipeline,
    cs_vertical: wgpu::ComputePipeline,
    cs_delta: wgpu::ComputePipeline,
    fs_composite: wgpu::RenderPipeline,
    packed_seed: wgpu::Buffer,
    packed_half: wgpu::Buffer,
    spatial_horizontal: wgpu::Buffer,
    spatial_vertical: wgpu::Buffer,
    delta: wgpu::Buffer,
    output: wgpu::TextureView,
}

impl Passes {
    pub(crate) fn new(d: &wgpu::Device) -> Self {
        let make_module = |source: String| {
            d.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("ND title HDR halo"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        };
        let glue = make_module(source());
        let spatial = make_module(format!(
            "{}\n{}",
            crysirror_shaders::wgsl::ND_BRIGHTPASS,
            crysirror_shaders::wgsl::ND_SPATIAL_BLOOM
        ));
        let cs = |module, entry_point| {
            d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: None,
                module,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let fs_composite = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ND title RGB halo add"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &glue,
                entry_point: Some("vs_composite"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &glue,
                entry_point: Some("fs_composite"),
                targets: &[Some(HDR.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let buffer = |label, size: [u32; 2], bytes| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: u64::from(size[0]) * u64::from(size[1]) * bytes,
                usage: wgpu::BufferUsages::STORAGE,
                mapped_at_creation: false,
            })
        };
        let output = d
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("ND title pre-optics RGB halo"),
                size: wgpu::Extent3d {
                    width: FULL[0],
                    height: FULL[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Self {
            cs_seed: cs(&glue, "cs_seed"),
            cs_horizontal: cs(&spatial, "cs_nd_bloom_horizontal"),
            cs_vertical: cs(&spatial, "cs_nd_bloom_vertical"),
            cs_delta: cs(&glue, "cs_delta"),
            fs_composite,
            packed_seed: buffer("ND halo seed", LOW, 8),
            packed_half: buffer("ND RGB half", HALF, 8),
            spatial_horizontal: buffer("ND halo X", LOW, 8),
            spatial_vertical: buffer("ND halo Y", LOW, 8),
            delta: buffer("ND halo delta", HALF, 16),
            output,
        }
    }

    pub(crate) fn encode<'a>(
        &'a self,
        d: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        hdr: &wgpu::TextureView,
        spec: NdTitleGlow,
        exposure: f32,
    ) -> &'a wgpu::TextureView {
        let b = spec.bank;
        let ubo = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ND title glow bank"),
            contents: bytemuck::cast_slice(&[
                b[0],
                b[1],
                b[2],
                0.,
                b[3],
                b[4],
                b[5],
                0.,
                3.89 / exposure,
                0.,
                0.,
                0.,
            ]),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut spatial_words = [0; 20];
        spatial_words[..2].copy_from_slice(&LOW);
        for (o, v) in spatial_words[4..13].iter_mut().zip(spec.kernel) {
            *o = v.to_bits();
        }
        for (o, v) in spatial_words[16..19].iter_mut().zip(&b[6..9]) {
            *o = v.to_bits();
        }
        let spatial = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ND title spatial glow weights"),
            contents: bytemuck::cast_slice(&spatial_words),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        fn e(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buffer.as_entire_binding(),
            }
        }
        let src = wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::TextureView(hdr),
        };
        let dispatch = |encoder: &mut wgpu::CommandEncoder,
                        pipe: &wgpu::ComputePipeline,
                        wh: [u32; 2],
                        entries: &[wgpu::BindGroupEntry]| {
            let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ND title HDR halo pass"),
                layout: &pipe.get_bind_group_layout(0),
                entries,
            });
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("ND title HDR halo"),
                timestamp_writes: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(wh[0].div_ceil(8), wh[1].div_ceil(8), 1);
        };
        dispatch(
            encoder,
            &self.cs_seed,
            LOW,
            &[
                e(0, &ubo),
                src.clone(),
                e(2, &self.packed_seed),
                e(3, &self.packed_half),
            ],
        );
        dispatch(
            encoder,
            &self.cs_horizontal,
            LOW,
            &[
                e(0, &spatial),
                e(1, &self.packed_seed),
                e(2, &self.spatial_horizontal),
            ],
        );
        dispatch(
            encoder,
            &self.cs_vertical,
            LOW,
            &[
                e(0, &spatial),
                e(1, &self.spatial_horizontal),
                e(2, &self.spatial_vertical),
            ],
        );
        dispatch(
            encoder,
            &self.cs_delta,
            HALF,
            &[
                e(0, &ubo),
                e(3, &self.packed_half),
                e(4, &self.spatial_vertical),
                e(5, &self.delta),
            ],
        );
        let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ND title add only verified RGB halo"),
            layout: &self.fs_composite.get_bind_group_layout(0),
            entries: &[src, e(6, &self.delta)],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ND title RGB halo, before host optics"),
            multiview_mask: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.output,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&self.fs_composite);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        &self.output
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn title_halo_module_compiles_and_strict_opt_in_does_not_leak() {
        let text = source();
        let module = naga::front::wgsl::parse_str(&text)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&text)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
        let entries = module
            .entry_points
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            entries,
            ["cs_seed", "cs_delta", "vs_composite", "fs_composite"]
        );
        // Same default serialization as a legacy/non-ND environment: no marker.
        let env = crysirror_scene::view::Environment::default();
        assert!(env.nd_title_glow.is_none());
        assert!(
            serde_json::to_value(env)
                .unwrap()
                .get("nd_title_glow")
                .is_none()
        );
        let mut cfg = NdTitleGlow {
            bank: [0., 0.374, 0., 0.25, 0., 1.4, 1., 0., 1.2],
            kernel: [0.; 9],
        };
        cfg.kernel[0] = 1.;
        assert_eq!(eligible(Some(cfg), FULL, false), Some(cfg));
        assert_eq!(eligible(None, FULL, false), None);
        assert_eq!(eligible(Some(cfg), [640, 360], false), None);
        assert_eq!(eligible(Some(cfg), FULL, true), None);
        cfg.bank[1] = f32::NAN;
        assert_eq!(eligible(Some(cfg), FULL, false), None);
    }
}
