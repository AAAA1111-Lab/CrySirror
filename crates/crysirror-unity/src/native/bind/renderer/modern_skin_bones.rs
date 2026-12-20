// SPDX-License-Identifier: MPL-2.0
//! Renderer-owned ordered bones using live Unity Transform wrappers.
use super::{CLASS_SKINNED_MESH_RENDERER, Shared, instance_ref, props, world};
use crate::PPtr;
use crate::managed::Value as Field;
use crate::native::{Engine, R, bind::props::mono6, host, loader};
use crysirror_dotnet::clr::{Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.SkinnedMeshRenderer";
const TRANSFORM: &str = "UnityEngine.Transform";
const GET: &str = "get_bones_Injected";
const SET: &str = "set_bones_Injected";

pub(super) fn bone_id(e: &Engine, vm: &mut Runtime, bone: &Value, transform: &TypeHandle) -> R<Option<i32>> {
    if bone.is_null() {
        return Ok(None);
    }
    let ty = vm.runtime_type(bone)?;
    if &ty != transform && !e.derives(vm, &ty, TRANSFORM)? {
        return Err(host("SkinnedMeshRenderer requires owned Transform bones"));
    }
    let w = e.world()?;
    let id = w.id(bone)?;
    w.tr(id)?;
    if vm.get_field(bone.as_object()?, "m_CachedPtr")? != Value::NativeInt(id as isize) {
        return Err(world::destroyed());
    }
    Ok(Some(id))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(renderer), Ok(t)) = (vm.find_type(asm, OWNER), vm.find_type(asm, TRANSFORM)) else {
        return;
    };
    let Ok(array_ty) = vm.sz_array_type(&t) else {
        return;
    };
    let sig_array = TypeSig::SzArray(Box::new(TypeSig::Class(t.token)));
    let assign = [TypeSig::I, sig_array.clone()];
    for setter in [false, true] {
        let (name, ty, keys, ret): (_, &[TypeSig], &[&str], _) = if setter {
            (
                SET,
                &assign,
                &["System.IntPtr", "UnityEngine.Transform[]"],
                TypeSig::Void,
            )
        } else {
            (GET, &[TypeSig::I], &["System.IntPtr"], sig_array.clone())
        };
        if !vm
            .find_method(asm, OWNER, name, ty.len())
            .and_then(|h| vm.assembly(asm)?.method(h.token))
            .is_ok_and(|def| mono6::matches_call(def, ty, &ret))
            || vm.has_any_binding(OWNER, name, ty.len(), true)
        {
            continue;
        }
        let (e, renderer, t, array_ty) = (e.clone(), renderer.clone(), t.clone(), array_ty.clone());
        vm.bind(MethodKey::new(OWNER, name, keys, true), move |vm, a| {
            let [raw, args @ ..] = a else {
                return Err(host("missing renderer bones receiver"));
            };
            let r = mono6::component_receiver(&e, vm, &renderer, CLASS_SKINNED_MESH_RENDERER, raw)?;
            let id = e.world()?.id(&r)?;
            match (setter, args) {
                (true, [array]) => {
                    let rows = if array.is_null() {
                        Vec::new()
                    } else {
                        if vm.runtime_type(array)? != array_ty {
                            return Err(host("unexpected SkinnedMeshRenderer Transform array"));
                        }
                        let items = vm.array_values(array)?;
                        if items.len() > crate::MAX_OBJECTS {
                            return Err(host("renderer bones exceed object budget"));
                        }
                        items
                            .iter()
                            .map(|bone| {
                                Ok(bone_id(&e, vm, bone, &t)?
                                    .map_or(Field::PPtr(PPtr::default()), instance_ref))
                            })
                            .collect::<R<Vec<_>>>()?
                    };
                    props::update_fields(&e, id, |f| {
                        props::set_field(f, "m_Bones", Field::Array(rows))
                    })?;
                    Ok(None)
                }
                (false, []) => {
                    let (fields, file) = props::component_fields(&e, id)?;
                    let rows = fields.array("m_Bones").unwrap_or_default();
                    let mut result = Vec::with_capacity(rows.len());
                    for bone in rows {
                        let Field::PPtr(p) = bone else {
                            return Err(host("wrong serialized renderer bone reference"));
                        };
                        let v = if p.is_null() {
                            Value::Null
                        } else if p.file_id == props::INSTANCE_FILE {
                            e.world()?.wrapper_opt(i32::try_from(p.path_id).ok())
                        } else if let Some(f) = file {
                            loader::load_pptr(&e, vm, f, *p)?
                        } else {
                            return Err(host("serialized renderer bone lacks source file"));
                        };
                        bone_id(&e, vm, &v, &t)?;
                        result.push(v);
                    }
                    Ok(Some(Value::Object(vm.new_array(t.clone(), result)?)))
                }
                _ => Err(host("unexpected SkinnedMeshRenderer bones ABI")),
            }
        });
    }
}

#[cfg(test)]
#[path = "modern_skin_bones_tests.rs"]
mod tests;
