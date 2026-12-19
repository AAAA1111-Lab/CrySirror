// SPDX-License-Identifier: MPL-2.0
use super::*;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "Generate a profile with tools/lifecycle_smoke/lifecycle_smoke.py; set UNITY_LIFECYCLE_FIXTURE"]
fn standalone_mono_two_scene_lifecycle() -> Result<()> {
    let fixture = PathBuf::from(
        std::env::var_os("UNITY_LIFECYCLE_FIXTURE").context("UNITY_LIFECYCLE_FIXTURE")?,
    );
    let writable = fixture.join("adapter-test-state");
    fs::create_dir(&writable).context("fresh fixture state required (generate another fixture)")?;
    let mut vfs = crysirror_runtime::vfs::DiskVfs::new(&fixture, &writable)?;
    let client = ClientId(1);
    vfs.register(client, "unity", "lifecycle-smoke")?;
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
    let startup_markers: &[&str] = match engine.unity_version.as_str() {
        "2019.1.15f1" => &["assemblies.loaded", "before.splash"],
        "2019.2.23f1" | "2019.3.17f1" => {
            &["subsystem.registration", "assemblies.loaded", "before.splash"]
        }
        _ => &[],
    };
    ensure!(live.startup_callbacks == 2 + startup_markers.len() && live.receiver_count == 1);
    let (first, first_root) = {
        let w = engine.world()?;
        let handle = w.active_scene;
        let scene = w.scene(handle).context("initial scene")?;
        ensure!(scene.name == "First" && scene.build_index == 0 && scene.loaded);
        ensure!(scene.roots.len() == 1);
        (handle, scene.roots[0])
    };
    let mut trace = String::new();
    for frame in 1..=32 {
        trace.push_str(&live.update(frame * 16)?);
    }
    let markers: Vec<_> = trace
        .lines()
        .filter_map(|line| line.strip_prefix("CRYSLIFE:"))
        .collect();
    let expected: Vec<_> = startup_markers
        .iter()
        .copied()
        .chain(include_str!("../tools/lifecycle_smoke/expected.txt").lines())
        .collect();
    ensure!(markers == expected, "lifecycle markers differ:\n{trace}");
    let w = engine.world()?;
    ensure!(w.scene(first).is_none() && !w.objects.contains_key(&first_root));
    let second = w
        .scene(w.active_scene)
        .context("replacement active scene")?;
    ensure!(
        w.scenes.len() == 1 && second.loaded && second.name == "Second" && second.build_index == 1
    );
    ensure!(second.roots.len() == 1 && w.active_in_hierarchy(second.roots[0]));
    ensure!(live.frame == 32);
    println!("{}: {}", engine.unity_version, markers.join(" → "));
    Ok(())
}
