// SPDX-License-Identifier: MPL-2.0
//! A UnityFS node and its .resS slices may outlive AssetBundle.Unload(false).
//! Keep offsets valid without pinning one OS file per retained archive.
use crysirror_core::{
    Error, Result,
    path::{Mount, VfsPath},
    service::{AssetReader, ClientStorage},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

// Independent lanes allow concurrent decompression and range reads, with a
// strict bound even during a miss. Each player owns its own capability root.
const LANES: usize = 16;
type Reader = Arc<dyn AssetReader>;
type Lane = Mutex<Option<(Arc<()>, Reader)>>;

pub(in crate::native) struct Sources {
    storage: Arc<dyn ClientStorage>,
    lanes: [Arc<Lane>; LANES],
    next: AtomicUsize,
}

struct Source {
    storage: Arc<dyn ClientStorage>,
    path: VfsPath,
    lane: Arc<Lane>,
    key: Arc<()>,
    len: u64,
    modified: Option<i64>,
}

fn modified(storage: &dyn ClientStorage, path: &VfsPath) -> Option<i64> {
    storage
        .metadata(Mount::Asset, path.relative())
        .ok()
        .flatten()?
        .modified_ms
}

impl Sources {
    pub(in crate::native) fn new(storage: Arc<dyn ClientStorage>) -> Self {
        Self {
            storage,
            lanes: std::array::from_fn(|_| Arc::default()),
            next: AtomicUsize::new(0),
        }
    }

    pub(in crate::native) fn open(&self, path: &VfsPath) -> Result<Reader> {
        if path.mount() != Mount::Asset {
            return Err(Error::Invalid("Unity source outside asset mount"));
        }
        let lane = self.lanes[self.next.fetch_add(1, Ordering::Relaxed) % LANES].clone();
        let mut slot = lane
            .lock()
            .map_err(|_| Error::Io("Unity asset lane poisoned".into()))?;
        // Release before open, including when the next archive is missing.
        *slot = None;
        let reader = self.storage.open_asset(path)?;
        let len = reader.len()?;
        let modified = modified(self.storage.as_ref(), path);
        let key = Arc::new(());
        *slot = Some((key.clone(), reader));
        drop(slot);
        Ok(Arc::new(Source {
            storage: self.storage.clone(),
            path: path.clone(),
            lane,
            key,
            len,
            modified,
        }))
    }
}

impl AssetReader for Source {
    fn len(&self) -> Result<u64> {
        Ok(self.len)
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<usize> {
        if offset >= self.len || out.is_empty() {
            return Ok(0);
        }
        let mut slot = self
            .lane
            .lock()
            .map_err(|_| Error::Io("Unity asset lane poisoned".into()))?;
        if !slot
            .as_ref()
            .is_some_and(|(key, _)| Arc::ptr_eq(key, &self.key))
        {
            *slot = None;
            let reader = self.storage.open_asset(&self.path)?;
            if reader.len()? != self.len
                || (self.modified.is_some()
                    && modified(self.storage.as_ref(), &self.path) != self.modified)
            {
                return Err(Error::Io(format!(
                    "Unity asset changed while loaded: {}",
                    self.path.relative()
                )));
            }
            *slot = Some((self.key.clone(), reader));
        }
        let count = (self.len - offset).min(out.len() as u64) as usize;
        slot.as_ref().unwrap().1.read_at(offset, &mut out[..count])
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.lane.lock()
            && slot
                .as_ref()
                .is_some_and(|(key, _)| Arc::ptr_eq(key, &self.key))
        {
            *slot = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::state::ClientId;

    #[test]
    fn retained_reads_survive_lane_reuse_and_reject_resized_files() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "crysirror-stream-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let assets = root.join("data");
        let qa = root.join("qa");
        std::fs::create_dir_all(&assets)?;
        std::fs::create_dir(&qa)?;
        let mut vfs = crysirror_runtime::vfs::DiskVfs::new(&assets, &qa)?;
        vfs.register(ClientId(1), "unity", "lanes")?;
        let sources = Sources::new(vfs.storage(ClientId(1))?);
        let mut readers = Vec::new();
        for n in 0..LANES * 8 {
            let name = format!("{n}.bin");
            std::fs::write(assets.join(&name), [99, n as u8, 77])?;
            readers.push(sources.open(&VfsPath::new(Mount::Asset, &name)?)?);
        }
        std::thread::scope(|scope| {
            for (group, chunk) in readers.chunks(LANES).enumerate() {
                scope.spawn(move || {
                    for (i, r) in chunk.iter().enumerate() {
                        let mut bytes = [0; 4];
                        assert_eq!(r.read_at(1, &mut bytes).unwrap(), 2);
                        assert_eq!(bytes[0] as usize, group * LANES + i);
                        assert_eq!(bytes[1], 77);
                        assert_eq!(r.read_at(3, &mut bytes).unwrap(), 0);
                    }
                });
            }
        });
        let mut bytes = [0; 1];
        readers[LANES].read_at(1, &mut bytes)?;
        std::fs::write(assets.join("0.bin"), [1, 2])?;
        assert!(readers[0].read_at(0, &mut bytes).is_err());
        assert_eq!(readers[LANES].read_at(1, &mut bytes)?, 1);
        assert_eq!(bytes, [LANES as u8]);
        drop(readers);
        assert!(sources.lanes.iter().all(|l| l.lock().unwrap().is_none()));
        drop(sources);
        drop(vfs);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
