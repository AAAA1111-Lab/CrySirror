// SPDX-License-Identifier: MPL-2.0
//! Host monotonic time, independent of engine, frame, and wall clocks.

use nix::time::{ClockId, clock_gettime};

/// Whole milliseconds since the host's monotonic-clock origin.
///
/// This origin is platform-specific, not the Unix epoch or engine startup.
pub fn host_monotonic_millis() -> Option<u64> {
    // On macOS this advances through sleep without time adjustments.
    let now = clock_gettime(ClockId::from_raw(nix::libc::CLOCK_MONOTONIC_RAW)).ok()?;
    let secs = u64::try_from(now.tv_sec()).ok()?;
    let nanos = u64::try_from(now.tv_nsec()).ok()?;
    secs.checked_mul(1_000)?.checked_add(nanos / 1_000_000)
}
