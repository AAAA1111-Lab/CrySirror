// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind::{core::create_game_object, extras::get_field},
    lifecycle, session,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use crysirror_dotnet::clr::{MethodHandle, Value, value::ManagedByRef};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_DESTROYING607_FIXTURE").context("exact .7 fixture root")?,
    ))
}

struct Temp(PathBuf);
impl Temp {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().canonicalize()?.join(format!(
            "crysirror-destroying607-test-{}-{}",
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
#[ignore = "requires exact mounted 6000.7 Linux Mono modules and four authored scene fixtures"]
fn unity_mono_607_destroying_active_player() -> Result<()> {
    let fixture = fixture()?;
    for route in 1..=4 {
        let state = Temp::new()?;
        let asset = fixture.join(route.to_string());
        let project = serde_json::from_value(serde_json::json!({
            "schema":2,"name":"unity-test-destroying607","content_revision":"1","assets":"game","canvas":[640,480],
            "clients":[{"name":"game","adapter":"unity","game":"test-only-destroying607",
                "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[640,480]}}]
        }))?;
        let mut reg = crysirror_runtime::AdapterRegistry::default();
        crate::player::register(&mut reg)?;
        let mut rt =
            crysirror_runtime::runtime::Runtime::with_asset_root(project, &asset, &state.0, reg)?;
        let until = Instant::now() + Duration::from_secs(15);
        rt.host.window_focused = Some(true);
        while rt.poll_vm_preparations()? {
            ensure!(Instant::now() < until, "607 Player boot timeout");
            std::thread::sleep(Duration::from_millis(2));
        }
        for frame in 0..16 {
            rt.tick_control(16, InputFrame::default())
                .with_context(|| format!(".7 route {route}, frame {frame}"))?;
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
            .filter_map(|s| s.strip_prefix("CRYS607DESTROY:"))
            .collect::<Vec<_>>();
        let marker = |name: &str| -> Result<usize> {
            ensure!(
                steps.iter().filter(|&&m| m == name).count() == 1,
                "missing/duplicate {name}: {log}"
            );
            Ok(steps.iter().position(|&m| m == name).unwrap())
        };
        let chain = |labels: &[&str]| -> Result<()> {
            let indexes = labels
                .iter()
                .map(|l| marker(*l))
                .collect::<Result<Vec<_>>>()?;
            ensure!(
                indexes.windows(2).all(|w| w[0] < w[1]),
                "bad {labels:?}: {log}"
            );
            Ok(())
        };
        println!("6000.7 route {route}: {}", steps.join(" -> "));
        ensure!(!log.contains("607 owner mismatch"), "{log}");
        chain(&[
            "early-awake",
            "original-names",
            "awake-or-enable-0",
            "before-request",
            "disable-0",
            "other-parent-in-disable",
            "final-live-frames",
        ])?;
        chain(&["early-awake", "awake-or-enable-1", "before-request"])?;
        if route == 4 {
            chain(&[
                "disable-0",
                "destroy-component-no-owner-mark",
                "same-live-parent-in-component-destroy",
                "component-return-with-owners-live",
                "final-live-frames",
            ])?;
            ensure!(steps.len() == 11 && !steps.contains(&"disable-1"), "{log}");
        } else {
            for owner in ["Parent 父🧪", "Child 子"] {
                let expected = format!(
                    "Trying to instantiate 'Source 雛🚀' as child of '{owner}', but that parent is currently being destroyed."
                );
                ensure!(log.matches(&expected).count() == 1, "{log}");
            }
            chain(&[
                "disable-0",
                "destroy-root-before-child",
                "refused-root",
                "other-parent-in-destroy",
                "before-child-mark-clone",
                "destroy-child-after-root",
                "refused-child",
                "final-live-frames",
            ])?;
            chain(&["disable-1", "destroy-root-before-child"])?;
            match route {
                1 => chain(&["refused-child", "immediate-return", "final-live-frames"])?,
                2 => chain(&[
                    "disable-1",
                    "disable-0",
                    "zero-delay-queued-before-mark",
                    "destroy-root-before-child",
                ])?,
                3 => chain(&[
                    "before-request",
                    "positive-delay-queued-before-mark",
                    "not-yet-due",
                    "disable-0",
                ])?,
                _ => unreachable!(),
            }
            ensure!(steps.len() == if route == 3 { 17 } else { 16 }, "{log}");
        }
    }
    Ok(())
}

#[test]
#[ignore = "very specific original .7 CIL and exact Linux module span ownership"]
fn unity_mono_607_destroying_original_abi_controls() -> Result<()> {
    let dir = fixture()?.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for n in ["ManagedKernel", "Scripting"] {
        vm.load_assembly(&std::fs::read(
            dir.join(format!("UnityEngine.{n}Module.dll")),
        )?)?;
    }
    let a = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let e = session::empty_engine_for_target(VERSION, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "test-only-destroying607")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("asset owner")?
        .platform = 19;
    assert!(!install_query(&mut vm, &e));
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("asset owner")?
        .platform = 24;
    let s = shape(&mut vm, &e).context("exact stock ABI")?;
    let cl = MethodHandle::new(a, 0x060025af);
    let is = MethodHandle::new(a, 0x0600240d);
    let q = MethodHandle::new(a, 0x0600243b);
    let get = MethodHandle::new(a, 0x060025b4);
    let read = MethodHandle::new(a, 0x06002545);
    let scene = e
        .world()?
        .new_scene("Test-only scene", "Assets/TestOnly/Owner.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let id = create_game_object(&e, &mut vm, None, "Source 雛🚀\0Ignored", false)?;
    let par = create_game_object(&e, &mut vm, None, "Parent 父🧪", false)?;
    let tr = e.world()?.transform_of(par)?;
    let source = e.world()?.wrapper(id)?;
    let parent = e.world()?.wrapper(par)?;
    let transform = e.world()?.wrapper(tr)?;
    let raw = Value::NativeInt(id as isize);
    let pw = Value::NativeInt(tr as isize);
    let err = vm
        .invoke(q.clone(), &[raw.clone()])
        .unwrap_err()
        .to_string();
    ensure!(err.contains(IS_DESTROYING), "{err}");
    let err = vm
        .invoke(get.clone(), &[raw.clone(), Value::Null])
        .unwrap_err()
        .to_string();
    ensure!(err.contains(GET_NAME), "{err}");
    crate::native::bind::install(&mut vm, &e);
    assert_eq!(
        vm.invoke(is.clone(), &[source.clone()])?,
        Some(Value::I32(0))
    );
    assert!(vm.invoke(q.clone(), &[Value::NativeInt(0)]).is_err());
    assert!(vm.invoke(q.clone(), &[pw.clone()]).is_err());
    assert!(
        vm.invoke(q.clone(), &[Value::NativeInt(isize::MAX)])
            .is_err()
    );
    assert!(vm.invoke(get.clone(), &[raw.clone(), Value::Null]).is_err());

    let want: Vec<_> = "Source 雛🚀".encode_utf16().collect();
    let name = vm.invoke(read, &[source])?.context("stock native name")?;
    assert_eq!(vm.string_value(&name)?, want);
    let name = vm
        .invoke(MethodHandle::new(a, 0x06002545), &[transform])?
        .context("Transform owner name")?;
    assert_eq!(
        vm.string_value(&name)?,
        "Parent 父🧪".encode_utf16().collect::<Vec<_>>()
    );
    let span = vm.default_value(&s.span)?;
    let array = vm.new_array(s.span.clone(), vec![span])?;
    let _root = vm.root(array)?;
    let out = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
    vm.invoke(get.clone(), &[raw.clone(), out.clone()])?;
    let span = managed_utf16::typed_referenced_value(&vm, &out, &s.span)?;
    let ptr = get_field(&vm, &span, "begin")?.as_native_int()? as usize;
    let n = get_field(&vm, &span, "length")?.as_i32()? as usize * 2;
    assert_eq!(n, want.len() * 2);
    let err = vm
        .invoke(get.clone(), &[raw.clone(), out.clone()])
        .unwrap_err()
        .to_string();
    ensure!(err.contains("fresh output span"), "{err}");
    let unchanged = managed_utf16::typed_referenced_value(&vm, &out, &s.span)?;
    assert_eq!(get_field(&vm, &unchanged, "begin")?, Value::NativeInt(ptr as isize));
    assert_eq!(get_field(&vm, &unchanged, "length")?, Value::I32(want.len() as i32));
    vm.check_owned_guest_range(ptr, n)?;
    vm.collect_garbage()?;
    let t = vm.find_type(s.span.assembly, "UnityEngine.Bindings.OutStringMarshaller")?;
    let ta = vm.assembly(t.assembly)?;
    let method = ta
        .type_def(t.token)?
        .methods
        .iter()
        .copied()
        .find(|&x| {
            ta.method(x).is_ok_and(|m| {
                m.name == "GetStringAndDispose"
                    && m.signature.params == [TypeSig::ValueType(s.span.token)]
            })
        })
        .context("actual stock string disposer")?;
    let saved = vm
        .invoke(MethodHandle::new(t.assembly, method), &[span])?
        .context("detached original name")?;
    assert_eq!(vm.string_value(&saved)?, want);
    assert!(vm.check_owned_guest_range(ptr, n).is_err());

    // Direct ABI controls seed the established internal phase; the public
    // Player test proves production transitions without injected state.
    e.world()?
        .destruction607
        .insert(par, Destruction607::Unverified);
    assert!(vm.invoke(is.clone(), &[parent.clone()]).is_err());
    let c0 = e.world()?.objects.len();
    assert!(
        vm.invoke(cl.clone(), &[raw.clone(), pw.clone(), Value::I32(1)])
            .is_err()
    );
    assert_eq!(e.world()?.objects.len(), c0);
    e.world()?.destruction607.insert(par, Destruction607::Mark);
    assert_eq!(vm.invoke(is, &[parent])?, Some(Value::I32(1)));
    let clone = vm
        .invoke(cl, &[raw.clone(), pw, Value::I32(1)])?
        .context("stock raw leaf returns unparented handle")?
        .as_native_int()?;
    let (new, clt) = {
        let w = e.world()?;
        let new = *w
            .roots(scene)
            .iter()
            .find(|&&x| x != id && x != par)
            .context("new root from native fallback")?;
        (new, w.transform_of(new)?)
    };
    let w = e.world()?;
    let new_wrapper = w.wrapper(new)?.as_object()?;
    assert!(vm.gc_handle_targets(clone, new_wrapper));
    assert_eq!(w.tr(clt)?.parent, None);
    assert!(w.tr(tr)?.children.is_empty());
    drop(w);
    e.world()?.forget(&mut vm, par)?;
    assert!(e.world()?.destruction607.is_empty());
    assert!(vm.invoke(q, &[Value::NativeInt(par as isize)]).is_err());
    lifecycle::destroy_now(&e, &mut vm, new)?;
    assert!(!vm.gc_handle_targets(clone, new_wrapper));
    println!(
        "6000.7 exact CIL query/name ownership, native dying-parent fallback, unknown and stale refusal"
    );
    Ok(())
}
