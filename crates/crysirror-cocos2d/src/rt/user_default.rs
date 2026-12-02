// SPDX-License-Identifier: MPL-2.0
//! `UserDefault`: the XML key store (`UserDefault.xml`, root
//! `userDefaultRoot`) kept on the client's save mount. Values are stored
//! as text exactly as upstream writes them; reads parse on demand with the
//! upstream defaults. `flush` (and every setter, as on the XML platforms)
//! queues a write.
use super::Runtime;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct UserDefault {
    pub values: BTreeMap<String, String>,
    pub loaded: bool,
    pub dirty: bool,
}

pub const FILE: &str = "UserDefault.xml";

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl UserDefault {
    pub fn load(&mut self, bytes: Option<&[u8]>) {
        self.loaded = true;
        let Some(bytes) = bytes else { return };
        if let Ok(root) = crate::xml::parse(bytes) {
            for c in &root.children {
                self.values.insert(c.name.clone(), c.text.clone());
            }
        }
    }
    pub fn to_xml(&self) -> Vec<u8> {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<userDefaultRoot>");
        for (k, v) in &self.values {
            out.push_str(&format!("<{k}>{}</{k}>", escape(v)));
        }
        out.push_str("</userDefaultRoot>\n");
        out.into_bytes()
    }
}

impl Runtime {
    pub fn ud_get(&self, key: &str) -> Option<&str> {
        self.user_default.values.get(key).map(String::as_str)
    }
    pub fn ud_set(&mut self, key: &str, value: String) {
        if key.is_empty() || !key.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-' || c == '.') {
            self.warn_once(format!("UserDefault key {key:?} is not a valid XML element name"));
            return;
        }
        self.user_default.values.insert(key.to_owned(), value);
        self.user_default.dirty = true;
    }
    pub fn ud_bool(&self, key: &str, default: bool) -> bool {
        self.ud_get(key).map_or(default, |v| v == "true")
    }
    pub fn ud_int(&self, key: &str, default: i64) -> i64 {
        self.ud_get(key).map_or(default, |v| v.trim().parse::<f64>().map_or(0, |f| f as i64))
    }
    pub fn ud_float(&self, key: &str, default: f64) -> f64 {
        self.ud_get(key).map_or(default, |v| v.trim().parse().unwrap_or(0.))
    }
    pub fn ud_string(&self, key: &str, default: &str) -> String {
        self.ud_get(key).map_or_else(|| default.to_owned(), str::to_owned)
    }
    pub fn ud_flush(&mut self) {
        if self.user_default.dirty {
            self.user_default.dirty = false;
            self.out.saves.push((FILE.to_owned(), self.user_default.to_xml()));
        }
    }
}

/// The writable path on the save mount: each file under `writable/`, and
/// `writable.index` listing the files (`f <path>`) and the created
/// directories (`d <path>`) that exist, since the scoped save storage is
/// not listed. A removed file leaves the index.
pub const WRITABLE_INDEX: &str = "writable.index";

impl Runtime {
    pub fn writable_put(&mut self, rel: &str, data: Vec<u8>) {
        self.writable.insert(rel.to_owned(), data.clone());
        self.out.saves.push((format!("writable/{rel}"), data));
        self.writable_index();
    }

    pub fn writable_remove(&mut self, rel: &str) -> bool {
        let removed = self.writable.remove(rel).is_some() || self.writable_dirs.remove(rel);
        if removed {
            self.writable_index();
        }
        removed
    }

    pub fn writable_index(&mut self) {
        let mut text = String::new();
        for d in &self.writable_dirs {
            text.push_str(&format!("d {d}\n"));
        }
        for f in self.writable.keys() {
            text.push_str(&format!("f {f}\n"));
        }
        self.out.saves.push((WRITABLE_INDEX.to_owned(), text.into_bytes()));
    }

    /// Restores the writable path from the save mount at start.
    pub fn writable_load(&mut self, read: &dyn Fn(&str) -> Option<Vec<u8>>) {
        let Some(index) = read(WRITABLE_INDEX) else { return };
        for line in String::from_utf8_lossy(&index).lines() {
            match line.split_once(' ') {
                Some(("d", d)) => {
                    self.writable_dirs.insert(d.to_owned());
                }
                Some(("f", f)) => {
                    if let Some(data) = read(&format!("writable/{f}")) {
                        self.writable.insert(f.to_owned(), data);
                    }
                }
                _ => {}
            }
        }
    }
}

/// JSB `sys.localStorage` (`localStorageInit` on `jsb.sqlite`): string
/// pairs, kept on the save mount as `localStorage.json`.
pub const LOCAL_STORAGE: &str = "localStorage.json";

impl Runtime {
    pub fn local_storage_load(&mut self, bytes: Option<&[u8]>) {
        self.local_storage = bytes.and_then(|b| serde_json::from_slice(b).ok()).unwrap_or_default();
    }

    pub fn local_storage_set(&mut self, key: Option<(&str, &str)>, remove: Option<&str>) {
        match (key, remove) {
            (Some((k, v)), _) => {
                self.local_storage.insert(k.to_owned(), v.to_owned());
            }
            (None, Some(k)) => {
                self.local_storage.remove(k);
            }
            (None, None) => self.local_storage.clear(),
        }
        let bytes = serde_json::to_vec(&self.local_storage).unwrap_or_default();
        self.out.saves.push((LOCAL_STORAGE.to_owned(), bytes));
    }
}
