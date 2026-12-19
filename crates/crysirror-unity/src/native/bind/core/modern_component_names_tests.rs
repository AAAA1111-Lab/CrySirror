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
use crysirror_dotnet::clr::{MethodHandle, value::ManagedByRef};
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_COMP_NAME_FIXTURE").context("fixture version directory")?,
    ))
}
struct TestState(PathBuf);
impl TestState {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-component-name-test-{}-{}",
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
#[ignore = "uses official Linux Mono CIL and same serialized scene prior TagQuery"]
fn unity_mono_modern_component_string_public_player() -> Result<()> {
    let root = fixture()?;
    let state = TestState::new()?;
    let asset = root.join("1");
    let project = serde_json::from_value(serde_json::json!({
        "schema": 2, "name": "unity-component-names", "content_revision": "1",
        "assets": "game", "canvas": [640,480],
        "clients":[{"name":"game","adapter":"unity","game":"component-names-fixture",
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
        .filter_map(|s| s.strip_prefix("CRYS-COMP-NAME:"))
        .collect::<Vec<_>>();
    println!("{root:?}: {}", steps.join(" -> "));
    ensure!(!log.contains("Component name mismatch"), "{log}");
    assert_eq!(
        steps,
        [
            "native-short-name",
            "owner-script-base",
            "absence-is-null",
            "controller-enable",
            "first-attachment-and-unicode",
            "nested-disable",
            "inactive-local",
            "nested-enable",
            "reactivate-same-first",
            "nested-disable",
            "nested-destroy",
            "retired-component-replaced",
            "retired-object-isolated",
        ],
        "{log}"
    );
    Ok(())
}

fn public_tokens(version: &str) -> Option<[u32; 3]> {
    let rows = match version {
        "2023.2.22f1" => [7976, 7885, 0],
        "6000.0.85f2" => [8379, 8285, 8378],
        "6000.7.0f1" => [9139, 8979, 9138],
        _ => return None,
    };
    Some(rows.map(|n| if n == 0 { 0 } else { 0x06000000 | n }))
}

#[test]
#[ignore = "uses exact original compiled Linux Mono modules and mounted native profile"]
fn unity_mono_modern_component_string_original_abi() -> Result<()> {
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
    let game = vm.load_assembly(&std::fs::read(dir.join("Assembly-CSharp.dll"))?)?;
    let go_ty = vm.find_type(core, GAME_OBJECT)?;
    let ct = vm.find_type(core, COMPONENT)?;
    let e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "component-names-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    let rows = leaves(version).context("verified profile")?;
    let caller = public_tokens(version).context("exact original wrappers")?;
    let present = |vm: &Runtime| -> [bool; 3] {
        [
            vm.has_any_binding(GAME_OBJECT, GO, 2, true),
            vm.has_any_binding(COMPONENT, COMPONENT_NAME, 2, true),
            vm.has_any_binding(GAME_OBJECT, WITH_CASE, 3, true),
        ]
    };
    install(&mut vm, &e, core, &go_ty, &ct);
    assert_eq!(present(&vm), [false; 3], "bare assets not enough");
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 19;
    install(&mut vm, &e, core, &go_ty, &ct);
    assert_eq!(present(&vm), [false; 3], "wrong asset platform");
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 24;

    let scene = e
        .world()?
        .new_scene("Names", "TestOnly/ComponentNames.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let id = create_game_object(&e, &mut vm, None, "Rect", true)?;
    let tr = e.world()?.transform_of(id)?;
    let go = e.world()?.wrapper(id)?;
    let rect = e.world()?.wrapper(tr)?;
    let canonical = Value::Object(vm.string("Transform")?);
    let lower = Value::Object(vm.string("transform")?);
    let rect_name = Value::Object(vm.string("RectTransform")?);
    let cam = Value::Object(vm.string("Camera")?);
    let ctor = Value::Object(vm.string("検索.雪印")?);
    let lower_script = Value::Object(vm.string("tagquerylifecycle")?);
    let exact_script = Value::Object(vm.string("TagQueryLifecycle")?);
    let _roots = [
        canonical.clone(),
        lower.clone(),
        rect_name.clone(),
        cam.clone(),
        ctor.clone(),
        lower_script.clone(),
        exact_script.clone(),
    ]
    .iter()
    .map(|v| vm.root(v.as_object()?))
    .collect::<std::result::Result<Vec<_>, _>>()?;

    // The same official wrappers truly reach each native leaf before binding;
    // unlike a MethodKey inventory this also detects a preexisting shortcut.
    for i in 0..3 {
        if caller[i] == 0 {
            continue;
        }
        let receiver = if i == 1 { rect.clone() } else { go.clone() };
        let mut args = vec![receiver, canonical.clone()];
        if i == 2 {
            args.push(Value::I32(0));
        }
        let error = vm
            .invoke(MethodHandle::new(core, caller[i]), &args)
            .unwrap_err()
            .to_string();
        ensure!(
            error.contains([GO, COMPONENT_NAME, WITH_CASE][i]),
            "{error}"
        );
    }

    crate::native::bind::install(&mut vm, &e);
    assert_eq!(present(&vm), [true, true, rows[2] != 0]);

    let g = MethodHandle::new(core, caller[0]);
    let c = MethodHandle::new(core, caller[1]);
    for name in [canonical.clone(), rect_name] {
        assert_eq!(
            vm.invoke(g.clone(), &[go.clone(), name.clone()])?,
            Some(rect.clone())
        );
        assert_eq!(
            vm.invoke(c.clone(), &[rect.clone(), name])?,
            Some(rect.clone())
        );
    }
    for arg in [lower.clone(), cam, Value::Null] {
        assert_eq!(
            vm.invoke(g.clone(), &[go.clone(), arg.clone()])?,
            Some(Value::Null)
        );
        assert_eq!(
            vm.invoke(c.clone(), &[rect.clone(), arg])?,
            Some(Value::Null)
        );
    }
    let ty = vm.find_type(game, "検索.雪印")?;
    let script_id = crate::native::bind::core::add_component(&e, &mut vm, id, &ty)?;
    let script = e.world()?.wrapper(script_id)?;
    assert_eq!(vm.invoke(g.clone(), &[go.clone(), ctor])?, Some(script));
    if rows[2] != 0 {
        let case = MethodHandle::new(core, caller[2]);
        assert_eq!(
            vm.invoke(case.clone(), &[go.clone(), lower.clone(), Value::I32(1)])?,
            Some(Value::Null)
        );
        assert_eq!(
            vm.invoke(case.clone(), &[go.clone(), lower, Value::I32(0)])?,
            Some(rect.clone())
        );
        let simple = vm.find_type(game, "TagQueryLifecycle")?;
        let first = crate::native::bind::core::add_component(&e, &mut vm, id, &simple)?;
        let second = crate::native::bind::core::add_component(&e, &mut vm, id, &simple)?;
        assert_ne!(first, second);
        assert_eq!(
            vm.invoke(case.clone(), &[go.clone(), exact_script, Value::I32(0)])?,
            Some(e.world()?.wrapper(first)?)
        );
        assert_eq!(
            vm.invoke(
                case.clone(),
                &[go.clone(), lower_script.clone(), Value::I32(1)]
            )?,
            Some(Value::Null)
        );
        assert_eq!(
            vm.invoke(case, &[go.clone(), lower_script, Value::I32(0)])?,
            Some(e.world()?.wrapper(second)?)
        );
    }
    let before = vm.resource_usage()?;
    for _ in 0..36 {
        assert_eq!(
            vm.invoke(g.clone(), &[go.clone(), canonical.clone()])?,
            Some(rect.clone())
        );
        assert_eq!(
            vm.invoke(c.clone(), &[rect.clone(), canonical.clone()])?,
            Some(rect.clone())
        );
    }
    vm.collect_garbage()?;
    assert_eq!(vm.invoke(g, &[go.clone(), canonical])?, Some(rect.clone()));
    let after = vm.resource_usage()?;
    assert_eq!(after.native_allocations, before.native_allocations);
    assert_eq!(after.native_buffer_bytes, before.native_buffer_bytes);

    let sig = vm.assembly(core)?.method(rows[0])?.signature.params[1].clone();
    let (_, span) = managed_utf16::parameter(&mut vm, core, &sig).context("exact span")?;
    let storage = vm.default_value(&span)?;
    let array = vm.new_array(span, vec![storage])?;
    let _array = vm.root(array)?;
    let reference = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
    let go_raw = vm.get_field(go.as_object()?, "m_CachedPtr")?;
    let rect_raw = vm.get_field(rect.as_object()?, "m_CachedPtr")?;
    let g_leaf = MethodHandle::new(core, rows[0]);
    let c_leaf = MethodHandle::new(core, rows[1]);
    for (method, good, wrong) in [
        (g_leaf.clone(), go_raw.clone(), rect_raw.clone()),
        (c_leaf.clone(), rect_raw.clone(), go_raw.clone()),
    ] {
        for args in [
            vec![Value::NativeInt(0), reference.clone()],
            vec![wrong, reference.clone()],
            vec![good.clone(), Value::NativeInt(0)],
        ] {
            assert!(vm.invoke(method.clone(), &args).is_err());
        }
        assert_eq!(
            vm.invoke(method, &[good, reference.clone()])?,
            Some(Value::NativeInt(0))
        );
    }

    put_fields(
        &mut vm,
        &reference,
        &[
            ("begin", Value::NativeInt(12_345)),
            ("length", Value::I32(2)),
        ],
    )?;
    assert!(
        vm.invoke(g_leaf.clone(), &[go_raw.clone(), reference.clone()])
            .is_err()
    );
    assert!(
        vm.invoke(c_leaf.clone(), &[rect_raw.clone(), reference.clone()])
            .is_err()
    );
    put_fields(
        &mut vm,
        &reference,
        &[("begin", Value::NativeInt(0)), ("length", Value::I32(0))],
    )?;
    lifecycle::destroy_now(&e, &mut vm, id)?;
    for (leaf, raw) in [(g_leaf, go_raw), (c_leaf, rect_raw)] {
        let error = vm
            .invoke(leaf, &[raw, reference.clone()])
            .unwrap_err()
            .to_string();
        ensure!(error.contains("MissingReferenceException"), "{error}");
    }
    println!(
        "{version}: real distinct MethodDefs for both string gateways; native ancestry, rooted identity/72 repeats, optional exact/ASCII case and fallback order, mounted/foreign/unknown/stale controls"
    );
    Ok(())
}
