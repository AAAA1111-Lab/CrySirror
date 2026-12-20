// SPDX-License-Identifier: MPL-2.0
//! Modern Mono public material/render-queue routes over existing engine state.
use super::super::{CLASS_MATERIAL, CLASS_SHADER, material, shader_info, update_material};
use super::{CORE, MATERIAL, SHADER, register};
use crate::native::{Shared, bind::props::mono6, host};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig};

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm
        .assemblies()
        .find(|(_, a)| a.name == CORE && mono6::verified_linux_core(e, a.module_version_id))
    else {
        return;
    };
    let (Ok(material_ty), Ok(shader_ty)) = (vm.find_type(asm, MATERIAL), vm.find_type(asm, SHADER))
    else {
        return;
    };

    for (name, raw_queue) in [
        ("get_renderQueue_Injected", false),
        ("get_rawRenderQueue_Injected", true),
    ] {
        let owner = material_ty.clone();
        register(
            vm,
            e,
            asm,
            MATERIAL,
            name,
            &["System.IntPtr"],
            &[TypeSig::I],
            &TypeSig::I4,
            move |e, vm, args| {
                let [raw] = args else {
                    return Err(host("unexpected Material.renderQueue getter ABI"));
                };
                let object = mono6::asset_receiver(e, vm, &owner, CLASS_MATERIAL, raw)?;
                let id = e.world()?.id(&object)?;
                let data = material(e, vm, id)?;
                let actual = if raw_queue || data.render_queue >= 0 {
                    data.render_queue
                } else if let Some(shader) = data.shader {
                    shader_info(e, shader)?.queue()
                } else {
                    2000 // Existing engine fallback when no shader is assigned.
                };
                Ok(Some(Value::I32(actual)))
            },
        );
    }

    let owner = material_ty.clone();
    register(
        vm,
        e,
        asm,
        MATERIAL,
        "set_renderQueue_Injected",
        &["System.IntPtr", "System.Int32"],
        &[TypeSig::I, TypeSig::I4],
        &TypeSig::Void,
        move |e, vm, args| {
            let [raw, Value::I32(queue)] = args else {
                return Err(host("unexpected Material.renderQueue setter ABI"));
            };
            if !(-1..=5000).contains(queue) {
                return Err(host("unsupported Unity render queue outside -1 or 0–5000"));
            }
            let object = mono6::asset_receiver(e, vm, &owner, CLASS_MATERIAL, raw)?;
            let id = e.world()?.id(&object)?;
            update_material(e, vm, id, |m| m.render_queue = *queue)?;
            Ok(None)
        },
    );

    let owner = shader_ty.clone();
    register(
        vm,
        e,
        asm,
        SHADER,
        "get_renderQueue_Injected",
        &["System.IntPtr"],
        &[TypeSig::I],
        &TypeSig::I4,
        move |e, vm, args| {
            let [raw] = args else {
                return Err(host("unexpected Shader.renderQueue ABI"));
            };
            let object = mono6::asset_receiver(e, vm, &owner, CLASS_SHADER, raw)?;
            let id = e.world()?.id(&object)?;
            Ok(Some(Value::I32(shader_info(e, id)?.queue())))
        },
    );
    let owner = material_ty.clone();
    let input = shader_ty.clone();
    register(
        vm,
        e,
        asm,
        MATERIAL,
        "set_shader_Injected",
        &["System.IntPtr", "System.IntPtr"],
        &[TypeSig::I, TypeSig::I],
        &TypeSig::Void,
        move |e, vm, args| {
            let [raw, target] = args else {
                return Err(host("unexpected Material.shader setter ABI"));
            };
            let this = mono6::asset_receiver(e, vm, &owner, CLASS_MATERIAL, raw)?;
            let id = e.world()?.id(&this)?;
            let shader = if matches!(target, Value::NativeInt(0)) {
                None
            } else {
                let asset = mono6::asset_receiver(e, vm, &input, CLASS_SHADER, target)?;
                Some(e.world()?.id(&asset)?)
            };
            update_material(e, vm, id, |m| {
                if m.shader != shader {
                    m.shader = shader;
                    m.render_queue = -1;
                }
            })?;
            Ok(None)
        },
    );

    // Only 2023.1 returns the managed Shader directly. Newer releases
    // return a lifetime-owned GCHandle; a raw engine ID is not that handle.
    if e.unity_version == "2023.1.22f1" {
        register(
            vm,
            e,
            asm,
            MATERIAL,
            "get_shader_Injected",
            &["System.IntPtr"],
            &[TypeSig::I],
            &TypeSig::Class(shader_ty.token),
            move |e, vm, args| {
                let [raw] = args else {
                    return Err(host("unexpected Material.shader getter ABI"));
                };
                let object = mono6::asset_receiver(e, vm, &material_ty, CLASS_MATERIAL, raw)?;
                let id = e.world()?.id(&object)?;
                let data = material(e, vm, id)?;
                Ok(Some(e.world()?.wrapper_opt(data.shader)))
            },
        );
    }
}
