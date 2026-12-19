// SPDX-License-Identifier: MPL-2.0
//! Unity 6 Mono Camera wrappers marshal a live Object.m_CachedPtr as the
//! first argument of a static call. The value is a *guest world id*. Do not
//! accept arbitrary IntPtr methods, replace wrapper IL, or read host memory.
use super::{C, CLASS_CAMERA, Engine, Kind, P, R, Runtime, Shared, Value, host};
use crate::native::world;
use crysirror_dotnet::clr::{
    TypeHandle,
    metadata::{MethodDef, TypeSig},
    runtime::MethodKey,
};

/// The class id, guest type, reverse lookup and cached id must agree. In
/// particular, never truncate an arbitrary native-sized value to a world id.
fn receiver(e: &Engine, vm: &mut Runtime, ty: &TypeHandle, arg: &Value) -> R<Value> {
    let Value::NativeInt(raw) = arg else {
        return Err(host("Camera: expected an IntPtr receiver"));
    };
    if *raw == 0 {
        return Err(world::null_reference());
    }
    let id = i32::try_from(*raw).map_err(|_| world::destroyed())?;
    let value = {
        let w = e.world()?;
        let o = w.obj(id)?;
        if o.class != CLASS_CAMERA || &o.ty != ty || !matches!(o.kind, Kind::Component(_)) {
            return Err(world::destroyed());
        }
        let value = Value::Object(o.wrapper.object());
        if w.try_id(&value) != Some(id) {
            return Err(world::destroyed());
        }
        value
    };
    if vm.runtime_type(&value)? != *ty || vm.get_field(value.as_object()?, "m_CachedPtr")? != *arg {
        return Err(world::destroyed());
    }
    Ok(value)
}

fn matches_call(m: &MethodDef, params: &[TypeSig], ret: &TypeSig) -> bool {
    const STATIC: u16 = 0x10;
    const ABSTRACT_OR_PINVOKE: u16 = 0x0400 | 0x2000;
    const INTERNAL_CALL: u16 = 0x1000;
    let s = &m.signature;
    m.body.is_none()
        && m.flags & (STATIC | ABSTRACT_OR_PINVOKE) == STATIC
        && m.impl_flags == INTERNAL_CALL
        && !s.has_this
        && !s.explicit_this
        && s.generic_arity == 0
        && s.sentinel.is_none()
        && s.calling_convention == 0
        && s.params == params
        && s.return_type == *ret
}

