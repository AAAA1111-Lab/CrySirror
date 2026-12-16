// SPDX-License-Identifier: MPL-2.0
//! Look ahead in an already enumerated, immutable install directory. Jobs never
//! enter the VM. A failed, late or obsolete prediction takes the normal I/O path.
use super::*;
use crate::msgpack::{Reader, Value as Wire};
use crysirror_dotnet::clr::runtime::io::host_fs::HostReader;
use std::io;
use std::{
    collections::HashMap,
    sync::{
        Mutex, OnceLock,
        mpsc::{self, Receiver},
    },
};

const AHEAD: usize = 4;
const MAX_FILE: usize = 1024 * 1024;
const MAX_WIRE: usize = 64 * 1024;
const MAX_ENTRIES: usize = 32768;
const MAX_NAMES: usize = 4 * 1024 * 1024;

struct Document {
    bytes: Arc<[u8]>,
    range: std::ops::Range<usize>,
    value: Wire,
}
struct Prepared {
    bytes: Arc<[u8]>,
    docs: Vec<Document>,
}
struct Memory(Arc<[u8]>);
impl HostReader for Memory {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&self, offset: u64, out: &mut [u8]) -> io::Result<usize> {
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        let Some(src) = self.0.get(start..) else {
            return Ok(0);
        };
        let n = src.len().min(out.len());
        out[..n].copy_from_slice(&src[..n]);
        Ok(n)
    }
}

fn length(b: &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize)
}

// BlockHeader containers can follow a PNG, strings or other binary metadata.
// This is a speculative index only. Never interpret guest types or extension
// payloads here. Bound total accepted input and preserve normal decoder errors.
fn documents(bytes: &Arc<[u8]>) -> Vec<Document> {
    let mut out = Vec::new();
    let b = &bytes[..];
    let mut start = 0;
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        start = 8;
        loop {
            let Some(chunk) = b.get(start..).and_then(|s| s.get(..8)) else {
                return out;
            };
            let n = u32::from_be_bytes(chunk[..4].try_into().unwrap()) as usize;
            if n > b.len() - start {
                return out;
            }
            start += 12 + n;
            if &chunk[4..] == b"IEND" {
                break;
            }
        }
    }
    let Some(tail) = b.get(start..) else {
        return out;
    };
    let Some(rel) = tail[..tail.len().min(4096)]
        .windows(9)
        .position(|s| s == b"\x81\xa7lstInfo")
    else {
        return out;
    };
    let header = start + rel;
    if header < 4 {
        return out;
    }
    let Some(n) = length(&b[header - 4..]).filter(|&n| n <= 4096) else {
        return out;
    };
    let Some(raw) = b.get(header..header + n) else {
        return out;
    };
    let mut r = Reader::new(raw);
    let Ok(index) = r.value() else { return out };
    if r.at != raw.len() {
        return out;
    }
    let Some(Wire::Array(entries)) = index.get("lstInfo") else {
        return out;
    };
    if entries.len() > 64 {
        return out;
    }
    let base = header + n + 8;
    let Some(data) = b.get(base..) else {
        return out;
    };
    let total = u64::from_le_bytes(b[base - 8..base].try_into().unwrap());
    if total > data.len() as u64 {
        return out;
    }
    let mut budget = MAX_WIRE - n;
    for item in entries {
        let num = |k: &str| usize::try_from(item.get(k)?.as_i64()?).ok();
        let (Some(pos), Some(size)) = (num("pos"), num("size")) else {
            continue;
        };
        if size > budget || pos > total as usize || size > total as usize - pos {
            continue;
        }
        budget -= size;
        let mut at = base + pos;
        let end = at + size;
        let mut add = |a: usize, z: usize| {
            if z - a < 32 || out.len() >= 64 {
                return;
            }
            let mut reader = Reader::new(&b[a..z]);
            if let Ok(v @ (Wire::Array(_) | Wire::Map(_))) = reader.value()
                && reader.at == z - a
            {
                out.push(Document {
                    bytes: bytes.clone(),
                    range: a..z,
                    value: v,
                });
            }
        };
        // Some blocks concatenate length-prefixed records, others hold one
        // MessagePack object. Never scan within strings or compressed bytes.
        if let Some(n) = length(&b[at..end]).filter(|n| *n > 0 && *n <= size - 4) {
            let mut len = n;
            for _ in 0..64 {
                at += 4;
                add(at, at + len);
                at += len;
                let Some(next) = length(&b[at..end]).filter(|n| *n > 0 && *n <= end - at - 4)
                else {
                    break;
                };
                len = next;
            }
        } else {
            add(at, end)
        }
    }
    if out.len() < 64 {
        out.push(Document {
            bytes: bytes.clone(),
            range: header..header + n,
            value: index,
        });
    }
    out
}

