// Independently recorded CoreCLR 8.0.22 enum constants; see the GC reference metadata.
pub(super) fn entries(name: &str) -> Option<(bool, u32, &'static [(&'static str, u64)])> {
    Some(match name {
        "System.GCCollectionMode" => (false, 8, &[("Default", 0), ("Forced", 1), ("Optimized", 2), ("Aggressive", 3)]),
        "System.GCNotificationStatus" => (false, 8, &[("Succeeded", 0), ("Failed", 1), ("Canceled", 2), ("Timeout", 3), ("NotApplicable", 4)]),
        "System.GCKind" => (false, 8, &[("Any", 0), ("Ephemeral", 1), ("FullBlocking", 2), ("Background", 3)]),
        "System.Runtime.GCLatencyMode" => (false, 8, &[("Batch", 0), ("Interactive", 1), ("LowLatency", 2), ("SustainedLowLatency", 3), ("NoGCRegion", 4)]),
        "System.Runtime.GCLargeObjectHeapCompactionMode" => (false, 8, &[("Default", 1), ("CompactOnce", 2)]),
        _ => return None,
    })
}
