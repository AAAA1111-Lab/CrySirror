// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind::{
        core::{add_component, create_game_object, set_active},
        physics::first_hit,
    },
    lifecycle, session,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use crysirror_dotnet::clr::MethodHandle;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_OBJECT_LAYER_FIXTURE")
            .context("exact version fixture directory")?,
    ))
}

struct TestState(PathBuf);
impl TestState {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-object-layer-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
        ));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for TestState {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "needs exact stock Linux Mono modules and a serialized test scene, no user state"]
fn unity_mono_modern_object_layer_public_player() -> Result<()> {
    let root = fixture()?;
    let older_ray = root.file_name().and_then(|s| s.to_str()) == Some("2023.2.22f1");
    let state = TestState::new()?;
    let project = serde_json::from_value(serde_json::json!({
        "schema": 2, "name":"unity-object-layer", "content_revision":"1",
        "assets":"game", "canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"object-layer-fixture",
            "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[640,480]}}]
    }))?;
    let mut reg = crysirror_runtime::AdapterRegistry::default();
    crate::player::register(&mut reg)?;
    let mut rt = crysirror_runtime::runtime::Runtime::with_asset_root(
        project,
        &root.join("1"),
        &state.0,
        reg,
    )?;
    rt.host.window_focused = Some(true);
    let until = Instant::now() + Duration::from_secs(15);
    while rt.poll_vm_preparations()? {
        ensure!(Instant::now() < until, "Player bootstrap timeout");
        std::thread::sleep(Duration::from_millis(2));
    }
    for frame in 0..10 {
        rt.tick_control(16, InputFrame::default())
            .with_context(|| format!("{root:?}, frame {frame}"))?;
    }
    let log = rt
        .host
        .log_snapshot(ClientId(1))?
        .records
        .into_iter()
        .map(|r| r.message)
        .collect::<Vec<_>>()
        .join("\n");
    let steps = log
        .lines()
        .filter_map(|s| s.strip_prefix("CRYS-LAYER-OWNER:"))
        .collect::<Vec<_>>();
    println!("{root:?}: {}", steps.join(" -> "));
    let mut expected = vec![
        "original-layer-read",
        "enable",
        "owned-serialized-collider",
        "bit-31-immediate",
        "invalid-preserves-layer",
        "bit-5-immediate",
        "inactive-owner-state",
        "reactivate-child-layer",
        "parent-survives-removal",
    ];
    if older_ray {
        expected.insert(2, "public-physics-zero-mask");
        expected.insert(4, "public-physics-top-mask");
        expected.insert(6, "public-physics-preserved");
        expected.insert(11, "public-physics-retired");
    }
    assert_eq!(steps, expected, "{log}");
    ensure!(
        log.contains(INVALID) && !log.contains("Layer owner mismatch"),
        "{log}"
    );
    Ok(())
}

