// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind::{core::create_game_object, extras::put_fields},
    lifecycle, session,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use crysirror_dotnet::clr::value::ManagedByRef;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_TAG_SET_FIXTURE").context("fixture version directory")?,
    ))
}

struct TestState(PathBuf);
impl TestState {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-tag-setter-test-{}-{}",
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
#[ignore = "uses official Linux Mono CIL and the unchanged serialized tag query scene"]
fn unity_mono_modern_tag_set_public_player() -> Result<()> {
    let root = fixture()?;
    let state = TestState::new()?;
    let asset = root.join("1");
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-tag-setter","content_revision":"1","assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"tag-setter-fixture",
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
        .filter_map(|s| s.strip_prefix("CRYS-TAG-SETTER:"))
        .collect::<Vec<_>>();
    println!("{root:?}: {}", steps.join(" -> "));
    ensure!(!log.contains("Tag setter mismatch"), "{log}");
    assert_eq!(
        steps,
        [
            "active-retag-immediate",
            "invalid-no-mutation",
            "repeat-does-not-duplicate",
            "controller-enabled",
            "controller-start",
            "nested-disable",
            "inactive-retag-excluded",
            "reactivate-and-restore-custom",
            "nested-disable",
            "nested-destroy",
            "retired-removed-from-new-tag",
            "untagged-index-zero",
        ],
        "{log}"
    );
    for message in [
        "Tag: no-such-tag is not defined.",
        "Tag: tag name is null or empty.",
        "Tag: player is not defined.",
        "Tag: Player is not defined.",
    ] {
        ensure!(
            log.lines().any(|s| s == message),
            "missing {message}:\n{log}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "uses official matching CoreModule/ScriptingModule and the shipped TagManager layout"]
fn unity_mono_modern_tag_set_original_abi() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|s| s.to_str())
        .context("version directory")?;
    let dir = root.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for n in ["SharedInternals", "ManagedKernel", "Scripting"] {
        let path = dir.join(format!("UnityEngine.{n}Module.dll"));
        if path.is_file() {
            vm.load_assembly(&std::fs::read(path)?)?;
        }
    }
    let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let mut e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "tag-setter-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    let tags = {
        let files = e.files()?;
        session::tag_manager(&files.files[manager].file).0
    };
    assert_eq!(tags, ["窗边😀", "NoMatches"]);
    Arc::get_mut(&mut e).context("fixture owns engine")?.tags = tags.clone();
    assert!(!install_original_tag_set(&mut vm, &e));
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("test owns manager")?
        .platform = 19;
    assert!(!install_original_tag_set(&mut vm, &e));
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("test owns manager")?
        .platform = 24;
    Arc::get_mut(&mut e).context("fixture owns engine")?.tags = vec!["foreign registry".into()];
    assert!(!install_original_tag_set(&mut vm, &e));
    Arc::get_mut(&mut e).context("fixture owns engine")?.tags = tags;
    let s = setter_shape(&mut vm, &e).context("exact original signature and TagManager owner")?;
    let scene = e
        .world()?
        .new_scene("Setter owner", "TestOnly/Setter.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let id = create_game_object(&e, &mut vm, None, "Instrumented", false)?;
    let other = create_game_object(&e, &mut vm, None, "Unrelated", false)?;
    let go = e.world()?.wrapper(id)?;
    let set = vm.find_method(core, OWNER, "set_tag", 1)?;
    let leaf = vm.find_method(core, OWNER, SET_IC, 2)?;
    let next = Value::Object(vm.string("Player")?);
    let custom = Value::Object(vm.string("窗边😀")?);
    let _next = vm.root(next.as_object()?)?;
    let _custom = vm.root(custom.as_object()?)?;
    let missing = vm
        .invoke(set.clone(), &[go.clone(), next.clone()])
        .unwrap_err()
        .to_string();
    ensure!(missing.contains(SET_IC), "{missing}");
    assert_eq!(e.world()?.go(id)?.tag, "Untagged");
    assert!(!vm.has_any_binding(OWNER, SET_IC, 2, true));
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, SET_IC, 2, true));
    assert!(!vm.has_any_binding(OWNER, "set_tag", 1, false));

