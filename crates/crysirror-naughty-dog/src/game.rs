// SPDX-License-Identifier: MPL-2.0
//! Native script boot and task start.
//!
//! Boot loads `startup.bin` and runs its `top-level` lambda, whose
//! `add-import-module`/`add-load-module` calls name the global modules in
//! order; each is then loaded from `dc1.psarc` (`NAME.bin`). Starting a
//! task subnode selects it in the task graph, loads the node's `ss-…`
//! module and starts a process for every spawner of the loaded level
//! packages that carries a `state-script` property (process name = the
//! spawner name).
use crate::dc::{Dc, TYPE_SCRIPT_LAMBDA, sid};
use crate::scene::SpawnerRecord;
use crate::ss::{Property, Runtime, World};
use crate::task::Graph;
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

/// Reads a module file (`NAME.bin`) of `dc1.psarc`.
pub trait ModuleSource {
    /// All module names (file stems).
    fn names(&self) -> Vec<String>;
    fn read(&self, name: &str) -> Result<Vec<u8>>;
}

pub struct Game {
    pub rt: Runtime,
    /// Module stem by `StringId`.
    names: HashMap<u32, String>,
    pub loaded: Vec<String>,
    /// UC3 `modules.bin`: the modules each module needs loaded first.
    modules: ModuleIndex,
}

pub const PROP_STATE_SCRIPT: u32 = sid("state-script");

/// UC3 `startup` record flag (`sid("debug")`) of debug-build modules.
const STARTUP_DEBUG: u32 = 0xa4dd_ded4;

impl Game {
    pub fn boot(source: &dyn ModuleSource, world: &mut dyn World) -> Result<Self> {
        let names: HashMap<u32, String> = source.names().into_iter().map(|n| (sid(&n), n)).collect();
        let modules = if names.contains_key(&sid("modules")) {
            ModuleIndex::read(&source.read("modules")?)?
        } else { ModuleIndex::default() };
        let mut game = Self { rt: Runtime::new(Dc::default()), names, loaded: Vec::new(), modules };
        game.load(source, world, "startup")?;
        if let Some(&top) = game.rt.dc.symbols.get(&sid("top-level")) {
            ensure!(game.rt.dc.mem.type_of(top)? == TYPE_SCRIPT_LAMBDA, "startup top-level type");
            game.rt.run_lambda(world, top, &[])?;
        } else {
            // UC3: `startup` is one list of 24-byte module records `{name,
            // 0, debug, ...}`; the build loads them in order and skips the
            // debug and test modules (`ss-test`, `test-tasks`, ...).
            let module = game.rt.dc.module(sid("startup")).context("startup module")?.clone();
            let &(_, list) = module.entries.first().context("startup has no module list")?;
            let (count, records) = (game.rt.dc.mem.u32(list)?, game.rt.dc.mem.u32(list + 4)?);
            ensure!(count < 4096, "startup module count");
            let mut names = Vec::new();
            for i in 0..count {
                let at = records + 24 * i;
                if game.rt.dc.mem.u32(at + 8)? == STARTUP_DEBUG {
                    continue;
                }
                let id = game.rt.dc.mem.u32(at)?;
                match game.names.get(&id) {
                    Some(n) => names.push(n.clone()),
                    None => game.rt.inner.errors.push(format!("startup module {id:#010x} is not installed")),
                }
            }
            for name in names {
                game.load(source, world, &name)?;
            }
        }
        game.load_requested(source, world)?;
        game.rt.inner.tasks = Graph::read(&game.rt.dc)?;
        if game.rt.dc.uc3 {
            // UC3 subnodes carry no status record; their +0x1c slot is zero
            // on disc. Give each one, in UC2's place, so task progression
            // (2 running, 3 complete) has somewhere to live.
            let subnodes: Vec<u32> = game.rt.inner.tasks.nodes.iter().flat_map(|n| n.subnodes.iter().map(|s| s.address)).collect();
            for address in subnodes {
                ensure!(game.rt.dc.mem.u32(address + 0x1c)? == 0, "UC3 task subnode +0x1c is in use");
                let record = game.rt.dc.mem.alloc(4)?;
                game.rt.dc.mem.write_u32(address + 0x1c, record)?;
            }
        }
        Ok(game)
    }

