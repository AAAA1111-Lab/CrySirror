// SPDX-License-Identifier: MPL-2.0
//! The cocos2d VM adapter. The runtime and its script engine live on a
//! script thread; the owner indexes the game files on a worker, starts the
//! thread, and exchanges one tick per host frame: host time, pointer and
//! keys, finished audio channels and published images go in; retained
//! layer operations, audio commands, save writes and images to publish
//! come back.
use crate::lua::LuaEngine;
use crate::profile::{Binding, Profiles};
use crate::rt::{Runtime, Version, audio, render, user_default};
use crysirror_core::{
    Error, Result,
    path::{Mount, VfsPath},
    service::{AudioAsset, AudioParameters, AudioRequest, HostServices, InputFrame, PcmBus, buttons},
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_runtime::{AdapterRegistry, model::ClientSpec, runtime::VmFactory};
use serde::Deserialize;
use serde_json::{Value as J, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{
    Arc,
    mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
};
use std::time::Duration;

pub const ENGINE_ID: &str = "cocos2d";

const SCRIPT_STACK: usize = 256 << 20;
const TICK_WAIT: Duration = Duration::from_millis(12);

#[derive(Clone, Deserialize)]
pub struct Config {
    /// Script binding: "lua", "quick" for quick-cocos2d-x 2.x (its own
    /// Lua API profiles), "jsb" for cocos2d-js / JSB, or "html5" for a
    /// cocos2d-html5 project (run on the JSB natives and scripts).
    pub binding: String,
    /// Engine release the game was built with (selects the API profile).
    pub version: String,
    /// Frame size in pixels (the host canvas).
    pub canvas: [u32; 2],
    /// Resource root inside the game directory ("" or "Resources").
    #[serde(default)]
    pub root: String,
    /// Entry script, relative to the root.
    pub entry: String,
    /// Extra search paths appended after the root (simulator runtime
    /// directories shipped with a project).
    #[serde(default)]
    pub search_paths: Vec<String>,
    /// Script directories the host adds before the entry runs
    /// (`LuaStack::addSearchPath`, e.g. quick-cocos2d-x's `scripts`).
    #[serde(default)]
    pub script_paths: Vec<String>,
    #[serde(default)]
    pub xxtea_key: Option<String>,
    #[serde(default)]
    pub xxtea_sign: Option<String>,
    /// `cc.PLATFORM_OS_*` reported to scripts (default Windows).
    #[serde(default)]
    pub platform: i64,
    /// Engine fork whose native extensions the game uses ("quick").
    #[serde(default)]
    pub fork: Option<String>,
}

struct Tick {
    now_ms: u64,
    input: InputFrame,
    finished: Vec<u32>,
    published: Vec<(usize, std::result::Result<String, String>)>,
}

impl Config {
    fn profile_binding(&self) -> Binding {
        match self.binding.as_str() {
            "quick" => Binding::Quick,
            // cocos2d-html5 games run on the JSB natives and scripts.
            "jsb" | "html5" => Binding::Jsb,
            _ => Binding::Lua,
        }
    }
}

#[derive(Default)]
struct Output {
    layers: Option<Vec<J>>,
    audio: Vec<audio::Command>,
    saves: Vec<(String, Vec<u8>)>,
    publish: Vec<(usize, Arc<dyn crysirror_core::image_processing::ImageResource>)>,
    log: Vec<String>,
}

enum FromScript {
    Frame(Output),
    Exit(Output, std::result::Result<(), String>),
}

struct Factory;

impl VmFactory for Factory {
    fn create(&self, client: ClientId, spec: &ClientSpec) -> anyhow::Result<Box<dyn VmAdapter>> {
        let config: Config = serde_json::from_value(spec.config.clone())?;
        anyhow::ensure!(matches!(config.binding.as_str(), "lua" | "quick" | "jsb" | "html5"), "unknown cocos2d binding {}", config.binding);
        anyhow::ensure!(config.canvas.iter().all(|s| (64..=8192).contains(s)), "cocos2d canvas size");
        Profiles::builtin().select(config.profile_binding(), &config.version)?;
        Ok(Box::new(Adapter {
            client,
            config,
            session: None,
            preparing: None,
            halted: false,
            awaiting: false,
            layers: BTreeMap::new(),
            log: VecDeque::new(),
            audio_tickets: BTreeMap::new(),
            playing: BTreeSet::new(),
            publish: Vec::new(),
            published: Vec::new(),
        }))
    }
}

pub fn register(registry: &mut AdapterRegistry) -> anyhow::Result<()> {
    registry.register(ENGINE_ID, Arc::new(Factory))
}

struct Session {
    to_script: SyncSender<Tick>,
    from_script: Receiver<FromScript>,
    thread: Option<std::thread::JoinHandle<()>>,
}

type Prepared = std::result::Result<crate::files::Files, String>;

struct Adapter {
    client: ClientId,
    config: Config,
    session: Option<Session>,
    preparing: Option<Receiver<Prepared>>,
    halted: bool,
    awaiting: bool,
    layers: BTreeMap<u64, Option<u64>>,
    log: VecDeque<String>,
    audio_tickets: BTreeMap<u32, u64>,
    playing: BTreeSet<u32>,
    publish: Vec<(usize, Arc<dyn crysirror_core::image_processing::ImageResource>)>,
    published: Vec<(usize, std::result::Result<String, String>)>,
}

/// Host key bits to `EventKeyboard::KeyCode` (3.x numbering).
fn key_code(bit: u64) -> Option<i64> {
    Some(match bit {
        buttons::ESCAPE => 6,
        buttons::BACKSPACE => 7,
        buttons::TAB => 8,
        buttons::ENTER => 35,
        buttons::SHIFT => 12,
        buttons::CTRL => 13,
        buttons::ALT => 14,
        buttons::INSERT => 17,
        buttons::HOME => 18,
        buttons::PAGE_UP => 19,
        buttons::DELETE => 20,
        buttons::END => 21,
        buttons::PAGE_DOWN => 22,
        buttons::LEFT => 23,
        buttons::RIGHT => 24,
        buttons::UP => 25,
        buttons::DOWN => 26,
        buttons::SPACE => 56,
        b if (buttons::F1..=buttons::F12).contains(&b) && b.is_power_of_two() => 44 + (b.trailing_zeros() - buttons::F1.trailing_zeros()) as i64,
        b if (buttons::KEY_0..=buttons::KEY_9).contains(&b) && b.is_power_of_two() => 73 + (b.trailing_zeros() - buttons::KEY_0.trailing_zeros()) as i64,
        buttons::KEY_A => 121,
        buttons::KEY_B => 122,
        buttons::KEY_C => 123,
        buttons::KEY_D => 124,
        buttons::KEY_E => 125,
        buttons::KEY_F => 126,
        buttons::KEY_H => 128,
        buttons::KEY_I => 129,
        buttons::KEY_J => 130,
        buttons::KEY_L => 132,
        buttons::KEY_M => 133,
        buttons::KEY_N => 134,
        buttons::KEY_Q => 137,
        buttons::KEY_R => 138,
        buttons::KEY_S => 139,
        buttons::KEY_T => 140,
        buttons::KEY_V => 142,
        buttons::KEY_W => 143,
        buttons::KEY_Z => 146,
        _ => return None,
    })
}

fn run_script(config: Config, files: crate::files::Files, images: Arc<dyn crysirror_core::service::ImageMetadata>, fonts: Option<Arc<dyn crysirror_core::service::FontLibrary>>, ticks: Receiver<Tick>, out: SyncSender<FromScript>) {
    let result = (|| -> anyhow::Result<()> {
        let profile = Profiles::builtin().select(config.profile_binding(), &config.version)?;
        let v = &profile.info.version;
        let version = Version { major: v.first().copied().unwrap_or(0), minor: v.get(1).copied().unwrap_or(0) };
        let frame = crate::math::Size::new(config.canvas[0] as f32, config.canvas[1] as f32);
        let storage = files.storage().clone();
        let mut rt = Runtime::new(version, files, images, fonts, frame);
        rt.platform = config.platform;
        // The 3.14+ project template's AppDelegate adds these before
        // running main.lua (earlier templates leave it to main.lua).
        if (version.major, version.minor) >= (3, 14) {
            for p in ["src/64bit", "src", "res"] {
                rt.files.add_search_path(p, false);
            }
        }
        for p in &config.search_paths {
            rt.files.add_search_path(p, false);
        }
        // The runtime's own framework scripts: at the resource root through
        // 3.2, under src/cocos from 3.3.
        // quick-cocos2d-x 2.x games carry the fork's own framework; JSB's
        // scripts are served as `script/...` from the resource root.
        let js = matches!(config.binding.as_str(), "jsb" | "html5");
        let scripts = match config.binding.as_str() {
            "quick" => Vec::new(),
            "jsb" | "html5" => crate::scripts::for_binding(profile.info.binding, &profile.info.tag, v),
            _ => crate::scripts::for_release(&profile.info.tag, v),
        };
        let prefix = if js { config.root.clone() } else if (version.major, version.minor) >= (3, 3) { crate::files::normalize(&format!("{}/src/cocos", config.root)) } else { config.root.clone() };
        rt.files.add_overlay(&prefix, scripts);
        let saved = VfsPath::new(Mount::Save, &format!("cocos2d/{}", user_default::FILE)).ok().and_then(|p| storage.read(&p).ok());
        rt.user_default.load(saved.as_deref());
        rt.writable_load(&|name| crate::files::save_path(name).ok().and_then(|p| storage.read(&p).ok()));
        let ls = crate::files::save_path(user_default::LOCAL_STORAGE).ok().and_then(|p| storage.read(&p).ok());
        rt.local_storage_load(ls.as_deref());
        if js {
            return run_js(&config, &profile, rt, frame, &ticks, &out);
        }
        let mut engine = LuaEngine::new(&profile, &mut rt)?;
        if let (Some(k), Some(s)) = (&config.xxtea_key, &config.xxtea_sign) {
            engine.binding.xxtea = Some((k.clone().into_bytes(), s.clone().into_bytes()));
        }
        // The lua project templates set this key and sign
        // (`setXXTEAKeyAndSign("2dxLua", "XXTEA")`); unsigned chunks load as is.
        if engine.binding.xxtea.is_none() {
            engine.binding.xxtea = Some((b"2dxLua".to_vec(), b"XXTEA".to_vec()));
        }
        if config.fork.as_deref() == Some("quick") || config.binding == "quick" {
            engine.enable_quick()?;
        }
        engine.init_scripts(&mut rt)?;
        for p in &config.script_paths {
            engine.add_search_path(p)?;
        }
        let entry = config.entry.clone();
        engine.run_file(&mut rt, &entry)?;
        let mut driver = Driver::Lua(engine);
        frame_loop(&mut rt, &mut driver, frame, &ticks, &out)
    })();
    let _ = out.send(FromScript::Exit(Output::default(), result.map_err(|e| format!("{e:#}"))));
}

/// The script runtime the frame loop calls back.
enum Driver {
    Lua(LuaEngine),
    Js(crate::js::JsEngine, crate::lua::Binding, crysirror_lua::Lua),
}

impl Driver {
    fn with(&mut self, rt: &mut Runtime, f: impl FnOnce(&mut Runtime, &mut dyn crate::rt::Script) -> anyhow::Result<()>) -> anyhow::Result<()> {
        match self {
            Driver::Lua(e) => f(rt, &mut e.cx()),
            Driver::Js(e, b, lua) => f(rt, &mut crate::js::TopScript { ctx: &mut e.ctx, b, lua }),
        }
    }
    fn collect(&mut self) {
        match self {
            Driver::Lua(e) => e.maybe_collect(),
            Driver::Js(e, ..) => {
                let _ = e.ctx.run_jobs();
            }
        }
    }
}

/// JSB start-up (`AppDelegate::applicationDidFinishLaunching`): the
/// natives, `script/jsb_boot.js`, then the game's `main.js`.
fn run_js(config: &Config, profile: &crate::profile::Profile, rt: Runtime, frame: crate::math::Size, ticks: &Receiver<Tick>, out: &SyncSender<FromScript>) -> anyhow::Result<()> {
    let mut lua = crysirror_lua::Lua::with_dialect(crysirror_lua::Dialect::LuaJit);
    let b = crate::lua::Binding::new(&mut lua, profile, false)?;
    let mut world = crate::js::World { rt, b, lua };
    let mut js = crate::js::JsEngine::new()?;
    // 3.8+: `ScriptingCore::start` runs jsb_prepare.js before registering.
    if world.rt.files.resolve("script/jsb_prepare.js").is_some() {
        js.run(&mut world, "script/jsb_prepare.js")?;
    }
    js.register(profile)?;
    js.run(&mut world, "script/jsb_boot.js")?;
    js.run(&mut world, &config.entry)?;
    let crate::js::World { mut rt, b, lua } = world;
    let mut driver = Driver::Js(js, b, lua);
    frame_loop(&mut rt, &mut driver, frame, ticks, out)
}

fn frame_loop(rt: &mut Runtime, driver: &mut Driver, frame: crate::math::Size, ticks: &Receiver<Tick>, out: &SyncSender<FromScript>) -> anyhow::Result<()> {
    {
        let mut last: Option<u64> = None;
        loop {
            let Ok(tick) = ticks.recv() else { return Ok(()) };
            for (tex, r) in tick.published {
                match r {
                    Ok(path) => {
                        if let Some(t) = rt.textures.list.get_mut(tex) {
                            t.asset = path;
                        }
                    }
                    Err(e) => rt.note(format!("image publication failed: {e}")),
                }
            }
            rt.audio.finished.extend(tick.finished);
            let dt = match last {
                Some(l) => ((tick.now_ms.saturating_sub(l)) as f32 / 1000.).min(0.25),
                None => rt.director.animation_interval as f32,
            };
            last = Some(tick.now_ms);
            driver.with(rt, |rt, cx| {
                rt.pointer(cx, tick.input.pointer_x as f32, tick.input.pointer_y as f32, tick.input.buttons_down & buttons::MOUSE_LEFT != 0)?;
                rt.keys(cx, tick.input.buttons_down & !buttons::MOUSE_LEFT, &key_code)?;
                if dt > 0. {
                    rt.step_frame(cx, dt)?;
                }
                Ok(())
            })?;
            let layers = render::Builder::new(rt).frame([frame.width, frame.height])?;
            driver.with(rt, |rt, cx| rt.release_pool(cx).map(|_| ()))?;
            driver.collect();
            rt.ud_flush();
            let o = std::mem::take(&mut rt.out);
            let end = o.end;
            let output = Output { layers: Some(layers), audio: o.audio, saves: o.saves, publish: std::mem::take(&mut rt.publish), log: o.log };
            if end {
                let _ = out.send(FromScript::Exit(output, Ok(())));
                return Ok(());
            }
            if out.send(FromScript::Frame(output)).is_err() {
                return Ok(());
            }
        }
    }
}

impl Adapter {
    fn note(&mut self, msg: String) {
        if std::env::var_os("CRYSIRROR_COCOS2D_TRACE").is_some() {
            eprintln!("cocos2d: {msg}");
        }
        if self.log.len() >= 256 {
            self.log.pop_front();
        }
        self.log.push_back(msg);
    }

    fn start(&mut self, host: &mut dyn HostServices) -> Result<bool> {
        if self.preparing.is_none() {
            let storage = host.storage(self.client)?;
            let root = self.config.root.clone();
            let (tx, rx) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("cocos2d-index".into())
                .spawn(move || {
                    let _ = tx.send(crate::files::Files::index(storage, &root).map_err(|e| format!("{e:#}")));
                })
                .map_err(|e| Error::Io(format!("cocos2d index thread: {e}")))?;
            self.preparing = Some(rx);
            return Ok(false);
        }
        let files = match self.preparing.as_ref().expect("preparing").try_recv() {
            Ok(Ok(f)) => f,
            Ok(Err(e)) => return Err(Error::Io(format!("cocos2d: {e}"))),
            Err(mpsc::TryRecvError::Empty) => return Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => return Err(Error::Io("cocos2d index thread ended".into())),
        };
        self.preparing = None;
        let images = host.image_metadata(self.client)?;
        let fonts = host.font_library(self.client).ok();
        let (to_script, ticks) = mpsc::sync_channel::<Tick>(1);
        let (out, from_script) = mpsc::sync_channel::<FromScript>(1);
        let config = self.config.clone();
        let thread = std::thread::Builder::new()
            .name("cocos2d-script".into())
            .stack_size(SCRIPT_STACK)
            .spawn(move || run_script(config, files, images, fonts, ticks, out))
            .map_err(|e| Error::Io(format!("cocos2d script thread: {e}")))?;
        self.session = Some(Session { to_script, from_script, thread: Some(thread) });
        Ok(true)
    }

    fn apply(&mut self, host: &mut dyn HostServices, out: Output) -> Result<()> {
        for l in out.log {
            self.note(l);
        }
        if let Some(ops) = out.layers {
            let mut ids = BTreeMap::new();
            for op in &ops {
                if let Some(id) = op["layer"]["id"].as_u64() {
                    ids.insert(id, op["layer"]["parent"].as_u64());
                }
            }
            let gone: BTreeSet<u64> = self.layers.keys().filter(|id| !ids.contains_key(id)).copied().collect();
            let under_gone = |mut id: u64| {
                while let Some(Some(p)) = self.layers.get(&id) {
                    if gone.contains(p) {
                        return true;
                    }
                    id = *p;
                }
                false
            };
            let mut layers: Vec<J> = gone.iter().filter(|id| !under_gone(**id)).map(|id| json!({"op": "remove", "id": id})).collect();
            layers.extend(ops);
            self.layers = ids;
            if let Some(path) = std::env::var_os("CRYSIRROR_COCOS2D_DUMP_FRAME") {
                let _ = std::fs::write(path, serde_json::to_vec_pretty(&layers).unwrap_or_default());
            }
            host.submit_engine(self.client, 1, json!({"layers": layers}).to_string().as_bytes())?;
        }
        for c in out.audio {
            if let Err(e) = self.audio(host, c) {
                self.note(format!("audio: {e}"));
            }
        }
        if !out.saves.is_empty() {
            let storage = host.storage(self.client)?;
            for (name, bytes) in out.saves {
                let path = crate::files::save_path(&name).map_err(|e| Error::Io(e.to_string()))?;
                if let Err(e) = storage.write_atomic(&path, &bytes) {
                    self.note(format!("save {name}: {e}"));
                }
            }
        }
        self.publish.extend(out.publish);
        for (tex, image) in std::mem::take(&mut self.publish) {
            let r = host.publish_image_resource(self.client, 0x0c0c_0000 + tex as u32, image).map(|u| u.path.relative().to_owned()).map_err(|e| e.to_string());
            self.published.push((tex, r));
        }
        Ok(())
    }

    fn audio(&mut self, host: &mut dyn HostServices, c: audio::Command) -> Result<()> {
        match c {
            audio::Command::Play { channel, file, looping, gain, pan } => {
                let path = VfsPath::new(Mount::Asset, &file)?;
                let parameters = AudioParameters { gain, pan, looping, bus: if channel == audio::MUSIC { PcmBus::Music } else { PcmBus::Sfx }, ..AudioParameters::default() };
                let ticket = host.begin_audio(self.client, AudioRequest::PlayAsset { channel, source: AudioAsset { path, frame_limit: None }, intro: None, parameters })?;
                if let Some(old) = self.audio_tickets.insert(channel, ticket) {
                    host.release_audio(self.client, old)?;
                }
                self.playing.insert(channel);
            }
            audio::Command::Stop { channel } => {
                if let Some(t) = self.audio_tickets.remove(&channel) {
                    host.release_audio(self.client, t)?;
                }
                self.playing.remove(&channel);
                host.submit_audio(self.client, AudioRequest::Stop { channel, fade_ms: 0. })?;
            }
            audio::Command::Pause { channel, paused } => host.submit_audio(self.client, AudioRequest::Pause { channel, paused, fade_ms: 0. })?,
            audio::Command::Gain { channel, gain } => host.submit_audio(self.client, AudioRequest::SetGain { channel, gain, fade_ms: 0. })?,
        }
        Ok(())
    }

    fn finished(&mut self, host: &mut dyn HostServices) -> Vec<u32> {
        let mut out = Vec::new();
        for c in self.playing.clone() {
            if host.audio_playing(self.client, c).is_ok_and(|p| !p) && host.audio_info(self.client, c).is_ok_and(|i| i.is_none()) {
                self.playing.remove(&c);
                out.push(c);
            }
        }
        out
    }

    fn shutdown(&mut self) {
        if let Some(mut s) = self.session.take() {
            drop(s.to_script);
            while s.from_script.recv_timeout(Duration::from_millis(200)).is_ok() {}
            if let Some(t) = s.thread.take() {
                let _ = t.join();
            }
        }
    }
}

impl VmAdapter for Adapter {
    fn engine_id(&self) -> &'static str {
        ENGINE_ID
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn snapshot(&self) -> Result<Vec<u8>> {
        Err(Error::Unsupported("cocos2d runtime snapshot (games keep their own UserDefault/writable-path saves)"))
    }
    fn restore(&mut self, _: &[u8]) -> Result<()> {
        Err(Error::Unsupported("cocos2d runtime snapshot (games keep their own UserDefault/writable-path saves)"))
    }
    fn preparation_pending(&self) -> bool {
        self.session.is_none() && !self.halted
    }

    fn step(&mut self, host: &mut dyn HostServices, input: InputFrame, _budget: u32) -> Result<VmYield> {
        if self.halted {
            return Ok(VmYield::Halted);
        }
        if self.session.is_none() {
            self.start(host)?;
            return Ok(VmYield::BudgetExhausted);
        }
        if !self.awaiting {
            let finished = self.finished(host);
            let tick = Tick { now_ms: host.now_ms(), input, finished, published: std::mem::take(&mut self.published) };
            let s = self.session.as_ref().expect("session");
            if s.to_script.send(tick).is_err() {
                self.halted = true;
                return Err(Error::Io("the cocos2d script thread ended unexpectedly".into()));
            }
            self.awaiting = true;
        }
        let s = self.session.as_ref().expect("session");
        match s.from_script.recv_timeout(TICK_WAIT) {
            Ok(FromScript::Frame(out)) => {
                self.awaiting = false;
                self.apply(host, out)?;
                Ok(VmYield::BudgetExhausted)
            }
            Ok(FromScript::Exit(out, result)) => {
                self.apply(host, out)?;
                self.halted = true;
                self.shutdown();
                match result {
                    Ok(()) => Ok(VmYield::Halted),
                    Err(e) => {
                        self.note(e.clone());
                        Err(Error::Io(format!("cocos2d: {e}")))
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => Ok(VmYield::BudgetExhausted),
            Err(RecvTimeoutError::Disconnected) => {
                self.halted = true;
                Err(Error::Io("the cocos2d script thread ended unexpectedly".into()))
            }
        }
    }

    fn diagnostics(&self) -> Vec<u8> {
        json!({
            "binding": self.config.binding,
            "version": self.config.version,
            "running": self.session.is_some(),
            "log": self.log.iter().rev().take(64).collect::<Vec<_>>(),
        })
        .to_string()
        .into_bytes()
    }
}

impl Drop for Adapter {
    fn drop(&mut self) {
        self.shutdown();
    }
}
