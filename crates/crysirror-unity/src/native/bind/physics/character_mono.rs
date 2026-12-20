// SPDX-License-Identifier: MPL-2.0
//! Exact modern Mono ABI for the implemented character capsule operations.
//! Unimplemented step/overlap/other-body modes deliberately have no slots.
use super::{
    BELOW, CC, Engine, R, Runtime, Shared, Vec3, host, motion, move_controller, simple_move,
};
use crate::{
    managed::{Fields, Value as Field},
    native::{
        bind::{physics::primitive_mono, props::mono6},
        world::{self, Kind},
    },
};
use crysirror_dotnet::clr::{TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const CLASS: i32 = 143;
const VECTOR: &str = "UnityEngine.Vector3";
const FLAGS: &str = "UnityEngine.CollisionFlags";

#[derive(Clone, Copy)]
enum Action {
    Move,
    SimpleMove,
    Velocity,
    Grounded,
    Flags,
    GetCenter,
    SetCenter,
    Get(&'static str, f32),
    Set(&'static str, f32),
}
use Action::*;
const CALLS: [(&str, Action); 17] = [
    ("Move_Injected", Move),
    ("SimpleMove_Injected", SimpleMove),
    ("get_velocity_Injected", Velocity),
    ("get_isGrounded_Injected", Grounded),
    ("get_collisionFlags_Injected", Flags),
    ("get_center_Injected", GetCenter),
    ("set_center_Injected", SetCenter),
    ("get_radius_Injected", Get("m_Radius", 0.5)),
    ("set_radius_Injected", Set("m_Radius", 0.5)),
    ("get_height_Injected", Get("m_Height", 2.0)),
    ("set_height_Injected", Set("m_Height", 2.0)),
    ("get_slopeLimit_Injected", Get("m_SlopeLimit", 45.0)),
    ("set_slopeLimit_Injected", Set("m_SlopeLimit", 45.0)),
    ("get_skinWidth_Injected", Get("m_SkinWidth", 0.08)),
    ("set_skinWidth_Injected", Set("m_SkinWidth", 0.08)),
    (
        "get_minMoveDistance_Injected",
        Get("m_MinMoveDistance", 0.0),
    ),
    (
        "set_minMoveDistance_Injected",
        Set("m_MinMoveDistance", 0.0),
    ),
];
const PROFILES: &[(&str, [(u32, u32, usize); 17])] = &[
    (
        "2023.2.22f1",
        [
            (0x060003f7, 0x060003df, 0x12),
            (0x060003f6, 0x060003de, 0x12),
            (0x060003f8, 0x060003e0, 0x12),
            (0x060003f9, 0x060003e1, 0x10),
            (0x060003fa, 0x060003e2, 0x10),
            (0x060003ff, 0x060003e7, 0x12),
            (0x06000400, 0x060003e8, 0x12),
            (0x060003fb, 0x060003e3, 0x10),
            (0x060003fc, 0x060003e4, 0x11),
            (0x060003fd, 0x060003e5, 0x10),
            (0x060003fe, 0x060003e6, 0x11),
            (0x06000401, 0x060003e9, 0x10),
            (0x06000402, 0x060003ea, 0x11),
            (0x06000405, 0x060003ed, 0x10),
            (0x06000406, 0x060003ee, 0x11),
            (0x06000407, 0x060003ef, 0x10),
            (0x06000408, 0x060003f0, 0x11),
        ],
    ),
    (
        "6000.0.85f2",
        [
            (0x060001b2, 0x06000199, 0x12),
            (0x060001b1, 0x06000198, 0x12),
            (0x060001b3, 0x0600019a, 0x12),
            (0x060001b4, 0x0600019b, 0x10),
            (0x060001b5, 0x0600019c, 0x10),
            (0x060001ba, 0x060001a1, 0x12),
            (0x060001bb, 0x060001a2, 0x12),
            (0x060001b6, 0x0600019d, 0x10),
            (0x060001b7, 0x0600019e, 0x11),
            (0x060001b8, 0x0600019f, 0x10),
            (0x060001b9, 0x060001a0, 0x11),
            (0x060001bc, 0x060001a3, 0x10),
            (0x060001bd, 0x060001a4, 0x11),
            (0x060001c0, 0x060001a7, 0x10),
            (0x060001c1, 0x060001a8, 0x11),
            (0x060001c2, 0x060001a9, 0x10),
            (0x060001c3, 0x060001aa, 0x11),
        ],
    ),
    (
        "6000.7.0f1",
        [
            (0x060001ed, 0x060001d0, 0x12),
            (0x060001ec, 0x060001cf, 0x12),
            (0x060001ee, 0x060001d1, 0x12),
            (0x060001f0, 0x060001d3, 0x10),
            (0x060001f1, 0x060001d4, 0x10),
            (0x060001f7, 0x060001da, 0x12),
            (0x060001f8, 0x060001db, 0x12),
            (0x060001f3, 0x060001d6, 0x10),
            (0x060001f4, 0x060001d7, 0x11),
            (0x060001f5, 0x060001d8, 0x10),
            (0x060001f6, 0x060001d9, 0x11),
            (0x060001f9, 0x060001dc, 0x10),
            (0x060001fa, 0x060001dd, 0x11),
            (0x060001fd, 0x060001e0, 0x10),
            (0x060001fe, 0x060001e1, 0x11),
            (0x060001ff, 0x060001e2, 0x10),
            (0x06000200, 0x060001e3, 0x11),
        ],
    ),
];

#[derive(Clone)]
enum Arg {
    None,
    Float,
    Vector(TypeHandle),
}

fn signature(
    vm: &mut Runtime,
    core: usize,
    physics: usize,
    action: Action,
    params: &[TypeSig],
    ret: &TypeSig,
) -> Option<Arg> {
    let arg = match (action, params) {
        (
            Move | SimpleMove | Velocity | GetCenter | SetCenter,
            [TypeSig::I, TypeSig::ByRef(inner)],
        ) => {
            let TypeSig::ValueType(token) = **inner else {
                return None;
            };
            let ty = vm.find_type(core, VECTOR).ok()?;
            if vm.resolve_type(physics, token, &[], &[]).ok()? != ty {
                return None;
            }
            Arg::Vector(ty)
        }
        (Set(..), [TypeSig::I, TypeSig::R4]) => Arg::Float,
        (Grounded | Flags | Get(..), [TypeSig::I]) => Arg::None,
        _ => return None,
    };
    match (action, ret) {
        (Move | Flags, TypeSig::ValueType(token)) => {
            let ty = vm.find_type(physics, FLAGS).ok()?;
            if vm.resolve_type(physics, *token, &[], &[]).ok()? != ty {
                return None;
            }
            let owner = vm.assembly(physics).ok()?;
            if !owner
                .fields
                .iter()
                .any(|f| f.owner == ty.token && f.name == "value__" && f.ty == TypeSig::I4)
            {
                return None;
            }
        }
        (SimpleMove | Grounded, TypeSig::Bool)
        | (Get(..), TypeSig::R4)
        | (Velocity | GetCenter | SetCenter | Set(..), TypeSig::Void) => {}
        _ => return None,
    }
    Some(arg)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((_, slots)) = PROFILES.iter().find(|(v, _)| *v == e.unity_version) else {
        return;
    };
    let Some((core, physics)) = primitive_mono::verified_modules(vm, e) else {
        return;
    };
    let Ok(ty) = vm.find_type(physics, CC) else {
        return;
    };
    for ((leaf, action), (tok, forward, at)) in CALLS.into_iter().zip(*slots) {
        let Ok(a) = vm.assembly(physics) else {
            continue;
        };
        let (Ok(d), Ok(c)) = (a.method(tok), a.method(forward)) else {
            continue;
        };
        if d.owner != ty.token
            || c.owner != ty.token
            || d.name != leaf
            || c.name != leaf.trim_end_matches("_Injected")
            || !mono6::matches_call(d, &d.signature.params, &d.signature.return_type)
            || !c
                .body
                .as_ref()
                .and_then(|b| b.code.get(at..at + 5))
                .is_some_and(|op| op[0] == 0x28 && op[1..] == tok.to_le_bytes())
            || vm.has_any_binding(CC, leaf, d.signature.params.len(), true)
        {
            continue;
        }
        let (params, ret) = (d.signature.params.clone(), d.signature.return_type.clone());
        let Some(arg) = signature(vm, core, physics, action, &params, &ret) else {
            continue;
        };
        let names: &[&str] = match arg {
            Arg::None => &["System.IntPtr"],
            Arg::Float => &["System.IntPtr", "System.Single"],
            Arg::Vector(_) => &["System.IntPtr", "UnityEngine.Vector3&"],
        };
        let (e, ty) = (e.clone(), ty.clone());
        vm.bind(MethodKey::new(CC, leaf, names, true), move |vm, input| {
            let Some((raw, rest)) = input.split_first() else {
                return Err(world::null_reference());
            };
            let object = mono6::component_receiver(&e, vm, &ty, CLASS, raw)?;
            let id = e.world()?.id(&object)?;
            match (&arg, rest) {
                (Arg::None, []) | (Arg::Float, [Value::F32(_)]) => {}
                (Arg::Vector(ty), [v]) if mono6::valid_reference(vm, v, Some(ty))? => {}
                _ => return Err(host("invalid CharacterController Mono argument type")),
            }
            invoke(&e, vm, id, action, rest)
        });
    }
}
fn control_settings(e: &Engine, id: i32) -> R<(bool, f32)> {
    let w = e.world()?;
    let Kind::Component(c) = &w.obj(id)?.kind else {
        return Err(world::destroyed());
    };
    let enabled = c.fields.bool("m_Enabled").unwrap_or(c.enabled) && w.active_in_hierarchy(c.go);
    let min = c.fields.float("m_MinMoveDistance").unwrap_or(0.0) as f32;
    Ok((enabled, min))
}
fn write(e: &Engine, id: i32, field: &str, value: Field) -> R<()> {
    let mut w = e.world()?;
    let Kind::Component(c) = &mut w.obj_mut(id)?.kind else {
        return Err(world::destroyed());
    };
    if !c.fields.set(field, value.clone()) {
        c.fields.0.push((field.into(), value));
    }
    Ok(())
}
fn snapshot<T>(e: &Engine, id: i32, read: impl FnOnce(&Fields) -> R<T>) -> R<T> {
    let w = e.world()?;
    let Kind::Component(c) = &w.obj(id)?.kind else {
        return Err(world::destroyed());
    };
    read(&c.fields)
}
fn invoke(e: &Engine, vm: &mut Runtime, id: i32, action: Action, a: &[Value]) -> R<Option<Value>> {
    match action {
        Move | SimpleMove => {
            let (enabled, min) = control_settings(e, id)?;
            if !enabled {
                if e.unity_version.starts_with("6000.") {
                    e.warn("CharacterController.Move called on inactive controller");
                }
                return Ok(Some(Value::I32(0)));
            }
            let d = e.layouts.vec3(vm, &a[0])?;
            if !d.is_finite() || !min.is_finite() {
                return Err(host("unsupported non-finite CharacterController motion"));
            }
            let result = if matches!(action, SimpleMove) {
                i32::from(simple_move(e, vm, id, d, Some(min.max(0.0)))?)
            } else {
                move_controller(e, vm, id, d, Some(min.max(0.0)))?
            };
            Ok(Some(Value::I32(result)))
        }
        Velocity => {
            e.layouts.put_vec3(vm, &a[0], motion(e, id)?.velocity)?;
            Ok(None)
        }
        Grounded => Ok(Some(Value::I32(i32::from(
            motion(e, id)?.flags & BELOW != 0,
        )))),
        Flags => Ok(Some(Value::I32(motion(e, id)?.flags))),
        GetCenter => {
            let v = snapshot(e, id, |f| {
                let key = "m_Center";
                match f.components(key) {
                    Some(v) if v.len() == 3 => Ok(Vec3::from_slice(&v)),
                    None if f.get(key).is_none() => Ok(Vec3::ZERO),
                    _ => Err(host("invalid CharacterController center field")),
                }
            })?;
            e.layouts.put_vec3(vm, &a[0], v)?;
            Ok(None)
        }
        SetCenter => {
            write(
                e,
                id,
                "m_Center",
                Field::Floats(e.layouts.vec3(vm, &a[0])?.to_array().to_vec()),
            )?;
            Ok(None)
        }
        Get(key, default) => {
            let v = snapshot(e, id, |f| Ok(f.float(key).unwrap_or(default.into()) as f32))?;
            Ok(Some(Value::F32(v)))
        }
        Set(key, default) => {
            let Value::F32(mut v) = a[0] else {
                return Err(host("invalid CharacterController scalar"));
            };
            if v < 0.0 && (key == "m_SkinWidth" || key == "m_MinMoveDistance") {
                // In the exact original wrappers negative skin uses the
                // same diagnostic literal as the negative step offset.
                if key == "m_SkinWidth" {
                    e.warn("Step offset should be positive");
                }
                v = 0.0;
            }
            let old = snapshot(e, id, |f| Ok(f.float(key).unwrap_or(default.into()) as f32))?;
            if old != v || key == "m_MinMoveDistance" {
                write(e, id, key, Field::Float(v.into()))?;
            }
            Ok(None)
        }
    }
}

#[cfg(test)]
#[path = "character_mono_tests.rs"]
mod tests;
