//! sdat methods (6DBA38): SystemData files in the save capability.
//!
//! `s[,name]` writes (6D5ABC), `l[,name]` loads (6D5904), `d,name` deletes
//! (509758), `g`/`?g,name` test existence (50940C); the name defaults to
//! SystemData.dat and each success pushes ResultInt 1 (a failure pushes
//! nothing). `i` frees the svar calculator bank (6C0E74).
use super::*;

pub(super) enum SdatIo {
    Wrote,
    Read(Option<Vec<u8>>),
    Exists(bool),
    Removed(bool),
}
pub(super) struct SdatPending {
    owner: (String, usize, String),
    task: Task<SdatIo>,
}

impl QlieVm {
    pub(super) fn sdat_method(
        &mut self,
        h: &mut dyn HostServices,
        m: &mut Machine,
        op: &str,
        a: &[Value],
    ) -> Result<bool> {
        if op == "i" {
            m.clear_shared_bank();
            return Ok(true);
        }
        ensure!(
            matches!(op, "s" | "l" | "d" | "g" | "?g"),
            "unsupported QLIE sdat method \\{op}"
        );
        ensure!(a.len() <= 1, "QLIE system data ABI");
        let mut name = a.first().map(Value::text).unwrap_or_default();
        if name.is_empty() {
            if op == "d" {
                return Ok(true);
            }
            name = "SystemData.dat".into();
        }
        let canonical_name = crate::program::canonical(&name.replace('\\', "/"))?;
        let is_system_data = canonical_name.eq_ignore_ascii_case(system_data::FILE);
        if op == "s" && is_system_data && (self.system_data.foreign || self.system_data.overlay_active)
        {
            h.append_log(
                self.client,
                "QLIE sdat\\s: SystemData.dat is preserved unchanged",
            )?;
            return Ok(true);
        }
        if op == "l" && is_system_data && self.system_data.overlay_active {
            m.result(0, Value::Int(1));
            return Ok(true);
        }
        let owner = (m.frame.path.clone(), m.frame.pc, op.to_owned());
        if self.sdat_io.is_none() {
            if matches!(op, "s" | "d") {
                self.invalidate_save_cache(h, Some(&canonical_name))?;
            }
            let path = VfsPath::new(Mount::Save, if is_system_data {
                system_data::FILE
            } else { &canonical_name })?;
            let storage = h.storage(self.client)?;
            let key = self.save_key();
            let task = match op {
                "s" => {
                    let bytes = self.system_data_bytes(m)?;
                    self.pool.spawn(move |cancel| {
                        cancel.check()?;
                        system_data::check_destination(storage.as_ref(), &path)?;
                        storage.write_atomic(&path, &bytes)?;
                        Ok(SdatIo::Wrote)
                    })?
                }
                "l" => {
                    let config_svars = system_data::collect_config_svar_names(&m.programs);
                    self.pool.spawn(move |cancel| {
                        cancel.check()?;
                        let bytes = if path.relative() == system_data::FILE {
                            system_data::read(storage, &cancel, key, &config_svars)?
                        } else {
                            system_data::read_file(storage, path.relative(), &cancel)?
                        };
                        Ok(SdatIo::Read(bytes))
                    })?
                }
                "d" => self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    let found = storage.metadata(path.mount(), path.relative())?.is_some();
                    if found {
                        system_data::check_destination(storage.as_ref(), &path)?;
                        storage.remove(&path)?;
                    }
                    Ok(SdatIo::Removed(found))
                })?,
                _ => self.pool.spawn(move |cancel| {
                    cancel.check()?;
                    if path.relative() == system_data::FILE {
                        return Ok(SdatIo::Exists(system_data::exists(storage.as_ref())?));
                    }
                    Ok(SdatIo::Exists(
                        storage
                            .metadata(path.mount(), path.relative())?
                            .is_some_and(|i| !i.is_directory),
                    ))
                })?,
            };
            self.sdat_io = Some(SdatPending { owner: owner.clone(), task });
        }
        let pending = self.sdat_io.as_mut().unwrap();
        ensure!(pending.owner == owner, "QLIE system data completion owner");
        let Some(result) = pending.task.try_take()? else {
            return Ok(false);
        };
        self.sdat_io = None;
        let ok = match result {
            SdatIo::Wrote => true,
            SdatIo::Read(Some(bytes)) => self.apply_system_data(h, m, &bytes)?,
            SdatIo::Read(None) => false,
            SdatIo::Exists(found) | SdatIo::Removed(found) => found,
        };
        if ok {
            m.result(0, Value::Int(1));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::Program;
    use crysirror_core::{
        Error,
        path::{Mount, VfsPath},
        service::{
            AudioRequest, ClientStorage, FileSystem, HostServices, LogReceipt, MemoryAssetReader,
            StorageMetadata,
        },
        state::{ClientId, Command},
        Result as CoreResult,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct MemStorage {
        files: Mutex<BTreeMap<String, Vec<u8>>>,
        assets: Mutex<BTreeMap<String, Vec<u8>>>,
    }
    impl ClientStorage for MemStorage {
        fn read(&self, path: &VfsPath) -> CoreResult<Vec<u8>> {
            let map = match path.mount() {
                Mount::Asset => &self.assets,
                _ => &self.files,
            };
            map.lock()
                .unwrap()
                .get(path.relative())
                .cloned()
                .ok_or(Error::NotFound)
        }
        fn open_asset(&self, path: &VfsPath) -> CoreResult<Arc<dyn crysirror_core::service::AssetReader>> {
            if path.mount() != Mount::Asset {
                return Err(Error::ReadOnly);
            }
            let bytes = self.read(path)?;
            Ok(Arc::new(MemoryAssetReader(bytes.into())))
        }
        fn open_read(&self, path: &VfsPath) -> CoreResult<Arc<dyn crysirror_core::service::AssetReader>> {
            let bytes = self.read(path)?;
            Ok(Arc::new(MemoryAssetReader(bytes.into())))
        }
        fn write_atomic(&self, path: &VfsPath, data: &[u8]) -> CoreResult<()> {
            self.files
                .lock()
                .unwrap()
                .insert(path.relative().to_owned(), data.to_vec());
            Ok(())
        }
        fn remove(&self, path: &VfsPath) -> CoreResult<()> {
            self.files
                .lock()
                .unwrap()
                .remove(path.relative())
                .map(|_| ())
                .ok_or(Error::NotFound)
        }
        fn list(&self, mount: Mount, _: &str) -> CoreResult<Vec<String>> {
            let map = match mount {
                Mount::Asset => &self.assets,
                _ => &self.files,
            };
            Ok(map.lock().unwrap().keys().cloned().collect())
        }
        fn metadata(&self, mount: Mount, relative: &str) -> CoreResult<Option<StorageMetadata>> {
            let map = match mount {
                Mount::Asset => &self.assets,
                _ => &self.files,
            };
            let files = map.lock().unwrap();
            Ok(files.get(relative).map(|b| StorageMetadata {
                is_directory: false,
                size: Some(b.len() as u64),
                created_ms: None,
                modified_ms: None,
                accessed_ms: None,
            }))
        }
    }

    struct MemHost {
        storage: Arc<MemStorage>,
        logs: Vec<String>,
    }
    impl FileSystem for MemHost {
        fn read(&mut self, _: ClientId, _: &VfsPath) -> CoreResult<Vec<u8>> {
            Err(Error::NotFound)
        }
        fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> CoreResult<()> {
            Ok(())
        }
    }
    impl HostServices for MemHost {
        fn now_ms(&self) -> u64 {
            0
        }
        fn submit(&mut self, _: ClientId, _: &[Command]) -> CoreResult<()> {
            Ok(())
        }
        fn submit_audio(&mut self, _: ClientId, _: AudioRequest) -> CoreResult<()> {
            Ok(())
        }
        fn storage(&mut self, _: ClientId) -> CoreResult<Arc<dyn ClientStorage>> {
            Ok(self.storage.clone())
        }
        fn append_log(&mut self, client: ClientId, text: &str) -> CoreResult<LogReceipt> {
            self.logs.push(text.to_owned());
            Ok(LogReceipt {
                client,
                sequence: self.logs.len() as u64,
            })
        }
    }

    fn test_vm_and_machine() -> (QlieVm, Machine) {
        let startup = Arc::new(Program::parse_text("startup.s", "@@Top\n").unwrap());
        let mut programs = BTreeMap::new();
        programs.insert("startup.s".into(), startup);
        let m = Machine::new(programs, "startup.s").unwrap();
        let vm = QlieVm::new(
            ClientId(1),
            crate::adapter::Config {
                script: "startup.s".into(),
                canvas: [800, 600],
                assets: BTreeMap::from([("startup.s".into(), "startup.s".into())]),
                parameters: Vec::new(),
                executable: None,
                loose_overrides: Vec::new(),
                unlock_gallery_logs: false,
                pc_system_data_path: None,
            },
        )
        .unwrap();
        (vm, m)
    }

    #[test]
    fn sdat_save_preserves_foreign_system_data_and_normalizes_case() {
        let (mut vm, mut m) = test_vm_and_machine();
        let storage = Arc::new(MemStorage::default());
        storage
            .files
            .lock()
            .unwrap()
            .insert("SystemData.dat".into(), b"IMOSYSDATA12".to_vec());
        let mut host = MemHost {
            storage: storage.clone(),
            logs: Vec::new(),
        };
        vm.system_data.foreign = true;

        assert!(vm.sdat_method(&mut host, &mut m, "s", &[]).unwrap());
        assert!(
            vm.sdat_method(&mut host, &mut m, "s", &[Value::Text("systemdata.dat".into())])
                .unwrap()
        );
        assert_eq!(
            storage.files.lock().unwrap().get("SystemData.dat").map(Vec::as_slice),
            Some(b"IMOSYSDATA12".as_slice())
        );
        assert!(!storage.files.lock().unwrap().contains_key("systemdata.dat"));
        assert_eq!(host.logs.len(), 2);

        // Non-foreign saves normalize lowercase request to SystemData.dat
        storage.files.lock().unwrap().remove("SystemData.dat");
        vm.system_data.foreign = false;
        while !vm
            .sdat_method(&mut host, &mut m, "s", &[Value::Text("systemdata.dat".into())])
            .unwrap()
        {
            std::thread::yield_now();
        }
        let files = storage.files.lock().unwrap();
        assert!(!files.contains_key("systemdata.dat"));
        assert!(files
            .get("SystemData.dat")
            .is_some_and(|b| b.starts_with(b"CrySirrorQLIEsd\0")));
    }

    #[test]
    fn native_overlay_loads_in_memory_without_touching_crysirror_saves() {
        let (mut base_vm, base_m) = test_vm_and_machine();
        base_vm.read_lines.insert(("scenario/ch1.s".into(), 42));
        let crysirror_bytes = base_vm.system_data_bytes(&base_m).unwrap();
        drop(base_vm);
        drop(base_m);

        let native_bytes = super::super::native_system_data::build_test_unicode_envelope(
            &[("ClearFlag", Value::Int(1)), ("TitleText", Value::Text("Unlocked".into()))],
            &[("cg\\ev01.png", 5)],
            &[("scenario/ch1.s@@end1", 9)],
            344815,
        );

        let storage = Arc::new(MemStorage::default());
        storage
            .files
            .lock()
            .unwrap()
            .insert("SystemData.dat".into(), crysirror_bytes.clone());
        let staged = std::env::temp_dir().join(format!(
            "crysirror-qlie-sdat-overlay-1-{}.dat",
            std::process::id()
        ));
        std::fs::write(&staged, &native_bytes).unwrap();

        let mut host = MemHost {
            storage: storage.clone(),
            logs: Vec::new(),
        };
        let (mut vm, mut m) = test_vm_and_machine();
        vm.config.pc_system_data_path = Some(staged.clone());
        while !vm.poll_system_data_boot(&mut host, &mut m).unwrap() {
            std::thread::yield_now();
        }
        let _ = std::fs::remove_file(&staged);

        assert!(vm.system_data.overlay_active);
        assert!(vm.read_lines.contains(&("scenario/ch1.s".into(), 42)));
        assert_eq!(m.eval("clearflag").unwrap().integer().unwrap(), 1);
        assert_eq!(m.eval("titletext").unwrap().text(), "Unlocked");
        assert_eq!(
            vm.objects["flog"].table.get("cg/ev01.png").map(String::as_str),
            Some("5")
        );
        assert_eq!(
            vm.objects["llog"].table.get("scenario/ch1.s@@end1").map(String::as_str),
            Some("9")
        );

        // Both periodic persistence and sdat\s must leave CrySirror's save intact.
        vm.persist_system_data(&mut host, &m, true).unwrap();
        assert!(vm.sdat_method(&mut host, &mut m, "s", &[]).unwrap());
        assert!(vm.sdat_method(&mut host, &mut m, "l", &[]).unwrap());
        assert_eq!(m.eval("clearflag").unwrap().integer().unwrap(), 1);
        assert_eq!(
            storage.files.lock().unwrap().get("SystemData.dat"),
            Some(&crysirror_bytes)
        );
    }

    #[test]
    fn native_overlay_preserves_local_settings_and_persists_config_txt() {
        let startup = Arc::new(Program::parse_text("startup.s", "@@Top\n").unwrap());
        let cfg_script = Arc::new(
            Program::parse_text(
                "script/config/value.s",
                "@@!ConfigValueInit\n\t\\svar,int,#CustomUiSlider\n",
            )
            .unwrap(),
        );
        let programs = BTreeMap::from([
            ("startup.s".into(), startup),
            ("script/config/value.s".into(), cfg_script),
        ]);

        // Seed local CrySirror save with user's local volume & custom slider settings.
        let (base_vm, mut base_m) = test_vm_and_machine();
        base_m
            .overlay_shared_bank(
                BTreeMap::from([
                    ("#mastervolume".into(), Value::Int(40)),
                    ("#customuislider".into(), Value::Int(7)),
                ]),
                BTreeMap::new(),
                BTreeMap::from([
                    ("#mastervolume".into(), "int".into()),
                    ("#customuislider".into(), "int".into()),
                ]),
                BTreeMap::new(),
            )
            .unwrap();
        let crysirror_bytes = base_vm.system_data_bytes(&base_m).unwrap();

        // PC SystemData.dat has different settings + unlock flags.
        let native_bytes = super::super::native_system_data::build_test_unicode_envelope(
            &[
                ("#MasterVolume", Value::Int(100)),
                ("#CustomUiSlider", Value::Int(99)),
                ("#ClearFlag_A", Value::Int(1)),
                ("#SystemVoiceEnable_Hero", Value::Int(1)),
            ],
            &[("cg\\ev01.png", 5)],
            &[],
            344815,
        );

        let storage = Arc::new(MemStorage::default());
        storage
            .files
            .lock()
            .unwrap()
            .insert("SystemData.dat".into(), crysirror_bytes.clone());
        let staged = std::env::temp_dir().join(format!(
            "crysirror-qlie-sdat-overlay-2-{}.dat",
            std::process::id()
        ));
        std::fs::write(&staged, &native_bytes).unwrap();

        let mut host = MemHost {
            storage: storage.clone(),
            logs: Vec::new(),
        };
        let mut m = Machine::new(programs, "startup.s").unwrap();
        let mut vm = QlieVm::new(
            ClientId(1),
            crate::adapter::Config {
                script: "startup.s".into(),
                canvas: [800, 600],
                assets: BTreeMap::from([("startup.s".into(), "startup.s".into())]),
                parameters: Vec::new(),
                executable: None,
                loose_overrides: Vec::new(),
                unlock_gallery_logs: false,
                pc_system_data_path: Some(staged.clone()),
            },
        )
        .unwrap();

        while !vm.poll_system_data_boot(&mut host, &mut m).unwrap() {
            std::thread::yield_now();
        }
        let _ = std::fs::remove_file(&staged);

        // Local settings are preserved; PC progress/unlocks are overlaid.
        assert_eq!(m.eval("#mastervolume").unwrap().integer().unwrap(), 40);
        assert_eq!(m.eval("#customuislider").unwrap().integer().unwrap(), 7);
        assert_eq!(m.eval("#clearflag_a").unwrap().integer().unwrap(), 1);
        assert_eq!(m.eval("#systemvoiceenable_hero").unwrap().integer().unwrap(), 1);

        // Config.txt changes still persist even while overlay_active skips SystemData.dat.
        let cfg = vm.objects.entry("cfg".into()).or_insert_with(|| Object {
            kind: "cfg".into(),
            layer: 1,
            gain: 1.,
            ..Default::default()
        });
        cfg.properties
            .insert("native/config_loaded".into(), vec![Value::Int(1)]);
        cfg.properties.insert("ms".into(), vec![Value::Int(12)]);

        vm.persist_system_data(&mut host, &m, true).unwrap();
        while !storage
            .files
            .lock()
            .unwrap()
            .contains_key("GameData/System/Config.txt")
        {
            std::thread::yield_now();
        }
        let cfg_bytes = storage
            .files
            .lock()
            .unwrap()
            .get("GameData/System/Config.txt")
            .unwrap()
            .clone();
        let units: Vec<u16> = cfg_bytes
            .strip_prefix(&[0xff, 0xfe])
            .unwrap()
            .chunks_exact(2)
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        let cfg_text = String::from_utf16(&units).unwrap();
        assert!(cfg_text.contains("MessageSpeed=12"), "unexpected config: {cfg_text}");
        assert_eq!(
            storage.files.lock().unwrap().get("SystemData.dat"),
            Some(&crysirror_bytes)
        );
    }
}
