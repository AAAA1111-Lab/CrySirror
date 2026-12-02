// SPDX-License-Identifier: MPL-2.0
//! `FileUtils` over the client's scoped asset storage.
//!
//! The game directory is indexed once (`Files::index`, on a worker). Names
//! resolve as `fullPathForFilename` does: an already-full path stands; then
//! every search path in order, each with every resolution directory
//! (`searchResolutionsOrder`, default `""`). Search paths are relative to
//! the resource root (`root`, `""` for 3.x project directories, `Resources`
//! for 2.x trees); `setSearchPaths` keeps the root as the last entry, as
//! upstream appends `_defaultResRootPath`.
use anyhow::{Context, Result, bail};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub struct Files {
    storage: Arc<dyn ClientStorage>,
    /// Every file under the game directory (relative, `/`-separated).
    files: BTreeSet<String>,
    dirs: BTreeSet<String>,
    pub root: String,
    pub search_paths: Vec<String>,
    pub resolutions: Vec<String>,
    /// `setFilenameLookupDictionary`.
    pub lookup: BTreeMap<String, String>,
    cache: BTreeMap<String, Option<String>>,
    /// Engine-supplied files behind the game's own (framework scripts).
    overlay: BTreeMap<String, std::sync::Arc<[u8]>>,
}

/// Collapses `.`/`..` and duplicate separators.
pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for p in path.split(['/', '\\']) {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(p),
        }
    }
    parts.join("/")
}

fn join(a: &str, b: &str) -> String {
    normalize(&format!("{a}/{b}"))
}

impl Files {
    /// An empty index over the same storage (a placeholder while a script
    /// runtime holds the real state).
    pub fn spare(&self) -> Self {
        Files {
            storage: self.storage.clone(),
            files: BTreeSet::new(),
            dirs: BTreeSet::new(),
            root: String::new(),
            search_paths: Vec::new(),
            resolutions: Vec::new(),
            lookup: BTreeMap::new(),
            cache: BTreeMap::new(),
            overlay: BTreeMap::new(),
        }
    }

    pub fn index(storage: Arc<dyn ClientStorage>, root: &str) -> Result<Self> {
        let mut files = BTreeSet::new();
        let mut dirs = BTreeSet::new();
        let mut stack = vec![String::new()];
        while let Some(dir) = stack.pop() {
            for name in storage.list(Mount::Asset, &dir).map_err(|e| anyhow::anyhow!("{dir}: {e}"))? {
                let rel = if dir.is_empty() { name } else { format!("{dir}/{name}") };
                match storage.metadata(Mount::Asset, &rel).map_err(|e| anyhow::anyhow!("{rel}: {e}"))? {
                    Some(m) if m.is_directory => {
                        if rel.matches('/').count() < 24 {
                            dirs.insert(rel.clone());
                            stack.push(rel);
                        }
                    }
                    Some(_) => {
                        if files.len() >= 200_000 {
                            bail!("cocos2d resource entries exceed 200000");
                        }
                        files.insert(rel);
                    }
                    None => {}
                }
            }
        }
        let root = normalize(root);
        Ok(Self {
            storage,
            files,
            dirs,
            search_paths: vec![root.clone()],
            root,
            resolutions: vec![String::new()],
            lookup: BTreeMap::new(),
            cache: BTreeMap::new(),
            overlay: BTreeMap::new(),
        })
    }

    pub fn storage(&self) -> &Arc<dyn ClientStorage> {
        &self.storage
    }

    fn rooted(&self, path: &str) -> String {
        if path.starts_with('/') { normalize(path) } else { join(&self.root, path) }
    }

    pub fn add_search_path(&mut self, path: &str, front: bool) {
        let p = self.rooted(path);
        if self.search_paths.contains(&p) {
            return;
        }
        if front { self.search_paths.insert(0, p) } else { self.search_paths.push(p) }
        self.cache.clear();
    }

