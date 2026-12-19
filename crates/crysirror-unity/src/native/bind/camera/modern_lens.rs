// SPDX-License-Identifier: MPL-2.0
//! Authenticated standalone Mono Camera optics. These bindings update the
//! actual Camera used by projection, scene conversion, culling and rendering.
use super::{C, CLASS_CAMERA, modern_surface, props, reset_override};
use crate::{
    managed::{Fields, Value as Field},
    native::{
        Shared,
        bind::props::mono6::{component_receiver, matches_call, valid_reference, verified_linux_core},
        host,
    },
};
use crysirror_dotnet::clr::{Runtime, Value, metadata::TypeSig, runtime::MethodKey};
use glam::{Mat4, Vec2, Vec4};

const MODE: &str = "m_projectionMatrixMode";
const FOV: &str = "field of view";
const FOCAL: &str = "m_FocalLength";
const SENSOR: &str = "m_SensorSize";
const SHIFT: &str = "m_LensShift";
const GATE: &str = "m_GateFitMode";
const MIN_FOV: f32 = 0.00001;
const MAX_FOV: f32 = 179.0;

fn num(f: &Fields, key: &str, default: f32) -> f32 {
    props::num(props::field(f, key)).map_or(default, |v| v as f32)
}

fn vec2(f: &Fields, key: &str, default: [f32; 2]) -> Vec2 {
    if let Some([x, y, ..]) = f.floats(key) {
        return Vec2::new(*x, *y);
    }
    let fallback = Vec2::from_array(default);
    props::floats(props::field(f, key), 2).map_or(fallback, |v| Vec2::new(v[0], v[1]))
}

fn mode(f: &Fields) -> i32 {
    f.int(MODE).unwrap_or(1) as i32
}

pub(super) fn is_physical(f: &Fields) -> bool {
    mode(f) == 2
}

fn field_of_view(focal: f32, height: f32) -> f32 {
    (2.0 * (0.5 * height / focal).atan()).to_degrees()
}

fn focal_from_fov(fov: f32, height: f32) -> f32 {
    0.5 * height / (0.5 * fov.to_radians()).tan()
}

fn fov_or_focal_update(f: &mut Fields, focal: f32) {
    let height = vec2(f, SENSOR, [36.0, 24.0]).y;
    let focal = focal.clamp(
        focal_from_fov(MAX_FOV, height),
        focal_from_fov(MIN_FOV, height),
    );
    props::set_field(f, FOCAL, Field::Float(f64::from(focal)));
    props::set_field(
        f,
        FOV,
        Field::Float(f64::from(field_of_view(focal, height))),
    );
}

#[derive(Clone, Copy)]
struct Lens {
    sensor: Vec2,
    shift: Vec2,
    focal: f32,
    gate: i32,
}

#[derive(Clone, Copy)]
struct Fit {
    width: f32,
    height: f32,
    shift: Vec2,
}

impl Lens {
    fn stored(f: &Fields) -> Self {
        Self {
            sensor: vec2(f, SENSOR, [36.0, 24.0]),
            shift: vec2(f, SHIFT, [0.0, 0.0]),
            focal: num(f, FOCAL, 50.0),
            gate: f.int(GATE).unwrap_or(2) as i32,
        }
    }

    fn fit(self, aspect: f32) -> Fit {
        let Self {
            sensor,
            shift,
            gate,
            ..
        } = self;
        let relative = aspect * sensor.y / sensor.x;
        if gate == 2 || (gate == 3 && relative > 1.0) || (gate == 4 && relative < 1.0) {
            Fit {
                width: sensor.x,
                height: sensor.x / aspect,
                shift: Vec2::new(shift.x, shift.y * relative),
            }
        } else if gate == 1 || (gate == 3 && relative < 1.0) || (gate == 4 && relative > 1.0) {
            Fit {
                width: sensor.y * aspect,
                height: sensor.y,
                shift: Vec2::new(shift.x / relative, shift.y),
            }
        } else {
            // GateFit None uses the aperture ratio; it is stretched only by
            // the viewport. The original fitted-shift query has a separate
            // cache update branch from the original projection routine.
            Fit {
                width: sensor.x,
                height: sensor.y,
                shift,
            }
        }
    }

