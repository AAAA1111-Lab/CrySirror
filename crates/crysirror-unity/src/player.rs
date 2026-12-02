// SPDX-License-Identifier: MPL-2.0
//! Standalone player bootstrap. Build assets select scripts, assemblies and the first scene.
use crate::{
    SerializedFile, class_id, classes,
    managed_runtime::load_player_domain,
    player_bindings::{self, FrameTime, PlayerClock, PlayerIdentity},
    player_init::{self, Callback},
    player_scene::{SceneScripts, StartupScene},
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    Error,
    path::{Mount, VfsPath},
    service::{ClientStorage, HostServices, InputFrame},
    state::ClientId,
    vm::{VmAdapter, VmYield},
};
use crysirror_dotnet::clr::{MethodHandle, ResourceLimits, Runtime, RuntimeConfig, SharedRuntime};
use crysirror_il2cpp::LoadedModule;
use crysirror_tasks::{Cancellation, Task, TaskPool};
use serde::Deserialize;
use std::{collections::BTreeSet, sync::Arc};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Backend {
    Mono,
    Il2cpp,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    data_dir: String,
    backend: Backend,
    #[serde(default)]
    canvas: Option<[u32; 2]>,
}

struct Prepared {
    canvas: [u32; 2],
    domain: SharedRuntime,
    identity: PlayerIdentity,
    scene: StartupScene,
    build_scenes: Vec<String>,
    callbacks: Vec<Callback>,
}

enum Boot {
    Mono(Prepared),
    Il2cpp {
        module: LoadedModule,
        scene: StartupScene,
        callbacks: Vec<Callback>,
        build_scenes: Vec<String>,
        identity: PlayerIdentity,
        canvas: [u32; 2],
    },
}

fn filename(name: &str) -> String {
    if name.ends_with(".dll") {
        name.to_owned()
    } else {
        format!("{name}.dll")
    }
}

