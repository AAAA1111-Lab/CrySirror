// SPDX-License-Identifier: MPL-2.0
//! Regression for the longitude sampler shared by the sky and the split-sum table.
use crysirror_wgpu::Gpu;
use std::time::Duration;
use wgpu::util::DeviceExt;

// Exercise the lookup from the shipped shader, not a Rust copy of its clamp.
// Keep the material's environment sampler on Repeat U. Compare to an independent
// hardware ClampToEdge lookup and an unclamped longitude lookup of the same ramp.
fn probe() -> String {
    let pbr = crysirror_shaders::wgsl::PBR;
    let before_response = pbr.split_once("var specular_ibl =").unwrap().0;
    let lookup = before_response.rsplit_once('}').unwrap().1;
    assert!(lookup.contains("textureSampleLevel(brdf_lut,"));
    format!(
        r#"
@group(0) @binding(0) var brdf_lut: texture_2d<f32>;
@group(0) @binding(1) var env_sampler: sampler;
@group(0) @binding(2) var bounded: sampler;
@group(0) @binding(3) var<storage,read_write> out: array<vec4<f32>>;
@compute @workgroup_size(1) fn main(@builtin(global_invocation_id) id: vec3<u32>) {{
    let nv = f32(id.x) / 32.0;
    let roughness = f32(id.y) / 4.0;
    {lookup}
    let uv = vec2<f32>(nv, roughness);
    let oracle = textureSampleLevel(brdf_lut, bounded, uv, 0.0).rg;
    let seam = textureSampleLevel(brdf_lut, env_sampler, uv, 0.0).r;
    out[id.y*33u+id.x] = vec4<f32>(lut-oracle, lut.r, seam);
}}"#
    )
}

#[test]
fn validate_brdf_probe_and_material() {
    let [color, _, _] =
        crysirror_shaders::material_modules(crysirror_shaders::wgsl::SURFACE_PRESETS);
    for source in [color, probe()] {
        let module = naga::front::wgsl::parse_str(&source).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
}

#[test]
#[ignore = "requires a real wgpu adapter; execute explicitly"]
fn bounded_brdf_preserves_interior_and_sky_longitude() {
    use wgpu::*;
    let gpu = pollster::block_on(Gpu::request(&Instance::default(), None)).unwrap();
    let d = &gpu.device;
    let shader = d.create_shader_module(ShaderModuleDescriptor {
        label: Some("BRDF U control"),
        source: ShaderSource::Wgsl(probe().into()),
    });
    let pipe = d.create_compute_pipeline(&ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    // Non-world dimensions deliberately expose a fixed 256-wide correction.
    let ramp: Vec<u8> = (0u8..32)
        .flat_map(|p| [(p % 8) * 32, (p / 8) * 64, 0, 255])
        .collect();
    let view = d
        .create_texture_with_data(
            &gpu.queue,
            &TextureDescriptor {
                label: None,
                size: Extent3d {
                    width: 8,
                    height: 4,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba8Unorm,
                usage: TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &ramp,
        )
        .create_view(&Default::default());
    let sampler = |address_mode_u| {
        d.create_sampler(&SamplerDescriptor {
            address_mode_u,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        })
    };
    let world = sampler(AddressMode::Repeat);
    let bounded = sampler(AddressMode::ClampToEdge);
    let buffer = |usage| {
        d.create_buffer(&BufferDescriptor {
            label: None,
            size: 33 * 5 * 16,
            usage,
            mapped_at_creation: false,
        })
    };
    let data = buffer(BufferUsages::STORAGE | BufferUsages::COPY_SRC);
    let read = buffer(BufferUsages::MAP_READ | BufferUsages::COPY_DST);
    let bg = d.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&view),
            },
            BindGroupEntry {
                binding: 1,
                resource: BindingResource::Sampler(&world),
            },
            BindGroupEntry {
                binding: 2,
                resource: BindingResource::Sampler(&bounded),
            },
            BindGroupEntry {
                binding: 3,
                resource: data.as_entire_binding(),
            },
        ],
    });
    let mut encoder = d.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.dispatch_workgroups(33, 5, 1);
    }
    encoder.copy_buffer_to_buffer(&data, 0, &read, 0, data.size());
    let index = gpu.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    let bytes = read.slice(..);
    bytes.map_async(MapMode::Read, move |result| tx.send(result).unwrap());
    d.poll(PollType::Wait {
        submission_index: Some(index),
        timeout: Some(Duration::from_secs(5)),
    })
    .unwrap();
    rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
    let mapped = bytes.get_mapped_range().unwrap();
    let samples: &[[f32; 4]] = bytemuck::cast_slice(&mapped);
    for (i, &[dr, dg, actual, longitude]) in samples.iter().enumerate() {
        let x = i % 33;
        assert!(
            dr.abs() < 1e-5 && dg.abs() < 1e-5,
            "BRDF differs from hardware clamp at {x}/32, row {}: {dr} {dg}",
            i / 33
        );
        if (2..=30).contains(&x) {
            assert_eq!(actual, longitude, "interior interpolation changed");
        } else if x == 0 || x == 32 {
            assert!(
                (longitude - 112. / 255.).abs() < 0.002,
                "sky must still interpolate across the seam"
            );
            let expected = if x == 0 { 0. } else { 224. / 255. };
            assert!(
                (actual - expected).abs() < 0.002,
                "incidence endpoints aliased"
            );
        }
    }
}
