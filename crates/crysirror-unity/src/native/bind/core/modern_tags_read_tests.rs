// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind::{
        core::create_game_object,
        extras::{get_field, put_fields},
    },
    session,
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

struct TestState(PathBuf);

impl TestState {
    fn create() -> Result<Self> {
        let root = std::env::temp_dir().canonicalize()?.join(format!(
            "crysirror-gameobject-tags-{}-{}",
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
        std::env::var_os("UNITY_GAMEOBJECT_TAG_FIXTURE").context("fixture")?,
    ))
}

#[test]
#[ignore = "requires exact original Linux Mono framework and authored GameObject tag fixtures"]
fn unity_mono_gameobject_tag_public_runtime() -> Result<()> {
    let witness = fixture()?;
    for role in [1, 2] {
        let assets = witness.join(role.to_string());
        let state = TestState::create()?;
        let project = serde_json::from_value(serde_json::json!({
            "schema":2,"name":"unity-gameobject-tag","content_revision":"1",
            "assets":"game","canvas":[1280,720],
            "clients":[{"name":"game","adapter":"unity","game":"gameobject-tag-witness",
                "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[1280,720]}}]
        }))?;
        let mut registry = crysirror_runtime::AdapterRegistry::default();
        crate::player::register(&mut registry)?;
        let mut rt = crysirror_runtime::runtime::Runtime::with_asset_root(
            project, &assets, &state.0, registry,
        )?;
        rt.host.window_focused = Some(true);
        let until = Instant::now() + Duration::from_secs(15);
        while rt.poll_vm_preparations()? {
            ensure!(Instant::now() < until, "GameObject tag Player boot timeout");
            std::thread::sleep(Duration::from_millis(2));
        }
        for _ in 0..6 {
            rt.tick_control(16, InputFrame::default())?;
        }
        let snapshot = rt.host.log_snapshot(ClientId(1))?;
        let log = snapshot
            .records
            .iter()
            .map(|m| m.message.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let marks = log
            .lines()
            .filter_map(|x| x.strip_prefix("CRYS-GO-TAG:"))
            .collect::<Vec<_>>();
        ensure!(
            marks
                == [
                    "before",
                    "awake",
                    "after",
                    if role == 1 {
                        "owned-custom"
                    } else {
                        "owned-builtin"
                    },
                    "failed-lookups-return-false",
                    "update"
                ],
            "{log}"
        );
        for expected in [
            "Tag: Unlisted is not defined.",
            "Tag: spare is not defined.",
            "Tag: Spare is not defined.",
            "Tag: tag name is null or empty.",
        ] {
            ensure!(
                log.contains(expected),
                "missing diagnostic {expected}: {log}"
            );
        }
        ensure!(!log.contains("GameObject tag read mismatch"), "{log}");
        println!(
            "{}: serialized GameObject {role}: {}; invalid tags logged without throwing",
            witness.display(),
            marks.join(" -> ")
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires exact original Linux Mono framework and authored GameObject tag fixtures"]
fn unity_mono_gameobject_tag_original_abi_lifetime_and_rejection() -> Result<()> {
    let witness = fixture()?;
    let version = witness
        .file_name()
        .and_then(|n| n.to_str())
        .context("fixture version")?;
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
    let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
    let mut e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "gameobject-tag-witness")?;
    let ix = e.files()?.player_file("globalgamemanagers")?;
    let tags = {
        let file = &e.files()?.files[ix].file;
        let obj = file
            .objects
            .iter()
            .find(|o| o.class_id == 78)
            .context("actual mounted tags")?;
        let data = file.bytes(obj)?;
        let mut r = Reader::new(&data);
        (0..r.count(4)?)
            .map(|_| r.string())
            .collect::<anyhow::Result<Vec<_>>>()?
    };
    let owned = Arc::get_mut(&mut e).context("test owns engine")?;
    owned.tags = tags;
    assert_eq!(owned.tags, vec!["窗边😀", "Spare"]);
    assert!(
        shape(&mut vm, &e).is_none(),
        "must have mounted auxiliary state"
    );
    e.bundles()?.resource_file = Some(ix);
    Arc::get_mut(&mut e.files()?.files[ix].file)
        .context("fixture owns managers")?
        .platform = 19;
    assert!(
        shape(&mut vm, &e).is_none(),
        "other platform must not gain scoped imports"
    );
    Arc::get_mut(&mut e.files()?.files[ix].file)
        .context("fixture owns managers")?
        .platform = 24;
    let shape = shape(&mut vm, &e).context("exact Linux gameobject tag owner and CIL")?;

    let tag = vm.find_method(core, OWNER, GET, 0)?;
    let read_ic = vm.find_method(core, OWNER, GET_IC, 2)?;
    let compare_ic = vm.find_method(core, OWNER, CMP_IC, 2)?;
    let compare = shape.cmp_public;
    let scene = e
        .world()?
        .new_scene("Tag authority", "TagAuthority.unity", 0);
    e.world()?.active_scene = scene;
    let id = create_game_object(&e, &mut vm, None, "Tag Read Probe", false)?;
    e.world()?.go_mut(id)?.tag = "窗边😀".into();
    let go = e.world()?.wrapper(id)?;
    let raw = vm.get_field(go.as_object()?, "m_CachedPtr")?;
    let no_tag = vm
        .invoke(tag.clone(), std::slice::from_ref(&go))
        .unwrap_err()
        .to_string();
    let no_compare = vm
        .invoke(compare.clone(), &[go.clone(), Value::Null])
        .unwrap_err()
        .to_string();
    assert!(
        no_tag.contains(GET_IC) && no_compare.contains(CMP_IC),
        "{no_tag}\n{no_compare}"
    );
    println!("{version}: missing-before-bind: {no_tag}; {no_compare}");

    crate::native::bind::install(&mut vm, &e);
    assert!(vm.has_any_binding(OWNER, GET_IC, 2, true));
    assert!(vm.has_any_binding(OWNER, CMP_IC, 2, true));
    assert!(!vm.has_any_binding(OWNER, GET, 0, false));
    assert!(!vm.has_any_binding(OWNER, CMP, 1, false));
    assert!(!vm.has_any_binding(OWNER, "CompareTagHandle_Internal_Injected", 2, true));

    let before = vm.resource_usage()?;
    for _ in 0..32 {
        let label = vm
            .invoke(tag.clone(), std::slice::from_ref(&go))?
            .context("original tag getter")?;
        assert_eq!(
            vm.string_value(&label)?,
            "窗边😀".encode_utf16().collect::<Vec<_>>()
        );
        assert_eq!(
            vm.invoke(compare.clone(), &[go.clone(), label])?,
            boolean(true)
        );
    }
    let spare = vm.string("Spare")?;
    assert_eq!(
        vm.invoke(compare.clone(), &[go.clone(), Value::Object(spare)])?,
        boolean(false)
    );
    assert_eq!(
        vm.resource_usage()?.native_allocations,
        before.native_allocations
    );
    assert_eq!(
        vm.resource_usage()?.native_buffer_bytes,
        before.native_buffer_bytes
    );
    for empty in [Value::Null, Value::Object(vm.string("")?)] {
        assert_eq!(
            vm.invoke(compare.clone(), &[go.clone(), empty])?,
            boolean(false)
        );
    }
    assert!(
        e.log
            .lock()
            .unwrap()
            .iter()
            .any(|s| s == "Tag: tag name is null or empty.")
    );

    let s = vm.default_value(&shape.span)?;
    let out = vm.new_array(shape.span.clone(), vec![s])?;
    let _out = vm.root(out)?;
    let output = Value::ByRef(ManagedByRef::ArrayElement {
        array: out,
        index: 0,
    });
    vm.invoke(read_ic.clone(), &[raw.clone(), output.clone()])?;
    let span = managed_utf16::typed_referenced_value(&vm, &output, &shape.span)?;
    let at = get_field(&mut vm, &span, "begin")?.as_native_int()? as usize;
    let n = get_field(&mut vm, &span, "length")?.as_i32()? as usize * 2;
    assert!(n > 0 && vm.check_owned_guest_range(at, n).is_ok());
    vm.collect_garbage()?;
    let ty = vm.find_type(
        shape.span.assembly,
        "UnityEngine.Bindings.OutStringMarshaller",
    )?;
    let a = vm.assembly(shape.span.assembly)?;
    let dispose = a
        .type_def(ty.token)?
        .methods
        .iter()
        .copied()
        .find(|&t| {
            a.method(t).is_ok_and(|m| {
                m.name == "GetStringAndDispose"
                    && m.signature.params == [TypeSig::ValueType(shape.span.token)]
            })
        })
        .context("stock typed span disposer")?;
    let saved = vm
        .invoke(MethodHandle::new(shape.span.assembly, dispose), &[span])?
        .context("detached copied tag")?;
    assert_eq!(
        vm.string_value(&saved)?,
        "窗边😀".encode_utf16().collect::<Vec<_>>()
    );
    assert!(vm.check_owned_guest_range(at, n).is_err());
    put_fields(
        &mut vm,
        &output,
        &[
            ("begin", Value::NativeInt(at as isize)),
            ("length", Value::I32(1)),
        ],
    )?;
    assert!(
        vm.invoke(compare_ic.clone(), &[raw.clone(), output.clone()])
            .is_err()
    );

    let transform = e.world()?.transform_of(id)?;
    for (receiver, expected) in [
        (Value::NativeInt(0), "NullReferenceException"),
        (
            Value::NativeInt(transform as isize),
            "MissingReferenceException",
        ),
    ] {
        let err = vm
            .invoke(read_ic.clone(), &[receiver, output.clone()])
            .unwrap_err()
            .to_string();
        assert!(err.contains(expected), "{err}");
    }
    e.world()?.go_mut(id)?.tag = String::new();
    let undefined = vm
        .invoke(tag, std::slice::from_ref(&go))?
        .context("original Undefined fallback")?;
    assert_eq!(
        vm.string_value(&undefined)?,
        "Undefined".encode_utf16().collect::<Vec<_>>()
    );
    e.world()?.forget(&mut vm, id)?;
    let gone = vm.invoke(read_ic, &[raw, output]).unwrap_err().to_string();
    assert!(gone.contains("MissingReferenceException"), "{gone}");
    println!(
        "{version}: owned read/compare, exact typed null/foreign/stale receiver, live buffer/stock Free, 32 rounds with no native growth"
    );
    Ok(())
}

#[test]
fn gameobject_tag_read_preserves_old_aliases_and_no_bare_new_import() {
    for version in ["3.0.0", "5.5.6f1", "2019.4.9f1"] {
        let mut vm = Runtime::with_game_config(Default::default());
        let e = session::empty_engine(version, [640, 480]);
        crate::native::bind::install(&mut vm, &e);
        assert!(vm.has_any_binding(OWNER, GET, 0, false), "{version}");
        assert!(vm.has_any_binding(OWNER, CMP, 1, false), "{version}");
        assert!(vm.has_any_binding(OWNER, "set_tag", 1, false), "{version}");
        assert!(!vm.has_any_binding(OWNER, GET_IC, 2, true), "{version}");
        assert!(!vm.has_any_binding(OWNER, CMP_IC, 2, true), "{version}");
    }
}
