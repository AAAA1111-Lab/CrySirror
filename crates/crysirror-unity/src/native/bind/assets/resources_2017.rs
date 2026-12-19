// SPDX-License-Identifier: MPL-2.0
//! Local Resources request and TextAsset retirement for three exact early
//! 2017 Win64 Mono players. The retained Unity ID never revives a wrapper.
use super::{
    Engine, Operation, R, Runtime, TypeHandle, Value, host, resource_objects, resources_path,
    type_arg,
};
use crate::native::{lifecycle, world::Kind};

pub(in crate::native) const TEXT_ASSET: i32 = 49;
const REQUEST: &str = "UnityEngine.ResourceRequest";

#[derive(Clone, Copy)]
pub(in crate::native) enum Profile {
    PublicNative,
    ManagedFields,
}

pub(in crate::native) fn profile(e: &Engine, vm: &Runtime) -> Option<Profile> {
    crate::player_objects::win64_mono_scene17(vm, &e.unity_version, e.build_target?)?;
    Some(if e.unity_version == "2017.1.5f1" {
        Profile::PublicNative
    } else {
        Profile::ManagedFields
    })
}

pub(in crate::native) struct Pending {
    path: String,
    ty: Option<TypeHandle>,
}

pub(super) fn load_async(
    e: &Engine,
    vm: &mut Runtime,
    path: &Value,
    ty: &Value,
    profile: Profile,
) -> R<Option<Value>> {
    let pending = Pending {
        path: resources_path(vm, path)?,
        ty: type_arg(vm, ty)?,
    };
    let (wrapper, id) = e.new_operation(
        vm,
        REQUEST,
        Operation {
            local_resources_2017: Some(pending),
            ..Operation::default()
        },
    )?;
    // 2017.1's original native overload initializes both properties.
    // In .2/.3 the original public CIL writes them after the internal call.
    if matches!(profile, Profile::PublicNative) {
        vm.set_field(wrapper, "UnityEngine.ResourceRequest::m_Path", path.clone())?;
        vm.set_field(wrapper, "UnityEngine.ResourceRequest::m_Type", ty.clone())?;
    }
    e.defer_op(id)?;
    Ok(Some(Value::Object(wrapper)))
}

pub(in crate::native) fn finish(e: &Engine, vm: &mut Runtime, id: isize) -> R<()> {
    if let Some(pending) = e.with_op(id, |op| op.local_resources_2017.take())? {
        // Materialize the resource before dispatching completed. Do not root
        // the result in the operation: the original getter performs Load again.
        resource_objects(e, vm, &pending.path, &pending.ty, false)?;
    }
    Ok(())
}

pub(super) fn unload_asset(e: &Engine, vm: &mut Runtime, value: &Value) -> R<()> {
    let (generation, source, instance) = {
        let world = e.world()?;
        let Some(generation) = world.try_id(value) else {
            return Ok(());
        };
        let object = world.obj(generation)?;
        if matches!(object.kind, Kind::GameObject(_)) {
            e.warn("UnloadAsset can only be used on assets;");
        }
        let Kind::Asset(asset) = &object.kind else {
            return Ok(());
        };
        let Some(source) = asset.source.filter(|_| object.class == TEXT_ASSET) else {
            return Ok(());
        };
        (generation, source, world.instance_id(generation)?)
    };
    let is_local = {
        let bundles = e.bundles()?;
        let files = e.files()?;
        bundles.resource_file.is_some_and(|origin| {
            files
                .files
                .get(source.file)
                .is_some_and(|file| file.bundle.is_none())
                && bundles
                    .resources
                    .iter()
                    .any(|(_, ptr)| files.references_loaded(origin, *ptr, source))
        })
    };
    if !is_local {
        return Ok(());
    }

    lifecycle::destroy_now(e, vm, generation)?;
    e.world()?.retain_resource_instance_id(source, instance);
    let mut loaded = e.loaded.lock().map_err(|_| host("loaded lock"))?;
    if loaded.get(&source) == Some(&generation) {
        loaded.remove(&source);
    }
    Ok(())
}
