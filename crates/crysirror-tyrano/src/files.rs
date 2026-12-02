// SPDX-License-Identifier: MPL-2.0
//! The game directory over the client's scoped asset storage.
//!
//! TyranoScript addresses files relative to its `index.html`
//! (`./data/fgimage/…`); a tag's `storage` names a file inside the folder
//! its kind uses (`bgimage`, `fgimage`, `image`, `bgm`, `sound`,
//! `scenario`, `video`, `others`), and a name starting with `../` or a
//! URL is used as given (`$.isHTTP`). The tree is indexed once on a
//! worker; lookups are exact, then case-insensitive (games built on
//! Windows refer to files with other cases).
use anyhow::{Result, bail};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub struct Files {
    storage: Arc<dyn ClientStorage>,
    /// Root of the project (the directory holding `data/` and `tyrano/`).
    pub root: String,
    files: BTreeSet<String>,
    lower: BTreeMap<String, String>,
}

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

pub fn is_http(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("data:") || l.starts_with("blob:")
}

impl Files {
    pub fn index(storage: Arc<dyn ClientStorage>, root: &str) -> Result<Self> {
        let mut files = BTreeSet::new();
        let mut stack = vec![root.trim_matches('/').to_string()];
        while let Some(dir) = stack.pop() {
            let names = match storage.list(Mount::Asset, &dir) {
                Ok(n) => n,
                Err(e) => bail!("{dir}: {e}"),
            };
            for name in names {
                let rel = if dir.is_empty() { name } else { format!("{dir}/{name}") };
                match storage.metadata(Mount::Asset, &rel).map_err(|e| anyhow::anyhow!("{rel}: {e}"))? {
                    Some(m) if m.is_directory => {
                        // The engine's own sources are not game data, and
                        // node_modules/.git trees are never read.
                        let base = rel.rsplit('/').next().unwrap_or("");
                        if rel.matches('/').count() < 16 && !matches!(base, ".git" | "node_modules") {
                            stack.push(rel);
                        }
                    }
                    Some(_) => {
                        files.insert(rel);
                    }
                    None => {}
                }
            }
        }
        let lower = files.iter().map(|f| (f.to_lowercase(), f.clone())).collect();
        Ok(Files { storage, root: root.trim_matches('/').to_string(), files, lower })
    }

    /// An index of nothing (tests).
    #[cfg(test)]
    pub fn empty() -> Self {
        struct None_;
        impl ClientStorage for None_ {
            fn read(&self, _: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
                Err(crysirror_core::Error::Unsupported("empty storage"))
            }
            fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> crysirror_core::Result<()> {
                Err(crysirror_core::Error::Unsupported("empty storage"))
            }
            fn remove(&self, _: &VfsPath) -> crysirror_core::Result<()> {
                Err(crysirror_core::Error::Unsupported("empty storage"))
            }
            fn list(&self, _: Mount, _: &str) -> crysirror_core::Result<Vec<String>> {
                Ok(Vec::new())
            }
        }
        Files { storage: Arc::new(None_), root: String::new(), files: BTreeSet::new(), lower: BTreeMap::new() }
    }

    pub fn storage(&self) -> &Arc<dyn ClientStorage> {
        &self.storage
    }

    /// The indexed path of `rel` (relative to the project root).
    pub fn resolve(&self, rel: &str) -> Option<String> {
        let full = normalize(&format!("{}/{}", self.root, rel));
        if self.files.contains(&full) {
            return Some(full);
        }
        self.lower.get(&full.to_lowercase()).cloned()
    }

    pub fn exists(&self, rel: &str) -> bool {
        self.resolve(rel).is_some()
    }

    pub fn read(&self, rel: &str) -> Result<Vec<u8>> {
        let Some(p) = self.resolve(rel) else { bail!("file not found: {rel}") };
        let path = VfsPath::new(Mount::Asset, &p).map_err(|e| anyhow::anyhow!("{p}: {e}"))?;
        self.storage.read(&path).map_err(|e| anyhow::anyhow!("{p}: {e}"))
    }

    pub fn read_text(&self, rel: &str) -> Result<String> {
        let b = self.read(rel)?;
        let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b);
        Ok(String::from_utf8_lossy(b).into_owned())
    }

    /// Files under a directory (relative to the project root).
    pub fn list(&self, dir: &str) -> Vec<String> {
        let prefix = normalize(&format!("{}/{}", self.root, dir)) + "/";
        let skip = if self.root.is_empty() { 0 } else { self.root.len() + 1 };
        self.files.iter().filter(|f| f.starts_with(&prefix)).map(|f| f[skip..].to_string()).collect()
    }

    /// `./data/<folder>/<storage>` unless the name is a URL or starts with
    /// `../` (then relative to `data/<folder>`, as the browser resolves it).
    pub fn data_path(folder: &str, storage: &str) -> String {
        let s = storage.trim();
        if let Some(rest) = s.strip_prefix("./") {
            return normalize(rest);
        }
        if folder.is_empty() {
            return normalize(&format!("data/{s}"));
        }
        normalize(&format!("data/{folder}/{s}"))
    }
}
