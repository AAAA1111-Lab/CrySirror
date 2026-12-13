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

const MAX_CODE: usize = 512;
const ABI: &[u8] = b"CrySirror/llvm-leaf/v1/arm64-apple-macos11/i32x4/O2";
type Hash = [u8; 32];

pub(super) struct Store {
    root: PathBuf,
    secret: Hash,
    compiler: Hash,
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
        let version = compiler().arg("--version").output()?;
        if !version.status.success() || version.stdout.is_empty() {
            return Err(io::Error::other("clang unavailable"));
        }
        Ok(Self {
            root,
            secret,
            compiler: Sha256::digest(version.stdout).into(),
        })
    }

    fn read(&self, path: &Path, key: &Hash) -> Option<Vec<u8>> {
        private(path, false).ok()?;
        let mut buf = Vec::new();
        File::open(path)
            .ok()?
            .take((MAX_CODE + 65) as u64)
            .read_to_end(&mut buf)
            .ok()?;
        if buf.len() < 68 || buf.len() > MAX_CODE + 64 || &buf[32..64] != key {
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
        let payload = [key.as_slice(), code].concat();
        let result = f
            .write_all(blake3::keyed_hash(&self.secret, &payload).as_bytes())
            .and_then(|_| f.write_all(&payload))
            .and_then(|_| fs::rename(&tmp, path));
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }

    // Keep each cache key independent of batch order, neighbours and size.
    pub(super) fn build(&self, requests: &[([u8; 32], &str)]) -> Vec<Option<(Mmap, bool)>> {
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
                if let Some(map) = self.read(&path, &key).and_then(|code| executable(&code)) {
                    results[index] = Some((map, true));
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
                let Some(map) = executable(&code) else {
                    continue;
                };
                if let Err(e) = self.publish(&path, &key, &code) {
                    eprintln!("CLR LLVM cache write failed: {e}");
                }
                results[index] = Some((map, false));
            }
        }
        results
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
        || text.relocations().next().is_some()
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

// Defense in depth on both paths. Only W-register integer arithmetic,
// caller-saved destinations, no SP changes, memory, calls or control flow.
fn permitted(w: u32) -> bool {
    let dst = w & 31;
    if dst > 17 && dst != 31 {
        return false;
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

fn executable(code: &[u8]) -> Option<Mmap> {
    let body = code.strip_suffix(&0xd65f03c0u32.to_le_bytes())?;
    if !body.len().is_multiple_of(4)
        || code.len() > MAX_CODE
        || !body
            .chunks_exact(4)
            .all(|b| permitted(u32::from_le_bytes(b.try_into().unwrap())))
    {
        return None;
    }
    // SAFETY: getpagesize has no arguments. One private page per resident leaf.
    let mut writable = MmapMut::map_anon(unsafe { super::getpagesize() } as usize).ok()?;
    writable.get_mut(..code.len())?.copy_from_slice(code);
    let map = writable.make_exec().ok()?;
    // SAFETY: immutable RX mapping, the entire range has just been written.
    unsafe { super::sys_icache_invalidate(map.as_ptr().cast(), code.len()) };
    Some(map)
}
