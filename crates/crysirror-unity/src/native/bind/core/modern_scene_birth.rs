// SPDX-License-Identifier: MPL-2.0
//! Distinct current Mono entry points: GameObject's original CIL constructors
//! adopt a fresh guest wrapper, while Find resolves current scene ownership.
use super::{create_game_object, find_path};
use crate::native::{
    Engine, R, Shared,
    bind::{
        managed_utf16,
        props::mono6::{install_owned_handle_marshaller, matches_call, verified_linux_core},
    },
    host, world,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};

const GO: &str = "UnityEngine.GameObject";
const CREATE: &str = "Internal_CreateGameObject_Injected";
const FIND: &str = "Find_Injected";
const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper&";
// Stays inside the per-call managed UTF-16 budget; no unbounded host read.
const MAX_NAME_UNITS: usize = 32_768;

#[derive(Clone, Copy)]
struct Profile {
    create_body: u32,
    create: u32,
    find: u32,
    unmarshal: u32,
    ctor_offset: usize,
}
fn profile(v: &str) -> Option<Profile> {
    let (create_body, create, find, unmarshal, ctor_offset) = match v {
        "2023.2.22f1" => (0x06001f6f, 0x06001f9b, 0x06001f9c, 0x2b000097, 0x0a),
        "6000.0.85f2" => (0x06002107, 0x06002137, 0x06002138, 0x2b0000a2, 0x0a),
        "6000.7.0f1" => (0x060023fe, 0x06002435, 0x06002436, 0x2b00009f, 0x08),
        _ => return None,
    };
    Some(Profile {
        create_body,
        create,
        find,
        unmarshal,
        ctor_offset,
    })
}

struct Shape {
    go: TypeHandle,
    span: TypeHandle,
    #[cfg(test)]
    ctor: [u32; 3],
    #[cfg(test)]
    find_body: u32,
}

fn call(m: &MethodDef, at: usize, token: u32) -> bool {
    m.body.as_ref().is_some_and(|b| {
        b.code.get(at) == Some(&0x28)
            && b.code.get(at + 1..at + 5) == Some(token.to_le_bytes().as_slice())
    })
}

fn shape(vm: &mut Runtime, e: &Engine) -> Option<Shape> {
    let p = profile(&e.unity_version)?;
    let resource = e.bundles().ok()?.resource_file?;
    if e.files().ok()?.files.get(resource)?.file.platform != 24 {
        return None;
    }
    let (a, module) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    })?;
    let go = vm.find_type(a, GO).ok()?;
    if go.assembly != a {
        return None;
    }
    let owner = module.type_def(go.token).ok()?;
    let native_create = module.method(p.create).ok()?;
    let native_find = module.method(p.find).ok()?;
    let create = module.method(p.create_body).ok()?;
    let byref = native_create.signature.params.get(1)?.clone();
    let go_sig = TypeSig::Class(go.token);
    if [native_create.owner, native_find.owner, create.owner] != [go.token; 3]
        || native_create.name != CREATE
        || native_find.name != FIND
        || native_create.flags & 7 != 1
        || native_find.flags & 7 != 1
        || !matches_call(
            native_create,
            &[go_sig.clone(), byref.clone()],
            &TypeSig::Void,
        )
        || !matches_call(native_find, std::slice::from_ref(&byref), &TypeSig::I)
        || create.name != "Internal_CreateGameObject"
        || create.signature.has_this
        || create.signature.params != [go_sig.clone(), TypeSig::String]
        || create.signature.return_type != TypeSig::Void
        || !call(create, 0x2d, p.create)
    {
        return None;
    }
    let find = owner
        .methods
        .iter()
        .filter_map(|&id| module.method(id).ok())
        .find(|m| {
            m.name == "Find"
                && m.flags & 7 == 6
                && !m.signature.has_this
                && m.signature.params == [TypeSig::String]
                && m.signature.return_type == go_sig
                && call(m, 0x2c, p.find)
                && call(m, 0x37, p.unmarshal)
        })?;
    let find_body = find.token;
    let mut ctors = [0; 3];
    for m in owner
        .methods
        .iter()
        .filter_map(|&id| module.method(id).ok())
        .filter(|m| {
            m.name == ".ctor"
                && m.flags & 7 == 6
                && m.signature.has_this
                && m.signature.return_type == TypeSig::Void
                && call(m, p.ctor_offset, p.create_body)
        })
    {
        let ix = match m.signature.params.as_slice() {
            [] => 0,
            [TypeSig::String] => 1,
            [TypeSig::String, TypeSig::SzArray(t)] if matches!(**t, TypeSig::Class(_)) => 2,
            _ => return None,
        };
        if ctors[ix] != 0 {
            return None;
        }
        ctors[ix] = m.token;
    }
    if ctors.contains(&0) || find_body == 0 {
        return None;
    }
    let (_, span) = managed_utf16::parameter(vm, a, &byref)?;
    let module = vm.assembly(span.assembly).ok()?;
    if match e.unity_version.as_str() {
        "6000.7.0f1" => {
            module.name != "UnityEngine.ScriptingModule"
                || u128::from_le_bytes(module.module_version_id)
                    != 0x1bb006f45e425f8a4c5c41c79045a295
        }
        _ => span.assembly != a,
    } {
        return None;
    }
    Some(Shape {
        go,
        span,
        #[cfg(test)]
        ctor: ctors,
        #[cfg(test)]
        find_body,
    })
}

