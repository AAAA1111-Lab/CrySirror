// SPDX-License-Identifier: MPL-2.0
use super::*;
use crysirror_image::block_compressed::{self, Block};
use program::cube::{Compression, CubePayload};
#[cfg(test)]
use program::cube::Cube;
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
        let payload = CubePayload::parse(&bytes)?;
        let packed = payload.raw().is_none();
        let view = upload_payload(gpu, &payload, srgb, true, |bytes| {
            if packed { self.reserve_texture_staging_bytes(gpu, bytes)?; }
            Ok(())
        })?;
        self.cubes.insert(key, view.clone());
        Ok(view)
    }
}

#[cfg(test)]
fn upload(gpu: &Gpu, cube: Cube, raw: &[u8], srgb: bool, allow_bc: bool) -> Result<wgpu::TextureView> {
    upload_payload(gpu, &CubePayload::from_raw(cube, raw)?, srgb, allow_bc, |_| Ok(()))
}

fn upload_payload(
    gpu: &Gpu,
    payload: &CubePayload<'_>,
    srgb: bool,
    allow_bc: bool,
    mut reserve_staging: impl FnMut(u64) -> Result<()>,
) -> Result<wgpu::TextureView> {
    use wgpu::TextureFormat as T;
    let cube = payload.cube;
    let (block, native) = match cube.format {
        Compression::Bc1 => (Some(Block::Bc1), T::Bc1RgbaUnorm),
        Compression::Bc3 => (Some(Block::Bc3), T::Bc3RgbaUnorm),
        Compression::Bc7 => (Some(Block::Bc7), T::Bc7RgbaUnorm),
        Compression::Bc6hUnsigned => (Some(Block::Bc6hUnsigned), T::Bc6hRgbUfloat),
        Compression::Rgba8 => (None, T::Rgba8Unorm),
        Compression::Rgba16Float => (None, T::Rgba16Float),
    };
    let srgb = srgb
        && !matches!(
            cube.format,
            Compression::Bc6hUnsigned | Compression::Rgba16Float
        );
    let edge = cube.edge;
    ensure!(
        edge <= gpu.device.limits().max_texture_dimension_2d,
        "cubemap exceeds device limits"
    );
    let direct = block.is_none()
        || allow_bc
            && edge % 4 == 0
            && gpu
                .device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
    let format = if direct { native } else { T::Rgba8Unorm };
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
    let texture = if direct && let Some(raw) = payload.raw() {
        gpu.device.create_texture_with_data(
            &gpu.queue,
            &desc,
            wgpu::util::TextureDataOrder::LayerMajor,
            raw,
        )
    } else {
        if !direct {
            if cube.format == Compression::Bc6hUnsigned {
                eprintln!(
                    "BC6H unavailable on this adapter or edge size, expanding cubemap with clamped 8-bit radiance"
                );
            }
            let decoded: u64 = (0..cube.levels)
                .map(|l| u64::from(edge >> l).pow(2) * 4 * 6)
                .sum();
            ensure!(
                decoded <= crysirror_core::limits::LARGE_ASSET_BYTES,
                "expanded cubemap exceeds the asset limit"
            );
        }
        let texture = gpu.device.create_texture(&desc);
        payload.for_each_level(|face, mip, raw| {
            use std::borrow::Cow;
            let n = edge >> mip;
            let (data, row_bytes, rows) = if !direct {
                let block = block.context("missing cube decoder")?;
                let image = block_compressed::decode(block, n, n, raw)?;
                (Cow::Owned(image.rgba), n * 4, n)
            } else if let Some(block) = block {
                let rows = n.div_ceil(4);
                (Cow::Borrowed(raw), block.level_bytes(n, n) as u32 / rows, rows)
            } else {
                let bytes_per_texel = if cube.format == Compression::Rgba16Float { 8 } else { 4 };
                (Cow::Borrowed(raw), n * bytes_per_texel, n)
            };
            reserve_staging(u64::from(row_bytes.div_ceil(256) * 256) * u64::from(rows))?;
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture, mip_level: mip,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: face },
                    aspect: wgpu::TextureAspect::All,
                },
                &data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row_bytes), rows_per_image: Some(rows) },
                (wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 }).physical_size(desc.format),
            );
            Ok(())
        })?;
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
    let mut hdr = Vec::new();
    let mut hdr_expected = Vec::new();
    let mut rgba = Vec::new();
    for face in 0..6 {
        for level in 0..3 {
            let i = face * 3 + level;
            let value = 2 + i as u32;
            hdr_expected.push(value);
            for _ in 0..(cube.edge >> level).pow(2) {
                for component in [value as f32, 0., 0., 1.] {
                    hdr.extend(half::f16::from_f32(component).to_le_bytes());
                }
                let c = expected[i];
                rgba.extend([
                    if c & 1 != 0 { 255u8 } else { 0 },
                    if c & 2 != 0 { 255 } else { 0 },
                    if c & 4 != 0 { 255 } else { 0 },
                    255,
                ]);
            }
        }
    }
    for (format, bytes, allow_bc, packed, expect) in [
        (Compression::Bc1, &raw, true, false, &expected),
        (Compression::Bc1, &raw, false, false, &expected),
        (Compression::Rgba8, &rgba, false, false, &expected),
        (Compression::Rgba16Float, &hdr, false, false, &hdr_expected),
        (Compression::Bc1, &raw, true, true, &expected),
        (Compression::Rgba8, &rgba, false, true, &expected),
        (Compression::Rgba16Float, &hdr, false, true, &hdr_expected),
    ] {
        let cube = Cube { format, ..cube };
        let view = if packed {
            let encoded = cube.encode_lossless(|at, len| Ok(bytes[at..at+len].to_vec()))?;
            let mut accounted_levels = 0;
            let view = upload_payload(&gpu, &CubePayload::parse(&encoded)?, false, allow_bc, |bytes| {
                assert_ne!(bytes, 0);
                accounted_levels += 1;
                Ok(())
            })?;
            assert_eq!(accounted_levels, 18);
            view
        } else {
            upload(&gpu, cube, bytes, false, allow_bc)?
        };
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
        assert_eq!(bytemuck::cast_slice::<_, u32>(&bytes), expect.as_slice());
    }
    Ok(())
}
