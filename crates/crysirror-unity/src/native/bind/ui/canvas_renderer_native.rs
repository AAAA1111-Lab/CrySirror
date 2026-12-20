// SPDX-License-Identifier: MPL-2.0
//! Reviewed Linux Mono CanvasRenderer static marshalling ABI. The original
//! managed wrappers run; they update the existing per-renderer draw state.
use super::{CLASS_CANVAS_GROUP, CLASS_CANVAS_RENDERER, parent_go, renderer, update};
use crate::native::{
    Engine, R, Shared,
    bind::props::mono6::{component_receiver, matches_call, valid_reference},
    host,
    math::{bool_arg, boolean},
    world::Kind,
};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const UI: &str = "UnityEngine.UIModule";
const CORE: &str = "UnityEngine.CoreModule";
const OWNER: &str = "UnityEngine.CanvasRenderer";
const COLOR: &str = "UnityEngine.Color";
const RECT: &str = "UnityEngine.Rect";

#[derive(Clone, Copy)]
enum Op {
    Cull,
    SetCull,
    Color,
    SetColor,
    InheritedAlpha,
    HasClip,
    EnableClip,
    DisableClip,
}

// MethodDef rows in the earlier two UIModules and in 6000.7 respectively.
const CALLS: [([u32; 2], &str, Op); 8] = [
    ([78, 98], "get_hasRectClipping_Injected", Op::HasClip),
    ([80, 100], "get_cull_Injected", Op::Cull),
    ([81, 101], "set_cull_Injected", Op::SetCull),
    ([82, 102], "SetColor_Injected", Op::SetColor),
    ([83, 103], "GetColor_Injected", Op::Color),
    ([84, 104], "EnableRectClipping_Injected", Op::EnableClip),
    ([87, 107], "DisableRectClipping_Injected", Op::DisableClip),
    ([97, 122], "GetInheritedAlpha_Injected", Op::InheritedAlpha),
];

type Bindings = (TypeHandle, Vec<(MethodKey, Op, Option<TypeHandle>)>);