fn text(e: &Shape, vm: &mut Runtime, span: &Value) -> R<Option<String>> {
    // Native creation makes a C-string copy using strlen; Find consumes
    // the same C-string form from the converted managed span.
    Ok(managed_utf16::read(vm, span, &e.span, MAX_NAME_UNITS)?
        .map(|s| s.split('\0').next().unwrap_or("").to_owned()))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some(s) = shape(vm, e) else { return false };
    if vm.has_any_binding(GO, CREATE, 2, true)
        || vm.has_any_binding(GO, FIND, 1, true)
        || !install_owned_handle_marshaller(vm, e)
    {
        return false;
    }
    let engine = e.clone();
    let s = std::sync::Arc::new(s);
    let create_shape = s.clone();
    vm.bind(
        MethodKey::new(GO, CREATE, &[GO, SPAN], true), move |vm, args| {
            let [wrapper @ Value::Object(o), span] = args else {
                return Err(host("GameObject construction requires the original managed self and a string span"));
            };
            if vm.runtime_type(wrapper)? != create_shape.go
                || vm.get_field(*o, "m_CachedPtr")? != Value::NativeInt(0)
            {
                return Err(host("GameObject construction requires a fresh managed GameObject"));
            }
            {
                let w = engine.world()?;
                if w.try_id(wrapper).is_some() || !w.scene(w.active_scene).is_some_and(|s| s.loaded) {
                    return Err(host("GameObject construction requires an unbound wrapper and a loaded active scene"));
                }
            }
            let name = text(&create_shape, vm, span)?.unwrap_or_else(|| "New Game Object".into());
            create_game_object(&engine, vm, Some(*o), &name, false)?;
            Ok(None)
        }
    );
    let engine = e.clone();
    vm.bind(MethodKey::new(GO, FIND, &[SPAN], true), move |vm, args| {
        let [span] = args else {
            return Err(host("GameObject.Find requires the original string span"));
        };
        let path = text(&s, vm, span)?.unwrap_or_default();
        let unrooted = path.strip_prefix('/').unwrap_or(&path);
        if unrooted.is_empty() {
            return Ok(Some(Value::NativeInt(0)));
        }
        if unrooted.split('/').any(|p| matches!(p, "" | "." | "..")) {
            // The older path walker normalizes this syntax; do not apply
            // that behavior to unverified modern path segments.
            return Err(host(
                "GameObject.Find: noncanonical path segments are unverified",
            ));
        }
        let selected = find_path(&engine, &path)?;
        if selected.is_null() {
            return Ok(Some(Value::NativeInt(0)));
        }
        let mut w = engine.world()?;
        let id = w.id(&selected)?;
        if w.obj(id)?.ty != s.go
            || vm.runtime_type(&selected)? != s.go
            || vm.get_field(selected.as_object()?, "m_CachedPtr")? != Value::NativeInt(id as isize)
        {
            return Err(world::destroyed());
        }
        Ok(Some(Value::NativeInt(w.marshal_handle(vm, id)?)))
    });
    true
}

#[cfg(test)]
#[path = "modern_scene_birth_tests.rs"]
mod tests;
