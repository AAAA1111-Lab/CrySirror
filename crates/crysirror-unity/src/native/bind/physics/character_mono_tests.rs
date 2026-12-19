// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind::{
        self,
        core::{add_component, create_game_object, set_active},
    },
    lifecycle, session,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use crysirror_dotnet::clr::{MethodHandle, value::ManagedByRef};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_CHARACTER_FIXTURE").context("exact fixture root")?,
    ))
}
struct State(PathBuf);
impl State {
    fn new() -> Result<Self> {
        let p = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-character-test-{}-{}",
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

#[test]
#[ignore = "needs exact original Linux Mono Physics/Core modules and authored character scene"]
fn unity_mono_character_controller_public_player() -> Result<()> {
    let root = fixture()?;
    let state = State::new()?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-character-controller","content_revision":"1",
        "assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"character-controller-fixture",
                    "config":{"data_dir":"Smoke_Data","backend":"mono","canvas":[640,480]}}]
    }))?;
    let mut reg = crysirror_runtime::AdapterRegistry::default();
    crate::player::register(&mut reg)?;
    let mut rt = crysirror_runtime::runtime::Runtime::with_asset_root(
        project,
        &root.join("1"),
        &state.0,
        reg,
    )?;
    rt.host.window_focused = Some(true);
    let until = Instant::now() + Duration::from_secs(15);
    while rt.poll_vm_preparations()? {
        ensure!(Instant::now() < until, "Player bootstrap timeout");
        std::thread::sleep(Duration::from_millis(2));
    }
    for i in 0..10 {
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
        .filter_map(|s| s.strip_prefix("CRYS-CCT:"))
        .collect::<Vec<_>>();
    println!("{root:?}: {}", markers.join(" -> "));
    assert_eq!(
        markers,
        [
            "owned-awake",
            "enable",
            "radius-wall-clearance",
            "skin-wall-and-negative",
            "height-center-floor",
            "slope-contact-classification",
            "slope-differential-climb",
            "minimum-filter-real-displacement",
            "simplemove-clock-gravity",
            "inactive-no-move-then-resume",
            "destroy-isolated"
        ],
        "{text}"
    );
    ensure!(
        text.contains("Step offset should be positive")
            && !text.contains("Character capsule mismatch"),
        "{text}"
    );
    if root.file_name().and_then(|s| s.to_str()) != Some("2023.2.22f1") {
        ensure!(
            text.contains("CharacterController.Move called on inactive controller"),
            "{text}"
        );
    }
    Ok(())
}

struct Session {
    e: Shared,
    vm: Runtime,
    core: usize,
    physics: usize,
    go: i32,
    id: i32,
    tr: i32,
    cc: Value,
}
impl Session {
    fn new(dir: &Path, version: &str, check_target: bool) -> Result<Self> {
        let mut vm = Runtime::with_game_config(Default::default());
        for name in ["SharedInternals", "ManagedKernel", "Scripting"] {
            let p = dir.join(format!("UnityEngine.{name}Module.dll"));
            if p.is_file() {
                vm.load_assembly(&std::fs::read(p)?)?;
            }
        }
        let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        let physics =
            vm.load_assembly(&std::fs::read(dir.join("UnityEngine.PhysicsModule.dll"))?)?;
        let e = session::empty_engine_for_target(version, [640, 480], Some(24));
        session::mount_test_assets(&e, dir, "character-controller-fixture")?;
        if check_target {
            assert!(primitive_mono::verified_modules(&vm, &e).is_none());
        }
        let i = e.files()?.player_file("globalgamemanagers")?;
        e.bundles()?.resource_file = Some(i);
        if check_target {
            Arc::get_mut(&mut e.files()?.files[i].file)
                .context("owned manager")?
                .platform = 19;
            assert!(primitive_mono::verified_modules(&vm, &e).is_none());
            Arc::get_mut(&mut e.files()?.files[i].file)
                .context("owned manager")?
                .platform = 24;
            assert_eq!(
                primitive_mono::verified_modules(&vm, &e),
                Some((core, physics))
            );
        }
        let scene = e.world()?.new_scene("Body", "TestOnly/Body.unity", 0);
        e.world()?.scene_mut(scene).unwrap().loaded = true;
        e.world()?.active_scene = scene;
        let go = create_game_object(&e, &mut vm, None, "Bound capsule", false)?;
        let ty = vm.find_type(physics, CC)?;
        let id = add_component(&e, &mut vm, go, &ty)?;
        let tr = e.world()?.transform_of(go)?;
        let cc = e.world()?.wrapper(id)?;
        e.clock
            .lock()
            .map_err(|_| anyhow::anyhow!("lost test clock"))?
            .delta = 0.02;
        Ok(Self {
            e,
            vm,
            core,
            physics,
            go,
            id,
            tr,
            cc,
        })
    }
    fn public(&mut self, token: u32, v: Option<Value>) -> Result<Option<Value>> {
        let mut a = vec![self.cc.clone()];
        a.extend(v);
        Ok(self.vm.invoke(MethodHandle::new(self.physics, token), &a)?)
    }
    fn movement(&mut self, token: u32, dx: Vec3) -> Result<i32> {
        let v = self.e.layouts.new_vec3(&mut self.vm, dx)?;
        Ok(self.public(token, Some(v))?.context("flags")?.as_i32()?)
    }
    fn wall(&mut self) -> Result<()> {
        let wall = create_game_object(&self.e, &mut self.vm, None, "Real wall", false)?;
        let ty = self.vm.find_type(self.physics, "UnityEngine.BoxCollider")?;
        add_component(&self.e, &mut self.vm, wall, &ty)?;
        let mut w = self.e.world()?;
        let tr = w.transform_of(wall)?;
        w.set_world_position(tr, Vec3::new(2., 0., 0.))?;
        Ok(())
    }
}

