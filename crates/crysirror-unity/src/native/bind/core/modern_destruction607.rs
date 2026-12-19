// SPDX-License-Identifier: MPL-2.0
//! Exact standalone 6000.7 Linux Mono GameObject teardown query.
//! Validate the original Instantiate guard and its Object name call chain.
use crate::native::{
    Engine, R, Shared,
    bind::{
        core::modern_gameobject_activation::game_object,
        managed_utf16,
        props::mono6::matches_call,
    },
    host,
    math::boolean,
    world::Destruction607,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};

const VERSION: &str = "6000.7.0f1";
const CORE: u128 = 0x11e8b35fc869ae884484aa3113cf12a7;
const SCRIPTING: u128 = 0x1bb006f45e425f8a4c5c41c79045a295;
const GO: &str = "UnityEngine.GameObject";
const OBJ: &str = "UnityEngine.Object";
const IS_DESTROYING: &str = "IsDestroying_Injected";
const GET_NAME: &str = "GetName_Injected";
const UNKNOWN: &str = "GameObject.IsDestroying is unverified for this teardown route";

struct Shape {
    go: TypeHandle,
    #[cfg(test)]
    span: TypeHandle,
}

// Use exact MethodDefs and the real CIL calls, not aliases for public bodies.
fn call(m: &MethodDef, at: usize, op: u8, token: u32) -> bool {
    m.body.as_ref().is_some_and(|b| {
        b.code.get(at) == Some(&op)
            && b.code.get(at + 1..at + 5) == Some(token.to_le_bytes().as_slice())
    })
}

fn shape(vm: &mut Runtime, e: &Engine) -> Option<Shape> {
    if e.unity_version != VERSION {
        return None;
    }
    let managers = e.bundles().ok()?.resource_file?;
    if e.files().ok()?.files.get(managers)?.file.platform != 24 {
        return None;
    }
    let (asm, a) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && u128::from_le_bytes(a.module_version_id) == CORE
    })?;
    let go = vm.find_type(asm, GO).ok()?;
    let object = vm.find_type(asm, OBJ).ok()?;
    let q = a.method(0x0600243b).ok()?;
    let public = a.method(0x0600240d).ok()?;
    let name = a.method(0x060025b4).ok()?;
    let wrapper = a.method(0x0600259a).ok()?;
    let parent = a.method(0x0600255f).ok()?;
    let p = a.method(0x06002545).ok()?;
    let sig = name.signature.params.get(1)?.clone();
    if go.assembly != asm
        || object.assembly != asm
        || q.owner != go.token
        || q.name != IS_DESTROYING
        || q.flags & 7 != 1
        || !matches_call(q, &[TypeSig::I], &TypeSig::Bool)
        || public.owner != go.token
        || public.name != "IsDestroying"
        || public.flags & 7 != 6
        || !public.signature.has_this
        || !public.signature.params.is_empty()
        || public.signature.return_type != TypeSig::Bool
        || !call(public, 1, 0x28, 0x2b000163)
        || !call(public, 0x10, 0x28, q.token)
        || name.owner != object.token
        || name.name != GET_NAME
        || name.flags & 7 != 1
        || !matches_call(name, &[TypeSig::I, sig.clone()], &TypeSig::Void)
        || wrapper.owner != object.token
        || wrapper.name != "GetName"
        || !wrapper.signature.has_this
        || !wrapper.signature.params.is_empty()
        || wrapper.signature.return_type != TypeSig::String
        || p.owner != object.token
        || p.name != "get_name"
        || !call(p, 1, 0x28, wrapper.token)
        || !call(wrapper, 0x12, 0x28, name.token)
        || !call(wrapper, 0x1a, 0x28, 0x0a000044)
        || !call(parent, 0x21, 0x6f, public.token)
        || !call(parent, 0x29, 0x6f, p.token)
        || !call(parent, 0x2f, 0x6f, p.token)
        || !call(parent, 0x39, 0x28, 0x06002585)
    {
        return None;
    }
    let (_, span) = managed_utf16::parameter(vm, asm, &sig)?;
    let a = vm.assembly(span.assembly).ok()?;
    (a.name == "UnityEngine.ScriptingModule"
        && u128::from_le_bytes(a.module_version_id) == SCRIPTING)
        .then_some(Shape {
            go,
            #[cfg(test)]
            span,
        })
}

/// Only explicit Destroy / DestroyImmediate of a verified scene object uses
/// the observed vtable sequence. Scene teardown and shutdown are not oracles.
pub(in crate::native) fn active(vm: &Runtime, e: &Engine) -> bool {
    e.unity_version == VERSION && vm.has_any_binding(GO, IS_DESTROYING, 1, true)
}

pub(in crate::native::bind) fn flag(value: Option<&Destruction607>) -> R<bool> {
    match value {
        Some(Destruction607::Mark) => Ok(true),
        Some(Destruction607::Unverified) => Err(host(UNKNOWN)),
        None => Ok(false),
    }
}

pub(in crate::native::bind) fn install_query(vm: &mut Runtime, e: &Shared) -> bool {
    let Some(s) = shape(vm, e) else { return false };
    if vm.has_any_binding(GO, IS_DESTROYING, 1, true) {
        return false;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(GO, IS_DESTROYING, &["System.IntPtr"], true),
        move |vm, args| {
            let [self_arg] = args else {
                return Err(host("expected GameObject receiver"));
            };
            let id = game_object(&e, vm, &s.go, self_arg)?;
            let w = e.world()?;
            if !w.scene(w.go(id)?.scene).is_some_and(|scene| scene.loaded) {
                return Err(host(
                    "GameObject.IsDestroying requires an authenticated loaded scene owner",
                ));
            }
            Ok(boolean(flag(w.destruction607.get(&id))?))
        },
    );
    true
}

#[cfg(test)]
#[path = "modern_destruction607_tests.rs"]
mod tests;
