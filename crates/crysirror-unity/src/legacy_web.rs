// SPDX-License-Identifier: MPL-2.0
//! ZIP-packaged Unity 1.x Web Player data.

use crate::SerializedFile;
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::MemoryAssetReader,
};
use crysirror_resource::zip::{Archive, Entry};
use roxmltree::{Document, ParsingOptions};
use std::{collections::HashMap, sync::Arc};

pub struct WebPlayer<'a> {
    archive: Archive<'a>,
    entries: HashMap<String, usize>,
    build_version: String,
}

impl<'a> WebPlayer<'a> {
    /// Read the central directory and the original player build version.
    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        let archive = Archive::parse(bytes)?;
        let mut entries = HashMap::new();
        for (index, entry) in archive.entries().iter().enumerate() {
            if let Some(name) = entry.name.strip_prefix("Data/").filter(|_| !entry.is_dir()) {
                ensure!(
                    VfsPath::new(Mount::Asset, name)?.relative() == name,
                    "invalid Unity ZIP member name"
                );
                ensure!(
                    entries.insert(name.to_owned(), index).is_none(),
                    "duplicate Unity ZIP member {name}"
                );
            }
        }
        let i = *entries
            .get("version.plist")
            .context("missing Unity Data/version.plist")?;
        let bytes = read(&archive, &archive.entries()[i], 32 << 10)?;
        let doc = Document::parse_with_options(
            std::str::from_utf8(&bytes)?,
            ParsingOptions {
                allow_dtd: true,
                nodes_limit: 512,
                ..Default::default()
            },
        )?;
        let plist = doc.root_element();
        ensure!(
            plist.has_tag_name("plist"),
            "invalid Unity version plist root"
        );
        let dict = plist
            .first_element_child()
            .filter(|n| n.has_tag_name("dict"))
            .context("missing Unity version plist dictionary")?;
        let mut keys = dict.children().filter(|n| n.is_element());
        let mut build_version = None;
        while let Some(key) = keys.next() {
            ensure!(key.has_tag_name("key"), "invalid Unity version plist key");
            let value = keys.next().context("missing Unity version plist value")?;
            if key.text() == Some("UnityBuildVersion") {
                ensure!(
                    build_version.is_none() && value.has_tag_name("string"),
                    "invalid UnityBuildVersion"
                );
                build_version = Some(value.text().context("empty UnityBuildVersion")?.to_owned());
            }
        }
        let build_version = build_version.context("missing UnityBuildVersion")?;
        ensure!(
            build_version.starts_with("1."),
            "unsupported Unity Web Player build {build_version}"
        );
        ensure!(
            entries.contains_key("mainData"),
            "missing Unity Data/mainData"
        );
        Ok(Self {
            archive,
            entries,
            build_version,
        })
    }

    pub fn build_version(&self) -> &str {
        &self.build_version
    }

    /// Open a declared serialized member within `Data/` without extracting
    /// it to the host filesystem.
    pub fn serialized(&self, name: &str) -> Result<Option<SerializedFile>> {
        let Some(&index) = self.entries.get(name) else {
            return Ok(None);
        };
        let bytes = read(&self.archive, &self.archive.entries()[index], 256 << 20)?;
        let file = SerializedFile::open(Arc::new(MemoryAssetReader(bytes.into())))
            .with_context(|| format!("Unity ZIP member {name}"))?;
        ensure!(file.format == 5, "Unity ZIP member {name} is not format 5");
        Ok(Some(file))
    }
}

fn read(archive: &Archive<'_>, entry: &Entry, limit: usize) -> Result<Vec<u8>> {
    let bytes = archive.read(entry, limit)?;
    ensure!(
        crc32fast::hash(&bytes) == entry.crc32,
        "CRC mismatch for {}",
        entry.name
    );
    Ok(bytes)
}
