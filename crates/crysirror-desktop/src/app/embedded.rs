// SPDX-License-Identifier: MPL-2.0
//! Native view host. The session thread exclusively owns VM, renderer and audio;
//! UIKit/Android/SwiftUI submit bounded state, never touch a Runtime or GPU.
use super::{materialize_canvases, Audio, Core, CoreHost as _};
use anyhow::{Context, Result};
use crysirror_core::service::{DisplayInfo, InputFrame, buttons};
const MOUSE_BUTTONS: u64 = buttons::MOUSE_LEFT | buttons::MOUSE_RIGHT | buttons::MOUSE_MIDDLE;
const POINTER_EDGES: u64 = MOUSE_BUTTONS | buttons::WHEEL_UP | buttons::WHEEL_DOWN;
use crysirror_runtime::{Project, Runtime};
use crysirror_wgpu::{geometry::Viewport, Gpu, RenderTarget, Renderer};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Options {
    pub game: PathBuf,
    // Only the native host may inject live capabilities.
    #[serde(skip)]
    pub provider: Option<Arc<dyn crysirror_network::RemoteStorage>>,
    #[serde(skip)]
    pub desktop: Option<Arc<dyn crysirror_core::service::DesktopProvider>>,
    #[serde(skip)]
    pub display_backends: Option<wgpu::Backends>,
    pub state_dir: PathBuf,
    #[serde(default)]
    pub save_dir: Option<PathBuf>,
    #[serde(default)]
    pub font: Option<PathBuf>,
    #[serde(default)]
    pub nls: Option<String>,
    #[serde(default)]
    pub muted: bool,
    /// Explicit `pc2android-l10n.tsv` override artifact. Absent means no
    /// translation; no directory scan is performed.
    #[serde(default)]
    pub translation: Option<PathBuf>,
    #[serde(default)]
    pub unlock_gallery_logs: bool,
    /// Explicit host-staged native `IMOSYSDATA12` SystemData.dat overlay file.
    #[serde(default)]
    pub pc_system_data: Option<PathBuf>,
}
#[derive(Clone, Serialize)]
pub struct Status {
    pub phase: &'static str,
    pub message: String,
    pub frames: u64,
    pub attached: bool,
    pub surface_generation: u64,
    /// Translation override counters; absent while no table is mounted.
    pub translation: Option<crysirror_runtime::translation::Status>,
    /// PCM output accounting, refreshed with frames; underrun growth marks
    /// the audible pops produced by producer stalls.
    pub output_queued: u64,
    pub output_underrun: u64,
    /// An engine UI text field currently owns the platform input method.
    #[serde(default)]
    pub text_focused: bool,
    /// Platform input-method edits that never reached the engine (session
    /// paused or no surface attached, or the bounded queue overflowed). Edits
    /// the shell already removed from its own editor are unrecoverable, so this
    /// counter is the only signal that input was lost.
    #[serde(default)]
    pub text_dropped: u64,
    /// Latest VM-side diagnostics sample (JSON, truncated). Populated every
    /// sixtieth frame so an embedded host can tell a blank picture caused by a
    /// waiting reader from one caused by a missing resource.
    #[serde(default)]
    pub vm_diagnostics: String,
}
impl Status {
    fn finish(&mut self, result: thread::Result<Result<()>>) {
        match result {
            Ok(Ok(())) => self.phase = "stopped",
            Ok(Err(error)) => {
                self.phase = "failed";
                self.message = format!("{error:#}");
            }
            Err(payload) => {
                self.phase = "failed";
                let reason = payload.downcast_ref::<String>().map(String::as_str)
                    .or_else(|| payload.downcast_ref::<&str>().copied())
                    .unwrap_or("non-string panic payload");
                self.message = format!("Native session panicked: {reason}");
            }
        }
    }
}

pub type SurfaceFactory =
    Box<dyn Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>> + Send + Sync + 'static>;
struct SurfaceRequest {
    generation: u64,
    factory: Option<SurfaceFactory>,
}
/// Ordered text-field edits queued from the platform input method so
/// backspaces and committed text apply in exact arrival order within a tick.
#[derive(Debug, PartialEq, Eq)]
enum TextEdit {
    Insert(String),
    Backspace(usize),
}
mod menus;
struct Mailbox {
    menus: menus::Menus,
    size: [u32; 2],
    pointer: [f64; 2],
    down: u64,
    host_sources: Option<crysirror_core::service::InputSourcesFrame>,
    host_events: Vec<crysirror_engine::input_api::GamepadEvent>,
    pressed: u64,
    pointer_activity: u64,
    /// Committed text and backspaces from the platform input method, consumed
    /// in arrival order on the next tick.
    text_edits: Vec<TextEdit>,
    /// Keyboard focus request, cleared once the engine UI reports a field focus.
    input_requested: u64,
    paused: bool,
    /// The platform's multi-window observation; absent until reported.
    fullscreen: Option<bool>,
    stop: bool,
    close: bool,
    status: Status,
    surface_request: Option<SurfaceRequest>,
    surface_revision: u64,
    surface_in_use: Option<u64>,
    worker_done: bool,
}
struct Shared {
    state: Mutex<Mailbox>,
    changed: Condvar,
}
pub struct Session {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
}

