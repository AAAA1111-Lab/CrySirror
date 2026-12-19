// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind::core::create_game_object, lifecycle, session};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use crysirror_dotnet::clr::{ObjectRef, heap::ObjectData, value::MethodHandle};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_TAG_QUERY_FIXTURE").context("fixture version directory")?,
    ))
}

struct TestState(PathBuf);
impl TestState {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-tag-query-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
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
#[ignore = "requires exact official Linux Mono definitions and the authored tag scene"]
fn unity_mono_modern_tag_query_public_player() -> Result<()> {
    let root = fixture()?;
    let state = TestState::new()?;
    let asset = root.join("1");
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-tag-query","content_revision":"1","assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"tag-query-fixture",
            "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[640,480]}}]
    }))?;
    let mut reg = crysirror_runtime::AdapterRegistry::default();
    crate::player::register(&mut reg)?;
    let mut rt =
        crysirror_runtime::runtime::Runtime::with_asset_root(project, &asset, &state.0, reg)?;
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
        .filter_map(|s| s.strip_prefix("CRYS-TAG-QUERY:"))
        .collect::<Vec<_>>();
    println!("{root:?}: {}", steps.join(" -> "));
    ensure!(!log.contains("Tag query mismatch"), "{log}");
    let mut expected = vec![
        "single-active",
        "array-snapshot",
        "typed-list-growth",
        "tag-exceptions-and-list-clear",
    ];
    if root
        .file_name()
        .and_then(|v| v.to_str())
        .is_some_and(|v| v.starts_with("6000."))
    {
        expected.push("null-list-version-route");
    }
    expected.extend([
        "controller-enabled",
        "controller-start",
        "nested-disable",
        "inactive-ancestor",
        "known-empty",
        "reactivated-identity",
        "nested-disable",
        "nested-destroy",
        "retired-snapshot-live-wrapper",
        "later-frame",
    ]);
    assert_eq!(steps, expected, "{log}");
    Ok(())
}

fn list_state(vm: &Runtime, list: ObjectRef) -> Result<(ObjectRef, usize, i32, Vec<Value>)> {
    let (array, count) = vm.list_backing(list)?;
    let ObjectData::Instance { fields, .. } = vm.heap.get(list)? else {
        anyhow::bail!("List instance");
    };
    let version = fields
        .iter()
        .find(|(f, _)| f.token == 0xff00_0002)
        .context("actual reference List<T> version field")?
        .1
        .as_i32()?;
    Ok((
        array,
        count,
        version,
        vm.array_values(&Value::Object(array))?,
    ))
}

