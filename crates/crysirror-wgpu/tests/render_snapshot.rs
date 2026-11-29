// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. https://mozilla.org/MPL/2.0/.
//! Snapshot materialization during a *rendered* frame.
//!
//! The compiled-canvas tests exercise `capture`, which prepares snapshots
//! through `snapshot_readback`. The live host instead materializes them inside
//! `render`, and that path builds the isolated compositor's bind group itself.
//! A type mismatch there (a texture bound to the layout's uniform slot) only
//! shows up on the real render path, so this test drives `render` on a GPU.
use crysirror_core::state::ClientId;
use crysirror_runtime::Runtime;
use crysirror_scene::layer::{Paint, rectangle};
use crysirror_wgpu::{Gpu, RenderTarget, Renderer};
use serde_json::json;
use std::sync::Arc;

fn fixture() -> (tempfile::TempDir, Runtime, Renderer) {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("assets")).unwrap();
    std::fs::write(root.path().join("project.json"),serde_json::to_vec(&json!({"schema":2,"name":"render-snapshot","content_revision":"1","canvas":[16,16],"assets":"assets","clients":[{"name":"app","adapter":"crysirror-script-v1","game":"fixture"}]})).unwrap()).unwrap();
    let rt = Runtime::load(
        &root.path().join("project.json"),
        &root.path().join("state"),
    )
    .unwrap();
    let gpu = Arc::new(pollster::block_on(Gpu::request(&wgpu::Instance::default(), None)).unwrap());
    eprintln!("render snapshot GPU: {:?}", gpu.adapter.get_info());
    (
        root,
        rt,
        Renderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb),
    )
}

fn png(color: [u8; 4]) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(4, 4, image::Rgba(color))
        .write_to(&mut bytes, image::ImageOutputFormat::Png)
        .unwrap();
    bytes.into_inner()
}

/// One `render` call must materialize a snapshot without a bind-group error and
/// present the snapshot's own pixels.
#[test]
#[ignore = "requires a real wgpu adapter; execute explicitly"]
fn render_materializes_a_snapshot_through_the_isolated_compositor() {
    let (_root, mut rt, mut renderer) = fixture();
    let name = "__crysirror/snapshot-red.png";
    rt.assets
        .register_generated(ClientId(1), name, png([255, 0, 0, 255]))
        .unwrap();

    let layer = serde_json::from_value(json!({
        "id": 1,
        "rect": [0, 0, 16, 16],
        "paint": {"kind": "image", "asset": name, "tint": [255,255,255,255]}
    }))
    .unwrap();
    let primitive = rectangle(
        1,
        1,
        0,
        [0., 0., 16., 16.],
        Paint::Snapshot {
            size: [16, 16],
            layers: vec![layer].into(),
        },
        None,
        [0, 0],
    );
    renderer.set_engine_frame(vec![primitive]).unwrap();

    // The isolated compositor bind group is created while preparing snapshots,
    // which happens inside render. A wrong binding type fails this call.
    renderer
        .set_scene3d(None)
        .unwrap();
    let target = renderer
        .gpu
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("render snapshot target"),
            size: wgpu::Extent3d {
                width: 16,
                height: 16,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
    let view = target.create_view(&Default::default());
    renderer
        .render(
            &rt.host.scene,
            &mut rt.assets,
            RenderTarget {
                view: &view,
                size: [16, 16],
            },
            [16, 16],
            [0, 0, 0, 0],
        )
        .expect("render must materialize the snapshot without a bind-group error");

    // The snapshot renders the red source image, so the centre is red.
    let pixels = renderer.read_texture(&target, 16, 16).unwrap();
    let centre = pixels.get_pixel(8, 8).0;
    assert!(
        centre[0] > 200 && centre[1] < 60,
        "materialized snapshot must show its source image, got {centre:?}"
    );
}
