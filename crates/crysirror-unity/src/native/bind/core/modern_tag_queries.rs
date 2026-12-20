// SPDX-License-Identifier: MPL-2.0
//! Exact primary and collection GameObject tag queries for the mounted Linux
//! Mono ABI. Only current scene-owned GameObjects become managed results.
use crate::native::{
    Engine, R, Shared,
    bind::{
        managed_utf16,
        props::mono6::{install_owned_handle_marshaller, matches_call},
    },
    host, loader, world,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};

const GO: &str = "UnityEngine.GameObject";
const LIST: &str = "System.Collections.Generic.List`1";
const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper&";
const FIND_ONE: &str = "FindGameObjectWithTag_Injected";
const FIND_ARRAY: &str = "FindGameObjectsWithTag_Injected";
const FIND_LIST: &str = "FindGameObjectsWithTagForListInternal_Injected";

struct Profile {
    alias: u32,
    one: u32,
    array: u32,
    list: u32,
    bridge: u32,
    imports: [u32; 3],
    typed_list: bool,
}

fn profile(version: &str) -> Option<Profile> {
    let (alias, one, array, list, bridge, imports, typed_list) = match version {
        "2023.2.22f1" => (
            0x1f45,
            0x1f61,
            0x1f62,
            0x1f47,
            0x1f46,
            [0x1f96, 0x1f97, 0x1f83],
            false,
        ),
        "6000.0.85f2" => (
            0x20d8,
            0x20f9,
            0x20fa,
            0x20da,
            0x20d9,
            [0x2132, 0x2133, 0x211c],
            false,
        ),
        "6000.7.0f1" => (
            0x23d1,
            0x23f0,
            0x23f1,
            0x23d3,
            0x23d2,
            [0x2430, 0x2431, 0x241c],
            true,
        ),
        _ => return None,
    };
    let m = |r: u32| 0x06000000 | r;
    Some(Profile {
        alias: m(alias),
        one: m(one),
        array: m(array),
        list: m(list),
        bridge: m(bridge),
        imports: imports.map(m),
        typed_list,
    })
}

struct Shape {
    game: TypeHandle,
    exception: TypeHandle,
    span: TypeHandle,
    native_list: String,
}

fn calls(body: &MethodDef, at: usize, token: u32) -> bool {
    body.body.as_ref().is_some_and(|b| {
        b.code.get(at) == Some(&0x28)
            && b.code.get(at + 1..at + 5) == Some(token.to_le_bytes().as_slice())
    })
}