#[test]
#[ignore = "needs two stock exact MethodDefs and matching serialized Linux Mono Player manager"]
fn unity_mono_modern_object_layer_original_abi_cpu_query() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|s| s.to_str())
        .context("version")?;
    let dir = root.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for name in ["SharedInternals", "ManagedKernel", "Scripting"] {
        let path = dir.join(format!("UnityEngine.{name}Module.dll"));
        if path.is_file() {
            vm.load_assembly(&std::fs::read(path)?)?;
        }
    }
    let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    vm.load_assembly(&std::fs::read(dir.join("UnityEngine.PhysicsModule.dll"))?)?;
    let e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "object-layer-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    assert!(!install(&mut vm, &e), "never bare inventory");
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 19;
    assert!(!install(&mut vm, &e), "not the official asset BuildTarget");
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 24;

    let scene = e.world()?.new_scene("Layer", "TestOnly/Layer.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let id = create_game_object(&e, &mut vm, None, "Owned collider", false)?;
    let other = create_game_object(&e, &mut vm, None, "Independent owner", false)?;
    let tr_id = e.world()?.transform_of(id)?;
    let go = e.world()?.wrapper(id)?;
    let tr = e.world()?.wrapper(tr_id)?;
    let raw = vm.get_field(go.as_object()?, "m_CachedPtr")?;
    let raw_bad = vm.get_field(tr.as_object()?, "m_CachedPtr")?;
    let (public, leaves, skip_same) = profile(version).context("exact profile")?;
    let get = |vm: &mut Runtime| -> Result<Option<Value>> {
        Ok(vm.invoke(
            MethodHandle::new(core, public[0]),
            std::slice::from_ref(&go),
        )?)
    };
    let set = |vm: &mut Runtime, layer| -> Result<Option<Value>> {
        Ok(vm.invoke(
            MethodHandle::new(core, public[1]),
            &[go.clone(), Value::I32(layer)],
        )?)
    };
    let error = get(&mut vm).unwrap_err().to_string();
    ensure!(error.contains(GET), "{error}");
    let error = set(&mut vm, 3).unwrap_err().to_string();
    ensure!(error.contains(SET), "{error}");
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(GO, GET, 1, true));
    assert!(vm.has_any_binding(GO, SET, 2, true));
    assert!(
        !install(&mut vm, &e),
        "not an alias or duplicate registration"
    );

    let box_ty = e.managed_type(&vm, "UnityEngine.BoxCollider")?;
    let collider = add_component(&e, &mut vm, id, &box_ty)?;
    let query = |vm: &mut Runtime, mask| -> Result<Option<i32>> {
        Ok(first_hit(&e, vm, glam::Vec3::new(0., 0., -3.), glam::Vec3::Z, 6., mask)?)
    };
    let revision = || -> Result<u64> { Ok(e.world()?.obj(id)?.rev) };
    assert_eq!(get(&mut vm)?, Some(Value::I32(0)));
    assert_eq!(query(&mut vm, 1)?, Some(collider));
    assert_eq!(query(&mut vm, i32::MIN)?, None);
    assert_eq!(query(&mut vm, 0)?, None);
    assert_eq!(set(&mut vm, 31)?, None);
    assert_eq!(get(&mut vm)?, Some(Value::I32(31)));
    assert_eq!(query(&mut vm, i32::MIN)?, Some(collider));
    assert_eq!(query(&mut vm, 1)?, None);
    assert_eq!(e.world()?.go(other)?.layer, 0);
    let top_rev = revision()?;
    for layer in [-1, 32, i32::MAX, i32::MIN] {
        assert_eq!(set(&mut vm, layer)?, None);
        assert_eq!(get(&mut vm)?, Some(Value::I32(31)));
        assert_eq!(query(&mut vm, i32::MIN)?, Some(collider));
        assert_eq!(revision()?, top_rev, "invalid layer must not publish");
    }
    assert_eq!(set(&mut vm, 31)?, None);
    let same_rev = revision()?;
    if skip_same {
        assert_eq!(same_rev, top_rev);
    } else {
        assert!(same_rev > top_rev);
    }
    assert_eq!(set(&mut vm, 5)?, None);
    assert_eq!(query(&mut vm, i32::MIN)?, None);
    assert_eq!(query(&mut vm, 1 << 5)?, Some(collider));
    set_active(&e, &mut vm, id, false)?;
    assert_eq!(set(&mut vm, 2)?, None);
    assert_eq!(get(&mut vm)?, Some(Value::I32(2)));
    assert_eq!(query(&mut vm, -1)?, None);
    set_active(&e, &mut vm, id, true)?;
    assert_eq!(query(&mut vm, 1 << 2)?, Some(collider));
    assert_eq!(query(&mut vm, 1 << 5)?, None);

    for invalid in [Value::NativeInt(0), raw_bad, Value::NativeInt(isize::MAX)] {
        assert!(
            vm.invoke(MethodHandle::new(core, leaves[0]), &[invalid.clone()])
                .is_err()
        );
        assert!(
            vm.invoke(
                MethodHandle::new(core, leaves[1]),
                &[invalid, Value::I32(12)]
            )
            .is_err()
        );
    }
    assert!(
        vm.invoke(
            MethodHandle::new(core, leaves[1]),
            &[raw.clone(), Value::F32(12.)]
        )
        .is_err()
    );
    assert_eq!(get(&mut vm)?, Some(Value::I32(2)));
    lifecycle::destroy_now(&e, &mut vm, id)?;
    let error = vm
        .invoke(MethodHandle::new(core, leaves[0]), &[raw.clone()])
        .unwrap_err()
        .to_string();
    ensure!(error.contains("MissingReferenceException"), "{error}");
    let error = vm
        .invoke(MethodHandle::new(core, leaves[1]), &[raw, Value::I32(12)])
        .unwrap_err()
        .to_string();
    ensure!(error.contains("MissingReferenceException"), "{error}");
    assert_eq!(query(&mut vm, -1)?, None);
    assert_eq!(e.world()?.go(other)?.layer, 0);
    println!(
        "{version}: exact public stock MethodDefs + existing CPU ray shape/mask (0/31/5/2; invalid, inactive, stale and non-object kept isolated; same-write profile)."
    );
    Ok(())
}
