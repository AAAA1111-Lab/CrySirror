// SPDX-License-Identifier: MPL-2.0
//! The string overload resolves a native class name before consulting the
//! MonoScript registry. It is a local lookup, not a hierarchy/active filter.
use super::{COMPONENT, GAME_OBJECT, game_object, live_component, result};
use crate::native::{
    Engine, R, Shared,
    bind::{core::classes, managed_utf16, props::mono6::matches_call},
    host,
    world::Kind,
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};
use std::sync::Arc;

const GO: &str = "GetComponentByName_Injected";
const COMPONENT_NAME: &str = "GetComponent_Injected";
const WITH_CASE: &str = "GetComponentByNameWithCase_Injected";
const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper&";
const SCRIPTING_607: u128 = 0x1bb006f45e425f8a4c5c41c79045a295;
const IDS: &[i32] = &[
    2, 4, 8, 20, 23, 25, 33, 45, 50, 53, 54, 55, 56, 57, 58, 59, 60, 61, 64, 65, 66, 68, 70, 75,
    81, 82, 95, 96, 102, 108, 111, 114, 119, 120, 121, 122, 123, 124, 135, 136, 137, 138, 143, 144,
    145, 146, 154, 164, 165, 166, 167, 168, 169, 170, 180, 181, 182, 183, 191, 192, 193, 195, 198,
    199, 205, 208, 210, 212, 215, 218, 220, 222, 223, 224, 225, 227, 229, 230, 231, 232, 233, 234,
    235, 246, 247, 248, 249, 250, 251, 252, 253, 254, 255, 256, 257, 259, 320, 328, 330, 331,
    1971053207, 2083052967,
];

fn leaves(version: &str) -> Option<[u32; 3]> {
    Some(match version {
        "2023.2.22f1" => [0x06001f7d, 0x06001efa, 0],
        "6000.0.85f2" => [0x06002115, 0x0600208b, 0x06002116],
        "6000.7.0f1" => [0x06002415, 0x06002342, 0x06002416],
        _ => return None,
    })
}

fn mounted(e: &Engine) -> bool {
    let Some(index) = e.bundles().ok().and_then(|s| s.resource_file) else {
        return false;
    };
    e.files()
        .ok()
        .and_then(|f| f.files.get(index).map(|p| p.file.platform))
        == Some(24)
}

fn matches_name(left: &str, right: &str, case_sensitive: bool) -> bool {
    left == right || !case_sensitive && left.eq_ignore_ascii_case(right)
}

fn stock_components(vm: &mut Runtime, component: &TypeHandle) -> Vec<(&'static str, TypeHandle)> {
    // Intersection of original Linux native RTTI names/IDs; only publish the
    // correctly typed managed owner from a loaded Unity framework module.
    IDS.iter()
        .filter_map(|&id| {
            let name = classes::name(id)?;
            let managed = classes::managed(id)?;
            let ty = vm
                .assemblies()
                .filter(|(_, a)| a.name.starts_with("UnityEngine.") && a.name.ends_with("Module"))
                .find_map(|(asm, _)| vm.find_type(asm, &managed).ok())?;
            vm.type_assignable(&ty, component)
                .ok()?
                .then_some((name, ty))
        })
        .collect()
}