#[derive(Default)]
struct Scan {
    directory: Option<String>,
    names: Vec<String>,
    index: HashMap<String, usize>,
    last: Option<usize>,
    pending: HashMap<usize, Receiver<Option<Prepared>>>,
    docs: Vec<Document>,
    submitted: u64,
    hits: u64,
    decoded: u64,
}
#[derive(Default)]
pub(crate) struct Pipeline {
    scan: Mutex<Scan>,
    in_flight: Arc<()>,
    pool: OnceLock<Option<rayon::ThreadPool>>,
}
fn trace() -> bool {
    static TRACE: OnceLock<bool> = OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("CRYSIRROR_UNITY_PREFETCH_REPORT").is_some())
}
impl Drop for Pipeline {
    fn drop(&mut self) {
        if trace()
            && let Ok(s) = self.scan.get_mut()
        {
            eprintln!(
                "Unity catalog submitted={} read_hits={} document_hits={}",
                s.submitted, s.hits, s.decoded
            );
        }
    }
}
impl Pipeline {
    // Reuse the directory actually being consumed. Other asset enumerations
    // can run between GetFiles and the first FileStream, even across scenes.
    fn select(scan: &mut Scan, fs: &host_fs::StorageFs, dir: &str) -> Option<()> {
        if scan.directory.as_deref() == Some(dir) {
            return Some(());
        }
        let lists = fs.2.lists.lock().ok()?;
        let names = lists.get(dir)?;
        if !(16..=MAX_ENTRIES).contains(&names.len()) {
            return None;
        }
        let mut used = 0;
        let mut paths = Vec::with_capacity(names.len());
        for name in names {
            if name.contains(['/', '\\', ':']) || matches!(name.as_str(), "" | "." | "..") {
                continue;
            }
            used += dir.len() + 1 + name.len();
            if used > MAX_NAMES {
                return None;
            }
            paths.push(if dir.is_empty() {
                name.clone()
            } else {
                format!("{dir}/{name}")
            });
        }
        drop(lists);
        paths.sort();
        scan.index = paths
            .iter()
            .enumerate()
            .map(|(i, p)| (p.clone(), i))
            .collect();
        scan.names = paths;
        scan.last = None;
        scan.pending.clear();
        scan.directory = Some(dir.to_owned());
        if trace() {
            eprintln!("Unity catalog selected entries={}", scan.names.len());
        }
        Some(())
    }

