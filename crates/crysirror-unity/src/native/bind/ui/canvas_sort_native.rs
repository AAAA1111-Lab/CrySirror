// SPDX-License-Identifier: MPL-2.0
//! Exact modern Linux Mono Canvas sorting ownership and local override.
//! The same serialized fields drive the existing CPU canvas group order.
use super::{CLASS_CANVAS, component, parent_go, props};
use crate::{
    managed::Value as FieldValue,
    native::{
        Engine, R, Shared,
        bind::props::mono6::{component_receiver, matches_call},
        host, lifecycle,
        math::{bool_arg, boolean},
        world::{Kind, World},
    },
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const UI: &str = "UnityEngine.UIModule";
const OWNER: &str = "UnityEngine.Canvas";
const ORDER: &str = "m_SortingOrder";
const OVERRIDE: &str = "m_OverrideSorting";
const MESSAGE: &str = "OnCanvasHierarchyChanged";

#[derive(Clone, Copy)]
enum Op {
    IsRoot,
    Override,
    SetOverride,
    Order,
    SetOrder,
}

const ROWS: [([u32; 2], &str, Op); 5] = [
    ([182, 218], "get_isRootCanvas_Injected", Op::IsRoot),
    ([197, 235], "get_overrideSorting_Injected", Op::Override),
    ([198, 236], "set_overrideSorting_Injected", Op::SetOverride),
    ([199, 237], "get_sortingOrder_Injected", Op::Order),
    ([200, 238], "set_sortingOrder_Injected", Op::SetOrder),
];

fn profile(vm: &Runtime, version: &str) -> Option<(TypeHandle, Vec<(MethodKey, Op)>)> {
    let (ui_guid, core_guid, column) = match version {
        "2023.2.22f1" => (
            0x02e147e720ea7ca54611f4e9fa52009c,
            0xc5c09f0e1d1bdf9f4c555dd4bccdd72c,
            0,
        ),
        "6000.0.85f2" => (
            0x86617efe660045864a59ea7506b36279,
            0x87c5c6478850618f431bae44afc2c449,
            0,
        ),
        "6000.7.0f1" => (
            0xe1f82c2360b8ccad4b595319daa42801,
            0x11e8b35fc869ae884484aa3113cf12a7,
            1,
        ),
        _ => return None,
    };
    if !vm.assemblies().any(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && u128::from_le_bytes(a.module_version_id) == core_guid
    }) {
        return None;
    }
    let (asm, assembly) = vm
        .assemblies()
        .find(|(_, a)| a.name == UI && u128::from_le_bytes(a.module_version_id) == ui_guid)?;
    let owner = vm.find_type(asm, OWNER).ok()?;
    if owner.assembly != asm {
        return None;
    }
    let mut calls = Vec::with_capacity(ROWS.len());
    for (row, name, op) in ROWS {
        let method = assembly.method(0x0600_0000 + row[column]).ok()?;
        let (params, keys, ret): (&[TypeSig], &[&str], TypeSig) = match op {
            Op::IsRoot | Op::Override => (&[TypeSig::I], &["System.IntPtr"], TypeSig::Bool),
            Op::Order => (&[TypeSig::I], &["System.IntPtr"], TypeSig::I4),
            Op::SetOrder => (
                &[TypeSig::I, TypeSig::I4],
                &["System.IntPtr", "System.Int32"],
                TypeSig::Void,
            ),
            Op::SetOverride => (
                &[TypeSig::I, TypeSig::Bool],
                &["System.IntPtr", "System.Boolean"],
                TypeSig::Void,
            ),
        };
        if method.owner != owner.token
            || method.name != name
            || method.flags & 7 != 1
            || !matches_call(method, params, &ret)
            || vm.has_any_binding(OWNER, name, params.len(), true)
        {
            return None;
        }
        calls.push((MethodKey::new(OWNER, name, keys, true), op));
    }
    Some((owner, calls))
}

