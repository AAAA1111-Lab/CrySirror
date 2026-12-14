// SPDX-License-Identifier: MPL-2.0
//! One bounded compiler queue per CLR domain. Only immutable method bodies and
//! fingerprints cross the worker boundary. The interpreter never waits for it.
use super::{lower, store::Store, *};
use sha2::{Digest, Sha256};
use std::sync::{
    OnceLock,
    atomic::AtomicBool,
    mpsc::{SyncSender, TrySendError, sync_channel},
};

type Hash = [u8; 32];
const HOT: u64 = 64;
const LIMIT: usize = 128;
const BATCH: usize = 32;
const CANDIDATES: usize = 8192;

#[derive(Debug)]
pub(in crate::runtime) struct Leaf {
    seen: AtomicU64,
    queued: AtomicBool,
    pub calls: AtomicU64,
    tx: SyncSender<Arc<Job>>,
    job: Arc<Job>,
}

#[derive(Debug)]
struct Job {
    origin: Hash,
    arity: usize,
    body: Arc<MethodBody>,
    result: OnceLock<Option<(Mmap, bool, u16, usize)>>,
}

impl Leaf {
    // Reading readiness here must not heat a cold method twice. Only
    // interpreter entry counts towards the compilation threshold.
    pub fn ready_steps(&self) -> Option<u16> {
        self.job.result.get()?.as_ref().map(|r| r.2)
    }

    pub fn steps(&self) -> Option<u16> {
        if let Some(result) = self.job.result.get() {
            return result.as_ref().map(|r| r.2);
        }
        if self.queued.load(Ordering::Relaxed) {
            return None;
        }
        let n = self.seen.fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_multiple_of(HOT)
            && !self.queued.swap(true, Ordering::Relaxed)
            && let Err(TrySendError::Full(_)) = self.tx.try_send(self.job.clone())
        {
            self.queued.store(false, Ordering::Relaxed);
        }
        None
    }

    pub fn run(&self, args: &[Value]) -> Option<(i32, usize)> {
        let (code, _, _, last_pc) = self.job.result.get()?.as_ref()?;
        if args.len() != self.job.arity {
            return None;
        }
        let mut a = [0; 4];
        for (dst, arg) in a.iter_mut().zip(args) {
            let Value::I32(x) = arg else {
                return None;
            };
            *dst = *x;
        }
        // SAFETY: Store accepts only authenticated host-compiled, reloc-free
        // integer leaves of this exact C ABI. The mapping lives through the call.
        let f: unsafe extern "C" fn(i32, i32, i32, i32) -> i32 =
            unsafe { std::mem::transmute(code.as_ptr()) };
        self.calls.fetch_add(1, Ordering::Relaxed);
        Some((unsafe { f(a[0], a[1], a[2], a[3]) }, *last_pc))
    }
}

pub(super) struct Tier {
    tx: SyncSender<Arc<Job>>,
    alive: Arc<AtomicBool>,
    modules: HashMap<usize, Hash>,
    native: Option<Hash>,
    origins: HashMap<u32, Hash>,
    leaves: Vec<Arc<Kernel>>,
}