    pub fn set_search_paths(&mut self, paths: &[String]) {
        let mut out = Vec::new();
        for p in paths {
            let p = self.rooted(p);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        if !out.contains(&self.root) {
            out.push(self.root.clone());
        }
        self.search_paths = out;
        self.cache.clear();
    }

    /// The search paths as scripts see them (upstream returns full paths
    /// ending in `/`).
    pub fn script_search_paths(&self) -> Vec<String> {
        self.search_paths.iter().map(|p| if p.is_empty() { String::new() } else { format!("{p}/") }).collect()
    }

    pub fn set_resolutions(&mut self, order: &[String]) {
        self.resolutions = order.iter().map(|r| normalize(r)).collect();
        if !self.resolutions.iter().any(String::is_empty) {
            self.resolutions.push(String::new());
        }
        self.cache.clear();
    }

    pub fn is_file(&self, rel: &str) -> bool {
        self.files.contains(rel) || self.overlay.contains_key(rel)
    }

    /// Adds engine files under `prefix` where the game has none.
    pub fn add_overlay(&mut self, prefix: &str, entries: Vec<(String, std::sync::Arc<[u8]>)>) {
        for (path, bytes) in entries {
            let rel = join(prefix, &path);
            if !self.files.contains(&rel) {
                self.overlay.insert(rel, bytes);
            }
        }
        self.cache.clear();
    }
    pub fn is_dir(&self, rel: &str) -> bool {
        rel.is_empty() || self.dirs.contains(rel)
    }

    /// Names directly inside the game directory `rel` ("" is the root).
    pub fn children(&self, rel: &str) -> Vec<String> {
        let prefix = if rel.is_empty() { String::new() } else { format!("{rel}/") };
        let mut out: Vec<String> = self.files.iter().chain(self.overlay.keys()).chain(self.dirs.iter())
            .filter_map(|p| p.strip_prefix(&prefix).filter(|n| !n.is_empty() && !n.contains('/')).map(str::to_owned))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// `fullPathForFilename`: the game-relative file, or `None`.
    pub fn resolve(&mut self, name: &str) -> Option<String> {
        if name.is_empty() {
            return None;
        }
        if let Some(hit) = self.cache.get(name) {
            return hit.clone();
        }
        let file = self.lookup.get(name).cloned().unwrap_or_else(|| name.to_owned());
        let found = if file.starts_with('/') {
            Some(normalize(&file)).filter(|f| self.is_file(f))
        } else {
            self.search_paths.iter().find_map(|sp| {
                self.resolutions.iter().find_map(|res| {
                    let p = join(&join(sp, res), &file);
                    self.is_file(&p).then_some(p)
                })
            })
        };
        self.cache.insert(name.to_owned(), found.clone());
        found
    }

    /// `fullPathForFilename` for directories (`isDirectoryExist`).
    pub fn resolve_dir(&self, name: &str) -> Option<String> {
        self.search_paths.iter().find_map(|sp| {
            let p = join(sp, name);
            self.is_dir(&p).then_some(p)
        })
    }

    pub fn read_rel(&self, rel: &str) -> Result<Vec<u8>> {
        if !self.files.contains(rel)
            && let Some(b) = self.overlay.get(rel)
        {
            return Ok(b.to_vec());
        }
        let path = VfsPath::new(Mount::Asset, rel).map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
        let reader = self.storage.open_asset(&path).map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
        let len = reader.len().map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
        if len > 256 << 20 {
            bail!("{rel}: {len} bytes exceed the cocos2d file limit");
        }
        let mut out = vec![0; len as usize];
        let mut at = 0;
        while at < out.len() {
            let n = reader.read_at(at as u64, &mut out[at..]).map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
            if n == 0 {
                break;
            }
            at += n;
        }
        out.truncate(at);
        Ok(out)
    }

    /// `getDataFromFile` of a script-supplied name.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>> {
        let rel = self.resolve(name).with_context(|| format!("cocos2d file not found: {name}"))?;
        self.read_rel(&rel)
    }

    /// Files whose game-relative path starts with `prefix`.
    pub fn under<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a String> + 'a {
        self.files.range(prefix.to_owned()..).take_while(move |f| f.starts_with(prefix))
    }
}

/// Saved state (`UserDefault.xml`, writable path files) on the save mount.
pub fn save_path(name: &str) -> Result<VfsPath> {
    VfsPath::new(Mount::Save, &format!("cocos2d/{}", normalize(name))).map_err(|e| anyhow::anyhow!("{name}: {e}"))
}
