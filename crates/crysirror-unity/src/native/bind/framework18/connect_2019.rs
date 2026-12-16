// SPDX-License-Identifier: MPL-2.0
//! The three UnityConnect URLs in Unity 2019.4's local player settings.
//! These are stored data, not network operations.
use super::{CONNECT, Field, Runtime, Shared, Value, auto, on};

const URLS: [(&str, &str); 3] = [
    ("eventOldUrl", "m_EventOldUrl"),
    ("eventUrl", "m_EventUrl"),
    ("configUrl", "m_ConfigUrl"),
];

fn url(vm: &Runtime, value: &Value) -> crate::native::R<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    let utf16 = vm.string_value(value)?;
    if utf16.len() <= 256 && utf16.iter().all(|&u| u < 128) {
        // 8c3030 -> 804990 fast path passes the managed UTF-16 count,
        // retaining embedded zero bytes in a short ASCII string.
        return Ok(String::from_utf16_lossy(&utf16));
    }
    // The long/non-ASCII route asks Mono for UTF-8, then measures it as
    // a C string at 8c3184. A zero code unit terminates that route.
    let mut utf8 = String::from_utf16(&utf16).unwrap_or_default();
    if let Some(end) = utf8.find('\0') {
        utf8.truncate(end);
    }
    Ok(utf8)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    // Retail getters 3a1f80/3a1fc0/3a1f20 read distinct class-310
    // strings; setters call the paired string assigners on the same singleton.
    for (name, field) in URLS {
        on(
            vm,
            e,
            CONNECT,
            &[&format!("get_{name}")],
            0,
            true,
            move |e, vm, _| {
                let (fields, _) = auto::static_fields(e, CONNECT)?;
                e.string(vm, fields.string(field).unwrap_or_default())
            },
        );
        on(
            vm,
            e,
            CONNECT,
            &[&format!("set_{name}")],
            1,
            true,
            move |e, vm, a| {
                let url = url(vm, &a[0])?;
                let _ = auto::static_fields(e, CONNECT)?;
                auto::store(e, CONNECT, None, field, Field::String(url))?;
                Ok(None)
            },
        );
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires locally installed KKS framework modules and globalgamemanagers"]
fn installed_kks_2019_connect_urls() -> anyhow::Result<()> {
    use crate::native::{assets::Files, bind, session, text};
    use crysirror_core::{
        Error, Result,
        path::{Mount, VfsPath},
        service::ClientStorage,
    };
    use std::{env, fs, path::PathBuf, sync::Arc};
    struct OnlySettings(Vec<u8>);
    impl ClientStorage for OnlySettings {
        fn read(&self, path: &VfsPath) -> Result<Vec<u8>> {
            if path.relative() == "Player_Data/globalgamemanagers" {
                Ok(self.0.clone())
            } else {
                Err(Error::NotFound)
            }
        }
        fn write_atomic(&self, _: &VfsPath, _: &[u8]) -> Result<()> {
            Err(Error::ReadOnly)
        }
        fn remove(&self, _: &VfsPath) -> Result<()> {
            Err(Error::ReadOnly)
        }
        fn list(&self, _: Mount, _: &str) -> Result<Vec<String>> {
            Ok(vec![])
        }
    }
    let dir = PathBuf::from(env::var_os("UNITY_MODULES_2019").unwrap());
    let mut vm = Runtime::with_game_config(Default::default());
    vm.load_assembly(&fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let module = vm.load_assembly(&fs::read(dir.join("UnityEngine.UnityConnectModule.dll"))?)?;
    let e = session::empty_engine("2019.4.9f1", [32, 32]);
    let storage = OnlySettings(fs::read(dir.parent().unwrap().join("globalgamemanagers"))?);
    *e.files()? = Files::new(Arc::new(storage), "Player_Data", Default::default());
    let loaded = e.files()?.player_file("globalgamemanagers")?;
    assert!(
        !e.files()?.files[loaded]
            .file
            .objects
            .iter()
            .any(|o| o.class_id == 310),
        "KKS fixture unexpectedly supplied settings class 310"
    );
    bind::install(&mut vm, &e);
    let get = |vm: &mut Runtime, key: &str| -> anyhow::Result<String> {
        let value = vm
            .invoke_static(module, CONNECT, &format!("get_{key}"), &[])?
            .unwrap();
        Ok(text(vm, &value)?)
    };
    let (original, source) = auto::static_fields(&e, CONNECT)?;
    assert!(
        source.is_none(),
        "the installed KKS profile has no serialized UnityConnect object"
    );
    for (name, field) in URLS {
        assert!(original.string(field).is_none());
        assert_eq!(get(&mut vm, name)?, "", "retail native constructor default");
    }
    for ((name, _), expected) in URLS.into_iter().zip([
        "old\0.local",
        "イベント\0.example",
        "different.config.local",
    ]) {
        let arg = e.string(&mut vm, expected)?.unwrap();
        vm.invoke_static(module, CONNECT, &format!("set_{name}"), &[arg])?;
    }
    assert_eq!(get(&mut vm, "eventOldUrl")?, "old\0.local");
    assert_eq!(get(&mut vm, "eventUrl")?, "イベント");
    assert_eq!(get(&mut vm, "configUrl")?, "different.config.local");
    vm.invoke_static(module, CONNECT, "set_eventUrl", &[Value::Null])?;
    assert_eq!(get(&mut vm, "eventUrl")?, "");
    assert_eq!(get(&mut vm, "eventOldUrl")?, "old\0.local");
    assert_eq!(get(&mut vm, "configUrl")?, "different.config.local");
    for n in [256, 257] {
        let input = format!("X\0{}", "X".repeat(n - 2));
        let arg = e.string(&mut vm, &input)?.unwrap();
        vm.invoke_static(module, CONNECT, "set_configUrl", &[arg])?;
        assert_eq!(
            get(&mut vm, "configUrl")?,
            if n == 256 { &input } else { "X" }
        );
    }
    Ok(())
}
