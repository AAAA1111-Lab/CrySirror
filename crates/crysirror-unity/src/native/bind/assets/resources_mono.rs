// SPDX-License-Identifier: MPL-2.0
//! Scoped modern ResourceManager TextAssets: original managed spans and
//! owned GCHandle returns, real serialized bytes, and synchronous release.
use super::{Engine, R, Runtime, Shared, TypeHandle, Value, host, loader, type_arg};
use crate::{
    Reader,
    native::{
        anyhow_err,
        assets::Source,
        bind::{
            managed_utf16,
            props::mono6::{
                asset_receiver, install_owned_handle_marshaller, matches_call, verified_linux_core,
            },
        },
        lifecycle,
        world::{self, Kind},
    },
};
use crysirror_dotnet::clr::{metadata::TypeSig, runtime::MethodKey};

const RES: &str = "UnityEngine.ResourcesAPIInternal";
const TEXT: &str = "UnityEngine.TextAsset";
pub(super) const TEXT_CLASS: i32 = 49;
pub(super) const MAX_TEXT_BYTES: usize = 64 << 20;

fn mounted(e: &Engine) -> R<bool> {
    let file = e.bundles()?.resource_file;
    let Some(index) = file else { return Ok(false) };
    Ok(e.files()?.files.get(index).is_some_and(|f| {
        f.file.platform == 24 && f.file.format == 22 && f.file.unity_version == e.unity_version
    }))
}

pub(super) fn catalogue_source(e: &Engine, path: &str) -> R<Option<Source>> {
    if path.is_empty() || path.contains(['\\', '\0']) {
        return Ok(None);
    }
    let p = path.to_ascii_lowercase();
    let candidate = {
        let bundles = e.bundles()?;
        bundles.resource_file.and_then(|file| {
            bundles
                .resources
                .iter()
                .find(|(name, ptr)| name == &p && !ptr.is_null())
                .map(|(_, ptr)| (file, *ptr))
        })
    };
    let Some((parent, ptr)) = candidate else {
        return Ok(None);
    };
    Ok(e.files()?
        .resolve(parent, ptr.file_id)
        .map_err(anyhow_err)?
        .map(|file| Source {
            file,
            path_id: ptr.path_id,
        }))
}

fn text_bytes(e: &Engine, src: Source) -> R<Vec<u8>> {
    let files = e.files()?;
    let info = files.info(src).map_err(anyhow_err)?;
    let entry = files
        .files
        .get(src.file)
        .ok_or_else(|| host("missing TextAsset source"))?;
    if info.class_id != TEXT_CLASS || entry.file.format != 22 || info.size as usize > MAX_TEXT_BYTES
    {
        return Err(host("unsupported serialized TextAsset byte layout or size"));
    }
    let tree = files
        .tree(src)
        .ok_or_else(|| host("TextAsset has no verified type tree"))?;
    let fields = tree
        .nodes
        .iter()
        .filter(|n| n.level == 1)
        .map(|n| (n.name.as_str(), n.type_name.as_str()))
        .collect::<Vec<_>>();
    if fields != [("m_Name", "string"), ("m_Script", "string")] {
        return Err(host("unsupported serialized TextAsset field layout"));
    }
    // Unity serializes the TextAsset payload as a length-prefixed byte
    // string. Do not round-trip through Fields.string's lossy UTF-8 view.
    let whole = entry.file.bytes(&info).map_err(anyhow_err)?;
    let mut r = Reader::new(&whole);
    r.bytes().map_err(anyhow_err)?;
    let bytes = r.bytes().map_err(anyhow_err)?;
    if r.remaining() != 0 {
        return Err(host("unexpected serialized TextAsset trailing fields"));
    }
    Ok(bytes.to_vec())
}

fn source(e: &Engine, ptr: &Value, vm: &mut Runtime, text: &TypeHandle) -> R<(i32, Source)> {
    let wrapper = asset_receiver(e, vm, text, TEXT_CLASS, ptr)?;
    let w = e.world()?;
    let id = w.id(&wrapper)?;
    let Kind::Asset(asset) = &w.obj(id)?.kind else {
        return Err(world::destroyed());
    };
    Ok((
        id,
        asset
            .source
            .ok_or_else(|| host("TextAsset has no serialized source"))?,
    ))
}

pub(super) fn load_text(
    e: &Engine,
    vm: &mut Runtime,
    src: Source,
    text: &TypeHandle,
) -> R<Option<i32>> {
    let Some(id) = loader::load(e, vm, src)? else {
        return Ok(None);
    };
    let (live, origin) = source(e, &Value::NativeInt(id as isize), vm, text)?;
    if origin != src || live != id {
        return Err(host(
            "Resources.Load identity does not match its catalogue entry",
        ));
    }
    Ok(Some(id))
}

fn release(e: &Engine, vm: &mut Runtime, src: Source, id: i32) -> R<()> {
    let is_current = e
        .bundles()?
        .resource_text_owners
        .get(&src)
        .is_some_and(|value| *value == id);
    if !is_current {
        return Err(host(
            "TextAsset is not owned by the current ResourceManager load",
        ));
    }
    let still_owned = e.world()?.objects.get(&id).is_some_and(|o| {
        matches!(&o.kind, Kind::Asset(asset) if o.class == TEXT_CLASS && asset.source == Some(src))
    });
    if still_owned {
        lifecycle::destroy_now(e, vm, id)?;
    }
    let mut loaded = e
        .loaded
        .lock()
        .map_err(|_| host("ResourceManager loaded table"))?;
    if loaded.get(&src) == Some(&id) {
        loaded.remove(&src);
    }
    drop(loaded);
    e.bundles()?.resource_text_owners.remove(&src);
    Ok(())
}