    pub(super) fn open(
        &self,
        fs: &host_fs::StorageFs,
        relative: &str,
    ) -> Option<Arc<dyn HostReader>> {
        let mut s = self.scan.lock().ok()?;
        static DISABLED: OnceLock<bool> = OnceLock::new();
        if cfg!(target_family = "wasm")
            || *DISABLED.get_or_init(|| {
                std::env::var_os("CRYSIRROR_UNITY_CATALOG_PREFETCH").is_some_and(|v| v == "0")
            })
        {
            return None;
        }
        let dir = relative.rsplit_once('/').map_or("", |(dir, _)| dir);
        Self::select(&mut s, fs, dir)?;
        let &i = s.index.get(relative)?;
        let last = s.last.replace(i)?;
        let direction = i as isize - last as isize;
        let ready = s
            .pending
            .remove(&i)
            .and_then(|rx| rx.try_recv().ok())
            .flatten();
        if direction.abs() == 1 {
            let pool = self
                .pool
                .get_or_init(|| {
                    rayon::ThreadPoolBuilder::new()
                        .num_threads(2)
                        .thread_name(|i| format!("unity-catalog-{i}"))
                        .build()
                        .ok()
                })
                .as_ref()?;
            s.pending.retain(|&j, _| {
                (1..=AHEAD as isize).contains(&((j as isize - i as isize) * direction))
            });
            for n in 1..=AHEAD {
                let Some(j) = i.checked_add_signed(direction * n as isize) else {
                    break;
                };
                let Some(name) = s.names.get(j) else { break };
                if s.pending.contains_key(&j) {
                    continue;
                }
                let Ok(path) = VfsPath::new(Mount::Asset, name) else {
                    continue;
                };
                let store = fs.0.clone();
                let (tx, rx) = mpsc::sync_channel(1);
                // Bound queued work even when the consumer jumps or outpaces I/O.
                if Arc::strong_count(&self.in_flight) > AHEAD {
                    break;
                }
                let ticket = self.in_flight.clone();
                s.pending.insert(j, rx);
                s.submitted += 1;
                pool.spawn_fifo(move || {
                    let load = || {
                        let reader = store.open_read(&path).ok()?;
                        let len = reader.len().ok()?;
                        if !(32..=MAX_FILE as u64).contains(&len) {
                            return None;
                        }
                        let bytes: Arc<[u8]> =
                            crysirror_resource::io::read_all_checked(reader.as_ref(), len, &|| {
                                Ok(())
                            })
                            .ok()?
                            .into();
                        let docs = documents(&bytes);
                        Some(Prepared { bytes, docs })
                    };
                    let _ = tx.send(load());
                    drop(ticket);
                });
            }
        }
        let ready = ready?;
        s.hits += 1;
        s.docs = ready.docs;
        if trace() && s.hits % 1024 == 1 {
            eprintln!(
                "Unity catalog submitted={} read_hits={} document_hits={}",
                s.submitted, s.hits, s.decoded
            );
        }
        Some(Arc::new(Memory(ready.bytes)))
    }
    pub(crate) fn take(&self, wire: &[u8]) -> Option<Wire> {
        if wire.len() < 32 || wire.len() > MAX_WIRE {
            return None;
        }
        let mut s = self.scan.lock().ok()?;
        let i = s
            .docs
            .iter()
            .position(|d| &d.bytes[d.range.clone()] == wire)?;
        s.decoded += 1;
        Some(s.docs.swap_remove(i).value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> (Arc<[u8]>, Vec<u8>) {
        let header = b"\x81\xa7lstInfo\x91\x82\xa3pos\x00\xa4size\x26";
        let mut bytes = (header.len() as u32).to_le_bytes().to_vec();
        bytes.extend(header);
        bytes.extend(38u64.to_le_bytes());
        let mut wire = vec![0x91, 0xc4, 31];
        wire.extend([7; 31]);
        bytes.extend(34u32.to_le_bytes());
        bytes.extend(&wire);
        (bytes.into(), wire)
    }
    #[test]
    fn speculative_parse_must_match_exact_bytes_and_only_moves_once() {
        let (b, mut wire) = sample();
        let pipeline = Pipeline::default();
        pipeline.scan.lock().unwrap().docs = documents(&b);
        wire[3] ^= 1;
        assert!(pipeline.take(&wire).is_none());
        wire[3] ^= 1;
        assert_eq!(
            pipeline.take(&wire),
            Some(crate::msgpack::decode(&wire).unwrap())
        );
        assert!(pipeline.take(&wire).is_none());
        for i in 0..b.len() {
            assert!(documents(&Arc::from(&b[..i])).is_empty());
        }
    }
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn ordered_reads_use_workers_and_respect_overlay() -> anyhow::Result<()> {
        use crysirror_core::state::ClientId;
        use crysirror_dotnet::clr::runtime::io::host_fs::HostFileSystem;
        let root = std::env::temp_dir().join(format!(
            "unity-scan-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let assets = root.join("assets");
        std::fs::create_dir_all(assets.join("UserData"))?;
        let (data, wire) = sample();
        for i in 0..24 {
            std::fs::write(assets.join(format!("UserData/{i:02}.bin")), &data)?;
        }
        let mut vfs = crysirror_runtime::vfs::DiskVfs::new(&assets, &root.join("state"))?;
        vfs.register(ClientId(1), "unity", "prefetch")?;
        let fs = host_fs::StorageFs(
            vfs.storage(ClientId(1))?,
            "test.exe".into(),
            Default::default(),
        );
        assert_eq!(HostFileSystem::list(&fs, "C:/game/UserData")?.len(), 24);
        let open = |i| fs.open_read(&format!("C:/game/UserData/{i:02}.bin"));
        // Listing a different large directory must not erase the first one.
        std::fs::create_dir_all(assets.join("Other"))?;
        for i in 0..20 {
            std::fs::write(assets.join(format!("Other/{i:02}.bin")), &data)?;
        }
        assert_eq!(HostFileSystem::list(&fs, "C:/game/Other")?.len(), 20);
        fs.open_read("C:/game/Other/00.bin")?;
        open(0)?;
        open(1)?;
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while Arc::strong_count(&fs.2.catalog.in_flight) > 1 {
            assert!(std::time::Instant::now() < limit);
            std::thread::yield_now();
        }
        let mut contents = vec![0; data.len()];
        let reader = open(2)?.unwrap();
        assert_eq!(reader.read_at(0, &mut contents)?, data.len());
        assert_eq!(contents, &*data);
        assert_eq!(reader.read_at(u64::MAX, &mut contents)?, 0);
        assert_eq!(
            fs.2.catalog.take(&wire),
            Some(crate::msgpack::decode(&wire)?)
        );
        fs.create_dir_all("C:/game/UserData")?;
        fs.write("C:/game/UserData/03.bin", &[13])?;
        assert_eq!(open(3)?.unwrap().read_at(0, &mut contents)?, 1);
        assert_eq!(contents[0], 13);
        drop(fs);
        std::fs::remove_dir_all(root)?;
        Ok(())
    }
}