fn shape(vm: &mut Runtime, e: &Engine) -> Option<Shape> {
    let p = profile(&e.unity_version)?;
    // Reuse the existing exact Core/Scripting MVID + serialized TagManager
    // authority. No fallback based on version text, tags array or guessed slots.
    if !super::modern_tags::uses_original_tag_reads(vm, e) {
        return None;
    }
    let (a, module) = vm.assemblies().find(|(_, m)| {
        m.name == "UnityEngine.CoreModule"
            && crate::native::bind::props::mono6::verified_linux_core(e, m.module_version_id)
    })?;
    let game = vm.find_type(a, GO).ok()?;
    let exception = vm.find_type(a, "UnityEngine.UnityException").ok()?;
    if game.assembly != a || exception.assembly != a {
        return None;
    }
    let one = module.method(p.one).ok()?;
    let array = module.method(p.array).ok()?;
    let list = module.method(p.list).ok()?;
    let bridge = module.method(p.bridge).ok()?;
    let alias = module.method(p.alias).ok()?;
    let single_import = module.method(p.imports[0]).ok()?;
    let array_import = module.method(p.imports[1]).ok()?;
    let list_import = module.method(p.imports[2]).ok()?;
    let [byref] = single_import.signature.params.as_slice() else {
        return None;
    };
    let [
        TypeSig::String,
        managed_list @ TypeSig::GenericInst {
            is_value_type: false,
            base,
            args,
        },
    ] = list.signature.params.as_slice()
    else {
        return None;
    };
    let managed_game = TypeSig::Class(game.token);
    let managed_array = TypeSig::SzArray(Box::new(managed_game.clone()));
    if module.type_name(*base).ok()?.as_str() != LIST || *args != [managed_game.clone()] {
        return None;
    }
    let native_list = if p.typed_list {
        managed_list.clone()
    } else {
        TypeSig::Object
    };

    let public = |method: &MethodDef, name, params: &[TypeSig], ret: &TypeSig| {
        method.owner == game.token
            && method.flags & 7 == 6
            && !method.signature.has_this
            && method.name == name
            && method.signature.params == params
            && method.signature.return_type == *ret
    };
    let slot = |method: &MethodDef, name, params: &[TypeSig], ret: &TypeSig| {
        method.owner == game.token
            && method.flags & 7 == 1
            && method.name == name
            && matches_call(method, params, ret)
    };
    let string = &[TypeSig::String];
    let input = std::slice::from_ref(byref);
    if !public(one, "FindGameObjectWithTag", string, &managed_game)
        || !public(alias, "FindWithTag", string, &managed_game)
        || !public(array, "FindGameObjectsWithTag", string, &managed_array)
        || !public(
            list,
            "FindGameObjectsWithTag",
            &[TypeSig::String, managed_list.clone()],
            &TypeSig::Void,
        )
        || !slot(single_import, FIND_ONE, input, &TypeSig::I)
        || !slot(array_import, FIND_ARRAY, input, &managed_array)
        || !slot(
            list_import,
            FIND_LIST,
            &[byref.clone(), native_list.clone()],
            &TypeSig::Void,
        )
        || bridge.owner != game.token
        || bridge.flags & 7 != 1
        || bridge.name != "FindGameObjectsWithTagForListInternal"
        || bridge.signature.has_this
        || bridge.signature.params != [TypeSig::String, native_list]
        || bridge.signature.return_type != TypeSig::Void
        || !calls(alias, if p.typed_list { 1 } else { 2 }, p.one)
        || !calls(one, 0x2c, p.imports[0])
        || !calls(array, 0x2c, p.imports[1])
        || !calls(list, if p.typed_list { 2 } else { 3 }, p.bridge)
        || !calls(bridge, if p.typed_list { 0x3c } else { 0x2d }, p.imports[2])
    {
        return None;
    }
    let captured_byref = byref.clone();
    let (_, span) = managed_utf16::parameter(vm, a, &captured_byref)?;
    let span_assembly = vm.assembly(span.assembly).ok()?;
    if if p.typed_list {
        span_assembly.name != "UnityEngine.ScriptingModule"
            || u128::from_le_bytes(span_assembly.module_version_id)
                != 0x1bb006f45e425f8a4c5c41c79045a295
    } else {
        span.assembly != a
    } {
        return None;
    }

    Some(Shape {
        game,
        exception,
        span,
        native_list: if p.typed_list {
            format!("{LIST}[{GO}]")
        } else {
            "System.Object".into()
        },
    })
}

fn query_tag(e: &Engine, vm: &mut Runtime, s: &Shape, span: &Value) -> R<Result<String, String>> {
    let tag = managed_utf16::read(vm, span, &s.span, 32_768)?.unwrap_or_default();
    if tag.is_empty() {
        return Ok(Err("Tag: tag name is null or empty.".into()));
    }
    if loader::tag_index(e, &tag)
        .and_then(|i| u16::try_from(i).ok())
        .is_none()
    {
        // TagManager compares the full UTF-8 string length; the stock
        // diagnostic formats that invalid string with a C-string %s.
        let visible = tag.split('\0').next().unwrap_or("");
        return Ok(Err(format!("Tag: {visible} is not defined.")));
    }
    Ok(Ok(tag))
}

