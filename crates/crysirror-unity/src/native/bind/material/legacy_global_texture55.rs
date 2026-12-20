// SPDX-License-Identifier: MPL-2.0
//! Win64 5.5.6f1 global texture references, without texture access or sampling.
use super::{Engine, R, Runtime, Shared, Value, host};
use crate::native::bind::props::mono6::matches_call;
use crysirror_dotnet::clr::{TypeHandle, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.Shader";
const TEXTURE: &str = "UnityEngine.Texture";
const SET: u32 = 0x06000c4d;
const GET: u32 = 0x06000c70;
const WIN64_MVID: [u8; 16] = [
    0xd2, 0xa1, 0x61, 0x50, 0xff, 0x0e, 0xa6, 0x40, 0xbe, 0x16, 0xa6, 0xc1, 0x75, 0x23, 0xd8, 0x09,
];

fn verified(vm: &Runtime, e: &Engine) -> Option<TypeHandle> {
    if e.unity_version != "5.5.6f1" || e.build_target != Some(19) {
        return None;
    }
    let (asm, module) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine" && a.module_version_id == WIN64_MVID)?;
    let shader = vm.find_type(asm, OWNER).ok()?;
    let texture = vm.find_type(asm, TEXTURE).ok()?;
    let tex = TypeSig::Class(texture.token);
    let set = module.method(SET).ok()?;
    let get = module.method(GET).ok()?;
    (set.owner == shader.token
        && set.name == "SetGlobalTexture"
        && matches_call(set, &[TypeSig::I4, tex.clone()], &TypeSig::Void)
        && get.owner == shader.token
        && get.name == "GetGlobalTexture"
        && matches_call(get, &[TypeSig::I4], &tex))
    .then_some(texture)
}

fn property_name(e: &Engine, id: &Value) -> R<Option<String>> {
    let id = id.as_i32()?;
    // The original string wrapper uses the prefix before the first NUL.
    // An unregistered Int32 key must not alias the legitimate empty name.
    Ok(e.gfx()?
        .registered_property_name(id)
        .map(|s| s.split_once('\0').map_or(s, |(name, _)| name).to_owned()))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(texture) = verified(vm, e) else {
        return;
    };
    let get_owner = e.clone();
    let get_tex = texture.clone();
    vm.bind(
        MethodKey::new(OWNER, "GetGlobalTexture", &["System.Int32"], true),
        move |vm, a| {
            let [key] = a else {
                return Err(host("Shader.GetGlobalTexture .555 arguments"));
            };
            let Some(name) = property_name(&get_owner, key)? else {
                return Ok(Some(Value::Null));
            };
            let id = get_owner.gfx()?.global_textures.get(&name).copied();
            let world = get_owner.world()?;
            let Some(object) = id.and_then(|id| world.objects.get(&id)) else {
                return Ok(Some(Value::Null));
            };
            if !vm.type_assignable(&object.ty, &get_tex)? {
                return Err(host("global shader texture slot is not a live Texture"));
            }
            Ok(Some(Value::Object(object.wrapper.object())))
        },
    );
    let set_owner = e.clone();
    vm.bind(
        MethodKey::new(OWNER, "SetGlobalTexture", &["System.Int32", TEXTURE], true),
        move |vm, a| {
            let [key, source] = a else {
                return Err(host("Shader.SetGlobalTexture .555 arguments"));
            };
            let name = property_name(&set_owner, key)?.ok_or_else(|| {
                host("Shader.SetGlobalTexture requires a registered Shader property ID")
            })?;
            let id = if source.is_null() {
                None
            } else {
                let ty = vm.runtime_type(source)?;
                if !vm.type_assignable(&ty, &texture)? {
                    return Err(host("Shader.SetGlobalTexture requires a Texture"));
                }
                let world = set_owner.world()?;
                // A detached Texture wrapper has no native object. Record
                // only a live world-owned identity, never a managed address.
                world
                    .try_id(source)
                    .filter(|id| world.objects.contains_key(id))
            };
            let mut g = set_owner.gfx()?;
            if let Some(id) = id {
                g.global_textures.insert(name, id);
            } else {
                g.global_textures.remove(&name);
            }
            Ok(None)
        },
    );
}

#[cfg(test)]
#[path = "legacy_global_texture55_tests.rs"]
mod tests;
