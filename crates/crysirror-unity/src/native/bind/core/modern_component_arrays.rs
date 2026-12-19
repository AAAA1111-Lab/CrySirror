// SPDX-License-Identifier: MPL-2.0
//! Typed component collections on the real GameObject and Component owner.
use super::{COMPONENT, GAME_OBJECT, TypeHandle, game_object, live_component, matches_call};
use crate::native::{
    Engine, R, Shared,
    bind::core::{components_matching, type_arg},
    host,
    math::bool_arg,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const GO_QUERY: &str = "GetComponentsInternal_Injected";
const C_LIST: &str = "GetComponentsForListInternal_Injected";

#[derive(Clone, Copy)]
enum Scope {
    Local,
    Children(bool),
    Parents(bool),
}

fn owned_ids(
    e: &Engine,
    vm: &mut Runtime,
    go: i32,
    query: &TypeHandle,
    scope: Scope,
) -> R<Vec<i32>> {
    match scope {
        Scope::Local => components_matching(e, vm, go, query, false, true),
        Scope::Children(include_inactive) => {
            // Visit the starting object, then prune only children
            // whose local activity is off.
            components_matching(e, vm, go, query, true, include_inactive)
        }
        Scope::Parents(include_inactive) => {
            // Parents test inherited activity even at the starting object,
            // and still advance when it does not pass.
            let mut next = Some(go);
            let mut ids = Vec::new();
            while let Some(id) = next {
                if include_inactive || e.world()?.active_in_hierarchy(id) {
                    ids.extend(components_matching(e, vm, id, query, false, true)?);
                }
                let w = e.world()?;
                next = w
                    .tr(w.transform_of(id)?)?
                    .parent
                    .map(|par| w.tr(par).map(|p| p.go))
                    .transpose()?;
            }
            Ok(ids)
        }
    }
}

fn output(
    e: &Engine,
    vm: &mut Runtime,
    go: i32,
    query: &TypeHandle,
    array_element: &TypeHandle,
    list: &Value,
    scope: Scope,
) -> R<Option<Value>> {
    let ids = owned_ids(e, vm, go, query, scope)?;
    let values = {
        let w = e.world()?;
        ids.into_iter()
            .map(|id| w.wrapper(id))
            .collect::<R<Vec<_>>>()?
    };
    if list.is_null() {
        return Ok(Some(Value::Object(
            vm.new_array(array_element.clone(), values)?,
        )));
    }
    let mut base = vm.runtime_type(list)?;
    let [element] = base.generic_args.as_slice() else {
        return Err(host("component collection requires a concrete List<T>"));
    };
    let element = element.clone();
    base.generic_args = Default::default();
    if vm.type_name(&base)?.as_str() != "System.Collections.Generic.List`1"
        || (&element != query && &element != array_element)
    {
        return Err(host("invalid component collection List element type"));
    }
    for value in &values {
        let actual = vm.runtime_type(value)?;
        if !vm.type_assignable(&actual, &element)? {
            return Err(host("component collection does not fit List element type"));
        }
    }
    vm.list_assign(list.as_object()?, values)?;
    Ok(Some(Value::Null))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, asm: usize, go: &TypeHandle, c: &TypeHandle) {
    let go_names = &[
        "System.IntPtr",
        "System.Type",
        "System.Boolean",
        "System.Boolean",
        "System.Boolean",
        "System.Boolean",
        "System.Object",
    ];
    let c_names = &["System.IntPtr", "System.Type", "System.Object"];
    for (name, owner, is_go, names) in [
        (GO_QUERY, GAME_OBJECT, true, go_names.as_slice()),
        (C_LIST, COMPONENT, false, c_names.as_slice()),
    ] {
        let Ok(h) = vm.find_method(asm, owner, name, names.len()) else {
            continue;
        };
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(h.token)).cloned() else {
            continue;
        };
        let [_, arg @ TypeSig::Class(_), rest @ .., list] = def.signature.params.as_slice() else {
            continue;
        };
        let Ok(ty) = vm.signature_type(asm, arg, &[], &[]) else {
            continue;
        };
        if vm.type_name(&ty).ok().as_deref() != Some("System.Type")
            || !matches!(list, TypeSig::Object)
            || (is_go && rest != [TypeSig::Bool, TypeSig::Bool, TypeSig::Bool, TypeSig::Bool])
            || (!is_go && !rest.is_empty())
        {
            continue;
        }
        let mut params = vec![TypeSig::I, arg.clone()];
        if is_go {
            params.extend([TypeSig::Bool, TypeSig::Bool, TypeSig::Bool, TypeSig::Bool]);
        }
        params.push(TypeSig::Object);
        let ret = if is_go {
            let ty = &def.signature.return_type;
            if !matches!(ty, TypeSig::Class(_))
                || vm
                    .signature_type(asm, ty, &[], &[])
                    .and_then(|out| vm.type_name(&out))
                    .ok()
                    .as_deref()
                    != Some("System.Array")
            {
                continue;
            }
            ty.clone()
        } else {
            TypeSig::Void
        };
        if !matches_call(&def, &params, &ret) || vm.has_any_binding(owner, name, names.len(), true)
        {
            continue;
        }
        let (e, go, c) = (e.clone(), go.clone(), c.clone());
        vm.bind(MethodKey::new(owner, name, names, true), move |vm, args| {
            if is_go {
                let [raw, ty, as_type, recurse, inactive, reverse, list] = args else {
                    return Err(host("unexpected GameObject component collection ABI"));
                };
                let inactive = bool_arg(inactive)?;
                let scope = match (bool_arg(recurse)?, bool_arg(reverse)?) {
                    (false, false) => Scope::Local,
                    (true, false) => Scope::Children(inactive),
                    (true, true) => Scope::Parents(inactive),
                    (false, true) => return Err(host("parent search requires traversal")),
                };
                let owner = game_object(&e, vm, &go, raw)?;
                let query = type_arg(vm, ty)?;
                let elem = if bool_arg(as_type)? { &query } else { &c };
                output(&e, vm, owner, &query, elem, list, scope)
            } else {
                let [raw, ty, list] = args else {
                    return Err(host("unexpected Component list collection ABI"));
                };
                let (_, owner) = live_component(&e, vm, &c, raw)?;
                let query = type_arg(vm, ty)?;
                output(&e, vm, owner, &query, &c, list, Scope::Local)?;
                Ok(None)
            }
        });
    }
}

#[cfg(test)]
#[path = "modern_component_arrays_tests.rs"]
mod tests;
