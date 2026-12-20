// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{assets::Source, bind::core::create_game_object, loader, session};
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

struct State(PathBuf);
impl State {
    fn create() -> Result<Self> {
        let p = std::env::temp_dir().canonicalize()?.join(format!(
            "crysirror-immediate-witness-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
        ));
        std::fs::create_dir(&p)?;
        Ok(Self(p))
    }
}
impl Drop for State {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MODERN_IMMEDIATE_FIXTURE").context("fixture path")?,
    ))
}

#[test]
#[ignore = "authored scene & TextAsset with exact standalone Linux Mono references"]
fn unity_mono_modern_immediate_public_player() -> Result<()> {
    let witness = fixture()?;
    for route in [1, 2] {
        let state = State::create()?;
        let project = serde_json::from_value(serde_json::json!({
            "schema":2,"name":"unity-modern-immediate-destroy","content_revision":"1",
            "assets":"game","canvas":[1280,720],
            "clients":[{"name":"game","adapter":"unity","game":"modern-immediate-witness",
                "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
        }))?;
        let mut reg = crysirror_runtime::AdapterRegistry::default();
        crate::player::register(&mut reg)?;
        let assets = witness.join(route.to_string());
        let mut rt =
            crysirror_runtime::runtime::Runtime::with_asset_root(project, &assets, &state.0, reg)?;
        rt.host.window_focused = Some(true);
        let until = Instant::now() + Duration::from_secs(15);
        while rt.poll_vm_preparations()? {
            ensure!(
                Instant::now() < until,
                "DestroyImmediate Player boot timeout"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..8 {
            rt.tick_control(16, InputFrame::default())?;
        }
        let snap = rt.host.log_snapshot(ClientId(1))?;
        let log = snap
            .records
            .iter()
            .map(|r| r.message.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let actual: Vec<_> = log
            .lines()
            .filter_map(|x| x.strip_prefix("CRYS-MODERN-IMMEDIATE:"))
            .collect();
        let expected: &[&str] = if route == 1 {
            &[
                "mounted",
                "start",
                "request-root",
                "root-retired-before-return",
                "observed-in-late-update",
                "no-duplicate-or-asset-loss",
            ]
        } else {
            &[
                "mounted",
                "start",
                "request-component-true",
                "same-component-reentry-rejected",
                "component-retired-before-return",
                "observed-in-late-update",
                "no-duplicate-or-asset-loss",
            ]
        };
        println!(
            "{} role {route}: {}",
            witness.display(),
            actual.join(" -> ")
        );
        ensure!(
            actual == expected && !log.contains("Immediate lifecycle mismatch"),
            "{log}"
        );
        if route == 2 {
            ensure!(
                log.lines().filter(|r| r.contains(DUPLICATE)).count() == 1,
                "exact duplicate diagnostic once: {log}"
            );
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires exact UnityEngine.CoreModule and the authored read-only asset"]
fn unity_mono_modern_immediate_original_cil_and_ownership() -> Result<()> {
    let witness = fixture()?;
    let v = witness
        .file_name()
        .and_then(|n| n.to_str())
        .context("profile")?;
    let dir = witness.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for n in [
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        if dir.join(n).is_file() {
            vm.load_assembly(&std::fs::read(dir.join(n))?)?;
        }
    }
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine(v, [640, 480]);
    session::mount_test_assets(&e, &dir, "modern-immediate")?;
    let managers = e.files()?.player_file("globalgamemanagers")?;
    assert!(installed(&vm, &e).is_none());
    e.bundles()?.resource_file = Some(managers);
    Arc::get_mut(&mut e.files()?.files[managers].file)
        .context("asset owner")?
        .platform = 19;
    assert!(installed(&vm, &e).is_none());
    assert!(!install(&mut vm, &e));
    Arc::get_mut(&mut e.files()?.files[managers].file)
        .context("asset owner")?
        .platform = 24;
    let (_, p, n) = installed(&vm, &e).context("original scoped exact signature")?;
    let public = MethodHandle::new(a, p);
    let native = MethodHandle::new(a, n);
    let f = e.files()?.player_file("level0")?;
    let text = loader::load(
        &e,
        &mut vm,
        Source {
            file: f,
            path_id: 999,
        },
    )?
    .context("authored TextAsset")?;
    assert!(matches!(&e.world()?.obj(text)?.kind, Kind::Asset(_)));
    let asset = e.world()?.wrapper(text)?;
    let h = e
        .world()?
        .new_scene("Immediate authority", "Immediate.unity", 0);
    e.world()?.scene_mut(h).unwrap().loaded = true;
    e.world()?.active_scene = h;
    let id = create_game_object(&e, &mut vm, None, "Immediate authority", false)?;
    let tr = e.world()?.transform_of(id)?;
    let wrapper = e.world()?.wrapper(id)?;
    let _root = vm.root(wrapper.as_object()?)?;
    let raw = vm.get_field(wrapper.as_object()?, "m_CachedPtr")?;
    let red = vm
        .invoke(public.clone(), &[wrapper.clone(), Value::I32(0)])
        .unwrap_err()
        .to_string();
    ensure!(red.contains(BIND), "{red}");
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, BIND, 2, true));
    assert!(!vm.has_any_binding(OWNER, PUBLIC, 2, true));
    let outside = vm
        .invoke(public.clone(), &[wrapper.clone(), Value::I32(0)])
        .unwrap_err()
        .to_string();
    ensure!(outside.contains(CONTEXT), "{outside}");
    vm.invoke(public.clone(), &[Value::Null, Value::I32(1)])?;
    {
        let _scope = update_scope(&e, "Update").context("non-production direct scope control")?;
        {
            let _subscope = callback_scope(&e, "OnRenderObject").context("masked nested scope")?;
            let nested = vm
                .invoke(public.clone(), &[wrapper.clone(), Value::I32(0)])
                .unwrap_err()
                .to_string();
            ensure!(nested.contains(CONTEXT), "{nested}");
        }
        assert!(in_update(&e));
        for allow in [0, 1] {
            let err = vm
                .invoke(public.clone(), &[asset.clone(), Value::I32(allow)])
                .unwrap_err()
                .to_string();
            ensure!(err.contains("only live scene GameObjects"), "{err}");
        }
        assert!(
            vm.invoke(
                native.clone(),
                &[Value::NativeInt(tr as isize), Value::I32(0)]
            )
            .is_err()
        );
        assert!(
            vm.invoke(native.clone(), &[raw.clone(), Value::I32(2)])
                .is_err()
        );
        assert!(
            vm.invoke(
                native.clone(),
                &[Value::NativeInt(isize::MAX), Value::I32(0)]
            )
            .is_err()
        );
        assert!(e.world()?.wrapper(id).is_ok());
        vm.invoke(public.clone(), &[wrapper.clone(), Value::I32(1)])?;
        let stale = vm
            .invoke(native, &[raw, Value::I32(0)])
            .unwrap_err()
            .to_string();
        ensure!(stale.contains("MissingReferenceException"), "{stale}");
        assert!(e.world()?.wrapper(id).is_err());
        assert_eq!(
            vm.get_field(wrapper.as_object()?, "m_CachedPtr")?,
            Value::NativeInt(0)
        );
        assert_eq!(e.world()?.wrapper(text)?, asset);
    }
    assert!(!in_update(&e));
    vm.invoke(public, &[wrapper, Value::I32(0)])?;
    assert!(e.schedule()?.destroy.is_empty());
    println!(
        "{v}: missing before bridge; exact scoped synchronous return; TextAsset protected under both bools; stale/wrong/required and nested render controls clean"
    );
    Ok(())
}

#[test]
fn modern_immediate_not_registered_without_exact_mounted_profile() {
    for v in [
        "3.0.0",
        "5.5.6f1",
        "2019.4.9f1",
        "2023.2.22f1",
        "6000.0.85f2",
        "6000.7.0f1",
    ] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = session::empty_engine(v, [640, 480]);
        crate::native::bind::install(&mut vm, &e);
        assert!(!vm.has_any_binding(OWNER, BIND, 2, true), "{v}");
        assert!(vm.has_any_binding(OWNER, PUBLIC, 2, true), "{v}");
    }
}
