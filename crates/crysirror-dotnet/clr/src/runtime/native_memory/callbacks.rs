//! Native callback byrefs borrow a caller-owned pointee only for one active
//! callback invocation. The declaration fixes each admitted byte extent. A
//! lease neither allocates nor frees caller storage and never extends its life.
use super::*;

pub(super) struct Region {
    lease: u64,
    thread: u64,
    address: usize,
    pub(super) length: usize,
}

#[cfg(test)]
mod dev27_tests;

pub(in crate::runtime) struct NativeCallbackLease {
    heap: u64,
    thread: u64,
    serial: u64,
}

impl Runtime {
    #[cfg(test)]
    pub(in crate::runtime) fn native_callback_region_count(&self) -> usize {
        self.native_memory.callback_regions.len()
    }

    pub(in crate::runtime) fn begin_native_callback_lease(
        &mut self,
    ) -> Result<NativeCallbackLease> {
        let serial = self
            .native_memory
            .next_callback_lease
            .checked_add(1)
            .ok_or_else(|| {
                Error::ResourceLimit("native callback lease identity exhausted".into())
            })?;
        self.native_memory.next_callback_lease = serial;
        Ok(NativeCallbackLease {
            heap: self.heap.id(),
            thread: self.thread_id,
            serial,
        })
    }

    /// The caller must supply storage owned by its still-active native frame,
    /// valid for `length` bytes and for writes throughout this lease. No guest
    /// pointer intrinsic may call this admission routine.
    pub(in crate::runtime) unsafe fn borrow_native_callback_region(
        &mut self,
        lease: &NativeCallbackLease,
        address: usize,
        length: usize,
    ) -> Result<()> {
        if lease.heap != self.heap.id() || lease.thread != self.thread_id {
            return Err(invalid("native callback lease belongs to another context"));
        }
        if address == 0 {
            return Err(managed(
                "System.NullReferenceException",
                "null native callback byref",
            ));
        }
        address
            .checked_add(length)
            .ok_or_else(|| invalid("native callback region address overflow"))?;
        check_limit(
            "single native callback pointee",
            self.resource_limits().max_native_allocation_bytes,
            length,
        )?;
        self.native_memory
            .callback_regions
            .try_reserve(1)
            .map_err(|e| Error::ResourceLimit(e.to_string()))?;
        self.native_memory.callback_regions.push(Region {
            lease: lease.serial,
            thread: lease.thread,
            address,
            length,
        });
        Ok(())
    }

    pub(in crate::runtime) fn end_native_callback_lease(&mut self, lease: NativeCallbackLease) {
        debug_assert_eq!(lease.heap, self.heap.id());
        debug_assert_eq!(lease.thread, self.thread_id);
        // A callback can park and allow another managed thread to enter. Do
        // not truncate a global stack: retire only this invocation's regions.
        self.native_memory
            .callback_regions
            .retain(|r| r.lease != lease.serial);
    }

    pub(super) fn native_callback_region(&self, address: usize, count: usize) -> Option<usize> {
        self.native_memory
            .callback_regions
            .iter()
            .filter(|r| r.thread == self.thread_id)
            .find_map(|r| {
                let offset = address.checked_sub(r.address)?;
                let remaining = r.length.checked_sub(offset)?;
                (count <= remaining).then_some(remaining)
            })
    }

    pub(super) fn native_callback_read(&self, address: usize, count: usize) -> Result<Vec<u8>> {
        self.native_callback_region(address, count)
            .ok_or_else(|| invalid("native address outside active callback region"))?;
        let mut result = buffer(count)?;
        // SAFETY: admission was from an active native frame and the current
        // managed context owns the domain permit. No reference is retained.
        unsafe {
            std::ptr::copy_nonoverlapping(address as *const u8, result.as_mut_ptr(), count);
        }
        Ok(result)
    }

    pub(super) fn native_callback_write(&mut self, address: usize, bytes: &[u8]) -> Result<()> {
        self.native_callback_region(address, bytes.len())
            .ok_or_else(|| invalid("native address outside active callback region"))?;
        // SAFETY: see admission and read. The source is independent managed
        // conversion storage; the native caller is suspended in its callback.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), address as *mut u8, bytes.len());
        }
        Ok(())
    }
}