fn prepare(config: Config, storage: Arc<dyn ClientStorage>, cancel: Cancellation) -> Result<Boot> {
    let data_path = |name: &str| -> Result<VfsPath> {
        let relative = VfsPath::new(Mount::Asset, name)?;
        Ok(VfsPath::new(
            Mount::Asset,
            &format!("{}/{}", config.data_dir, relative.relative()),
        )?)
    };
    let open = |path: &VfsPath| {
        cancel.check()?;
        storage
            .open_asset(path)
            .with_context(|| format!("open {}", path.relative()))
    };
    let read = |path: &VfsPath, limit| {
        crysirror_resource::io::read_all_checked(open(path)?.as_ref(), limit, &|| cancel.check())
    };
    let serialized = |name: &str| {
        SerializedFile::open(open(&data_path(name)?)?)
            .with_context(|| format!("Unity asset {name}"))
    };
    let managers = serialized("globalgamemanagers")?;
    let build = managers
        .objects
        .iter()
        .find(|i| i.class_id == class_id::BUILD_SETTINGS)
        .context("Unity BuildSettings missing")?;
    let build_scenes = classes::build_levels(&managers.bytes(build)?)?;
    let scene_name = build_scenes
        .first()
        .context("empty Unity build scene list")?;
    let level = serialized("level0")?;
    ensure!(
        level.unity_version == managers.unity_version,
        "Unity build and scene versions differ"
    );
    let scene =
        StartupScene::read(&level, serialized).with_context(|| format!("load {scene_name}"))?;
    let mut callbacks = player_init::load(&managers, || {
        read(&data_path("RuntimeInitializeOnLoads.json")?, 4 << 20)
    })?;
    let shipped: BTreeSet<_> = player_init::assembly_names(&managers, || {
        read(&data_path("ScriptingAssemblies.json")?, 4 << 20)
    })?
    .into_iter()
    .collect();
    // Generated lists can retain editor callbacks from assemblies stripped from the player.
    callbacks.retain(|c| shipped.contains(&filename(&c.assembly)));
    let identity = PlayerIdentity::from_app_info(
        &managers.unity_version,
        &read(&data_path("app.info")?, 16 << 10)?,
    )?;
    let canvas = match config.canvas {
        Some(canvas) => canvas,
        None => crate::player_settings::screen_size(&managers)?.unwrap_or([1280, 720]),
    };
    if matches!(config.backend, Backend::Il2cpp) {
        let metadata = read(
            &data_path("il2cpp_data/Metadata/global-metadata.dat")?,
            256 << 20,
        )?;
        let image = read(&VfsPath::new(Mount::Asset, "GameAssembly.dll")?, 512 << 20)?;
        let mut module = LoadedModule::load(metadata, image)?;
        if crate::graphics_settings::supports(&managers) {
            let pipeline = crate::graphics_settings::active(&managers, serialized)?;
            module.set_render_pipeline(pipeline)?;
        }
        return Ok(Boot::Il2cpp {
            module,
            scene,
            callbacks,
            build_scenes,
            identity,
            canvas,
        });
    }
    let resources = crate::player_resources::prepare(&managers, serialized)?;
    let roots: BTreeSet<_> = callbacks
        .iter()
        .map(|c| filename(&c.assembly))
        .chain(scene.behaviours.iter().map(|b| filename(&b.assembly)))
        .chain(
            resources
                .assemblies()
                .map(filename)
                .filter(|name| shipped.contains(name)),
        )
        .collect();
    let mut limits = ResourceLimits::default();
    limits.max_loaded_assemblies = Some(1024);
    limits.max_metadata_bytes = Some(512 << 20);
    limits.heap.max_live_payload_bytes = Some(512 << 20);
    limits.max_native_buffer_bytes = Some(128 << 20);
    limits.max_native_allocation_bytes = Some(64 << 20);
    limits.max_guest_threads = Some(32);
    limits.max_queued_pool_work = Some(256);
    limits.heap.max_array_elements = Some(16 << 20);
    let (mut vm, _) = load_player_domain(
        &data_path("Managed")?,
        "Assembly-CSharp.dll",
        &roots.into_iter().collect::<Vec<_>>(),
        RuntimeConfig {
            max_steps: Some(2_000_000),
            ..Default::default()
        },
        limits,
        open,
    )?;
    crate::player_paths::install(&mut vm, &config.data_dir);
    crate::player_resources::install(&mut vm, resources);
    Ok(Boot::Mono(Prepared {
        canvas,
        domain: vm.into_shared(),
        identity,
        scene,
        build_scenes,
        callbacks,
    }))
}

fn full_type(c: &Callback) -> String {
    if c.namespace.is_empty() {
        c.class.clone()
    } else {
        format!("{}.{}", c.namespace, c.class)
    }
}

fn initialize(vm: &mut Runtime, c: &Callback) -> Result<()> {
    let name = c.assembly.strip_suffix(".dll").unwrap_or(&c.assembly);
    let ty_name = full_type(c);
    let id = vm
        .assemblies()
        .find(|(_, a)| a.name == name)
        .map(|(id, _)| id)
        .with_context(|| format!("no such assembly {name}"))?;
    let ty = vm.find_type(id, &ty_name)?;
    let assembly = vm.assembly(id)?;
    let mut matches = assembly
        .type_def(ty.token)?
        .methods
        .iter()
        .map(|&token| assembly.method(token))
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|m| {
            m.name == c.method
                && !m.signature.has_this
                && m.signature.params.is_empty()
                && m.signature.generic_arity == 0
                && m.signature.return_type.is_void()
        });
    let method = matches
        .next()
        .context("initializer must be static void with zero arguments")?;
    ensure!(matches.next().is_none(), "ambiguous Unity initializer");
    vm.invoke(MethodHandle::new(id, method.token), &[])?;
    Ok(())
}