fn profile(vm: &mut Runtime, version: &str) -> Option<Bindings> {
    let (ui_mvid, core_mvid, column) = match version {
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
    let verified = |name, guid| {
        vm.assemblies()
            .find(|(_, a)| a.name == name && u128::from_le_bytes(a.module_version_id) == guid)
            .map(|(asm, _)| asm)
    };
    let ui = verified(UI, ui_mvid)?;
    let core = verified(CORE, core_mvid)?;
    let owner = vm.find_type(ui, OWNER).ok()?;
    if owner.assembly != ui {
        return None;
    }
    let color = vm.find_type(core, COLOR).ok()?;
    let rect = vm.find_type(core, RECT).ok()?;
    if color.assembly != core || rect.assembly != core {
        return None;
    }
    let mut calls = Vec::with_capacity(CALLS.len());
    for (rows, name, op) in CALLS {
        let token = 0x0600_0000 + rows[column];
        let kind = match op {
            Op::Color | Op::SetColor => Some((&color, "UnityEngine.Color&")),
            Op::EnableClip => Some((&rect, "UnityEngine.Rect&")),
            _ => None,
        };
        let (key, byref) = {
            let method = vm.assembly(ui).ok()?.method(token).ok()?;
            let mut sig = vec![TypeSig::I];
            let mut names = vec!["System.IntPtr"];
            let ret = match op {
                Op::Cull | Op::HasClip => TypeSig::Bool,
                Op::InheritedAlpha => TypeSig::R4,
                _ => TypeSig::Void,
            };
            let mut byref = None;
            if matches!(op, Op::SetCull) {
                sig.push(TypeSig::Bool);
                names.push("System.Boolean");
            }
            if let Some((_, key_name)) = kind {
                let TypeSig::ByRef(inner) = method.signature.params.get(1)? else {
                    return None;
                };
                let TypeSig::ValueType(reference) = **inner else {
                    return None;
                };
                byref = Some(reference);
                sig.push(TypeSig::ByRef(Box::new(TypeSig::ValueType(reference))));
                names.push(key_name);
            }
            if method.owner != owner.token
                || method.name != name
                || method.flags & 7 != 1
                || !matches_call(method, &sig, &ret)
                || vm.has_any_binding(OWNER, name, sig.len(), true)
            {
                return None;
            }
            (MethodKey::new(OWNER, name, &names, true), byref)
        };
        let ref_type = match (byref, kind) {
            (Some(reference), Some((expected, _))) => {
                let got = vm.resolve_type(ui, reference, &[], &[]).ok()?;
                if got != *expected {
                    return None;
                }
                Some(got)
            }
            (None, None) => None,
            _ => return None,
        };
        calls.push((key, op, ref_type));
    }
    Some((owner, calls))
}

fn inherited_alpha(e: &Engine, id: i32) -> R<f32> {
    let w = e.world()?;
    let mut node = Some(w.owner(id)?);
    let mut alpha = 1.0;
    while let Some(go) = node {
        // The native lookup finds the first CanvasGroup on this object.
        // A disabled group is then skipped, not replaced by another group.
        let group = w.go(go)?.components.iter().find_map(|&id| {
            let object = w.objects.get(&id)?;
            match &object.kind {
                Kind::Component(state) if object.class == CLASS_CANVAS_GROUP => Some(state),
                _ => None,
            }
        });
        if let Some(group) = group.filter(|g| g.enabled) {
            alpha *= group.fields.float("m_Alpha").unwrap_or(1.0) as f32;
            if group.fields.bool("m_IgnoreParentGroups").unwrap_or(false) {
                break;
            }
        }
        node = parent_go(&w, go);
    }
    Ok(alpha)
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
    for (key, op, ref_type) in calls {
        let e = e.clone();
        let owner = owner.clone();
        vm.bind(key, move |vm, args| {
            let Some((this, args)) = args.split_first() else {
                return Err(host("CanvasRenderer call needs an owner cookie"));
            };
            let this = component_receiver(&e, vm, &owner, CLASS_CANVAS_RENDERER, this)?;
            let id = e.world()?.id(&this)?;
            if let Some(ty) = &ref_type
                && !matches!(args, [r] if valid_reference(vm, r, Some(ty))?)
            {
                return Err(host(
                    "CanvasRenderer call needs an exact owned managed ByRef",
                ));
            }
            match (op, args) {
                (Op::Cull, []) => Ok(boolean(renderer(&e, id)?.cull)),
                (Op::SetCull, [value]) => {
                    let value = bool_arg(value)?;
                    update(&e, id, |state| state.cull = value)?;
                    Ok(None)
                }
                (Op::SetColor, [value]) => {
                    let value = e.layouts.color(vm, value)?;
                    // Store Color.a with RGB, not in the separate old-ABI
                    // alpha slot. The managed GetAlpha and SetAlpha call
                    // these Color wrappers, and draw multiplies by it once.
                    update(&e, id, |state| {
                        if state.color != value {
                            state.color = value;
                        }
                    })?;
                    Ok(None)
                }
                (Op::Color, [out]) => {
                    e.layouts.put_color(vm, out, renderer(&e, id)?.color)?;
                    Ok(None)
                }
                (Op::InheritedAlpha, []) => Ok(Some(Value::F32(inherited_alpha(&e, id)?))),
                (Op::HasClip, []) => Ok(boolean(renderer(&e, id)?.clip.is_some())),
                (Op::EnableClip, [rect]) => {
                    let [x, y, width, height] = e.layouts.rect(vm, rect)?;
                    // Managed Rect is xywh; the CPU canvas compositor takes
                    // corners in the existing root-canvas coordinate space.
                    update(&e, id, |state| {
                        state.clip = Some([x, y, x + width, y + height])
                    })?;
                    Ok(None)
                }
                (Op::DisableClip, []) => {
                    update(&e, id, |state| state.clip = None)?;
                    Ok(None)
                }
                _ => Err(host("unexpected CanvasRenderer call arity")),
            }
        });
    }
    true
}

#[cfg(test)]
mod tests;