pub fn probe(game: &std::path::Path) -> Result<Value> {
    if game.is_file() && game.extension().is_some_and(|s| s == "json") {
        let p = crate::load_project(game)?;
        let adapter = p.clients.first().map(|c| c.adapter.as_str()).unwrap_or("");
        return Ok(
            json!({"engine":adapter,"title":p.name,"nls_options":crate::nls::options(adapter)}),
        );
    }
    probe_source(crate::source_path::SourcePath::local(game))
}
pub fn probe_provider(provider: Arc<dyn crysirror_network::RemoteStorage>) -> Result<Value> {
    probe_source(crate::source_path::SourcePath::from_provider(provider))
}
fn probe_source(source: crate::source_path::SourcePath) -> Result<Value> {
    let plan = crate::detect::detect_source(&source)?;
    let adapter = plan.project["clients"][0]["adapter"].as_str().unwrap_or("");
    Ok(
        json!({"engine":plan.engine,"title":plan.project["name"],"nls_options":crate::nls::options(adapter)}),
    )
}
impl Session {
    /// The factory and its native view lease stay alive until generation 1 is
    /// detached, replaced, or the session stops. Runtime ownership is independent
    /// of Surface lifetime; replacing a view never recreates the VM.
    pub fn start(
        options: Options,
        size: [u32; 2],
        fullscreen: Option<bool>,
        surface: impl Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>> + Send + Sync + 'static,
    ) -> Result<Self> {
        anyhow::ensure!(
            size.iter().all(|n| *n > 0 && *n <= 16384),
            "native surface size"
        );
        let shared = Arc::new(Shared {
            state: Mutex::new(Mailbox {
                menus: Default::default(),
                size,
                pointer: [0.; 2],
                down: 0,
                host_sources: None,
                host_events: Vec::new(),
                pressed: 0,
                pointer_activity: 0,
                text_edits: Vec::new(),
                input_requested: 0,
                paused: false,
                fullscreen,
                stop: false,
                close: false,
                status: Status {
                    phase: "loading",
                    message: String::new(),
                    frames: 0,
                    attached: false,
                    surface_generation: 0,
                    translation: None,
                    output_queued: 0,
                    output_underrun: 0,
                    text_focused: false,
                    text_dropped: 0,
                    vm_diagnostics: String::new(),
                },
                surface_request: Some(SurfaceRequest {
                    generation: 1,
                    factory: Some(Box::new(surface)),
                }),
                surface_revision: 1,
                surface_in_use: None,
                worker_done: false,
            }),
            changed: Condvar::new(),
        });
        let state = shared.clone();
        let state_dir_for_log = options.state_dir.clone();
        // A panic on this thread is the only failure mode with no other trace on
        // a device: stderr is not connected to logcat in the Java-hosted
        // process. Install the global hook once per process and update its
        // target directory instead of stacking nested closures across sessions.
        install_panic_log_hook(&state_dir_for_log);
        let worker = thread::Builder::new()
            .name("crysirror-session".into())
            .spawn(move || {
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(options, &state)));
                let mut m = state.state.lock().unwrap_or_else(|p| p.into_inner());
                // run's stack (including any active native view lease) has
                // unwound before publishing the final retirement boundary.
                m.surface_request = None;
                m.surface_in_use = None;
                m.worker_done = true;
                m.status.attached = false;
                let panicked = result.is_err();
                m.status.finish(result);
                if panicked {
                    let reason = m
                        .status
                        .message
                        .strip_prefix("Native session panicked: ")
                        .unwrap_or(&m.status.message);
                    diag_note(&state_dir_for_log, "PANIC", reason);
                }
                state.changed.notify_all();
            })?;
        Ok(Self {
            shared,
            worker: Some(worker),
        })
    }
    pub fn attach(&self, size: [u32; 2], factory: SurfaceFactory) -> Result<u64> {
        anyhow::ensure!(
            size.iter().all(|n| *n > 0 && *n <= 16384),
            "native surface size"
        );
        let mut m = self.shared.state.lock().unwrap();
        anyhow::ensure!(!m.worker_done && !m.stop, "native session has stopped");
        let generation = m
            .surface_revision
            .checked_add(1)
            .context("surface generation exhausted")?;
        m.surface_revision = generation;
        m.size = size;
        m.down = 0;
        m.pressed = 0;
        let retired = m.surface_request.replace(SurfaceRequest {
            generation,
            factory: Some(factory),
        });
        drop(m);
        drop(retired);
        self.shared.changed.notify_all();
        Ok(generation)
    }
    /// Blocks only until this particular view is no longer used by the owner.
    /// Boot with no active surface can detach immediately. A late callback for
    /// an older generation never removes a newer pending/active view.
    pub fn detach(&self, generation: u64) -> Result<()> {
        anyhow::ensure!(generation > 0, "native surface generation");
        let mut m = self.shared.state.lock().unwrap();
        if m.surface_revision == generation && !m.worker_done {
            let revision = m
                .surface_revision
                .checked_add(1)
                .context("surface generation exhausted")?;
            m.surface_revision = revision;
            m.surface_request = Some(SurfaceRequest {
                generation: revision,
                factory: None,
            });
            m.down = 0;
            m.pressed = 0;
            self.shared.changed.notify_all();
        }
        while m.surface_in_use == Some(generation) && !m.worker_done {
            m = self.shared.changed.wait(m).unwrap();
        }
        Ok(())
    }
    /// Opt in to host-rendered bars. Context menus stay with the engine.
    pub fn menu_state(&self, known: u64) -> Value {
        self.shared.state.lock().unwrap().menus.snapshot(known)
    }
    pub fn select_menu(&self, revision: u64, owner: u32, bar: u32, item: u32) -> bool {
        let mut m = self.shared.state.lock().unwrap();
        !m.paused && !m.stop && m.menus.enqueue(revision, owner, bar, item)
    }
    pub fn status(&self) -> Status {
        self.shared.state.lock().unwrap().status.clone()
    }
    pub fn resize(&self, width: u32, height: u32) {
        let mut m = self.shared.state.lock().unwrap();
        m.size = [width.min(16384), height.min(16384)];
        self.shared.changed.notify_one();
    }
    pub fn input(&self, x: f64, y: f64, down: u64) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        let mut m = self.shared.state.lock().unwrap();
        if m.paused || !m.status.attached {
            return;
        }
        if m.pointer != [x, y] || m.down != down {
            m.pointer_activity = m.pointer_activity.wrapping_add(1);
        }
        m.pointer = [x, y];
        m.pressed |= down & !m.down;
        m.down = down;
        self.shared.changed.notify_one();
    }
    /// Native desktop shell publishes checked per-device samples separately
    /// from legacy navigation. No OS handle crosses the session mailbox.
    pub fn host_input(&self,frame:InputFrame,sources:crysirror_core::service::InputSourcesFrame,events:Vec<crysirror_engine::input_api::GamepadEvent>)->Result<()> {
        sources.validate().map_err(|e|anyhow::anyhow!("{e}"))?;
        let mut m=self.shared.state.lock().unwrap();
        if m.paused || !m.status.attached { return Ok(()); }
        anyhow::ensure!(m.host_events.len()+events.len()<=4096,"native input event queue full");
        let point = [frame.pointer_x as f64, frame.pointer_y as f64];
        if point != m.pointer || (frame.buttons_down ^ m.down) & MOUSE_BUTTONS != 0
            || frame.buttons_pressed & POINTER_EDGES != 0 {
            m.pointer_activity = m.pointer_activity.wrapping_add(1);
        }
        m.pointer = point;
        m.pressed|=frame.buttons_pressed|(frame.buttons_down&!m.down);m.down=frame.buttons_down;
        m.host_sources=Some(sources);m.host_events.extend(events);
        self.shared.changed.notify_one();Ok(())
    }
    /// Drop queued guest edges when a native modal takes or releases input ownership.
    /// The next host packet republishes controller identities and neutral samples.
    pub fn clear_host_input(&self) {
        let mut m = self.shared.state.lock().unwrap();
        m.menus.cancel();
        m.host_events.clear();
        m.host_sources = None;
        m.down = 0;
        m.pressed = 0;
    }
    pub fn pause(&self, paused: bool) {
        let mut m = self.shared.state.lock().unwrap();
        m.paused = paused;
        if paused {
            m.menus.cancel();
            m.host_sources=None;
            m.host_events.clear();
            m.down = 0;
            m.pressed = 0;
        }
        self.shared.changed.notify_one();
    }
    /// Platform input-method commit. Control characters are dropped: Enter
    /// arrives as an InputFrame key, Backspace uses [`Self::backspace`], and
    /// inserting control chars as text would reject the UI batch (same
    /// boundary as the desktop IME path).
    pub fn text(&self, text: &str) {
        if text.len() > 4096 {
            let mut m = self.shared.state.lock().unwrap();
            m.status.text_dropped = m.status.text_dropped.saturating_add(1);
            return;
        }
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if text.is_empty() {
            return;
        }
        let mut m = self.shared.state.lock().unwrap();
        if m.paused || !m.status.attached {
            m.status.text_dropped = m.status.text_dropped.saturating_add(1);
            return;
        }
        if let Some(TextEdit::Insert(existing)) = m.text_edits.last_mut() {
            if existing.len().saturating_add(text.len()) <= 4096 {
                existing.push_str(&text);
                self.shared.changed.notify_one();
                return;
            }
        }
        if m.text_edits.len() >= 128 {
            m.text_edits.remove(0);
            m.status.text_dropped = m.status.text_dropped.saturating_add(1);
        }
        m.text_edits.push(TextEdit::Insert(text));
        self.shared.changed.notify_one();
    }
    /// Platform input-method backspace (one or more Unicode scalars). Queued
    /// alongside [`Self::text`] so rapid/multi-char deletes and subsequent
    /// commits preserve exact arrival order without bitmask coalescing.
    pub fn backspace(&self, count: usize) {
        let count = count.min(256);
        if count == 0 {
            return;
        }
        let mut m = self.shared.state.lock().unwrap();
        if m.paused || !m.status.attached {
            m.status.text_dropped = m.status.text_dropped.saturating_add(1);
            return;
        }
        if let Some(TextEdit::Backspace(existing)) = m.text_edits.last_mut() {
            *existing = existing.saturating_add(count).min(256);
        } else {
            if m.text_edits.len() >= 128 {
                m.text_edits.remove(0);
                m.status.text_dropped = m.status.text_dropped.saturating_add(1);
            }
            m.text_edits.push(TextEdit::Backspace(count));
        }
        self.shared.changed.notify_one();
    }
    /// Tell the platform shell whether a text field is waiting for keys, so it
    /// can show or hide its soft keyboard.
    pub fn text_input_state(&self) -> serde_json::Value {
        let mut m = self.shared.state.lock().unwrap();
        let wanted = m.input_requested > 0;
        m.input_requested = 0;
        serde_json::json!({"wanted": wanted, "focused": m.status.text_focused})
    }
    /// Latest sampled VM diagnostics (see `Status::vm_diagnostics`).
    ///
    /// Returned as a string of the runtime `inspect()` document so an embedded
    /// host can show/collect it without deserialising here; an empty string
    /// means the sample has not been taken yet.
    pub fn diagnostics(&self) -> serde_json::Value {
        let m = self.shared.state.lock().unwrap();
        serde_json::json!({
            "frames": m.status.frames,
            "phase": m.status.phase,
            "sample": m.status.vm_diagnostics,
        })
    }
    pub fn request_close(&self) {
        self.shared.state.lock().unwrap().close = true;
        self.shared.changed.notify_one();
    }
    /// The platform's multi-window observation; the worker publishes it to
    /// `SharedHost.window_fullscreen` on its next tick.
    pub fn set_fullscreen(&self, fullscreen: bool) {
        let mut m = self.shared.state.lock().unwrap();
        m.fullscreen = Some(fullscreen);
        self.shared.changed.notify_one();
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.shared
            .state
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .stop = true;
        self.shared.changed.notify_one();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn prepare(options: &Options, shared: &Shared) -> Result<Core> {
    let cancelled = || shared.state.lock().unwrap().stop;
    anyhow::ensure!(!cancelled(), "native launch cancelled");
    std::fs::create_dir_all(&options.state_dir)?;
    let state = options.state_dir.canonicalize()?;
    let apply_qlie_toggles = |value: &mut serde_json::Value| {
        if !(options.unlock_gallery_logs || options.pc_system_data.is_some()) {
            return;
        }
        if let Some(clients) = value["clients"].as_array_mut() {
            for client in clients {
                if client["adapter"].as_str() == Some("qlie") {
                    if let Some(config) = client["config"].as_object_mut() {
                        if options.unlock_gallery_logs {
                            config.insert(
                                "unlock_gallery_logs".into(),
                                serde_json::Value::Bool(true),
                            );
                        }
                        if let Some(path) = &options.pc_system_data {
                            if let Ok(path_value) = serde_json::to_value(path) {
                                config.insert("pc_system_data_path".into(), path_value);
                            }
                        }
                    }
                }
            }
        }
    };
    let (mut rt, plan) = if let Some(provider) = &options.provider {
        let dir = crate::source_path::SourcePath::from_provider(provider.clone());
        let plan = crate::detect::detect_source(&dir)?;
        anyhow::ensure!(!cancelled(), "native launch cancelled");
        let mut value = plan.project.clone();
        crate::nls::apply(&mut value, options.nls.as_deref())?;
        apply_qlie_toggles(&mut value);
        let project = serde_json::from_value(value)?;
        let rt = crate::provider_runtime(&dir, project, &state, options.font.as_deref())?;
        (rt, Some(plan))
    } else {
        let game = options.game.canonicalize().context("game source")?;
        let save_dir = match options.save_dir.as_deref() {
            Some(dir) => {
                std::fs::create_dir_all(dir).context("save directory")?;
                Some(dir.canonicalize().context("save directory")?)
            }
            None => None,
        };
        let (mut project, root, plan) =
            if game.is_file() && game.extension().is_some_and(|s| s == "json") {
                let p = crate::load_project(&game)?;
                let root = crysirror_runtime::runtime::asset_root(&game, &p)?;
                (p, root, None)
            } else {
                anyhow::ensure!(game.is_dir(), "select a game folder or project JSON");
                let plan = crate::detect::detect(&game)?;
                (
                    serde_json::from_value::<Project>(plan.project.clone())?,
                    game,
                    Some(plan),
                )
            };
        anyhow::ensure!(!cancelled(), "native launch cancelled");
        let mut value = serde_json::to_value(&project)?;
        crate::nls::apply(&mut value, options.nls.as_deref())?;
        apply_qlie_toggles(&mut value);
        project = serde_json::from_value(value)?;
        crate::integrated_roots::bind_with_save_dir(
            &mut project,
            &root,
            &state,
            save_dir.as_deref(),
            options.font.as_deref(),
        )?;
        let rt = Runtime::with_asset_root_and_save_dir(
            project,
            &root,
            &state,
            save_dir.as_deref(),
            crate::adapter_registry()?,
        )?;
        (rt, plan)
    };
    rt.host.desktop_provider = options.desktop.clone();
    // A configured override installs before any VM starts; a malformed table
    // terminates the session by name instead of silently rendering the source.
    if let Some(path) = &options.translation {
        rt.install_translation_override(path)
            .context("translation override")?;
    }
    // Interactive OS services need a presenter-specific implementation. Do not
    // invoke desktop subprocess dialogs from a mobile application.
    #[cfg(target_os = "macos")]
    crate::desktop_provider::install(&mut rt, false)?;
    rt.assets
        .decoders
        .register("g00", Arc::new(crysirror_siglus::SiglusImageDecoder))?;
    // Mobile sessions share one worker thread for VM/render/audio; inline
    // asset decode freezes that loop for seconds on scene and menu changes
    // (draining the audio queue into audible underruns). Async asset mode
    // moves decode/preparation onto the cpu pool so the session keeps
    // ticking; the app loop already polls progressive results.
    // Audio preparation is realtime from the start. Asset preparation stays
    // synchronous until the native bootstrap finished: its archive-indexing
    // loop drives the resource pipeline itself and would never progress in
    // async mode. run() switches to async assets once bootstrap returns.
    rt.set_audio_nonblocking(true);
    // Persisted GPU pipeline cache: the Adreno driver recompiles every
    // pipeline at creation (seconds each), so the cached driver programs are
    // loaded before the renderer exists and saved after the first frame.
    if let Some(path) = options
        .state_dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.join("pipeline_cache.bin"))
    {
        let data = std::fs::read(&path).ok();
        crysirror_wgpu::configure_pipeline_cache(data, Some(path));
    }

    let font = options.font.clone().or_else(|| {
        (!rt.project.fonts.contains_key("default"))
            .then(crate::detect::system_font)
            .flatten()
    });
    super::load_fonts(&mut rt, font.as_deref())?;
    match plan {
        Some(plan) => crate::launch::bootstrap_interruptible(rt, &plan, cancelled),
        None => Ok(Core::Plain(rt)),
    }
}
/// The native reference captured by factory must outlive surface; fields drop
/// in declaration order. The shared renderer/device survive view replacement.
struct AttachedSurface {
    surface: wgpu::Surface<'static>,
    _factory: SurfaceFactory,
    config: wgpu::SurfaceConfiguration,
}
// GPU initialization is polled by the owner so a destroyed native view can
// cancel its request before acquiring a device. No UI callback joins a blocking
// pollster future. The waker only wakes this owner, never touches engine state.
fn request_gpu(
    instance: &wgpu::Instance,
    surface: &wgpu::Surface<'_>,
    shared: &Shared,
    generation: u64,
) -> Result<Gpu> {
    use std::{
        future::Future,
        task::{Context, Poll, Wake, Waker},
    };
    struct OwnerWake(thread::Thread);
    impl Wake for OwnerWake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(OwnerWake(thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(Gpu::request(instance, Some(surface)));
    loop {
        {
            let m = shared.state.lock().unwrap();
            anyhow::ensure!(
                !m.stop && m.surface_revision == generation,
                "native Surface request cancelled"
            );
        }
        match future.as_mut().poll(&mut context) {
            Poll::Ready(result) => return result,
            Poll::Pending => thread::park_timeout(Duration::from_millis(2)),
        }
    }
}
/// Pick the surface format the renderer must use.
///
/// The renderer writes linear colour and depends on the attachment to encode
/// it to sRGB. `get_default_config` cannot be trusted for that: GLES lists the
/// non-sRGB `Rgba8Unorm` first, and a host that follows it presents every frame
/// about `x^2.2` too dark — on device a QLIE title read a mean of 9/255 where
/// the windowed host reads 62/255 for the same scene.
fn surface_format(
    caps: &wgpu::SurfaceCapabilities,
    default: wgpu::TextureFormat,
    current: Option<wgpu::TextureFormat>,
) -> wgpu::TextureFormat {
    if let Some(format) = current {
        if caps.formats.contains(&format) {
            return format;
        }
    }
    if default.is_srgb() {
        return default;
    }
    caps.formats
        .iter()
        .copied()
        .find(|f| f.is_srgb())
        .unwrap_or(default)
}

fn attach_surface(
    instance: &wgpu::Instance,
    factory: SurfaceFactory,
    size: [u32; 2],
    renderer: &mut Option<(Renderer, wgpu::TextureFormat)>,
    core: &mut Core,
    shared: &Shared,
    generation: u64,
) -> Result<AttachedSurface> {
    let surface = factory(instance)?;
    let gpu = match renderer.as_ref() {
        Some((r, _)) => r.gpu.clone(),
        None => Arc::new(request_gpu(instance, &surface, shared, generation)?),
    };
    anyhow::ensure!(
        gpu.adapter.is_surface_supported(&surface),
        "replacement Surface is incompatible with the current GPU"
    );
    let mut config = surface
        .get_default_config(&gpu.adapter, size[0], size[1])
        .context("native surface configuration")?;
    let caps = surface.get_capabilities(&gpu.adapter);
    // `get_default_config` takes whichever format the backend lists first.
    // GLES lists the non-sRGB `Rgba8Unorm` ahead of `Rgba8UnormSrgb`, so an
    // Android host configured that way stores the shader's linear colour
    // verbatim and presents every frame about `x^2.2` too dark. The renderer
    // prefers hardware encoding. On UNORM-only displays the final presentation
    // pass performs this conversion explicitly.
    let previous_format = renderer.as_ref().map(|(_, format)| *format);
    config.format = surface_format(&caps, config.format, previous_format);
    log::info!(
        "native surface {}x{} format {:?} (sRGB {})",
        size[0],
        size[1],
        config.format,
        config.format.is_srgb()
    );
    if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
        config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
    }
    config.present_mode = wgpu::PresentMode::Fifo;
    surface.configure(&gpu.device, &config);
    if renderer
        .as_ref()
        .is_none_or(|(_, format)| *format != config.format)
    {
        let mut next = Renderer::new_for_surface(gpu, config.format);
        // Embedded sessions target mobile GPUs (Android/iOS) where the shared
        // system memory comfortably holds a larger texture set than the
        // desktop-class 256 MiB default; the Artemis 七人 boot legitimately
        // referenced 325 textures / 268 MB in one scene and the first game
        // frame referenced 540 textures / 534 MB and the Motion opening's
        // frame sequence peaked at 588 textures / 803 MB and the tachie
        // animation reached 1410 textures / 2 GB — the animation's frames are
        // live layers until the scene ends (2026-12-09). The budget is
        // host-side GPU memory; the guest CPU lease catalog keeps its 2 GiB
        // bound inside the 4 GB emulator. Console
        // hosts keep the default through the console player path.
        next.set_texture_budget(6144 * 1024 * 1024);
        next.set_gpu_timestamps(false);
        core.rt().host.mesh_frame_history = Some(next.mesh_frame_history_provider());
        core.rt().host.program_device = Some(next.program_device_provider());
        *renderer = Some((next, config.format));
    }
    core.rt().set_canvas_image_presenter(true);
    // Same platform-budget reasoning as the GPU texture budget above: the
    // resident CPU lease catalog carries the same Motion working set, so the
    // embedded mobile host raises its 512 MiB desktop default.
    core.rt().set_published_image_budget(2048 * 1024 * 1024);
    Ok(AttachedSurface {
        surface,
        _factory: factory,
        config,
    })
}
/// Append slow-stage evidence for host-side diagnosis (`run-as` readable).
/// The file is bounded at 4 MiB: the appends that reach the cap are followed
/// by one `perf.log capped` line, then logging stops. Without that marker an
/// absent tail reads like "the host produced nothing" during diagnosis.
fn perf_note(state_dir: &std::path::Path, line: &str) {
    use std::io::Write as _;
    const CAP: u64 = 4 * 1024 * 1024;
    let Some(file) = state_dir.parent().map(|p| p.join("perf.log")) else {
        return;
    };
    if let Ok(metadata) = file.metadata() {
        if metadata.len() > CAP {
            return;
        }
    }
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
    else {
        return;
    };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // The marker makes the cap exceed itself, so the next call takes the early
    // return above and the marker is written exactly once.
    let _ = writeln!(f, "{stamp} {line}");
    if f.metadata().map(|m| m.len()).unwrap_or(0) >= CAP {
        let _ = writeln!(f, "{stamp} perf.log capped at {CAP} bytes");
    }
}

fn slow_note(state_dir: &std::path::Path, stage: &str, elapsed: Duration) {
    perf_note(state_dir, &format!("{stage} {}ms", elapsed.as_millis()));
}
/// Append a free-form crash/diagnostic line to `panic.log` (`run-as` readable).
/// Kept separate from `perf.log` so slow-stage telemetry hitting its 4 MiB cap
/// cannot drop real crash diagnostics.
fn diag_note(state_dir: &std::path::Path, label: &str, detail: &str) {
    use std::io::Write as _;
    let Some(file) = state_dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.join("panic.log"))
    else {
        return;
    };
    if let Ok(metadata) = file.metadata() {
        if metadata.len() > 1024 * 1024 {
            return;
        }
    }
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
    else {
        return;
    };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(f, "{stamp} {label} {detail}");
}

