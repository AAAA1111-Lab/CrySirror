// SPDX-License-Identifier: MPL-2.0
//! The guest's `C:/game` namespace as the runtime's host file system: every
//! path-based System.IO call reads through the client's scoped storage (with
//! the installed UserData overlay) and writes only to its save/cache mounts.
use super::*;
use crysirror_dotnet::clr::runtime::io::host_fs::{HostEntry, HostFileSystem, HostReader};
use std::io;

pub(super) struct StorageFs(pub Arc<dyn ClientStorage>, pub String, pub EntryCache);

/// Only the install mount is immutable. The managed file bindings and other
/// client services also write to the save mount, independently of this object.
#[derive(Default)]
pub(super) struct EntryCache {
    pub(super) catalog: Arc<prefetch::Pipeline>,
    meta: std::sync::Mutex<std::collections::HashMap<String, Option<crysirror_core::service::StorageMetadata>>>,
    pub(super) lists: std::sync::Mutex<std::collections::HashMap<String, Vec<String>>>,
}

fn err(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

fn not_found(path: &str) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, path.to_owned())
}

fn denied(path: &str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, format!("install assets are read-only: {path}"))
}

impl Lookup for StorageFs {
    fn metadata(&self, mount: Mount, relative: &str) -> crysirror_core::Result<Option<crysirror_core::service::StorageMetadata>> {
        if mount != Mount::Asset {
            return self.0.metadata(mount, relative);
        }
        let key = relative;
        if let Some(m) = self.2.meta.lock().map_err(|_| crysirror_core::Error::Io("entry cache".into()))?.get(key) {
            return Ok(m.clone());
        }
        let m = self.0.metadata(mount, relative)?;
        self.2.meta.lock().map_err(|_| crysirror_core::Error::Io("entry cache".into()))?.insert(key.to_owned(), m.clone());
        Ok(m)
    }
    fn list(&self, mount: Mount, dir: &str) -> crysirror_core::Result<Vec<String>> {
        if mount != Mount::Asset {
            return self.0.list(mount, dir);
        }
        let key = dir;
        if let Some(names) = self.2.lists.lock().map_err(|_| crysirror_core::Error::Io("entry cache".into()))?.get(key) {
            return Ok(names.clone());
        }
        let names = self.0.list(mount, dir)?;
        self.2.lists.lock().map_err(|_| crysirror_core::Error::Io("entry cache".into()))?.insert(key.to_owned(), names.clone());
        Ok(names)
    }
}

impl StorageFs {
    fn located(&self, path: &str) -> io::Result<(Mount, String)> {
        scope_read(self, path).map_err(err)
    }
    fn entry(&self, mount: Mount, relative: &str) -> Option<crysirror_core::service::StorageMetadata> {
        Lookup::metadata(self, mount, relative).ok().flatten()
    }
    fn move_entry(&self, from: &str, to: &str, replace: bool) -> io::Result<()> {
        let (mount, relative) = self.located(from)?;
        let target = self.writable(to)?;
        if self.entry(mount, &relative).is_none() {
            return Err(not_found(from));
        }
        if mount == Mount::Asset || (mount == Mount::Save && installed_user_data(&relative)
            .is_some_and(|seed| self.entry(Mount::Asset, &seed).is_some())) {
            // A move must remove the source from the guest view. Removing only
            // its override would reveal the read-only installation entry again.
            return Err(denied(from));
        }
        let source = VfsPath::new(mount, &relative).map_err(err)?;
        if !replace {
            // A pristine install seed can be visible at the destination even
            // when no entry exists on the writable mount.
            if HostFileSystem::metadata(self, to).is_some() {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists, to.to_owned()));
            }
            self.0.rename_no_replace(&source, &target).map_err(err)
        } else {
            self.0.rename_replace(&source, &target).map_err(err)
        }
    }
    fn writable(&self, path: &str) -> io::Result<VfsPath> {
        let (mount, relative) = scope(path).map_err(err)?;
        if mount == Mount::Asset {
            return Err(denied(path));
        }
        VfsPath::new(mount, &relative).map_err(err)
    }
}

