// SPDX-License-Identifier: MPL-2.0
//! Stock Linux Mono GameObject tag observation over live native World owners.
use super::modern_gameobject_activation::game_object;
use crate::native::bind::binding_spans::Allocator;
use crate::{
    Reader,
    native::{
        Engine, Shared,
        bind::{managed_utf16, props::mono6::matches_call},
        host, loader,
        math::boolean,
    },
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};

#[cfg(test)]
use crysirror_dotnet::clr::MethodHandle;

const OWNER: &str = "UnityEngine.GameObject";
const GET: &str = "get_tag";
const CMP: &str = "CompareTag";
const CMP_BODY: &str = "CompareTag_Internal";
const GET_IC: &str = "get_tag_Injected";
const CMP_IC: &str = "CompareTag_Internal_Injected";
const SET_IC: &str = "set_tag_Injected";
const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper&";

struct Shape {
    go: TypeHandle,
    span: TypeHandle,
    #[cfg(test)]
    cmp_public: MethodHandle,
}

fn calls(m: &MethodDef, at: usize, token: u32) -> bool {
    m.body.as_ref().is_some_and(|b| {
        b.code.get(at) == Some(&0x28)
            && b.code.get(at + 1..at + 5) == Some(token.to_le_bytes().as_slice())
    })
}

fn tags_mounted(e: &Engine) -> Option<()> {
    let ix = e.bundles().ok()?.resource_file?;
    let files = e.files().ok()?;
    let f = &files.files.get(ix)?.file;
    if f.platform != 24 {
        return None;
    }
    let mut records = f.objects.iter().filter(|x| x.class_id == 78);
    let obj = records.next()?;
    if records.next().is_some() || obj.size > 1 << 20 {
        return None;
    }
    let blob = f.bytes(obj).ok()?;
    let mut r = Reader::new(&blob);
    let count = r.count(4).ok()?;
    // This is the exact prefix already parsed by the Player for its World.
    // Refuse a malformed prefix rather than assuming no custom tags.
    if count != e.tags.len() || count > usize::from(u16::MAX) - 20_000 + 1 {
        return None;
    }
    for name in &e.tags {
        if r.string().ok()? != *name {
            return None;
        }
    }
    Some(())
}

fn method_instance(
    m: &MethodDef,
    owner: &TypeHandle,
    name: &str,
    flags: u16,
    args: &[TypeSig],
    ret: &TypeSig,
) -> bool {
    m.owner == owner.token
        && m.name == name
        && m.flags & 7 == flags
        && m.signature.has_this
        && m.signature.params == args
        && m.signature.return_type == *ret
}

fn shape(vm: &mut Runtime, e: &Engine) -> Option<Shape> {
    let (mvid, nget, disp, cbody) = match e.unity_version.as_str() {
        "2023.2.22f1" => (
            0xc5c09f0e1d1bdf9f4c555dd4bccdd72c,
            0x1f92,
            0x0a000065,
            0x1f5f,
        ),
        "6000.0.85f2" => (
            0x87c5c6478850618f431bae44afc2c449,
            0x212e,
            0x0a000066,
            0x20f7,
        ),
        "6000.7.0f1" => (
            0x11e8b35fc869ae884484aa3113cf12a7,
            0x242c,
            0x0a000044,
            0x23ee,
        ),
        _ => return None,
    };
    tags_mounted(e)?;
    let (asm, a) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && u128::from_le_bytes(a.module_version_id) == mvid
    })?;
    let go = vm.find_type(asm, OWNER).ok()?;
    if go.assembly != asm {
        return None;
    }
    let owner = a.type_def(go.token).ok()?;
    let find = |name, args: &[TypeSig], ret| {
        owner
            .methods
            .iter()
            .filter_map(|&t| a.method(t).ok())
            .find(|m| method_instance(m, &go, name, 6, args, ret))
    };
    let get = find(GET, &[], &TypeSig::String)?;
    let compare = find(CMP, &[TypeSig::String], &TypeSig::Bool)?;
    let compare_body = a.method(0x06000000 | cbody).ok()?;
    let get_ic = a.method(0x06000000 | nget).ok()?;
    let compare_ic = a.method(0x06000000 | (nget + 2)).ok()?;
    let [TypeSig::I, span] = get_ic.signature.params.as_slice() else {
        return None;
    };
    if get_ic.owner != go.token
        || get_ic.name != GET_IC
        || get_ic.flags & 7 != 1
        || compare_ic.owner != go.token
        || compare_ic.name != CMP_IC
        || compare_ic.flags & 7 != 1
        || !method_instance(
            compare_body,
            &go,
            CMP_BODY,
            1,
            &[TypeSig::String],
            &TypeSig::Bool,
        )
        || !matches_call(get_ic, &[TypeSig::I, span.clone()], &TypeSig::Void)
        || !matches_call(compare_ic, &[TypeSig::I, span.clone()], &TypeSig::Bool)
        || !calls(get, 0x12, get_ic.token)
        || !calls(get, 0x1a, disp)
        || !calls(compare, 2, compare_body.token)
        || !calls(compare_body, 0x3c, compare_ic.token)
    {
        return None;
    }
    #[cfg(test)]
    let cmp_public = MethodHandle::new(asm, compare.token);
    let span = span.clone();
    let (_, span) = managed_utf16::parameter(vm, asm, &span)?;
    let module = vm.assembly(span.assembly).ok()?;
    if match e.unity_version.as_str() {
        "6000.7.0f1" => {
            module.name != "UnityEngine.ScriptingModule"
                || u128::from_le_bytes(module.module_version_id)
                    != 0x1bb006f45e425f8a4c5c41c79045a295
        }
        _ => span.assembly != asm,
    } {
        return None;
    }
    Some(Shape {
        go,
        span,
        #[cfg(test)]
        cmp_public,
    })
}

