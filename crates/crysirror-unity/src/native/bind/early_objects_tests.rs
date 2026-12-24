// SPDX-License-Identifier: MPL-2.0
//! Public object calls of an original Unity 1.x-5.x framework, run through
//! its own IL. Expected values come from the operation itself (vector and
//! rotation identities), never from the handlers.
use super::core::{add_component, create_game_object};
use crate::native::{Shared, session};
use anyhow::{Context, ensure};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig};
use glam::{EulerRot, Quat, Vec3};
use std::{env, fs, path::PathBuf};

const T: &str = "UnityEngine.Transform";
const GO: &str = "UnityEngine.GameObject";
const O: &str = "UnityEngine.Object";
const Q: &str = "UnityEngine.Quaternion";
const CAM: &str = "UnityEngine.Camera";
const RB: &str = "UnityEngine.Rigidbody";

struct Rig {
    vm: Runtime,
    e: Shared,
    id: usize,
    version: String,
}

impl Rig {
    fn open() -> anyhow::Result<Self> {
        let dir = PathBuf::from(env::var("UNITY_FRAMEWORK_DIR")?);
        let version = env::var("UNITY_FRAMEWORK_VERSION")?;
        let mut vm = Runtime::with_game_config(Default::default());
        // The 2.0-2.5 mscorlib carries a public key without the PublicKey
        // flag, which the loader refuses; UnityEngine runs without it.
        let refused = ["2.0.", "2.1.", "2.5."].iter().any(|v| version.starts_with(v));
        if !refused && let Ok(corlib) = fs::read(dir.join("mscorlib.dll")) {
            vm.load_assembly(&corlib)?;
        }
        let id = vm.load_assembly(&fs::read(dir.join("UnityEngine.dll"))?)?;
        let e = session::empty_engine(&version, [800, 600]);
        let scene = e.world()?.new_scene("Early", "Early.unity", 0);
        e.world()?.active_scene = scene;
        // Unity's default fixed step; a session reads it from the TimeManager.
        e.clock()?.fixed_delta = 0.02;
        super::install(&mut vm, &e);
        Ok(Self { vm, e, id, version })
    }

    /// Call the overload whose parameters are exactly `params` (short names).
    fn call(&mut self, owner: &str, name: &str, params: &[&str], args: &[Value]) -> anyhow::Result<Option<Value>> {
        let ty = self.vm.find_type(self.id, owner)?;
        let asm = self.vm.assembly(self.id)?;
        let is_static = args.len() == params.len();
        let mut found = Vec::new();
        for m in asm.type_def(ty.token)?.methods.iter().filter_map(|t| asm.method(*t).ok()) {
            if m.name != name || m.signature.has_this == is_static || m.signature.params.len() != params.len() {
                continue;
            }
            let same = m.signature.params.iter().zip(params).all(|(p, want)| match p {
                TypeSig::R4 => *want == "float",
                TypeSig::I4 => *want == "int",
                TypeSig::Bool => *want == "bool",
                TypeSig::String => *want == "string",
                TypeSig::Class(t) | TypeSig::ValueType(t) => asm.type_name(*t).is_ok_and(|n| n.rsplit('.').next() == Some(*want)),
                _ => false,
            });
            if same {
                found.push(m.token);
            }
        }
        ensure!(found.len() == 1, "{owner}.{name}({params:?}): {} matches", found.len());
        self.vm
            .invoke(crysirror_dotnet::clr::MethodHandle::new(self.id, found[0]), args)
            .with_context(|| format!("{} {owner}.{name}", self.version))
    }

    fn get(&mut self, owner: &str, name: &str, this: &Value) -> anyhow::Result<Value> {
        self.call(owner, &format!("get_{name}"), &[], std::slice::from_ref(this))?.context("getter returned void")
    }

    fn v3(&mut self, v: Vec3) -> anyhow::Result<Value> {
        Ok(self.e.layouts.new_vec3(&mut self.vm, v)?)
    }

    fn near(&mut self, value: &Value, want: Vec3, what: &str) -> anyhow::Result<()> {
        let got = self.e.layouts.vec3(&mut self.vm, value)?;
        ensure!((got - want).length() < 2e-3, "{}: {what}: {got} is not {want}", self.version);
        Ok(())
    }

    fn component(&mut self, go: i32, ty: &str) -> anyhow::Result<Value> {
        let ty: TypeHandle = self.vm.find_type(self.id, ty)?;
        let c = add_component(&self.e, &mut self.vm, go, &ty)?;
        Ok(self.e.world()?.wrapper(c)?)
    }

    fn object(&mut self, name: &str) -> anyhow::Result<(i32, Value, Value)> {
        let id = create_game_object(&self.e, &mut self.vm, None, name, false)?;
        let go = self.e.world()?.wrapper(id)?;
        let tr = self.get(GO, "transform", &go)?;
        Ok((id, go, tr))
    }