#[test]
#[ignore = "requires stock CIL, actual capsule/box sweep, isolated worlds"]
fn unity_mono_character_controller_original_abi_world() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|s| s.to_str())
        .context("version")?;
    let dir = root.join("1/Smoke_Data/Managed");
    let (_, slots) = PROFILES
        .iter()
        .find(|(v, _)| *v == version)
        .context("exact original")?;
    let mut one = Session::new(&dir, version, true)?;
    let mut two = Session::new(&dir, version, false)?;
    assert_eq!(
        one.id, two.id,
        "independent worlds may have the same native id"
    );
    let err = one.public(slots[7].1, None).unwrap_err().to_string();
    ensure!(err.contains("get_radius_Injected"), "{err}");

    bind::install(&mut one.vm, &one.e);
    bind::install(&mut two.vm, &two.e);
    for (i, (leaf, action)) in CALLS.into_iter().enumerate() {
        let arity = if matches!(action, Grounded | Flags | Get(..)) {
            1
        } else {
            2
        };
        assert!(
            one.vm.has_any_binding(CC, leaf, arity, true),
            "validated mounted leaf {leaf}, index {i}"
        );
    }
    for leaf in [
        "set_stepOffset_Injected",
        "set_enableOverlapRecovery_Injected",
        "set_detectCollisions_Injected",
    ] {
        assert!(
            !one.vm.has_any_binding(CC, leaf, 2, true),
            "do not pad unknown behaviors"
        );
    }

    one.wall()?;
    assert_eq!(one.public(slots[4].1, None)?, Some(Value::I32(0)));
    let f = one.movement(slots[0].1, Vec3::X * 4.)?;
    assert_eq!(f, 1, "real wall flags");
    let x = one.e.world()?.world_position(one.tr)?.x;
    ensure!(x > 0.7 && x < 1.05, "wall constrains {x}");
    assert_eq!(one.public(slots[4].1, None)?, Some(Value::I32(f)));
    let v = one.public(slots[2].1, None)?.context("velocity")?;
    assert!(one.e.layouts.vec3(&mut one.vm, &v)?.x > 30.0);

    // The same id in a fresh world has no leaked flags, position or velocity.
    assert_eq!(two.public(slots[4].1, None)?, Some(Value::I32(0)));
    let v = two.public(slots[2].1, None)?.context("velocity")?;
    assert_eq!(two.e.layouts.vec3(&mut two.vm, &v)?, Vec3::ZERO);
    assert_eq!(two.e.world()?.world_position(two.tr)?, Vec3::ZERO);
    assert_eq!(two.movement(slots[0].1, Vec3::X * 4.)?, 0);
    assert_eq!(two.e.world()?.world_position(two.tr)?, Vec3::X * 4.);
    assert_eq!(one.public(slots[4].1, None)?, Some(Value::I32(f)));

    let raw = one.vm.get_field(one.cc.as_object()?, "m_CachedPtr")?;
    let tr_o = one.e.world()?.wrapper(one.tr)?;
    let raw_tr = one.vm.get_field(tr_o.as_object()?, "m_CachedPtr")?;
    let vec_ty = one.vm.find_type(one.core, VECTOR)?;
    let z = one.e.layouts.new_vec3(&mut one.vm, Vec3::ZERO)?;
    let array = one.vm.new_array(vec_ty, vec![z])?;
    let _root = one.vm.root(array)?;
    let v = Value::ByRef(ManagedByRef::ArrayElement { array, index: 0 });
    for bad in [Value::NativeInt(0), raw_tr, Value::NativeInt(isize::MAX)] {
        assert!(
            one.vm
                .invoke(
                    MethodHandle::new(one.physics, slots[0].0),
                    &[bad, v.clone()]
                )
                .is_err()
        );
    }
    assert!(
        one.vm
            .invoke(
                MethodHandle::new(one.physics, slots[0].0),
                &[raw.clone(), Value::F32(0.)]
            )
            .is_err()
    );
    set_active(&one.e, &mut one.vm, one.go, false)?;
    assert_eq!(one.movement(slots[0].1, Vec3::Y)?, 0);
    assert_eq!(one.e.world()?.world_position(one.tr)?.x, x);
    lifecycle::destroy_now(&one.e, &mut one.vm, one.go)?;
    assert!(!one.e.world()?.character_motion.contains_key(&one.id));
    let err = one
        .vm
        .invoke(MethodHandle::new(one.physics, slots[0].0), &[raw, v])
        .unwrap_err()
        .to_string();
    ensure!(err.contains("MissingReferenceException"), "{err}");
    assert_eq!(two.e.world()?.world_position(two.tr)?, Vec3::X * 4.);
    println!(
        "{version}: 17 mounted stock leaves; wall and independent same-id worlds; receiver/byref/target/inactive/destroy controls"
    );
    Ok(())
}
