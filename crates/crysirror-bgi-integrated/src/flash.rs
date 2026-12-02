//! Standalone SWF playback through the Ruffle player that the BGI runtime
//! embeds for its ActiveX Flash controls (`native_app::graph_flash`).
//!
//! Mode: `integrated`. Ruffle is a complete runtime; it runs on a session
//! worker with a private offscreen wgpu device. CrySirror owns the window,
//! presentation and audio device: each tick returns the read-back RGBA
//! frame (presented as one dynamic surface) and 48 kHz stereo PCM mixed by
//! Ruffle's software mixer. The movie is read through the client's scoped
//! asset storage; no network, local file system or external player is used.
use crate::native_app::graph_flash::{capture_player_frame, new_descriptors, panic_message};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{ClientStorage, HostServices, InputFrame, buttons},
    state::{ClientId, Color, Command, Rect, Sprite, Visual, VisualNode},
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use ruffle_core::backend::audio::{
    AudioBackend, AudioMixer, AudioMixerProxy, DecodeError, RegisterError, SoundHandle,
    SoundInstanceHandle, SoundStreamInfo, SoundTransform, swf,
};
use ruffle_core::events::{
    KeyDescriptor, KeyLocation, LogicalKey, MouseButton, NamedKey, PhysicalKey, PlayerEvent,
};
use ruffle_core::limits::ExecutionLimit;
use ruffle_core::tag_utils::SwfMovie;
use ruffle_core::{FloatDuration, PlayerBuilder, impl_audio_mixer_backend};
use ruffle_render_wgpu::backend::WgpuRenderBackend;
use ruffle_render_wgpu::target::TextureTarget;
use serde::Deserialize;
use serde_json::json;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, mpsc};

const FRAME: u32 = 0xf1a5_0000;
const SAMPLE_RATE: u32 = 48_000;
const MAX_MOVIE_BYTES: u64 = 512 << 20;
/// Longest clock step one tick advances; a stalled host does not replay
/// minutes of timeline at once.
const MAX_STEP_MS: u64 = 250;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The SWF, relative to the client's asset root.
    pub movie: String,
}

pub fn register(registry: &mut AdapterRegistry) -> Result<()> {
    registry.register("flash", Arc::new(Factory))
}

struct Factory;
impl VmFactory for Factory {
    fn create(&self, client: ClientId, spec: &ClientSpec) -> Result<Box<dyn VmAdapter>> {
        ensure!(spec.program.is_empty(), "Flash plays an SWF movie, not a program");
        let config: Config = serde_json::from_value(spec.config.clone())?;
        let path = VfsPath::new(Mount::Asset, &config.movie)?;
        ensure!(path.relative() == config.movie, "Flash canonical movie path");
        Ok(Box::new(FlashVm::new(client, path)))
    }
}

/// Ruffle's software mixer as the player's audio backend; the worker
/// drains it through a proxy once per tick.
struct MixerBackend {
    mixer: AudioMixer,
}
impl AudioBackend for MixerBackend {
    impl_audio_mixer_backend!(mixer);
    fn play(&mut self) {}
    fn pause(&mut self) {}
}

/// AVM `trace` and warnings go to the host log; the newest traces are
/// kept for the adapter diagnostics.
struct TraceLog(Arc<std::sync::Mutex<std::collections::VecDeque<String>>>);
const KEPT_TRACES: usize = 32;
impl ruffle_core::backend::log::LogBackend for TraceLog {
    fn avm_trace(&self, message: &str) {
        tracing::info!(target: "crysirror::flash", "trace: {message}");
        if let Ok(mut kept) = self.0.lock() {
            if kept.len() == KEPT_TRACES {
                kept.pop_front();
            }
            kept.push_back(message.chars().take(256).collect());
        }
    }
    fn avm_warning(&self, message: &str) {
        tracing::warn!(target: "crysirror::flash", "{message}");
    }
}

enum Request {
    Tick { elapsed_ms: u64, events: Vec<PlayerEvent> },
    Stop,
}

enum Reply {
    Ready { size: [u32; 2] },
    Frame { rgba: Vec<u8>, size: [u32; 2], pcm: Vec<[f32; 2]>, traces: Vec<String> },
    Failed(String),
}

struct Worker {
    requests: mpsc::SyncSender<Request>,
    replies: mpsc::Receiver<Reply>,
}

