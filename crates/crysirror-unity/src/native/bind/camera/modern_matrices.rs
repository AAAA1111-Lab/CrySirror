// SPDX-License-Identifier: MPL-2.0
//! Exact Linux Mono Matrix4x4 Camera ABI. Store overrides on the same
//! Camera used by render submission, projection conversion and CPU culling.
use super::{C, CLASS_CAMERA, culling, props, reset_override, view};
use crate::{
    managed,
    native::{
        Shared,
        bind::props::mono6::{component_receiver, matches_call, valid_reference, verified_linux_core},
        host,
    },
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};

const CORE: &str = "UnityEngine.CoreModule";
const MATRIX: &str = "UnityEngine.Matrix4x4";

#[derive(Clone, Copy)]
enum Matrix {
    WorldToCamera,
    CameraToWorld,
    Projection,
    Culling,
}

impl Matrix {
    fn field(self) -> Option<&'static str> {
        match self {
            Self::WorldToCamera => Some("crysirror.worldToCamera"),
            Self::CameraToWorld => None,
            Self::Projection => Some("crysirror.projection"),
            Self::Culling => Some("crysirror.culling"),
        }
    }
}

#[derive(Clone, Copy)]
enum Op {
    Read,
    Write,
    Reset,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((assembly, a)) = vm.assemblies().find(|(_, a)| a.name == CORE) else {
        return;
    };
    if !verified_linux_core(e, a.module_version_id) {
        return;
    }
    let (Ok(camera), Ok(matrix)) = (vm.find_type(assembly, C), vm.find_type(assembly, MATRIX))
    else {
        return;
    };
    for (name, mat, op) in [
        (
            "get_worldToCameraMatrix_Injected",
            Matrix::WorldToCamera,
            Op::Read,
        ),
        (
            "get_cameraToWorldMatrix_Injected",
            Matrix::CameraToWorld,
            Op::Read,
        ),
        (
            "get_projectionMatrix_Injected",
            Matrix::Projection,
            Op::Read,
        ),
        ("get_cullingMatrix_Injected", Matrix::Culling, Op::Read),
        (
            "set_worldToCameraMatrix_Injected",
            Matrix::WorldToCamera,
            Op::Write,
        ),
        (
            "set_projectionMatrix_Injected",
            Matrix::Projection,
            Op::Write,
        ),
        ("set_cullingMatrix_Injected", Matrix::Culling, Op::Write),
        (
            "ResetWorldToCameraMatrix_Injected",
            Matrix::WorldToCamera,
            Op::Reset,
        ),
        (
            "ResetProjectionMatrix_Injected",
            Matrix::Projection,
            Op::Reset,
        ),
        ("ResetCullingMatrix_Injected", Matrix::Culling, Op::Reset),
    ] {
        let has_matrix = !matches!(op, Op::Reset);
        let arity = 1 + usize::from(has_matrix);
        let Ok(handle) = vm.find_method(assembly, C, name, arity) else {
            continue;
        };
        let Ok(def) = vm
            .assembly(assembly)
            .and_then(|a| a.method(handle.token))
            .cloned()
        else {
            continue;
        };
        let mut params = vec![TypeSig::I];
        let mut names = vec!["System.IntPtr"];
        if has_matrix {
            let Some(param @ TypeSig::ByRef(s)) = def.signature.params.get(1) else {
                continue;
            };
            if !matches!(&**s, TypeSig::ValueType(_))
                || !vm
                    .signature_type(assembly, s, &[], &[])
                    .is_ok_and(|t| t == matrix)
            {
                continue;
            }
            params.push(param.clone());
            names.push("UnityEngine.Matrix4x4&");
        }
        if !matches_call(&def, &params, &TypeSig::Void) || vm.has_any_binding(C, name, arity, true)
        {
            continue;
        }
        let (engine, ty, mat_ty) = (e.clone(), camera.clone(), matrix.clone());
        vm.bind(MethodKey::new(C, name, &names, true), move |vm, args| {
            let (ptr, matrix) = match args {
                [ptr] if matches!(op, Op::Reset) => (ptr, None),
                [ptr, byref] if has_matrix => (ptr, Some(byref)),
                _ => return Err(host("wrong typed Camera matrix arguments")),
            };
            let wrapper = component_receiver(&engine, vm, &ty, CLASS_CAMERA, ptr)?;
            let id = engine.world()?.id(&wrapper)?;
            if let Some(value) = matrix
                && !valid_reference(vm, value, Some(&mat_ty))?
            {
                return Err(host(
                    "Camera matrix operation requires an exact Matrix4x4 byref",
                ));
            }
            match (op, matrix) {
                (Op::Read, Some(out)) => {
                    let state = view(&engine, id)?;
                    let result = match mat {
                        Matrix::WorldToCamera => state.world_to_camera,
                        Matrix::CameraToWorld => state.world_to_camera.inverse(),
                        Matrix::Projection => state.projection,
                        Matrix::Culling => {
                            props::with_fields(&engine, id, |f, _| culling(f, &state))?
                        }
                    };
                    engine.layouts.put_mat4(vm, out, result)?;
                }
                (Op::Write, Some(input)) => {
                    let key = mat
                        .field()
                        .ok_or_else(|| host("CameraToWorld is read-only"))?;
                    let value = engine.layouts.mat4(vm, input)?;
                    props::update_fields(&engine, id, |f| {
                        props::set_field(
                            f,
                            key,
                            managed::Value::Floats(value.to_cols_array().to_vec()),
                        );
                        if matches!(mat, Matrix::Projection) {
                            props::set_field(f, "m_projectionMatrixMode", managed::Value::Int(0));
                        }
                    })?;
                }
                (Op::Reset, None) => {
                    let key = mat
                        .field()
                        .ok_or_else(|| host("CameraToWorld is read-only"))?;
                    props::update_fields(&engine, id, |f| {
                        reset_override(f, key);
                        if matches!(mat, Matrix::Projection) {
                            props::set_field(f, "m_projectionMatrixMode", managed::Value::Int(1));
                        }
                    })?;
                }
                _ => return Err(host("wrong typed Camera matrix operation")),
            }
            Ok(None)
        });
    }
}

#[cfg(test)]
#[path = "modern_matrices_tests.rs"]
mod tests;