fn parent(w: &World, id: i32) -> R<Option<i32>> {
    let mut node = parent_go(w, w.owner(id)?);
    while let Some(go) = node {
        if let Some(canvas) = component(w, go, CLASS_CANVAS) {
            return Ok(Some(canvas));
        }
        node = parent_go(w, go);
    }
    Ok(None)
}

fn sort_state(w: &World, id: i32) -> R<(bool, i32)> {
    let Kind::Component(c) = &w.obj(id)?.kind else {
        return Err(host("Canvas missing its owned sorting state"));
    };
    Ok((
        c.fields.bool(OVERRIDE).unwrap_or(false),
        i32::from(c.fields.int(ORDER).unwrap_or(0) as i16),
    ))
}

fn effective_order(e: &Engine, mut id: i32) -> R<i32> {
    let w = e.world()?;
    loop {
        let (local, order) = sort_state(&w, id)?;
        match (local, parent(&w, id)?) {
            (false, Some(parent)) => id = parent,
            _ => return Ok(order),
        }
    }
}

fn set_override(e: &Engine, vm: &mut Runtime, id: i32, value: bool) -> R<()> {
    let go = {
        let w = e.world()?;
        if parent(&w, id)?.is_none() || sort_state(&w, id)?.0 == value {
            return Ok(());
        }
        w.owner(id)?
    };
    props::update_fields(e, id, |fields| {
        props::set_field(fields, OVERRIDE, FieldValue::Bool(value))
    })?;
    let tree = e.world()?.hierarchy(go);
    for node in tree {
        for script in lifecycle::scripts_of(e, &[node])? {
            let ready = {
                let w = e.world()?;
                w.active_in_hierarchy(node)
                    && w.objects.get(&script).is_some_and(|o| {
                        matches!(&o.kind, Kind::Script(s) if s.awoken && !s.destroying && s.go == Some(node))
                    })
            };
            if ready {
                lifecycle::send(e, vm, script, MESSAGE)?;
            }
        }
    }
    Ok(())
}

fn set_order(e: &Engine, id: i32, value: i32) -> R<()> {
    let ignored = {
        let w = e.world()?;
        parent(&w, id)?.is_some() && !sort_state(&w, id)?.0
    };
    if !ignored {
        props::update_fields(e, id, |fields| {
            props::set_field(fields, ORDER, FieldValue::Int(i64::from(value as i16)))
        })?;
    }
    Ok(())
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some(file) = e.bundles().ok().and_then(|b| b.resource_file) else {
        return false;
    };
    if !e
        .files()
        .is_ok_and(|files| files.files.get(file).is_some_and(|f| f.file.platform == 24))
    {
        return false;
    }
    let Some((owner, calls)) = profile(vm, &e.unity_version) else {
        return false;
    };
    for (key, op) in calls {
        let e = e.clone();
        let owner = owner.clone();
        vm.bind(key, move |vm, args| {
            let Some((raw, args)) = args.split_first() else {
                return Err(host("Canvas sorting call needs an owner cookie"));
            };
            let value = component_receiver(&e, vm, &owner, CLASS_CANVAS, raw)?;
            let id = e.world()?.id(&value)?;
            match (op, args) {
                (Op::IsRoot, []) => Ok(boolean(parent(&*e.world()?, id)?.is_none())),
                (Op::Override, []) => Ok(boolean(sort_state(&*e.world()?, id)?.0)),
                (Op::Order, []) => Ok(Some(Value::I32(effective_order(&e, id)?))),
                (Op::SetOverride, [value]) => {
                    set_override(&e, vm, id, bool_arg(value)?)?;
                    Ok(None)
                }
                (Op::SetOrder, [Value::I32(value)]) => {
                    set_order(&e, id, *value)?;
                    Ok(None)
                }
                _ => Err(host("unexpected Canvas sorting call argument or arity")),
            }
        });
    }
    true
}

#[cfg(test)]
mod tests;