fn tag_id(e: &Engine, s: &str) -> Option<u16> {
    if s.is_empty() {
        return None;
    }
    u16::try_from(loader::tag_index(e, s)?).ok()
}

pub(in crate::native::bind) fn uses_original_tag_reads(vm: &mut Runtime, e: &Engine) -> bool {
    shape(vm, e).is_some()
}

// The original SetTag and string CompareTag use the same validator and
// native diagnostic format. In contrast, the search API raises after lookup.
fn checked_tag_id(e: &Engine, label: &str) -> Option<u16> {
    let target = tag_id(e, label);
    if target.is_none() {
        if label.is_empty() {
            e.warn("Tag: tag name is null or empty.");
        } else {
            let visible = label.split('\0').next().unwrap_or("");
            e.warn(format!("Tag: {visible} is not defined."));
        }
    }
    target
}

fn setter_shape(vm: &mut Runtime, e: &Engine) -> Option<Shape> {
    let s = shape(vm, e)?;
    let (body, slot) = match e.unity_version.as_str() {
        "2023.2.22f1" => (0x06001f5c, 0x06001f93),
        "6000.0.85f2" => (0x060020f4, 0x0600212f),
        "6000.7.0f1" => (0x060023eb, 0x0600242d),
        _ => return None,
    };
    let module = vm.assembly(s.go.assembly).ok()?;
    let imported = module.method(slot).ok()?;
    let original = module.method(body).ok()?;
    let [TypeSig::I, byref] = imported.signature.params.as_slice() else {
        return None;
    };
    if !method_instance(
        original,
        &s.go,
        "set_tag",
        6,
        &[TypeSig::String],
        &TypeSig::Void,
    ) || imported.owner != s.go.token
        || imported.name != SET_IC
        || imported.flags & 7 != 1
        || !matches_call(imported, &[TypeSig::I, byref.clone()], &TypeSig::Void)
        || !calls(original, 0x3c, slot)
    {
        return None;
    }
    let byref = byref.clone();
    let (_, span) = managed_utf16::parameter(vm, s.go.assembly, &byref)?;
    (span == s.span).then_some(s)
}

pub(in crate::native::bind) fn install_original_tag_set(vm: &mut Runtime, e: &Shared) -> bool {
    let Some(s) = setter_shape(vm, e) else {
        return false;
    };
    if vm.has_any_binding(OWNER, SET_IC, 2, true) {
        return false;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(OWNER, SET_IC, &["System.IntPtr", SPAN], true),
        move |vm, args| {
            let [receiver, input] = args else {
                return Err(host("expected GameObject and input tag span"));
            };
            let id = game_object(&e, vm, &s.go, receiver)?;
            let label = managed_utf16::read(vm, input, &s.span, 32_768)?.unwrap_or_default();
            if checked_tag_id(&e, &label).is_some() {
                // Engine observers query the authoritative live World tag, not
                // a second cached copy. An inactive owner's stored value still
                // changes, but it becomes visible to a tag search only on activation.
                e.world()?.go_mut(id)?.tag = label;
            }
            Ok(None)
        },
    );
    true
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, allocator: Allocator) {
    let Some(shape) = shape(vm, e) else {
        return;
    };
    let engine = e.clone();
    let (go, span) = (shape.go.clone(), shape.span.clone());
    vm.bind(
        MethodKey::new(OWNER, GET_IC, &["System.IntPtr", SPAN], true),
        move |vm, args| {
            let [receiver, out] = args else {
                return Err(host("expected GameObject and output tag span"));
            };
            let id = game_object(&engine, vm, &go, receiver)?;
            managed_utf16::typed_referenced_value(vm, out, &span)?;
            let stored = engine.world()?.go(id)?.tag.clone();
            let value = if tag_id(&engine, &stored).is_some() {
                stored.as_str()
            } else {
                "Undefined"
            };
            allocator.write_string(vm, out, value)?;
            Ok(None)
        },
    );
    let engine = e.clone();
    vm.bind(
        MethodKey::new(OWNER, CMP_IC, &["System.IntPtr", SPAN], true),
        move |vm, args| {
            let [receiver, input] = args else {
                return Err(host("expected GameObject and input tag span"));
            };
            let id = game_object(&engine, vm, &shape.go, receiver)?;
            let label = managed_utf16::read(vm, input, &shape.span, 32_768)?.unwrap_or_default();
            let Some(target) = checked_tag_id(&engine, &label) else {
                return Ok(boolean(false));
            };
            let world = engine.world()?;
            Ok(boolean(tag_id(&engine, &world.go(id)?.tag) == Some(target)))
        },
    );
}

#[cfg(test)]
#[path = "modern_tags_read_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "modern_tags_set_tests.rs"]
mod setter_tests;
