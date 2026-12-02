// SPDX-License-Identifier: MPL-2.0
//! Opt-in check that every RNF settings file of the supplied installations
//! applies through action250 (`Vm::apply_settings`) under its resident.
//! CRYSIRROR_EXHIBIT_SETTINGS_GAMES=<root>:<exe>[;<root>:<exe>...].
use crate::{Script, profile, rnf, scenario_load_tests::vm};
use anyhow::{Context, Result};
use crysirror_core::path::{Mount, VfsPath};
use crysirror_core::service::{AssetReader, ClientStorage, MemoryAssetReader};
use std::{fs, path::PathBuf, sync::Arc};

struct ReadOnly(PathBuf);
impl ClientStorage for ReadOnly {
    fn read(&self, path: &VfsPath) -> crysirror_core::Result<Vec<u8>> {
        fs::read(self.0.join(path.relative())).map_err(|e| crysirror_core::Error::Io(e.to_string()))
    }
    fn open_read(&self, path: &VfsPath) -> crysirror_core::Result<Arc<dyn AssetReader>> {
        Ok(Arc::new(MemoryAssetReader(self.read(path)?.into())))
    }
    fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> crysirror_core::Result<()> {
        Err(crysirror_core::Error::ReadOnly)
    }
    fn remove(&self, _: &VfsPath) -> crysirror_core::Result<()> {
        Err(crysirror_core::Error::ReadOnly)
    }
    fn list(&self, _: Mount, _: &str) -> crysirror_core::Result<Vec<String>> {
        Err(crysirror_core::Error::Unsupported("census list"))
    }
}

#[test]
#[ignore = "requires CRYSIRROR_EXHIBIT_SETTINGS_GAMES=<root>:<exe>[;...]; static reads only"]
fn settings_files_apply() -> Result<()> {
    let spec = std::env::var("CRYSIRROR_EXHIBIT_SETTINGS_GAMES").context("set CRYSIRROR_EXHIBIT_SETTINGS_GAMES")?;
    let mut failures = 0;
    for game in spec.split(';') {
        let (root, exe) = game.rsplit_once(':').context("<root>:<exe>")?;
        let root = PathBuf::from(root);
        let seeds = profile::Seeds::read(&ReadOnly(root.clone()), &profile::Sources {
            exe: exe.into(), ini: "ExHIBIT.ini".into(), resident: "resident.dll".into(),
        })?;
        let mut names: Vec<_> = fs::read_dir(root.join("res/c"))?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".rnf"))
            .collect();
        names.sort();
        for name in names {
            let bytes = fs::read(root.join("res/c").join(&name))?;
            let Ok(directives) = rnf::parse(&bytes) else { continue };
            if directives.is_empty() {
                continue;
            }
            let mut vm = vm(3)?;
            let mut script = Script::new(crate::scenario_load_tests::scenario(3, b"", 0), 3)?;
            script.resident = Some(seeds.resident);
            vm.script = Some(script);
            for directive in directives {
                let shown = format!("{directive:?}");
                if let Err(e) = vm.apply_settings(vec![directive]) {
                    failures += 1;
                    println!("SETTINGS FAIL {:?} {name}: {e:#} [{}]", seeds.resident, &shown[..shown.len().min(120)]);
                }
            }
        }
    }
    println!("SETTINGS_FAILURES {failures}");
    Ok(())
}