// Called after scene destroy messages, so the scripts see their live
// loaded resources during those callbacks. The old global-file container
// is left intact: this retires only wrappers created by the scoped route.
pub(in crate::native) fn release_for_quit(e: &Engine, vm: &mut Runtime) -> R<()> {
    super::resources_async::retire(e, vm)?;
    let mut entries = e
        .bundles()?
        .resource_text_owners
        .iter()
        .map(|(&src, &id)| (src, id))
        .collect::<Vec<_>>();
    entries.sort_by_key(|(s, _)| (s.file, s.path_id));
    for (src, id) in entries {
        release(e, vm, src, id)?;
    }
    Ok(())
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    if !mounted(e).unwrap_or(false) || !install_owned_handle_marshaller(vm, e) {
        return;
    }
    let (load, unload, get_bytes) = match e.unity_version.as_str() {
        "2023.2.22f1" => (0x0600_1d8e, 0x0600_1d91, 0x0600_203d),
        "6000.0.85f2" => (0x0600_1edc, 0x0600_1edf, 0x0600_21dc),
        "6000.7.0f1" => (0x0600_2176, 0x0600_2179, 0x0600_24dd),
        _ => return,
    };
    let Ok(owner) = vm.find_type(asm, RES) else {
        return;
    };
    let Ok(text) = vm.find_type(asm, TEXT) else {
        return;
    };
    let Ok(a) = vm.assembly(asm) else { return };
    let Ok(load_def) = a.method(load) else { return };
    let [span, ty] = load_def.signature.params.as_slice() else {
        return;
    };
    let (span, ty) = (span.clone(), ty.clone());
    let Some((span_sig, span)) = managed_utf16::parameter(vm, asm, &span) else {
        return;
    };
    if vm.signature_type(asm, &ty, &[], &[]).ok().as_ref() != Some(&vm.builtin("System.Type")) {
        return;
    }
    let slot = |name: &str, t: u32, owner: &TypeHandle, params: &[TypeSig], ret: &TypeSig| {
        vm.assembly(asm)
            .ok()
            .and_then(|a| a.method(t).ok())
            .is_some_and(|m| {
                m.name == name
                    && m.owner == owner.token
                    && m.flags & 7 == 1
                    && matches_call(m, params, ret)
                    && !vm.has_any_binding(
                        if owner.token == text.token { TEXT } else { RES },
                        name,
                        params.len(),
                        true,
                    )
            })
    };
    if !slot("Load_Injected", load, &owner, &[span_sig, ty], &TypeSig::I)
        || !slot(
            "UnloadAsset_Injected",
            unload,
            &owner,
            &[TypeSig::I],
            &TypeSig::Void,
        )
        || !slot(
            "get_bytes_Injected",
            get_bytes,
            &text,
            &[TypeSig::I],
            &TypeSig::SzArray(Box::new(TypeSig::U1)),
        )
    {
        return;
    }
    super::resources_async::install(vm, e, asm, text.clone(), span.clone());
    let engine = e.clone();
    let expected = text.clone();
    vm.bind(
        MethodKey::new(
            RES,
            "Load_Injected",
            &["UnityEngine.Bindings.ManagedSpanWrapper&", "System.Type"],
            true,
        ),
        move |vm, args| {
            let [span_arg, typ] = args else {
                return Err(host("bad exact Resources.Load ABI"));
            };
            let Some(typ) = type_arg(vm, typ)? else {
                return Err(host("Resources.Load requires a RuntimeType"));
            };
            let path = managed_utf16::read(vm, span_arg, &span, 32768)?;
            let Some(path) = path else {
                return Ok(Some(Value::NativeInt(0)));
            };
            let Some(src) = catalogue_source(&engine, &path)? else {
                return Ok(Some(Value::NativeInt(0)));
            };
            if engine.files()?.info(src).map_err(anyhow_err)?.class_id != TEXT_CLASS {
                return Err(host(
                    "modern Resources.Load has not verified this resource class",
                ));
            }
            if !vm.type_assignable(&expected, &typ)? {
                return Ok(Some(Value::NativeInt(0)));
            }
            let Some(id) = load_text(&engine, vm, src, &expected)? else {
                return Ok(Some(Value::NativeInt(0)));
            };
            let handle = engine.world()?.marshal_handle(vm, id)?;
            engine.bundles()?.resource_text_owners.insert(src, id);
            Ok(Some(Value::NativeInt(handle)))
        },
    );
    let engine = e.clone();
    let read_type = text.clone();
    vm.bind(
        MethodKey::new(TEXT, "get_bytes_Injected", &["System.IntPtr"], true),
        move |vm, args| {
            let [ptr] = args else {
                return Err(host("bad exact TextAsset bytes ABI"));
            };
            let (_, src) = source(&engine, ptr, vm, &read_type)?;
            Ok(Some(Value::Object(
                vm.new_byte_array(text_bytes(&engine, src)?)?,
            )))
        },
    );
    let engine = e.clone();
    vm.bind(
        MethodKey::new(RES, "UnloadAsset_Injected", &["System.IntPtr"], true),
        move |vm, args| {
            let [ptr] = args else {
                return Err(host("bad exact Resources.UnloadAsset ABI"));
            };
            if *ptr == Value::NativeInt(0) {
                return Ok(None);
            }
            let (id, src) = source(&engine, ptr, vm, &text)?;
            release(&engine, vm, src, id)?;
            Ok(None)
        },
    );
}

#[cfg(test)]
#[path = "resources_mono_tests.rs"]
mod tests;
