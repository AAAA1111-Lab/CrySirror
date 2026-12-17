//! Terminal scenario handoff. A recall flag can be set many pages before the
//! ending. Only a non-returning transfer after the paired notebook writes can
//! publish a completion.
use super::{Room, Value};
use anyhow::{Context, Result, ensure};

pub(super) const ARTICLES: [(&str, usize); 6] = [
    ("05_03_5.MES", 931),
    ("05_BAD1.MES", 932),
    ("05_BAD2.MES", 933),
    ("06_2.MES", 934),
    ("06_BAD3.MES", 928),
    ("06_TRUE.MES", 935),
];

impl Room {
    pub(crate) fn can_skip_action(&self) -> bool {
        matches!(self.wait, super::Wait::Action(_))
            && self.vm.arguments() == [Value::Int(1), Value::Int(42)]
            && self.vm.vars.byte(3007) != 0
    }

    pub(super) fn completed_ending(&self) -> Result<usize> {
        let (_, local) = ARTICLES
            .iter()
            .find(|(scenario, _)| *scenario == self.scenario)
            .context("unexpected scenario returning to the title")?;
        let permanent = local + 1000;
        ensure!(
            self.vm.arguments().last() == Some(&Value::Int(0))
                && self.vm.vars.byte(3007) == 1
                && self.vm.vars.byte(*local) == 2
                && self.vm.vars.byte(permanent) == 2,
            "incomplete title transfer from {} at {:#x}",
            self.scenario,
            self.vm.pc
        );
        Ok(permanent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{
        Library, Module, Wait,
        progress::{Fact, Progress},
        tests::message_services::named_scenario,
    };

    fn request(name: &str, call: bool, flags: &[(i32, i32)]) -> Result<Module> {
        let mut body = Vec::new();
        let int = |bytes: &mut Vec<u8>, n: i32| {
            bytes.push(0x32);
            bytes.extend(n.to_be_bytes());
        };
        for &(flag, value) in flags {
            int(&mut body, value);
            int(&mut body, flag);
            body.push(0x0c);
        }
        body.extend(b"\x33main.mes\0");
        int(&mut body, i32::from(call));
        int(&mut body, 21);
        body.push(0x18);
        named_scenario(name, body)
    }

    #[test]
    fn title_handoff_requires_the_terminal_pair_and_a_jump() -> Result<()> {
        let library = Library::load(Module::parse("TEST.LIB", vec![0; 9])?)?;
        let main = || Module::parse("MAIN.MES", vec![0; 9]);
        assert!(crate::profile::title_module(vec![0; 9]).is_err());
        for (scenario, local) in ARTICLES {
            let flags = [(local as i32, 2), (local as i32 + 1000, 2), (3007, 1)];
            let script = request(scenario, false, &flags)?;
            let mut room = Room::enter(&script, &library, &Default::default())?;
            assert_eq!(
                room.wait,
                Wait::LoadModule(crate::profile::TITLE_SCRIPT.into())
            );
            room.module_loaded(&script, &library, main()?)?;
            assert_eq!(room.wait, Wait::ReturnTitle(local + 1000));
            assert_eq!(room.wait_pc(), 0);
            assert!(room.label().is_none() && room.checkpoint().is_err());
            assert!(room.reply(&script, &library, None).is_err());
        }
        let flags = [(932, 2), (1932, 2), (3007, 1)];
        for script in [
            request("05_BAD1.MES", true, &flags)?,
            request("05_BAD2.MES", false, &flags)?,
            request("05_BAD1.MES", false, &flags[..2])?,
            request("05_BAD1.MES", false, &[(3105, 1), (3106, 1), (3007, 1)])?,
        ] {
            let mut room = Room::enter(&script, &library, &Default::default())?;
            let pc = room.wait_pc();
            assert!(room.module_loaded(&script, &library, main()?).is_err());
            assert_eq!(room.wait_pc(), pc);
            assert!(matches!(room.wait, Wait::LoadModule(_)));
        }
        Ok(())
    }

    fn action(mode: i32) -> Result<Module> {
        let mut body = Vec::new();
        for &n in &[mode, 42, 29] {
            body.push(0x32);
            body.extend(n.to_be_bytes());
        }
        body.extend(b"\x18\x32\0\0\0\x35\x0c\x0bAfter\0\x32\0\0\0\x03\x32\0\0\0\x16\x18");
        named_scenario("01.MES", body)
    }

    #[test]
    fn action_skip_requires_mode_one_and_a_previous_completion() -> Result<()> {
        let library = Library::load(Module::parse("TEST.LIB", vec![0; 9])?)?;
        let mut completed = Progress::default();
        completed.accept(Fact::Ending(1932));
        for mode in [0, 1] {
            let script = action(mode)?;
            let mut room = Room::enter(&script, &library, &Default::default())?;
            assert!(!room.can_skip_action());
            assert!(room.reply(&script, &library, Some(100)).is_err());
            completed.apply(&mut room);
            assert_eq!(room.can_skip_action(), mode == 1);
            if mode == 0 {
                assert!(room.reply(&script, &library, Some(100)).is_err());
            } else {
                room.reply(&script, &library, Some(100))?;
                assert_eq!(room.wait, Wait::Message);
                assert_eq!(room.vm.vars.byte(53), 100);
            }
        }
        Ok(())
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn mixed_quick_history_restores_the_original_suspended_action() -> Result<()> {
        use crate::slots::quick;
        use crysirror_core::{
            path::{Mount, VfsPath},
            state::ClientId,
        };
        use crysirror_runtime::vfs::DiskVfs;
        let dir = std::env::temp_dir().join(format!(
            "silky-quick-{}-{}",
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
            let old_path = VfsPath::new(Mount::Save, "silky-kimaten-01-quick-v1.json")?;
            store.write_atomic(&old_path, b"[7,1]")?;
            let script = action(1)?;
            let library = Library::load(Module::parse("TEST.LIB", vec![0; 9])?)?;
            let room = Room::enter(
                &script,
                &library,
                &crate::story::Scene {
                    background: "silky/layer/ROOM.AKB".into(),
                    ..Default::default()
                },
            )?;
            let data = room.checkpoint()?;
            let first = quick::save(store, data.clone())?;
            assert_eq!(
                first[1..],
                [quick::Entry::Opening(7), quick::Entry::Opening(1)]
            );
            let latest = quick::catalogue(store)?;
            // Detached restore checks the mounted scene before returning a room.
            let load = || quick::restore(store, 0, latest[0].clone());
            assert!(load().is_err());
            let layer = dir.join("silky/layer");
            std::fs::create_dir_all(&layer)?;
            let background = layer.join("ROOM.AKB");
            std::fs::write(&background, b"AKB \x40\0\x40\0")?;
            assert!(load().is_err());
            std::fs::write(&background, b"AKB \0\x05\xd0\x02")?;
            let restored = load()?;
            restored.validate(&script, &library)?;
            assert_eq!(restored.checkpoint()?, data);
            quick::save(store, quick::opening(3)?)?;
            assert!(quick::restore(store, 0, latest[0].clone()).is_err());
            assert_eq!(
                quick::restore(store, 1, latest[0].clone())?.checkpoint()?,
                data
            );
            for page in 0..10 {
                quick::save(store, quick::opening(page)?)?;
            }
            assert_eq!(
                quick::catalogue(store)?,
                (0..10).rev().map(quick::Entry::Opening).collect::<Vec<_>>()
            );
            assert_eq!(
                crysirror_resource::read_all(store.open_read(&old_path)?.as_ref(), 128)?,
                b"[7,1]"
            );
            Ok(())
        };
        let result = exercise();
        std::fs::remove_dir_all(&dir)?;
        result
    }

    #[test]
    fn older_slot_keeps_local_clues_and_cannot_grant_another_ending() -> Result<()> {
        let library = Library::load(Module::parse("TEST.LIB", vec![0; 9])?)?;
        let script = request(
            "05_BAD1.MES",
            false,
            &[
                (1933, 2),
                (3007, 1),
                (901, 1),
                (1901, 2),
                (3072, 1),
                (3074, 1),
            ],
        )?;
        let mut room = Room::enter(&script, &library, &Default::default())?;
        let mut progress = Progress::default();
        for fact in progress.pending(&room) {
            progress.accept(fact);
        }
        assert_eq!(
            [1933, 3007, 1901, 3072, 3074].map(|n| progress.byte(n)),
            [0, 0, 2, 1, 1]
        );
        progress.accept(Fact::Ending(1932));
        progress.apply(&mut room);
        assert_eq!(
            [901, 932, 933, 1932].map(|n| room.vm.vars.byte(n)),
            [1, 0, 0, 2]
        );
        assert!(progress.pending(&room).is_empty());
        assert!(room.completed_ending().is_err());
        Ok(())
    }
}
