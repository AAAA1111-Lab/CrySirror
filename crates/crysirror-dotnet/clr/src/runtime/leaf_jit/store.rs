// SPDX-License-Identifier: MPL-2.0
//! Disposable host-private code cache. Never use a guest mount or the game
//! directory. The trusted host supplies an absolute, private cache root.
use memmap2::{Mmap, MmapMut};
use object::{Object, ObjectSection, ObjectSymbol};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

const MAX_CODE: usize = 512;
const ABI: &[u8] = b"CrySirror/llvm-leaf/v1/arm64-apple-macos11/i32x4/O2";
type Hash = [u8; 32];

pub(super) struct Store {
    root: PathBuf,
    secret: Hash,
    compiler: Hash,
    available: Option<u64>,
}

fn compiler() -> Command {
    let mut cmd = Command::new("/usr/bin/clang");
    cmd.env_clear().current_dir("/").stderr(Stdio::null());
    cmd
}

fn private(path: &Path, directory: bool) -> io::Result<()> {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    let m = fs::symlink_metadata(path)?;
    // SAFETY: geteuid has no arguments and reads only process credentials.
    if m.uid() != unsafe { geteuid() }
        || m.mode() & 0o077 != 0
        || !(if directory {
            m.is_dir()
        } else {
            m.is_file() && m.nlink() == 1
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "non-private LLVM cache",
        ));
    }
    Ok(())
}

impl Store {
    pub(super) fn open(root: PathBuf) -> io::Result<Self> {
        // /usr/bin/clang can be a developer-tools installation shim.
        // Avoid prompting the user on machines without a selected toolchain.
        if !Command::new("/usr/bin/xcode-select")
            .arg("--print-path")
            .env_clear()
            .current_dir("/")
            .output()?
            .status
            .success()
        {
            return Err(io::Error::other("no active developer tools"));
        }
        let mut store = Self::private_cache(root)?;
        let version = compiler().arg("--version").output()?;
        if !version.status.success() || version.stdout.is_empty() {
            return Err(io::Error::other("clang unavailable"));
        }
        store.compiler = Sha256::digest(version.stdout).into();
        Ok(store)
    }