impl HostFileSystem for StorageFs {
    fn full_path(&self, path: &str) -> String {
        absolute(path).unwrap_or_else(|_| path.to_owned())
    }
    fn current_dir(&self) -> String {
        GAME.to_owned()
    }
    fn metadata(&self, path: &str) -> Option<HostEntry> {
        let (mount, relative) = self.located(path).ok()?;
        let m = self.entry(mount, &relative)?;
        let modified = m.modified_ms.and_then(|ms| {
            let base = std::time::UNIX_EPOCH;
            if ms >= 0 { base.checked_add(std::time::Duration::from_millis(ms as u64)) } else { base.checked_sub(std::time::Duration::from_millis(ms.unsigned_abs())) }
        });
        Some(HostEntry { is_dir: m.is_directory, len: m.size.unwrap_or(0), modified })
    }
    fn read(&self, path: &str) -> io::Result<Vec<u8>> {
        let (mount, relative) = self.located(path)?;
        let m = self.entry(mount, &relative).ok_or_else(|| not_found(path))?;
        let p = VfsPath::new(mount, &relative).map_err(err)?;
        match self.0.open_read(&p) {
            Ok(r) => crysirror_resource::io::read_all_checked(r.as_ref(), m.size.unwrap_or(0), &|| Ok(())).map_err(err),
            Err(_) => self.0.read(&p).map_err(err),
        }
    }
    fn open_read(&self, path: &str) -> io::Result<Option<Arc<dyn HostReader>>> {
        let (mount, relative) = self.located(path)?;
        let p = VfsPath::new(mount, &relative).map_err(err)?;
        if mount == Mount::Asset && let Some(reader) = self.2.catalog.open(self, p.relative()) {
            return Ok(Some(reader));
        }
        match self.0.open_read(&p) {
            Ok(r) => Ok(Some(Arc::new(Stream::new(r, mount == Mount::Asset)))),
            Err(_) => Ok(None),
        }
    }
    fn write(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let p = files::path(&*self.0, path, true).map_err(err)?;
        self.0.write_atomic_existing_parent(&p, data).map_err(err)
    }
    fn remove_file(&self, path: &str) -> io::Result<()> {
        let p = self.writable(path)?;
        match self.entry(p.mount(), p.relative()) {
            Some(m) if m.is_directory => Err(io::Error::new(io::ErrorKind::PermissionDenied, "path is a directory")),
            Some(_) => self.0.remove(&p).map_err(err),
            // Present only in the installed UserData seed: nothing to remove
            // from the isolated copy.
            None if HostFileSystem::metadata(self, path).is_some() => Ok(()),
            None => Err(not_found(path)),
        }
    }
    fn rename_no_replace(&self, from: &str, to: &str) -> io::Result<()> {
        self.move_entry(from, to, false)
    }
    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.move_entry(from, to, true)
    }
    fn create_dir_all(&self, path: &str) -> io::Result<()> {
        files::create(&*self.0, path).map(|_| ()).map_err(err)
    }
    fn remove_dir(&self, path: &str, recursive: bool) -> io::Result<()> {
        let p = self.writable(path)?;
        if !self.entry(p.mount(), p.relative()).is_some_and(|m| m.is_directory) {
            return Err(not_found(path));
        }
        if recursive {
            for name in self.0.list(p.mount(), p.relative()).map_err(err)? {
                let child = format!("{}/{name}", path.trim_end_matches('/'));
                let rel = format!("{}/{name}", p.relative());
                if self.entry(p.mount(), &rel).is_some_and(|m| m.is_directory) {
                    self.remove_dir(&child, true)?;
                } else {
                    self.0.remove(&VfsPath::new(p.mount(), &rel).map_err(err)?).map_err(err)?;
                }
            }
        } else if !self.0.list(p.mount(), p.relative()).map_err(err)?.is_empty() {
            return Err(io::Error::new(io::ErrorKind::DirectoryNotEmpty, path.to_owned()));
        }
        self.0.remove_directory(&p).map_err(err)
    }
    fn list(&self, path: &str) -> io::Result<Vec<(String, bool)>> {
        let (mount, relative) = scope(path).map_err(err)?;
        if HostFileSystem::metadata(self, path).is_none_or(|m| !m.is_dir) {
            return Err(not_found(path));
        }
        let names = list_merged(self, mount, &relative).map_err(err)?;
        let base = absolute(path).map_err(err)?;
        Ok(names
            .into_iter()
            .map(|n| {
                let is_dir = HostFileSystem::metadata(self, &format!("{base}/{n}")).is_some_and(|m| m.is_dir);
                (n, is_dir)
            })
            .collect())
    }
    fn special_folder(&self, folder: i32) -> Option<String> {
        // Per-user folders live in the writable save namespace.
        let name = match folder {
            0 | 16 => "Desktop",
            5 => "Documents",
            13 => "Music",
            14 => "Videos",
            39 => "Pictures",
            26 => "AppData/Roaming",
            28 => "AppData/Local",
            35 => "ProgramData",
            40 => "",
            36 => return Some("C:/Windows".into()),
            37 => return Some("C:/Windows/System32".into()),
            38 => return Some("C:/Program Files".into()),
            _ => return Some(String::new()),
        };
        Some(if name.is_empty() { "C:/save".into() } else { format!("C:/save/{name}") })
    }
    fn command_line(&self) -> Vec<String> {
        vec![format!("{GAME}/{}", self.1)]
    }
}

