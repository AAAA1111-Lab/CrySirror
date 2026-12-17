// SPDX-License-Identifier: MPL-2.0
//! The persisted driver pipeline cache must bootstrap itself and round-trip.
//!
//! A cache that only exists when prior data exists can never warm up: the first
//! run compiles uncached and therefore has nothing to persist, so every later
//! run starts cold too. This test drives the whole host sequence in one process,
//! because the host configures the cache exactly once per process.
use crysirror_wgpu::{configure_pipeline_cache, Gpu};
use std::path::PathBuf;

fn compute_pipeline(gpu: &Gpu, cache: &wgpu::PipelineCache) -> wgpu::ComputePipeline {
    let shader = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cache probe"),
            source: wgpu::ShaderSource::Wgsl("@compute @workgroup_size(1) fn main() {}".into()),
        });
    gpu.device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("cache probe"),
            layout: None,
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: Some(cache),
        })
}

fn wait(gpu: &Gpu) {
    gpu.device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(20)),
        })
        .unwrap();
}

#[test]
#[ignore = "requires a real wgpu adapter; execute explicitly"]
fn a_cold_launch_fills_and_persists_the_cache() {
    let instance = wgpu::Instance::default();
    let dir = tempfile::tempdir().unwrap();
    let path: PathBuf = dir.path().join("pipeline_cache.bin");

    // First launch on a device: no cache file exists yet, but the host still
    // asks for a persisted cache.
    configure_pipeline_cache(None, Some(path.clone()));
    let gpu = pollster::block_on(Gpu::request(&instance, None)).unwrap();
    let cache = gpu
        .pipeline_cache
        .as_ref()
        .expect("a cold launch must own a device pipeline cache to fill and save");
    let _pipeline = compute_pipeline(&gpu, cache);
    wait(&gpu);
    assert!(
        cache.get_data().as_ref().is_some_and(|d| !d.is_empty()),
        "the driver must report cache bytes after a pipeline exists, otherwise nothing can be persisted"
    );

    // The host save path must write those bytes, not an empty file.
    crysirror_wgpu::save_pipeline_cache(&gpu);
    let saved = std::fs::read(&path).expect("the cold launch must persist a cache file");
    assert!(!saved.is_empty(), "the saved cache must contain driver bytes");

    // A repeat save with unchanged content is a no-op (cheap to call per frame).
    crysirror_wgpu::save_pipeline_cache(&gpu);
    assert_eq!(std::fs::read(&path).unwrap(), saved);
}