    pub(super) fn private_cache(root: PathBuf) -> io::Result<Self> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&root)?;
        private(&root, true)?;
        let path = root.join("host.key");
        let mut secret = [0; 32];
        match OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(mut file) => {
                File::open("/dev/urandom")?.read_exact(&mut secret)?;
                file.write_all(&secret)?;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                private(&path, false)?;
                File::open(&path)?.read_exact(&mut secret)?;
            }
            Err(e) => return Err(e),
        }
        Ok(Self {
            root,
            secret,
            compiler: [0; 32],
            available: None,
        })
    }

    fn module_path(&self, key: &Hash) -> PathBuf {
        self.root.join(format!(
            "arm-{:016x}.bin",
            u64::from_le_bytes(key[..8].try_into().unwrap())
        ))
    }
    pub(super) fn module(&self, key: &Hash, limit: usize) -> Option<Vec<u8>> {
        self.read(&self.module_path(key), key, limit)
    }
    pub(super) fn save_module(&mut self, key: &Hash, data: &[u8]) -> io::Result<()> {
        // Admission is per host cache. Do not evict files another domain uses.
        if self.available.is_none() {
            let mut left = 512u64 << 20;
            for entry in fs::read_dir(&self.root)? {
                let entry = entry?;
                if entry.file_name().to_string_lossy().starts_with("arm-") {
                    left = left.saturating_sub(entry.metadata()?.len());
                }
            }
            self.available = Some(left);
        }
        let size = data.len() as u64 + 64;
        let Some(remaining) = self.available.and_then(|a| a.checked_sub(size)) else {
            return Ok(());
        };
        self.publish(&self.module_path(key), key, data)?;
        self.available = Some(remaining);
        Ok(())
    }

    fn read(&self, path: &Path, key: &Hash, limit: usize) -> Option<Vec<u8>> {
        private(path, false).ok()?;
        let mut buf = Vec::new();
        File::open(path)
            .ok()?
            .take((limit + 65) as u64)
            .read_to_end(&mut buf)
            .ok()?;
        if buf.len() < 68 || buf.len() > limit + 64 || &buf[32..64] != key {
            return None;
        }
        // The content address is public. A separate host-only MAC authenticates
        // the key and the exact bytes that will enter the anonymous mapping.
        if blake3::keyed_hash(&self.secret, &buf[32..])
            != blake3::Hash::from_bytes(buf[..32].try_into().ok()?)
        {
            return None;
        }
        Some(buf.split_off(64))
    }

    fn publish(&self, path: &Path, key: &Hash, code: &[u8]) -> io::Result<()> {
        let mut suffix = [0; 8];
        File::open("/dev/urandom")?.read_exact(&mut suffix)?;
        let tmp = path.with_extension(format!("{:016x}.tmp", u64::from_le_bytes(suffix)));
        let mut f = OpenOptions::new()
            .mode(0o600)
            .create_new(true)
            .write(true)
            .open(&tmp)?;
        let mut mac = blake3::Hasher::new_keyed(&self.secret);
        mac.update(key);
        mac.update(code);
        let result = f
            .write_all(mac.finalize().as_bytes())
            .and_then(|_| f.write_all(key))
            .and_then(|_| f.write_all(code))
            .and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    // Keep each cache key independent of batch order, neighbours and size.
    pub(super) fn build(&self, requests: &[([u8; 32], &str)]) -> Vec<Option<(Entry, bool)>> {
        let mut results: Vec<_> = (0..requests.len()).map(|_| None).collect();
        let mut pending = Vec::new();
        let mut source = String::new();
        for (index, (origin, ir)) in requests.iter().enumerate() {
            let key: Hash = Sha256::new()
                .chain_update(ABI)
                .chain_update(self.compiler)
                .chain_update(origin)
                .chain_update(ir.as_bytes())
                .finalize()
                .into();
            // Four ways in the same 4,096-slot budget. Probe the old
            // direct-mapped location first. Do not overwrite neighbours
            // selected by a concurrent miss in this same compiler batch.
            let slot = u16::from_be_bytes([key[0], key[1]]) >> 4;
            let mut selected = None;
            for way in 0..4 {
                let path = self.root.join(format!("{:03x}.leaf", slot ^ way));
                if let Some(code) = self
                    .read(&path, &key, MAX_CODE)
                    .filter(|code| permitted_body(code))
                {
                    results[index] = Some((code, true));
                    break;
                }
                if selected.is_none()
                    && !path.exists()
                    && !pending.iter().any(|(_, _, p)| p == &path)
                {
                    selected = Some(path);
                }
            }
            if results[index].is_some() {
                continue;
            }
            let path = selected.unwrap_or_else(|| self.root.join(format!("{slot:03x}.leaf")));
            source.push_str(&ir.replacen("@leaf(", &format!("@leaf{}(", pending.len()), 1));
            pending.push((index, key, path));
        }
        if !pending.is_empty()
            && let Some(compiled) = compile(&source, pending.len())
        {
            for ((index, key, path), code) in pending.into_iter().zip(compiled) {
                let Some(code) = code else {
                    continue;
                };
                if !permitted_body(&code) {
                    continue;
                };
                if let Err(e) = self.publish(&path, &key, &code) {
                    eprintln!("CLR LLVM cache write failed: {e}");
                }
                results[index] = Some((code, false));
            }
        }
        executable_batch(results)
    }
}