static PANIC_HOOK_ONCE: std::sync::Once = std::sync::Once::new();
static PANIC_LOG_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

fn install_panic_log_hook(state_dir: &std::path::Path) {
    *PANIC_LOG_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(state_dir.to_path_buf());
    PANIC_HOOK_ONCE.call_once(|| {
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let dir = PANIC_LOG_DIR
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if let Some(dir) = dir {
                diag_note(
                    &dir,
                    "PANIC",
                    &format!(
                        "{} at {}",
                        info.payload()
                            .downcast_ref::<&str>()
                            .map(|s| (*s).to_owned())
                            .or_else(|| info.payload().downcast_ref::<String>().cloned())
                            .unwrap_or_else(|| "non-string panic payload".into()),
                        info.location()
                            .map(|l| format!("{}:{}", l.file(), l.line()))
                            .unwrap_or_else(|| "unknown location".into())
                    ),
                );
            }
            previous_hook(info);
        }));
    });
}

/// Advance the session audio clock by one frame period.
///
/// Returns the whole milliseconds to simulate and carries the sub-millisecond
/// leftover (in microseconds) into the next call. Truncating the leftover
/// instead (the previous behaviour) permanently discards part of every frame: a
/// 120 Hz panel ticks every ~8.33 ms (and ~16.67 ms at 60 Hz), so dropping the
/// fractional part every frame creates a ~4% audio production deficit that
/// shows up as steady underruns even with no stall at all.
/// `stall` bounds a long pause so a backgrounded app cannot demand seconds of
/// catch-up audio in one tick; the excess is intentionally not carried.
fn advance_audio_clock(elapsed: Duration, remainder_us: u64, stall: Duration) -> (u64, u64) {
    let total_us = elapsed.as_micros().min(stall.as_micros()) as u64 + remainder_us;
    (total_us / 1000, total_us % 1000)
}