    /// Load modules requested by `add-load-module` since the last call.
    pub fn load_requested(&mut self, source: &dyn ModuleSource, world: &mut dyn World) -> Result<()> {
        while !self.rt.inner.module_requests.is_empty() {
            let requests = std::mem::take(&mut self.rt.inner.module_requests);
            for r in requests {
                match self.names.get(&r).cloned() {
                    Some(n) => self.load(source, world, &n)?,
                    None => self.rt.inner.errors.push(format!("module {r:#010x} is not installed")),
                }
            }
        }
        Ok(())
    }

    /// Load module `name` and run its `top-level` lambda when it defines a
    /// new one.
    pub fn load(&mut self, source: &dyn ModuleSource, world: &mut dyn World, name: &str) -> Result<()> {
        if self.loaded.iter().any(|n| n == name) {
            return Ok(());
        }
        // UC3 loads a module's (installed) requirements first: `tasks`
        // calls `task-play!` from `nd-script-funcs`. Compile-time define
        // modules have no binary and are skipped.
        let dependencies = self.modules.requires.remove(&sid(name)).unwrap_or_default();
        for dependency in dependencies {
            if let Some(n) = self.names.get(&dependency).cloned() {
                self.load(source, world, &n)?;
            }
        }
        // A back-edge may have loaded this module while resolving dependencies.
        if self.loaded.iter().any(|n| n == name) { return Ok(()); }
        let bytes = source.read(name)?;
        let module = self.rt.dc.load(sid(name), &bytes).with_context(|| format!("DC module {name}"))?.clone();
        self.loaded.push(name.to_owned());
        if name != "startup" {
            if let Some((_, top)) = module.entries.iter().find(|(n, _)| *n == sid("top-level")) {
                if self.rt.dc.mem.type_of(*top)? == TYPE_SCRIPT_LAMBDA {
                    self.rt.run_lambda(world, *top, &[])?;
                }
            }
        }
        Ok(())
    }

    /// Select a task subnode (by name) and return `(node, subnode)`.
    pub fn select(&mut self, subnode: &str) -> Result<(usize, usize)> {
        let at = self.rt.inner.tasks.find(sid(subnode)).with_context(|| format!("unknown task {subnode}"))?;
        self.rt.select_task(at)?;
        Ok(at)
    }

    /// The first subnode of the boot sequence: the first node in task order
    /// (`pre-game`), followed by `main-menu`.
    pub fn default_task(&self) -> Option<String> {
        let g = &self.rt.inner.tasks;
        let node = g.order.iter().find_map(|id| g.nodes.iter().position(|n| n.id == *id && !n.subnodes.is_empty()))?;
        Some(g.nodes[node].subnodes[g.first(node)?].name.clone())
    }

    /// The first subnode of the story: the node that follows the menu
    /// nodes (`pre-game`, `main-menu`, `online`) in task order.
    pub fn story_task_address(&self) -> Option<(usize, usize)> {
        let g = &self.rt.inner.tasks;
        let online = g.order.iter().position(|id| *id == sid("online"))?;
        let next = *g.order.get(online + 1)?;
        let node = g.nodes.iter().position(|n| n.id == next)?;
        Some((node, g.first(node)?))
    }

    /// Display name for clients that do not use task identity.
    pub fn story_task(&self) -> Option<String> {
        let (i, j) = self.story_task_address()?;
        Some(self.rt.inner.tasks.nodes[i].subnodes[j].name.clone())
    }

