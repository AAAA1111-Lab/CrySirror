//! Compilation-target facts and the boundary to services supplied by `std`.
//!
//! A target's address width, byte order and C ABI are properties of the target,
//! not of the machine running Cargo. A compiled backend is not a certification
//! that a particular deployment grants access to that service. This crate uses
//! `std`; freestanding targets need a separate host port, not a guessed OS.
use crate::{Error, Result};
use std::fmt;
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endianness {
    Little,
    Big,
}

impl Endianness {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Little => "little",
            Self::Big => "big",
        }
    }
}

/// Facts about the target for which this library was compiled. These do not
/// imply complete framework, engine, native ABI or platform compatibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostPlatform {
    pub target: &'static str,
    pub operating_system: &'static str,
    pub architecture: &'static str,
    pub pointer_bits: u32,
    pub endianness: Endianness,
    pub native_atomic_u64: bool,
    pub counter_uses_atomic_u64: bool,
    pub native_thread_backend: bool,
    pub blocking_wait_backend: bool,
    pub clock_backend: bool,
    pub filesystem_backend: bool,
    pub dynamic_library_backend: bool,
    pub integer_pinvoke_backend: bool,
}

impl HostPlatform {
    pub const fn current() -> Self {
        Self {
            target: env!("UNITY_CLR_RUST_TARGET"),
            operating_system: std::env::consts::OS,
            architecture: std::env::consts::ARCH,
            pointer_bits: usize::BITS,
            endianness: if cfg!(target_endian = "little") {
                Endianness::Little
            } else {
                Endianness::Big
            },
            native_atomic_u64: cfg!(target_has_atomic = "64"),
            counter_uses_atomic_u64: cfg!(all(
                target_has_atomic = "64",
                not(feature = "portable-atomic-fallback")
            )),
            native_thread_backend: supports_native_threads(),
            blocking_wait_backend: cfg!(unity_clr_std_threads),
            clock_backend: cfg!(unity_clr_std_clocks),
            filesystem_backend: cfg!(unity_clr_std_filesystem),
            dynamic_library_backend: supports_dynamic_libraries(),
            integer_pinvoke_backend: supports_integer_pinvoke(),
        }
    }

    /// Backend inventory only. No native libraries are loaded, no thread is
    /// started and no filesystem or clock is probed by this operation.
    pub fn to_json(self) -> String {
        format!(
            "{{\"schema_version\":1,\"target\":{},\"operating_system\":{},\"architecture\":{},\"pointer_bits\":{},\"endianness\":{},\"native_atomic_u64\":{},\"counter_uses_atomic_u64\":{},\"native_thread_backend\":{},\"blocking_wait_backend\":{},\"clock_backend\":{},\"filesystem_backend\":{},\"dynamic_library_backend\":{},\"integer_pinvoke_backend\":{},\"requires_rust_std\":true,\"execution_verified\":false,\"full_platform_compatibility\":false}}",
            json_string(self.target), json_string(self.operating_system),
            json_string(self.architecture), self.pointer_bits,
            json_string(self.endianness.as_str()), self.native_atomic_u64,
            self.counter_uses_atomic_u64, self.native_thread_backend,
            self.blocking_wait_backend, self.clock_backend,
            self.filesystem_backend, self.dynamic_library_backend,
            self.integer_pinvoke_backend,
        )
    }
}

impl fmt::Display for HostPlatform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Target: {} ({}-bit, {}-endian)",
            self.target,
            self.pointer_bits,
            self.endianness.as_str()
        )?;
        writeln!(
            f,
            "OS: {}; architecture: {}",
            self.operating_system, self.architecture
        )?;
        writeln!(f, "Compiled backends: native threads={}, blocking waits={}, clocks={}, filesystem={}, dynamic libraries={}, integer P/Invoke={}", self.native_thread_backend, self.blocking_wait_backend, self.clock_backend, self.filesystem_backend, self.dynamic_library_backend, self.integer_pinvoke_backend)?;
        write!(
            f,
            "Rust std is required. Backend inventory is not platform execution certification."
        )
    }
}

pub const fn supports_native_threads() -> bool {
    cfg!(all(unity_clr_std_threads, not(feature = "single-threaded")))
}

pub const fn supports_dynamic_libraries() -> bool {
    cfg!(any(unix, windows))
}

/// The existing scalar bridge passes integer register-class values only.
/// Other ABI families need their own verified call bridge; address width by
/// itself is insufficient to select one.
pub const fn supports_integer_pinvoke() -> bool {
    cfg!(all(
        target_pointer_width = "64",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        any(unix, windows)
    ))
}

fn unavailable(service: &str) -> Error {
    Error::Unsupported(format!(
        "{service} has no enabled host backend for {}; use a host implementation or a supported execution profile",
        env!("UNITY_CLR_RUST_TARGET")
    ))
}

pub(crate) fn require_native_threads() -> Result<()> {
    if supports_native_threads() {
        Ok(())
    } else {
        Err(unavailable("native managed threads"))
    }
}

pub(crate) fn require_blocking_waits() -> Result<()> {
    if cfg!(unity_clr_std_threads) {
        Ok(())
    } else {
        Err(unavailable("blocking waits"))
    }
}

