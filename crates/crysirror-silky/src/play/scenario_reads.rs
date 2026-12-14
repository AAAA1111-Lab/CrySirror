//! Acknowledged story lines outlive slots. Each immutable directory entry is a
//! single fact, so two clients reading different lines cannot undo each other.
use super::*;
use crysirror_core::service::ClientStorage;
use std::collections::BTreeSet;

const DIRECTORY: &str = "silky-kimaten-scenario-reads-v1";

#[derive(Default)]
pub(crate) struct ScenarioReads(BTreeMap<String, BTreeSet<i32>>);

impl ScenarioReads {
    pub(crate) fn load(storage: &dyn ClientStorage) -> Result<Self> {
        let mut reads = Self::default();
        if storage.metadata(Mount::Save, DIRECTORY)?.is_some() {
            for entry in storage.list(Mount::Save, DIRECTORY)? {
                if let Some((name, label)) = entry.rsplit_once('~')
                    && crate::profile::scenarios::admitted(name)
                    && let Ok(label) = label.parse::<i32>()
                    && (0..65_536).contains(&label)
                {
                    reads.mark(name.to_owned(), label);
                }
            }
        }
        Ok(reads)
    }

    pub(super) fn contains(&self, name: &str, label: i32) -> bool {
        self.0
            .get(name)
            .is_some_and(|labels| labels.contains(&label))
    }

    pub(super) fn mark(&mut self, name: String, label: i32) {
        self.0.entry(name).or_default().insert(label);
    }

    pub(super) fn store(storage: &dyn ClientStorage, name: &str, label: i32) -> Result<()> {
        ensure!(
            crate::profile::scenarios::admitted(name) && (0..65_536).contains(&label),
            "invalid Silky read marker"
        );
        let path = VfsPath::new(Mount::Save, &format!("{DIRECTORY}/{name}~{label}"))?;
        storage.write_atomic(&path, &[])?;
        Ok(())
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crysirror_core::state::ClientId;
    use crysirror_runtime::vfs::DiskVfs;

    #[test]
    fn independent_read_markers_survive_restart_without_marking_other_modules() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "silky-reads-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        std::fs::create_dir(&dir)?;
        let exercise = || -> Result<()> {
            let mut vfs = DiskVfs::new(&dir, &dir.join("clients"))?;
            let client = ClientId(1);
            vfs.register(client, "silky", "synthetic")?;
            let storage = vfs.storage(client)?;
            let storage = storage.as_ref();
            assert!(!ScenarioReads::load(storage)?.contains("02.MES", 8));
            ScenarioReads::store(storage, "02.MES", 8)?;
            ScenarioReads::store(storage, "02_02.MES", 9)?;
            ScenarioReads::store(storage, "02.MES", 8)?;
            assert!(ScenarioReads::store(storage, "../02.MES", 10).is_err());
            let fresh = ScenarioReads::load(storage)?;
            assert!(fresh.contains("02.MES", 8));
            assert!(fresh.contains("02_02.MES", 9));
            assert!(!fresh.contains("02_02.MES", 8));
            assert!(!fresh.contains("02.MES", 9));
            Ok(())
        };
        let result = exercise();
        std::fs::remove_dir_all(&dir)?;
        result
    }
}