fn compile(ir: &str, count: usize) -> Option<Vec<Option<Vec<u8>>>> {
    let mut child = compiler()
        .args([
            "-target",
            "arm64-apple-macos11",
            "-x",
            "ir",
            "-O2",
            "-c",
            "-o",
            "-",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let sent = child.stdin.take()?.write_all(ir.as_bytes());
    let output = child.wait_with_output().ok()?;
    sent.ok()?;
    if !output.status.success() {
        return None;
    }
    let file = object::File::parse(output.stdout.as_slice()).ok()?;
    let text = file.section_by_name("__text")?;
    if file.architecture() != object::Architecture::Aarch64
        || !file.is_little_endian()
        || text.size() > ((MAX_CODE + 16) * count) as u64
    {
        return None;
    }
    // LLVM may reorder or align symbols. No fall-through between leaves:
    // every slice must end at a real RET before the next symbol begins.
    let bytes = text.data().ok()?;
    let mut offsets = Vec::with_capacity(count);
    for i in 0..count {
        let symbol = file.symbol_by_name(&format!("_leaf{i}"))?;
        if symbol.section_index() != Some(text.index()) {
            return None;
        }
        let start = usize::try_from(symbol.address().checked_sub(text.address())?).ok()?;
        if !start.is_multiple_of(4) || start >= bytes.len() {
            return None;
        }
        offsets.push(start);
    }
    Some(
        offsets
            .iter()
            .map(|&start| {
                let end = offsets
                    .iter()
                    .copied()
                    .filter(|&off| off > start)
                    .min()
                    .unwrap_or(bytes.len());
                // A single literal-pool reference must not poison unrelated
                // functions in the same object. Never map relocated code.
                if text
                    .relocations()
                    .any(|(off, _)| (start..end).contains(&(off as usize)))
                {
                    return None;
                }
                let region = bytes.get(start..end)?;
                let last = region
                    .chunks_exact(4)
                    .position(|op| op == 0xd65f03c0u32.to_le_bytes())?;
                let size = (last + 1) * 4;
                (size <= MAX_CODE).then(|| region[..size].to_vec())
            })
            .collect(),
    )
}

// Defense in depth on both paths. Only scalar integer and FP arithmetic,
// caller-saved destinations, no SP changes, memory, calls or control flow.
fn permitted(w: u32) -> bool {
    let dst = w & 31;
    // AAPCS64 preserves d8-d15. Never write those registers. Scalar moves,
    // conversions, comparisons and arithmetic only (no FP control changes).
    let fp_dst = !(8..=15).contains(&dst);
    match w & 0xffff_fc00 {
        0x1e27_0000 | 0x1e22_c000 | 0x1e62_4000 | 0x1e21_4000 | 0x1e61_4000 => return fp_dst,
        0x1e26_0000 | 0x9e66_0000 => return dst <= 17,
        _ => {}
    }
    if matches!(
        w & 0xffa0_fc00,
        0x1e20_0800 | 0x1e20_1800 | 0x1e20_2800 | 0x1e20_3800
    ) || w & 0xffa0_1fe0 == 0x1e20_1000
        || w & 0xffa0_0c00 == 0x1e20_0c00
    {
        return fp_dst;
    }
    if w & 0xffa0_fc1f == 0x1e20_2000 || w & 0xffbf_fc1f == 0x1e20_2008 {
        return true;
    }
    if dst > 17 && dst != 31 {
        return false;
    }
    // CSEL family, CMP immediate and packing the path length in X0[63:32].
    if w & 0x3fe0_0800 == 0x1a80_0000
        || (w & 0x7f80_001f == 0x7100_001f && (w >> 5) & 31 != 31)
        || matches!(
            w & 0xff80_0000,
            0xd280_0000 | 0xf280_0000 | 0xb300_0000 | 0xd300_0000 | 0xaa00_0000 | 0xaa80_0000
        )
        || (w & 0xff80_0000 == 0xb200_0000 && dst != 31)
    {
        return true;
    }
    match w & 0x9f80_0000 {
        0x1100_0000 | 0x1200_0000 => dst != 31 && (w >> 5) & 31 != 31,
        0x1280_0000 | 0x1300_0000 | 0x1380_0000 => true,
        0x0a00_0000 | 0x0a80_0000 => true,
        0x0b00_0000 | 0x0b80_0000 => w & (1 << 21) == 0,
        0x1b00_0000 => w & 0x00e0_0000 == 0,
        _ => w & 0xffe0_f000 == 0x1ac0_2000,
    }
}

fn permitted_body(code: &[u8]) -> bool {
    let Some(body) = code.strip_suffix(&0xd65f03c0u32.to_le_bytes()) else {
        return false;
    };
    body.len().is_multiple_of(4)
        && code.len() <= MAX_CODE
        && body
            .chunks_exact(4)
            .all(|b| permitted(u32::from_le_bytes(b.try_into().unwrap())))
}

#[derive(Debug)]
pub(super) struct Entry {
    pub(super) page: Arc<Mmap>,
    offset: usize,
}

impl Entry {
    pub(super) fn as_ptr(&self) -> *const u8 {
        self.page.as_ptr().wrapping_add(self.offset)
    }
}

// The compiler queue bounds the batch. Every accepted function is position
// independent and ends in RET. Seal once and never patch an executable page.
fn executable_batch(rows: Vec<Option<(Vec<u8>, bool)>>) -> Vec<Option<(Entry, bool)>> {
    let rejected = || (0..rows.len()).map(|_| None).collect();
    let bytes: usize = rows.iter().flatten().map(|(code, _)| code.len()).sum();
    if bytes == 0 {
        return rejected();
    }
    // SAFETY: getpagesize takes no arguments and returns the host page size.
    let page_size = unsafe { super::getpagesize() } as usize;
    let Ok(mut writable) = MmapMut::map_anon(bytes.next_multiple_of(page_size)) else {
        return rejected();
    };
    let mut offset = 0;
    let mut entries = Vec::with_capacity(rows.len());
    for row in &rows {
        entries.push(row.as_ref().map(|(code, hit)| {
            let start = offset;
            offset += code.len();
            writable[start..offset].copy_from_slice(code);
            (start, *hit)
        }));
    }
    let Ok(page) = writable.make_exec() else {
        return rejected();
    };
    // SAFETY: the code occupies this exact prefix of the now immutable mapping.
    unsafe { super::sys_icache_invalidate(page.as_ptr().cast(), bytes) };
    let page = Arc::new(page);
    entries
        .into_iter()
        .map(|row| {
            row.map(|(offset, hit)| {
                (
                    Entry {
                        page: page.clone(),
                        offset,
                    },
                    hit,
                )
            })
        })
        .collect()
}
