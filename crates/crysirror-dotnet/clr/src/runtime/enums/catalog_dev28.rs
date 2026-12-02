//! Additional enum metadata for the dev28 contracts. Keep the independently
//! generated historical catalogue byte-exact for its pinned reference oracle.

pub(super) fn entries(name: &str) -> Option<(bool, u32, &'static [(&'static str, u64)])> {
    match name {
        "System.Base64FormattingOptions" => {
            Some((true, 8, &[("None", 0), ("InsertLineBreaks", 1)]))
        }
        _ => None,
    }
}
