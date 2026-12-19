// SPDX-License-Identifier: MPL-2.0
//! Original historical component query and transform parent entrypoints.

use super::{
    Runtime, Shared, bool_arg, component_array, components_in_parents, components_matching,
    find_component, hierarchy, on, type_arg,
};
use crate::player::legacy3::{UNITY_34, UNITY_45, UNITY_46, UNITY_47, original_main_data_engine, win64_release};
use crysirror_dotnet::clr::metadata::TypeSig;

const COMPONENT: &str = "UnityEngine.Component";
const GAME_OBJECT: &str = "UnityEngine.GameObject";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(module) = original_main_data_engine(vm, &e.unity_version) else {
        return;
    };
    shortcuts(vm, e, module);
    let reverse = matches!(e.unity_version.as_str(), UNITY_45 | UNITY_46 | UNITY_47);
    if !matches!(e.unity_version.as_str(), UNITY_46 | UNITY_47) {
        // Through 4.5 the public properties are native entrypoints. 4.6 and
        // 4.7 relay to get/set_parentInternal in managed code.
        const TRANSFORM: &str = "UnityEngine.Transform";
        on(vm, e, TRANSFORM, &["get_parent"], 0, false, |e, _, args| {
            let world = e.world()?;
            Ok(Some(
                world.wrapper_opt(world.tr(world.id(&args[0])?)?.parent),
            ))
        });
        on(
            vm,
            e,
            TRANSFORM,
            &["set_parent"],
            1,
            false,
            |e, vm, args| {
                let transform = e.world()?.id(&args[0])?;
                let parent = if args[1].is_null() {
                    None
                } else {
                    Some(e.world()?.id(&args[1])?)
                };
                hierarchy::reparent(e, vm, transform, parent, true)?;
                Ok(None)
            },
        );
    }
    if !win64_release(&e.unity_version) || e.unity_version == UNITY_34 {
        return;
    }

    // These later 4.x wrappers add reverse traversal. A later overload adds
    // an optional result-list destination.
    let arity = if reverse { 5 } else { 4 };
    on(
        vm,
        e,
        GAME_OBJECT,
        &["GetComponentsInternal"],
        arity,
        false,
        |e, vm, a| {
            let go = e.world()?.id(&a[0])?;
            let ty = type_arg(vm, &a[1])?;
            let typed_array = bool_arg(&a[2])?;
            let recursive = bool_arg(&a[3])?;
            let include_inactive = bool_arg(&a[4])?;
            let reverse = a.get(5).map(bool_arg).transpose()?.unwrap_or(false);
            let matches = if reverse {
                components_in_parents(e, vm, go, &ty, include_inactive)?
            } else {
                components_matching(e, vm, go, &ty, recursive, include_inactive)?
            };
            let element = if typed_array {
                ty
            } else {
                e.managed_type(vm, COMPONENT)?
            };
            component_array(e, vm, &matches, element).map(Some)
        },
    );

    for (name, typed_array) in [
        ("GetComponents", false),
        ("GetComponentsWithCorrectReturnType", true),
    ] {
        on(vm, e, COMPONENT, &[name], 1, false, move |e, vm, a| {
            let go = {
                let world = e.world()?;
                world.owner(world.id(&a[0])?)?
            };
            let ty = type_arg(vm, &a[1])?;
            let matches = components_matching(e, vm, go, &ty, false, true)?;
            let element = if typed_array {
                ty
            } else {
                e.managed_type(vm, COMPONENT)?
            };
            component_array(e, vm, &matches, element).map(Some)
        });
    }
}

/// The original shortcuts use the first native match on the direct owner.
/// Collider and Renderer accept descendants of their native class.
fn shortcuts(vm: &mut Runtime, e: &Shared, module: usize) {
    for (accessor, result) in [
        ("get_camera", "UnityEngine.Camera"),
        ("get_audio", "UnityEngine.AudioSource"),
        ("get_light", "UnityEngine.Light"),
        ("get_renderer", "UnityEngine.Renderer"),
        ("get_rigidbody", "UnityEngine.Rigidbody"),
        ("get_collider", "UnityEngine.Collider"),
        ("get_rigidbody2D", "UnityEngine.Rigidbody2D"),
        ("get_collider2D", "UnityEngine.Collider2D"),
    ] {
        let Ok(ty) = vm.find_type(module, result) else {
            continue;
        };
        for (owner, from_component) in [(GAME_OBJECT, false), (COMPONENT, true)] {
            let is_native = vm
                .find_method(module, owner, accessor, 0)
                .ok()
                .and_then(|method| vm.assembly(module).ok()?.method(method.token).ok())
                .is_some_and(|method| {
                    method.body.is_none()
                        && method.impl_flags & 0x1003 == 0x1000
                        && method.flags & 7 == 6
                        && method.signature.has_this
                        && method.signature.params.is_empty()
                        && method.signature.generic_arity == 0
                        && method.signature.return_type == TypeSig::Class(ty.token)
                });
            if !is_native {
                continue;
            }
            let ty = ty.clone();
            on(vm, e, owner, &[accessor], 0, false, move |e, vm, args| {
                let go = {
                    let world = e.world()?;
                    let id = world.id(&args[0])?;
                    if from_component { world.owner(id)? } else { id }
                };
                let found = find_component(e, vm, go, &ty)?;
                Ok(Some(e.world()?.wrapper_opt(found)))
            });
        }
    }
}
