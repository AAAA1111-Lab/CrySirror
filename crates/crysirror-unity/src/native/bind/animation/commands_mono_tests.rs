// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    PPtr, managed,
    native::{
        bind::{
            self,
            animation::{parameters::verified_linux_animation, update},
            core::{add_component, create_game_object},
        },
        lifecycle, session,
    },
};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_ANIMATOR_PLAY_FIXTURE")
            .context("exact Animator explicit play fixture root")?,
    ))
}
struct StateDir(PathBuf);
impl StateDir {
    fn new() -> Result<Self> {
        let p = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-animator-play-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        std::fs::create_dir(&p)?;
        Ok(Self(p))
    }
}
impl Drop for StateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "requires exact Linux original Animator modules plus authored two-layer active controller"]
fn unity_mono_animator_play_public_player() -> Result<()> {
    let root = fixture()?;
    let state = StateDir::new()?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-owned-animator-play","content_revision":"1","assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"animator-play-fixture",
                    "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[640,480]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    crate::player::register(&mut registry)?;
    let mut rt = crysirror_runtime::runtime::Runtime::with_asset_root(
        project,
        &root.join("1"),
        &state.0,
        registry,
    )?;
    rt.host.window_focused = Some(true);
    let deadline = Instant::now() + Duration::from_secs(15);
    while rt.poll_vm_preparations()? {
        ensure!(
            Instant::now() < deadline,
            "Animator Player bootstrap timeout"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    for i in 0..27 {
        rt.tick_control(16, InputFrame::default())
            .with_context(|| format!("{root:?}, frame {i}"))?;
    }
    let text = rt
        .host
        .log_snapshot(ClientId(1))?
        .records
        .into_iter()
        .map(|r| r.message)
        .collect::<Vec<_>>()
        .join("\n");
    let markers = text
        .lines()
        .filter_map(|r| r.strip_prefix("CRYS-ANIMATOR-PLAY:"))
        .collect::<Vec<_>>();
    assert_eq!(
        markers,
        [
            "awake",
            "controller-ready",
            "play-requests-deferred",
            "normalized-versus-seconds-real-pose",
            "same-state-default-retains-clock",
            "zero-hash-and-first-matching-layer",
            "crossfade-requests-deferred",
            "real-source-and-next-preserved",
            "different-fade-durations-observed",
            "both-fades-finish",
            "default-crossfade-versus-fixed-zero",
            "default-new-state-starts-at-zero",
        ],
        "{text}"
    );
    ensure!(!text.contains("Animator play mismatch:"), "{text}");
    println!("{root:?}: {}", markers.join(" -> "));
    Ok(())
}

#[test]
#[ignore = "requires three verified original Linux Mono modules and authored controller clips"]
fn unity_mono_animator_play_owned_queue_and_exact_phase() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|p| p.to_str())
        .context("release key")?;
    let dir = root.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for name in ["SharedInternals", "ManagedKernel", "Scripting", "Core"] {
        let p = dir.join(format!("UnityEngine.{name}Module.dll"));
        if p.is_file() {
            vm.load_assembly(&std::fs::read(p)?)?;
        }
    }
    let asm = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.AnimationModule.dll"))?)?;
    let e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "animator-play-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    let level = e.files()?.player_file("level0")?;
    let play = vm.find_method(asm, ANIMATOR, "Play_Injected", 4)?;
    bind::install(&mut vm, &e);
    assert!(!vm.has_any_binding(ANIMATOR, "Play_Injected", 4, true));
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 19;
    bind::install(&mut vm, &e);
    assert!(!vm.has_any_binding(ANIMATOR, "Play_Injected", 4, true));
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 24;
    assert_eq!(verified_linux_animation(&vm, &e), Some(asm));
    bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(ANIMATOR, "Play_Injected", 4, true));
    assert!(!vm.has_any_binding(ANIMATOR, "Update_Injected", 1, true));
    assert!(!vm.has_any_binding(ANIMATOR, "Rebind_Injected", 2, true));
    let fp = vm.find_method(asm, ANIMATOR, "PlayInFixedTime_Injected", 4)?;
    let cf = vm.find_method(asm, ANIMATOR, "CrossFade_Injected", 6)?;
    let ff = vm.find_method(asm, ANIMATOR, "CrossFadeInFixedTime_Injected", 6)?;
    let set_weight = vm.find_method(asm, ANIMATOR, "SetLayerWeight_Injected", 3)?;
    let scene = e
        .world()?
        .new_scene("AnimatorPlay", "TestOnly/AnimatorPlay.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let ty = vm.find_type(asm, ANIMATOR)?;
    let mut owners = Vec::new();
    for name in ["Normal", "Fixed"] {
        let go = create_game_object(&e, &mut vm, None, name, false)?;
        let id = add_component(&e, &mut vm, go, &ty)?;
        {
            let mut w = e.world()?;
            let Kind::Component(c) = &mut w.obj_mut(id)?.kind else {
                unreachable!()
            };
            c.file = Some(level);
            c.fields.0.push((
                "m_Controller".into(),
                managed::Value::PPtr(PPtr {
                    file_id: 0,
                    path_id: 800,
                }),
            ));
        }
        let tr = e.world()?.transform_of(go)?;
        vm.invoke(
            set_weight.clone(),
            &[Value::NativeInt(id as isize), Value::I32(1), Value::F32(0.)],
        )?;
        update(&e, &mut vm, id, 0.)?;
        owners.push((id, tr));
    }
    let (a, at) = owners[0];
    let (b, bt) = owners[1];
    let pa = Value::NativeInt(a as isize);
    let pb = Value::NativeInt(b as isize);
    let n = |v| Value::I32(v);
    let f = |v| Value::F32(v);
    let h = |s: &str| n(crate::animator::crc32(s) as i32);
    let x = |t| -> R<f32> { Ok(e.world()?.local_position(t)?.x) };
    let cur = |id, next| -> R<Option<(usize, f32)>> {
        Ok(e.animators()?.instances[&id].playback.state_cursor(0, next))
    };
    assert_eq!((x(at)?, x(bt)?), (1., 1.));
    assert_eq!(cur(a, false)?, Some((0, 0.)));
    vm.invoke(play.clone(), &[pa.clone(), h("Armed"), n(0), f(0.375)])?;
    vm.invoke(play.clone(), &[pa.clone(), h("Armed"), n(0), f(0.5)])?;
    // Same slot, later valid write wins; different Animator is separate.
    vm.invoke(fp, &[pb.clone(), h("Armed"), n(0), f(0.5)])?;
    assert_eq!(
        (cur(a, false)?, cur(b, false)?),
        (Some((0, 0.)), Some((0, 0.)))
    );
    assert_eq!((x(at)?, x(bt)?), (1., 1.));
    update(&e, &mut vm, a, 0.)?;
    update(&e, &mut vm, b, 0.)?;
    assert_eq!(
        (cur(a, false)?, cur(b, false)?),
        (Some((1, 2.)), Some((1, 0.5)))
    );
    assert_eq!((x(at)?, x(bt)?), (7., 4.));

    vm.invoke(
        cf.clone(),
        &[pa.clone(), h("Complete"), f(0.125), n(0), f(0.25), f(0.25)],
    )?;
    vm.invoke(
        ff,
        &[pb.clone(), h("Complete"), f(0.125), n(0), f(0.25), f(0.25)],
    )?;
    assert_eq!(cur(a, true)?, None);
    assert_eq!(cur(b, true)?, None);
    update(&e, &mut vm, a, 0.)?;
    update(&e, &mut vm, b, 0.)?;
    let fa = e.animators()?.instances[&a].playback.fade(0);
    let fb = e.animators()?.instances[&b].playback.fade(0);
    assert_eq!(fa, Some((0.125, 0.5)));
    assert_eq!(fb, Some((0.03125, 0.125)));
    assert_eq!(cur(a, false)?, Some((1, 2.)));
    assert_eq!(cur(b, false)?, Some((1, 0.5)));
    assert_eq!(cur(a, true)?, Some((2, 0.5)));
    assert_eq!(cur(b, true)?, Some((2, 0.25)));
    assert_eq!((x(at)?, x(bt)?), (7.25, 4.875));
    let err = vm
        .invoke(cf, &[pa.clone(), h("Idle"), f(0.125), n(0), f(0.), f(0.)])
        .unwrap_err()
        .to_string();
    assert!(err.contains("transition interruption"), "{err}");
    assert_eq!(e.animators()?.instances[&a].playback.fade(0), fa);
    assert!(e.animators()?.instances[&a].pending_play.is_empty());

    update(&e, &mut vm, a, 0.125)?;
    update(&e, &mut vm, b, 0.125)?;
    assert_eq!(
        e.animators()?.instances[&a].playback.fade(0),
        Some((0.25, 0.5))
    );
    assert_eq!(e.animators()?.instances[&b].playback.fade(0), None);
    assert_eq!(x(bt)?, 7.75);
    assert!(
        vm.invoke(play.clone(), &[pb.clone(), h("Idle"), n(0), f(f32::NAN)])
            .is_err()
    );
    assert!(
        vm.invoke(
            play.clone(),
            &[Value::NativeInt(bt as isize), h("Idle"), n(0), f(0.)]
        )
        .is_err()
    );
    vm.invoke(play.clone(), &[pb.clone(), h("Idle"), n(19), f(0.)])?;
    assert!(e.animators()?.instances[&b].pending_play.is_empty());
    assert_eq!(cur(b, false)?, Some((2, 0.375)));
    lifecycle::destroy_now(&e, &mut vm, b)?;
    assert!(vm.invoke(play, &[pb, h("Idle"), n(0), f(0.)]).is_err());
    println!(
        "{version}: serialized source 4s; normalized fade .5s (phase .125), fixed .125s (phase .03125); 7.25/4.875 exact dense mixed samples; no eager/request aliasing"
    );
    Ok(())
}
