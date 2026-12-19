// SPDX-License-Identifier: MPL-2.0
//! Standalone Linux Mono Camera frustum output. The source array remains
//! guest-owned; the native capsule only identifies its live pin.
use super::{C, CLASS_CAMERA, view};
use crate::native::{
    R, Shared,
    bind::{
        extras::get_field,
        managed_utf16::typed_referenced_value,
        props::mono6::{component_receiver, matches_call, valid_reference, verified_linux_core},
    },
    host,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::ManagedByRef,
};
use glam::{Mat4, Vec3, Vec4};

const CALL: &str = "CalculateFrustumCornersInternal_Injected";
const EYE: &str = "UnityEngine.Camera+MonoOrStereoscopicEye";
const RECT: &str = "UnityEngine.Rect";
const VECTOR: &str = "UnityEngine.Vector3";

fn corners(projection: Mat4, bounds: [f32; 4], distance: f32) -> R<[Vec3; 4]> {
    let determinant = projection.determinant();
    if !determinant.is_finite() || determinant == 0.0 {
        return Err(host(
            "frustum query requires an invertible Camera projection",
        ));
    }
    let inverse = projection.inverse();
    let [x, y, w, h] = bounds;
    let min_x = 2.0 * x - 1.0;
    let min_y = 2.0 * y - 1.0;
    let max_x = min_x + 2.0 * w;
    let max_y = min_y + 2.0 * h;
    // All verified generations unproject z=.95 and then divide by
    // forward view depth. This is not unprojection at the requested
    // device-space depth, even with an orthographic projection.
    Ok([
        (min_x, min_y),
        (min_x, max_y),
        (max_x, max_y),
        (max_x, min_y),
    ]
    .map(|(x, y)| {
        let h = inverse * Vec4::new(x, y, 0.95, 1.0);
        let p = if h.w.abs() > 1.0e-7 {
            h.truncate() * h.w.recip()
        } else {
            Vec3::ZERO
        };
        let p = Vec3::new(p.x, p.y, -p.z);
        p * (distance / p.z)
    }))
}

#[derive(Clone, Copy)]
enum Capsule {
    Span,
    Array,
    OwnedCapsule,
}

impl Capsule {
    fn for_version(version: &str) -> Self {
        match version {
            "2023.1.22f1" => Self::Span,
            "6000.5.11f1" | "6000.6.12f1" | "6000.7.0f1" => Self::OwnedCapsule,
            _ => Self::Array,
        }
    }

    fn type_name(self) -> &'static str {
        match self {
            Self::Span => "UnityEngine.Bindings.ManagedSpanWrapper",
            Self::Array | Self::OwnedCapsule => "UnityEngine.Bindings.BlittableArrayWrapper",
        }
    }

    fn read(self, vm: &Runtime, arg: &Value, expected: &TypeHandle) -> R<(usize, usize)> {
        let arg = typed_referenced_value(vm, arg, expected)?;
        let (arg, pointer, units) = match self {
            Self::Span => (arg, "begin", "length"),
            Self::Array => {
                if get_field(vm, &arg, "updateFlags")?.as_i32()? != 0 {
                    return Err(host("frustum output did not originate as a pinned array"));
                }
                (arg, "data", "size")
            }
            Self::OwnedCapsule => {
                let inner = get_field(vm, &arg, "arrayWrapper")?;
                let pinned = get_field(vm, &inner, "dataOwner")?.as_i32()? == 0;
                if !pinned || get_field(vm, &inner, "capacity")? != get_field(vm, &inner, "size")? {
                    return Err(host(
                        "frustum output requires an unmodified pinned-data capsule",
                    ));
                }
                (inner, "data", "size")
            }
        };
        let address = get_field(vm, &arg, pointer)?.as_native_int()? as usize;
        let length = get_field(vm, &arg, units)?.as_i32()?;
        if address == 0 || length < 4 {
            return Err(host("frustum output requires at least four pinned vectors"));
        }
        Ok((address, length as usize))
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(ty), Ok(rect), Ok(eye), Ok(vector), Ok(method)) = (
        vm.find_type(asm, C),
        vm.find_type(asm, RECT),
        vm.find_type(asm, EYE),
        vm.find_type(asm, VECTOR),
        vm.find_method(asm, C, CALL, 5),
    ) else {
        return;
    };
    let Ok(def) = vm
        .assembly(asm)
        .and_then(|a| a.method(method.token))
        .cloned()
    else {
        return;
    };
    let Some(capsule @ TypeSig::ByRef(inner)) = def.signature.params.last() else {
        return;
    };
    let Ok(layout) = vm.signature_type(asm, inner, &[], &[]) else {
        return;
    };
    let mode = Capsule::for_version(&e.unity_version);
    if vm.type_name(&layout).ok().as_deref() != Some(mode.type_name()) {
        return;
    }
    let Ok(eye_name) = vm.type_name(&eye) else {
        return;
    };
    let params = [
        TypeSig::I,
        TypeSig::ByRef(Box::new(TypeSig::ValueType(rect.token))),
        TypeSig::R4,
        TypeSig::ValueType(eye.token),
        capsule.clone(),
    ];
    if !matches_call(&def, &params, &TypeSig::Void) || vm.has_any_binding(C, CALL, 5, true) {
        return;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(
            C,
            CALL,
            &[
                "System.IntPtr",
                "UnityEngine.Rect&",
                "System.Single",
                &eye_name,
                &format!("{}&", mode.type_name()),
            ],
            true,
        ),
        move |vm, args| {
            let [raw, bounds, Value::F32(distance), Value::I32(eye), output] = args else {
                return Err(host("unexpected Camera frustum ABI"));
            };
            if *eye != 2 {
                return Err(host("stereoscopic Camera frustum is unverified"));
            }
            let camera = component_receiver(&e, vm, &ty, CLASS_CAMERA, raw)?;
            if !valid_reference(vm, bounds, Some(&rect))? {
                return Err(host("frustum query requires a typed viewport rectangle"));
            }
            let (address, length) = mode.read(vm, output, &layout)?;
            let array = vm.resolve_pinned_vector(address, &vector, length, 12)?;
            let id = e.world()?.id(&camera)?;
            let viewport = e.layouts.rect(vm, bounds)?;
            let points = corners(view(&e, id)?.projection, viewport, *distance)?;
            // Construct all four exact values before changing the first element.
            let values = points
                .into_iter()
                .map(|p| e.layouts.make(vm, VECTOR, &p.to_array()))
                .collect::<R<Vec<_>>>()?;
            for (index, value) in values.into_iter().enumerate() {
                vm.write_byref(&ManagedByRef::ArrayElement { array, index }, value)?;
            }
            Ok(None)
        },
    );
}

#[cfg(test)]
#[path = "modern_frustum_tests.rs"]
mod tests;