fn run_worker(storage: Arc<dyn ClientStorage>, path: VfsPath, requests: mpsc::Receiver<Request>,
    replies: mpsc::SyncSender<Reply>) -> Result<()> {
    let reader = storage.open_read(&path).with_context(|| format!("open {}", path.relative()))?;
    let len = reader.len()?;
    ensure!(len > 0 && len <= MAX_MOVIE_BYTES, "unsupported SWF size {len}");
    let mut data = vec![0; len as usize];
    let mut at = 0;
    while at < data.len() {
        let n = reader.read_at(at as u64, &mut data[at..])?;
        ensure!(n > 0, "truncated SWF {}", path.relative());
        at += n;
    }
    let name = path.relative().rsplit('/').next().unwrap_or("movie.swf").replace(' ', "%20");
    let movie = SwfMovie::from_data(&data, format!("file:///flash/{name}"), None, None)
        .map_err(|e| anyhow::anyhow!("SWF {}: {e}", path.relative()))?;
    let size = [movie.width().to_pixels().round() as u32, movie.height().to_pixels().round() as u32];
    ensure!(size.iter().all(|v| (1..=8192).contains(v)), "unsupported SWF stage {size:?}");
    let descriptors = new_descriptors().map_err(anyhow::Error::msg)?;
    let target = TextureTarget::new(&descriptors.device, (size[0], size[1])).map_err(|e| anyhow::anyhow!("{e}"))?;
    let renderer = WgpuRenderBackend::new(descriptors, target).map_err(|e| anyhow::anyhow!("{e}"))?;
    let traces = Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
    let mixer = AudioMixer::new(2, SAMPLE_RATE);
    let audio: AudioMixerProxy = mixer.proxy();
    let player = PlayerBuilder::new()
        .with_renderer(renderer)
        .with_audio(MixerBackend { mixer })
        .with_log(TraceLog(traces.clone()))
        .with_movie(movie)
        .with_autoplay(true)
        .with_viewport_dimensions(size[0], size[1], 1.0)
        .build();
    player.lock().map_err(|_| anyhow::anyhow!("Ruffle player mutex was poisoned"))?
        .preload(&mut ExecutionLimit::none());
    let _ = replies.send(Reply::Ready { size });
    let mut fraction = 0u64;
    while let Ok(request) = requests.recv() {
        let Request::Tick { elapsed_ms, events } = request else { break };
        let result = catch_unwind(AssertUnwindSafe(|| -> Result<Reply> {
            {
                let mut p = player.lock().map_err(|_| anyhow::anyhow!("Ruffle player mutex was poisoned"))?;
                for event in events {
                    p.handle_event(event);
                }
                if elapsed_ms > 0 {
                    p.tick(FloatDuration::from_millis(elapsed_ms as f64));
                }
            }
            let image = capture_player_frame(&player).context("Ruffle produced no frame")?;
            // Stereo frames for the elapsed time, carrying the remainder.
            let total = fraction + elapsed_ms * u64::from(SAMPLE_RATE);
            let frames = (total / 1000) as usize;
            fraction = total % 1000;
            let mut samples = vec![0f32; frames * 2];
            audio.mix(&mut samples);
            let pcm = samples.chunks_exact(2).map(|s| [s[0], s[1]]).collect();
            let traces = traces.lock().map(|t| t.iter().cloned().collect()).unwrap_or_default();
            Ok(Reply::Frame { rgba: image.rgba, size: [image.width, image.height], pcm, traces })
        }));
        let reply = match result {
            Ok(Ok(reply)) => reply,
            Ok(Err(error)) => Reply::Failed(format!("{error:#}")),
            Err(payload) => Reply::Failed(format!("Ruffle panicked: {}", panic_message(payload))),
        };
        let failed = matches!(reply, Reply::Failed(_));
        if replies.send(reply).is_err() || failed {
            break;
        }
    }
    Ok(())
}

impl Worker {
    fn spawn(storage: Arc<dyn ClientStorage>, path: VfsPath) -> Result<Self> {
        let (requests, request_rx) = mpsc::sync_channel(4);
        let (reply_tx, replies) = mpsc::sync_channel(4);
        std::thread::Builder::new().name("crysirror-flash".into()).spawn(move || {
            if let Err(error) = run_worker(storage, path, request_rx, reply_tx.clone()) {
                let _ = reply_tx.send(Reply::Failed(format!("{error:#}")));
            }
        })?;
        Ok(Self { requests, replies })
    }
}