    let find = vm.find_method(core, OWNER, "FindWithTag", 1)?;
    let before = vm.resource_usage()?;
    let first_revision = e.world()?.obj(id)?.rev;
    for _ in 0..24 {
        assert_eq!(vm.invoke(set.clone(), &[go.clone(), next.clone()])?, None);
        assert_eq!(vm.invoke(find.clone(), &[next.clone()])?, Some(go.clone()));
        assert_eq!(vm.invoke(set.clone(), &[go.clone(), custom.clone()])?, None);
    }
    vm.collect_garbage()?;
    assert_eq!(e.world()?.go(id)?.tag, "窗边😀");
    assert_eq!(e.world()?.go(other)?.tag, "Untagged");
    assert!(e.world()?.obj(id)?.rev > first_revision);
    assert_eq!(
        vm.resource_usage()?.native_allocations,
        before.native_allocations
    );
    assert_eq!(
        vm.resource_usage()?.native_buffer_bytes,
        before.native_buffer_bytes
    );
    assert_eq!(vm.invoke(find, &[custom])?, Some(go.clone()));

    let previous = e.world()?.obj(id)?.rev;
    for input in [
        Value::Null,
        Value::Object(vm.string("")?),
        Value::Object(vm.string("no-such-tag")?),
        Value::Object(vm.string("窗边😀\0ignored")?),
    ] {
        assert_eq!(vm.invoke(set.clone(), &[go.clone(), input])?, None);
        assert_eq!(e.world()?.obj(id)?.rev, previous);
        assert_eq!(e.world()?.go(id)?.tag, "窗边😀");
    }

    let span_data = vm.default_value(&s.span)?;
    let array = vm.new_array(s.span, vec![span_data])?;
    let _array = vm.root(array)?;
    let span = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
    // An unowned input cannot publish a tag or reach ordinary validation.
    put_fields(
        &mut vm,
        &span,
        &[
            ("begin", Value::NativeInt(12345)),
            ("length", Value::I32(2)),
        ],
    )?;
    let raw = vm.get_field(go.as_object()?, "m_CachedPtr")?;
    let transform = e.world()?.transform_of(id)?;
    assert!(
        vm.invoke(leaf.clone(), &[raw.clone(), span.clone()])
            .is_err()
    );
    assert!(
        vm.invoke(
            leaf.clone(),
            &[Value::NativeInt(transform as isize), span.clone()]
        )
        .is_err()
    );
    assert!(
        vm.invoke(leaf.clone(), &[Value::NativeInt(0), span.clone()])
            .is_err()
    );
    assert!(
        vm.invoke(leaf.clone(), &[raw.clone(), Value::NativeInt(1)])
            .is_err()
    );
    assert_eq!(e.world()?.obj(id)?.rev, previous);
    assert_eq!(e.world()?.go(id)?.tag, "窗边😀");
    lifecycle::destroy_now(&e, &mut vm, id)?;
    let stale = vm.invoke(leaf, &[raw, span]).unwrap_err().to_string();
    ensure!(stale.contains("MissingReferenceException"), "{stale}");
    println!(
        "{version}: exact original writer, 48 valid changes with no native growth, unknown/null/empty/NUL diagnostics leave revision intact; owner/type/range/stale and mount authority refusals"
    );
    Ok(())
}

#[test]
fn unity_mono_modern_tag_set_preserves_bare_old_aliases() {
    for version in [
        "3.0.0",
        "5.5.6f1",
        "2019.4.9f1",
        "2023.2.22f1",
        "6000.0.85f2",
        "6000.7.0f1",
    ] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = session::empty_engine(version, [640, 480]);
        crate::native::bind::install(&mut vm, &e);
        assert!(vm.has_any_binding(OWNER, "set_tag", 1, false), "{version}");
        assert!(!vm.has_any_binding(OWNER, SET_IC, 2, true), "{version}");
    }
}