struct Live {
    native_module: Option<LoadedModule>,
    domain: SharedRuntime,
    scene_name: String,
    receiver_count: usize,
    startup_callbacks: usize,
    clock: PlayerClock,
    scripts: SceneScripts,
    started: u64,
    previous: u64,
    frame: i32,
}
impl Live {
    fn start(boot: Boot, now: u64) -> Result<Self> {
        let (p, aot_callbacks, native_module) = match boot {
            Boot::Mono(p) => (p, 0, None),
            Boot::Il2cpp {
                module: mut domain,
                scene,
                callbacks,
                build_scenes,
                identity,
                canvas,
            } => {
                let run = |domain: &mut LoadedModule, c: &Callback| {
                    domain
                        .initialize(&c.assembly, &c.namespace, &c.class, &c.method)
                        .with_context(|| {
                            format!(
                                "IL2CPP startup phase {} {}!{}::{}",
                                c.phase,
                                c.assembly,
                                full_type(c),
                                c.method
                            )
                        })
                };
                for c in callbacks.iter().filter(|c| c.phase != 0) {
                    run(&mut domain, c)?;
                }
                if let Some(behaviour) = scene.behaviours.first() {
                    bail!(
                        "IL2CPP scene {}: instance construction for {}!{} is unsupported",
                        build_scenes[0],
                        behaviour.assembly,
                        behaviour.class_name
                    );
                }
                for c in callbacks.iter().filter(|c| c.phase == 0) {
                    run(&mut domain, c)?;
                }
                (
                    Prepared {
                        domain: domain.shared_runtime(),
                        identity,
                        canvas,
                        scene,
                        build_scenes,
                        callbacks: vec![],
                    },
                    callbacks.len(),
                    Some(domain),
                )
            }
        };
        let mut vm = p.domain.lock()?;
        let scene_name = p.build_scenes[0].clone();
        player_bindings::install_screen(&mut vm, p.canvas)?;
        crate::burst::install(&mut vm);
        crate::scene_utility::install(&mut vm, p.build_scenes);
        let clock = player_bindings::install(&mut vm, p.identity);
        clock.publish(frame_time(0, 0, 0))?;
        let run = |vm: &mut Runtime, c: &Callback| {
            initialize(vm, c).with_context(|| {
                format!(
                    "Unity startup phase {} {}!{}::{}",
                    c.phase,
                    c.assembly,
                    full_type(c),
                    c.method
                )
            })
        };
        for c in p.callbacks.iter().filter(|c| c.phase != 0) {
            run(&mut vm, c)?;
        }
        let mut scripts =
            SceneScripts::instantiate(&mut vm, &p.scene).with_context(|| scene_name.clone())?;
        scripts.awake_and_enable(&mut vm)?;
        for c in p.callbacks.iter().filter(|c| c.phase == 0) {
            run(&mut vm, c)?;
        }
        drop(vm);
        Ok(Self {
            native_module,
            domain: p.domain,
            scene_name,
            receiver_count: p.scene.behaviours.len(),
            startup_callbacks: p.callbacks.len() + aot_callbacks,
            clock,
            scripts,
            started: now,
            previous: now,
            frame: 0,
        })
    }
    fn update(&mut self, now: u64) -> Result<String> {
        self.frame = self.frame.wrapping_add(1);
        self.clock.publish(frame_time(
            self.frame,
            now.saturating_sub(self.started),
            now.saturating_sub(self.previous),
        ))?;
        self.previous = now;
        let mut vm = self.domain.lock()?;
        self.scripts.start_and_update(&mut vm)?;
        Ok(vm.take_output())
    }
}
fn frame_time(frame_count: i32, elapsed_ms: u64, delta_ms: u64) -> FrameTime {
    let time = elapsed_ms as f64 / 1000.;
    let delta_time = delta_ms as f32 / 1000.;
    FrameTime {
        frame_count,
        time,
        delta_time,
        unscaled_time: time,
        unscaled_delta_time: delta_time,
        time_since_level_load: time,
        in_fixed_time_step: false,
    }
}

