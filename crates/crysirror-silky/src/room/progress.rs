//! Slot-independent facts in the client's own save mount. MAIN clears the low
//! bank. In particular, an old slot must never gain a local clue or ending
//! article just because another playthrough earned a title notebook entry.
use super::{Room, ending::ARTICLES, notebook::FLAGS};
use crate::mes::machine::Variables;
use anyhow::{Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::ClientStorage,
};
use std::collections::{BTreeMap, BTreeSet};

const DIRECTORY: &str = "silky-kimaten-progress-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fact {
    Grant(usize, u8),
    Ending(usize),
    Read(usize, u8),
    ReleaseMusic,
}

fn ending(flag: usize) -> bool {
    ARTICLES.iter().any(|&(_, local)| local + 1000 == flag)
}

fn authored(flag: usize, value: u8) -> bool {
    match flag {
        1900..=1936 => value == 2 && FLAGS.contains(&(flag - 1000)) && !ending(flag),
        1940
        | 1941
        | 1943
        | 1944
        | 1950
        | 1952
        | 1957
        | 1985
        | 1986
        | 1988
        | 2000
        | 3008
        | 3010..=3021
        | 3051..=3074 => value == 1,
        1945 => (1..=3).contains(&value),
        1946 | 1948 | 1949 => (1..=5).contains(&value),
        1947 => (1..=6).contains(&value),
        1954 | 1960 => (1..=2).contains(&value),
        _ => false,
    }
}

impl Fact {
    fn name(self) -> String {
        match self {
            Self::Grant(flag, value) => format!("grant-{flag}-{value}"),
            Self::Ending(flag) => format!("ending-{flag}"),
            Self::Read(row, stage) => format!("read-{row}-{stage}"),
            Self::ReleaseMusic => "player-released-music".to_owned(),
        }
    }

    fn parse(name: &str) -> Option<Self> {
        if name == "player-released-music" {
            return Some(Self::ReleaseMusic);
        }
        let mut parts = name.split('-');
        let kind = parts.next()?;
        let key = parts.next()?.parse().ok()?;
        let fact = match kind {
            "grant" => {
                let value = parts.next()?.parse().ok()?;
                authored(key, value).then_some(Self::Grant(key, value))?
            }
            "ending" if ending(key) => Self::Ending(key),
            "read" if key < FLAGS.len() => {
                let stage = parts.next()?.parse().ok()?;
                (stage <= 6).then_some(Self::Read(key, stage))?
            }
            _ => return None,
        };
        (fact.name() == name).then_some(fact)
    }