impl Tier {
    pub fn open(game_host: bool) -> Option<Self> {
        // Only game domains opt in automatically. Never fall back to the
        // current directory, which may be a guest installation.
        let root = match std::env::var_os("CRYSIRROR_CLR_LLVM_CACHE") {
            Some(value) if value == "0" => return None,
            Some(value) => std::path::PathBuf::from(value),
            None if game_host => std::env::home_dir()?.join("Library/Caches/CrySirror/llvm-v1"),
            None => return None,
        };
        if !root.is_absolute() {
            return None;
        }
        let (tx, rx) = sync_channel::<Arc<Job>>(LIMIT);
        let alive = Arc::new(AtomicBool::new(true));
        let running = alive.clone();
        std::thread::Builder::new()
            .name("clr-llvm".into())
            .spawn(move || {
                let mut store = None;
                let mut available = LIMIT;
                while let Ok(first) = rx.recv() {
                    if !running.load(Ordering::Acquire) {
                        break;
                    }
                    let mut plans = Vec::new();
                    let mut job = Some(first);
                    while let Some(next) = job {
                        if let Some(plan) = lower::lower(next.arity, &next.body) {
                            plans.push((next, plan));
                        } else {
                            let _ = next.result.set(None);
                        }
                        if plans.len() >= BATCH.min(available) {
                            break;
                        }
                        job = rx.try_recv().ok();
                    }
                    if plans.is_empty() {
                        continue;
                    }
                    if store.is_none() {
                        match Store::open(root.clone()) {
                            Ok(s) => store = Some(s),
                            Err(e) => {
                                eprintln!("CLR LLVM disabled: {e}");
                                break;
                            }
                        }
                    }
                    let requests: Vec<_> = plans
                        .iter()
                        .map(|(job, plan)| {
                            let hash = Sha256::new()
                                .chain_update(job.origin)
                                .chain_update([job.arity as u8])
                                .chain_update(&job.body.code)
                                .finalize()
                                .into();
                            (hash, plan.ir.as_str())
                        })
                        .collect();
                    if !running.load(Ordering::Acquire) {
                        break;
                    }
                    let results = store.as_ref().unwrap().build(&requests);
                    for ((job, plan), result) in plans.into_iter().zip(results) {
                        available -= usize::from(result.is_some());
                        let _ = job
                            .result
                            .set(result.map(|(map, hit)| (map, hit, plan.count, plan.last_pc)));
                    }
                    if available == 0 {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            tx,
            alive,
            modules: Default::default(),
            native: None,
            origins: Default::default(),
            leaves: Vec::new(),
        })
    }

    pub fn assembly(&mut self, id: usize, image: &[u8]) {
        self.modules.insert(id, Sha256::digest(image).into());
    }

    pub fn native(&mut self, image: &[u8], metadata: &[u8]) {
        self.native = Some(
            Sha256::new()
                .chain_update(Sha256::digest(image))
                .chain_update(Sha256::digest(metadata))
                .finalize()
                .into(),
        );
    }

    pub fn origin(&mut self, handle: &MethodHandle, module: &str, token: u32, rva: u32) {
        if let Some(native) = self.native
            && handle.assembly == scalar_il::ASSEMBLY
        {
            self.origins.insert(
                handle.token,
                Sha256::new()
                    .chain_update(b"il2cpp")
                    .chain_update(native)
                    .chain_update(token.to_le_bytes())
                    .chain_update(rva.to_le_bytes())
                    .chain_update(module.as_bytes())
                    .finalize()
                    .into(),
            );
        }
    }

    pub fn prepare(
        &mut self,
        handle: &MethodHandle,
        sig: &MethodSig,
        body: &Arc<MethodBody>,
        boundaries: &HashSet<usize>,
    ) -> Option<Arc<Kernel>> {
        if self.leaves.len() >= CANDIDATES
            || !lower::eligible(sig, body, boundaries)
            || !handle.type_args.is_empty()
            || !handle.method_args.is_empty()
        {
            return None;
        }
        let origin = if handle.assembly == scalar_il::ASSEMBLY {
            *self.origins.get(&handle.token)?
        } else {
            Sha256::new()
                .chain_update(b"cil")
                .chain_update(self.modules.get(&handle.assembly)?)
                .chain_update(handle.token.to_le_bytes())
                .finalize()
                .into()
        };
        let k = Arc::new(Kernel::Llvm(Leaf {
            seen: AtomicU64::new(0),
            queued: AtomicBool::new(false),
            calls: AtomicU64::new(0),
            tx: self.tx.clone(),
            job: Arc::new(Job {
                origin,
                body: body.clone(),
                arity: sig.params.len(),
                result: OnceLock::new(),
            }),
        }));
        self.leaves.push(k.clone());
        Some(k)
    }
}

impl Tier {
    pub fn stats(&self) -> (usize, usize, usize, u64, usize) {
        let (mut compiled, mut hits, mut bytes, mut calls, mut rejected) = (0, 0, 0, 0, 0);
        for k in &self.leaves {
            if let Kernel::Llvm(l) = k.as_ref() {
                match l.job.result.get() {
                    Some(Some((map, hit, _, _))) => {
                        if *hit {
                            hits += 1;
                        } else {
                            compiled += 1;
                        }
                        bytes += map.len();
                        calls += l.calls.load(Ordering::Relaxed);
                    }
                    Some(None) => rejected += 1,
                    None => {}
                }
            }
        }
        (compiled, hits, bytes, calls, rejected)
    }
}

impl Drop for Tier {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        if std::env::var_os("CRYSIRROR_CLR_LLVM_REPORT").as_deref()
            != Some(std::ffi::OsStr::new("1"))
        {
            return;
        }
        let (compiled, hits, bytes, calls, rejected) = self.stats();
        eprintln!(
            "CLR LLVM: compiled={compiled} hits={hits} rejected={rejected} rx_bytes={bytes} calls={calls}"
        );
    }
}