    fn fitted_query(self, aspect: f32) -> (f32, Vec2) {
        let fit = self.fit(aspect);
        let shift = if !matches!(self.gate, 1..=4) {
            Vec2::new(
                self.shift.x * self.sensor.x / (self.sensor.y * aspect),
                self.shift.y,
            )
        } else {
            fit.shift
        };
        (field_of_view(self.focal, fit.height), shift)
    }

    fn matrix(self, aspect: f32, near: f32, far: f32) -> Mat4 {
        let fit = self.fit(aspect);
        let delta = near - far;
        Mat4::from_cols(
            Vec4::new(2.0 * self.focal / fit.width, 0.0, 0.0, 0.0),
            Vec4::new(0.0, 2.0 * self.focal / fit.height, 0.0, 0.0),
            Vec4::new(
                2.0 * fit.shift.x,
                2.0 * fit.shift.y,
                (far + near) / delta,
                -1.0,
            ),
            Vec4::new(0.0, 0.0, 2.0 * near * far / delta, 0.0),
        )
    }
}

pub(super) fn projection_fov(f: &Fields, aspect: f32) -> f32 {
    if is_physical(f) {
        Lens::stored(f).fitted_query(aspect).0
    } else {
        num(f, FOV, 60.0)
    }
}

pub(super) fn projection(f: &Fields, aspect: f32, near: f32, far: f32) -> Mat4 {
    Lens::stored(f).matrix(aspect, near, far)
}

