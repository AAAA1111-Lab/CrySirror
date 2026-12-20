// SPDX-License-Identifier: MPL-2.0
//! Exact modern Linux Mono CanvasGroup payloads and setter notification.
//! Original setters compare the input before the alpha clamp, store one
//! property, then broadcast OnCanvasGroupChanged from the enabled owner.
use super::{CLASS_CANVAS_GROUP, props};
use crate::{
    managed::Value as FieldValue,
    native::{
        Engine, R, Shared,
        bind::props::mono6::{component_receiver, matches_call},
        host, lifecycle,
        math::{bool_arg, boolean},
        world::Kind,
    },
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const MODULE: &str = "UnityEngine.UIModule";
const OWNER: &str = "UnityEngine.CanvasGroup";
const MESSAGE: &str = "OnCanvasGroupChanged";

#[derive(Clone, Copy)]
enum Property {
    Alpha,
    Interactable,
    BlocksRaycasts,
    IgnoreParentGroups,
}

const PROPERTIES: [(&str, Property); 4] = [
    ("alpha", Property::Alpha),
    ("interactable", Property::Interactable),
    ("blocksRaycasts", Property::BlocksRaycasts),
    ("ignoreParentGroups", Property::IgnoreParentGroups),
];

impl Property {
    fn field(self) -> (&'static str, f64) {
        match self {
            Self::Alpha => ("m_Alpha", 1.0),
            Self::Interactable => ("m_Interactable", 1.0),
            Self::BlocksRaycasts => ("m_BlocksRaycasts", 1.0),
            Self::IgnoreParentGroups => ("m_IgnoreParentGroups", 0.0),
        }
    }
    fn scalar(self) -> (TypeSig, &'static str) {
        if matches!(self, Self::Alpha) {
            (TypeSig::R4, "System.Single")
        } else {
            (TypeSig::Bool, "System.Boolean")
        }
    }
}

fn profile(vm: &Runtime, version: &str) -> Option<(TypeHandle, Vec<(MethodKey, Property, bool)>)> {
    let (ui_mvid, core_mvid, first) = match version {
        "2023.2.22f1" => (
            0x02e147e720ea7ca54611f4e9fa52009c,
            0xc5c09f0e1d1bdf9f4c555dd4bccdd72c,
            12,
        ),
        "6000.0.85f2" => (
            0x86617efe660045864a59ea7506b36279,
            0x87c5c6478850618f431bae44afc2c449,
            12,
        ),
        "6000.7.0f1" => (
            0xe1f82c2360b8ccad4b595319daa42801,
            0x11e8b35fc869ae884484aa3113cf12a7,
            24,
        ),
        _ => return None,
    };
    if !vm.assemblies().any(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && u128::from_le_bytes(a.module_version_id) == core_mvid
    }) {
        return None;
    }
    let (asm, module) = vm
        .assemblies()
        .find(|(_, a)| a.name == MODULE && u128::from_le_bytes(a.module_version_id) == ui_mvid)?;
    let owner = vm.find_type(asm, OWNER).ok()?;
    if owner.assembly != asm {
        return None;
    }
    let mut calls = Vec::with_capacity(8);
    for (i, (property, op)) in PROPERTIES.into_iter().enumerate() {
        let (kind, name) = op.scalar();
        for (j, write) in [false, true].into_iter().enumerate() {
            let prefix = if write { "set" } else { "get" };
            let target = format!("{prefix}_{property}_Injected");
            let method = module
                .method(0x0600_0000 + first + (i * 2 + j) as u32)
                .ok()?;
            let (params, keys, ret) = if write {
                (
                    vec![TypeSig::I, kind.clone()],
                    vec!["System.IntPtr", name],
                    TypeSig::Void,
                )
            } else {
                (vec![TypeSig::I], vec!["System.IntPtr"], kind.clone())
            };
            if method.owner != owner.token
                || method.name != target
                || method.flags & 7 != 1
                || !matches_call(method, &params, &ret)
            {
                return None;
            }
            calls.push((MethodKey::new(OWNER, &target, &keys, true), op, write));
        }
    }
    Some((owner, calls))
}

fn notify(e: &Engine, vm: &mut Runtime, go: i32) -> R<()> {
    let tree = e.world()?.hierarchy(go);
    for node in tree {
        let scripts = {
            let w = e.world()?;
            if !w.active_in_hierarchy(node) {
                continue;
            }
            let Ok(owner) = w.go(node) else { continue };
            owner
                .components
                .iter()
                .copied()
                .filter(|&id| {
                    w.obj(id)
                        .is_ok_and(|o| matches!(&o.kind, Kind::Script(s) if s.awoken))
                })
                .collect::<Vec<_>>()
        };
        // No registry lock across guest code. Existing guarded application
        // dispatch reports managed errors without aborting the remaining tree.
        for script in scripts {
            lifecycle::send(e, vm, script, MESSAGE)?;
        }
    }
    Ok(())
}

fn set(e: &Engine, vm: &mut Runtime, group: i32, property: Property, input: &Value) -> R<()> {
    let (key, default) = property.field();
    let old = props::get_num(e, group, key, default)?;
    let value = if matches!(property, Property::Alpha) {
        let raw = input.as_f32()?;
        if old as f32 == raw {
            return Ok(());
        }
        FieldValue::Float(f64::from(raw.clamp(0.0, 1.0)))
    } else {
        let bit = bool_arg(input)?;
        if (old != 0.0) == bit {
            return Ok(());
        }
        FieldValue::Bool(bit)
    };
    props::update_fields(e, group, |fields| props::set_field(fields, key, value))?;
    let owner = {
        let w = e.world()?;
        let Kind::Component(state) = &w.obj(group)?.kind else {
            return Err(host("CanvasGroup property has no live owner"));
        };
        (state.enabled
            && w.go(state.go)?.scene != crate::native::loader::ASSET_SCENE
            && w.active_in_hierarchy(state.go))
        .then_some(state.go)
    };
    if let Some(go) = owner {
        notify(e, vm, go)?;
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
    let Some((type_handle, calls)) = profile(vm, &e.unity_version) else {
        return false;
    };
    for (key, property, write) in calls {
        let engine = e.clone();
        let ty = type_handle.clone();
        vm.bind(key, move |vm, args| {
            let (raw, value) = match (write, args) {
                (false, [raw]) => (raw, None),
                (true, [raw, input]) => (raw, Some(input)),
                _ => return Err(host("unexpected CanvasGroup call arity")),
            };
            let object = component_receiver(&engine, vm, &ty, CLASS_CANVAS_GROUP, raw)?;
            let id = engine.world()?.id(&object)?;
            if let Some(input) = value {
                set(&engine, vm, id, property, input)?;
                return Ok(None);
            }
            let (field, default) = property.field();
            let num = props::get_num(&engine, id, field, default)?;
            if matches!(property, Property::Alpha) {
                Ok(Some(Value::F32(num as f32)))
            } else {
                Ok(boolean(num != 0.0))
            }
        });
    }
    true
}

#[cfg(test)]
mod tests;
