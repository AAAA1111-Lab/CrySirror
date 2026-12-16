// SPDX-License-Identifier: MPL-2.0
//! Synthetic sky and refractive surface. Test the shared program renderer
//! independently of any particular Unity material, game or script.
use crysirror_runtime::Runtime;
use crysirror_scene::{
    model::Geometry,
    program::{
        cube::{Compression, Cube},
        *,
    },
};
use crysirror_wgpu::{Gpu, Renderer};
use serde_json::json;
use std::{fs, path::Path, sync::Arc};

fn pass(assets: &Path, surface: bool) -> ProgramSpec {
    let mut bindings = vec![
        BindingLayout::Texture {
            group: 1,
            binding: 0,
            dim: TextureKind::Cube,
            sample: TextureSample::Float,
        },
        BindingLayout::Sampler {
            group: 1,
            binding: 1,
            comparison: false,
        },
    ];
    let mut textures = vec![TextureData {
        group: 1,
        binding: 0,
        image: Some("directions.glb".into()),
        srgb: false,
        scene: None,
        bottom_up: false,
        fallback: [0.; 4],
    }];
    let common = r#"
@group(1) @binding(0) var environment: texture_cube<f32>;
@group(1) @binding(1) var filtering: sampler;
"#;
    let (name, source, depth) = if surface {
        bindings.push(BindingLayout::Texture {
            group: 1,
            binding: 2,
            dim: TextureKind::D2,
            sample: TextureSample::Float,
        });
        textures.push(TextureData {
            group: 1,
            binding: 2,
            image: None,
            srgb: false,
            scene: Some(SceneTexture::Color),
            bottom_up: false,
            fallback: [0.; 4],
        });
        (
            "surface.glb",
            r#"
@group(1) @binding(2) var background: texture_2d<f32>;
@fragment fn fs_main(@builtin(position) p:vec4f)->@location(0) vec4f {
    if p.y < 32. { discard; }
    let through=textureLoad(background,vec2i(63-i32(p.x),i32(p.y)),0).rgb;
    let reflected=textureSampleLevel(environment,filtering,vec3f(0,1,0),1.).rgb;
    return vec4f(0.5*through+0.125*reflected,1.);
}"#,
            0.5f32,
        )
    } else {
        (
            "sky.glb",
            r#"
@fragment fn fs_main(@builtin(position) p:vec4f)->@location(0) vec4f {
    return textureSampleLevel(environment,filtering,vec3f(p.x-32.,0.,1.),0.);
}"#,
            1.0f32,
        )
    };
    let vertices = [
        [-1., -1., depth, 1.],
        [-1., 3., depth, 1.],
        [3., -1., depth, 1.],
    ];
    let package = ProgramPackage {
        vertex: "@vertex fn vs_main(@location(0) p:vec4f)->@builtin(position) vec4f {return p;}"
            .into(),
        fragment: format!("{common}{source}"),
        bindings,
        streams: vec![VertexStream {
            stride: 16,
            attributes: vec![Attribute {
                location: 0,
                format: AttributeFormat::Float32x4,
                offset: 0,
            }],
            bytes: [0, 48],
        }],
        indices: None,
        vertex_count: 3,
        skin: None,
    };
    fs::write(
        assets.join(name),
        encode_package(&package, bytemuck::cast_slice(&vertices)).unwrap(),
    )
    .unwrap();
    ProgramSpec {
        package: name.into(),
        uniforms: vec![],
        textures,
        queue: if surface { 3000 } else { 1000 },
        samplers: vec![SamplerSpec {
            group: 1,
            binding: 1,
            mag: Filter::Nearest,
            min: Filter::Nearest,
            mip: Filter::Nearest,
            address: [Address::Clamp; 3],
            compare: None,
            anisotropy: 1,
        }],
        state: ProgramState {
            blend: None,
            write_mask: 15,
            depth_compare: Compare::LessEqual,
            depth_write: false,
            cull: Cull::Back,
            depth_bias: 0,
            depth_bias_slope: 0.,
        },
        skin: None,
    }
}

#[test]
#[ignore = "requires offscreen GPU"]
fn sky_color_is_visible_to_refraction_and_hdr_reflection_keeps_its_mip() {
    let root = tempfile::tempdir().unwrap();
    let assets = root.path().join("assets");
    fs::create_dir(&assets).unwrap();
    let cube = Cube {
        edge: 2,
        levels: 2,
        format: Compression::Rgba16Float,
    };
    let mut bytes = Vec::new();
    for face in 0..6 {
        for texel in 0..5 {
            let rgb = match (face, texel) {
                (0, 0..4) => [1., 0., 0.],
                (1, 0..4) => [0., 0., 1.],
                (2, 4) => [0., 4., 0.],
                _ => [0.; 3],
            };
            for v in rgb.into_iter().chain([1.]) {
                bytes.extend(half::f16::from_f32(v).to_le_bytes());
            }
        }
    }
    fs::write(assets.join("directions.glb"), cube.encode(&bytes).unwrap()).unwrap();
    let project = json!({"schema":2,"name":"environment","content_revision":"1","canvas":[64,64],"assets":"assets",
    "clients":[{"name":"game","adapter":"crysirror-script-v1","game":"static","systems":{
        "environment":{"sun":null,"show_sky":false,"intensity":0,"bloom":0,"ambient_occlusion":0,"temporal_aa":false,"tonemap":"none","raster_quality":{"samples":1}},
        "entities":[{"id":1,"name":"sky","geometry":Geometry::Program(pass(&assets,false))},{"id":2,"name":"surface","geometry":Geometry::Program(pass(&assets,true))}]
    }}]});
    let input = root.path().join("project.json");
    fs::write(&input, serde_json::to_vec(&project).unwrap()).unwrap();
    let mut rt = Runtime::load(&input, &root.path().join("qa")).unwrap();
    rt.tick(17, Default::default()).unwrap();
    let gpu = Arc::new(pollster::block_on(Gpu::request(&wgpu::Instance::default(), None)).unwrap());
    let mut renderer = Renderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    renderer.set_pbr_scene(rt.render_pbr().unwrap()).unwrap();
    let image = renderer
        .capture(
            &rt.host.scene,
            &mut rt.assets,
            rt.project.canvas,
            rt.project.background,
        )
        .unwrap();
    for (x, y, expected) in [
        (8, 8, [0, 0, 255, 255]),
        (56, 8, [255, 0, 0, 255]),
        (8, 56, [188, 188, 0, 255]),
        (56, 56, [0, 188, 188, 255]),
    ] {
        let actual = image.get_pixel(x, y).0;
        eprintln!("({x}, {y}) {actual:?}");
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 2),
            "{actual:?} vs {expected:?}"
        );
    }
}
