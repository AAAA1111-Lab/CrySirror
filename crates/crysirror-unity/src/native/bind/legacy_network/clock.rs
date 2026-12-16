// SPDX-License-Identifier: MPL-2.0
//! Unity 2017's standalone legacy Network.time property.

use super::{NETWORK, on};
use crate::native::{Shared, host, math::put};
use crysirror_dotnet::clr::{Runtime, Value};
use crysirror_runtime::monotonic_time::host_monotonic_millis;

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    // Retail 64BB50 → 4F1E30 → BF92DC reads a host monotonic clock,
    // truncates to whole ms, and writes seconds to the double out parameter.
    // This read does not connect a peer, obtain a server clock, or step a frame.
    on(
        vm,
        e,
        NETWORK,
        &["Internal_GetTime"],
        1,
        true,
        |_, vm, a| {
            let millis =
                host_monotonic_millis().ok_or_else(|| host("invalid host monotonic time"))?;
            put(vm, &a[0], Value::F64(millis as f64 / 1_000.0))?;
            Ok(None)
        },
    );
}

#[cfg(test)]
#[test]
#[ignore = "Requires the installed retail Unity 2017 managed assemblies"]
fn ec2017_legacy_network_time_follows_the_unscaled_host_clock() -> anyhow::Result<()> {
    use crate::native::{bind, session};
    use anyhow::Context;
    use std::{env, fs, path::PathBuf, thread, time::Duration};

    let dir = PathBuf::from(env::var_os("UNITY_MODULES_2017").context("UNITY_MODULES_2017")?);
    let dll = fs::read(dir.join("UnityEngine.CoreModule.dll"))?;
    let engine = session::empty_engine(super::VERSION, [640, 480]);
    let mut vm = Runtime::with_game_config(Default::default());
    let core = vm.load_assembly(&dll)?;
    bind::install(&mut vm, &engine);

    let time_type = "UnityEngine.Time";
    vm.invoke_static(core, time_type, "set_timeScale", &[Value::F32(0.0)])?;
    assert_eq!(
        vm.invoke_static(core, time_type, "get_timeScale", &[])?,
        Some(Value::F32(0.0)),
    );
    let frame = vm.invoke_static(core, time_type, "get_frameCount", &[])?;

    let mut samples = Vec::new();
    for i in 0..48 {
        let before = host_monotonic_millis().context("clock before call")?;
        let Some(Value::F64(seconds)) = vm.invoke_static(core, NETWORK, "get_time", &[])? else {
            anyhow::bail!("retail managed wrapper did not return a double");
        };
        let after = host_monotonic_millis().context("clock after call")?;
        let millis = (seconds * 1_000.0).round() as u64;
        assert_eq!(seconds, millis as f64 / 1_000.0);
        assert!((before..=after).contains(&millis));
        if let Some(previous) = samples.last() {
            assert!(*previous <= millis);
            if i % 8 == 0 {
                assert!(millis - previous >= 33);
            }
        }
        samples.push(millis);
        if i % 8 == 7 && i != 47 {
            thread::sleep(Duration::from_millis(35));
        }
    }
    assert_eq!(
        vm.invoke_static(core, time_type, "get_frameCount", &[])?,
        frame,
    );
    eprintln!(
        "retail Unity Network.get_time: {} bracketed readings, {} ms progression with paused game time and no frame advance",
        samples.len(),
        samples.last().unwrap() - samples[0],
    );
    Ok(())
}
