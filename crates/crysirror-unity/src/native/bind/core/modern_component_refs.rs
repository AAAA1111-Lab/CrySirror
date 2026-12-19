// SPDX-License-Identifier: MPL-2.0
//! Typed modern component references are returned through the live World:
//! direct CLR references in 2023.1, domain-owned handles thereafter.
use super::{Kind, bool_arg, find_component, modern_gameobject_activation::game_object};
use crate::native::{
    Engine, R, Shared,
    bind::props::mono6::{install_owned_handle_marshaller, matches_call, verified_linux_core},
    host, world,
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const GAME_OBJECT: &str = "UnityEngine.GameObject";
const COMPONENT: &str = "UnityEngine.Component";
const TRANSFORM: &str = "UnityEngine.Transform";

#[derive(Clone, Copy)]
enum Query {
    Owner,
    Transform,
    LookupType,
    InChildren,
    InParent,
}

pub(super) fn live_component(
    e: &Engine,
    vm: &mut Runtime,
    expected: &TypeHandle,
    arg: &Value,
) -> R<(i32, i32)> {
    let Value::NativeInt(raw) = arg else {
        return Err(host("Component receiver must be an IntPtr"));
    };
    if *raw == 0 {
        return Err(world::null_reference());
    }
    let id = i32::try_from(*raw).map_err(|_| world::destroyed())?;
    let (wrapper, ty, go) = {
        let w = e.world()?;
        let o = w.obj(id)?;
        let value = Value::Object(o.wrapper.object());
        if !matches!(
            o.kind,
            Kind::Component(_) | Kind::Transform(_) | Kind::Script(_)
        ) || w.try_id(&value) != Some(id)
        {
            return Err(world::destroyed());
        }
        (value, o.ty.clone(), w.owner(id)?)
    };
    if vm.runtime_type(&wrapper)? != ty
        || !vm.type_assignable(&ty, expected)?
        || vm.get_field(wrapper.as_object()?, "m_CachedPtr")? != *arg
    {
        return Err(world::destroyed());
    }
    Ok((id, go))
}

// The original child-search path visits its root before any activity
// check, then prunes only locally inactive child branches. In particular
// a locally active prefab child is still discoverable below a disabled root.
fn first_in_children(
    e: &Engine,
    vm: &mut Runtime,
    go: i32,
    ty: &TypeHandle,
    include_inactive: bool,
) -> R<Option<i32>> {
    if let Some(hit) = find_component(e, vm, go, ty)? {
        return Ok(Some(hit));
    }
    let candidates = e.world()?.search_hierarchy(go, include_inactive);
    for child in candidates.into_iter().skip(1) {
        if let Some(hit) = find_component(e, vm, child, ty)? {
            return Ok(Some(hit));
        }
    }
    Ok(None)
}

// The observed original parent-search branch is not symmetric: it
// checks inherited activity even for its starting object, then still
// advances to the next parent when the current object is inactive.
fn first_in_parents(
    e: &Engine,
    vm: &mut Runtime,
    go: i32,
    ty: &TypeHandle,
    include_inactive: bool,
) -> R<Option<i32>> {
    let mut candidate = Some(go);
    while let Some(id) = candidate {
        if (include_inactive || e.world()?.active_in_hierarchy(id))
            && let Some(hit) = find_component(e, vm, id, ty)?
        {
            return Ok(Some(hit));
        }
        let w = e.world()?;
        candidate = w
            .tr(w.transform_of(id)?)?
            .parent
            .map(|p| w.tr(p).map(|t| t.go))
            .transpose()?;
    }
    Ok(None)
}

fn result(e: &Engine, vm: &mut Runtime, direct: bool, id: Option<i32>) -> R<Option<Value>> {
    Ok(Some(match (direct, id) {
        (true, value) => e.world()?.wrapper_opt(value),
        (false, Some(id)) => Value::NativeInt(e.world()?.marshal_handle(vm, id)?),
        (false, None) => Value::NativeInt(0),
    }))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(go_ty), Ok(component_ty), Ok(transform_ty)) = (
        vm.find_type(asm, GAME_OBJECT),
        vm.find_type(asm, COMPONENT),
        vm.find_type(asm, TRANSFORM),
    ) else {
        return;
    };
    arrays::install(vm, e, asm, &go_ty, &component_ty);
    let direct = e.unity_version == "2023.1.22f1";
    if !direct && !install_owned_handle_marshaller(vm, e) {
        return;
    }
    for (owner, name, query, destination) in [
        (COMPONENT, "get_gameObject_Injected", Query::Owner, &go_ty),
        (
            COMPONENT,
            "get_transform_Injected",
            Query::Transform,
            &transform_ty,
        ),
        (
            GAME_OBJECT,
            "get_transform_Injected",
            Query::Transform,
            &transform_ty,
        ),
        (
            GAME_OBJECT,
            "GetComponent_Injected",
            Query::LookupType,
            &component_ty,
        ),
        (
            GAME_OBJECT,
            "TryGetComponentInternal_Injected",
            Query::LookupType,
            &component_ty,
        ),
        (
            GAME_OBJECT,
            "GetComponentInChildren_Injected",
            Query::InChildren,
            &component_ty,
        ),
        (
            GAME_OBJECT,
            "GetComponentInParent_Injected",
            Query::InParent,
            &component_ty,
        ),
    ] {
        let hierarchy = matches!(query, Query::InChildren | Query::InParent);
        let lookup = hierarchy || matches!(query, Query::LookupType);
        let names: &[&str] = if hierarchy {
            &["System.IntPtr", "System.Type", "System.Boolean"]
        } else if lookup {
            &["System.IntPtr", "System.Type"]
        } else {
            &["System.IntPtr"]
        };
        let Ok(method) = vm.find_method(asm, owner, name, names.len()) else {
            continue;
        };
        let Ok(def) = vm
            .assembly(asm)
            .and_then(|a| a.method(method.token))
            .cloned()
        else {
            continue;
        };
        let mut params = vec![TypeSig::I];
        if lookup {
            let Some(arg @ TypeSig::Class(_)) = def.signature.params.get(1) else {
                continue;
            };
            let Ok(ty) = vm.signature_type(asm, arg, &[], &[]) else {
                continue;
            };
            if vm.type_name(&ty).ok().as_deref() != Some("System.Type") {
                continue;
            }
            params.push(arg.clone());
        }
        if hierarchy {
            params.push(TypeSig::Bool);
        }
        let ret = if direct {
            TypeSig::Class(destination.token)
        } else {
            TypeSig::I
        };
        if !matches_call(&def, &params, &ret) || vm.has_any_binding(owner, name, names.len(), true)
        {
            continue;
        }
        let (e, go_ty, component_ty) = (e.clone(), go_ty.clone(), component_ty.clone());
        vm.bind(MethodKey::new(owner, name, names, true), move |vm, args| {
            let go = match args.first() {
                Some(raw) if owner == COMPONENT => live_component(&e, vm, &component_ty, raw)?.1,
                Some(raw) => game_object(&e, vm, &go_ty, raw)?,
                None => return Err(host("missing component-reference receiver")),
            };
            let matched = match (query, args) {
                (Query::Owner, [_]) => Some(go),
                (Query::Transform, [_]) => Some(e.world()?.transform_of(go)?),
                (Query::LookupType, [_, t]) => {
                    let Some(ty) = vm.type_of_object(t)? else {
                        return Err(host("component lookup requires a live System.Type"));
                    };
                    find_component(&e, vm, go, &ty)?
                }
                (q @ (Query::InChildren | Query::InParent), [_, t, inactive]) => {
                    let Some(ty) = vm.type_of_object(t)? else {
                        return Err(host("hierarchy lookup requires a live System.Type"));
                    };
                    let include_inactive = bool_arg(inactive)?;
                    if matches!(q, Query::InChildren) {
                        first_in_children(&e, vm, go, &ty, include_inactive)?
                    } else {
                        first_in_parents(&e, vm, go, &ty, include_inactive)?
                    }
                }
                _ => return Err(host("unexpected component-reference calling shape")),
            };
            result(&e, vm, direct, matched)
        });
    }
    if !direct {
        inventory::install(vm, e, asm, &go_ty, &component_ty);
        names::install(vm, e, asm, &go_ty, &component_ty);
    }
}

#[path = "modern_component_names.rs"]
mod names;

#[path = "modern_component_arrays.rs"]
mod arrays;

#[path = "modern_component_inventory.rs"]
mod inventory;

#[cfg(test)]
#[path = "modern_component_refs_tests.rs"]
mod tests;