const STREAM_READ_AHEAD: usize = 16 * 1024;

#[derive(Default)]
struct ReadAhead {
    offset: u64,
    valid: usize,
    bytes: Vec<u8>,
}

struct Stream {
    source: Arc<dyn crysirror_core::service::AssetReader>,
    immutable: bool,
    ahead: std::sync::Mutex<ReadAhead>,
}
impl Stream {
    fn new(source: Arc<dyn crysirror_core::service::AssetReader>, immutable: bool) -> Self {
        Self { source, immutable, ahead: Default::default() }
    }
}
impl HostReader for Stream {
    fn len(&self) -> u64 {
        self.source.len().unwrap_or(0)
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> io::Result<usize> {
        // Preserve a single direct read for large transfers and mutable saves.
        if !self.immutable || out.len() >= STREAM_READ_AHEAD || out.is_empty() {
            return self.source.read_at(offset, out).map_err(err);
        }
        let mut a = self.ahead.lock().map_err(err)?;
        let hit = |a: &ReadAhead| {
            offset.checked_sub(a.offset).and_then(|delta| usize::try_from(delta).ok())
                .filter(|&delta| delta < a.valid && out.len() <= a.valid - delta)
        };
        if let Some(start) = hit(&a) {
            out.copy_from_slice(&a.bytes[start..start + out.len()]);
            return Ok(out.len());
        }
        a.valid = 0;
        a.bytes.resize(STREAM_READ_AHEAD, 0);
        let n = self.source.read_at(offset, &mut a.bytes).map_err(err)?;
        if n > a.bytes.len() {
            return Err(io::Error::other("reader exceeded read-ahead buffer"));
        }
        a.offset = offset;
        a.valid = n;
        let n = n.min(out.len());
        out[..n].copy_from_slice(&a.bytes[..n]);
        Ok(n)
    }
}

#[cfg(test)]
mod read_ahead_tests {
    use super::*;
    use crysirror_core::service::AssetReader;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Counted(AtomicUsize);
    impl AssetReader for Counted {
        fn len(&self) -> crysirror_core::Result<u64> { Ok(20000) }
        fn read_at(&self, offset: u64, dst: &mut [u8]) -> crysirror_core::Result<usize> {
            self.0.fetch_add(1, Ordering::Relaxed);
            let n = dst.len().min(20000u64.saturating_sub(offset) as usize);
            for (i, byte) in dst[..n].iter_mut().enumerate() { *byte = (offset + i as u64) as u8; }
            Ok(n)
        }
    }

    #[test]
    fn installed_stream_coalesces_small_reads_and_preserves_seek_eof_and_large_reads() -> io::Result<()> {
        let counted = Arc::new(Counted(AtomicUsize::new(0)));
        let stream = Stream::new(counted.clone(), true);
        for offset in 0..100 {
            let mut out = [0; 4];
            assert_eq!(stream.read_at(offset, &mut out)?, 4);
            assert_eq!(out, std::array::from_fn(|i| (offset as usize + i) as u8));
        }
        assert_eq!(counted.0.load(Ordering::Relaxed), 1);
        let mut tail = [0; 4];
        assert_eq!(stream.read_at(19998, &mut tail)?, 2);
        assert_eq!(tail[..2], [19998u16 as u8, 19999u16 as u8]);
        assert_eq!(stream.read_at(20000, &mut tail)?, 0);
        assert_eq!(stream.read_at(0, &mut [0; STREAM_READ_AHEAD])?, STREAM_READ_AHEAD);
        assert_eq!(counted.0.load(Ordering::Relaxed), 4);
        let writable = Stream::new(counted.clone(), false);
        writable.read_at(0, &mut tail)?;
        writable.read_at(1, &mut tail)?;
        assert_eq!(counted.0.load(Ordering::Relaxed), 6);
        Ok(())
    }
}
