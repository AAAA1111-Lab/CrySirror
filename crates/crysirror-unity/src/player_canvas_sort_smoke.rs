// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore = "exact original Linux Mono Player assemblies and authored Canvas sorting scene"]
fn unity_mono_canvas_sort_reaches_public_runtime() -> Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_CANVAS_SORT_FIXTURE").context("UNITY_CANVAS_SORT_FIXTURE")?,
    );
    let state = PathBuf::from(
        std::env::var_os("UNITY_CANVAS_SORT_STATE").context("UNITY_CANVAS_SORT_STATE")?,
    );
    std::fs::create_dir(&state).context("require fresh runtime state")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-canvas-sort", "content_revision":"1",
        "assets":"game", "canvas":[1280,720],
        "clients":[{"name":"game","adapter":"unity","game":"canvas-sort",
            "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut rt =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    rt.host.window_focused = Some(true);
    let until = Instant::now() + Duration::from_secs(15);
    while rt.poll_vm_preparations()? {
        ensure!(
            Instant::now() < until,
            "Canvas sorting Player boot timed out"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    for _ in 0..4 {
        rt.tick_control(16, InputFrame::default())?;
    }
    let log = rt
        .host
        .log_snapshot(ClientId(1))?
        .records
        .iter()
        .map(|r| r.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let markers = log
        .lines()
        .filter_map(|l| l.strip_prefix("CRYS-CANVASSORT:"))
        .collect::<Vec<_>>();
    ensure!(
        markers
            == [
                "before",
                "awake.driver",
                "enable.driver",
                "after",
                "start.driver",
                "root-and-inherited",
                "nested.changed",
                "leaf.changed",
                "overridden-and-signed",
                "nested.changed",
                "leaf.changed",
                "nested.changed",
                "leaf.changed",
                "latent-value-and-scoped-notify",
            ],
        "original Canvas sorting public route differs: {log}"
    );
    println!(
        "{:?}: {} persisted Canvas sorting Player markers",
        fixture.file_name(),
        markers.len()
    );
    Ok(())
}
