// SPDX-License-Identifier: MPL-2.0
//! Exact Mono Physics2D ownership queries. The native owner is the Rigidbody2D
//! of the collider or its first ancestor, not a replacement component or shape.
use super::*;
use glam::Mat4;
use std::collections::BTreeSet;

const COLLIDER: &str = "UnityEngine.Collider2D";
const MATRIX: &str = "UnityEngine.Matrix4x4";

fn attached_body(
    e: &Engine,
    vm: &mut Runtime,
    collider: &TypeHandle,
    raw: &Value,
) -> R<Option<i32>> {
    let Value::NativeInt(pointer) = raw else {
        return Err(host("Collider2D requires an IntPtr receiver"));
    };
    if *pointer == 0 {
        return Err(crate::native::world::null_reference());
    }
    let id = i32::try_from(*pointer).map_err(|_| crate::native::world::destroyed())?;
    let (class, actual) = {
        let w = e.world()?;
        let o = w.obj(id)?;
        (o.class, o.ty.clone())
    };
    if !COLLIDERS.contains(&class) || !vm.type_assignable(&actual, collider)? {
        return Err(crate::native::world::destroyed());
    }
    mono6::component_receiver(e, vm, &actual, class, raw)?;
    let w = e.world()?;
    owning_body(&w, w.transform_of(w.owner(id)?)?)
}

fn register_attached_body(vm: &mut Runtime, e: &Shared, abi: &TypedAbi) -> Option<()> {
    let name = "get_attachedRigidbody_Injected";
    let collider = vm.find_type(abi.asm, COLLIDER).ok()?;
    let method = vm.find_method(abi.asm, COLLIDER, name, 1).ok()?;
    let decl = vm
        .assembly(abi.asm)
        .ok()?
        .method(method.token)
        .ok()?
        .clone();
    let ret = &decl.signature.return_type;
    let is_wrapped = match (e.unity_version.as_str(), ret) {
        ("2023.1.22f1", TypeSig::Class(_))
            if vm.signature_type(abi.asm, ret, &[], &[]).ok()? == abi.owner =>
        {
            false
        }
        ("2023.1.22f1", _) => return None,
        (_, TypeSig::I) => true,
        _ => return None,
    };
    if !mono6::matches_call(&decl, &[TypeSig::I], ret) {
        return None;
    }
    let engine = e.clone();
    vm.bind(
        MethodKey::new(COLLIDER, name, &["System.IntPtr"], true),
        move |vm, a| {
            let [raw] = a else {
                return Err(host("invalid Collider2D ownership arguments"));
            };
            let owner = attached_body(&engine, vm, &collider, raw)?;
            let mut w = engine.world()?;
            let value = if is_wrapped {
                Value::NativeInt(
                    owner
                        .map(|id| w.marshal_handle(vm, id))
                        .transpose()?
                        .unwrap_or(0),
                )
            } else {
                w.wrapper_opt(owner)
            };
            Ok(Some(value))
        },
    );
    Some(())
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, abi: &TypedAbi) {
    let _ = register_attached_body(vm, e, abi);
    if let Some(key) = abi.find_call(
        vm,
        "GetAttachedColliderCount_Internal_Injected",
        &[Arg::Bool],
        &TypeSig::I4,
    ) {
        let (owner, engine) = (abi.owner.clone(), e.clone());
        vm.bind(key, move |vm, a| {
            let [raw, triggers] = a else {
                return Err(host(
                    "invalid Rigidbody2D attached collider count arguments",
                ));
            };
            let object = mono6::component_receiver(&engine, vm, &owner, CLASS_RIGIDBODY_2D, raw)?;
            let id = engine.world()?.id(&object)?;
            let include_triggers = bool_arg(triggers)?;
            let count = with_body(&engine, id, |s, _| {
                // Both original implementations iterate active native fixtures and
                // remove repeated collider identities. A rounded box creates more
                // than one physical shape but is still one Collider2D.
                Ok(s.bodies.get(&id).map_or(0, |b| {
                    b.shapes
                        .iter()
                        .filter(|shape| include_triggers || !shape.sensor)
                        .map(|shape| shape.tag)
                        .collect::<BTreeSet<_>>()
                        .len()
                }))
            })?;
            Ok(Some(Value::I32(i32::try_from(count).map_err(|_| {
                host("Rigidbody2D attached collider count exceeds Int32")
            })?)))
        });
    }
    if let (Ok(matrix), Some(key)) = (
        vm.find_type(abi.core, MATRIX),
        abi.find_call(
            vm,
            "get_localToWorldMatrix_Injected",
            &[Arg::Matrix],
            &TypeSig::Void,
        ),
    ) {
        let (owner, engine) = (abi.owner.clone(), e.clone());
        vm.bind(key, move |vm, a| {
            let [raw, out] = a else {
                return Err(host("invalid Rigidbody2D matrix arguments"));
            };
            let object = mono6::component_receiver(&engine, vm, &owner, CLASS_RIGIDBODY_2D, raw)?;
            let id = engine.world()?.id(&object)?;
            if !mono6::valid_reference(vm, out, Some(&matrix))? {
                return Err(host("expected exact Matrix4x4 output storage"));
            }
            let matrix = with_body(&engine, id, |s, h| {
                let pose = h
                    .map(|h| s.world.state(h).map(|x| x.pose))
                    .transpose()
                    .map_err(anyhow_err)?;
                // The native getter uses the 2D body's XY and Z rotation, with
                // no Transform scale or Z translation. No body: native identity.
                Ok(pose.map_or(Mat4::IDENTITY, |p| {
                    Mat4::from_rotation_translation(
                        Quat::from_rotation_z(angle_of(p.rotation)),
                        p.translation.truncate().extend(0.0),
                    )
                }))
            })?;
            engine.layouts.put_mat4(vm, out, matrix)?;
            Ok(None)
        });
    }
}

#[cfg(test)]
#[path = "modern_ownership_tests.rs"]
mod tests;
