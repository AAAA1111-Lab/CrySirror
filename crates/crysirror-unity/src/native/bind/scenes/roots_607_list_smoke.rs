// SPDX-License-Identifier: MPL-2.0
use crate::player::register;
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{service::{HostServices, InputFrame}, state::ClientId};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires exact original Linux Mono framework and authored root list fixture"]
fn unity607_scene_root_list_public_runtime() -> Result<()> {
    let fixture =
        PathBuf::from(std::env::var_os("UNITY_SCENE_ROOT_LIST_FIXTURE").context("fixture")?);
    let version = fixture
        .file_name()
        .and_then(|v| v.to_str())
        .context("version")?;
    ensure!(
        version == "6000.7.0f1",
        "requires the exact verified profile"
    );
    let state =
        PathBuf::from(std::env::var_os("UNITY_SCENE_ROOT_LIST_STATE").context("fresh state")?);
    std::fs::create_dir(&state)?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-owned-scene-root-lists","content_revision":"1",
        "assets":"game","canvas":[1280,720],
        "clients":[{"name":"game","adapter":"unity","game":"scene-root-list",
          "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut rt =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    rt.host.window_focused = Some(true);
    let until = Instant::now() + Duration::from_secs(15);
    while rt.poll_vm_preparations()? {
        ensure!(Instant::now() < until, "scene root Player boot timeout");
        std::thread::sleep(Duration::from_millis(2));
    }
    let logs = |rt: &crysirror_runtime::runtime::Runtime| -> Result<String> {
        Ok(rt
            .host
            .log_snapshot(ClientId(1))?
            .records
            .iter()
            .map(|m| m.message.as_str())
            .collect::<Vec<_>>()
            .join("\n"))
    };
    for _ in 0..10 {
        if let Err(error) = rt.tick_control(16, InputFrame::default()) {
            bail!(
                "{version} scene root Player tick: {error:#}\n{}",
                logs(&rt)?
            );
        }
    }
    let log = logs(&rt)?;
    let marks = log
        .lines()
        .filter_map(|line| line.strip_prefix("CRYS-ROOTLIST607:"))
        .collect::<Vec<_>>();
    ensure!(!log.contains("scene root list mismatch"), "{log}");
    ensure!(
        marks
            == [
                "before",
                "after",
                "exact-grow",
                "null-sink",
                "in-place-and-derived",
                "b-awake",
                "switch-list-owner",
                "empty-and-invalid-unchanged",
                "b-disable",
                "b-destroy",
                "retired-and-untouched",
                "live-refill"
            ],
        "{log}"
    );
    println!(
        "{version}: {} public caller-owned root list lifecycle markers: {}",
        marks.len(),
        marks.join(" -> ")
    );
    Ok(())
}
