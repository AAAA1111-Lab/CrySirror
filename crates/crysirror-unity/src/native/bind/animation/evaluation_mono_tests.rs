// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    PPtr, managed,
    native::{
        bind::{
            self,
            core::{add_component, create_game_object, set_active},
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
        std::env::var_os("UNITY_MONO_ANIMATOR_EVAL_FIXTURE")
            .context("exact Animator evaluation fixture root")?,
    ))
}

struct StateDir(PathBuf);
impl StateDir {
    fn new() -> Result<Self> {
        let p = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-animator-eval-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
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
#[ignore = "requires exact Linux original UnityEngine modules and authored serialized Animator fixture"]
fn unity_mono_animator_evaluation_public_player() -> Result<()> {
    let root = fixture()?;
    let state = StateDir::new()?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2, "name":"unity-owned-animator-evaluation","content_revision":"1",
        "assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"animator-eval-fixture",
                    "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[640,480]}}],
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
            "Animator evaluator player startup timeout"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    // The 6.7 standalone Quit profile is independently verified. Keep the
    // .23/.0 managed evaluation controls positive without declaring that
    // their currently missing profile consumes the real quit request.
    let lifecycle_quit = root.file_name().and_then(|p| p.to_str()) == Some("6000.7.0f1");
    for i in 0..if lifecycle_quit { 12 } else { 3 } {
        rt.tick_control(16, InputFrame::default())
            .with_context(|| format!("{root:?}, frame {i}"))?;
    }
    let diag = rt.inspect();
    let one = &diag["sessions"][0];
    assert_eq!(
        rt.vm_sessions_halted(),
        lifecycle_quit,
        "{:?}",
        diag["sessions"]
    );
    if lifecycle_quit {
        assert_eq!(one["yield"], "Halted");
        assert_eq!(one["native"]["frame"], 4);
        assert_eq!(one["native"]["requested_exit_code"], 29);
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
        .filter_map(|r| r.strip_prefix("CRYS-ANIMATOR-EVAL:"))
        .collect::<Vec<_>>();
    let mut expected = vec![
        "awake",
        "enabled",
        "started",
        "zero-flushes-owned-clip",
        "positive-delta-writes-pose",
        "speed-scales-and-negative-clamps",
        "explicit-fade-consumed",
        "other-controller-and-host-clock-unchanged",
        "scheduled-tick-continues",
    ];
    if lifecycle_quit {
        expected.extend(["quit-request", "application-quit"]);
    }
    assert_eq!(markers, expected, "{text}");
    ensure!(!text.contains("Animator eval mismatch:"), "{text}");
    let stage = if lifecycle_quit {
        "Halted(frame=4, exit=29)"
    } else {
        "through scheduled animation; quit profile not tested here"
    };
    println!("{root:?}: {stage}: {}", markers.join(" -> "));
    Ok(())
}

#[test]
#[ignore = "requires matched Linux standalone Mono Core/Animation modules, player assets and authored controller"]
fn unity_mono_animator_evaluation_snapshot_and_typed_guards() -> Result<()> {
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
    session::mount_test_assets(&e, &dir, "animator-eval-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    let level = e.files()?.player_file("level0")?;
    let methods = [
        ("Update_Injected", 2),
        ("get_speed_Injected", 1),
        ("set_speed_Injected", 2),
    ];
    bind::install(&mut vm, &e);
    assert!(
        methods
            .iter()
            .all(|&(n, k)| !vm.has_any_binding(ANIMATOR, n, k, true))
    );
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("test-owned manager")?
        .platform = 19;
    bind::install(&mut vm, &e);
    assert!(
        methods
            .iter()
            .all(|&(n, k)| !vm.has_any_binding(ANIMATOR, n, k, true))
    );
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("test-owned manager")?
        .platform = 24;
    bind::install(&mut vm, &e);
    assert!(
        methods
            .iter()
            .all(|&(n, k)| vm.has_any_binding(ANIMATOR, n, k, true))
    );
    assert!(!vm.has_any_binding(ANIMATOR, "Rebind_Injected", 2, true));
    assert!(!vm.has_any_binding(ANIMATOR, "WriteDefaultValues_Injected", 1, true));

    let dt = vm.find_method(asm, ANIMATOR, "Update_Injected", 2)?;
    let read_speed = vm.find_method(asm, ANIMATOR, "get_speed_Injected", 1)?;
    let write_speed = vm.find_method(asm, ANIMATOR, "set_speed_Injected", 2)?;
    let set_weight = vm.find_method(asm, ANIMATOR, "SetLayerWeight_Injected", 3)?;
    let play = vm.find_method(asm, ANIMATOR, "Play_Injected", 4)?;
    let scene = e
        .world()?
        .new_scene("AnimatorEval", "TestOnly/AnimEval.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let ty = vm.find_type(asm, ANIMATOR)?;
    let parent = create_game_object(&e, &mut vm, None, "Activity parent", false)?;
    let pt = e.world()?.transform_of(parent)?;
    let mut test_subjects = Vec::new();
    for name in ["Manual", "Unrelated"] {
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
            // Fixed policy, disabled for normal scheduling; an active GameObject
            // still receives the original manual normal evaluation.
            c.fields
                .0
                .push(("m_UpdateMode".into(), managed::Value::Int(1)));
            c.enabled = false;
        }
        let tr = e.world()?.transform_of(go)?;
        e.world()?.set_parent(tr, Some(pt), false)?;
        let ptr = Value::NativeInt(id as isize);
        vm.invoke(
            set_weight.clone(),
            &[ptr.clone(), Value::I32(1), Value::F32(0.)],
        )?;
        vm.invoke(dt.clone(), &[ptr.clone(), Value::F32(0.)])?;
        test_subjects.push((id, tr, ptr));
    }
    let (a, ta, pa) = test_subjects[0].clone();
    let (b, tb, pb) = test_subjects[1].clone();
    let n = |f| Value::F32(f);
    let clock = || -> R<(i32, f64, f64)> {
        let c = e.clock()?;
        Ok((c.frame, c.time, c.accumulator))
    };
    let cursor = |id| -> R<Option<(usize, f32)>> {
        Ok(e.animators()?.instances[&id]
            .playback
            .state_cursor(0, false))
    };
    let px = |tr| -> R<f32> { Ok(e.world()?.local_position(tr)?.x) };
    let before = clock()?;
    let hash = Value::I32(crate::animator::crc32("Armed") as i32);
    vm.invoke(play, &[pa.clone(), hash, Value::I32(0), n(0.25)])?;
    assert_eq!(cursor(a)?, Some((0, 0.)));
    set_active(&e, &mut vm, parent, false)?;
    vm.invoke(dt.clone(), &[pa.clone(), n(8.)])?;
    assert_eq!((cursor(a)?, px(ta)?), (Some((0, 0.)), 1.));
    assert!(e.animators()?.instances[&a].pending_play.contains_key(&0));
    set_active(&e, &mut vm, parent, true)?;
    e.clock()?.time_scale = 0.; // explicit evaluation does not use it
    vm.invoke(dt.clone(), &[pa.clone(), n(0.)])?;
    assert_eq!((cursor(a)?, px(ta)?), (Some((1, 1.)), 5.));
    let speed = |vm: &mut Runtime, ptr: &Value| -> R<f32> {
        match vm.invoke(read_speed.clone(), std::slice::from_ref(ptr))? {
            Some(Value::F32(f)) => Ok(f),
            _ => Err(host("typed Animator speed result")),
        }
    };
    assert_eq!((speed(&mut vm, &pa)?, speed(&mut vm, &pb)?), (1., 1.));
    vm.invoke(write_speed.clone(), &[pa.clone(), n(2.)])?;
    vm.invoke(dt.clone(), &[pa.clone(), n(0.25)])?;
    assert_eq!((cursor(a)?, px(ta)?), (Some((1, 1.5)), 6.));
    for f in [f32::NAN, -0.0, -6.0, f32::NEG_INFINITY] {
        vm.invoke(write_speed.clone(), &[pa.clone(), n(f)])?;
        assert_eq!(speed(&mut vm, &pa)?.to_bits(), 0);
    }
    vm.invoke(dt.clone(), &[pa.clone(), n(1.)])?;
    assert!(
        vm.invoke(write_speed.clone(), &[pa.clone(), n(f32::INFINITY)])
            .is_err()
    );
    assert_eq!(speed(&mut vm, &pa)?.to_bits(), 0);
    for f in [f32::NAN, -0.5, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(vm.invoke(dt.clone(), &[pa.clone(), n(f)]).is_err());
    }
    assert!(vm.invoke(dt.clone(), &[pa.clone(), Value::I32(1)]).is_err());
    for ptr in [
        Value::NativeInt(0),
        Value::NativeInt(ta as isize),
        Value::NativeInt(1isize << 45),
    ] {
        assert!(vm.invoke(dt.clone(), &[ptr.clone(), n(1.)]).is_err());
        assert!(vm.invoke(read_speed.clone(), &[ptr]).is_err());
    }
    assert_eq!((cursor(a)?, px(ta)?), (Some((1, 1.5)), 6.));
    assert_eq!(
        (cursor(b)?, px(tb)?, speed(&mut vm, &pb)?),
        (Some((0, 0.)), 1., 1.)
    );
    assert_eq!(clock()?, before);
    lifecycle::destroy_now(&e, &mut vm, a)?;
    assert!(vm.invoke(dt, &[pa.clone(), n(1.)]).is_err());
    assert!(vm.invoke(write_speed, &[pa, n(1.)]).is_err());
    println!(
        "{version}: disabled component still manually sampled under active parent; inactive holds pending; speed/finite/stale gates preserve unrelated pose and player clock"
    );
    Ok(())
}
