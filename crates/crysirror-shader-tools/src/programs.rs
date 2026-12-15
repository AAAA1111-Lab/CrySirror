// SPDX-License-Identifier: MPL-2.0
//! Optional offline inputs for client-generated ProgramPackage stages.
//! Do not copy private source into the standard capture set or into RomFS.
use anyhow::{Context, Result, ensure};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default)]
pub(super) struct Sources(pub BTreeMap<String, (String, String)>);

impl Sources {
    pub fn add(&mut self, source: String, entries: &str) -> Result<()> {
        let hash = blake3::hash(source.as_bytes()).to_hex()[..32].to_owned();
        match self.0.entry(hash) {
            std::collections::btree_map::Entry::Vacant(v) => {
                v.insert((source, entries.to_owned()));
            }
            std::collections::btree_map::Entry::Occupied(mut o) => {
                let (previous, stages) = o.get_mut();
                ensure!(*previous == source, "shader module hash collision");
                if !stages.ends_with('\n') {
                    stages.push('\n');
                }
                stages.push_str(entries);
            }
        }
        Ok(())
    }

    pub fn add_programs(&mut self, dir: &Path) -> Result<()> {
        let mut pairs = BTreeMap::new();
        for entry in fs::read_dir(dir).with_context(|| format!("programs {}", dir.display()))? {
            let file = entry?;
            let name = file.file_name();
            let name = name.to_str().context("invalid program filename")?;
            let (id, fragment) = if let Some(id) = name.strip_suffix(".vert.wgsl") {
                (id, false)
            } else if let Some(id) = name.strip_suffix(".frag.wgsl") {
                (id, true)
            } else {
                continue;
            };
            ensure!(
                file.file_type()?.is_file() && file.metadata()?.len() <= 4 << 20,
                "invalid program stage {name}"
            );
            let pair = pairs.entry(id.to_owned()).or_insert([None, None]);
            pair[fragment as usize] = Some(file.path());
        }
        ensure!(!pairs.is_empty(), "no program pairs in {}", dir.display());
        for (id, pair) in pairs {
            let [Some(vs), Some(fs)] = pair else {
                anyhow::bail!("incomplete program pair {id} in {}", dir.display())
            };
            self.add(fs::read_to_string(vs)?, "vertex vs_main")?;
            self.add(fs::read_to_string(fs)?, "fragment fs_main")?;
        }
        // Reversed-depth and shadow receivers use additional fullscreen passes.
        self.add(
            include_str!("../../crysirror-wgpu/src/program/depth_copy.wgsl").into(),
            "vertex vs\nfragment fs",
        )?;
        self.add(
            crysirror_shaders::sun_shadow_mask(),
            "vertex vs_shadow_mask\nfragment fs_shadow_mask",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_sources_keep_stage_identity_and_reject_orphans() -> Result<()> {
        let mut sources = Sources::default();
        sources.add("shared".into(), "vertex vs_main")?;
        sources.add("shared".into(), "fragment fs_main")?;
        assert_eq!(sources.0.len(), 1);
        assert_eq!(
            sources.0.values().next().unwrap().1,
            "vertex vs_main\nfragment fs_main"
        );
        let dir = std::env::temp_dir().join(format!("program-pairs-{}", std::process::id()));
        fs::create_dir(&dir)?;
        fs::write(dir.join("river.vert.wgsl"), "vertex")?;
        let err = sources.add_programs(&dir).unwrap_err();
        assert!(err.to_string().contains("incomplete program pair"));
        fs::write(dir.join("river.frag.wgsl"), "fragment")?;
        sources.add_programs(&dir)?;
        fs::remove_dir_all(&dir)?;
        assert_eq!(sources.0.len(), 5);
        assert!(
            sources
                .0
                .values()
                .any(|(src, entries)| src == "fragment" && entries == "fragment fs_main")
        );
        Ok(())
    }
}