/// Decide whether the platform shell should raise its soft keyboard after a
/// tick: either focus just entered/switched to a text field, or the user
/// clicked/tapped the already-focused text field (e.g. after manually
/// dismissing the keyboard).
fn should_request_text_input(
    previous_focus: Option<(u32, u32)>,
    focused_widget: Option<(u32, u32)>,
    pointer_on_focused: bool,
    ticked_press: u64,
) -> bool {
    let Some(focused) = focused_widget else {
        return false;
    };
    let newly_focused = Some(focused) != previous_focus;
    let tapped_focused = (ticked_press & crysirror_core::service::buttons::MOUSE_LEFT != 0)
        && pointer_on_focused;
    newly_focused || tapped_focused
}

fn run(options: Options, shared: &Shared) -> Result<()> {
    let state_dir = options.state_dir.clone();
    let mut core = {
        let stage = Instant::now();
        let core = prepare(&options, shared)?;
        slow_note(&state_dir, "bootstrap", stage.elapsed());
        core
    };
    // Asset preparation policy follows the same rule as the windowed desktop
    // host: only projects whose every client is the script VM may poll
    // progressive results. Native adapters (QLIE included) publish their own
    // images through `publish_image_resource` and rely on first-use readiness,
    // so flipping them to nonblocking here left the VM boot waiting on asset
    // tickets nobody advanced -- the session stayed in "loading" forever.
    let progressive = core
        .rt()
        .project
        .clients
        .iter()
        .all(|client| client.adapter == "crysirror-script-v1");
    core.rt().assets.set_nonblocking(progressive);
    let mut audio = Audio::new(options.muted);
    let result = (|| {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        if let Some(backends) = options.display_backends {
            descriptor.backends = backends;
        }
        let instance = wgpu::Instance::new(descriptor);
        let mut attached: Option<AttachedSurface> = None;
        let mut renderer: Option<(Renderer, wgpu::TextureFormat)> = None;
        let mut pending: Option<crysirror_runtime::frame::PendingFrame> = None;
        let mut snapshot: Option<crysirror_runtime::frame::RenderSnapshot> = None;
        let mut previous = Instant::now();
        // Sub-millisecond carry for the audio clock: the panel period is not a
        // whole number of milliseconds, so the leftover must accumulate instead
        // of being dropped every frame (see `advance_audio_clock`).
        let mut audio_remainder_us = 0u64;
        let mut paused = true;
        let mut frames = 0u64;
        let mut pointer_activity = None;
        let mut text_focus_widget: Option<(u32, u32)> = None;
        let mut pending_tick_press = 0u64;
        let mut perf_window_start = Instant::now();
        let mut perf_frames = 0u64;
        let mut perf_render_us = 0u64;
        let mut perf_render_max_us = 0u64;
        let mut perf_tick_us = 0u64;
        let mut epoch = (core.rt().assets.store_id(), core.rt().restored);
        audio.pause()?;
        loop {
            let request = {
                let mut m = shared.state.lock().unwrap();
                if m.stop {
                    break;
                }
                let request = m.surface_request.take();
                // Retirement is published only after dropping the previous
                // Surface and its lease, never merely after dequeuing a request.
                if request.is_some() {
                    m.status.attached = false;
                }
                request
            };
            if let Some(request) = request {
                drop(attached.take());
                {
                    let mut m = shared.state.lock().unwrap();
                    m.surface_in_use = None;
                    shared.changed.notify_all();
                    // A detach/attach may have overtaken this dequeued request.
                    if m.surface_revision != request.generation {
                        continue;
                    }
                    if request.factory.is_some() {
                        m.surface_in_use = Some(request.generation);
                    }
                }
                if let Some(factory) = request.factory {
                    let size = shared.state.lock().unwrap().size;
                    let binding = attach_surface(
                        &instance,
                        factory,
                        size,
                        &mut renderer,
                        &mut core,
                        shared,
                        request.generation,
                    );
                    let mut m = shared.state.lock().unwrap();
                    match binding {
                        Ok(binding) if m.surface_revision == request.generation => {
                            attached = Some(binding);
                            m.status.attached = true;
                            m.status.surface_generation = request.generation;
                            m.status.message.clear();
                        }
                        Ok(binding) => {
                            drop(binding);
                            m.surface_in_use = None;
                        }
                        Err(error) => {
                            m.surface_in_use = None;
                            if m.surface_revision == request.generation {
                                m.status.message = format!("{error:#}");
                            }
                        }
                    }
                    shared.changed.notify_all();
                }
                previous = Instant::now();
                audio_remainder_us = 0;
            }
            let (size, pointer, down, pressed, activity, suspend, close, text_edits) = {
                let mut m = shared.state.lock().unwrap();
                if m.stop {
                    break;
                }
                let observation = window_observation(&m, attached.is_some());
                core.rt().host.window_focused = observation.focused;
                core.rt().host.window_minimized = observation.minimized;
                core.rt().host.window_fullscreen = observation.fullscreen;
                m.status.translation = core.rt().translation_status();
                // Only consume the platform-edited queue while an engine text
                // field owns the input method. The shell deletes committed
                // characters from its own editor immediately (MainActivity
                // flushCommittedInput), so taking them without a focused field
                // would destroy them with no way to replay. The queue is
                // already bounded (<=128 entries, <=4096 chars each), so
                // retaining it is safe; overflow is counted in
                // `status.text_dropped` instead of vanishing.
                let text_edits = if core.rt().host.engine.ui.focused_text_field() {
                    std::mem::take(&mut m.text_edits)
                } else {
                    Vec::new()
                };
                let suspend = m.paused || m.size.contains(&0) || attached.is_none();
                if suspend {
                    if !paused {
                        audio.pause()?;
                        paused = true;
                    }
                    m.status.phase = if attached.is_none() {
                        "waiting_surface"
                    } else {
                        "paused"
                    };
                    // Process replacement/close before sleeping, including when
                    // the app remains suspended throughout surface recreation.
                    if m.surface_request.is_some() {
                        continue;
                    }
                    if m.close {
                        m.close = false;
                        drop(m);
                        if !core.rt().request_close() {
                            break;
                        }
                        continue;
                    }
                    let _guard = shared
                        .changed
                        .wait_timeout(m, Duration::from_millis(100))
                        .unwrap();
                    previous = Instant::now();
                    audio_remainder_us = 0;
                    continue;
                }
                m.status.phase = "running";
                let pressed = if !core.frame_pending(&audio) && !audio.device_opening() {
                    std::mem::take(&mut m.pressed)
                } else {
                    0
                };
                // A tap can begin and end between ticks. Polling guests also
                // need one down sample, followed by the actual released state.
                let down = if m.host_sources.is_some() {
                    m.down | (pressed & MOUSE_BUTTONS)
                } else { m.down };
                (
                    m.size,
                    m.pointer,
                    down,
                    pressed,
                    m.pointer_activity,
                    suspend,
                    std::mem::take(&mut m.close),
                    text_edits,
                )
            };
            if paused && !suspend {
                audio.resume()?;
                paused = false;
                previous = Instant::now();
                audio_remainder_us = 0;
            }
            if close && !core.rt().request_close() {
                break;
            }
            let binding = attached.as_mut().expect("attached surface while running");
            let (renderer, _) = renderer.as_mut().expect("renderer with attached surface");
            let config = &mut binding.config;
            if [config.width, config.height] != size {
                config.width = size[0];
                config.height = size[1];
                binding.surface.configure(&renderer.gpu.device, config);
            }
            core.rt().host.display = Some(DisplayInfo {
                screen: size,
                work: [0, 0, size[0] as i32, size[1] as i32],
            });
            core.rt().host.engine.ui.pointer_surface = size;
            let mode = core
                .rt()
                .host
                .engine
                .ui
                .presentation_scale
                .map(|(_, m)| m)
                .unwrap_or_default();
            renderer.set_presentation_scale(mode);
            let vp = Viewport::with_mode(core.rt().project.canvas, size, mode);
            let [x, y] = vp.pointer(pointer[0], pointer[1], core.rt().project.canvas);
            if pointer_activity != Some(activity) {
                core.rt().host.note_pointer_activity()?;
                pointer_activity = Some(activity);
            }
            // Platform input-method edits reach the engine UI text field
            // through the same batch the desktop IME path uses, so field
            // admission, focus and painting stay engine-owned.
            if !text_edits.is_empty() && core.rt().host.engine.ui.focused_text_field() {
                if let Some(focus) = core.rt().host.engine.ui.focus {
                    let mut ops = Vec::new();
                    for edit in text_edits {
                        match edit {
                            TextEdit::Insert(text) => {
                                ops.push(serde_json::json!({"op":"insert_text","text":text}));
                            }
                            TextEdit::Backspace(count) => {
                                for _ in 0..count {
                                    ops.push(serde_json::json!({"op":"backspace","id":focus.id}));
                                }
                            }
                        }
                    }
                    if !ops.is_empty() {
                        let batch = serde_json::json!({"ui": ops});
                        crysirror_core::service::HostServices::submit_engine(
                            &mut core.rt().host,
                            crysirror_core::state::ClientId(focus.owner),
                            1,
                            &serde_json::to_vec(&batch)?,
                        )?;
                    }
                }
            }
            core.rt().host.pointer_observation = crysirror_core::service::PointerObservation {
                position: Some([x, y]),
                inside: Some(x >= 0 && y >= 0),
            };
            let mat_stage = Instant::now();
            materialize_canvases(renderer, core.rt())?;
            if mat_stage.elapsed() >= Duration::from_millis(100) {
                slow_note(&state_dir, "materialize", mat_stage.elapsed());
            }
            if !core.frame_pending(&audio) && !audio.device_opening() {
                let now = Instant::now();
                // Catch-up budget: after any tick stall the mixer renders the
                // accumulated span (up to two seconds) so production tracks
                // consumption instead of dropping the elapsed audio time.
                //
                // Carry the sub-millisecond remainder too. A 120 Hz panel ticks
                // every ~11.36 ms; see `advance_audio_clock`.
                let (ms, carried) = advance_audio_clock(
                    now.duration_since(previous),
                    audio_remainder_us,
                    Duration::from_secs(2),
                );
                audio_remainder_us = carried;
                previous = now;
                {
                    let mut mailbox = shared.state.lock().unwrap();
                    mailbox.menus.sync(&mut core.rt().host.engine.ui);
                    let sources = mailbox.host_sources.clone();
                    let events = std::mem::take(&mut mailbox.host_events);
                    drop(mailbox);
                    if let Some(mut sources) = sources {
                        sources.keyboard_pointer.pointer_x = x;
                        sources.keyboard_pointer.pointer_y = y;
                        // Pointer edges belong to the consumed tick, not the latest cached snapshot.
                        let pointer = &mut sources.keyboard_pointer;
                        pointer.buttons_pressed = (pointer.buttons_pressed & !POINTER_EDGES) | (pressed & POINTER_EDGES);
                        pointer.buttons_down = (pointer.buttons_down & !MOUSE_BUTTONS) | (down & MOUSE_BUTTONS);
                        if let Core::Scripted(app) = &mut core {
                            use crysirror_engine::input_api::{GamepadEvent, GamepadFamily};
                            let state = app.context().state()?;
                            let actions = &mut state.actions;
                            let before = actions.controller_samples();
                            for old in &before {
                                if !sources.controllers.iter().any(|p| p.id == old.id) {
                                    actions.inject_gamepad(GamepadEvent::Disconnected { id: old.id })?;
                                }
                            }
                            for pad in &sources.controllers {
                                if !before.iter().any(|p| p.id == pad.id) {
                                    let family = events
                                        .iter()
                                        .find_map(|e| match e {
                                            GamepadEvent::Connected { id, family } if *id == pad.id => Some(*family),
                                            _ => None,
                                        })
                                        .unwrap_or(GamepadFamily::Generic);
                                    actions.inject_gamepad(GamepadEvent::Connected { id: pad.id, family })?;
                                }
                            }
                            for event in events {
                                match event {
                                    GamepadEvent::Button { id, .. } | GamepadEvent::Axis { id, .. }
                                        if sources.controllers.iter().any(|p| p.id == id) =>
                                    {
                                        actions.inject_gamepad(event)?;
                                    }
                                    _ => {}
                                }
                            }
                        }
                        core.rt().host.publish_input_sources(sources)?;
                    }
                }
                let stage = Instant::now();
                core.begin_tick(
                    &mut audio,
                    if frames == 0 { 0 } else { ms },
                    InputFrame {
                        buttons_down: down,
                        buttons_pressed: pressed,
                        pointer_x: x,
                        pointer_y: y,
                    },
                )?;
                pending_tick_press |= pressed;
                let stage_elapsed = stage.elapsed();
                perf_tick_us += stage_elapsed.as_micros() as u64;
                if stage_elapsed >= Duration::from_millis(100) {
                    slow_note(&state_dir, "begin_tick", stage_elapsed);
                }
            }
            let mat_stage = Instant::now();
            materialize_canvases(renderer, core.rt())?;
            if mat_stage.elapsed() >= Duration::from_millis(100) {
                slow_note(&state_dir, "materialize", mat_stage.elapsed());
            }
            let poll_stage = Instant::now();
            let polled = core.poll_tick(&mut audio)?;
            if poll_stage.elapsed() >= Duration::from_millis(100) {
                slow_note(&state_dir, "poll_tick", poll_stage.elapsed());
            }
            if !polled {
                thread::sleep(Duration::from_millis(1));
                continue;
            }
            // Report focus transitions and pointer taps on a focused text field
            // so the platform shell can raise, re-raise after manual keyboard
            // dismissal, or dismiss its soft keyboard.
            {
                let ticked_press = std::mem::take(&mut pending_tick_press);
                let ui = &core.rt().host.engine.ui;
                let focused_widget = ui
                    .focused_text_field()
                    .then_some(ui.focus)
                    .flatten()
                    .map(|id| (id.owner, id.id));
                let pointer_on_focused = focused_widget
                    .and_then(|(owner, id)| ui.interaction(owner, id))
                    .is_some_and(|i| i.hovered || i.pressed);
                let request = should_request_text_input(
                    text_focus_widget,
                    focused_widget,
                    pointer_on_focused,
                    ticked_press,
                );
                text_focus_widget = focused_widget;
                let mut m = shared.state.lock().unwrap();
                if request {
                    m.input_requested = m.input_requested.saturating_add(1);
                }
                m.status.text_focused = focused_widget.is_some();
            }
            if core.should_exit() {
                break;
            }
            let rt = core.rt();
            let next_epoch = (rt.assets.store_id(), rt.restored);
            if epoch != next_epoch {
                snapshot = None;
                pending = None;
                epoch = next_epoch;
            }
            if pending.is_none() && (snapshot.is_none() || !rt.presentation_pending()) {
                pending = Some(rt.schedule_render_snapshot()?);
            }
            if let Some(p) = &mut pending {
                let snap_stage = Instant::now();
                let polled = p.poll(rt)?;
                if snap_stage.elapsed() >= Duration::from_millis(100) {
                    slow_note(&state_dir, "snapshot_poll", snap_stage.elapsed());
                }
                if let Some(s) = polled {
                    snapshot = Some(s);
                    pending = None;
                }
            }
            let Some(s) = &snapshot else {
                thread::sleep(Duration::from_millis(1));
                continue;
            };
            let frame = match binding.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(f)
                | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
                wgpu::CurrentSurfaceTexture::Lost => {
                    // Recreate the swap-chain surface from the same retained
                    // native view; this does not replace Runtime or GPU state.
                    binding.surface = (binding._factory)(&instance)?;
                    binding.surface.configure(&renderer.gpu.device, config);
                    continue;
                }
                wgpu::CurrentSurfaceTexture::Outdated => {
                    binding.surface.configure(&renderer.gpu.device, config);
                    continue;
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    thread::sleep(Duration::from_millis(8));
                    continue;
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    anyhow::bail!("native surface validation failed")
                }
            };
            let render_stage = Instant::now();
            let view = frame.texture.create_view(&Default::default());
            renderer.set_scene3d(s.simple.as_ref())?;
            renderer.set_pbr_scene(s.pbr.clone())?;
            renderer.set_engine_frame(s.layers.clone())?;
            renderer.set_transition(s.transition.clone())?;
            rt.assets
                .with_frame_surfaces(s.surfaces.clone(), |assets| {
                    renderer.render(
                        &s.scene,
                        assets,
                        RenderTarget { view: &view, size },
                        rt.project.canvas,
                        rt.project.background,
                    )
                })?;
            renderer.gpu.queue.present(frame);
            let render_elapsed = render_stage.elapsed();
            let render_us = render_elapsed.as_micros() as u64;
            perf_frames += 1;
            perf_render_us += render_us;
            perf_render_max_us = perf_render_max_us.max(render_us);
            if render_elapsed >= Duration::from_millis(100) {
                slow_note(&state_dir, "render", render_elapsed);
            }
            let window_elapsed = perf_window_start.elapsed();
            if window_elapsed >= Duration::from_secs(5) && perf_frames > 0 {
                let secs = window_elapsed.as_secs_f64();
                let fps = perf_frames as f64 / secs;
                let render_avg_ms = (perf_render_us as f64 / perf_frames as f64) / 1000.0;
                let render_max_ms = perf_render_max_us as f64 / 1000.0;
                let tick_avg_ms = (perf_tick_us as f64 / perf_frames as f64) / 1000.0;
                perf_note(
                    &state_dir,
                    &format!(
                        "perf_summary frames={perf_frames} fps={fps:.1} render_avg_ms={render_avg_ms:.2} render_max_ms={render_max_ms:.2} tick_avg_ms={tick_avg_ms:.2}"
                    ),
                );
                perf_window_start = Instant::now();
                perf_frames = 0;
                perf_render_us = 0;
                perf_render_max_us = 0;
                perf_tick_us = 0;
            }
            frames += 1;
            // Flush after startup, once early screens settle, occasionally during
            // play, and on session exit so menu/transition pipelines are persisted
            // without pulling driver cache blobs on the render thread every 0.5s.
            if frames == 1 || frames == 60 || frames % 600 == 0 {
                crysirror_wgpu::save_pipeline_cache(&renderer.gpu);
            }
            {
                let output = audio.status();
                let mut m = shared.state.lock().unwrap();
                m.status.frames = frames;
                m.status.output_queued = output.queued_frames;
                m.status.output_underrun = output.underrun_frames;
                // Sample VM state periodically. A blank screen is otherwise
                // indistinguishable from a reader waiting for input, and the
                // device has no other channel to ask.
                if frames % 60 == 0 {
                    let inspect = core.rt().inspect();
                    // Compact summary only: logcat truncates a single line near
                    // 4k, and the full document is far larger. The counts below
                    // are what tell a waiting reader from missing resources.
                    let sessions = inspect["sessions"]
                        .as_array()
                        .map(|list| {
                            list.iter()
                                .map(|s| {
                                    let native = &s["native"];
                                    let visuals = native["visual_objects"]
                                        .as_array()
                                        .map(|v| v.len());
                                    serde_json::json!({
                                        "engine": s["engine"],
                                        "yield": s["yield"],
                                        "vm": native["vm"],
                                        "thread": native["thread"],
                                        "pc": native["pc"],
                                        "line": native["line"],
                                        "objects": native["objects"],
                                        "visual_objects": visuals,
                                        "error": native["error"],
                                        "unavailable": native["unavailable_capabilities"],
                                    })
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    let sample = serde_json::json!({
                        "frame": frames,
                        "sessions": sessions,
                    })
                    .to_string();
                    if frames % 600 == 0 {
                        log::info!("vm diagnostics {sample}");
                    }
                    m.status.vm_diagnostics = sample;
                }
            }
        }
        if let Some((r, _)) = &renderer {
            crysirror_wgpu::save_pipeline_cache(&r.gpu);
        }
        // Surface drops before its retained factory, before the renderer/device.
        drop(attached);
        Ok(())
    })();
    let shutdown = core.shutdown(&mut audio);
    result.and(shutdown)
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    use crate::app::embedded::surface_format;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Lease(Arc<AtomicUsize>);
    impl Drop for Lease {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }
    fn factory(drops: &Arc<AtomicUsize>) -> SurfaceFactory {
        let lease = Lease(drops.clone());
        Box::new(move |_| {
            let _ = &lease;
            anyhow::bail!("test factory must never acquire a GPU")
        })
    }
    #[test]
    fn native_modal_discards_queued_edges_without_pausing_session() {
        use crysirror_core::service::{InputFrame, InputSourcesFrame, buttons};
        use crysirror_engine::input_api::{GamepadEvent, GamepadFamily};
        let session = loading(&Arc::new(AtomicUsize::new(0)));
        session.shared.state.lock().unwrap().status.attached = true;
        let frame = InputFrame { buttons_down: buttons::ENTER, buttons_pressed: buttons::ENTER, ..Default::default() };
        session.host_input(frame, InputSourcesFrame::default(), vec![GamepadEvent::Connected {id:1, family:GamepadFamily::Generic}]).unwrap();
        session.clear_host_input();
        let state = session.shared.state.lock().unwrap();
        assert_eq!(state.down | state.pressed, 0);
        assert!(state.host_events.is_empty() && state.host_sources.is_none());
        assert!(!state.paused);
    }
    fn loading(drops: &Arc<AtomicUsize>) -> Session {
        Session {
            worker: None,
            shared: Arc::new(Shared {
                changed: Condvar::new(),
                state: Mutex::new(Mailbox {
                    menus: Default::default(),
                    size: [640, 360],
                    pointer: [0.; 2],
                    down: 0,
                    host_sources: None,
                    host_events: Vec::new(),
                    pressed: 0,
                    pointer_activity: 0,
                    text_edits: Vec::new(),
                    input_requested: 0,
                    paused: false,
                    fullscreen: None,
                    stop: false,
                    close: false,
                    status: Status {
                        phase: "loading",
                        message: String::new(),
                        frames: 73,
                        attached: false,
                        surface_generation: 0,
                        translation: None,
                        output_queued: 0,
                        output_underrun: 0,
                        text_focused: false,
                        text_dropped: 0,
                        vm_diagnostics: String::new(),
                    },
                    surface_request: Some(SurfaceRequest {
                        generation: 1,
                        factory: Some(factory(drops)),
                    }),
                    surface_revision: 1,
                    surface_in_use: None,
                    worker_done: false,
                }),
            }),
        }
    }
    #[test]
    fn session_status_exposes_worker_panic_reason() {
        let session = loading(&Arc::new(AtomicUsize::new(0)));
        let mut status = session.status();
        for (payload, expected) in [
            (Box::new("borrowed") as Box<dyn std::any::Any + Send>, "borrowed"),
            (Box::new(String::from("owned")), "owned"),
            (Box::new(42u32), "non-string panic payload"),
        ] {
            status.finish(Err(payload));
            assert_eq!(status.phase, "failed");
            assert_eq!(status.message, format!("Native session panicked: {expected}"));
        }
    }

    #[test]
    fn detach_during_boot_releases_view_without_waiting_for_vm_or_resetting_frames() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        session.detach(1).unwrap();
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        assert_eq!(session.status().frames, 73);
        let m = session.shared.state.lock().unwrap();
        assert_eq!(m.surface_revision, 2);
        assert!(m.surface_request.as_ref().unwrap().factory.is_none());
    }
    #[test]
    fn replacing_pending_view_retires_only_its_lease_and_ignores_late_detach() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        let next = session.attach([800, 600], factory(&drops)).unwrap();
        assert_eq!(next, 2);
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        session.detach(1).unwrap();
        {
            let m = session.shared.state.lock().unwrap();
            assert_eq!(m.surface_revision, 2);
            assert!(m.surface_request.as_ref().unwrap().factory.is_some());
            assert_eq!(m.status.frames, 73);
        }
        drop(session);
        assert_eq!(drops.load(Ordering::SeqCst), 2);
    }
    #[test]
    fn detach_waits_until_owner_retires_active_surface() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        {
            let mut m = session.shared.state.lock().unwrap();
            m.surface_request = None;
            m.surface_in_use = Some(1);
        }
        let shared = session.shared.clone();
        let done = Arc::new(AtomicUsize::new(0));
        let completion = done.clone();
        let caller = thread::spawn(move || {
            session.detach(1).unwrap();
            completion.store(1, Ordering::SeqCst);
        });
        {
            let mut m = shared.state.lock().unwrap();
            while m.surface_revision == 1 {
                m = shared.changed.wait(m).unwrap();
            }
            assert_eq!(done.load(Ordering::SeqCst), 0);
            m.surface_in_use = None;
            shared.changed.notify_all();
        }
        caller.join().unwrap();
        assert_eq!(done.load(Ordering::SeqCst), 1);
    }
    #[test]
    fn late_destroy_of_old_view_never_detaches_active_successor() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        {
            let mut m = session.shared.state.lock().unwrap();
            m.surface_request = None;
            m.surface_revision = 5;
            m.surface_in_use = Some(5);
            m.down = 3;
        }
        session.detach(1).unwrap();
        let m = session.shared.state.lock().unwrap();
        assert_eq!(m.surface_in_use, Some(5));
        assert!(m.surface_request.is_none());
        assert_eq!(m.down, 3);
    }
    #[test]
    fn text_input_state_returns_boolean_wanted_and_consumes_request() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        {
            let mut m = session.shared.state.lock().unwrap();
            m.status.text_focused = true;
            m.input_requested = 2;
        }
        assert_eq!(
            session.text_input_state(),
            serde_json::json!({"wanted": true, "focused": true})
        );
        assert_eq!(
            session.text_input_state(),
            serde_json::json!({"wanted": false, "focused": true})
        );
    }
    #[test]
    fn text_input_re_requests_when_tapping_already_focused_field() {
        let mouse = crysirror_core::service::buttons::MOUSE_LEFT;
        let field_a = Some((1, 10));
        let field_b = Some((1, 11));
        // Entering focus requests the keyboard.
        assert!(should_request_text_input(None, field_a, false, 0));
        // Staying focused without a tap does not keep forcing the keyboard open.
        assert!(!should_request_text_input(field_a, field_a, true, 0));
        // Tapping outside the focused field does not force it open either.
        assert!(!should_request_text_input(field_a, field_a, false, mouse));
        // Tapping the focused field re-requests the keyboard after dismissal.
        assert!(should_request_text_input(field_a, field_a, true, mouse));
        // Switching to another text field also requests the keyboard.
        assert!(should_request_text_input(field_a, field_b, true, 0));
        // No focused text field never requests the keyboard.
        assert!(!should_request_text_input(field_a, None, false, mouse));
    }
    #[test]
    fn text_and_backspace_preserve_arrival_order_and_coalesce_adjacent_ops() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        {
            let mut m = session.shared.state.lock().unwrap();
            m.status.attached = true;
        }
        session.text("ni\n");
        session.text("hao");
        session.backspace(1);
        session.backspace(2);
        session.text("你好");
        session.backspace(0);
        let edits = std::mem::take(&mut session.shared.state.lock().unwrap().text_edits);
        assert_eq!(
            edits,
            vec![
                TextEdit::Insert("nihao".into()),
                TextEdit::Backspace(3),
                TextEdit::Insert("你好".into()),
            ]
        );
    }
    /// Text that cannot be queued must not disappear silently: the shell has
    /// already removed the characters from its own editor before the native
    /// call, so the drop counter is the only evidence left.
    #[test]
    fn input_that_cannot_be_queued_is_counted_as_dropped() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        session.text("lost");
        session.backspace(2);
        assert_eq!(session.status().text_dropped, 2);
        assert!(session.shared.state.lock().unwrap().text_edits.is_empty());
        {
            let mut m = session.shared.state.lock().unwrap();
            m.status.attached = true;
            m.paused = true;
        }
        session.text("paused");
        assert_eq!(session.status().text_dropped, 3);
        assert!(session.shared.state.lock().unwrap().text_edits.is_empty());
    }
    /// Overflowing the bounded queue drops the oldest edit first, and says so.
    #[test]
    fn queue_overflow_drops_the_oldest_edit_and_counts_it() {
        let drops = Arc::new(AtomicUsize::new(0));
        let session = loading(&drops);
        session.shared.state.lock().unwrap().status.attached = true;
        // Adjacent inserts coalesce, so alternate the two edit kinds to fill
        // the queue: 130 * 2 = 260 edits against a 128-entry bound.
        for _ in 0..130 {
            session.backspace(1);
            session.text("x");
        }
        let edits = std::mem::take(&mut session.shared.state.lock().unwrap().text_edits);
        assert_eq!(edits.len(), 128);
        assert_eq!(edits[0], TextEdit::Backspace(1));
        assert_eq!(session.status().text_dropped, 132);
    }

    #[test]
    fn a_gles_style_format_list_still_presents_in_srgb() {
        // GLES lists the non-sRGB formats first. Following that order is what
        // dimmed every Android frame; the picker must override it.
        let caps = wgpu::SurfaceCapabilities {
            formats: vec![
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::TextureFormat::Bgra8Unorm,
                wgpu::TextureFormat::Rgba8UnormSrgb,
                wgpu::TextureFormat::Bgra8UnormSrgb,
            ],
            ..Default::default()
        };
        assert_eq!(
            surface_format(&caps, wgpu::TextureFormat::Rgba8Unorm, None),
            wgpu::TextureFormat::Rgba8UnormSrgb
        );
    }

    #[test]
    fn an_existing_format_wins_when_the_surface_still_offers_it() {
        let caps = wgpu::SurfaceCapabilities {
            formats: vec![
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::TextureFormat::Bgra8UnormSrgb,
            ],
            ..Default::default()
        };
        assert_eq!(
            surface_format(
                &caps,
                wgpu::TextureFormat::Rgba8Unorm,
                Some(wgpu::TextureFormat::Bgra8UnormSrgb)
            ),
            wgpu::TextureFormat::Bgra8UnormSrgb
        );
    }

    #[test]
    fn a_surface_without_srgb_keeps_its_default() {
        let caps = wgpu::SurfaceCapabilities {
            formats: vec![wgpu::TextureFormat::Rgba8Unorm],
            ..Default::default()
        };
        assert_eq!(
            surface_format(&caps, wgpu::TextureFormat::Rgba8Unorm, None),
            wgpu::TextureFormat::Rgba8Unorm
        );
    }
}

