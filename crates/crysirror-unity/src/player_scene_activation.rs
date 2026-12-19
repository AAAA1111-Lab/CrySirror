// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "generate a profile using tools/lifecycle_smoke/activation_fixture.py; set UNITY_ACTIVATION_FIXTURE"]
fn standalone_mono_activation_stalls_queued_unload() -> Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_ACTIVATION_FIXTURE").context("UNITY_ACTIVATION_FIXTURE")?,
    );
    let state = fixture.join("activation-adapter-state");
    fs::create_dir(&state).context("use a fresh fixture for each run")?;
    let mut vfs = crysirror_runtime::vfs::DiskVfs::new(&fixture, &state)?;
    let client = ClientId(1);
    vfs.register(client, "unity", "activation-smoke")?;
    let config = Config {
        data_dir: "CrySirrorLifecycleSmoke_Data".to_owned(),
        backend: Backend::Mono,
        canvas: Some([320, 180]),
    };
    let boot = prepare(config, vfs.storage(client)?, Cancellation::default())?;
    let mut live = Live::start(boot, 0)?;
    let engine = live
        .session
        .as_ref()
        .context("native Mono session")?
        .engine
        .clone();
    let (first_scene, first_root) = {
        let world = engine.world()?;
        let id = world.active_scene;
        let first = world.scene(id).context("First scene")?;
        ensure!(first.name == "First" && first.roots.len() == 1);
        (id, first.roots[0])
    };
    let mut output = String::new();
    for frame in 1..=64 {
        output.push_str(&live.update(frame * 16)?);
    }
    let markers: Vec<_> = output
        .lines()
        .filter_map(|line| line.split_once("CRYSHOLD:").map(|(_, value)| value.trim()))
        .collect();
    let expected = [
        "last.scene.rejected",
        "load.held.queued",
        "load.at.0.9",
        "last.scene.still.rejected.while.held",
        "anchor.loaded",
        "unload.queued",
        "first.updated.four.frames.while.unload.queued",
        "load.released",
        "second.awake",
        "second.enable",
        "load.completed",
        "first.disable",
        "first.destroy",
        "unload.completed",
        "second.start",
        "second.update",
        "pass",
    ];
    // Startup of B may interleave with teardown of A; require causal order,
    // not a fixed wall-clock frame count or an exact total ordering.
    ensure!(
        markers.len() == expected.len(),
        "activation markers: {markers:?}\n{output}"
    );
    for marker in expected {
        ensure!(
            markers.iter().filter(|&&m| m == marker).count() == 1,
            "missing or repeated {marker}: {markers:?}"
        );
    }
    let position = |name| markers.iter().position(|marker| *marker == name).unwrap();
    for chain in [
        &[
            "last.scene.rejected",
            "load.held.queued",
            "load.at.0.9",
            "last.scene.still.rejected.while.held",
            "anchor.loaded",
            "unload.queued",
            "first.updated.four.frames.while.unload.queued",
            "load.released",
            "second.awake",
            "second.enable",
            "load.completed",
            "first.disable",
            "first.destroy",
            "unload.completed",
            "pass",
        ][..],
        &["second.enable", "second.start", "second.update", "pass"],
    ] {
        ensure!(
            chain.windows(2).all(|w| position(w[0]) < position(w[1])),
            "activation order: {markers:?}"
        );
    }
    let world = engine.world()?;
    ensure!(world.scene(first_scene).is_none() && !world.objects.contains_key(&first_root));
    ensure!(
        world
            .scene(world.active_scene)
            .is_some_and(|s| s.name == "Second" && s.loaded)
    );
    ensure!(
        world.scenes.len() == 2
            && world
                .scenes
                .iter()
                .any(|s| s.name == "HoldAnchor" && s.loaded)
    );
    println!("{}: {}", engine.unity_version, markers.join(" → "));
    Ok(())
}
