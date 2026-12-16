// SPDX-License-Identifier: MPL-2.0
//! Configured values of the retail legacy Network and MasterServer managers.
//! Configuring them does not contact a service or simulate a connection.
use super::*;

const MASTER: &str = "UnityEngine.MasterServer";

pub(super) struct Settings {
    minimum_view_ids: i32,
    // Separate pool quota read at RVA 50315D, not the allocation cursor.
    pool_target: i32,
    log_level: i32,
    proxy_port: u16,
    proxy_password: String,
    incoming_password: Vec<u8>,
    use_proxy: bool,
    master_port: u16,
    master_update_rate: i32,
    dedicated_server: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            minimum_view_ids: 100, // 4EE2E5
            pool_target: 100,      // 4EE0EB → 5004E5 (+0x228 + 0x4c)
            log_level: 0,          // 4FA750
            proxy_port: 10746,     // 4EE36D
            proxy_password: String::new(),
            incoming_password: Vec::new(),
            use_proxy: false,        // 4EE394
            master_port: 23466,      // 4EDDEB
            master_update_rate: 10,  // 4EDE26
            dedicated_server: false, // 4EDE30
        }
    }
}

fn configured_text(vm: &Runtime, value: &Value) -> R<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    let text = vm.string_value(value)?;
    if text.first() == Some(&0) {
        return Ok(String::new());
    }
    Ok(String::from_utf16(&text).unwrap_or_default())
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, config: &Arc<Mutex<Configuration>>) {
    // State offsets and native widths are distinct for each property.
    macro_rules! prop {
        ($owner:expr, $property:literal, $get:expr, $set:expr) => {{
            let read = config.clone();
            on(
                vm,
                e,
                $owner,
                &[concat!("get_", $property)],
                0,
                true,
                move |_, _, _| {
                    let config = lock(&read, "legacy network configuration")?;
                    Ok(Some(Value::I32($get(&config.settings))))
                },
            );
            let write = config.clone();
            on(
                vm,
                e,
                $owner,
                &[concat!("set_", $property)],
                1,
                true,
                move |_, _, a| {
                    let v = a[0].as_i32()?;
                    let mut config = lock(&write, "legacy network configuration")?;
                    $set(&mut config.settings, v);
                    Ok(None)
                },
            );
        }};
    }
    // 64BB70 / 64BBF0 writes both fields with no clamp.
    prop!(
        NETWORK,
        "minimumAllocatableViewIDs",
        |s: &Settings| s.minimum_view_ids,
        |s: &mut Settings, v| {
            s.minimum_view_ids = v;
            s.pool_target = v;
        }
    );
    // 64F1A0 / 64F1F0 raw enum stored at 0x220.
    prop!(
        NETWORK,
        "logLevel",
        |s: &Settings| s.log_level,
        |s: &mut Settings, v| s.log_level = v
    );
    // 64C350 / 64C370 and 64C3C0 / 64C430.
    prop!(
        NETWORK,
        "proxyPort",
        |s: &Settings| i32::from(s.proxy_port),
        |s: &mut Settings, v| s.proxy_port = v as u16
    );
    prop!(
        NETWORK,
        "useProxy",
        |s: &Settings| i32::from(s.use_proxy),
        |s: &mut Settings, v| s.use_proxy = v != 0
    );
    // 64C450 / 64C530, native manager +0x430. This is only the configured
    // credential, not authentication or a live connection. The original
    // native string converter preserves interior/trailing NUL, but null,
    // a leading NUL or malformed UTF-16 yields an empty string.
    let read = config.clone();
    on(
        vm,
        e,
        NETWORK,
        &["get_proxyPassword"],
        0,
        true,
        move |e, vm, _| {
            let cfg = lock(&read, "legacy network configuration")?;
            e.string(vm, &cfg.settings.proxy_password)
        },
    );
    let write = config.clone();
    on(
        vm,
        e,
        NETWORK,
        &["set_proxyPassword"],
        1,
        true,
        move |_, vm, a| {
            let password = configured_text(vm, &a[0])?;
            lock(&write, "legacy network configuration")?
                .settings
                .proxy_password = password;
            Ok(None)
        },
    );
    // 64EF80 → 4F1560 → BFF880 reads the retained bytes; a truncated UTF-8
    // character makes the original managed string conversion return empty.
    let read = config.clone();
    on(
        vm,
        e,
        NETWORK,
        &["get_incomingPassword"],
        0,
        true,
        move |e, vm, _| {
            let cfg = lock(&read, "legacy network configuration")?;
            e.string(
                vm,
                std::str::from_utf8(&cfg.settings.incoming_password).unwrap_or_default(),
            )
        },
    );
    // 64F040 → 4FD3B0 → C08F84 copies up to 255 UTF-8 bytes. This
    // property is local configuration only; it does not start or authenticate
    // a connection and is separate from the proxy credential.
    let write = config.clone();
    on(
        vm,
        e,
        NETWORK,
        &["set_incomingPassword"],
        1,
        true,
        move |_, vm, a| {
            let password = configured_text(vm, &a[0])?;
            let bytes = &password.as_bytes()[..password.len().min(255)];
            lock(&write, "legacy network configuration")?
                .settings
                .incoming_password = bytes.to_vec();
            Ok(None)
        },
    );
    // 64CF40 / 64CF60, 64D700 / 64D720 and 64D740 / 64D760.
    prop!(
        MASTER,
        "port",
        |s: &Settings| i32::from(s.master_port),
        |s: &mut Settings, v| s.master_port = v as u16
    );
    prop!(
        MASTER,
        "updateRate",
        |s: &Settings| s.master_update_rate,
        |s: &mut Settings, v| s.master_update_rate = v
    );
    prop!(
        MASTER,
        "dedicatedServer",
        |s: &Settings| i32::from(s.dedicated_server),
        |s: &mut Settings, v| s.dedicated_server = v != 0
    );
}

