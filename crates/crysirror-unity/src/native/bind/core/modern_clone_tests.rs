// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{assets::Source, bind::core::create_game_object, session};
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
            "crysirror-clone-witness-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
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
        std::env::var_os("UNITY_MODERN_CLONE_FIXTURE").context("fixture path")?,
    ))
}

#[test]
#[ignore = "authored exact Linux Mono hierarchy and stock frame/player modules"]
fn unity_mono_modern_clone_public_player() -> Result<()> {
    let witness = fixture()?;
    for route in [1, 2] {
        let state = State::create()?;
        let assets = witness.join(route.to_string());
        let project = serde_json::from_value(serde_json::json!({
            "schema":2,"name":"unity-modern-clone","content_revision":"1","assets":"game","canvas":[1280,720],
            "clients":[{"name":"game","adapter":"unity","game":"modern-clone-witness",
                "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
        }))?;
        let mut reg = crysirror_runtime::AdapterRegistry::default();
        crate::player::register(&mut reg)?;
        let mut rt =
            crysirror_runtime::runtime::Runtime::with_asset_root(project, &assets, &state.0, reg)?;
        rt.host.window_focused = Some(true);
        let until = Instant::now() + Duration::from_secs(15);
        while rt.poll_vm_preparations()? {
            ensure!(Instant::now() < until, "Clone Player boot timeout");
            std::thread::sleep(Duration::from_millis(2));
        }
        let pending_parent = route == 2 && witness.file_name().is_some_and(|v| v == "6000.7.0f1");
        let mut blocked = false;
        for f in 0..8 {
            let result = rt.tick_control(16, InputFrame::default());
            if pending_parent && let Err(err) = &result {
                let detail = format!("{err:?} {err}");
                ensure!(
                    f == 0 && detail.contains("GameObject::IsDestroying_Injected"),
                    "{detail}"
                );
                println!(
                    "{witness:?} route 2 intentionally pending original parent prerequisite: GameObject::IsDestroying_Injected"
                );
                blocked = true;
                break;
            }
            result.with_context(|| format!("profile {witness:?} route {route} frame {f}"))?;
        }
        if pending_parent {
            ensure!(
                blocked,
                "6.7 parent path was not expected to run without original teardown state"
            );
            continue;
        }
        let log = rt
            .host
            .log_snapshot(ClientId(1))?
            .records
            .into_iter()
            .map(|r| r.message)
            .collect::<Vec<_>>()
            .join("\n");
        let actual: Vec<_> = log
            .lines()
            .filter_map(|x| x.strip_prefix("CRYS-MODERN-CLONE:"))
            .collect();
        println!("{witness:?} route {route}: {}", actual.join(" -> "));
        let only = |name: &str| -> Result<usize> {
            ensure!(
                actual.iter().filter(|s| **s == name).count() == 1,
                "missing/duplicate {name}: {log}"
            );
            Ok(actual.iter().position(|s| *s == name).unwrap())
        };
        ensure!(
            !log.contains("Clone witness mismatch")
                && only("mounted")? < only("driver-start")?
                && only("driver-start")? < only("request")?,
            "{log}"
        );
        let next = only("next-live-frame")?;
        let gone = only("copies-retired")?;
        let expected_modes: &[i32] = if route == 1 { &[0] } else { &[1, 2] };
        for mode in expected_modes {
            let aw = only(&format!("clone-awake-{mode}"))?;
            let en = only(&format!("clone-enable-{mode}"))?;
            let st = only(&format!("clone-start-{mode}"))?;
            let dis = only(&format!("clone-disable-{mode}"))?;
            ensure!(
                only("request")? < aw && aw < en && en < st && next < dis && st < dis && dis < gone,
                "{log}"
            );
            if route == 1 {
                let ret = only("root-return")?;
                ensure!(en < ret && ret < st, "{log}");
            } else {
                let ret = only("parent-return-inactive")?;
                let act = only("parent-activated")?;
                ensure!(ret < aw && en < act && act < st, "{log}");
            }
        }
        ensure!(
            actual.len() == if route == 1 { 10 } else { 15 },
            "unexpected clone markers: {log}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "exact original clone leaves, serialized asset rejection and owner controls"]
fn unity_mono_modern_clone_original_cil_and_ownership() -> Result<()> {
    let witness = fixture()?;
    let version = witness
        .file_name()
        .and_then(|n| n.to_str())
        .context("exact version")?;
    let dir = witness.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for n in [
        "UnityEngine.SharedInternalsModule.dll",
        "UnityEngine.ManagedKernelModule.dll",
        "UnityEngine.ScriptingModule.dll",
    ] {
        let p = dir.join(n);
        if p.is_file() {
            vm.load_assembly(&std::fs::read(p)?)?;
        }
    }
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "modern-clone")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    assert!(installed(&vm, &e).is_none());
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("asset owner")?
        .platform = 19;
    assert!(!install(&mut vm, &e));
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("asset owner")?
        .platform = 24;
    let entry = installed(&vm, &e).context("exact original clone signatures")?;
    assert_eq!(entry.a, a);
    let root = MethodHandle::new(a, entry.p.root_public);
    let with_parent = MethodHandle::new(a, entry.p.parent_public);
    let private_root = MethodHandle::new(a, entry.p.root_wire);
    let private_parent = MethodHandle::new(a, entry.p.parent_wire);
    let scene = e.world()?.new_scene("Clone world", "Clone.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let id = create_game_object(&e, &mut vm, None, "Template", false)?;
    let tr = e.world()?.transform_of(id)?;
    e.world()?
        .set_local_position(tr, Vec3::new(1.0, 2.0, 3.0))?;
    let holder = create_game_object(&e, &mut vm, None, "Parent", false)?;
    let par = e.world()?.transform_of(holder)?;
    e.world()?
        .set_local_position(par, Vec3::new(10.0, 0.0, 0.0))?;
    let data = e.world()?.wrapper(id)?;
    let holder_tr = e.world()?.wrapper(par)?;
    let raw = vm.get_field(data.as_object()?, "m_CachedPtr")?;
    let par_raw = vm.get_field(holder_tr.as_object()?, "m_CachedPtr")?;
    for (m, args, leaf) in [
        (root.clone(), vec![data.clone()], ROOT_WIRE),
        (
            private_parent.clone(),
            vec![raw.clone(), par_raw.clone(), Value::I32(1)],
            PARENT_WIRE,
        ),
    ] {
        let err = vm.invoke(m, &args).unwrap_err().to_string();
        ensure!(err.contains(leaf), "stock leaf previously absent: {err}");
    }
    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OBJECT, ROOT_WIRE, 1, true));
    let parent_supported = version != "6000.7.0f1";
    assert_eq!(
        vm.has_any_binding(OBJECT, PARENT_WIRE, 3, true),
        parent_supported
    );
    assert!(!vm.has_any_binding(OBJECT, "Instantiate", 1, true));
    assert!(!vm.has_any_binding(OBJECT, "Instantiate", 3, true));

    let file = e.files()?.player_file("level0")?;
    let asset = loader::load(&e, &mut vm, Source { file, path_id: 999 })?
        .context("authored negative control TextAsset")?;
    let asset = e.world()?.wrapper(asset)?;
    let old_count = e.world()?.objects.len();
    assert!(
        vm.invoke(private_root.clone(), &[Value::NativeInt(0)])
            .is_err()
    );
    assert!(
        vm.invoke(private_root, &[Value::NativeInt(isize::MAX)])
            .is_err()
    );
    if parent_supported {
        assert!(
            vm.invoke(
                private_parent.clone(),
                &[raw.clone(), raw.clone(), Value::I32(1)]
            )
            .is_err()
        );
        assert!(
            vm.invoke(
                private_parent,
                &[raw.clone(), par_raw.clone(), Value::I32(8)]
            )
            .is_err()
        );
    }
    let err = vm.invoke(root.clone(), &[asset]).unwrap_err().to_string();
    ensure!(err.contains("only a live scene GameObject"), "{err}");
    let err = vm
        .invoke(root.clone(), &[Value::Null])
        .unwrap_err()
        .to_string();
    ensure!(
        err.contains("ArgumentException") && err.contains("Object you want to instantiate is null"),
        "{err}"
    );
    assert_eq!(e.world()?.objects.len(), old_count);
    let plain = vm
        .invoke(
            with_parent.clone(),
            &[data.clone(), Value::Null, Value::I32(1)],
        )?
        .context("stock null-parent unparented fallback")?;
    let clone = e.world()?.id(&plain)?;
    let t = e.world()?.transform_of(clone)?;
    assert_eq!(e.world()?.tr(t)?.parent, None);
    assert_eq!(e.world()?.obj(clone)?.name, "Template(Clone)");
    assert_eq!(e.world()?.world_position(t)?, Vec3::new(1.0, 2.0, 3.0));
    let handle = e.world()?.marshal_handle(&mut vm, clone)?;
    assert!(vm.gc_handle_targets(handle, plain.as_object()?));
    lifecycle::destroy_now(&e, &mut vm, clone)?;
    assert!(!vm.gc_handle_targets(handle, plain.as_object()?));
    if !parent_supported {
        let old_count = e.world()?.objects.len();
        let missing = vm
            .invoke(with_parent, &[data, holder_tr, Value::I32(1)])
            .unwrap_err()
            .to_string();
        ensure!(
            missing.contains("GameObject::IsDestroying_Injected"),
            "{missing}"
        );
        assert_eq!(e.world()?.objects.len(), old_count);
        println!(
            "{version}: exact root CIL and null-parent fallback green; nonnull parent deferred at original IsDestroying"
        );
        return Ok(());
    }
    for (world, x) in [(0, 11.0), (1, 1.0)] {
        let c = vm
            .invoke(
                with_parent.clone(),
                &[data.clone(), holder_tr.clone(), Value::I32(world)],
            )?
            .context("parent clone")?;
        let id = e.world()?.id(&c)?;
        let t = e.world()?.transform_of(id)?;
        let w = e.world()?;
        assert_eq!(w.tr(t)?.parent, Some(par));
        assert_eq!(w.world_position(t)?, Vec3::new(x, 2.0, 3.0));
        assert_eq!(w.go(id)?.scene, scene);
        assert!(!w.roots(scene).contains(&id));
    }
    e.world()?.set_local_position(par, Vec3::ZERO)?;
    e.world()?.tr_mut(par)?.scale = Vec3::ZERO;
    e.world()?.mark_changed(par);
    let count = e.world()?.objects.len();
    let err = vm
        .invoke(with_parent, &[data.clone(), holder_tr, Value::I32(1)])
        .unwrap_err()
        .to_string();
    ensure!(err.contains("singular or invalid pose"), "{err}");
    assert_eq!(e.world()?.objects.len(), count);
    assert!(e.world()?.id(&data).is_ok());
    println!(
        "{version}: exact two original clone leaves; null parent fallback; owned hierarchy/GCHandle, invalid source, parent, bool, scale and assets checked"
    );
    Ok(())
}

#[test]
fn unity_mono_modern_clone_does_not_enable_bare() {
    for v in [
        "3.0.0",
        "5.5.6f1",
        "2019.4.9f1",
        "2023.2.22f1",
        "6000.0.85f2",
        "6000.7.0f1",
    ] {
        let mut vm = Runtime::new();
        let e = session::empty_engine_for_target(v, [640, 480], Some(24));
        assert!(!install(&mut vm, &e));
        assert!(!vm.has_any_binding(OBJECT, ROOT_WIRE, 1, true));
        assert!(!vm.has_any_binding(OBJECT, PARENT_WIRE, 3, true));
    }
}