fn lookup(
    vm: &mut Runtime,
    e: &Engine,
    go: i32,
    name: &str,
    case: bool,
    native: &[(&str, TypeHandle)],
) -> R<Option<i32>> {
    if name.is_empty() {
        return Ok(None);
    }
    // Only the native RTTI path receives c_str(). MonoScript lookup and
    // fallback receive the original byte length, including any embedded NUL.
    let c_name = name.split('\0').next().unwrap_or_default();
    if let Some((_, ty)) = native.iter().find(|(n, _)| matches_name(c_name, n, case)) {
        return super::find_component(e, vm, go, ty);
    }
    let (known, attached) = {
        let w = e.world()?;
        let mut attached = Vec::new();
        for id in &w.go(go)?.components {
            let obj = w.obj(*id)?;
            if let Kind::Script(s) = &obj.kind
                && s.go == Some(go)
            {
                attached.push((*id, obj.ty.clone()));
            }
        }
        // These type keys are registered by the serialized MonoScript loader
        // and real AddComponent path, not by an arbitrary assembly name search.
        let known = w.script_execution_order.keys().cloned().collect::<Vec<_>>();
        (known, attached)
    };
    let mut exact = None;
    for ty in known {
        if vm.type_name(&ty)? == name {
            if exact.replace(ty).is_some() {
                return Err(host("ambiguous attached MonoScript type name"));
            }
        }
    }
    if let Some(ty) = exact {
        for (id, candidate) in attached {
            if vm.type_assignable(&candidate, &ty)? {
                return Ok(Some(id));
            }
        }
        return Ok(None);
    }
    // Native unresolved-script fallback walks the entire component vector and
    // keeps the last matching name. Its optional case fold is ASCII only.
    for (id, ty) in attached.into_iter().rev() {
        if matches_name(name, &vm.type_name(&ty)?, case) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

pub(super) fn install(
    vm: &mut Runtime,
    e: &Shared,
    asm: usize,
    game_object_ty: &TypeHandle,
    component_ty: &TypeHandle,
) {
    let Some(tokens) = leaves(&e.unity_version) else {
        return;
    };
    if !mounted(e) {
        return;
    }
    let owners = [GAME_OBJECT, COMPONENT, GAME_OBJECT];
    let names = [GO, COMPONENT_NAME, WITH_CASE];
    let mut native = None;
    for (i, token) in tokens.into_iter().enumerate() {
        let has_case = i == 2;
        let owner = owners[i];
        let name = names[i];
        let count = if has_case { 3 } else { 2 };
        if token == 0
            || vm.has_any_binding(owner, name, count, true)
            || vm
                .find_method(asm, owner, name, count)
                .ok()
                .map(|m| m.token)
                != Some(token)
        {
            continue;
        }
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(token)).cloned() else {
            continue;
        };
        let Some(param) = def.signature.params.get(1) else {
            continue;
        };
        let Some((sig, span)) = managed_utf16::parameter(vm, asm, param) else {
            continue;
        };
        let span_ok = if e.unity_version == "6000.7.0f1" {
            vm.assembly(span.assembly).is_ok_and(|a| {
                a.name == "UnityEngine.ScriptingModule"
                    && u128::from_le_bytes(a.module_version_id) == SCRIPTING_607
            })
        } else {
            span.assembly == asm
        };
        let mut params = vec![TypeSig::I, sig];
        let method_key: &[&str] = if has_case {
            params.push(TypeSig::Bool);
            &["System.IntPtr", SPAN, "System.Boolean"]
        } else {
            &["System.IntPtr", SPAN]
        };
        if !span_ok || !matches_call(&def, &params, &TypeSig::I) {
            continue;
        }
        let native =
            Arc::clone(native.get_or_insert_with(|| Arc::new(stock_components(vm, component_ty))));
        let e = e.clone();
        let go_ty = game_object_ty.clone();
        let ct = component_ty.clone();
        vm.bind(
            MethodKey::new(owner, name, method_key, true),
            move |vm, args| {
                let (raw, input, case) = match (has_case, args) {
                    (false, [raw, input]) => (raw, input, true),
                    (true, [raw, input, Value::I32(case @ (0..=1))]) => (raw, input, *case != 0),
                    _ => return Err(host("unexpected native string component query shape")),
                };
                let go = if owner == COMPONENT {
                    live_component(&e, vm, &ct, raw)?.1
                } else {
                    game_object(&e, vm, &go_ty, raw)?
                };
                let name = managed_utf16::read(vm, input, &span, 32_768)?;
                let hit = match name {
                    Some(name) => lookup(vm, &e, go, &name, case, &native)?,
                    None => None,
                };
                result(&e, vm, false, hit)
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_component_names_tests.rs"]
mod tests;