/// The window state one worker tick publishes to [`crysirror_runtime`]'s host.
///
/// `fullscreen` stays absent until the platform reports one: an unreported
/// state is never read as windowed and never as fullscreen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WindowObservation {
    pub focused: Option<bool>,
    pub minimized: Option<bool>,
    pub fullscreen: Option<bool>,
}

fn window_observation(m: &Mailbox, attached: bool) -> WindowObservation {
    WindowObservation {
        focused: Some(!m.paused && attached),
        minimized: Some(m.paused),
        fullscreen: m.fullscreen,
    }
}

#[cfg(test)]
mod window_observation_tests {
    use super::*;

    fn mailbox(paused: bool, fullscreen: Option<bool>) -> Mailbox {
        Mailbox {
            menus: Default::default(),
            size: [1280, 720],
            pointer: [0.; 2],
            down: 0,
            host_sources: None,
            host_events: Vec::new(),
            pressed: 0,
            pointer_activity: 0,
            text_edits: Vec::new(),
            input_requested: 0,
            paused,
            fullscreen,
            stop: false,
            close: false,
            status: Status {
                phase: "running",
                message: String::new(),
                frames: 0,
                attached: true,
                surface_generation: 1,
                translation: None,
                output_queued: 0,
                output_underrun: 0,
                text_focused: false,
                text_dropped: 0,
                vm_diagnostics: String::new(),
            },
            surface_request: None,
            surface_revision: 1,
            surface_in_use: None,
            worker_done: false,
        }
    }

