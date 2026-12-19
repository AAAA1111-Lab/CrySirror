// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{lifecycle, session};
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
        std::env::var_os("UNITY_MONO_SCENE_BIRTH_FIXTURE").context("fixture directory")?,
    ))
}
struct Temp(PathBuf);
impl Temp {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-scene-birth-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "requires exact original Linux Mono assemblies and the authored lifecycle fixture"]
fn unity_mono_modern_scene_birth_public_player() -> Result<()> {
    let root = fixture()?;
    let state = Temp::new()?;
    let asset = root.join("1");
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-scene-birth","content_revision":"1","assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"scene-birth-fixture",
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
    for f in 0..10 {
        rt.tick_control(16, InputFrame::default())
            .with_context(|| format!("{root:?}, frame {f}"))?;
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
        .filter_map(|s| s.strip_prefix("CRYS-SCENE-BIRTH:"))
        .collect::<Vec<_>>();
    println!("{root:?}: {}", steps.join(" -> "));
    ensure!(!log.contains("Birth lookup mismatch"), "{log}");
    assert_eq!(
        steps,
        [
            "scene-path-active",
            "default-empty-unicode",
            "born-awake",
            "born-enable",
            "new-return",
            "born-start",
            "born-disable",
            "born-enable",
            "born-disable",
            "born-destroy",
            "retired",
            "final-live-frames"
        ],
        "{log}"
    );
    Ok(())
}

#[test]
#[ignore = "uses exact official MethodDefs, mounted scene and domain-owned wrappers"]
fn unity_mono_modern_scene_birth_original_abi() -> Result<()> {
    let root = fixture()?;
    let v = root
        .file_name()
        .and_then(|x| x.to_str())
        .context("exact version folder")?;
    let dir = root.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for n in ["SharedInternals", "ManagedKernel", "Scripting"] {
        let path = dir.join(format!("UnityEngine.{n}Module.dll"));
        if path.is_file() {
            vm.load_assembly(&std::fs::read(path)?)?;
        }
    }
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine_for_target(v, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "scene-birth-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    assert!(shape(&mut vm, &e).is_none());
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("file owner")?
        .platform = 19;
    assert!(!install(&mut vm, &e));
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("file owner")?
        .platform = 24;
    let s = shape(&mut vm, &e).context("exact original constructor and Find MethodDefs")?;
    let p = profile(v).unwrap();
    let original_create = MethodHandle::new(a, p.create);
    let original_find = MethodHandle::new(a, p.find);
    let find = MethodHandle::new(a, s.find_body);
    let scene = e
        .world()?
        .new_scene("Test-only", "Assets/TestOnly/BirthFind.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let query = Value::Object(vm.string("Absent")?);
    let err = vm
        .invoke(find.clone(), &[query.clone()])
        .unwrap_err()
        .to_string();
    ensure!(err.contains(FIND), "{err}");
    let fresh = vm.new_object(&s.go)?;
    let fresh_root = vm.root(fresh)?;
    let err = vm
        .invoke(MethodHandle::new(a, s.ctor[0]), &[Value::Object(fresh)])
        .unwrap_err()
        .to_string();
    ensure!(err.contains(CREATE), "{err}");
    assert!(e.world()?.objects.is_empty());

    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(GO, CREATE, 2, true));
    assert!(vm.has_any_binding(GO, FIND, 1, true));
    assert_eq!(vm.invoke(find.clone(), &[query])?, Some(Value::Null));
    let typed_name = MethodHandle::new(a, s.ctor[1]);
    for (existing, supplied, name, ctor) in [
        (true, None, "New Game Object", s.ctor[0]),
        (false, Some(None), "New Game Object", s.ctor[1]),
        (false, Some(Some("")), "", s.ctor[1]),
        (false, Some(Some("源🚀\0abc")), "源🚀", s.ctor[1]),
    ] {
        let wrapper = if existing {
            fresh
        } else {
            vm.new_object(&s.go)?
        };
        let _root = vm.root(wrapper)?;
        let value = Value::Object(wrapper);
        let mut av = vec![value.clone()];
        if let Some(supplied) = supplied {
            av.push(match supplied {
                Some(text) => Value::Object(vm.string(text)?),
                None => Value::Null,
            });
        }
        assert_eq!(vm.invoke(MethodHandle::new(a, ctor), &av)?, None);
        let w = e.world()?;
        let id = w.id(&value)?;
        let tr = w.transform_of(id)?;
        assert_eq!(w.obj(id)?.name, name);
        assert_eq!(w.go(id)?.scene, scene);
        assert_eq!(w.go(id)?.components, [tr]);
        assert_eq!(w.tr(tr)?.parent, None);
        assert_eq!(w.roots(scene).contains(&id), true);
        assert!(w.active_in_hierarchy(id));
    }
    let value = Value::Object(fresh_root.object());
    let old_count = e.world()?.objects.len();
    let forged = vm.new_object(&vm.find_type(a, "UnityEngine.Transform")?)?;
    let _forged = vm.root(forged)?;
    let absent_name = vm.default_value(&s.span)?;
    let arr = vm.new_array(s.span.clone(), vec![absent_name])?;
    let _span = vm.root(arr)?;
    let span = Value::ByRef(ManagedByRef::ArrayElement {
        array: arr,
        index: 0,
    });
    assert!(
        vm.invoke(
            original_create.clone(),
            &[Value::Object(forged), span.clone()]
        )
        .is_err()
    );
    assert!(
        vm.invoke(original_create.clone(), &[value.clone(), span])
            .is_err()
    );
    let err = vm
        .invoke(typed_name, &[value.clone(), Value::Null])
        .unwrap_err()
        .to_string();
    ensure!(err.contains("fresh managed GameObject"), "{err}");
    assert_eq!(e.world()?.objects.len(), old_count);

    let name = Value::Object(vm.string("源🚀\0other")?);
    let _query = vm.root(name.as_object()?)?;
    let expected = vm
        .invoke(find.clone(), &[name.clone()])?
        .context("found actual source wrapper")?;
    let id = e.world()?.id(&expected)?;
    let handle = e.world()?.marshal_handle(&mut vm, id)?;
    assert!(vm.gc_handle_targets(handle, expected.as_object()?));
    vm.collect_garbage()?;
    assert_eq!(
        vm.invoke(find.clone(), &[name.clone()])?,
        Some(expected.clone())
    );
    assert!(vm.invoke(original_find, &[Value::NativeInt(1)]).is_err());
    lifecycle::destroy_now(&e, &mut vm, id)?;
    assert!(!vm.gc_handle_targets(handle, expected.as_object()?));
    assert_eq!(vm.invoke(find, &[name])?, Some(Value::Null));
    println!(
        "{v}: null/default/empty/native-NUL ctor shape, owner and type checks; exact lookup root/GC/stale"
    );
    Ok(())
}

#[test]
fn unity_mono_modern_scene_birth_never_binds_bare() {
    for v in ["2023.2.22f1", "6000.0.85f2", "6000.7.0f1"] {
        let mut vm = Runtime::new();
        let e = session::empty_engine_for_target(v, [640, 480], Some(24));
        assert!(!install(&mut vm, &e));
        assert!(!vm.has_any_binding(GO, CREATE, 2, true));
        assert!(!vm.has_any_binding(GO, FIND, 1, true));
    }
}