/// CrySirror buttons and the Ruffle keys they press.
fn keys() -> [(u64, PhysicalKey, LogicalKey); 23] {
    use LogicalKey::{Character as C, Named as N};
    [
        (buttons::ENTER, PhysicalKey::Enter, N(NamedKey::Enter)),
        (buttons::SPACE, PhysicalKey::Space, C(' ')),
        (buttons::LEFT, PhysicalKey::ArrowLeft, N(NamedKey::ArrowLeft)),
        (buttons::RIGHT, PhysicalKey::ArrowRight, N(NamedKey::ArrowRight)),
        (buttons::UP, PhysicalKey::ArrowUp, N(NamedKey::ArrowUp)),
        (buttons::DOWN, PhysicalKey::ArrowDown, N(NamedKey::ArrowDown)),
        (buttons::TAB, PhysicalKey::Tab, N(NamedKey::Tab)),
        (buttons::ESCAPE, PhysicalKey::Escape, N(NamedKey::Escape)),
        (buttons::BACKSPACE, PhysicalKey::Backspace, N(NamedKey::Backspace)),
        (buttons::SHIFT, PhysicalKey::ShiftLeft, N(NamedKey::Shift)),
        (buttons::CTRL, PhysicalKey::ControlLeft, N(NamedKey::Control)),
        (buttons::HOME, PhysicalKey::Home, N(NamedKey::Home)),
        (buttons::END, PhysicalKey::End, N(NamedKey::End)),
        (buttons::PAGE_UP, PhysicalKey::PageUp, N(NamedKey::PageUp)),
        (buttons::PAGE_DOWN, PhysicalKey::PageDown, N(NamedKey::PageDown)),
        (buttons::DELETE, PhysicalKey::Delete, N(NamedKey::Delete)),
        (buttons::KEY_W, PhysicalKey::KeyW, C('w')),
        (buttons::KEY_A, PhysicalKey::KeyA, C('a')),
        (buttons::KEY_S, PhysicalKey::KeyS, C('s')),
        (buttons::KEY_D, PhysicalKey::KeyD, C('d')),
        (buttons::KEY_Z, PhysicalKey::KeyZ, C('z')),
        (buttons::KEY_1, PhysicalKey::Digit1, C('1')),
        (buttons::KEY_2, PhysicalKey::Digit2, C('2')),
    ]
}

/// Ruffle events for the change between two host input frames.
fn input_events(previous: &InputFrame, input: &InputFrame) -> Vec<PlayerEvent> {
    let mut out = Vec::new();
    let [x, y] = [f64::from(input.pointer_x), f64::from(input.pointer_y)];
    if (input.pointer_x, input.pointer_y) != (previous.pointer_x, previous.pointer_y) {
        out.push(PlayerEvent::MouseMove { x, y });
    }
    // Down/up per held-state change; a press released within one host
    // frame is still a click.
    let edge = |mask: u64| {
        let (was, is) = (previous.buttons_down & mask != 0, input.buttons_down & mask != 0);
        (is && !was || !was && !is && input.buttons_pressed & mask != 0,
            was && !is || !was && !is && input.buttons_pressed & mask != 0)
    };
    for (mask, button) in [(buttons::MOUSE_LEFT, MouseButton::Left), (buttons::MOUSE_RIGHT, MouseButton::Right),
        (buttons::MOUSE_MIDDLE, MouseButton::Middle)] {
        let (down, up) = edge(mask);
        if down {
            out.push(PlayerEvent::MouseDown { x, y, button, index: None });
        }
        if up {
            out.push(PlayerEvent::MouseUp { x, y, button });
        }
    }
    for (mask, physical_key, logical_key) in keys() {
        let key = KeyDescriptor { physical_key, logical_key, key_location: KeyLocation::Standard };
        let (down, up) = edge(mask);
        if down {
            out.push(PlayerEvent::KeyDown { key });
            if let LogicalKey::Character(codepoint) = logical_key {
                out.push(PlayerEvent::TextInput { codepoint });
            }
        }
        if up {
            out.push(PlayerEvent::KeyUp { key });
        }
    }
    out
}

struct FlashVm {
    client: ClientId,
    path: VfsPath,
    worker: Option<Worker>,
    size: Option<[u32; 2]>,
    in_flight: bool,
    halted: bool,
    last_ms: Option<u64>,
    previous: InputFrame,
    events: Vec<PlayerEvent>,
    traces: Vec<String>,
    pcm_frames: u64,
    pcm_peak: f32,
}

impl FlashVm {
    fn new(client: ClientId, path: VfsPath) -> Self {
        Self { client, path, worker: None, size: None, in_flight: false, halted: false, last_ms: None,
            previous: InputFrame::default(), events: Vec::new(), traces: Vec::new(), pcm_frames: 0, pcm_peak: 0. }
    }