    /// The projection the worker writes into `SharedHost.window_fullscreen`.
    #[test]
    fn fullscreen_observation_reaches_host_services() {
        let observed = window_observation(&mailbox(false, Some(true)), true);
        assert_eq!(observed.fullscreen, Some(true));
        let windowed = window_observation(&mailbox(false, Some(false)), true);
        assert_eq!(windowed.fullscreen, Some(false));
        assert_eq!(observed.focused, Some(true));
        assert_eq!(observed.minimized, Some(false));
    }

    /// A platform that never reports a mode must not read as windowed.
    #[test]
    fn fullscreen_observation_absent_never_reads_as_windowed() {
        let observed = window_observation(&mailbox(false, None), true);
        assert_eq!(observed.fullscreen, None);
    }

    /// The same mailbox projects the same observation on every tick.
    #[test]
    fn window_observation_repeat_is_stable() {
        let m = mailbox(true, Some(false));
        let first = window_observation(&m, false);
        let second = window_observation(&m, false);
        assert_eq!(first, second);
        assert_eq!(first.fullscreen, Some(false));
        assert_eq!(first.focused, Some(false));
        assert_eq!(first.minimized, Some(true));
    }
}

#[cfg(test)]
mod audio_clock_tests {
    use super::advance_audio_clock;
    use std::time::Duration;