enum State {
    Dormant,
    Preparing(Task<Boot>),
    Prepared(Boot),
    Live(Live),
    Failed,
}
struct Player {
    client: ClientId,
    config: Config,
    pool: TaskPool,
    state: State,
}
impl Player {
    fn tick(&mut self, host: &mut dyn HostServices) -> Result<VmYield> {
        match &mut self.state {
            State::Dormant => {
                let storage = host.storage(self.client)?;
                let config = self.config.clone();
                self.state =
                    State::Preparing(self.pool.spawn(move |c| prepare(config, storage, c))?);
            }
            State::Preparing(task) => {
                if let Some(prepared) = task.poll_owner()? {
                    self.state = State::Prepared(prepared);
                }
            }
            State::Prepared(_) | State::Live(_) => {
                let now = host.now_ms();
                if matches!(self.state, State::Prepared(_)) {
                    let State::Prepared(p) = std::mem::replace(&mut self.state, State::Failed)
                    else {
                        unreachable!()
                    };
                    self.state = State::Live(Live::start(p, now)?);
                }
                if let State::Live(live) = &mut self.state {
                    let output = live.update(now)?;
                    for line in output.lines() {
                        host.append_log(self.client, line)?;
                    }
                }
            }
            State::Failed => bail!("Unity player startup failed"),
        }
        Ok(VmYield::BudgetExhausted)
    }
}
impl VmAdapter for Player {
    fn engine_id(&self) -> &'static str {
        "unity"
    }
    fn diagnostics(&self) -> Vec<u8> {
        let State::Live(live) = &self.state else {
            return Vec::new();
        };
        serde_json::to_vec(&serde_json::json!({
            "scene": live.scene_name, "scripts": live.receiver_count,
            "startup_callbacks": live.startup_callbacks, "frame": live.frame,
            "compiled_native_methods": live.native_module.as_ref().map(LoadedModule::compiled_count),
        }))
        .unwrap_or_default()
    }
    fn snapshot_schema(&self) -> u32 {
        1
    }
    fn preparation_pending(&self) -> bool {
        matches!(self.state, State::Dormant | State::Preparing(_))
    }
    fn step(
        &mut self,
        host: &mut dyn HostServices,
        _: InputFrame,
        _: u32,
    ) -> crysirror_core::Result<VmYield> {
        self.tick(host).map_err(|e| Error::Io(format!("{e:#}")))
    }
    fn snapshot(&self) -> crysirror_core::Result<Vec<u8>> {
        Err(Error::Unsupported("Unity player snapshots"))
    }
    fn restore(&mut self, _: &[u8]) -> crysirror_core::Result<()> {
        Err(Error::Unsupported("Unity player snapshots"))
    }
}
struct Factory;
impl crysirror_runtime::runtime::VmFactory for Factory {
    fn create(
        &self,
        client: ClientId,
        spec: &crysirror_runtime::model::ClientSpec,
    ) -> Result<Box<dyn VmAdapter>> {
        let config: Config = serde_json::from_value(spec.config.clone())?;
        ensure!(
            spec.program.is_empty(),
            "Unity player requires native build assets"
        );
        ensure!(
            VfsPath::new(Mount::Asset, &config.data_dir)?.relative() == config.data_dir,
            "invalid Unity player data directory"
        );
        Ok(Box::new(Player {
            client,
            config,
            pool: TaskPool::new("unity-boot", 1, 1)?,
            state: State::Dormant,
        }))
    }
}
pub fn register(registry: &mut crysirror_runtime::AdapterRegistry) -> Result<()> {
    registry.register("unity", Arc::new(Factory))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    #[ignore = "set UNITY_MONO_DATA to a Mono player's Data directory and UNITY_QA_STATE to a scratch directory"]
    fn installed_mono_bootstrap_through_three_updates() -> Result<()> {
        let data = PathBuf::from(std::env::var_os("UNITY_MONO_DATA").context("UNITY_MONO_DATA")?);
        let scratch = PathBuf::from(std::env::var_os("UNITY_QA_STATE").context("UNITY_QA_STATE")?);
        let mut vfs =
            crysirror_runtime::vfs::DiskVfs::new(data.parent().context("game root")?, &scratch)?;
        let client = ClientId(1);
        vfs.register(client, "unity", "bootstrap")?;
        let config = Config {
            data_dir: data
                .file_name()
                .and_then(|n| n.to_str())
                .context("data directory name")?
                .to_owned(),
            backend: Backend::Mono,
            canvas: None,
        };
        let boot = prepare(config, vfs.storage(client)?, Cancellation::default())?;
        let mut live = Live::start(boot, 0)?;
        let mut output = String::new();
        for now in [0, 16, 32] {
            output.push_str(&live.update(now)?);
        }
        assert_eq!(live.frame, 3);
        println!("{}\n{}", live.scene_name, output);
        Ok(())
    }
}