    pub(crate) fn store(self, storage: &dyn ClientStorage) -> Result<()> {
        let name = self.name();
        ensure!(
            Self::parse(&name) == Some(self),
            "invalid Silky progress fact"
        );
        let path = VfsPath::new(Mount::Save, &format!("{DIRECTORY}/{name}"))?;
        storage.write_atomic(&path, &[1])?;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Progress {
    grants: BTreeMap<usize, u8>,
    reads: BTreeSet<(usize, u8)>,
    music_released: bool,
}

impl Progress {
    pub(crate) fn load(storage: &dyn ClientStorage) -> Result<Self> {
        let mut progress = Self::default();
        if storage.metadata(Mount::Save, DIRECTORY)?.is_some() {
            for name in storage.list(Mount::Save, DIRECTORY)? {
                if let Some(fact) = Fact::parse(&name) {
                    let path = VfsPath::new(Mount::Save, &format!("{DIRECTORY}/{name}"))?;
                    let data = crysirror_resource::read_all(storage.open_read(&path)?.as_ref(), 1)?;
                    ensure!(data == [1], "invalid saved Silky progress marker {name}");
                    progress.accept(fact);
                }
            }
        }
        Ok(progress)
    }

    pub(crate) fn byte(&self, flag: usize) -> u8 {
        match flag {
            // MAIN 0x52a..0x576, then LIB13/21.
            3001..=3006 | 3071 => 1,
            _ => self.grants.get(&flag).copied().unwrap_or_default(),
        }
    }

    pub(crate) fn accept(&mut self, fact: Fact) {
        match fact {
            Fact::ReleaseMusic => self.music_released = true,
            Fact::Grant(flag, value) => {
                self.grants.insert(flag, value.max(self.byte(flag)));
            }
            Fact::Ending(article) => {
                // One atomic marker represents both writes. Never infer a
                // completion from an imported notebook, recall or credits bit.
                self.grants.insert(article, 2);
                self.grants.insert(3007, 1);
            }
            Fact::Read(row, stage) => {
                self.reads.insert((row, stage));
                self.grants.insert(FLAGS[row] + 1120, 1);
            }
        }
    }

    pub(crate) fn pending(&self, room: &Room) -> Vec<Fact> {
        (1900..=1960)
            .chain([1985, 1986, 1988, 2000])
            .chain(3010..=3021)
            .chain(3051..=3074)
            .filter_map(|flag| {
                let value = room.vm.vars.byte(flag);
                (value > self.byte(flag) && authored(flag, value))
                    .then_some(Fact::Grant(flag, value))
            })
            .collect()
    }

    pub(crate) fn apply(&self, room: &mut Room) {
        for flag in (3001..=3006)
            .chain([3071])
            .chain(self.grants.keys().copied())
        {
            if room.vm.vars.byte(flag) < self.byte(flag) {
                room.vm.vars.set_byte(flag, self.byte(flag));
            }
        }
    }

    pub(crate) fn notebook(&self) -> Variables {
        let mut vars = Variables::default();
        for flag in 900..=1000 {
            vars.set_byte(flag, self.byte(flag + 1000));
        }
        // Opening the Promise article expands the first article once.
        if vars.byte(935) != 0 && self.reads.contains(&(30, 0)) {
            vars.set_byte(900, 3);
            vars.set_byte(940, 2);
        }
        for (row, &flag) in FLAGS.iter().enumerate() {
            vars.set_byte(flag + 120, self.byte(flag + 1120));
            if vars.byte(flag) != 0 && self.reads.contains(&(row, vars.byte(940 + row))) {
                vars.set_byte(flag, 1);
            }
        }
        vars
    }

    pub(crate) fn read(&self, vars: &Variables, row: usize) -> Option<Fact> {
        let stage = vars.byte(940 + row);
        (vars.byte(*FLAGS.get(row)?) != 0 && !self.reads.contains(&(row, stage)))
            .then_some(Fact::Read(row, stage))
    }

    pub(crate) fn opening_music(&self, track: u8) -> Option<Fact> {
        let flag = 3050 + usize::from(track);
        ((1..=24).contains(&track) && self.byte(flag) == 0).then_some(Fact::Grant(flag, 1))
    }

    pub(crate) fn music_unlocked(&self, track: u8) -> bool {
        (1..=24).contains(&track)
            && (self.music_released || self.byte(3050 + usize::from(track)) == 1)
    }

    pub(crate) fn diagnostics(&self) -> serde_json::Value {
        serde_json::json!({
            "endings": ARTICLES.iter().filter(|(_, flag)| self.byte(flag + 1000) != 0)
                .map(|(name, _)| name).collect::<Vec<_>>(),
            "completed": self.byte(3007) != 0,
            "music_player_release": self.music_released,
            "music": (1..=24).filter(|id| self.byte(3050 + id) != 0).collect::<Vec<_>>()
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crysirror_core::state::ClientId;
    use crysirror_runtime::vfs::DiskVfs;

    #[test]
    fn independent_progress_facts_survive_restart_and_repeated_play() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "silky-progress-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        std::fs::create_dir(&dir)?;
        let exercise = || -> Result<()> {
            let mut vfs = DiskVfs::new(&dir, &dir.join("clients"))?;
            let client = ClientId(1);
            vfs.register(client, "silky", "synthetic")?;
            let storage = vfs.storage(client)?;
            let store = storage.as_ref();
            let fresh = Progress::load(store)?;
            assert_eq!(
                [3006, 3007, 3071, 3072, 3074].map(|i| fresh.byte(i)),
                [1, 0, 1, 0, 0]
            );
            assert!(Fact::Grant(3007, 1).store(store).is_err());
            assert!(Fact::Grant(1935, 2).store(store).is_err());
            assert!(Fact::Ending(1901).store(store).is_err());
            for fact in [
                Fact::Grant(3072, 1),
                Fact::Grant(1900, 2),
                Fact::Grant(1940, 1),
                Fact::Grant(1946, 5),
                Fact::Grant(1946, 1),
                Fact::Ending(1932),
            ] {
                fact.store(store)?;
            }
            let first = Progress::load(store)?;
            assert_eq!(
                [3007, 1932, 1935, 3072, 3074].map(|i| first.byte(i)),
                [1, 2, 0, 1, 0]
            );
            let article = first.notebook();
            assert_eq!([932, 935, 946].map(|i| article.byte(i)), [2, 0, 5]);
            assert_eq!(first.read(&article, 30), None);
            first.read(&article, 34).unwrap().store(store)?;
            Fact::Ending(1935).store(store)?;
            Fact::Grant(3074, 1).store(store)?;
            Fact::Ending(1932).store(store)?;
            let second = Progress::load(store)?;
            assert_eq!(
                [1932, 1935, 3072, 3074].map(|i| second.byte(i)),
                [2, 2, 1, 1]
            );
            let article = second.notebook();
            assert_eq!([932, 935, 1052].map(|i| article.byte(i)), [1, 2, 1]);
            second.read(&article, 30).unwrap().store(store)?;
            let promise = Progress::load(store)?.notebook();
            assert_eq!([900, 940, 935].map(|i| promise.byte(i)), [3, 2, 1]);
            Ok(())
        };
        let result = exercise();
        std::fs::remove_dir_all(&dir)?;
        result
    }
}