#[derive(Clone, Copy)]
enum Op {
    Mode,
    UsePhysical,
    SetPhysical,
    Focal,
    SetFocal,
    Gate,
    SetGate,
    FittedFov,
    FittedShift,
    SetFov,
    SetSensor,
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, a)) = vm
        .assemblies()
        .find(|(_, a)| a.name == "UnityEngine.CoreModule")
    else {
        return;
    };
    if !verified_linux_core(e, a.module_version_id) {
        return;
    }
    let (Ok(camera), Ok(gate), Ok(proj_mode), Ok(vec), Ok(mat)) = (
        vm.find_type(asm, C),
        vm.find_type(asm, "UnityEngine.Camera+GateFitMode"),
        vm.find_type(asm, "UnityEngine.Camera+ProjectionMatrixMode"),
        vm.find_type(asm, "UnityEngine.Vector2"),
        vm.find_type(asm, "UnityEngine.Matrix4x4"),
    ) else {
        return;
    };
    let Ok(gate_name) = vm.type_name(&gate) else {
        return;
    };
    let gate_type = gate.token;
    let vec_ref = TypeSig::ByRef(Box::new(TypeSig::ValueType(vec.token)));
    let Some(calls) = [
        (
            "get_projectionMatrixMode_Injected",
            Op::Mode,
            None,
            TypeSig::ValueType(proj_mode.token),
        ),
        (
            "get_usePhysicalProperties_Injected",
            Op::UsePhysical,
            None,
            TypeSig::Bool,
        ),
        (
            "set_usePhysicalProperties_Injected",
            Op::SetPhysical,
            Some(("System.Boolean", TypeSig::Bool)),
            TypeSig::Void,
        ),
        ("get_focalLength_Injected", Op::Focal, None, TypeSig::R4),
        (
            "set_focalLength_Injected",
            Op::SetFocal,
            Some(("System.Single", TypeSig::R4)),
            TypeSig::Void,
        ),
        (
            "get_gateFit_Injected",
            Op::Gate,
            None,
            TypeSig::ValueType(gate_type),
        ),
        (
            "set_gateFit_Injected",
            Op::SetGate,
            Some((&gate_name, TypeSig::ValueType(gate_type))),
            TypeSig::Void,
        ),
        (
            "GetGateFittedFieldOfView_Injected",
            Op::FittedFov,
            None,
            TypeSig::R4,
        ),
        (
            "GetGateFittedLensShift_Injected",
            Op::FittedShift,
            Some(("UnityEngine.Vector2&", vec_ref.clone())),
            TypeSig::Void,
        ),
        (
            "set_fieldOfView_Injected",
            Op::SetFov,
            Some(("System.Single", TypeSig::R4)),
            TypeSig::Void,
        ),
        (
            "set_sensorSize_Injected",
            Op::SetSensor,
            Some(("UnityEngine.Vector2&", vec_ref.clone())),
            TypeSig::Void,
        ),
    ]
    .into_iter()
    .map(|(name, op, arg, ret)| {
        let mut types = vec![TypeSig::I];
        let mut names = vec!["System.IntPtr"];
        if let Some((name, t)) = arg {
            types.push(t);
            names.push(name);
        }
        let method = vm.find_method(asm, C, name, types.len()).ok()?;
        let def = vm.assembly(asm).ok()?.method(method.token).ok()?;
        matches_call(def, &types, &ret).then_some((
            MethodKey::new(C, name, &names, true),
            op,
            names.len(),
        ))
    })
    .collect::<Option<Vec<_>>>() else {
        return;
    };
    if let Ok(mut gfx) = e.gfx() {
        if !gfx.cameras.exact_surface_geometry {
            return;
        }
        gfx.cameras.exact_physical_lens = true;
    } else {
        return;
    }

    for (key, op, arity) in calls {
        let (e, camera, vec) = (e.clone(), camera.clone(), vec.clone());
        vm.bind(key, move |vm, a| {
            if a.len() != arity {
                return Err(host("unexpected physical Camera ABI"));
            }
            let wrapper = component_receiver(&e, vm, &camera, CLASS_CAMERA, &a[0])?;
            let id = e.world()?.id(&wrapper)?;
            let read = match op {
                Op::Mode
                | Op::UsePhysical
                | Op::Focal
                | Op::Gate
                | Op::FittedFov
                | Op::FittedShift => Some(props::component_fields(&e, id)?.0),
                _ => None,
            };
            if let Some(f) = read {
                return match op {
                    Op::Mode => Ok(Some(Value::I32(mode(&f)))),
                    Op::UsePhysical => Ok(Some(Value::I32(i32::from(is_physical(&f))))),
                    Op::Focal => Ok(Some(Value::F32(num(&f, FOCAL, 50.0)))),
                    Op::Gate => Ok(Some(Value::I32(f.int(GATE).unwrap_or(2) as i32))),
                    Op::FittedFov if !is_physical(&f) => Ok(Some(Value::F32(num(&f, FOV, 60.0)))),
                    Op::FittedFov => {
                        let aspect = modern_surface::effective_aspect(&e, id)?;
                        Ok(Some(Value::F32(Lens::stored(&f).fitted_query(aspect).0)))
                    }
                    Op::FittedShift => {
                        if !valid_reference(vm, &a[1], Some(&vec))? {
                            return Err(host("physical Camera output requires Vector2 byref"));
                        }
                        let shift = if is_physical(&f) {
                            Lens::stored(&f)
                                .fitted_query(modern_surface::effective_aspect(&e, id)?)
                                .1
                        } else {
                            Vec2::ZERO
                        };
                        e.layouts.put_vec2(vm, &a[1], shift)?;
                        Ok(None)
                    }
                    _ => unreachable!(),
                };
            }
            match op {
                Op::SetPhysical => {
                    let physical = crate::native::math::bool_arg(&a[1])?;
                    props::update_fields(&e, id, |f| {
                        if physical && !is_physical(f) {
                            props::set_field(f, MODE, Field::Int(2));
                            reset_override(f, "crysirror.projection");
                            let focal = num(f, FOCAL, 50.0);
                            fov_or_focal_update(f, focal);
                        } else if !physical && is_physical(f) {
                            props::set_field(f, MODE, Field::Int(1));
                        }
                    })?;
                }
                Op::SetFocal => {
                    let value = crate::native::math::f32_arg(&a[1])?;
                    props::update_fields(&e, id, |f| {
                        if is_physical(f) {
                            fov_or_focal_update(f, value);
                        } else {
                            props::set_field(f, FOCAL, Field::Float(f64::from(value)));
                        }
                    })?;
                }
                Op::SetGate => {
                    let gate = a[1].as_i32()?;
                    props::update_fields(&e, id, |f| {
                        props::set_field(f, GATE, Field::Int(i64::from(gate)))
                    })?;
                }
                Op::SetFov => {
                    let fov = crate::native::math::f32_arg(&a[1])?.clamp(MIN_FOV, MAX_FOV);
                    props::update_fields(&e, id, |f| {
                        props::set_field(f, FOV, Field::Float(f64::from(fov)));
                        if is_physical(f) {
                            let height = vec2(f, SENSOR, [36.0, 24.0]).y;
                            props::set_field(
                                f,
                                FOCAL,
                                Field::Float(f64::from(focal_from_fov(fov, height))),
                            );
                        }
                    })?;
                }
                Op::SetSensor => {
                    if !valid_reference(vm, &a[1], Some(&vec))? {
                        return Err(host("physical Camera sensor requires Vector2 byref"));
                    }
                    let s = e.layouts.vec2(vm, &a[1])?.max(Vec2::splat(0.1));
                    props::update_fields(&e, id, |f| {
                        props::set_field(f, SENSOR, Field::Floats(s.to_array().to_vec()));
                        if is_physical(f) {
                            let focal = num(f, FOCAL, 50.0);
                            fov_or_focal_update(f, focal);
                        }
                    })?;
                }
                _ => unreachable!(),
            }
            Ok(None)
        });
    }

    let name = "CalculateProjectionMatrixFromPhysicalPropertiesInternal_Injected";
    let params = [
        TypeSig::ByRef(Box::new(TypeSig::ValueType(mat.token))),
        TypeSig::R4,
        vec_ref.clone(),
        vec_ref,
        TypeSig::R4,
        TypeSig::R4,
        TypeSig::R4,
        TypeSig::ValueType(gate_type),
    ];
    if vm
        .find_method(asm, C, name, params.len())
        .ok()
        .and_then(|h| vm.assembly(asm).ok()?.method(h.token).ok().cloned())
        .is_some_and(|d| matches_call(&d, &params, &TypeSig::Void))
    {
        let e = e.clone();
        vm.bind(
            MethodKey::new(
                C,
                name,
                &[
                    "UnityEngine.Matrix4x4&",
                    "System.Single",
                    "UnityEngine.Vector2&",
                    "UnityEngine.Vector2&",
                    "System.Single",
                    "System.Single",
                    "System.Single",
                    &gate_name,
                ],
                true,
            ),
            move |vm, a| {
                let [out, f, sensor, shift, n, z, aspect, gate] = a else {
                    return Err(host("unexpected physical projection ABI"));
                };
                if !valid_reference(vm, out, Some(&mat))?
                    || !valid_reference(vm, sensor, Some(&vec))?
                    || !valid_reference(vm, shift, Some(&vec))?
                {
                    return Err(host(
                        "physical projection requires precise Matrix4x4 and Vector2 references",
                    ));
                }
                let float = crate::native::math::f32_arg;
                let lens = Lens {
                    focal: float(f)?,
                    sensor: e.layouts.vec2(vm, sensor)?,
                    shift: e.layouts.vec2(vm, shift)?,
                    gate: gate.as_i32()?,
                };
                e.layouts
                    .put_mat4(vm, out, lens.matrix(float(aspect)?, float(n)?, float(z)?))?;
                Ok(None)
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_lens_tests.rs"]
mod tests;
