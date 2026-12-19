// SPDX-License-Identifier: MPL-2.0
//! The original active Camera inventory is ordered by depth within
//! two independent lists: cameras targeting the display first, then
//! cameras with a live RenderTexture target.
use super::{C, cameras, props};
use crate::native::{
    Engine, R, Shared,
    bind::{
        props::mono6::{matches_call, verified_linux_core},
        rendertexture::CLASS_RENDER_TEXTURE,
    },
    host,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::ObjectData,
};

fn active_wrappers(e: &Engine, vm: &mut Runtime) -> R<Vec<Value>> {
    let mut screen = Vec::new();
    let mut textures = Vec::new();
    for id in cameras(e)? {
        let target = props::object_id(e, vm, id, "m_TargetTexture")?;
        let w = e.world()?;
        let destination =
            if target.is_some_and(|t| w.obj(t).is_ok_and(|o| o.class == CLASS_RENDER_TEXTURE)) {
                &mut textures
            } else {
                &mut screen
            };
        destination.push(w.wrapper(id)?);
    }
    screen.extend(textures);
    Ok(screen)
}

fn write_cameras(
    e: &Engine,
    vm: &mut Runtime,
    element: &TypeHandle,
    arg: &Value,
) -> R<Option<Value>> {
    let destination = arg.as_object()?;
    let len = match vm.heap.get(destination)? {
        ObjectData::Array {
            element_type,
            lengths,
            lower_bounds,
            elements,
        } if element_type == element
            && lengths.as_slice() == [elements.len()]
            && lower_bounds.as_slice() == [0] =>
        {
            elements.len()
        }
        _ => {
            return Err(host(
                "camera enumeration requires an exact zero-based Camera array",
            ));
        }
    };
    let cameras = active_wrappers(e, vm)?;
    if len < cameras.len() {
        // The original public GetAllCameras CIL itself rejects short arrays.
        return Err(host(
            "camera enumeration destination is shorter than the active camera list",
        ));
    }
    let ObjectData::Array { elements, .. } = vm.heap.get_mut(destination)? else {
        return Err(host("camera enumeration target is no longer an array"));
    };
    elements.write_range(0, &cameras)?;
    elements.fill(cameras.len(), len - cameras.len(), &Value::Null)?;
    Ok(Some(Value::I32(
        i32::try_from(cameras.len()).map_err(|_| host("camera count overflow"))?,
    )))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let Ok(camera) = vm.find_type(asm, C) else {
        return;
    };
    let name = if e.unity_version == "2023.1.22f1" {
        "GetAllCamerasImpl"
    } else {
        "GetAllCamerasImpl_Injected"
    };
    let Ok(call) = vm.find_method(asm, C, name, 1) else {
        return;
    };
    let Ok(def) = vm.assembly(asm).and_then(|a| a.method(call.token)) else {
        return;
    };
    let arg = TypeSig::SzArray(Box::new(TypeSig::Class(camera.token)));
    if !matches_call(def, &[arg], &TypeSig::I4) {
        return;
    }
    let e = e.clone();
    // Upgrade the one legacy named binding as well as the new static
    // MethodDefs. Do not override any of the public managed wrappers.
    vm.bind(
        MethodKey::new(C, name, &["UnityEngine.Camera[]"], true),
        move |vm, args| {
            let [arg] = args else {
                return Err(host("wrong camera-list ABI"));
            };
            write_cameras(&e, vm, &camera, arg)
        },
    );
}

#[cfg(test)]
#[path = "modern_registry_tests.rs"]
mod tests;
