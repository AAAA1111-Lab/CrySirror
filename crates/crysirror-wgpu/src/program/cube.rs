// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_image::block_compressed::{self, Block};
use program::cube::{Compression, Cube};
use wgpu::util::DeviceExt;

impl ProgramRenderer {
    pub(super) fn cube(
        &mut self,
        gpu: &Gpu,
        assets: &mut Assets,
        client: u32,
        path: &str,
        srgb: bool,
    ) -> Result<wgpu::TextureView> {
        let key = format!(
            "cube:{client}@{}:{srgb}:{path}",
            assets.revision(ClientId(client))
        );
        if let Some(view) = self.cubes.get(&key) {
            return Ok(view.clone());
        }
        let bytes = assets.read_for(ClientId(client), path)?;
        let (cube, raw) = Cube::decode(&bytes)?;
        let view = upload(gpu, cube, raw, srgb, true)?;
        self.cubes.insert(key, view.clone());
        Ok(view)
    }
}

fn upload(
    gpu: &Gpu,
    cube: Cube,
    raw: &[u8],
    srgb: bool,
    allow_bc: bool,
) -> Result<wgpu::TextureView> {
    use wgpu::TextureFormat as T;
    let (block, bc) = match cube.format {
        Compression::Bc1 => (Block::Bc1, T::Bc1RgbaUnorm),
        Compression::Bc3 => (Block::Bc3, T::Bc3RgbaUnorm),
        Compression::Bc7 => (Block::Bc7, T::Bc7RgbaUnorm),
    };
    let edge = cube.edge;
    ensure!(
        edge <= gpu.device.limits().max_texture_dimension_2d,
        "cubemap exceeds device limits"
    );
    let compressed = allow_bc
        && edge % 4 == 0
        && gpu
            .device
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    let format = if compressed { bc } else { T::Rgba8Unorm };
    let desc = wgpu::TextureDescriptor {
        label: Some("program cubemap"),
        size: wgpu::Extent3d {
            width: edge,
            height: edge,
            depth_or_array_layers: 6,
        },
        mip_level_count: cube.levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb {
            format.add_srgb_suffix()
        } else {
            format
        },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    };
    let texture = if compressed {
        gpu.device.create_texture_with_data(
            &gpu.queue,
            &desc,
            wgpu::util::TextureDataOrder::LayerMajor,
            raw,
        )
    } else {
        // Only one decoded face level is live on the CPU at a time.
        let decoded: u64 = (0..cube.levels)
            .map(|l| u64::from(edge >> l).pow(2) * 4 * 6)
            .sum();
        ensure!(
            decoded <= crysirror_core::limits::LARGE_ASSET_BYTES,
            "expanded cubemap exceeds the asset limit"
        );
        let texture = gpu.device.create_texture(&desc);
        let mut offset = 0;
        for face in 0..6 {
            for mip in 0..cube.levels {
                let n = edge >> mip;
                let end = offset + block.level_bytes(n, n);
                let image = block_compressed::decode(block, n, n, &raw[offset..end])?;
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: mip,
                        origin: wgpu::Origin3d {
                            x: 0,
                            y: 0,
                            z: face,
                        },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &image.rgba,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(n * 4),
                        rows_per_image: Some(n),
                    },
                    wgpu::Extent3d {
                        width: n,
                        height: n,
                        depth_or_array_layers: 1,
                    },
                );
                offset = end;
            }
        }
        texture
    };
    Ok(texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..Default::default()
    }))
}

#[test]
#[ignore = "requires a GPU for cube direction and mip readback"]
fn sample_cube_faces_and_tail() -> Result<()> {
    let gpu = pollster::block_on(Gpu::request(&wgpu::Instance::default(), None))?;
    let cube = Cube {
        edge: 4,
        levels: 3,
        format: Compression::Bc1,
    };
    let mut raw = Vec::new();
    let mut expected = Vec::new();
    for face in 1..=6u16 {
        for level in 0..3 {
            // Solid, distinct RGB565 primary/secondary colours. Each tail
            // mip occupies a full BC block even for 2x2 and 1x1.
            let c = (face - 1 + level) % 6 + 1;
            let rgb = (if c & 1 != 0 { 0xf800u16 } else { 0 })
                | (if c & 2 != 0 { 0x07e0 } else { 0 })
                | (if c & 4 != 0 { 31 } else { 0 });
            raw.extend(rgb.to_le_bytes());
            raw.extend([0; 6]);
            expected.push(c as u32);
        }
    }
    let d = &gpu.device;
    let module = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(
            r#"
@group(0) @binding(0) var tex: texture_cube<f32>;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var<storage,read_write> result: array<u32>;
@compute @workgroup_size(18)
fn probe(@builtin(local_invocation_index) i:u32) {
    var direction=vec3f(0);
    direction[i/6u]=select(1.0,-1.0, i/3u%2u==1u);
    let c=textureSampleLevel(tex,smp,direction,f32(i%3u));
    result[i]=u32(round(dot(c.rgb, vec3f(1,2,4))));
}
"#
            .into(),
        ),
    });
    let pipeline = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some("probe"),
        compilation_options: Default::default(),
        cache: None,
    });
    let sampler = d.create_sampler(&Default::default());
    let size = 18 * 4;
    let output = d.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    for allow_bc in [true, false] {
        let view = upload(&gpu, cube, &raw, false, allow_bc)?;
        let read = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: output.as_entire_binding(),
                },
            ],
        });
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(1, 1, 1);
        }
        enc.copy_buffer_to_buffer(&output, 0, &read, 0, size);
        gpu.queue.submit([enc.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        d.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = read.slice(..).get_mapped_range().unwrap();
        assert_eq!(bytemuck::cast_slice::<_, u32>(&bytes), expected);
    }
    Ok(())
}
