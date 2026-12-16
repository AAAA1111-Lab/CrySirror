// SPDX-License-Identifier: MPL-2.0
//! 2019.4 experimental ray tracing on a device without ray tracing
//! (`SystemInfo.supportsRayTracing` is false here, as on the D3D11 player).
//!
//! - An acceleration structure is created and destroyed as a native
//!   handle (95BE70/95BEC0). Automatic population and `AddInstance` (7CE780)
//!   return before recording anything without device support, so the
//!   structure stays empty: `Build`/`Update` (7D0290/7D9330) do nothing and
//!   `GetSize` (7D4920) is 0.
//! - Shader setters validate their objects and go to a property sheet that
//!   nothing reads back; `Dispatch` (7D3170) returns without device support.
//! - `maxRecursionDepth` is the shader's serialized depth.
use super::{on, props};
use crate::native::{Engine, R, Shared, host, text};
use crysirror_dotnet::clr::{Runtime, Value};

const AS: &str = "UnityEngine.Experimental.Rendering.RayTracingAccelerationStructure";
const SHADER: &str = "UnityEngine.Experimental.Rendering.RayTracingShader";

fn argument_null(name: &str) -> crysirror_dotnet::clr::Error {
    crysirror_dotnet::clr::Error::Managed {
        type_name: "System.ArgumentNullException".into(),
        message: name.into(),
        stack_trace: Vec::new(),
    }
}

/// The live structure behind `this.m_Ptr` (`_unity_self` when null).
fn structure(e: &Engine, vm: &mut Runtime, this: &Value) -> R<isize> {
    let ptr = vm.get_field(this.as_object()?, "m_Ptr")?.as_native_int()?;
    if ptr == 0 {
        return Err(argument_null("_unity_self"));
    }
    if !e.device_settings()?.acceleration_structures.contains(&ptr) {
        return Err(host("destroyed RayTracingAccelerationStructure"));
    }
    Ok(ptr)
}

fn object(e: &Engine, v: &Value, name: &str) -> R<i32> {
    if v.is_null() {
        return Err(argument_null(name));
    }
    e.world()?.id(v)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version != "2019.4.9f1" {
        return;
    }
    on(vm, e, AS, &["Create_Injected"], 1, true, |e, _, _| {
        let mut s = e.device_settings()?;
        s.next_structure = s.next_structure.checked_add(1).ok_or_else(|| host("acceleration structure handles exhausted"))?;
        let ptr = s.next_structure;
        s.acceleration_structures.insert(ptr);
        Ok(Some(Value::NativeInt(ptr)))
    });
    on(vm, e, AS, &["Destroy"], 1, true, |e, vm, a| {
        if !a[0].is_null() {
            let ptr = vm.get_field(a[0].as_object()?, "m_Ptr")?.as_native_int()?;
            e.device_settings()?.acceleration_structures.remove(&ptr);
        }
        Ok(None)
    });
    on(vm, e, AS, &["Build", "Update"], 0, false, |e, vm, a| {
        structure(e, vm, &a[0])?;
        Ok(None)
    });
    on(vm, e, AS, &["GetSize"], 0, false, |e, vm, a| {
        structure(e, vm, &a[0])?;
        Ok(Some(Value::I64(0)))
    });
    on(vm, e, AS, &["AddInstance"], 6, false, |e, vm, a| {
        structure(e, vm, &a[0])?;
        object(e, &a[1], "targetRenderer")?;
        Ok(None)
    });
    on(vm, e, AS, &["UpdateInstanceTransform"], 1, false, |e, vm, a| {
        structure(e, vm, &a[0])?;
        object(e, &a[1], "renderer")?;
        Ok(None)
    });

    on(vm, e, SHADER, &["get_maxRecursionDepth"], 0, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        Ok(Some(Value::F32(props::get_num(e, id, "m_MaxRecursionDepth", 0.)? as f32)))
    });
    for (name, arity) in [
        ("SetFloat", 2),
        ("SetInt", 2),
        ("SetFloatArray", 2),
        ("SetIntArray", 2),
        ("SetVectorArray", 2),
        ("SetMatrixArray", 2),
        ("SetVector_Injected", 2),
        ("SetMatrix_Injected", 2),
        ("SetTextureFromGlobal", 2),
    ] {
        on(vm, e, SHADER, &[name], arity, false, |e, _, a| {
            e.world()?.id(&a[0])?;
            Ok(None)
        });
    }
    for (name, param) in [("SetTexture", "texture"), ("SetBuffer", "buffer"), ("SetAccelerationStructure", "accelerationStrucure")] {
        on(vm, e, SHADER, &[name], 2, false, move |e, vm, a| {
            e.world()?.id(&a[0])?;
            if a[2].is_null() {
                return Err(argument_null(param));
            }
            if name == "SetAccelerationStructure" {
                structure(e, vm, &a[2])?;
            }
            Ok(None)
        });
    }
    on(vm, e, SHADER, &["SetShaderPass"], 1, false, |e, vm, a| {
        e.world()?.id(&a[0])?;
        if !a[1].is_null() {
            text(vm, &a[1])?;
        }
        Ok(None)
    });
    on(vm, e, SHADER, &["Dispatch"], 5, false, |e, _, a| {
        e.world()?.id(&a[0])?;
        Ok(None)
    });
}
