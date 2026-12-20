// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[test]
#[ignore = "exact original Linux Mono Player libraries and authored CanvasGroup subtree"]
fn unity_mono_canvas_group_reaches_public_runtime() -> Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_CANVAS_GROUP_FIXTURE").context("UNITY_CANVAS_GROUP_FIXTURE")?,
    );
    let state = PathBuf::from(
        std::env::var_os("UNITY_CANVAS_GROUP_STATE").context("UNITY_CANVAS_GROUP_STATE")?,
    );
    std::fs::create_dir(&state).context("fresh runtime state required")?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-canvas-group", "content_revision":"1",
        "assets":"game", "canvas":[1280,720],
        "clients":[{"name":"game","adapter":"unity","game":"canvas-group",
            "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    register(&mut registry)?;
    let mut rt =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &fixture, &state, registry)?;
    rt.host.window_focused = Some(true);
    let until = Instant::now() + Duration::from_secs(15);
    while rt.poll_vm_preparations()? {
        ensure!(Instant::now() < until, "CanvasGroup Player boot timed out");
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
        .filter_map(|l| l.strip_prefix("CRYS-CANVASGROUP:"))
        .collect::<Vec<_>>();
    ensure!(
        markers
            == [
                "before",
                "awake.driver",
                "enable.driver",
                "after",
                "start.driver",
                "original-serialized-values",
                "root.changed",
                "child.changed",
                "root.changed",
                "child.changed",
                "clamp-and-no-op",
                "root.changed",
                "child.changed",
                "root.changed",
                "child.changed",
                "child.changed",
                "flags-not-coupled",
                "disabled-and-unrelated",
            ],
        "original CanvasGroup public route differs: {log}"
    );
    println!(
        "{:?}: {} persisted Player markers and local CanvasGroup broadcasts",
        fixture.file_name(),
        markers.len()
    );
    Ok(())
}