    fn declares(&self, owner: &str, name: &str, arity: usize) -> bool {
        self.vm.find_method(self.id, owner, name, arity).is_ok()
    }
}

#[test]
#[ignore = "set UNITY_FRAMEWORK_DIR and UNITY_FRAMEWORK_VERSION to an original Unity 1.x-5.x desktop framework"]
fn original_public_objects() -> anyhow::Result<()> {
    let mut r = Rig::open()?;
    rotations(&mut r)?;
    transforms(&mut r)?;
    objects(&mut r)?;
    bodies(&mut r)?;
    cameras(&mut r)
}

fn rotations(r: &mut Rig) -> anyhow::Result<()> {
    if r.declares(Q, "Euler", 3) {
        euler(r)?;
    }
    // The angle operand is degrees at the public boundary.
    let axis = r.v3(Vec3::Y)?;
    let q = r.call(Q, "AngleAxis", &["float", "Vector3"], &[Value::F32(90.0), axis])?.context("AngleAxis")?;
    let x = r.v3(Vec3::X)?;
    let turned = r.call(Q, "op_Multiply", &["Quaternion", "Vector3"], &[q, x])?.context("rotate")?;
    r.near(&turned, -Vec3::Z, "90 degrees about y")
}

fn euler(r: &mut Rig) -> anyhow::Result<()> {
    let q = r.call(Q, "Euler", &["float", "float", "float"], &[Value::F32(20.0), Value::F32(50.0), Value::F32(-30.0)])?.context("Euler")?;
    let want = Quat::from_euler(EulerRot::YXZ, 50f32.to_radians(), 20f32.to_radians(), (-30f32).to_radians());
    let got = r.e.layouts.quat(&mut r.vm, &q)?;
    ensure!(got.dot(want).abs() > 0.99999, "{} Euler {got} {want}", r.version);
    let forward = r.v3(Vec3::Z)?;
    let turned = r.call(Q, "op_Multiply", &["Quaternion", "Vector3"], &[q, forward])?.context("rotate")?;
    r.near(&turned, want * Vec3::Z, "rotated forward")
}

fn transforms(r: &mut Rig) -> anyhow::Result<()> {
    let (_, _, parent) = r.object("parent")?;
    let (_, _, child) = r.object("child")?;
    for (tr, p) in [(&parent, Vec3::new(1.0, 2.0, 3.0)), (&child, Vec3::new(0.0, 0.0, 4.0))] {
        let v = r.v3(p)?;
        r.call(T, "set_position", &["Vector3"], &[tr.clone(), v])?;
    }
    r.call(T, "set_parent", &["Transform"], &[child.clone(), parent.clone()])?;
    ensure!(r.get(T, "childCount", &parent)?.as_i32()? == 1, "childCount");
    // Reparenting keeps the world position.
    let world = r.get(T, "position", &child)?;
    r.near(&world, Vec3::new(0.0, 0.0, 4.0), "kept world position")?;
    let local = r.get(T, "localPosition", &child)?;
    r.near(&local, Vec3::new(-1.0, -2.0, 1.0), "local position")?;

    let e = r.v3(Vec3::new(0.0, 90.0, 0.0))?;
    r.call(T, "set_localEulerAngles", &["Vector3"], &[parent.clone(), e])?;
    let world = r.get(T, "position", &child)?;
    r.near(&world, Vec3::new(2.0, 0.0, 4.0), "parent turned")?;
    let angles = r.get(T, "localEulerAngles", &parent)?;
    r.near(&angles, Vec3::new(0.0, 90.0, 0.0), "localEulerAngles")?;

    let p = r.v3(Vec3::Z)?;
    let out = r.call(T, "TransformPoint", &["Vector3"], &[parent.clone(), p])?.context("point")?;
    r.near(&out, Vec3::new(2.0, 2.0, 3.0), "TransformPoint")?;
    let back = r.call(T, "InverseTransformPoint", &["Vector3"], &[parent.clone(), out])?.context("point")?;
    r.near(&back, Vec3::Z, "InverseTransformPoint")?;
    let d = r.v3(Vec3::Z)?;
    let out = r.call(T, "TransformDirection", &["Vector3"], &[parent.clone(), d])?.context("direction")?;
    r.near(&out, Vec3::X, "TransformDirection")?;

    // Looking down +x from the parent's position turns forward to +x.
    let (at, up) = (r.v3(Vec3::new(5.0, 2.0, 3.0))?, r.v3(Vec3::Y)?);
    r.call(T, "LookAt", &["Vector3", "Vector3"], &[parent.clone(), at, up])?;
    let d = r.v3(Vec3::Z)?;
    let out = r.call(T, "TransformDirection", &["Vector3"], &[parent.clone(), d])?.context("direction")?;
    r.near(&out, Vec3::X, "LookAt")?;

    r.call(T, "DetachChildren", &[], &[parent.clone()])?;
    ensure!(r.get(T, "childCount", &parent)?.as_i32()? == 0, "DetachChildren");
    Ok(())
}

