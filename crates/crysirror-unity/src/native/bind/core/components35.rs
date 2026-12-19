// SPDX-License-Identifier: MPL-2.0
//! Original 3.5 Win64 component query entrypoints.

use super::{
    Runtime, Shared, bool_arg, component_array, components_matching, find_component, on, type_arg,
};
use crate::{player::legacy3::UNITY_35, player_objects::original_unity3_engine};

const COMPONENT: &str = "UnityEngine.Component";
const GAME_OBJECT: &str = "UnityEngine.GameObject";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version != UNITY_35 || original_unity3_engine(vm, UNITY_35).is_none() {
        return;
    }

    // The old wrappers pass three booleans. The later overload adds
    // reverse traversal and an optional result-list destination.
    on(
        vm,
        e,
        GAME_OBJECT,
        &["GetComponentsInternal"],
        4,
        false,
        |e, vm, a| {
            let go = e.world()?.id(&a[0])?;
            let ty = type_arg(vm, &a[1])?;
            let typed_array = bool_arg(&a[2])?;
            let recursive = bool_arg(&a[3])?;
            let include_inactive = bool_arg(&a[4])?;
            let matches = components_matching(e, vm, go, &ty, recursive, include_inactive)?;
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

    for (accessor, ty) in [
        ("get_camera", "UnityEngine.Camera"),
        ("get_audio", "UnityEngine.AudioSource"),
    ] {
        on(vm, e, COMPONENT, &[accessor], 0, false, move |e, vm, a| {
            let go = {
                let world = e.world()?;
                world.owner(world.id(&a[0])?)?
            };
            let ty = e.managed_type(vm, ty)?;
            let found = find_component(e, vm, go, &ty)?;
            Ok(Some(e.world()?.wrapper_opt(found)))
        });
    }
}
