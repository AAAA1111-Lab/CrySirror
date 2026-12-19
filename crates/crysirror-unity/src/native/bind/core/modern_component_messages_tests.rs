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
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_COMPONENT_MESSAGE_FIXTURE")
            .context("fixture version directory")?,
    ))
}
struct TestState(PathBuf);
impl TestState {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-component-message-test-{}-{}",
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
#[ignore = "needs exact stock Linux Mono modules and the one-byte disabled receiver scene"]
fn unity_mono_modern_component_message_public_player() -> Result<()> {
    let root = fixture()?;
    let state = TestState::new()?;
    let asset = root.join("1");
    let project = serde_json::from_value(serde_json::json!({
        "schema": 2, "name": "unity-component-messages", "content_revision": "1",
        "assets": "game", "canvas": [640,480],
        "clients":[{"name":"game","adapter":"unity","game":"component-message-fixture",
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
        .filter_map(|s| s.strip_prefix("CRYS-MSG:"))
        .collect::<Vec<_>>();
    println!("{root:?}: {}", steps.join(" -> "));
    ensure!(!log.contains("Message dispatch mismatch"), "{log}");
    assert_eq!(
        steps,
        [
            "awake-route",
            "enable",
            "local-go-child",
            "local-component-child",
            "boxed-37",
            "first-method",
            "down-go-parent",
            "down-go-child",
            "down-component-parent",
            "down-component-child",
            "up-go-child",
            "up-go-parent",
            "up-component-child",
            "up-component-parent",
            "start-complete",
            "inactive",
            "inherited",
            "surviving-parent-parent",
            "retired"
        ],
        "{log}"
    );
    ensure!(log.contains("SendMessage cannot be called during Awake, CheckConsistency, or OnValidate. (Controller: AwakeDelivery)"), "{log}");
    ensure!(
        log.contains("Calling function Ping with no parameters but the function requires 1."),
        "{log}"
    );
    ensure!(
        !log.contains("has no receiver") && !log.contains("NoSuchReceiver"),
        "{log}"
    );
    Ok(())
}

fn public_tokens(version: &str) -> Option<[u32; 6]> {
    Some(match version {
        "2023.2.22f1" => [
            0x06001f63, 0x06001f66, 0x06001f69, 0x06001eea, 0x06001ef0, 0x06001ef2,
        ],
        "6000.0.85f2" => [
            0x060020fb, 0x060020fe, 0x06002101, 0x0600207b, 0x06002081, 0x06002083,
        ],
        "6000.7.0f1" => [
            0x060023f2, 0x060023f5, 0x060023f8, 0x06002331, 0x06002337, 0x06002339,
        ],
        _ => return None,
    })
}
#[test]
#[ignore = "needs six stock MethodDefs matched to a mounted Linux player profile"]
fn unity_mono_modern_component_message_original_abi() -> Result<()> {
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
    let guest = vm.load_assembly(&std::fs::read(dir.join("Assembly-CSharp.dll"))?)?;
    let e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "component-message-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    assert!(!install(&mut vm, &e));
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 19;
    assert!(!install(&mut vm, &e));
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 24;

    let scene = e
        .world()?
        .new_scene("Names", "TestOnly/ComponentMessages.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let id = create_game_object(&e, &mut vm, None, "Dispatch", false)?;
    let tr = e.world()?.transform_of(id)?;
    let go = e.world()?.wrapper(id)?;
    let transform = e.world()?.wrapper(tr)?;
    let name = Value::Object(vm.string("Ping")?);
    let arg = Value::Object(vm.string("abi")?);
    let _name = vm.root(name.as_object()?)?;
    let _arg = vm.root(arg.as_object()?)?;
    let rows = profile(version).context("exact profile")?;
    let callers = public_tokens(version).context("exact public overloads")?;
    for (i, tok) in callers.into_iter().enumerate() {
        let o = if i < 3 { go.clone() } else { transform.clone() };
        let error = vm
            .invoke(
                MethodHandle::new(core, tok),
                &[o, name.clone(), arg.clone(), Value::I32(0)],
            )
            .unwrap_err()
            .to_string();
        ensure!(error.contains(LEAVES[i % 3]), "{error}");
    }
    crate::native::bind::install(&mut vm, &e);
    let receive = vm.find_type(guest, "TagQueryLifecycle")?;
    let script_id = crate::native::bind::core::add_component(&e, &mut vm, id, &receive)?;
    {
        let mut w = e.world()?;
        let Kind::Script(s) = &mut w.obj_mut(script_id)?.kind else {
            anyhow::bail!("real script expected")
        };
        s.enabled = false;
    }
    assert!(!install(&mut vm, &e), "no duplicate static routes");
    let before = vm.resource_usage()?;
    for (i, tok) in callers.into_iter().enumerate() {
        let owner = if i < 3 { GO } else { COMPONENT };
        assert!(
            vm.has_any_binding(owner, LEAVES[i % 3], 4, true),
            "true missing slot"
        );
        let o = if i < 3 { go.clone() } else { transform.clone() };
        for mode in [0, 1] {
            assert_eq!(
                vm.invoke(
                    MethodHandle::new(core, tok),
                    &[o.clone(), name.clone(), arg.clone(), Value::I32(mode)]
                )?,
                None
            );
        }
    }
    vm.collect_garbage()?;
    let after = vm.resource_usage()?;
    assert_eq!(after.native_allocations, before.native_allocations);
    assert_eq!(after.native_buffer_bytes, before.native_buffer_bytes);

    let param = vm.assembly(core)?.method(rows[0])?.signature.params[1].clone();
    let (_, span) = managed_utf16::parameter(&mut vm, core, &param).context("original span")?;
    let storage = vm.default_value(&span)?;
    let array = vm.new_array(span, vec![storage])?;
    let _array = vm.root(array)?;
    let input = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
    let go_raw = vm.get_field(go.as_object()?, "m_CachedPtr")?;
    let tr_raw = vm.get_field(transform.as_object()?, "m_CachedPtr")?;
    for (i, tok) in rows.into_iter().enumerate() {
        let method = MethodHandle::new(core, tok);
        let (good, wrong) = if i < 3 {
            (go_raw.clone(), tr_raw.clone())
        } else {
            (tr_raw.clone(), go_raw.clone())
        };
        assert_eq!(
            vm.invoke(
                method.clone(),
                &[good.clone(), input.clone(), Value::Null, Value::I32(0)]
            )?,
            None
        );
        for bad in [
            vec![wrong, input.clone(), Value::Null, Value::I32(0)],
            vec![
                Value::NativeInt(0),
                input.clone(),
                Value::Null,
                Value::I32(0),
            ],
            vec![
                good.clone(),
                Value::NativeInt(0),
                Value::Null,
                Value::I32(0),
            ],
        ] {
            assert!(vm.invoke(method.clone(), &bad).is_err());
        }
        put_fields(
            &mut vm,
            &input,
            &[
                ("begin", Value::NativeInt(72_271)),
                ("length", Value::I32(2)),
            ],
        )?;
        assert!(
            vm.invoke(method, &[good, input.clone(), Value::Null, Value::I32(0)])
                .is_err()
        );
        put_fields(
            &mut vm,
            &input,
            &[("begin", Value::NativeInt(0)), ("length", Value::I32(0))],
        )?;
    }
    lifecycle::destroy_now(&e, &mut vm, id)?;
    for (i, tok) in rows.into_iter().enumerate() {
        let raw = if i < 3 {
            go_raw.clone()
        } else {
            tr_raw.clone()
        };
        let error = vm
            .invoke(
                MethodHandle::new(core, tok),
                &[raw, input.clone(), Value::Null, Value::I32(0)],
            )
            .unwrap_err()
            .to_string();
        ensure!(error.contains("MissingReferenceException"), "{error}");
    }
    println!(
        "{version}: six true public exact MethodDefs; same-domain payload/disabled targets, no native allocation growth, mounted/foreign/stale and unowned input negatives"
    );
    Ok(())
}