    const STALL: Duration = Duration::from_secs(2);

    /// The real device case: a 120 Hz panel, so each frame is ~11.36 ms.
    /// Truncating that to 11 ms per frame loses ~3% of audio production.
    #[test]
    fn a_non_integral_frame_period_does_not_lose_audio() {
        let period = Duration::from_micros(11_360);
        let frames = 1000u64;
        let mut remainder_us = 0u64;
        let mut produced = 0u64;
        for _ in 0..frames {
            let (ms, carried) = advance_audio_clock(period, remainder_us, STALL);
            remainder_us = carried;
            produced += ms;
        }
        let truth = frames * 11_360 / 1000;
        // Carrying in microseconds keeps the total equal to the true elapsed
        // time instead of drifting by ~3% (which was 11360 - 11000 ms).
        assert_eq!(
            produced, truth,
            "produced {produced}ms for {truth}ms of elapsed time"
        );
    }

    /// The bug being fixed: without the carry, production falls behind the
    /// audio the device consumes. Show the old behaviour is materially wrong so
    /// this test cannot silently pass by doing nothing.
    #[test]
    fn truncating_without_carry_loses_multiple_percent() {
        let period = Duration::from_micros(11_360);
        let frames = 1000u64;
        let truncated = frames * (period.as_millis() as u64);
        let truth = frames * 11_360 / 1000;
        let loss_percent = (truth - truncated) * 100 / truth;
        assert!(
            loss_percent >= 3,
            "expected the truncation bug to cost >=3%, measured {loss_percent}%"
        );
    }