    fn poll(&mut self, host: &mut dyn HostServices) -> Result<()> {
        let worker = self.worker.as_ref().context("Flash worker")?;
        loop {
            match worker.replies.try_recv() {
                Ok(Reply::Ready { size }) => {
                    host.request_canvas_size(self.client, size)?;
                    self.size = Some(size);
                }
                Ok(Reply::Frame { rgba, size, pcm, traces }) => {
                    self.in_flight = false;
                    self.traces = traces;
                    let path = host.present_surface(self.client, FRAME, size[0], size[1], &rgba)?;
                    host.submit(self.client, &[Command::PutVisual {
                        id: FRAME,
                        node: VisualNode {
                            z: 0,
                            visual: Visual::Sprite(Sprite {
                                asset: path,
                                bounds: Rect { x: 0, y: 0, width: size[0], height: size[1] },
                                tint: Color([255; 4]),
                            }),
                        },
                    }])?;
                    if !pcm.is_empty() {
                        host.submit_pcm(self.client, SAMPLE_RATE, &pcm)?;
                        self.pcm_frames += pcm.len() as u64;
                        self.pcm_peak = pcm.iter().flatten().fold(self.pcm_peak, |m, v| m.max(v.abs()));
                    }
                }
                Ok(Reply::Failed(error)) => bail!("Flash: {error}"),
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => bail!("Flash worker disconnected"),
            }
        }
    }
}

impl VmAdapter for FlashVm {
    fn engine_id(&self) -> &'static str {
        "flash"
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn preparation_pending(&self) -> bool {
        self.size.is_none() && !self.halted
    }
    fn step(&mut self, host: &mut dyn HostServices, input: InputFrame, _budget: u32) -> crysirror_core::Result<VmYield> {
        let mut run = || -> Result<VmYield> {
            if self.halted {
                return Ok(VmYield::Halted);
            }
            if self.worker.is_none() {
                self.worker = Some(Worker::spawn(host.storage(self.client)?, self.path.clone())?);
            }
            self.poll(host)?;
            let now = host.now_ms();
            if self.size.is_some() {
                let events = input_events(&self.previous, &input);
                self.previous = input;
                ensure!(self.events.len() + events.len() <= 4096, "Flash pending input budget");
                self.events.extend(events);
                if !self.in_flight {
                    let elapsed_ms = self.last_ms.map_or(0, |last| now.saturating_sub(last).min(MAX_STEP_MS));
                    self.last_ms = Some(now);
                    let request = Request::Tick { elapsed_ms, events: std::mem::take(&mut self.events) };
                    self.worker.as_ref().context("Flash worker")?.requests.try_send(request)
                        .map_err(|e| anyhow::anyhow!("Flash worker admission: {e}"))?;
                    self.in_flight = true;
                }
            }
            Ok(VmYield::WaitUntil(now.saturating_add(1)))
        };
        run().map_err(|error| Error::Io(format!("Flash: {error:#}")))
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        Err(Error::Unsupported("Flash movie snapshots"))
    }
    fn restore(&mut self, _bytes: &[u8]) -> crysirror_core::Result<()> {
        Err(Error::Unsupported("Flash movie snapshots"))
    }
    fn diagnostics(&self) -> Vec<u8> {
        serde_json::to_vec(&json!({"runtime":"flash","movie":self.path.relative(),"stage":self.size,"pending":self.in_flight,"traces":self.traces,"pcm_frames":self.pcm_frames,"pcm_peak":self.pcm_peak}))
            .unwrap_or_default()
    }
    fn request_close(&mut self) -> bool {
        self.halted = true;
        true
    }
}

impl Drop for FlashVm {
    fn drop(&mut self) {
        if let Some(worker) = &self.worker {
            let _ = worker.requests.try_send(Request::Stop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_edges_become_ruffle_events() {
        let up = InputFrame { pointer_x: 10, pointer_y: 20, ..Default::default() };
        let down = InputFrame { buttons_down: buttons::MOUSE_LEFT | buttons::ENTER,
            buttons_pressed: buttons::MOUSE_LEFT | buttons::ENTER, pointer_x: 10, pointer_y: 20 };
        let events = input_events(&up, &down);
        assert!(matches!(events[0], PlayerEvent::MouseDown { button: MouseButton::Left, .. }));
        assert!(matches!(events[1], PlayerEvent::KeyDown { .. }));
        let events = input_events(&down, &up);
        assert!(matches!(events[0], PlayerEvent::MouseUp { button: MouseButton::Left, .. }));
        assert!(matches!(events[1], PlayerEvent::KeyUp { .. }));
        let click = InputFrame { buttons_pressed: buttons::MOUSE_LEFT, ..up };
        assert_eq!(input_events(&up, &click).len(), 2);
    }

    #[test]
    fn movie_paths_stay_inside_the_asset_root() {
        let spec = |movie: &str| -> ClientSpec {
            serde_json::from_value(json!({"name":"game","adapter":"flash","game":"local-installed","config":{"movie":movie}})).unwrap()
        };
        assert!(Factory.create(ClientId(1), &spec("movie.swf")).is_ok());
        assert!(Factory.create(ClientId(1), &spec("../movie.swf")).is_err());
    }
}
