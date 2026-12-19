// SPDX-License-Identifier: MPL-2.0
//! Exact 5.5.6f1 Win64 Material texture identity, not texture data or rendering.
use super::{
    CLASS_MATERIAL, Engine, R, Runtime, Shared, Value, declared_property, host,
    legacy_texture_uv55::default_texenv, material, update_material,
};
use crysirror_dotnet::clr::{TypeHandle, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.Material";
const TEXTURE: &str = "UnityEngine.Texture";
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
    let mat = vm.find_type(asm, OWNER).ok()?;
    let texture = vm.find_type(asm, TEXTURE).ok()?;
    for (token, method, args, ret) in [
        (
            0x06000c9d,
            "SetTexture",
            vec![TypeSig::I4, TypeSig::Class(texture.token)],
            TypeSig::Void,
        ),
        (
            0x06000c9f,
            "GetTexture",
            vec![TypeSig::I4],
            TypeSig::Class(texture.token),
        ),
    ] {
        let m = module.method(token).ok()?;
        let sig = &m.signature;
        if m.owner != mat.token
            || m.name != method
            || m.body.is_some()
            || m.flags & (0x10 | 0x400 | 0x2000) != 0
            || m.impl_flags != 0x1000
            || !sig.has_this
            || sig.explicit_this
            || sig.generic_arity != 0
            || sig.calling_convention != 0
            || sig.sentinel.is_some()
            || sig.params != args
            || sig.return_type != ret
        {
            return None;
        }
    }
    Some(texture)
}

fn material_id(e: &Engine, this: &Value) -> R<i32> {
    let w = e.world()?;
    let id = w.id(this)?;
    if w.obj(id)?.class != CLASS_MATERIAL {
        return Err(host("Material texture binding requires a live Material"));
    }
    Ok(id)
}

fn property_name(e: &Engine, id: &Value) -> R<Option<String>> {
    let gid = id.as_i32()?;
    // An int without a local Shader property registration is not the empty
    // string. The original name lookup stops at the first NUL.
    Ok(e.gfx()?
        .registered_property_name(gid)
        .map(|name| name.split('\0').next().unwrap_or_default().to_owned()))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(texture) = verified(vm, e) else {
        return;
    };
    let get_owner = e.clone();
    let get_texture_ty = texture.clone();
    vm.bind(
        MethodKey::new(OWNER, "GetTexture", &["System.Int32"], false),
        move |vm, a| {
            let [receiver, property] = a else {
                return Err(host("Material.GetTexture .555 arguments"));
            };
            let id = material_id(&get_owner, receiver)?;
            let Some(name) = property_name(&get_owner, property)? else {
                return Ok(Some(Value::Null));
            };
            // RVA 249af0 uses the original saved texture table only. Entries
            // visible to HasProperty/UV but not in that table have no returned
            // texture wrapper through this getter.
            let data = material(&get_owner, vm, id)?;
            let w = get_owner.world()?;
            let Some(texture) = data
                .textures
                .get(&name)
                .and_then(|t| t.texture)
                .and_then(|t| w.objects.get(&t))
            else {
                return Ok(Some(Value::Null));
            };
            if vm.type_assignable(&texture.ty, &get_texture_ty)? {
                Ok(Some(Value::Object(texture.wrapper.object())))
            } else {
                Err(host("saved Material texture slot is not a live Texture"))
            }
        },
    );
    let set_owner = e.clone();
    vm.bind(
        MethodKey::new(OWNER, "SetTexture", &["System.Int32", TEXTURE], false),
        move |vm, a| {
            let [receiver, property, source] = a else {
                return Err(host("Material.SetTexture .555 arguments"));
            };
            let id = material_id(&set_owner, receiver)?;
            let name = property_name(&set_owner, property)?.ok_or_else(|| {
                host("Material.SetTexture requires a registered Shader property ID")
            })?;
            let reference = if source.is_null() {
                None
            } else {
                let ty = vm.runtime_type(source)?;
                if !vm.type_assignable(&ty, &texture)? {
                    return Err(host("Material.SetTexture requires a Texture"));
                }
                // The original wrapper maps a retired Texture to null. Resolve
                // only a managed wrapper in this world, not a host/device pointer.
                let w = set_owner.world()?;
                w.try_id(source)
            };
            let data = material(&set_owner, vm, id)?;
            let saved = data.textures.contains_key(&name)
                || matches!(declared_property(&set_owner, &data, &name)?, Some((4, _)));
            drop(data);
            update_material(&set_owner, vm, id, |data| {
                if saved {
                    data.textures
                        .entry(name)
                        .or_insert_with(default_texenv)
                        .texture = reference;
                } else {
                    // The temporary entry shares its scale and offset with the
                    // exact old UV calls. Neither operation clears the other.
                    let extra = data
                        .legacy_material55_transient
                        .get_or_insert_with(Default::default);
                    extra
                        .named_texenv
                        .entry(name)
                        .or_insert_with(default_texenv)
                        .texture = reference;
                }
            })?;
            Ok(None)
        },
    );
}

#[cfg(test)]
#[path = "legacy_texture55_tests.rs"]
mod tests;