#[cfg(test)]
#[test]
#[ignore = "Requires retail UNITY_MODULES_2017 and UNITY_LEGACY_NETWORK_OPTIONS output"]
fn ec2017_legacy_network_options_match_retail() -> anyhow::Result<()> {
    use crate::native::{bind, session};
    use anyhow::Context;
    use std::{env, fs, path::PathBuf};
    let p = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?);
    let oracle = fs::read_to_string(
        env::var_os("UNITY_LEGACY_NETWORK_OPTIONS").context("UNITY_LEGACY_NETWORK_OPTIONS")?,
    )?;
    let mut vm = Runtime::with_game_config(Default::default());
    let asm = vm.load_assembly(&fs::read(p.join("UnityEngine.CoreModule.dll"))?)?;
    bind::install(&mut vm, &session::empty_engine(VERSION, [640, 480]));
    let mut cases = 0;
    for line in oracle.lines() {
        let row: Vec<_> = line.split_whitespace().collect();
        let owner = format!("UnityEngine.{}", row[1]);
        let get = format!("get_{}", row[2]);
        let expected = match row.as_slice() {
            ["D", _, _, out] => out.parse::<i32>()?,
            ["S", _, property, input, out] => {
                let set = format!("set_{property}");
                vm.invoke_static(asm, &owner, &set, &[Value::I32(input.parse::<i32>()?)])?;
                out.parse::<i32>()?
            }
            _ => anyhow::bail!("invalid retail row {line}"),
        };
        let result = vm
            .invoke_static(asm, &owner, &get, &[])?
            .context("option value")?;
        assert_eq!(result.as_i32()?, expected, "{line}");
        cases += 1;
    }
    assert_eq!(cases, 65);
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "Requires retail UNITY_MODULES_2017 and UNITY_LEGACY_PROXY_PASSWORD output"]
fn ec2017_legacy_network_proxy_password_matches_retail() -> anyhow::Result<()> {
    use crate::native::{bind, session};
    use anyhow::Context;
    use std::{env, fs, path::PathBuf};

    let dir = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?);
    let oracle = fs::read_to_string(
        env::var_os("UNITY_LEGACY_PROXY_PASSWORD").context("UNITY_LEGACY_PROXY_PASSWORD")?,
    )?;
    let dll = fs::read(dir.join("UnityEngine.CoreModule.dll"))?;
    let make = || -> anyhow::Result<_> {
        let mut vm = Runtime::with_game_config(Default::default());
        let module = vm.load_assembly(&dll)?;
        bind::install(&mut vm, &session::empty_engine(VERSION, [640, 480]));
        Ok((vm, module))
    };
    let (mut vm, module) = make()?;
    let encode = |s: &str| Some(s.encode_utf16().collect::<Vec<_>>());
    let cases = [
        None,
        encode(""),
        encode("abc"),
        encode(" A \r\n! "),
        encode("a\0b"),
        encode("\0ab"),
        encode("ab\0"),
        encode("日本语🙂"),
        encode("é"),
        Some(vec![0xd800]),
        Some(vec![0xdcff]),
        Some(vec![b'a' as u16, 0xd800, b'Z' as u16]),
        encode("ABCDEFGHIJKLMNOPQRSTWXYZ0123456789"),
        encode(&"a".repeat(511)),
        encode(&"界".repeat(128)),
    ];
    let read = |vm: &mut Runtime, name: &str| -> anyhow::Result<String> {
        let s = vm
            .invoke_static(module, NETWORK, "get_proxyPassword", &[])?
            .context("Network.proxyPassword")?;
        let output = if s.is_null() {
            "null".to_owned()
        } else {
            let codepoints = vm.string_value(&s)?;
            if codepoints.is_empty() {
                "-".to_owned()
            } else {
                codepoints.iter().map(|u| format!("{u:04x}")).collect()
            }
        };
        let active = vm
            .invoke_static(module, NETWORK, "get_useProxy", &[])?
            .context("Network.useProxy")?
            .as_i32()?
            != 0;
        Ok(format!(
            "{name} {output} {}",
            if active { "True" } else { "False" }
        ))
    };
    let mut rows = vec![read(&mut vm, "default")?];
    for (i, input) in cases.into_iter().enumerate() {
        let v = match input {
            Some(v) => Value::Object(vm.string_utf16(v)?),
            None => Value::Null,
        };
        vm.invoke_static(module, NETWORK, "set_proxyPassword", &[v])?;
        rows.push(read(&mut vm, &i.to_string())?);
    }
    let v = Value::Object(vm.string("again")?);
    vm.invoke_static(module, NETWORK, "set_proxyPassword", &[v])?;
    for (name, enabled) in [("toggleOn", 1), ("toggleOff", 0)] {
        vm.invoke_static(module, NETWORK, "set_useProxy", &[Value::I32(enabled)])?;
        rows.push(read(&mut vm, name)?);
    }
    let (mut second, _) = make()?;
    assert_eq!(read(&mut second, "default")?, rows[0]);
    assert_eq!(rows, oracle.lines().collect::<Vec<_>>());
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "Requires retail UNITY_MODULES_2017 and UNITY_LEGACY_INCOMING_PASSWORD output"]
fn ec2017_legacy_network_incoming_password_matches_retail() -> anyhow::Result<()> {
    use crate::native::{bind, session};
    use anyhow::Context;
    use std::{env, fs, path::PathBuf};

    let dir = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?);
    let oracle = fs::read_to_string(
        env::var_os("UNITY_LEGACY_INCOMING_PASSWORD").context("UNITY_LEGACY_INCOMING_PASSWORD")?,
    )?;
    let dll = fs::read(dir.join("UnityEngine.CoreModule.dll"))?;
    let make = || -> anyhow::Result<_> {
        let mut vm = Runtime::with_game_config(Default::default());
        let module = vm.load_assembly(&dll)?;
        bind::install(&mut vm, &session::empty_engine(VERSION, [640, 480]));
        Ok((vm, module))
    };
    let (mut vm, module) = make()?;
    let (mut other_vm, other_module) = make()?;
    let encode = |s: &str| Some(s.encode_utf16().collect::<Vec<_>>());
    // Synthetic data only; no real credential is read.
    let cases = [
        None,
        encode(""),
        encode("abc"),
        encode(" A \r\n! "),
        encode("a\0b"),
        encode("\0ab"),
        encode("ab\0"),
        encode("日本语🙂"),
        encode("é"),
        Some(vec![0xd800]),
        Some(vec![0xdcff]),
        Some(vec![b'a' as u16, 0xd800, b'Z' as u16]),
        encode(&"q".repeat(254)),
        encode(&"x".repeat(255)),
        encode(&"y".repeat(256)),
        encode(&"z".repeat(1024)),
        encode(&"界".repeat(85)),
        encode(&"界".repeat(86)),
        encode(&format!("{}界", "k".repeat(254))),
        encode(&format!("{}界", "k".repeat(253))),
        encode(&format!("{}界", "k".repeat(252))),
        encode(&format!("{}🙂", "k".repeat(252))),
        encode(&format!("{}🙂", "k".repeat(251))),
        encode(&format!("{}\0X", "k".repeat(254))),
        None,
        encode("last"),
    ];
    let get = |vm: &mut Runtime, module, name| -> anyhow::Result<String> {
        let value = vm.invoke_static(module, NETWORK, name, &[])?.context(name)?;
        if value.is_null() {
            return Ok("null".to_owned());
        }
        let units = vm.string_value(&value)?;
        Ok(if units.is_empty() {
            "-".to_owned()
        } else {
            units.iter().map(|c| format!("{c:04x}")).collect()
        })
    };
    let mut lines = oracle.lines().map(str::split_whitespace);
    assert_eq!(
        lines.next().context("version row")?.collect::<Vec<_>>(),
        ["unity", VERSION],
    );
    let defaults = lines.next().context("default row")?.collect::<Vec<_>>();
    let default = get(&mut vm, module, "get_incomingPassword")?;
    assert_eq!(defaults, ["default", default.as_str(), "Disconnected"]);

    let proxy = Value::Object(vm.string("fixture-only")?);
    vm.invoke_static(module, NETWORK, "set_proxyPassword", &[proxy])?;
    for (i, input) in cases.into_iter().enumerate() {
        let v = match input {
            Some(v) => Value::Object(vm.string_utf16(v)?),
            None => Value::Null,
        };
        vm.invoke_static(module, NETWORK, "set_incomingPassword", &[v])?;
        let got = get(&mut vm, module, "get_incomingPassword")?;
        let proxy = get(&mut vm, module, "get_proxyPassword")?;
        let row = lines.next().context("fixture row")?.collect::<Vec<_>>();
        assert_eq!(
            row,
            [i.to_string().as_str(), got.as_str(), "Disconnected", proxy.as_str()],
        );
        assert_eq!(
            get(&mut other_vm, other_module, "get_incomingPassword")?,
            default,
        );
        assert_eq!(get(&mut other_vm, other_module, "get_proxyPassword")?, "-");
    }
    assert!(lines.next().is_none());
    Ok(())
}
