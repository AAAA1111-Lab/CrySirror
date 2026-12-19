// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::{
    bind::{
        self,
        core::{add_component, create_game_object},
        mesh,
    },
    gfx::MeshData,
    lifecycle, session,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{HostServices, InputFrame},
    state::ClientId,
};
use glam::Quat;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn fixture() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("UNITY_MONO_RIBBON_FIXTURE").context("exact fixture root")?,
    ))
}

struct State(PathBuf);
impl State {
    fn new() -> Result<Self> {
        let p = std::env::temp_dir().canonicalize()?.join(format!(
            "crys-ribbon-test-{}-{}",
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
#[ignore = "needs official original Mono modules and an authored Linux24 Line/Trail scene"]
fn unity_mono_ribbon_public_player() -> Result<()> {
    let root = fixture()?;
    let text = player_log(&root)?;
    let markers = text
        .lines()
        .filter_map(|s| s.strip_prefix("CRYS-RIBBON:"))
        .collect::<Vec<_>>();
    assert_eq!(
        markers,
        [
            "awake",
            "line-simplified-and-baked",
            "trail-ordered-points-and-invalid-index",
            "trail-baked",
            "clear-and-rebake",
            "enable",
            "start",
        ],
        "{text}"
    );
    ensure!(!text.contains("Ribbon mismatch:"), "{text}");
    ensure!(
        text.contains("TrailRenderer.SetPosition index out of bounds!")
            && text.contains("TrailRenderer.GetPosition index out of bounds!"),
        "{text}"
    );
    println!("{root:?}: {}", markers.join(" -> "));
    Ok(())
}

fn player_log(root: &Path) -> Result<String> {
    let state = State::new()?;
    let project = serde_json::from_value(serde_json::json!({
        "schema":2,"name":"unity-ribbon","content_revision":"1",
        "assets":"game","canvas":[640,480],
        "clients":[{"name":"game","adapter":"unity","game":"manual-ribbon-fixture",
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
    for i in 0..4 {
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
    Ok(text)
}

struct Session {
    e: Shared,
    vm: Runtime,
    core: usize,
    line: Value,
    trail: Value,
    cam: Value,
    lid: i32,
    tid: i32,
    mid: i32,
    mesh: Value,
}
impl Session {
    fn new(root: &Path, version: &str) -> Result<Self> {
        let dir = root.join("1/Smoke_Data/Managed");
        let mut vm = Runtime::with_game_config(Default::default());
        for name in ["SharedInternals", "ManagedKernel", "Scripting"] {
            let p = dir.join(format!("UnityEngine.{name}Module.dll"));
            if p.is_file() {
                vm.load_assembly(&std::fs::read(p)?)?;
            }
        }
        let core = vm.load_assembly(&std::fs::read(dir.join("UnityEngine.CoreModule.dll"))?)?;
        let e = session::empty_engine_for_target(version, [640, 480], Some(24));
        session::mount_test_assets(&e, &dir, "manual-ribbon-fixture")?;
        assert!(verified(&vm, &e).is_none());
        let i = e.files()?.player_file("globalgamemanagers")?;
        e.bundles()?.resource_file = Some(i);
        Arc::get_mut(&mut e.files()?.files[i].file)
            .context("owned manager")?
            .platform = 19;
        bind::install(&mut vm, &e);
        assert!(!vm.has_any_binding(LR, "get_useWorldSpace_Injected", 1, true));
        Arc::get_mut(&mut e.files()?.files[i].file)
            .context("owned manager")?
            .platform = 24;
        assert_eq!(verified(&vm, &e), Some(core));
        bind::install(&mut vm, &e);
        let scene = e.world()?.new_scene("Ribbon", "TestOnly/Ribbon.unity", 0);
        e.world()?.scene_mut(scene).unwrap().loaded = true;
        e.world()?.active_scene = scene;
        let line_go = create_game_object(&e, &mut vm, None, "Line", false)?;
        let trail_go = create_game_object(&e, &mut vm, None, "Trail", false)?;
        let cam_go = create_game_object(&e, &mut vm, None, "View", false)?;
        let lt = vm.find_type(core, LR)?;
        let tt = vm.find_type(core, TR)?;
        let ct = vm.find_type(core, "UnityEngine.Camera")?;
        let lid = add_component(&e, &mut vm, line_go, &lt)?;
        let tid = add_component(&e, &mut vm, trail_go, &tt)?;
        let cid = add_component(&e, &mut vm, cam_go, &ct)?;
        let (line, trail, cam) = {
            let mut w = e.world()?;
            let ltr = w.transform_of(line_go)?;
            let ctr = w.transform_of(cam_go)?;
            w.set_local_position(ltr, Vec3::new(0., 6., 0.))?;
            let Kind::Transform(x) = &mut w.obj_mut(ltr)?.kind else {
                unreachable!()
            };
            x.scale = Vec3::new(2., 1., 1.);
            w.set_local_rotation(ctr, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2))?;
            (w.wrapper(lid)?, w.wrapper(tid)?, w.wrapper(cid)?)
        };
        let mesh_ty = vm.find_type(core, "UnityEngine.Mesh")?;
        let mesh = Value::Object(vm.new_object(&mesh_ty)?);
        let ctor = vm.find_method(core, "UnityEngine.Mesh", ".ctor", 0)?;
        assert!(vm.assembly(core)?.method(ctor.token)?.body.is_some());
        vm.invoke(ctor, std::slice::from_ref(&mesh))?;
        let mid = e.world()?.id(&mesh)?;
        Ok(Self {
            e,
            vm,
            core,
            line,
            trail,
            cam,
            lid,
            tid,
            mid,
            mesh,
        })
    }
    fn call(&mut self, owner: &str, name: &str, args: &[Value]) -> Result<Option<Value>> {
        let method = self.vm.find_method(self.core, owner, name, args.len())?;
        assert!(
            self.vm
                .assembly(self.core)?
                .method(method.token)?
                .body
                .is_some(),
            "{owner}:{name}"
        );
        let object = if owner == LR { &self.line } else { &self.trail };
        Ok(self
            .vm
            .invoke(method, &[std::slice::from_ref(object), args].concat())?)
    }
    fn prop(&mut self, owner: &str, name: &str, value: Value) -> Result<()> {
        assert_eq!(
            self.call(owner, &format!("set_{name}"), &[value.clone()])?,
            None
        );
        assert_eq!(self.call(owner, &format!("get_{name}"), &[])?, Some(value));
        Ok(())
    }
    fn bake(&mut self, owner: &str, transform: bool) -> Result<Arc<MeshData>> {
        self.call(
            owner,
            "BakeMesh",
            &[
                self.mesh.clone(),
                self.cam.clone(),
                Value::I32(i32::from(transform)),
            ],
        )?;
        Ok(mesh::mesh(&self.e, self.mid)?)
    }
    fn trail_push(&mut self, v: Vec3) -> Result<()> {
        let point = self.e.layouts.new_vec3(&mut self.vm, v)?;
        assert_eq!(self.call(TR, "AddPosition", &[point])?, None);
        Ok(())
    }
}
fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.0002, "{a} expected {b}");
}

#[test]
#[ignore = "exact original public CIL and concrete CPU Mesh channels, no renderer mocks"]
fn unity_mono_ribbon_original_abi_and_cpu_mesh() -> Result<()> {
    let root = fixture()?;
    let version = root
        .file_name()
        .and_then(|p| p.to_str())
        .context("release key")?;
    let mut a = Session::new(&root, version)?;
    let mut b = Session::new(&root, version)?;
    assert_eq!(a.mid, b.mid);
    assert_eq!(a.tid, b.tid);
    store_positions(
        &a.e,
        a.lid,
        &[
            Vec3::ZERO,
            Vec3::new(1., 0.01, 0.),
            Vec3::X * 2.,
            Vec3::new(2., 3., 0.),
        ],
    )?;
    a.prop(LR, "alignment", Value::I32(1))?;
    a.prop(LR, "useWorldSpace", Value::I32(0))?;
    a.prop(LR, "generateLightingData", Value::I32(0))?;
    let before = a.bake(LR, false)?;
    assert_eq!(
        (before.positions.len(), before.submeshes[0].indices.len()),
        (8, 18)
    );
    assert!(before.normals.is_empty() && before.tangents.is_empty());
    a.call(LR, "Simplify", &[Value::F32(0.1)])?;
    assert_eq!(
        positions(&a.e, a.lid)?,
        [Vec3::ZERO, Vec3::X * 2., Vec3::new(2., 3., 0.)]
    );
    let simplified = a.bake(LR, false)?;
    assert_eq!(
        (
            simplified.positions.len(),
            simplified.submeshes[0].indices.len()
        ),
        (6, 12)
    );
    near(simplified.uv[0][2].x, 0.4);
    let center = |m: &MeshData, i: usize| (m.positions[i] + m.positions[i + 1]) / 2.;
    assert_eq!(center(&simplified, 2), Vec3::X * 2.);
    let transformed = a.bake(LR, true)?;
    assert_eq!(center(&transformed, 2), Vec3::X * 4.);
    a.prop(LR, "textureMode", Value::I32(1))?;
    let tiled = a.bake(LR, false)?;
    near(tiled.uv[0][2].x, 4.);
    near(tiled.uv[0][4].x, 7.);
    a.prop(LR, "textureMode", Value::I32(2))?;
    let segmented = a.bake(LR, false)?;
    near(segmented.uv[0][2].x, 0.5);
    a.prop(LR, "textureMode", Value::I32(3))?;
    let repeating = a.bake(LR, false)?;
    near(repeating.uv[0][4].x, 2.);
    a.prop(LR, "useWorldSpace", Value::I32(1))?;
    let world = a.bake(LR, false)?;
    assert_eq!(center(&world, 2), Vec3::new(1., -6., 0.));
    a.prop(LR, "useWorldSpace", Value::I32(0))?;
    a.prop(LR, "generateLightingData", Value::I32(1))?;
    a.prop(LR, "alignment", Value::I32(0))?;
    let viewed = a.bake(LR, false)?;
    assert_eq!((viewed.normals.len(), viewed.tangents.len()), (6, 6));
    assert!(viewed.positions[0].z.abs() > 0.49);
    assert!(viewed.normals[0].y.abs() > 0.99);
    assert!(viewed.revision > before.revision);

    assert_eq!(a.call(TR, "get_positionCount", &[])?, Some(Value::I32(0)));
    a.trail_push(Vec3::ZERO)?;
    a.trail_push(Vec3::X)?;
    a.trail_push(Vec3::new(2., 2., 0.))?;
    assert_eq!(b.call(TR, "get_positionCount", &[])?, Some(Value::I32(0)));
    let changed = a.e.layouts.new_vec3(&mut a.vm, Vec3::X * 2.)?;
    a.call(TR, "SetPosition", &[Value::I32(1), changed.clone()])?;
    a.call(TR, "SetPosition", &[Value::I32(i32::MAX), changed.clone()])?;
    assert_eq!(a.call(TR, "GetPosition", &[Value::I32(1)])?, Some(changed));
    let missing = a
        .call(TR, "GetPosition", &[Value::I32(-1)])?
        .context("typed Vector3")?;
    assert_eq!(a.e.layouts.vec3(&mut a.vm, &missing)?, Vec3::ZERO);
    assert_eq!(
        positions(&a.e, a.tid)?,
        [Vec3::ZERO, Vec3::X * 2., Vec3::new(2., 2., 0.)]
    );
    a.prop(TR, "textureMode", Value::I32(2))?;
    a.prop(TR, "alignment", Value::I32(1))?;
    a.prop(TR, "generateLightingData", Value::I32(1))?;
    a.prop(TR, "widthMultiplier", Value::F32(3.))?;
    let plain = a.bake(TR, false)?;
    assert_eq!(
        (plain.positions.len(), plain.submeshes[0].indices.len()),
        (6, 12)
    );
    near(plain.positions[2].distance(plain.positions[3]), 3.);
    near(plain.uv[0][2].x, 0.5);
    a.prop(TR, "numCapVertices", Value::I32(2))?;
    let caps = a.bake(TR, false)?;
    assert_eq!(
        (caps.positions.len(), caps.submeshes[0].indices.len()),
        (18, 48)
    );
    a.prop(TR, "numCornerVertices", Value::I32(2))?;
    let round = a.bake(TR, false)?;
    assert_eq!(
        (round.positions.len(), round.submeshes[0].indices.len()),
        (24, 66)
    );
    assert_eq!((round.normals.len(), round.tangents.len()), (24, 24));
    assert!((round.bounds.0 - round.bounds.1).x < -1.49);
    a.prop(TR, "textureMode", Value::I32(4))?;
    assert!(
        a.bake(TR, false)
            .unwrap_err()
            .to_string()
            .contains("unsupported ribbon")
    );
    assert_eq!(mesh::mesh(&a.e, a.mid)?.revision, round.revision);
    a.prop(TR, "textureMode", Value::I32(0))?;

    let ptr = |v: i32| Value::NativeInt(v as isize);
    let actual_camera = a.e.world()?.id(&a.cam)?;
    let raw = a.vm.find_method(a.core, TR, "BakeMesh_Injected", 4)?;
    for (dst, camera) in [(a.lid, actual_camera), (a.mid, a.lid), (a.mid, 0)] {
        assert!(
            a.vm.invoke(
                raw.clone(),
                &[ptr(a.tid), ptr(dst), ptr(camera), Value::I32(0)]
            )
            .is_err()
        );
        assert_eq!(mesh::mesh(&a.e, a.mid)?.revision, round.revision);
    }
    let bad = a.vm.find_method(a.core, TR, "AddPosition_Injected", 2)?;
    assert!(a.vm.invoke(bad, &[ptr(a.tid), ptr(16)]).is_err());
    let (manager, platform) = {
        let i = a.e.bundles()?.resource_file.unwrap();
        (i, a.e.files()?.files[i].file.platform)
    };
    assert_eq!(platform, 24);
    // Verify the source-backed branch explicitly using a controlled World
    // annotation. Do not alter the source file or publish any new MeshData.
    if let Kind::Asset(asset) = &mut a.e.world()?.obj_mut(a.mid)?.kind {
        asset.source = Some(crate::native::assets::Source {
            file: manager,
            path_id: 1,
        });
    }
    assert!(
        a.vm.invoke(
            raw.clone(),
            &[ptr(a.tid), ptr(a.mid), ptr(actual_camera), Value::I32(0)]
        )
        .unwrap_err()
        .to_string()
        .contains("runtime-owned destination")
    );
    assert_eq!(mesh::mesh(&a.e, a.mid)?.revision, round.revision);
    if let Kind::Asset(asset) = &mut a.e.world()?.obj_mut(a.mid)?.kind {
        asset.source = None;
    }
    // Borrowed/foreign class, stale receiver and wrong object never change dst.
    assert!(
        a.vm.invoke(
            raw.clone(),
            &[ptr(a.lid), ptr(a.mid), ptr(actual_camera), Value::I32(0)]
        )
        .is_err()
    );
    assert_eq!(mesh::mesh(&a.e, a.mid)?.revision, round.revision);
    a.call(TR, "Clear", &[])?;
    assert_eq!(a.call(TR, "get_positionCount", &[])?, Some(Value::I32(0)));
    let empty = a.bake(TR, false)?;
    assert!(empty.positions.is_empty() && empty.submeshes.is_empty());
    assert!(empty.revision > round.revision);
    lifecycle::destroy_now(&a.e, &mut a.vm, a.tid)?;
    assert!(
        a.vm.invoke(
            raw,
            &[ptr(a.tid), ptr(a.mid), ptr(actual_camera), Value::I32(0)]
        )
        .is_err()
    );
    assert_eq!(mesh::mesh(&a.e, a.mid)?.revision, empty.revision);
    assert!(verified(&a.vm, &a.e).is_some() && a.e.files()?.files[manager].file.platform == 24);
    println!(
        "{version}: 8→6 line vertices, Tile U=4/7, world-space vs local plus tilted camera normals; trail 6/18/24 vertices, 12/48/66 indices, 24 lit channels, empty rebake, invalid routes unchanged"
    );
    Ok(())
}

#[path = "ribbon_fields_tests.rs"]
mod field_tests;
