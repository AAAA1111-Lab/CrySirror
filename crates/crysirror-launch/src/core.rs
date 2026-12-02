// SPDX-License-Identifier: MPL-2.0
//! Host-independent player core: the adapter registry, project validation,
//! installed-game bootstrap and the renderer-side frame duties every host
//! (desktop window, offscreen, console) performs between ticks.
use crate::detect::Plan;
use anyhow::{bail, ensure, Context, Result};
use crysirror_runtime::{AdapterRegistry, Project, Runtime};
use crysirror_wgpu::Renderer;
use std::{io::Read, path::Path, time::{Duration, Instant}};

/// What a host drives: a plain runtime, or the engine App with
/// behaviours/scripts (which owns the runtime).
pub enum Core {
    Plain(Runtime),
    Scripted(Box<crysirror_engine::App>),
}
impl Core {
    pub fn rt(&mut self) -> &mut Runtime {
        match self {
            Core::Plain(rt) => rt,
            Core::Scripted(app) => app
                .runtime_mut()
                .expect("engine context present between frames"),
        }
    }
}

pub fn adapter_registry() -> Result<AdapterRegistry> {
    #[allow(unused_mut)]
    let mut registry = AdapterRegistry::default();
    // QLIE is always available; every other engine is feature-gated so a
    // host can compile a QLIE-only player.
    #[cfg(feature = "engine-siglus")]
    crysirror_siglus_integrated::register(&mut registry)?;
    #[cfg(feature = "engine-reallive")]
    crysirror_reallive::register(&mut registry)?;
    #[cfg(feature = "engine-krkr")]
    crysirror_krkr::register(&mut registry)?;
    #[cfg(feature = "engine-rfvp")]
    crysirror_rfvp_integrated::register(&mut registry)?;
    #[cfg(feature = "engine-nscripter")]
    crysirror_nscripter::register(&mut registry)?;
    #[cfg(feature = "engine-bgi")]
    crysirror_bgi_integrated::register(&mut registry)?;
    #[cfg(feature = "engine-softpal")]
    crysirror_softpal::register(&mut registry)?;
    #[cfg(feature = "engine-circus")]
    crysirror_circus::register(&mut registry)?;
    #[cfg(feature = "engine-catsystem2")]
    crysirror_catsystem2::register(&mut registry)?;
    #[cfg(feature = "engine-majiro")]
    crysirror_majiro::adapter::register(&mut registry)?;
    crysirror_qlie::adapter::register(&mut registry)?;
    #[cfg(feature = "engine-sugarpot")]
    crysirror_sugarpot::register(&mut registry)?;
    #[cfg(feature = "engine-nsystem")]
    crysirror_nsystem::register(&mut registry)?;
    #[cfg(feature = "engine-systemnnn")]
    crysirror_system_nnn::installed::register(&mut registry)?;
    #[cfg(feature = "engine-system4")]
    crysirror_system4::factory::register(&mut registry)?;
    #[cfg(feature = "engine-avg32")]
    crysirror_avg32::register(&mut registry)?;
    #[cfg(feature = "engine-willplus")]
    crysirror_willplus::adapter::register(&mut registry)?;
    Ok(registry)
}
pub fn load_project(path: &Path) -> Result<Project> {
    let project = Project::load(path)?;
    #[cfg(feature = "engine-system4")]
    for client in project.clients.iter().filter(|client|client.adapter=="system4") {
        serde_json::from_value::<crysirror_system4::worker_adapter::Config>(client.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-systemnnn")]
    for client in project.clients.iter().filter(|client|client.adapter=="system-nnn") {
        serde_json::from_value::<crysirror_system_nnn::installed::Config>(client.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-willplus")]
    for c in project.clients.iter().filter(|c| c.adapter == "willplus") {
        serde_json::from_value::<crysirror_willplus::adapter::Config>(c.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-krkr")]
    for c in project.clients.iter().filter(|c| c.adapter == "krkr") {
        serde_json::from_value::<crysirror_krkr::Config>(c.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-rfvp")]
    for c in project.clients.iter().filter(|c| c.adapter == "rfvp") {
        serde_json::from_value::<crysirror_rfvp_integrated::Config>(c.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-reallive")]
    for c in project.clients.iter().filter(|c| c.adapter == "reallive") {
        serde_json::from_value::<crysirror_reallive::Config>(c.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-nscripter")]
    for c in project.clients.iter().filter(|c| c.adapter == "nscripter") {
        serde_json::from_value::<crysirror_nscripter::Config>(c.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-circus")]
    for c in project.clients.iter().filter(|c| c.adapter == "circus") {
        crysirror_circus::Config::from_execution_value(c.config.clone())?;
    }
    #[cfg(feature = "engine-catsystem2")]
    for c in project.clients.iter().filter(|c| c.adapter == "catsystem2") {
        serde_json::from_value::<crysirror_catsystem2::Config>(c.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-majiro")]
    for c in project.clients.iter().filter(|c| c.adapter == "majiro") {
        serde_json::from_value::<crysirror_majiro::adapter::Config>(c.config.clone())?.validate()?;
    }
    #[cfg(feature = "engine-avg32")]
    for c in project.clients.iter().filter(|c| c.adapter == "avg32") {
        serde_json::from_value::<crysirror_avg32::Config>(c.config.clone())?.validate()?;
    }
    Ok(project)
}
pub fn bootstrap(rt: Runtime, plan: &Plan) -> Result<Core> {
    bootstrap_interruptible(rt, plan, || false)
}
pub fn bootstrap_interruptible(mut rt: Runtime, plan: &Plan, cancelled: impl Fn() -> bool) -> Result<Core> {
    ensure!(!cancelled(), "native launch cancelled");
    // Installed-game launch presents the selected scoped directory as virtual
    // media. The executable stem is its compatibility label, not an assertion
    // about an OS optical drive or the source disc's physical volume label.
    // Native scripts may keep using searchCD and the returned D:/ paths.
    if plan.engine == "KiriKiri" {
        for (index, client) in rt.project.clients.iter().enumerate() {
            if client.adapter != "krkr" { continue; }
            if let Some(exe)=client.config.get("executable").and_then(|v|v.as_str()) {
                let label=exe.rsplit_once('.').map_or(exe, |(stem,_)|stem);
                let root=client.config.get("root").and_then(|v|v.as_str()).unwrap_or("");
                rt.host.publish_mounted_media(crysirror_core::state::ClientId((index+1) as u32),
                    vec![crysirror_core::service::MountedMedia{label:label.into(),drive:'D',root:root.into()}])
                    .map_err(|e|anyhow::anyhow!("installed media: {e}"))?;
            }
        }
    }
    if plan.mounts.is_empty() {
        return Ok(Core::Plain(rt));
    }
    {
        use crysirror_engine::Value;
        let mut engine = crysirror_engine::App::new(rt, "game")?;
        engine.init()?;
        let cx = engine.context();
        let resources = cx.singleton("Resources")?;
        for (name, profile) in &plan.profiles {
            cx.call(
                resources,
                "defineProfile",
                &[Value::Str(name.clone()), Value::from_json(profile.clone())],
            )?;
        }
        for mount in &plan.mounts {
            ensure!(!cancelled(), "native launch cancelled");
            let ticket = cx
                .call(
                    resources,
                    "beginDecode",
                    &[
                        Value::Str(mount.source.clone()),
                        Value::Str("archive".into()),
                        Value::from_json(mount.options.clone()),
                    ],
                )
                .with_context(|| format!("index archive {}", mount.source))?;
            let started = std::time::Instant::now();
            let result = (|| -> Result<()> {
                loop {
                    ensure!(!cancelled(), "native launch cancelled");
                    let status = cx
                        .call(resources, "decodeStatus", &[ticket.clone()])?
                        .to_json();
                    match status["state"].as_str() {
                        Some("ready") => break,
                        Some("failed") => bail!("archive {}: {}", mount.source, status["error"]),
                        Some("pending") => {}
                        _ => bail!("invalid resource completion state: {status}"),
                    }
                    ensure!(
                        started.elapsed().as_secs() < 120,
                        "archive indexing timeout: {}",
                        mount.source
                    );
                    // Boot has not started the VM/event loop. CPU/index work
                    // belongs to the engine pool; this owner only polls and
                    // publishes its bounded completion. No decoder runs here.
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                cx.call(
                    resources,
                    "mountDecode",
                    &[ticket.clone(), Value::Str(mount.target.clone()),Value::Bool(mount.fallback)],
                )?;
                Ok(())
            })();
            let release = cx.call(resources, "cancelDecode", &[ticket]);
            result?;
            release?;
            log::info!("mounted {} at {}", mount.source, mount.target);
        }
        if plan.engine == "QLIE" {
            let loose: Vec<String> = engine
                .runtime_mut()?
                .project
                .clients
                .first()
                .and_then(|c| c.config.get("loose_overrides"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            if !loose.is_empty() {
                engine
                    .runtime_mut()?
                    .mount_loose_files(crysirror_core::state::ClientId(1), loose)?;
            }
        }
        ensure!(!cancelled(), "native launch cancelled");
        engine.start()?;
        Ok(Core::Scripted(Box::new(engine)))
    }
}

pub fn load_fonts(rt: &mut Runtime, override_font: Option<&Path>) -> Result<()> {
    for (alias, path) in &rt.project.fonts {
        let bytes = rt.assets.read(path)?;
        rt.assets.text.add_font(alias, bytes.to_vec())?;
        rt.host.text.add_font(alias, bytes.to_vec())?;
    }
    if let Some(path) = override_font {
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .with_context(|| format!("font {}", path.display()))?
            .take(32 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 32 * 1024 * 1024, "font exceeds 32 MiB");
        rt.host.text.add_font("default", bytes.clone())?;
        rt.assets.text.add_font("default", bytes)?;
    }
    Ok(())
}
/// Compacted canvases (scene compaction requests) are rasterized once by the
/// renderer and republished as immutable engine PNGs, so their frozen
/// snapshot trees stop nesting. A request whose images are still loading is
/// retried next frame.
pub fn materialize_canvases(renderer: &mut Renderer, rt: &mut Runtime) -> Result<()> {
    rt.prepare_frame_captures(|rt| {
        let canvas = rt.project.canvas;
        renderer.set_engine_frame(rt.host.engine.frame(canvas)?)?;
        let image = renderer.capture(&rt.host.scene, &mut rt.assets, canvas, rt.project.background)?;
        Ok(image.into_raw())
    })?;
    rt.prepare_canvas_images(|request,assets| renderer.snapshot_readback(assets,request.client,request.size,&request.layers))?;
    for request in rt.host.engine.canvases.materialize_requests() {
        let Some(image) = renderer.materialize_snapshot(&mut rt.assets, request.client, request.size, &request.layers)?
        else {
            continue;
        };
        let mut png = Vec::new();
        image.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;
        // FNV-1a over the pixels names the immutable image.
        let hash = image.as_raw().iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
        });
        let path = format!(
            "__crysirror/canvas-{}-{}x{}-{hash:016x}.png",
            request.surface, request.size[0], request.size[1]
        );
        let client = crysirror_core::state::ClientId(request.client);
        rt.assets.register_generated(client, &path, png)?;
        let engine = &mut rt.host.engine;
        engine.canvases.resolve_materialized(&request, &path, &mut engine.layers)?;
        log::debug!("canvas {} materialized as {path}", request.surface);
    }
    renderer.advance_frame_histories(&mut rt.assets,rt.host.engine.layers.frame(rt.project.canvas)?,rt.project.canvas)?;
    Ok(())
}

/// Offline startup has an explicit dependency fence. Counting simulated frames
/// while a cold resource worker is still preparing a VM can otherwise produce
/// a successful empty capture before any original instruction has run.
pub fn settle_vm_preparations(rt:&mut Runtime)->Result<()> {
    let started=Instant::now();
    while rt.poll_vm_preparations()? {
        ensure!(started.elapsed()<Duration::from_secs(120),"native startup preparation timeout");
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}
