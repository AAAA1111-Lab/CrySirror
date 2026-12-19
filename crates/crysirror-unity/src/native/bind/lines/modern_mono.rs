// SPDX-License-Identifier: MPL-2.0
//! Exact Mono line-property and indexed point signatures on verified recent Players.
use super::*;
use crate::native::bind::props::{
    P,
    mono6::{component_receiver, matches_call, valid_reference},
    typed::bind_property,
};
use crysirror_dotnet::clr::{metadata::TypeSig, runtime::MethodKey};

const MAX_POSITIONS: usize = 1_048_576;
const ROOT: &str = "m_Positions";

pub(super) fn edit_positions(
    e: &Engine,
    id: i32,
    update: impl FnOnce(&mut Vec<managed::Value>) -> R<()>,
) -> R<()> {
    let mut result = Ok(());
    props::update_fields(e, id, |fields| {
        if fields.get(ROOT).is_none() {
            props::set_field(fields, ROOT, managed::Value::Array(Vec::new()));
        }
        result = match fields.0.iter_mut().find(|(name, _)| name == ROOT) {
            Some((_, managed::Value::Array(points))) => update(points),
            _ => Err(host("LineRenderer positions must be an array")),
        };
    })?;
    result
}

pub(super) fn path_for(f: &Fields, flat: &'static str, nested: &'static str) -> &'static str {
    if f.get(flat).is_some() { flat } else { nested }
}

fn indexed(vm: &mut Runtime, e: &Shared) {
    let Some(a) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine.CoreModule")
        .map(|(id, _)| id)
    else {
        return;
    };
    let Ok(owner) = vm.find_type(a, LR) else {
        return;
    };
    let Ok(vector) = vm.find_type(a, "UnityEngine.Vector3") else {
        return;
    };
    let signature = [
        TypeSig::I,
        TypeSig::I4,
        TypeSig::ByRef(Box::new(TypeSig::ValueType(vector.token))),
    ];
    let exact = |name: &str| -> Option<MethodKey> {
        let method = vm.find_method(a, LR, name, 3).ok()?;
        let body = vm.assembly(a).ok()?.method(method.token).ok()?;
        if !matches_call(body, &signature, &TypeSig::Void) || vm.has_any_binding(LR, name, 3, true)
        {
            return None;
        }
        Some(MethodKey::new(
            LR,
            name,
            &["System.IntPtr", "System.Int32", "UnityEngine.Vector3&"],
            true,
        ))
    };
    let (Some(get), Some(set)) = (exact("GetPosition_Injected"), exact("SetPosition_Injected"))
    else {
        return;
    };

    for (key, write) in [(get, false), (set, true)] {
        let e = e.clone();
        let owner = owner.clone();
        let vector = vector.clone();
        vm.bind(key, move |vm, a| {
            let [receiver_arg, Value::I32(index), position] = a else {
                return Err(host("LineRenderer requires an indexed Vector3 reference"));
            };
            let object = component_receiver(&e, vm, &owner, CLASS_LINE_RENDERER, receiver_arg)?;
            if !valid_reference(vm, position, Some(&vector))? {
                return Err(host(
                    "LineRenderer requires the exact managed Vector3 reference",
                ));
            }
            let id = e.world()?.id(&object)?;
            if write {
                let value = e.layouts.vec3(vm, position)?;
                let i = usize::try_from(*index).ok();
                edit_positions(&e, id, |points| {
                    let Some(slot) = i.and_then(|i| points.get_mut(i)) else {
                        return Err(host(format!(
                            "LineRenderer.SetPosition index {index} out of bounds"
                        )));
                    };
                    *slot = managed::Value::Floats(value.to_array().to_vec());
                    Ok(())
                })?;
            } else {
                let point = props::with_fields(&e, id, |f, _| {
                    f.array(ROOT)
                        .and_then(|points| usize::try_from(*index).ok().and_then(|i| points.get(i)))
                        .and_then(|p| props::floats(Some(p), 3))
                        .filter(|xyz| xyz.len() >= 3)
                        .map_or(Vec3::ZERO, |xyz| Vec3::new(xyz[0], xyz[1], xyz[2]))
                })?;
                e.layouts.put_vec3(vm, position, point)?;
            }
            Ok(None)
        });
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !props::typed::typed_property_profile(vm, e, LR) {
        return;
    }
    indexed(vm, e);
    bind_property(
        vm,
        e,
        LR,
        "positionCount",
        P::Int(0),
        |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            let count = props::with_fields(e, id, |f, _| f.array(ROOT).map_or(0, |p| p.len()))?;
            Ok(Some(Value::I32(
                i32::try_from(count).map_err(|_| host("line count exceeds Int32"))?,
            )))
        },
        |e, _, a| {
            let id = e.world()?.id(&a[0])?;
            let count = a[1].as_i32()?.max(0) as usize;
            if count > MAX_POSITIONS {
                return Err(host("LineRenderer position count exceeds geometry limit"));
            }
            edit_positions(e, id, |points| {
                points
                    .try_reserve(count.saturating_sub(points.len()))
                    .map_err(|error| host(error.to_string()))?;
                points.resize(count, managed::Value::Floats(vec![0.; 3]));
                Ok(())
            })?;
            Ok(None)
        },
    );
    props::mono6_table(vm, e, LR, &[("loop", "m_Loop", P::Bool(false))]);
    for (name, flat, nested, kind) in [
        (
            "widthMultiplier",
            "m_WidthMultiplier",
            "m_Parameters.widthMultiplier",
            P::Float(1.),
        ),
        (
            "numCornerVertices",
            "m_NumCornerVertices",
            "m_Parameters.numCornerVertices",
            P::Int(0),
        ),
        (
            "numCapVertices",
            "m_NumCapVertices",
            "m_Parameters.numCapVertices",
            P::Int(0),
        ),
    ] {
        bind_property(
            vm,
            e,
            LR,
            name,
            kind,
            move |e, _, a| {
                let id = e.world()?.id(&a[0])?;
                let default = if matches!(kind, P::Float(_)) { 1. } else { 0. };
                let n = props::with_fields(e, id, |f, _| {
                    props::num(props::field(f, flat))
                        .or_else(|| props::num(props::field(f, nested)))
                        .unwrap_or(default)
                })?;
                Ok(Some(match kind {
                    P::Float(_) => Value::F32(n as f32),
                    _ => Value::I32(n as i32),
                }))
            },
            move |e, _, a| {
                let id = e.world()?.id(&a[0])?;
                let value = match kind {
                    P::Float(_) => {
                        managed::Value::Float(f64::from(crate::native::math::f32_arg(&a[1])?))
                    }
                    _ => managed::Value::Int(i64::from(a[1].as_i32()?)),
                };
                props::update_fields(e, id, |f| {
                    props::set_field(f, path_for(f, flat, nested), value)
                })?;
                Ok(None)
            },
        );
    }
}
