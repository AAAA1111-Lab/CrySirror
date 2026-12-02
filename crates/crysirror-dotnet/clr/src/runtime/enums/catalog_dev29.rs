//! Object-model notification enum added by the dev29 contracts.
pub(super) fn entries(name: &str) -> Option<(bool, u32, &'static [(&'static str, u64)])> {
    match name {
        "System.Collections.Specialized.NotifyCollectionChangedAction" => Some((
            false,
            8,
            &[
                ("Add", 0),
                ("Remove", 1),
                ("Replace", 2),
                ("Move", 3),
                ("Reset", 4),
            ],
        )),
        _ => None,
    }
}