    /// Gameplay zones reference an exported value. Its owner can cover
    /// several levels, so the level name cannot identify this module.
    pub(crate) fn load_region_lighting(
        &mut self, source: &dyn ModuleSource, world: &mut dyn World, symbol: u32,
    ) -> Result<()> {
        if self.rt.dc.uc3 && !self.rt.dc.symbols.contains_key(&symbol)
            && let Some(owner) = self.modules.exports.get(&symbol)
            && self.modules.lighting.contains(owner)
            && let Some(name) = self.names.get(owner).cloned()
        {
            self.load(source, world, &name)?;
        }
        Ok(())
    }

    /// UC3 menu levels reference their per-level data by exported value,
    /// before any spawner starts. Require an unambiguous module owner.
    pub(crate) fn load_level_data(
        &mut self, source: &dyn ModuleSource, world: &mut dyn World,
        level: &str, symbols: &[String],
    ) -> Result<()> {
        let owner = sid(level);
        if self.rt.dc.uc3 && self.names.contains_key(&owner) && symbols.iter().any(|s|
            s.starts_with('*') && self.modules.exports.get(&sid(s)) == Some(&owner))
        {
            self.load(source, world, level)?;
        }
        Ok(())
    }

    /// The group string in a UC3 ParticleSpawner names an export of
    /// a particle data module, which may be absent from the level manifest.
    pub(crate) fn particle_owner(&self, group: &str) -> Option<u32> {
        self.modules.exports.get(&sid(group)).copied()
    }

    /// Load a level's installed `symbol` modules (UC3 `pakNN.txt`
    /// directives such as `ss-dead-body`); `*name*` symbols name values of
    /// loaded modules, not modules.
    pub fn load_symbols(&mut self, source: &dyn ModuleSource, world: &mut dyn World, symbols: &[String]) -> Result<()> {
        for name in symbols.iter().filter(|s| !s.starts_with('*')) {
            let id = sid(name);
            if self.names.contains_key(&id) {
                self.load(source, world, name)?;
            } else if !self.rt.dc.symbols.contains_key(&id)
                && let Some(owner) = self.modules.exports.get(&id).and_then(|id| self.names.get(id)).cloned()
            {
                self.load(source, world, &owner)?;
            }
        }
        self.load_requested(source, world)
    }

    /// Load the current node's script module and start the processes of
    /// `spawners`.
    pub fn start(&mut self, source: &dyn ModuleSource, world: &mut dyn World, spawners: &[SpawnerRecord]) -> Result<usize> {
        let (node, _) = self.rt.inner.task.context("no task selected")?;
        let module = self.rt.inner.tasks.nodes[node].ss_module.clone();
        if !module.is_empty() && self.names.contains_key(&sid(&module)) {
            self.load(source, world, &module)?;
        }
        self.load_requested(source, world)?;
        let mut started = 0;
        for s in spawners {
            let Some((_, Property::Str(script))) = s.properties.iter().find(|(k, _)| *k == PROP_STATE_SCRIPT) else { continue };
            let name = sid(&s.name);
            if self.rt.process_by_name(name).is_some() {
                continue;
            }
            let symbol = sid(script);
            if !self.rt.dc.symbols.contains_key(&symbol)
                && let Some(owner) = self.modules.exports.get(&symbol).and_then(|id| self.names.get(id)).cloned()
            {
                self.load(source, world, &owner)?;
                self.load_requested(source, world)?;
            }
            match self.rt.spawn(name, symbol, Some(name)) {
                Ok(_) => started += 1,
                Err(e) => self.rt.inner.errors.push(format!("{}: {e:#}", s.name)),
            }
        }
        Ok(started)
    }
}

