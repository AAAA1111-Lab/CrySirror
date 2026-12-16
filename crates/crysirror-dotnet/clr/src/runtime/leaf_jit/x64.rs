// SPDX-License-Identifier: MPL-2.0
//! System V and Windows x64. r12 = context, r13 = helper table.
//! Two pushes and 40 bytes of stack align every call and provide Win64
//! shadow space. Only the host-supplied validated entry can be jumped to.
use super::Plan;

#[cfg(not(target_os = "windows"))]
pub(super) const HEADER: [u32; 4] = [0x55415441, 0x28ec8348, 0x49fc8949, 0xe2fff589];
#[cfg(target_os = "windows")]
pub(super) const HEADER: [u32; 5] = [0x55415441, 0x28ec8348, 0x49cc8949, 0xff41d589, 0x909090e0];
// add rsp,40 / pop r13 / pop r12 / ret
pub(super) const EXIT: [u32; 3] = [0x28c48348, 0x5c415d41, 0x909090c3];

pub(super) fn size(_: usize, op: u16) -> usize {
    6 + 3 * usize::from(matches!(op, 0x2b..=0x44))
}

impl Plan {
    pub(super) fn templates(&self, mut put: impl FnMut(u32) -> bool) -> bool {
        if !HEADER.into_iter().all(&mut put) {
            return false;
        }
        for m in &self.methods {
            let cells = &self.cells[m.cells.clone()];
            let offsets = &self.words[m.cells.clone()];
            let Some(last) = cells.last() else { continue };
            let end = offsets[cells.len() - 1] as usize + size(0, last.op);
            for (i, c) in cells.iter().enumerate() {
                let after = offsets[i] as usize + size(i, c.op);
                // mov rdi,r12 / mov esi,index (Windows: rcx and edx)
                // nop / call [r13 + helper_slot*8]
                let args = if cfg!(target_os = "windows") {
                    0xbae1894c
                } else {
                    0xbee7894c
                };
                if ![args, i as u32, 0x95ff4190, u32::from(c.slot) * 8]
                    .into_iter()
                    .all(&mut put)
                {
                    return false;
                }
                if matches!(c.op, 0x2b..=0x44) {
                    let rel = if c.op <= 0x37 {
                        c.bits as i8 as i32
                    } else {
                        c.bits as i32
                    };
                    let target = cells
                        .get(i + 1)
                        .map_or(m.end, |n| n.pc)
                        .wrapping_add_signed(rel);
                    let Ok(j) = cells.binary_search_by_key(&target, |c| c.pc) else {
                        return false;
                    };
                    // nop x3 / cmp eax,1 / je target. The decoder bounds a
                    // method to <128 MiB, so both rel32 displacements fit.
                    let delta = offsets[j].wrapping_sub((after - 2) as u32).wrapping_mul(4);
                    if ![0x83909090, 0x840f01f8, delta].into_iter().all(&mut put) {
                        return false;
                    }
                }
                // test eax,eax / jne epilogue
                if !put(0x850fc085) || !put(((end - after) * 4) as u32) {
                    return false;
                }
            }
            if !EXIT.into_iter().all(&mut put) {
                return false;
            }
        }
        true
    }
}