/// Both declarations must be unbound, unique methods with the original
/// shape. MethodKey alone does not encode return type or InternalCall flags.
pub(in crate::native::bind) fn bind_property(
    vm: &mut Runtime,
    e: &Shared,
    prop: &str,
    kind: P,
    getter: impl Fn(&Engine, &mut Runtime, &[Value]) -> R<Option<Value>> + Send + Sync + 'static,
    setter: impl Fn(&Engine, &mut Runtime, &[Value]) -> R<Option<Value>> + Send + Sync + 'static,
) {
    let Some(asm) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine.CoreModule")
        .map(|(i, _)| i)
    else {
        return;
    };
    let Ok(camera) = vm.find_type(asm, C) else {
        return;
    };
    // Closed allowlist: object references, enum and span arguments require
    // separate marshallers. Only typed scalar or explicit struct-ref pairs.
    let (name, sig) = match (prop, kind) {
        (
            "fieldOfView" | "nearClipPlane" | "farClipPlane" | "depth" | "orthographicSize"
            | "stereoSeparation" | "stereoConvergence",
            P::Float(_),
        ) => ("System.Single", TypeSig::R4),
        (
            "orthographic"
            | "allowHDR"
            | "allowMSAA"
            | "allowDynamicResolution"
            | "clearStencilAfterLightingPass"
            | "useOcclusionCulling"
            | "forceIntoRenderTexture"
            | "useJitteredProjectionMatrixForTransparentRendering",
            P::Bool(_),
        ) => ("System.Boolean", TypeSig::Bool),
        ("targetDisplay", P::Int(_)) | ("cullingMask" | "eventMask", P::Mask(_)) => {
            ("System.Int32", TypeSig::I4)
        }
        _ => {
            let ty = match (prop, kind) {
                ("backgroundColor", P::Color(_)) => "UnityEngine.Color",
                ("rect", P::Rect(_)) => "UnityEngine.Rect",
                ("sensorSize" | "lensShift", P::Vec2(_)) => "UnityEngine.Vector2",
                ("transparencySortAxis", P::Vec3(_)) => "UnityEngine.Vector3",
                _ => return,
            };
            let Ok(t) = vm.find_type(asm, ty) else { return };
            (ty, TypeSig::ByRef(Box::new(TypeSig::ValueType(t.token))))
        }
    };
    let byref = matches!(sig, TypeSig::ByRef(_));
    let key = |op: &str| -> Option<MethodKey> {
        let method = format!("{op}_{prop}_Injected");
        let mut params = vec![TypeSig::I];
        let mut names = vec!["System.IntPtr".to_owned()];
        let ret = if byref || op == "set" {
            params.push(sig.clone());
            names.push(if byref {
                format!("{name}&")
            } else {
                name.to_owned()
            });
            TypeSig::Void
        } else {
            sig.clone()
        };
        let m = vm.find_method(asm, C, &method, params.len()).ok()?;
        let def = vm.assembly(asm).ok()?.method(m.token).ok()?;
        if !matches_call(def, &params, &ret) || vm.has_any_binding(C, &method, params.len(), true) {
            return None;
        }
        Some(MethodKey {
            type_name: C.to_owned(),
            name: method,
            parameter_types: names,
            is_static: true,
        })
    };
    let (Some(get), Some(set)) = (key("get"), key("set")) else {
        return;
    };

    let value_type = match &sig {
        TypeSig::ByRef(inner) => match inner.as_ref() {
            TypeSig::ValueType(token) => Some(TypeHandle::new(asm, *token)),
            _ => return,
        },
        _ => None,
    };
    let get_type = value_type.clone();
    let get_camera = camera.clone();
    let engine = e.clone();
    vm.bind(get, move |vm, args| {
        let Some((arg, rest)) = args.split_first() else {
            return Err(world::null_reference());
        };
        let obj = receiver(&engine, vm, &get_camera, arg)?;
        match rest {
            [] if !byref => getter(&engine, vm, &[obj]),
            [v] if valid_reference(vm, v, get_type.as_ref())? => {
                getter(&engine, vm, &[obj, v.clone()])
            }
            _ => Err(host("Camera: mismatched injected getter")),
        }
    });
    let engine = e.clone();
    vm.bind(set, move |vm, args| {
        let [arg, v] = args else {
            return Err(host("Camera: mismatched injected setter"));
        };
        let obj = receiver(&engine, vm, &camera, arg)?;
        let valid = match (&sig, v) {
            (TypeSig::R4, Value::F32(_)) | (TypeSig::I4 | TypeSig::Bool, Value::I32(_)) => true,
            (TypeSig::ByRef(_), _) => valid_reference(vm, v, value_type.as_ref())?,
            _ => false,
        };
        if !valid {
            return Err(host("Camera: wrong injected property type"));
        }
        setter(&engine, vm, &[obj, v.clone()])
    });
}

fn valid_reference(vm: &mut Runtime, v: &Value, expected: Option<&TypeHandle>) -> R<bool> {
    let (Value::ByRef(r), Some(ty)) = (v, expected) else {
        return Ok(false);
    };
    Ok(matches!(vm.read_byref(r)?, Value::Struct(s) if &s.ty == ty))
}

#[test]
fn unity6_camera_rejects_abi_drift() {
    use crysirror_dotnet::clr::metadata::MethodSig;
    let mut m = MethodDef {
        token: 0x0600_0001,
        owner: 0x0200_0001,
        flags: 0x91,
        impl_flags: 0x1000,
        name: "get_fieldOfView_Injected".into(),
        body: None,
        signature: MethodSig {
            has_this: false,
            explicit_this: false,
            generic_arity: 0,
            params: vec![TypeSig::I],
            return_type: TypeSig::R4,
            calling_convention: 0,
            sentinel: None,
        },
    };
    let accepts = |m: &MethodDef| matches_call(m, &[TypeSig::I], &TypeSig::R4);
    assert!(accepts(&m));
    assert!(!matches_call(&m, &[TypeSig::I], &TypeSig::I4));
    assert!(!matches_call(&m, &[TypeSig::I8], &TypeSig::R4));
    m.signature.has_this = true;
    assert!(!accepts(&m));
    m.signature.has_this = false;
    m.impl_flags = 0;
    assert!(!accepts(&m));
    m.impl_flags = 0x1000;
    m.flags |= 0x2000;
    assert!(!accepts(&m));
}
