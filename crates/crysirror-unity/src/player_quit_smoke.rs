// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore = "Generate a synthetic player with tools/lifecycle_smoke/quit_fixture.py; set UNITY_QUIT_FIXTURE"]
fn native_guest_quit_broadcasts_before_halt() -> Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_QUIT_FIXTURE").context("UNITY_QUIT_FIXTURE")?);
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.join("fixture-manifest.json"))?)?;
    let version = manifest["version"].as_str().context("fixture version")?;
    let state = fixture.join("quit-adapter-state");
    fs::create_dir(&state).context("fresh fixture state required")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-quit", "content_revision":"1", "assets":"game",
        "canvas":[320,180],
        "clients":[{"name":"game","adapter":"unity","game":"quit-fixture",
                    "config":{"data_dir":"CrySirrorLifecycleSmoke_Data","backend":"mono"}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut runtime =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    let until = Instant::now() + Duration::from_secs(15);
    while runtime.poll_vm_preparations()? {
        ensure!(Instant::now() < until, "quit fixture boot timed out");
        std::thread::sleep(Duration::from_millis(2));
    }
    for _ in 0..32 {
        runtime.tick_control(16, InputFrame::default())?;
        if runtime.vm_sessions_halted() {
            break;
        }
    }
    let logs = runtime.host.log_snapshot(ClientId(1))?;
    let trace: Vec<_> = logs
        .records
        .iter()
        .flat_map(|r| r.message.lines())
        .collect();
    let markers: Vec<_> = trace
        .iter()
        .filter_map(|s| s.strip_prefix("CRYSQUIT:"))
        .collect();
    ensure!(
        runtime.vm_sessions_halted(),
        "expected a real Halted result; logs {trace:#?}"
    );
    let position = |name: &str| -> Result<usize> {
        let mut found = markers.iter().enumerate().filter(|(_, m)| **m == name);
        let (i, _) = found
            .next()
            .with_context(|| format!("missing {name}: {trace:#?}"))?;
        ensure!(found.next().is_none(), "duplicate {name}: {trace:#?}");
        Ok(i)
    };
    let order = |a: &str, b: &str| -> Result<()> {
        ensure!(
            position(a)? < position(b)?,
            "wrong order {a}, {b}: {trace:#?}"
        );
        Ok(())
    };
    let modern = matches!(version, "2018.2.21f1" | "2019.4.9f1");
    let terminal = if modern { "quitting" } else { "second.disable" };
    order("first.unloaded.normally", "first.reloaded.disabled")?;
    order("first.reloaded.disabled", "request.1.returned")?;
    for scene in ["first", "second"] {
        let first = format!("{scene}.quit.1");
        let second = format!("{scene}.quit.2");
        order("request.1.returned", &first)?;
        order(&first, "continued.after.veto")?;
        order("continued.after.veto", "request.2.returned")?;
        order("request.2.returned", &second)?;
        order(&second, terminal)?;
    }
    if modern {
        for scene in ["first", "second"] {
            order(&format!("{scene}.quit.1"), "wants.veto")?;
            order(&format!("{scene}.quit.2"), "wants.allow")?;
        }
        order("wants.veto", "continued.after.veto")?;
        order("wants.allow", "quitting")?;
        order("quitting", "second.disable")?;
        order("quitting", "first.destroy")?;
    } else {
        order("second.quit.1", "legacy.cancel")?;
        order("legacy.cancel", "continued.after.veto")?;
    }
    order("second.disable", "second.destroy")?;
    position("first.destroy")?;
    ensure!(
        !markers.iter().any(|m| m.starts_with("FAIL.")),
        "{trace:#?}"
    );
    ensure!(
        markers.len() == if modern { 15 } else { 13 },
        "unexpected markers: {trace:#?}"
    );
    ensure!(
        trace
            .iter()
            .filter(|entry| entry.contains("expected quit callback exception"))
            .count()
            == 1,
        "{trace:#?}"
    );
    let state = runtime.inspect();
    let native = &state["sessions"][0]["native"];
    ensure!(
        native["requested_exit_code"] == if version.starts_with("2019.") { 7 } else { 0 },
        "{native}"
    );
    let frame = native["frame"].as_i64().context("halted player frame")?;
    ensure!((1..32).contains(&frame), "expected early player halt");
    // Runtime must neither tick a halted vm nor replay its messages.
    for _ in 0..3 {
        runtime.tick_control(16, InputFrame::default())?;
    }
    ensure!(runtime.inspect()["sessions"][0]["native"] == *native);
    ensure!(runtime.host.log_snapshot(ClientId(1))?.records.len() == logs.records.len());
    println!(
        "{version}: stopped at frame {frame}, guest requested {}; {}",
        native["requested_exit_code"],
        markers.join(" → ")
    );
    Ok(())
}