fn selection(e: &Engine, s: &Shape, tag: &str, only_one: bool) -> R<Vec<(i32, Value)>> {
    let w = e.world()?;
    let mut selected = Vec::new();
    // The public contract deliberately does not choose which matching object
    // is first under ties. Use the same live snapshot for all three routes.
    for &id in &w.order {
        let Ok(go) = w.go(id) else { continue };
        let live_scene = go.scene == world::PERSISTENT_SCENE
            || (go.scene != loader::ASSET_SCENE
                && w.scene(go.scene).is_some_and(|scene| scene.loaded));
        if !live_scene || go.tag != tag || !w.active_in_hierarchy(id) {
            continue;
        }
        let wrapper = w.wrapper(id)?;
        if w.obj(id)?.ty != s.game || w.try_id(&wrapper) != Some(id) {
            return Err(host("tag selection lost its GameObject owner"));
        }
        selected.push((id, wrapper));
        if only_one {
            break;
        }
    }
    Ok(selected)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> bool {
    let Some(s) = shape(vm, e) else { return false };
    if [FIND_ONE, FIND_ARRAY, FIND_LIST]
        .into_iter()
        .zip([1usize, 1, 2])
        .any(|(n, i)| vm.has_any_binding(GO, n, i, true))
        || !install_owned_handle_marshaller(vm, e)
    {
        return false;
    }
    let s = std::sync::Arc::new(s);
    let one = s.clone();
    let engine = e.clone();
    vm.bind(
        MethodKey::new(GO, FIND_ONE, &[SPAN], true),
        move |vm, args| {
            let [span] = args else {
                return Err(host("tag query requires a string span"));
            };
            let tag = match query_tag(&engine, vm, &one, span)? {
                Ok(tag) => tag,
                Err(message) => return Err(vm.guest_exception(&one.exception, &message)?),
            };
            let handle = match selection(&engine, &one, &tag, true)?.pop() {
                Some((id, _)) => {
                    super::modern_gameobject_activation::game_object(
                        &engine,
                        vm,
                        &one.game,
                        &Value::NativeInt(id as isize),
                    )?;
                    engine.world()?.marshal_handle(vm, id)?
                }
                None => 0,
            };
            Ok(Some(Value::NativeInt(handle)))
        },
    );
    let array = s.clone();
    let engine = e.clone();
    vm.bind(
        MethodKey::new(GO, FIND_ARRAY, &[SPAN], true),
        move |vm, args| {
            let [span] = args else {
                return Err(host("tag array requires a string span"));
            };
            let tag = match query_tag(&engine, vm, &array, span)? {
                Ok(tag) => tag,
                Err(message) => return Err(vm.guest_exception(&array.exception, &message)?),
            };
            let values = selection(&engine, &array, &tag, false)?
                .into_iter()
                .map(|(_, obj)| obj)
                .collect();
            Ok(Some(Value::Object(
                vm.new_array(array.game.clone(), values)?,
            )))
        },
    );
    let engine = e.clone();
    vm.bind(
        MethodKey::new(GO, FIND_LIST, &[SPAN, &s.native_list], true),
        move |vm, args| {
            let [span, output] = args else {
                return Err(host("tag search requires span and results List"));
            };
            let tag = query_tag(&engine, vm, &s, span)?;
            if *output == Value::Null {
                // 6.7 public CIL rejects null before this slot. 6.0
                // throws a native-created BCL NullReferenceException; 2023.2
                // dereferences an unguarded list layout and is refused safely.
                match engine.unity_version.as_str() {
                    "6000.0.85f2" => {
                        return Err(crysirror_dotnet::clr::Error::Managed {
                            type_name: "System.NullReferenceException".into(),
                            message: "List must be non-null.".into(),
                            stack_trace: Vec::new(),
                        });
                    }
                    "2023.2.22f1" => {
                        return Err(host("tag query requires a non-null results List"));
                    }
                    _ => {}
                }
            } else {
                let out = output.as_object()?;
                let values = match &tag {
                    Ok(tag) => selection(&engine, &s, tag, false)?
                        .into_iter()
                        .map(|(_, obj)| obj)
                        .collect(),
                    Err(_) => Vec::new(),
                };
                // The native collection publication runs even when parsing the
                // tag set a pending exception: publish empty and bump once,
                // then make the actual engine exception catchable in CIL.
                vm.list_replace_reference_output(out, &s.game, values)?;
            }
            if let Err(message) = tag {
                return Err(vm.guest_exception(&s.exception, &message)?);
            }
            Ok(None)
        },
    );
    true
}

#[cfg(test)]
#[path = "modern_tag_queries_tests.rs"]
mod tests;
