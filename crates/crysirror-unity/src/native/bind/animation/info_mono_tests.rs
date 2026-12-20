// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::{
    PPtr, managed,
    native::{
        bind::{
            self,
            animation::{parameters::verified_linux_animation, update},
            core::{add_component, create_game_object},
            extras::get_field,
        },
        lifecycle, session,
        world::Kind as ObjectKind,
    },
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

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_ANIMATOR_LAYER_FIXTURE")
            .context("exact Animator state/layers fixture root")?,
    ))
}
struct StateDir(PathBuf);
impl StateDir {
    fn new() -> Result<Self> {
        let p = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-animator-layer-test-{}-{}",
            std::process::id(),
            SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
        ));
        std::fs::create_dir(&p)?;
        Ok(Self(p))
    }
}
impl Drop for StateDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
#[ignore = "requires exact Linux original Animator modules plus authored two-layer active controller"]
fn unity_mono_animator_layer_public_player() -> Result<()> {
    let root = fixture()?;
    let state = StateDir::new()?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-owned-animator-layer","content_revision":"1","assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"animator-layer-fixture",
                    "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[640,480]}}]
    }))?;
    let mut registry = crysirror_runtime::AdapterRegistry::default();
    crate::player::register(&mut registry)?;
    let mut rt = crysirror_runtime::runtime::Runtime::with_asset_root(
        project,
        &root.join("1"),
        &state.0,
        registry,
    )?;
    rt.host.window_focused = Some(true);
    let deadline = Instant::now() + Duration::from_secs(15);
    while rt.poll_vm_preparations()? {
        ensure!(
            Instant::now() < deadline,
            "Animator Player bootstrap timeout"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    for i in 0..16 {
        rt.tick_control(16, InputFrame::default())
            .with_context(|| format!("{root:?}, frame {i}"))?;
    }
    let text = rt
        .host
        .log_snapshot(ClientId(1))?
        .records
        .into_iter()
        .map(|r| r.message)
        .collect::<Vec<_>>()
        .join("\n");
    let markers = text
        .lines()
        .filter_map(|r| r.strip_prefix("CRYS-ANIMATOR-LAYER:"))
        .collect::<Vec<_>>();
    assert_eq!(
        markers,
        [
            "awake",
            "native-layer-lookup-and-state-membership",
            "enable",
            "start-layer-weight-isolation",
            "current-real-pose-and-no-next",
            "fade-source-and-destination-separate",
            "fade-advances-both-clips",
            "destination-current-after-fade",
            "complete-current",
            "overlay-weight-drives-pose",
        ],
        "{text}"
    );
    ensure!(!text.contains("Animator layer mismatch:"), "{text}");
    println!("{root:?}: {}", markers.join(" -> "));
    Ok(())
}

#[test]
#[ignore = "requires original AnimatorStateInfo and OutStringMarshaller with serialized Controller"]
fn unity_mono_animator_layer_typed_ownership() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|p| p.to_str())
        .context("release key")?;
    let dir = root.join("1/Smoke_Data/Managed");
    let mut vm = Runtime::with_game_config(Default::default());
    for name in ["SharedInternals", "ManagedKernel", "Scripting", "Core"] {
        let p = dir.join(format!("UnityEngine.{name}Module.dll"));
        if p.is_file() {
            vm.load_assembly(&std::fs::read(p)?)?;
        }
    }
    let asm = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.AnimationModule.dll"))?)?;
    let e = session::empty_engine_for_target(version, [640, 480], Some(24));
    session::mount_test_assets(&e, &dir, "animator-layer-fixture")?;
    let manager = e.files()?.player_file("globalgamemanagers")?;
    let level = e.files()?.player_file("level0")?;
    let get_count = vm.find_method(asm, ANIMATOR, "get_layerCount_Injected", 1)?;
    bind::install(&mut vm, &e);
    assert!(!vm.has_any_binding(ANIMATOR, "get_layerCount_Injected", 1, true));
    e.bundles()?.resource_file = Some(manager);
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 19;
    bind::install(&mut vm, &e);
    assert!(!vm.has_any_binding(ANIMATOR, "get_layerCount_Injected", 1, true));
    Arc::get_mut(&mut e.files()?.files[manager].file)
        .context("owned manager")?
        .platform = 24;
    assert_eq!(verified_linux_animation(&vm, &e), Some(asm));
    bind::install(&mut vm, &e);
    let get_name = vm.find_method(asm, ANIMATOR, "GetLayerName_Injected", 3)?;
    let query = vm.find_method(asm, ANIMATOR, "GetAnimatorStateInfo_Injected", 4)?;
    let weight = vm.find_method(asm, ANIMATOR, "GetLayerWeight_Injected", 2)?;
    let set_weight = vm.find_method(asm, ANIMATOR, "SetLayerWeight_Injected", 3)?;
    let shape = vm.assembly(asm)?.method(get_name.token)?.signature.params[2].clone();
    let (_, span_ty) =
        managed_utf16::parameter(&mut vm, asm, &shape).context("exact named UTF16 span")?;
    let def = vm.assembly(asm)?.method(query.token)?.clone();
    let layout = state_layout(&e, &mut vm, asm, &def).context("exact AnimatorStateInfo")?;
    let scene = e
        .world()?
        .new_scene("AnimatorLayers", "TestOnly/AnimatorLayers.unity", 0);
    e.world()?.scene_mut(scene).unwrap().loaded = true;
    e.world()?.active_scene = scene;
    let ty = vm.find_type(asm, ANIMATOR)?;
    let go = create_game_object(&e, &mut vm, None, "Animator with controller", false)?;
    let actor = add_component(&e, &mut vm, go, &ty)?;
    let empty_go = create_game_object(&e, &mut vm, None, "Animator without controller", false)?;
    let empty = add_component(&e, &mut vm, empty_go, &ty)?;
    {
        let mut world = e.world()?;
        let ObjectKind::Component(c) = &mut world.obj_mut(actor)?.kind else {
            unreachable!()
        };
        c.file = Some(level);
        c.fields.0.push((
            "m_Controller".into(),
            managed::Value::PPtr(PPtr {
                file_id: 0,
                path_id: 800,
            }),
        ));
    }
    let ptr = Value::NativeInt(actor as isize);
    let no_controller = Value::NativeInt(empty as isize);
    assert_eq!(
        vm.invoke(get_count.clone(), &[ptr.clone()])?,
        Some(Value::I32(2))
    );
    assert_eq!(
        vm.invoke(get_count.clone(), &[no_controller.clone()])?,
        Some(Value::I32(0))
    );
    assert_eq!(
        vm.invoke(weight.clone(), &[no_controller.clone(), Value::I32(0)])?,
        Some(Value::F32(-1.))
    );
    assert_eq!(
        vm.invoke(weight.clone(), &[ptr.clone(), Value::I32(-1)])?,
        Some(Value::F32(0.))
    );
    vm.invoke(
        set_weight.clone(),
        &[ptr.clone(), Value::I32(0), Value::F32(0.125)],
    )?;
    assert_eq!(
        vm.invoke(weight.clone(), &[ptr.clone(), Value::I32(0)])?,
        Some(Value::F32(1.))
    );
    vm.invoke(set_weight, &[ptr.clone(), Value::I32(1), Value::F32(0.625)])?;
    assert_eq!(
        vm.invoke(weight, &[ptr.clone(), Value::I32(1)])?,
        Some(Value::F32(0.625))
    );
    update(&e, &mut vm, actor, 0.02)?;
    let tr = e.world()?.transform_of(go)?;
    assert_eq!(e.world()?.local_position(tr)?.x, 7.25); // 1 + 0.625 × (11 - 1).

    let output = vm.default_value(&span_ty)?;
    let array = vm.new_array(span_ty.clone(), vec![output])?;
    let _root = vm.root(array)?;
    let output = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
    let baseline = vm.resource_usage()?;
    let out_module = span_ty.assembly;
    let out_type = vm.find_type(out_module, "UnityEngine.Bindings.OutStringMarshaller")?;
    let metadata = vm.assembly(out_module)?;
    let method = metadata
        .type_def(out_type.token)?
        .methods
        .iter()
        .copied()
        .find(|t| {
            metadata.method(*t).is_ok_and(|m| {
                m.name == "GetStringAndDispose"
                    && m.signature.params == [TypeSig::ValueType(span_ty.token)]
            })
        })
        .context("verified original string disposer")?;
    for _ in 0..4 {
        vm.invoke(
            get_name.clone(),
            &[ptr.clone(), Value::I32(1), output.clone()],
        )?;
        let span = managed_utf16::typed_referenced_value(&vm, &output, &span_ty)?;
        let addr = get_field(&vm, &span, "begin")?.as_native_int()? as usize;
        let bytes = get_field(&vm, &span, "length")?.as_i32()? as usize * 2;
        vm.check_owned_guest_range(addr, bytes)?;
        vm.collect_garbage()?;
        let copied = vm
            .invoke(MethodHandle::new(out_module, method), &[span])?
            .context("original copied string")?;
        assert_eq!(
            vm.string_value(&copied)?,
            "Overlay雪🚀".encode_utf16().collect::<Vec<_>>()
        );
        assert!(vm.check_owned_guest_range(addr, bytes).is_err());
    }
    assert_eq!(
        vm.resource_usage()?.native_allocations,
        baseline.native_allocations
    );
    assert_eq!(
        vm.resource_usage()?.native_buffer_bytes,
        baseline.native_buffer_bytes
    );

    let Value::Struct(mut sentinel) = vm.default_value(&layout.ty)? else {
        unreachable!()
    };
    let name_key = layout.fields[0].clone();
    sentinel.fields.insert(name_key, Value::I32(4369));
    let sentinel = Value::Struct(sentinel);
    let array = vm.new_array(layout.ty.clone(), vec![sentinel.clone()])?;
    let _root_state = vm.root(array)?;
    let reference = ManagedByRef::ArrayElement { array, index: 0 };
    let out = Value::ByRef(reference.clone());
    let index = |n| Value::I32(n);
    for args in [
        [no_controller, index(0), index(0), out.clone()],
        [ptr.clone(), index(-1), index(0), out.clone()],
        [ptr.clone(), index(0), index(1), out.clone()],
    ] {
        vm.invoke(query.clone(), &args)?;
        assert_eq!(
            vm.read_byref(&reference)?,
            sentinel,
            "absent state preserves caller storage"
        );
    }
    assert!(
        vm.invoke(
            query.clone(),
            &[ptr.clone(), index(0), index(2), out.clone()]
        )
        .is_err()
    );
    assert_eq!(vm.read_byref(&reference)?, sentinel);
    assert!(
        vm.invoke(
            query.clone(),
            &[ptr.clone(), index(0), index(0), output.clone()]
        )
        .is_err()
    );
    vm.invoke(query, &[ptr.clone(), index(0), index(0), out])?;
    assert_eq!(
        get_field(&vm, &vm.read_byref(&reference)?, "m_Name")?,
        Value::I32(crate::animator::crc32("Idle") as i32)
    );
    assert!(
        vm.invoke(get_name, &[ptr.clone(), index(0), Value::NativeInt(1)])
            .is_err()
    );
    assert!(
        vm.invoke(get_count.clone(), &[Value::NativeInt(tr as isize)])
            .is_err()
    );
    lifecycle::destroy_now(&e, &mut vm, actor)?;
    assert!(vm.invoke(get_count, &[ptr]).is_err());
    assert!(!vm.has_any_binding(ANIMATOR, "GetAnimatorTransitionInfo_Injected", 3, true));
    println!(
        "{version}: authenticated state out writes Idle; missing preserves sentinel; UTF16 survives GC and releases; two layers produce 7.25; stale/wrong/missing controls"
    );
    Ok(())
}
