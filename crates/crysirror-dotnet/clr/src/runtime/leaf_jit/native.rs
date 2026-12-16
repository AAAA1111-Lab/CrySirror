// SPDX-License-Identifier: MPL-2.0
//! Native game domains on platforms without the Darwin LLVM optimizer.
//! The module is built from validated CIL into anonymous W^X memory. No
//! executable bytes are read from the game directory or an untrusted cache.
use super::*;
use memmap2::{Mmap, MmapMut};
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "baseline.rs"]
pub(super) mod baseline;

pub(super) struct Cache {
    baseline: baseline::Tier,
}

impl Cache {
    pub(super) fn from_env(game_host: bool) -> Option<Self> {
        baseline::Tier::open(game_host).map(|baseline| Self { baseline })
    }

    pub(super) fn assembly(&mut self, id: usize, image: &[u8], module: &Assembly) {
        self.baseline.assembly(id, image, module);
    }

    pub(super) fn retire(&mut self, retired: &HashSet<usize>) {
        self.baseline.retire(retired);
    }

    pub(super) fn native_tier(&mut self) -> Option<&mut baseline::Tier> {
        Some(&mut self.baseline)
    }
}
