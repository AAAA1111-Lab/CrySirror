// SPDX-License-Identifier: MPL-2.0
//! Type-preserving root bone references consumed by skinned draw extraction.
use super::{
    CLASS_SKINNED_MESH_RENDERER, Shared, host, modern_skin_bones::bone_id, props, world,
};
use crate::native::bind::props::mono6;
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const OWNER: &str = "UnityEngine.SkinnedMeshRenderer";
const TRANSFORM: &str = "UnityEngine.Transform";
const GET: &str = "get_rootBone_Injected";
const SET: &str = "set_rootBone_Injected";

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((a, _)) = vm.assemblies().find(|(_, m)| {
        m.name == "UnityEngine.CoreModule" && mono6::verified_linux_core(e, m.module_version_id)
    }) else {
        return;
    };
    let (Ok(r), Ok(t)) = (vm.find_type(a, OWNER), vm.find_type(a, TRANSFORM)) else {
        return;
    };
    let direct = e.unity_version == "2023.1.22f1";
    let expected = if direct {
        TypeSig::Class(t.token)
    } else {
        TypeSig::I
    };
    let valid = |vm: &Runtime, name, params: &[TypeSig], out: &TypeSig| {
        vm.find_method(a, OWNER, name, params.len())
            .and_then(|m| vm.assembly(a)?.method(m.token))
            .is_ok_and(|d| d.owner == r.token && mono6::matches_call(d, params, out))
            && !vm.has_any_binding(OWNER, name, params.len(), true)
    };
    if !valid(vm, GET, &[TypeSig::I], &expected)
        || !valid(vm, SET, &[TypeSig::I, TypeSig::I], &TypeSig::Void)
        || (!direct && !mono6::install_owned_handle_marshaller(vm, e))
    {
        return;
    }

    let (engine, renderer, transform) = (e.clone(), r.clone(), t.clone());
    vm.bind(
        MethodKey::new(OWNER, GET, &["System.IntPtr"], true),
        move |vm, a| {
            let [raw] = a else {
                return Err(host("unexpected rootBone getter arguments"));
            };
            let r = mono6::component_receiver(&engine, vm, &renderer, CLASS_SKINNED_MESH_RENDERER, raw)?;
            let id = engine.world()?.id(&r)?;
            let root = props::get_object(&engine, vm, id, "m_RootBone")?;
            let root_id = bone_id(&engine, vm, &root, &transform)?;
            Ok(Some(if direct {
                root
            } else {
                let h = if let Some(id) = root_id {
                    engine.world()?.marshal_handle(vm, id)?
                } else {
                    0
                };
                Value::NativeInt(h)
            }))
        },
    );
    let (engine, renderer, transform) = (e.clone(), r, t);
    vm.bind(
        MethodKey::new(OWNER, SET, &["System.IntPtr", "System.IntPtr"], true),
        move |vm, a| {
            let [raw, Value::NativeInt(ptr)] = a else {
                return Err(host("unexpected rootBone setter arguments"));
            };
            let r = mono6::component_receiver(&engine, vm, &renderer, CLASS_SKINNED_MESH_RENDERER, raw)?;
            let id = engine.world()?.id(&r)?;
            let root = if *ptr == 0 {
                Value::Null
            } else {
                let target = i32::try_from(*ptr).map_err(|_| world::destroyed())?;
                let wrapper = engine.world()?.wrapper(target)?;
                if bone_id(&engine, vm, &wrapper, &transform)? != Some(target) {
                    return Err(world::destroyed());
                }
                wrapper
            };
            props::set_object(&engine, id, "m_RootBone", &root)?;
            Ok(None)
        },
    );
}
