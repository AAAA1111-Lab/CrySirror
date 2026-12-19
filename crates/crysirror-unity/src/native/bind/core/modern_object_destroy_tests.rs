// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{bind::core::create_game_object, session};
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

struct TestState(PathBuf);
impl TestState {
    fn create() -> Result<Self> {
        let root = std::env::temp_dir().canonicalize()?.join(format!(
            "crysirror-destroy-witness-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos(),
        ));
        std::fs::create_dir(&root)?;
        Ok(Self(root))
    }
}
impl Drop for TestState {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MODERN_DESTROY_FIXTURE").context("fixture path")?,
    ))
}

#[test]
#[ignore = "authored serialized scenes with exact standalone Linux Mono references"]
fn unity_mono_modern_destroy_public_player() -> Result<()> {
    let witness = fixture()?;
    let recursive = witness.ends_with("6000.7.0f1");
    for route in [1, 2] {
        let state = TestState::create()?;
        let project = serde_json::from_value(serde_json::json!({
            "schema":2,"name":"unity-modern-deferred-destroy","content_revision":"1",
            "assets":"game","canvas":[1280,720],
            "clients":[{"name":"game","adapter":"unity","game":"modern-destroy-witness",
                "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
        }))?;
        let mut registry = crysirror_runtime::AdapterRegistry::default();
        crate::player::register(&mut registry)?;
        let assets = witness.join(route.to_string());
        let mut rt = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &assets, &state.0, registry,
        )?;
        rt.host.window_focused = Some(true);
        let until = Instant::now() + Duration::from_secs(15);
        while rt.poll_vm_preparations()? {
            ensure!(Instant::now() < until, "Object.Destroy Player boot timeout");
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..13 {
            rt.tick_control(16, InputFrame::default())?;
        }
        let snapshot = rt.host.log_snapshot(ClientId(1))?;
        let log = snapshot
            .records
            .iter()
            .map(|m| m.message.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let actual: Vec<_> = log
            .lines()
            .filter_map(|x| x.strip_prefix("CRYS-MODERN-DESTROY:"))
            .collect();
        let expected: &[&str] = if route == 1 {
            &[
                "mounted",
                "start",
                "request-root",
                if recursive {
                    "live-return-pre-disabled-gcp"
                } else {
                    "live-return-pre-disabled-pc"
                },
                "still-live-in-late-update",
                "subtree-retired-unrelated-live",
            ]
        } else {
            &[
                "mounted",
                "start",
                "queued-two-delays",
                "paused-keeps-live",
                "still-live-in-last-update",
                "component-retired-others-live",
                "no-duplicate",
            ]
        };
        println!(
            "{} route {route}: {}",
            witness.display(),
            actual.join(" -> ")
        );
        ensure!(
            actual == expected && !log.contains("Destroy lifecycle mismatch"),
            "{log}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires mounted standalone Linux Mono original UnityEngine.CoreModule"]
fn unity_mono_modern_destroy_original_cil_and_ownership() -> Result<()> {
    let witness = fixture()?;
    let version = witness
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
    let asm = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let mut e = session::empty_engine(version, [640, 480]);
    session::mount_test_assets(&e, &dir, "modern-destroy")?;
    let managers = e.files()?.player_file("globalgamemanagers")?;
    assert!(installed(&vm, &e).is_none());
    e.bundles()?.resource_file = Some(managers);
    Arc::get_mut(&mut e.files()?.files[managers].file)
        .context("asset ownership")?
        .platform = 19;
    assert!(installed(&vm, &e).is_none());
    install(&mut vm, &e);
    assert!(!vm.has_any_binding(OWNER, BIND, 2, true));
    Arc::get_mut(&mut e.files()?.files[managers].file)
        .context("asset ownership")?
        .platform = 24;
    Arc::get_mut(&mut e)
        .context("unbound engine owner")?
        .unity_version = if version == "6000.7.0f1" {
        "6000.0.85f2"
    } else {
        "6000.7.0f1"
    }
    .into();
    assert!(
        installed(&vm, &e).is_none(),
        "wrong exact CoreModule identity"
    );
    Arc::get_mut(&mut e)
        .context("unbound engine owner")?
        .unity_version = version.into();
    let (_, p) = installed(&vm, &e).context("exact mounted stock signature")?;
    let direct = MethodHandle::new(asm, p.method);
    let public = MethodHandle::new(asm, p.body);
    let h = e
        .world()?
        .new_scene("Destroy authority", "Destroy.unity", 0);
    e.world()?.scene_mut(h).unwrap().loaded = true;
    e.world()?.active_scene = h;
    let carrier = create_game_object(&e, &mut vm, None, "Control GameObject", false)?;
    let id = create_game_object(&e, &mut vm, None, "Victim GameObject", false)?;
    let tr = e.world()?.transform_of(id)?;
    let wrapper = e.world()?.wrapper(id)?;
    let _managed_root = vm.root(wrapper.as_object()?)?;
    let raw = vm.get_field(wrapper.as_object()?, "m_CachedPtr")?;

    let red = vm
        .invoke(public.clone(), &[wrapper.clone(), Value::F32(0.0)])
        .unwrap_err()
        .to_string();
    ensure!(red.contains(BIND), "{red}");
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, BIND, 2, true));
    assert!(!vm.has_any_binding(OWNER, "Destroy", 2, true));

    let invoke_raw = |vm: &mut Runtime, arg, t| vm.invoke(direct.clone(), &[arg, t]);
    // Wrong shape, required Transform, raw unknown, mismatched cache, and
    // non-finite delays must not schedule or retire anything.
    assert!(
        run(
            &e,
            &mut vm,
            &[Value::I32(id), Value::F32(0.0)],
            p.pre_disable
        )
        .is_err()
    );
    assert!(invoke_raw(&mut vm, Value::NativeInt(tr as isize), Value::F32(0.0)).is_err());
    assert!(invoke_raw(&mut vm, Value::NativeInt(isize::MAX), Value::F32(0.0)).is_err());
    assert!(invoke_raw(&mut vm, raw.clone(), Value::F32(f32::NAN)).is_err());
    let w = wrapper.as_object()?;
    vm.set_field(w, "m_CachedPtr", Value::NativeInt(carrier as isize))?;
    assert!(invoke_raw(&mut vm, raw.clone(), Value::F32(0.0)).is_err());
    vm.set_field(w, "m_CachedPtr", raw.clone())?;
    assert!(e.schedule()?.destroy.is_empty());

    // Normal marshaler, not a direct privately routed pointer, owns these.
    vm.invoke(public.clone(), &[Value::Null, Value::F32(0.0)])?;
    {
        let mut clock = e.clock.lock().map_err(|_| anyhow::anyhow!("clock lock"))?;
        clock.time = 0.05;
        clock.fixed_time = 0.04;
    }
    vm.invoke(public.clone(), &[wrapper.clone(), Value::F32(0.5)])?;
    assert_eq!(e.schedule()?.destroy.as_slice(), &[(id, 0.04 + 0.5)]);
    vm.invoke(public.clone(), &[wrapper.clone(), Value::F32(-1.0)])?;
    vm.invoke(public.clone(), &[wrapper.clone(), Value::F32(0.25)])?;
    assert_eq!(e.schedule()?.destroy.as_slice(), &[(id, 0.04 - 1.0)]);
    assert!(e.world()?.wrapper(id).is_ok());
    crate::native::lifecycle::run_destroys(&e, &mut vm)?;
    assert!(e.world()?.wrapper(id).is_err());
    assert_eq!(vm.get_field(w, "m_CachedPtr")?, Value::NativeInt(0));
    assert!(e.world()?.wrapper(carrier).is_ok());
    assert!(!e.world()?.scene(h).unwrap().roots.contains(&id));
    vm.invoke(public, &[wrapper, Value::F32(0.0)])?;
    assert!(e.schedule()?.destroy.is_empty());
    let expired = invoke_raw(&mut vm, raw, Value::F32(0.0))
        .unwrap_err()
        .to_string();
    ensure!(expired.contains("MissingReferenceException"), "{expired}");

    println!(
        "{version}: missing-before-bind, exact original-CIL queued/retired, shortest duplicate deadline; wrong target/ABI/stale/narrow-cache/NaN denied"
    );
    Ok(())
}

#[test]
fn modern_destroy_not_registered_without_exact_mounted_profile() {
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
        assert!(!vm.has_any_binding(OWNER, BIND, 2, true), "{version}");
        assert!(vm.has_any_binding(OWNER, "Destroy", 2, true), "{version}");
        assert!(
            vm.has_any_binding(OWNER, "DestroyImmediate", 2, true),
            "{version}"
        );
    }
}