#[test]
#[ignore = "requires stock game object methods with the mounted TagManager"]
fn unity_mono_modern_tag_query_original_abi() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|v| v.to_str())
        .context("version directory")?;
    let p = profile(version).context("stock tag query profile")?;
    let dir = root.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for n in ["SharedInternals", "ManagedKernel", "Scripting"] {
        let path = dir.join(format!("UnityEngine.{n}Module.dll"));
        if path.is_file() {
            vm.load_assembly(&std::fs::read(path)?)?;
        }
    }
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let mut e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "tag-query-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    let tags = {
        let f = e.files()?;
        session::tag_manager(&f.files[manager].file).0
    };
    Arc::get_mut(&mut e).context("engine ownership")?.tags = tags;
    assert_eq!(e.tags, vec!["窗边😀", "NoMatches"]);
    assert!(!install(&mut vm, &e), "unmounted original manager");
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("manager ownership")?
        .platform = 19;
    assert!(!install(&mut vm, &e), "wrong BuildTarget");
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("manager ownership")?
        .platform = 24;
    let s = shape(&mut vm, &e)
        .context("exact original CIL, private query ABI and mounted tag manager")?;
    let live = e
        .world()?
        .new_scene("Active", "Assets/TestOnly/Active.unity", 0);
    let waiting = e
        .world()?
        .new_scene("Waiting", "Assets/TestOnly/Waiting.unity", 1);
    e.world()?.scene_mut(live).unwrap().loaded = true;
    e.world()?.scene_mut(waiting).unwrap().loaded = false;
    e.world()?.active_scene = live;
    let make = |vm: &mut Runtime, name: &str| create_game_object(&e, vm, None, name, false);
    let ga = make(&mut vm, "A")?;
    let group = make(&mut vm, "Group")?;
    let gb = make(&mut vm, "B")?;
    let prefab = make(&mut vm, "Prefab")?;
    let background = make(&mut vm, "Waiting")?;
    {
        let mut w = e.world()?;
        for g in [ga, gb, prefab, background] {
            w.go_mut(g)?.tag = "窗边😀".into();
        }
        w.go_mut(prefab)?.scene = loader::ASSET_SCENE;
        w.go_mut(background)?.scene = waiting;
        let parent = w.transform_of(group)?;
        let child = w.transform_of(gb)?;
        w.set_parent(child, Some(parent), false)?;
    }
    let (va, vb, vg) = {
        let w = e.world()?;
        (w.wrapper(ga)?, w.wrapper(gb)?, w.wrapper(group)?)
    };
    let alias = MethodHandle::new(a, p.alias);
    let array = MethodHandle::new(a, p.array);
    let list = MethodHandle::new(a, p.list);
    let raw_one = MethodHandle::new(a, p.imports[0]);
    let raw_list = MethodHandle::new(a, p.imports[2]);
    let key = Value::Object(vm.string("窗边😀")?);
    let empty = Value::Object(vm.string("NoMatches")?);
    let unknown = Value::Object(vm.string("not-registered")?);
    let _key = vm.root(key.as_object()?)?;
    let _empty = vm.root(empty.as_object()?)?;
    let _unknown = vm.root(unknown.as_object()?)?;
    let missing = vm
        .invoke(alias.clone(), &[key.clone()])
        .unwrap_err()
        .to_string();
    ensure!(missing.contains(FIND_ONE), "{missing}");
    crate::native::bind::install(&mut vm, &e);
    for (name, n) in [(FIND_ONE, 1), (FIND_ARRAY, 1), (FIND_LIST, 2)] {
        assert!(vm.has_any_binding(GO, name, n, true), "{name}");
    }

    let mut list_ty = vm.builtin(LIST);
    list_ty.generic_args = vec![s.game.clone()].into();
    let dst = vm.new_list(&list_ty, vec![vg.clone()])?;
    let _dst = vm.root(dst)?;
    let owner = Value::Object(dst);
    let prior = list_state(&vm, dst)?;
    let result = vm
        .invoke(alias.clone(), &[key.clone()])?
        .context("tag's first original GameObject")?;
    assert_eq!(result, va);
    let saved = vm
        .invoke(array.clone(), &[key.clone()])?
        .context("tag's original array")?;
    let _saved = vm.root(saved.as_object()?)?;
    assert_eq!(vm.array_values(&saved)?, [va.clone(), vb.clone()]);
    assert_eq!(
        vm.invoke(list.clone(), &[key.clone(), owner.clone()])?,
        None
    );
    let grown = list_state(&vm, dst)?;
    assert_ne!(grown.0, prior.0);
    assert_eq!(grown.1, 2);
    assert_eq!(grown.2, prior.2 + 1);
    assert_eq!(grown.3, vec![va.clone(), vb.clone()]);

    let handle = e.world()?.marshal_handle(&mut vm, ga)?;
    assert!(vm.gc_handle_targets(handle, va.as_object()?));
    vm.collect_garbage()?;
    assert_eq!(vm.invoke(alias.clone(), &[key.clone()])?, Some(va.clone()));
    e.world()?.go_mut(group)?.active_self = false;
    assert_eq!(
        vm.invoke(list.clone(), &[key.clone(), owner.clone()])?,
        None
    );
    assert_eq!(
        list_state(&vm, dst)?,
        (grown.0, 1, grown.2 + 1, vec![va.clone(), Value::Null])
    );
    assert_eq!(vm.array_values(&saved)?, [va.clone(), vb.clone()]);
    let old = list_state(&vm, dst)?;
    let err = vm
        .invoke(list.clone(), &[unknown, owner.clone()])
        .unwrap_err()
        .to_string();
    ensure!(
        err.contains("UnityEngine.UnityException")
            && err.contains("Tag: not-registered is not defined."),
        "{err}"
    );
    let cleared = (old.0, 0, old.2 + 1, vec![Value::Null; 2]);
    assert_eq!(list_state(&vm, dst)?, cleared);
    assert_eq!(
        vm.invoke(alias.clone(), &[empty.clone()])?,
        Some(Value::Null)
    );
    let known_empty = vm
        .invoke(array, &[empty])?
        .context("non-null empty GameObject vector")?;
    assert!(vm.array_values(&known_empty)?.is_empty());

    let mut other_ty = vm.builtin(LIST);
    other_ty.generic_args = vec![vm.builtin("System.Object")].into();
    let wrong = vm.new_list(&other_ty, vec![vg])?;
    let _wrong = vm.root(wrong)?;
    let old_wrong = list_state(&vm, wrong)?;
    assert!(
        vm.invoke(list.clone(), &[key.clone(), Value::Object(wrong)])
            .is_err()
    );
    assert_eq!(list_state(&vm, wrong)?, old_wrong);
    assert!(vm.invoke(raw_list, &[Value::NativeInt(42), owner]).is_err());
    assert_eq!(list_state(&vm, dst)?, cleared);
    assert!(vm.invoke(raw_one, &[Value::NativeInt(42)]).is_err());

    lifecycle::destroy_now(&e, &mut vm, ga)?;
    assert!(!vm.gc_handle_targets(handle, va.as_object()?));
    assert_eq!(vm.invoke(alias, &[key])?, Some(Value::Null));
    assert_eq!(vm.array_values(&saved)?, [va, vb]);
    println!(
        "{version}: all three exact leaves, scene/asset/pending and inherited-active isolation; snapshots and rooted GC return; typed list reuse/growth/tail/version, empty-before-throw and invalid ABI atomicity"
    );
    Ok(())
}

#[test]
fn unity_mono_modern_tag_query_no_bare_registration() {
    for version in ["2023.2.22f1", "6000.0.85f2", "6000.7.0f1"] {
        let mut vm = Runtime::new();
        let e = session::empty_engine_for_target(version, [640, 480], Some(24));
        assert!(!install(&mut vm, &e));
    }
}
