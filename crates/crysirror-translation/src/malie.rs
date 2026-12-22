// Localization pack support adapted from SpellingDragon, CrySirror PR #92.
//! Malie localization packs are unencrypted LIBP overlays. The caller supplies
//! its scoped archive reader and mounts these after the original data files.
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::AssetReader,
    state::ClientId,
};
use crysirror_resource::{ArchiveFormat, DecodeContext};
use serde_json::{Value, json};
use std::sync::Arc;

pub const PROFILE: &str = "malie-override";
pub const FORMAT: &str = "malie/libp";
const MAX_ENTRIES: usize = 200_000;

fn override_names(names: &[String]) -> Vec<String> {
    let mut selected: Vec<_> = names
        .iter()
        .filter(|name| name.to_ascii_lowercase().ends_with("-loc.pack"))
        .cloned()
        .collect();
    selected.sort();
    selected
}

/// Returns the validated mount order and its own decode profile. A directory
/// may be skipped by returning None. Reader and parse errors abort the batch.
pub fn load(
    names: &[String],
    client: ClientId,
    format: &dyn ArchiveFormat,
    mut open: impl FnMut(&str) -> Result<Option<Arc<dyn AssetReader>>>,
) -> Result<(Vec<String>, Value)> {
    ensure!(
        format.id() == FORMAT,
        "Malie override requires the LIBP reader"
    );
    let params = json!({"data_alignment":4096});
    let mut cx = DecodeContext::new(client);
    cx.limits.max_entries = MAX_ENTRIES;
    cx.parameters.insert(FORMAT.into(), params.clone());
    let mut files = Vec::new();
    for file in override_names(names) {
        ensure!(
            !file.contains(['/', '\\']) && VfsPath::new(Mount::Asset, &file).is_ok(),
            "invalid Malie patch name {file:?}"
        );
        let Some(source) = open(&file).with_context(|| format!("open Malie override {file}"))?
        else {
            continue;
        };
        let mut signature = [0; 4];
        let mut read = 0;
        while read < signature.len() {
            let n = source
                .read_at(read as u64, &mut signature[read..])
                .with_context(|| format!("read Malie override {file}"))?;
            ensure!(
                n != 0 && n <= signature.len() - read,
                "Malie override pack {file} has a truncated signature"
            );
            read += n;
        }
        ensure!(
            &signature == b"LIBP",
            "Malie override pack {file} is not an unencrypted LIBP archive"
        );
        let archive = format
            .open(source, &cx)
            .with_context(|| format!("Malie override pack {file} is corrupt or truncated"))?;
        ensure!(
            !archive.entries().is_empty(),
            "Malie override pack {file} has no entries"
        );
        files.push(file);
    }
    Ok((
        files,
        json!({"parameters":{(FORMAT):params},"limits":{"max_entries":MAX_ENTRIES}}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn override_names_match_suffix_case_insensitively_and_sort() {
        let names: Vec<String> = [
            "data1.dat",
            "game-loc.pack",
            "A-LOC.PACK",
            "b-loc.pack",
            "loc.pack",
            "data-loc.packx",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        assert_eq!(
            override_names(&names),
            vec![
                "A-LOC.PACK".to_string(),
                "b-loc.pack".to_string(),
                "game-loc.pack".to_string()
            ]
        );
    }
}