/// UC2's `dc1.psarc` holds `NAME.bin` at its root; UC3's `bin.psarc`
/// nests them (`dc1/NAME.bin`, `dc1/ss-airport/NAME.bin`). Scripts name a
/// module by its base name either way.
impl ModuleSource for crysirror_resource::ArchiveMount {
    fn names(&self) -> Vec<String> {
        use crysirror_core::vfs::VfsProvider;
        self.list().unwrap_or_default().into_iter()
            .filter_map(|p| p.rsplit('/').next().and_then(|b| b.strip_suffix(".bin")).map(str::to_owned))
            .collect()
    }
    fn read(&self, name: &str) -> Result<Vec<u8>> {
        use crysirror_core::vfs::VfsProvider;
        let file = format!("{name}.bin");
        let path = if self.exists(&file) {
            file
        } else if self.exists(&format!("dc1/{file}")) {
            format!("dc1/{file}")
        } else {
            let nested = format!("/{file}");
            self.list()?.into_iter().find(|p| p.ends_with(&nested)).with_context(|| format!("DC module {name} is not installed"))?
        };
        Ok(crysirror_resource::read_all(self.open(&path)?.as_ref(), 32 << 20)?)
    }
}

/// UC3 `modules.bin`: one `{count, records}` root of 20-byte records
/// `{path, StringId, size, requires {count, ids}, exports {count, ids}}`.
#[derive(Default)]
struct ModuleIndex {
    lighting: std::collections::HashSet<u32>,
    requires: HashMap<u32, Vec<u32>>,
    exports: HashMap<u32, u32>,
}
impl ModuleIndex {
    fn read(bytes: &[u8]) -> Result<Self> {
        let mut dc = Dc::default();
        let module = dc.load(sid("modules"), bytes)?.clone();
        let &(_, root) = module.entries.first().context("modules.bin without a module list")?;
        let m = &dc.mem;
        let (count, records) = (m.u32(root)?, m.u32(root + 4)?);
        ensure!(count < 16384, "modules.bin record count");
        let ids = |list: u32| -> Result<Vec<u32>> {
            if list == 0 { return Ok(Vec::new()); }
            let (n, data) = (m.u32(list)?, m.u32(list + 4)?);
            ensure!(n < 4096, "modules.bin symbol count");
            (0..n).map(|k| m.u32(data + 4 * k)).collect()
        };
        // DC dependencies use the hash of the entire path. ModuleSource
        // exposes stems. Only shorten paths with a unique stem. A root
        // module such as menu retains priority over a nested namesake.
        let mut stems = HashMap::new();
        let mut paths = HashMap::new();
        for i in 0..count {
            let at = records + 20 * i;
            let path = m.cstr(m.u32(at)?)?;
            let key = m.u32(at + 4)?;
            ensure!(sid(&path) == key, "modules.bin path hash mismatch");
            let stem = sid(path.rsplit('/').next().unwrap_or_default());
            paths.insert(key, stem);
            *stems.entry(stem).or_insert(0usize) += 1;
        }
        let resolve = |id: u32| -> Option<u32> {
            let &stem = paths.get(&id)?;
            (stem == id || stems[&stem] == 1).then_some(stem)
        };
        let mut out = Self::default();
        let mut owners = HashMap::new();
        for i in 0..count {
            let at = records + 20 * i;
            let id = m.u32(at + 4)?;
            if let Some(stem) = resolve(id) {
                if m.cstr(m.u32(at)?)?.starts_with("render-settings/") {
                    out.lighting.insert(stem);
                }
                let deps = ids(m.u32(at + 12)?)?.into_iter()
                    .filter_map(|d| if paths.contains_key(&d) { resolve(d) } else { Some(d) })
                    .collect();
                out.requires.insert(stem, deps);
            }
            for symbol in ids(m.u32(at + 16)?)? {
                // Exports shared by several modules require explicit level
                // context. Never let archive order choose the owner.
                owners.entry(symbol).and_modify(|old| {
                    if *old != Some(id) { *old = None; }
                }).or_insert(Some(id));
            }
        }
        out.exports = owners.into_iter().filter_map(|(symbol, id)| Some((symbol, resolve(id?)?))).collect();
        Ok(out)
    }
}
