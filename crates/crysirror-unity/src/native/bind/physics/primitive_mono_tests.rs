// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind::{
        self,
        core::{add_component, create_game_object, set_active},
    },
    lifecycle, session,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use crysirror_dotnet::clr::{MethodHandle, value::ManagedByRef};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_PRIMITIVE_COLLIDER_FIXTURE")
            .context("exact version fixture directory")?,
    ))
}
struct TestState(PathBuf);
impl TestState {
    fn new() -> Result<Self> {
        let p = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-collider-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        std::fs::create_dir(&p)?;
        Ok(Self(p))
    }
}
impl Drop for TestState {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "needs original Linux Mono PhysicsModule, matching Core module and authored collider assets"]
fn unity_mono_primitive_collider_public_player() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|s| s.to_str())
        .context("version")?;
    let state = TestState::new()?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-primitive-collider","content_revision":"1",
        "assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"primitive-collider-fixture",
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
    let marks = log
        .lines()
        .filter_map(|s| s.strip_prefix("CRYS-COLLIDER-PRIMITIVE:"))
        .collect::<Vec<_>>();
    println!("{version}: {}", marks.join(" -> "));
    let mut expected = vec![
        "awake-original-dimensions",
        "enable",
        "box-world-geometry",
        "sphere-world-not-aabb",
        "capsule-axis-world",
        "raw-signed-properties-restored",
        "disable-isolated",
        "trigger-enabled",
        "hierarchy-masks-shape",
        "hierarchy-restores-shape",
        "destroy-isolated",
    ];
    if version != "6000.7.0f1" {
        expected.insert(6, "real-collider-ray-hit-miss");
    }
    if version == "2023.2.22f1" {
        expected.insert(8, "public-trigger-filter");
    }
    assert_eq!(marks, expected, "{log}");
    ensure!(!log.contains("Primitive collider mismatch"), "{log}");
    Ok(())
}

#[test]
#[ignore = "needs original physics methods and CPU shape readers mounted with original BuildTarget"]
fn unity_mono_primitive_collider_original_abi_world() -> Result<()> {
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
    let physics = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.PhysicsModule.dll"))?)?;
    let e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "primitive-collider-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    assert!(admitted(&vm, &e).is_none());
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 19;
    assert!(admitted(&vm, &e).is_none());
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 24;
    let (profile, _, _) = admitted(&vm, &e).context("exact original mode")?;
    let scene = e
        .world()?
        .new_scene("Primitive", "TestOnly/Primitive.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let go_id = create_game_object(&e, &mut vm, None, "Box", false)?;
    let box_ty = vm.find_type(physics, OWNERS[0].0)?;
    let id = add_component(&e, &mut vm, go_id, &box_ty)?;
    let box_o = e.world()?.wrapper(id)?;
    let raw = vm.get_field(box_o.as_object()?, "m_CachedPtr")?;
    let tr_id = e.world()?.transform_of(go_id)?;
    let tr_o = e.world()?.wrapper(tr_id)?;
    let raw_tr = vm.get_field(tr_o.as_object()?, "m_CachedPtr")?;
    let getter = MethodHandle::new(physics, profile.slots[0].1);
    let error = vm
        .invoke(getter.clone(), std::slice::from_ref(&box_o))
        .unwrap_err()
        .to_string();
    ensure!(error.contains(CALLS[0].leaf), "{error}");

    bind::install(&mut vm, &e);
    let mut bound = 0;
    for entry in CALLS {
        let (args, _) = signatures(entry.action);
        let yes = vm.has_any_binding(OWNERS[entry.owner].0, entry.leaf, 1 + args.len(), true);
        assert_eq!(
            yes,
            !matches!(entry.action, Raycast) || profile.old_hit,
            "{}",
            entry.leaf
        );
        bound += usize::from(yes);
    }
    assert_eq!(bound, if profile.old_hit { 24 } else { 23 });
    assert!(vm.invoke(getter, std::slice::from_ref(&box_o))?.is_some());

    let vector = vm.find_type(core, VECTOR)?;
    let r4 = vm.builtin("System.Single");
    let v = e.layouts.new_vec3(&mut vm, Vec3::new(0., 0., 7.))?;
    let out = e.layouts.new_vec3(&mut vm, Vec3::ZERO)?;
    let array = vm.new_array(vector, vec![v, out])?;
    let _array_root = vm.root(array)?;
    let floats = vm.new_array(r4, vec![Value::F32(-1.)])?;
    let _float_root = vm.root(floats)?;
    let arg = |index| Value::ByRef(ManagedByRef::ArrayElement { array, index });
    let distance_ref = Value::ByRef(ManagedByRef::ArrayElement {
        array: floats,
        index: 0,
    });
    let query = MethodHandle::new(physics, profile.slots[22].0);
    // Test original byref ABI: a point 6.5 units behind a 1-wide box.
    assert_eq!(
        vm.invoke(
            query.clone(),
            &[raw.clone(), arg(0), arg(1), distance_ref.clone()]
        )?,
        None
    );
    assert_eq!(e.layouts.vec3(&mut vm, &arg(1))?, Vec3::new(0., 0., 0.5));
    assert_eq!(
        crate::native::math::deref(&vm, &distance_ref)?,
        Value::F32(42.25)
    );
    let never = MethodHandle::new(physics, profile.slots[1].0);
    for invalid in [Value::NativeInt(0), raw_tr, Value::NativeInt(isize::MAX)] {
        assert!(vm.invoke(never.clone(), &[invalid, arg(0)]).is_err());
    }
    assert!(
        vm.invoke(never.clone(), &[raw.clone(), distance_ref.clone()])
            .is_err()
    );
    assert!(
        vm.invoke(query, &[raw.clone(), arg(0), arg(1), arg(0)])
            .is_err()
    );
    let raytest = |vm: &mut Runtime, triggers| -> Result<Option<i32>> {
        if !geometry::eligible(&e, 1, triggers)?.contains(&id) {
            return Ok(None);
        }
        Ok(geometry::placed(&e, vm, id)?
            .and_then(|s| s.ray_from_outside(Vec3::new(0., 0., -4.), Vec3::Z, 8., false))
            .map(|_| id))
    };
    assert_eq!(raytest(&mut vm, false)?, Some(id));
    let flag = MethodHandle::new(physics, profile.slots[19].1);
    vm.invoke(flag, &[box_o.clone(), Value::I32(1)])?;
    assert_eq!(raytest(&mut vm, false)?, None);
    assert_eq!(raytest(&mut vm, true)?, Some(id));
    set_active(&e, &mut vm, go_id, false)?;
    assert_eq!(raytest(&mut vm, true)?, None);
    set_active(&e, &mut vm, go_id, true)?;
    assert_eq!(raytest(&mut vm, true)?, Some(id));
    lifecycle::destroy_now(&e, &mut vm, go_id)?;
    let error = vm.invoke(never, &[raw, arg(0)]).unwrap_err().to_string();
    ensure!(error.contains("MissingReferenceException"), "{error}");
    assert_eq!(raytest(&mut vm, true)?, None);
    println!(
        "{version}: {bound} mounted stock leaves, actual Collider world geometry; typed-out square-distance, trigger/filter/active/destroy, platform and stale negatives"
    );
    Ok(())
}
