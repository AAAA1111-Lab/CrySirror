//! Explicit embedding resource policy, independent of a guest target framework.
//!
//! Payload bytes are deterministic charges for managed values and their owned
//! storage. They are not an operating-system RSS estimate or a promise that an
//! arbitrary host allocator can recover from process-wide memory exhaustion.

/// Limits on managed allocation admission. `None` preserves the existing
/// unlimited host policy. Values use the current host's Rust storage widths.
///
/// Payload charges include the inline `ObjectData` record, logical initialized
/// container entries, and recursively owned value/type/method data. They omit
/// spare container capacity, allocator bookkeeping, root/weak-handle tables,
/// native-layout descriptors, and temporary staging copies. Object references
/// do not recursively charge the referenced object again. Native mirror buffers
/// have a separate limit, including their actual alignment padding/minimum.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct HeapResourceLimits {
    /// Occupied managed object slots, including unreachable objects until GC.
    pub max_live_objects: Option<usize>,
    /// Sum of logical managed payloads. Native mirror buffers are separate.
    pub max_live_payload_bytes: Option<usize>,
    /// Logical payload of any one occupied managed object.
    pub max_object_payload_bytes: Option<usize>,
    /// Total initialized entries, rather than a per-dimension array bound.
    pub max_array_elements: Option<usize>,
    /// UTF-16 code units, including unpaired surrogates and embedded NULs.
    pub max_string_code_units: Option<usize>,
    /// Sum of owned native mirror bytes; repeated pins share a mirror.
    pub max_pinned_buffer_bytes: Option<usize>,
}

/// Additional domain admission limits. Limits are selected by the host and
/// never inferred from an AssemblyRef, TFM, runtime version, or guest culture.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResourceLimits {
    pub heap: HeapResourceLimits,
    /// Sum of successfully loaded input image bytes; failed loads charge none.
    pub max_metadata_bytes: Option<usize>,
    pub max_metadata_image_bytes: Option<usize>,
    pub max_loaded_assemblies: Option<usize>,
    /// Live managed Task objects, including completed objects until collection.
    pub max_live_tasks: Option<usize>,
    /// Admitted guest Thread objects, including unstarted objects until GC.
    pub max_guest_threads: Option<usize>,
    /// Concurrent Thread.Start workers. Retained stopped Thread instances
    /// consume only the object quota. Pool and host workers have separate owners.
    pub max_running_guest_threads: Option<usize>,
    pub max_queued_pool_work: Option<usize>,
    /// Domain-owned NativeMemory/Marshal buffers, live localloc storage and
    /// actual native headroom retained by an admitted no-GC region.
    pub max_native_buffer_bytes: Option<usize>,
    pub max_native_allocation_bytes: Option<usize>,
    /// Aggregate localloc bytes retained by all currently live frames.
    pub max_stack_buffer_bytes: Option<usize>,
    /// Maximum cumulative decompressed bytes produced by one compression or
    /// ZIP entry stream, across Read calls (and all concatenated gzip members).
    /// This is independent of the maximum size of any individual managed array.
    pub max_decompressed_bytes_per_stream: Option<usize>,
    /// Per-stream Brotli decoder allocation charge (typed buffers and state).
    /// This is independent of managed arrays and is not a process RSS bound.
    pub max_compression_state_bytes_per_stream: Option<usize>,
    /// Maximum entries admitted by one ZIP archive, including empty entries.
    pub max_archive_entries: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct HeapResourceUsage {
    pub live_objects: usize,
    pub live_payload_bytes: usize,
    /// Current largest live payload, not a historical high-water mark.
    pub largest_object_payload_bytes: usize,
    pub pinned_buffer_bytes: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResourceUsage {
    pub heap: HeapResourceUsage,
    pub metadata_bytes: usize,
    pub loaded_assemblies: usize,
    pub live_tasks: usize,
    pub guest_threads: usize,
    pub queued_pool_work: usize,
    pub native_buffer_bytes: usize,
    pub stack_buffer_bytes: usize,
    pub native_allocations: usize,
}

pub(crate) fn check_limit(name: &str, limit: Option<usize>, requested: usize) -> crate::Result<()> {
    if limit.is_some_and(|limit| requested > limit) {
        return Err(crate::Error::ResourceLimit(format!(
            "host resource policy {name}: requested {requested}, limit {}",
            limit.unwrap()
        )));
    }
    Ok(())
}

pub(crate) fn checked_add(left: usize, right: usize, name: &str) -> crate::Result<usize> {
    left.checked_add(right)
        .ok_or_else(|| crate::Error::ResourceLimit(format!("{name} size overflow")))
}

pub(crate) fn checked_mul(left: usize, right: usize, name: &str) -> crate::Result<usize> {
    left.checked_mul(right)
        .ok_or_else(|| crate::Error::ResourceLimit(format!("{name} size overflow")))
}