pub(crate) fn require_filesystem() -> Result<()> {
    if cfg!(unity_clr_std_filesystem) {
        Ok(())
    } else {
        Err(unavailable("filesystem services"))
    }
}

pub(crate) fn instant_now() -> Result<Instant> {
    if cfg!(unity_clr_std_clocks) {
        Ok(Instant::now())
    } else {
        Err(unavailable("monotonic clock"))
    }
}

pub(crate) fn deadline_after(duration: Duration) -> Result<Instant> {
    instant_now()?
        .checked_add(duration)
        .ok_or_else(|| Error::ResourceLimit("host clock deadline overflow".into()))
}

pub(crate) fn remaining(deadline: Instant) -> Result<Duration> {
    Ok(deadline.saturating_duration_since(instant_now()?))
}

pub(crate) fn deadline_elapsed(deadline: Instant) -> Result<bool> {
    Ok(instant_now()? >= deadline)
}

pub(crate) fn system_time_now() -> Result<SystemTime> {
    if cfg!(unity_clr_std_clocks) {
        Ok(SystemTime::now())
    } else {
        Err(unavailable("wall clock"))
    }
}

fn json_string(value: &str) -> String {
    use fmt::Write;
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c <= '\u{1f}' => {
                write!(&mut out, "\\u{:04x}", c as u32).expect("String write");
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Private counters do not require a lock-free 64-bit atomic instruction.
/// Identity allocation never wraps; non-identity seeds explicitly may wrap.
pub(crate) struct Counter64 {
    #[cfg(all(target_has_atomic = "64", not(feature = "portable-atomic-fallback")))]
    value: std::sync::atomic::AtomicU64,
    #[cfg(any(not(target_has_atomic = "64"), feature = "portable-atomic-fallback"))]
    value: std::sync::Mutex<u64>,
}

impl Counter64 {
    pub(crate) const fn new(value: u64) -> Self {
        Self {
            #[cfg(all(target_has_atomic = "64", not(feature = "portable-atomic-fallback")))]
            value: std::sync::atomic::AtomicU64::new(value),
            #[cfg(any(not(target_has_atomic = "64"), feature = "portable-atomic-fallback"))]
            value: std::sync::Mutex::new(value),
        }
    }

    pub(crate) fn next(&self) -> Option<u64> {
        #[cfg(all(target_has_atomic = "64", not(feature = "portable-atomic-fallback")))]
        {
            use std::sync::atomic::Ordering;
            let mut current = self.value.load(Ordering::Relaxed);
            loop {
                let next = current.checked_add(1)?;
                match self.value.compare_exchange_weak(
                    current,
                    next,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(previous) => return Some(previous),
                    Err(observed) => current = observed,
                }
            }
        }
        #[cfg(any(not(target_has_atomic = "64"), feature = "portable-atomic-fallback"))]
        {
            let mut value = self.value.lock().unwrap_or_else(|e| e.into_inner());
            let previous = *value;
            *value = previous.checked_add(1)?;
            Some(previous)
        }
    }

    pub(crate) fn wrapping_add(&self, increment: u64) -> u64 {
        #[cfg(all(target_has_atomic = "64", not(feature = "portable-atomic-fallback")))]
        {
            self.value
                .fetch_add(increment, std::sync::atomic::Ordering::Relaxed)
        }
        #[cfg(any(not(target_has_atomic = "64"), feature = "portable-atomic-fallback"))]
        {
            let mut value = self.value.lock().unwrap_or_else(|e| e.into_inner());
            let previous = *value;
            *value = previous.wrapping_add(increment);
            previous
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_identity_exhaustion_never_wraps_or_reuses_ids() {
        let counter = Counter64::new(u64::MAX - 1);
        assert_eq!(counter.next(), Some(u64::MAX - 1));
        assert_eq!(counter.next(), None);
        assert_eq!(counter.next(), None);
        let seed = Counter64::new(u64::MAX);
        assert_eq!(seed.wrapping_add(2), u64::MAX);
        assert_eq!(seed.next(), Some(1));
    }

    #[test]
    #[cfg(unity_clr_std_threads)]
    fn platform_concurrent_domains_get_unique_counter_values() {
        let counter = Counter64::new(1);
        let mut values = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..4)
                .map(|_| {
                    scope.spawn(|| {
                        (0..256)
                            .map(|_| counter.next().unwrap())
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|worker| worker.join().unwrap())
                .collect::<Vec<_>>()
        });
        values.sort_unstable();
        assert_eq!(values, (1..=1024).collect::<Vec<_>>());
    }

    #[test]
    fn platform_facts_match_the_compiled_target() {
        let current = HostPlatform::current();
        assert_eq!(
            current.pointer_bits as usize,
            std::mem::size_of::<usize>() * 8
        );
        assert_eq!(
            current.endianness == Endianness::Little,
            1u16.to_ne_bytes() == [1, 0]
        );
        assert!(current.to_json().contains("\"execution_verified\":false"));
        assert_eq!(json_string("a\"\\\u{0000}\n"), "\"a\\\"\\\\\\u0000\\n\"");
    }
}