fn objects(r: &mut Rig) -> anyhow::Result<()> {
    let (_, a, _) = r.object("first")?;
    let (_, b, _) = r.object("second")?;
    let name = r.get(O, "name", &a)?;
    ensure!(crate::native::text(&r.vm, &name)? == "first", "name");
    let renamed = Value::Object(r.vm.string("renamed")?);
    r.call(O, "set_name", &["string"], &[a.clone(), renamed])?;
    let name = r.get(O, "name", &a)?;
    ensure!(crate::native::text(&r.vm, &name)? == "renamed", "set_name");
    let equal = |r: &mut Rig, x: &Value, y: &Value| -> anyhow::Result<bool> {
        Ok(r.call(O, "op_Equality", &["Object", "Object"], &[x.clone(), y.clone()])?.context("op_Equality")?.as_i32()? != 0)
    };
    ensure!(equal(r, &a, &a)? && !equal(r, &a, &b)?, "{} equality", r.version);
    ensure!(!equal(r, &a, &Value::Null)?, "live object equals null");
    r.call(GO, "set_layer", &["int"], &[a.clone(), Value::I32(9)])?;
    ensure!(r.get(GO, "layer", &a)?.as_i32()? == 9 && r.get(GO, "layer", &b)?.as_i32()? == 0, "layer");
    r.call(O, "DestroyImmediate", &["Object"], &[a.clone()])?;
    ensure!(equal(r, &a, &Value::Null)?, "destroyed object differs from null");
    ensure!(!equal(r, &b, &Value::Null)?, "the other object is unaffected");
    Ok(())
}

fn bodies(r: &mut Rig) -> anyhow::Result<()> {
    let (go, _, _) = r.object("body")?;
    let body = r.component(go, RB)?;
    for (name, value) in [("mass", 2.5), ("drag", 0.25), ("angularDrag", 0.75)] {
        r.call(RB, &format!("set_{name}"), &["float"], &[body.clone(), Value::F32(value)])?;
        ensure!(r.get(RB, name, &body)? == Value::F32(value), "{name}");
    }
    for name in ["useGravity", "isKinematic"] {
        for value in [1, 0] {
            r.call(RB, &format!("set_{name}"), &["bool"], &[body.clone(), Value::I32(value)])?;
            ensure!(r.get(RB, name, &body)?.as_i32()? == value, "{name}");
        }
    }
    let v = r.v3(Vec3::new(1.0, -2.0, 3.0))?;
    r.call(RB, "set_velocity", &["Vector3"], &[body.clone(), v])?;
    let v = r.get(RB, "velocity", &body)?;
    r.near(&v, Vec3::new(1.0, -2.0, 3.0), "velocity")
}

fn cameras(r: &mut Rig) -> anyhow::Result<()> {
    let (go, _, tr) = r.object("camera")?;
    let cam = r.component(go, CAM)?;
    for (name, value) in [("fieldOfView", 90.0), ("nearClipPlane", 0.5), ("farClipPlane", 100.0), ("orthographicSize", 3.0)] {
        r.call(CAM, &format!("set_{name}"), &["float"], &[cam.clone(), Value::F32(value)])?;
        ensure!(r.get(CAM, name, &cam)? == Value::F32(value), "{name}");
    }
    let at = r.v3(Vec3::new(0.0, 0.0, -10.0))?;
    r.call(T, "set_position", &["Vector3"], &[tr, at])?;
    // 800x600 and a 90 degree vertical view: at depth 10 the half height is
    // 10 units, so (3, 5, 0) lies 90 pixels right of and 150 above the centre.
    let p = r.v3(Vec3::new(3.0, 5.0, 0.0))?;
    let screen = r.call(CAM, "WorldToScreenPoint", &["Vector3"], &[cam.clone(), p])?.context("screen")?;
    r.near(&screen, Vec3::new(490.0, 450.0, 10.0), "WorldToScreenPoint")?;
    let world = r.call(CAM, "ScreenToWorldPoint", &["Vector3"], &[cam.clone(), screen])?.context("world")?;
    r.near(&world, Vec3::new(3.0, 5.0, 0.0), "ScreenToWorldPoint")?;
    let flag = ["isOrthoGraphic", "orthographic"].into_iter().find(|n| r.declares(CAM, &format!("set_{n}"), 1)).context("projection flag")?;
    r.call(CAM, &format!("set_{flag}"), &["bool"], &[cam.clone(), Value::I32(1)])?;
    let p = r.v3(Vec3::new(3.0, 0.0, 0.0))?;
    let screen = r.call(CAM, "WorldToScreenPoint", &["Vector3"], &[cam, p])?.context("screen")?;
    r.near(&screen, Vec3::new(700.0, 300.0, 10.0), "orthographic")?;
    Ok(())
}
