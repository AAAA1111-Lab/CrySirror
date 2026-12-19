// SPDX-License-Identifier: MPL-2.0
//! Five verified modern Scene state queries on a typed, domain-local handle.
use super::handle::{HANDLE, SCENE, SceneHandleLayout};
use super::{Engine, R, Shared, scene_loading_state};
use crate::native::bind::matches_static_icall;
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};
use std::sync::Arc;

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !e.unity_version.starts_with("6000.") {
        return;
    }
    let Some(a) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine.CoreModule")
        .map(|(a, _)| a)
    else {
        return;
    };
    let Ok(scene) = vm.find_type(a, SCENE) else {
        return;
    };
    let Ok((_, Some(layout))) = SceneHandleLayout::from_scene(vm, &scene) else {
        return;
    };
    let Ok(state) = vm.find_type(a, &format!("{SCENE}+LoadingState")) else {
        return;
    };
    let arg = TypeSig::ByRef(Box::new(TypeSig::ValueType(layout.ty.token)));
    type Query = fn(&Engine, i32) -> R<i32>;
    let calls: [(&str, TypeSig, Query); 5] = [
        ("IsValidInternal_Injected", TypeSig::Bool, |e, id| {
            Ok(i32::from(e.world()?.scene(id).is_some()))
        }),
        ("GetIsLoadedInternal_Injected", TypeSig::Bool, |e, id| {
            Ok(i32::from(e.world()?.scene(id).is_some_and(|s| s.loaded)))
        }),
        ("GetBuildIndexInternal_Injected", TypeSig::I4, |e, id| {
            Ok(e.world()?.scene(id).map_or(-1, |s| s.build_index))
        }),
        ("GetRootCountInternal_Injected", TypeSig::I4, |e, id| {
            Ok(e.world()?.roots(id).len() as i32)
        }),
        (
            "GetLoadingStateInternal_Injected",
            TypeSig::ValueType(state.token),
            scene_loading_state,
        ),
    ];
    let layout = Arc::new(layout);
    for (name, ret, run) in calls {
        let Ok(method) = vm.find_method(a, SCENE, name, 1) else {
            continue;
        };
        let Ok(code) = vm.assembly(a).and_then(|a| a.method(method.token)) else {
            continue;
        };
        if !matches_static_icall(code, std::slice::from_ref(&arg), &ret)
            || vm.has_any_binding(SCENE, name, 1, true)
        {
            continue;
        }
        let e = e.clone();
        let layout = layout.clone();
        vm.bind(
            MethodKey {
                type_name: SCENE.to_owned(),
                name: name.to_owned(),
                parameter_types: vec![format!("{HANDLE}&")],
                is_static: true,
            },
            move |vm, a| {
                let [arg] = a else {
                    return Err(crate::native::host("wrong Scene query arity"));
                };
                let id = layout.read_ref(vm, arg)?;
                Ok(Some(Value::I32(run(&e, id)?)))
            },
        );
    }
}