    #[test]
    fn a_long_stall_is_bounded_and_does_not_carry_seconds_of_audio() {
        let (ms, carried) = advance_audio_clock(Duration::from_secs(30), 0, STALL);
        assert_eq!(ms, 2000, "stall budget must bound one tick");
        assert_eq!(carried, 0);
    }

    #[test]
    fn the_carry_accumulates_across_calls() {
        let mut remainder_us = 0u64;
        let mut total = 0u64;
        for _ in 0..3 {
            let (ms, carried) =
                advance_audio_clock(Duration::from_micros(400), remainder_us, STALL);
            remainder_us = carried;
            total += ms;
        }
        // 3 x 0.4 ms = 1.2 ms: exactly one whole millisecond is due.
        assert_eq!(total, 1);
    }

    #[test]
    fn host_start_options_accept_pc_system_data() {
        let opts: super::Options = serde_json::from_str(
            r#"{
                "game": "/storage/emulated/0/Games/Demo",
                "state_dir": "/data/user/0/org.crysirror.player/files/state",
                "save_dir": "/storage/emulated/0/Games/Demo/SaveData",
                "font": "/data/user/0/org.crysirror.player/files/font/custom.ttf",
                "muted": true,
                "unlock_gallery_logs": true,
                "pc_system_data": "/data/user/0/org.crysirror.player/files/overlay/SystemData.dat"
            }"#,
        )
        .unwrap();
        assert!(opts.muted);
        assert!(opts.unlock_gallery_logs);
        assert_eq!(
            opts.pc_system_data.as_deref(),
            Some(std::path::Path::new(
                "/data/user/0/org.crysirror.player/files/overlay/SystemData.dat"
            ))
        );
    }
}
