// SPDX-License-Identifier: MPL-2.0
//! Original standalone Mono oblique clip query. Repeated queries use the
//! base camera projection, not a stacked modification of an already tilted
//! clipping row. Calculating a matrix never updates the Camera.
use super::{C, CLASS_CAMERA, modern_lens, modern_surface, oblique_from_corner, props, view};
use crate::native::{
    Engine, R, Shared,
    bind::props::mono6::{component_receiver, matches_call, valid_reference, verified_linux_core},
    host,
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};
use glam::{Mat4, Vec2, Vec4};

fn signed_component(value: f32) -> f32 {
    (i32::from(value > 0.0) - i32::from(value < 0.0)) as f32
}

fn base_projection(e: &Engine, id: i32) -> R<Mat4> {
    let current = view(e, id)?.projection;
    if current.x_axis.z == 0.0 && current.y_axis.z == 0.0 {
        return Ok(current);
    }
    let near = props::get_num(e, id, "near clip plane", 0.3)? as f32;
    let far = props::get_num(e, id, "far clip plane", 1000.0)? as f32;
    let aspect = modern_surface::effective_aspect(e, id)?;
    if props::get_num(e, id, "orthographic", 0.0)? != 0.0 {
        let s = props::get_num(e, id, "orthographic size", 5.0)? as f32;
        Ok(Mat4::orthographic_rh_gl(
            -s * aspect,
            s * aspect,
            -s,
            s,
            near,
            far,
        ))
    } else {
        let fov = props::with_fields(e, id, |f, _| modern_lens::projection_fov(f, aspect))?;
        Ok(Mat4::perspective_rh_gl(fov.to_radians(), aspect, near, far))
    }
}

fn calculated(e: &Engine, id: i32, plane: Vec4) -> R<Mat4> {
    oblique_from_corner(
        base_projection(e, id)?,
        plane,
        Vec2::new(signed_component(plane.x), signed_component(plane.y)),
    )
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, module)) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine.CoreModule")
    else {
        return;
    };
    if !verified_linux_core(e, module.module_version_id)
        || !e.gfx().is_ok_and(|gfx| gfx.cameras.exact_physical_lens)
    {
        return;
    }
    let (Ok(ty), Ok(plane), Ok(out)) = (
        vm.find_type(asm, C),
        vm.find_type(asm, "UnityEngine.Vector4"),
        vm.find_type(asm, "UnityEngine.Matrix4x4"),
    ) else {
        return;
    };
    let key = "CalculateObliqueMatrix_Injected";
    let Ok(m) = vm.find_method(asm, C, key, 3) else {
        return;
    };
    let Ok(def) = module.method(m.token) else {
        return;
    };
    let args = [
        TypeSig::I,
        TypeSig::ByRef(Box::new(TypeSig::ValueType(plane.token))),
        TypeSig::ByRef(Box::new(TypeSig::ValueType(out.token))),
    ];
    if !matches_call(def, &args, &TypeSig::Void) || vm.has_any_binding(C, key, args.len(), true) {
        return;
    }
    let e = e.clone();
    vm.bind(
        MethodKey::new(
            C,
            key,
            &[
                "System.IntPtr",
                "UnityEngine.Vector4&",
                "UnityEngine.Matrix4x4&",
            ],
            true,
        ),
        move |vm, args| {
            let [raw, p, m] = args else {
                return Err(host("unexpected oblique Camera ABI"));
            };
            let camera = component_receiver(&e, vm, &ty, CLASS_CAMERA, raw)?;
            let id = e.world()?.id(&camera)?;
            if !valid_reference(vm, p, Some(&plane))? || !valid_reference(vm, m, Some(&out))? {
                return Err(host(
                    "oblique clip query requires exact vector and matrix references",
                ));
            }
            let p = e.layouts.vec4(vm, p)?;
            e.layouts.put_mat4(vm, m, calculated(&e, id, p)?)?;
            Ok(None)
        },
    );
}

#[cfg(test)]
#[path = "modern_oblique_tests.rs"]
mod tests;
