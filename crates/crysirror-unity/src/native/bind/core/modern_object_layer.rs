// SPDX-License-Identifier: MPL-2.0
//! The original mounted Linux Mono GameObject layer property. Its single
//! owner is the scene object read by the CPU physics and render cull paths.
use super::modern_gameobject_activation::game_object;
use crate::native::{
    Engine, Shared,
    bind::props::mono6::{matches_call, verified_linux_core},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const GO: &str = "UnityEngine.GameObject";
const GET: &str = "get_layer_Injected";
const SET: &str = "set_layer_Injected";
const INVALID: &str =
    "A game object can only be in one layer. The layer needs to be in the range [0...31]";

fn profile(version: &str) -> Option<([u32; 2], [u32; 2], bool)> {
    Some(match version {
        // 2023.2 always writes a valid value. Unity 6 skips an unchanged
        // value before the unsigned bounds test and native notification.
        "2023.2.22f1" => ([0x06001f50, 0x06001f51], [0x06001f87, 0x06001f88], false),
        "6000.0.85f2" => ([0x060020e8, 0x060020e9], [0x06002123, 0x06002124], true),
        "6000.7.0f1" => ([0x060023e2, 0x060023e3], [0x06002424, 0x06002425], true),
        _ => return None,
    })
}

fn mounted(e: &Engine) -> bool {
    let Some(i) = e.bundles().ok().and_then(|b| b.resource_file) else {
        return false;
    };
    e.files()
        .ok()
        .and_then(|f| f.files.get(i).map(|m| m.file.platform))
        == Some(24)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some((public, leaves, skip_same)) = profile(&e.unity_version) else {
        return false;
    };
    if !mounted(e) {
        return false;
    }
    let Some((asm, a)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return false;
    };
    let Ok(ty) = vm.find_type(asm, GO) else {
        return false;
    };
    for (i, name) in [GET, SET].into_iter().enumerate() {
        let (params, ret): (&[TypeSig], TypeSig) = if i == 0 {
            (&[TypeSig::I], TypeSig::I4)
        } else {
            (&[TypeSig::I, TypeSig::I4], TypeSig::Void)
        };
        let (Ok(leaf), Ok(caller)) = (a.method(leaves[i]), a.method(public[i])) else {
            return false;
        };
        let call = 0x10 + i;
        if leaf.owner != ty.token
            || caller.owner != ty.token
            || leaf.name != name
            || caller.name != name.trim_end_matches("_Injected")
            || !matches_call(leaf, params, &ret)
            || !caller
                .body
                .as_ref()
                .and_then(|b| b.code.get(call..call + 5))
                .is_some_and(|b| b[0] == 0x28 && b[1..] == leaves[i].to_le_bytes())
            || vm.has_any_binding(GO, name, params.len(), true)
        {
            return false;
        }
    }
    let (r, gt) = (e.clone(), ty.clone());
    vm.bind(
        MethodKey::new(GO, GET, &["System.IntPtr"], true),
        move |vm, a| {
            let [input] = a else {
                return Err(host("unexpected GameObject layer getter ABI"));
            };
            let id = game_object(&r, vm, &gt, input)?;
            Ok(Some(Value::I32(r.world()?.go(id)?.layer)))
        },
    );
    let e = e.clone();
    vm.bind(
        MethodKey::new(GO, SET, &["System.IntPtr", "System.Int32"], true),
        move |vm, a| {
            let [input, Value::I32(layer)] = a else {
                return Err(host("unexpected GameObject layer setter ABI"));
            };
            let id = game_object(&e, vm, &ty, input)?;
            let mut w = e.world()?;
            if skip_same && w.go(id)?.layer == *layer {
                return Ok(None);
            }
            if !(0..=31).contains(layer) {
                drop(w);
                e.warn(INVALID);
                return Ok(None);
            }
            // Publishing through go_mut advances the ordinary World revision,
            // so callers share the same value rather than a side cache/property.
            w.go_mut(id)?.layer = *layer;
            Ok(None)
        },
    );
    true
}

#[cfg(test)]
#[path = "modern_object_layer_tests.rs"]
mod tests;
