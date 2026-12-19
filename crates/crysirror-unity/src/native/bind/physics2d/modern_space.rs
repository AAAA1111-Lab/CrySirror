// SPDX-License-Identifier: MPL-2.0
//! Official Linux x64 Mono Physics2D component receiver ABI. The original
//! managed wrappers pass an owned world id, not a host pointer.
use super::*;
use crate::native::bind::props::mono6;
use crysirror_dotnet::clr::{TypeHandle, runtime::MethodKey};

const MOD: &str = "UnityEngine.Physics2DModule";
const CORE: &str = "UnityEngine.CoreModule";
const VECTOR2: &str = "UnityEngine.Vector2";

const VERIFIED_PHYSICS2D: &[(&str, [u8; 16])] = &[
    // Exact official framework metadata GUIDs.
    (
        "2023.1.22f1",
        [
            0x13, 0x0a, 0xdb, 0x0f, 0x9e, 0xa0, 0x85, 0x46, 0xa7, 0xad, 0xe0, 0xa7, 0x96, 0xf4,
            0x37, 0x75,
        ],
    ),
    (
        "2023.2.22f1",
        [
            0xad, 0xec, 0xda, 0x49, 0xbc, 0x2c, 0x32, 0x4a, 0x89, 0x56, 0x3e, 0x2f, 0x1f, 0x58,
            0x1b, 0x1d,
        ],
    ),
    (
        "6000.0.85f2",
        [
            0x77, 0x56, 0xb0, 0x11, 0xf4, 0x93, 0x59, 0x42, 0xbe, 0xa0, 0x0c, 0x5e, 0xb2, 0xb7,
            0x87, 0x9c,
        ],
    ),
    (
        "6000.1.17f1",
        [
            0xac, 0xcb, 0x64, 0xef, 0xd5, 0x30, 0x09, 0x46, 0x91, 0x55, 0xc1, 0xe7, 0x70, 0xf7,
            0x33, 0x34,
        ],
    ),
    (
        "6000.2.15f1",
        [
            0x23, 0xad, 0xee, 0x1c, 0xb1, 0x77, 0x15, 0x44, 0x84, 0xdf, 0xad, 0x8e, 0x1f, 0xc9,
            0x32, 0xec,
        ],
    ),
    (
        "6000.3.30f1",
        [
            0x5c, 0x5f, 0x8d, 0xa3, 0xdb, 0x32, 0x45, 0x46, 0x97, 0x98, 0xee, 0xad, 0x47, 0x9d,
            0x5a, 0x3e,
        ],
    ),
    (
        "6000.4.12f1",
        [
            0x41, 0xaf, 0xee, 0xd4, 0x43, 0x43, 0xb4, 0x42, 0x85, 0xc1, 0xcb, 0x2e, 0x80, 0x83,
            0x51, 0x49,
        ],
    ),
    (
        "6000.5.11f1",
        [
            0xcf, 0x21, 0xf8, 0x1d, 0xed, 0x0a, 0x85, 0x42, 0x88, 0x8f, 0xf1, 0x27, 0x7f, 0xaa,
            0x6b, 0x5b,
        ],
    ),
    (
        "6000.6.12f1",
        [
            0x3b, 0x44, 0x83, 0x0e, 0x6e, 0xc0, 0x38, 0x48, 0x81, 0x2e, 0xde, 0x1e, 0xf9, 0xed,
            0xb1, 0x98,
        ],
    ),
    (
        "6000.7.0f1",
        [
            0x36, 0xe7, 0x67, 0x97, 0x28, 0xd8, 0x2f, 0x40, 0xa8, 0x0f, 0x3d, 0x7c, 0x59, 0xca,
            0x0a, 0x15,
        ],
    ),
];

#[derive(Clone, Copy)]
enum Action {
    LocalPoint,
    WorldPoint,
    LocalVector,
    WorldVector,
    PointVelocity,
    RelativePointVelocity,
    WorldMassCenter,
}

impl Action {
    fn arity(self) -> usize {
        if matches!(self, Self::WorldMassCenter) {
            2
        } else {
            3
        }
    }

    fn query(self, e: &Engine, id: i32, v: Vec2) -> R<Vec2> {
        let f = match self {
            Self::PointVelocity => return point_velocity(e, id, v, false),
            Self::RelativePointVelocity => return point_velocity(e, id, v, true),
            Self::WorldMassCenter => {
                return with_body(e, id, |s, h| {
                    h.map(|h| s.world.center_of_mass(h).map(Vec3::truncate))
                        .transpose()
                        .map(|p| p.unwrap_or(Vec2::ZERO))
                        .map_err(anyhow_err)
                });
            }
            Self::LocalPoint => local_point,
            Self::WorldPoint => world_point,
            Self::LocalVector => local_vector,
            Self::WorldVector => world_vector,
        };
        let (at, angle) = body_pose(e, id)?;
        Ok(f(v, at, angle))
    }
}

#[derive(Clone, Copy)]
enum Arg {
    Vector,
    Scalar,
    Bool,
    Bounds,
    Matrix,
}

struct TypedAbi {
    asm: usize,
    core: usize,
    owner: TypeHandle,
    vector: TypeHandle,
}

impl TypedAbi {
    fn check(vm: &Runtime, e: &Engine) -> Option<Self> {
        let module = |name| {
            vm.assemblies()
                .find_map(|(i, a)| (a.name == name).then_some((i, a.module_version_id)))
        };
        let ((asm, mvid), (core, core_mvid)) = (module(MOD)?, module(CORE)?);
        if !mono6::verified_linux_core(e, core_mvid)
            || !VERIFIED_PHYSICS2D.contains(&(e.unity_version.as_str(), mvid))
        {
            return None;
        }
        let (owner, vector) = (
            vm.find_type(asm, RB).ok()?,
            vm.find_type(core, VECTOR2).ok()?,
        );
        Some(Self {
            asm,
            core,
            owner,
            vector,
        })
    }

    fn find_call(
        &self,
        vm: &mut Runtime,
        name: &str,
        args: &[Arg],
        ret: &TypeSig,
    ) -> Option<MethodKey> {
        self.find_call_for(vm, RB, name, args, ret)
    }

    fn find_call_for(
        &self,
        vm: &mut Runtime,
        owner: &str,
        name: &str,
        args: &[Arg],
        ret: &TypeSig,
    ) -> Option<MethodKey> {
        let arity = 1 + args.len();
        if vm.has_any_binding(owner, name, arity, true) {
            return None;
        }
        let h = vm.find_method(self.asm, owner, name, arity).ok()?;
        let def = vm.assembly(self.asm).ok()?.method(h.token).ok()?.clone();
        let mut params = vec![TypeSig::I];
        let mut names = vec!["System.IntPtr"];
        for (&arg, ty) in args.iter().zip(def.signature.params.iter().skip(1)) {
            match (arg, ty) {
                (Arg::Scalar, TypeSig::R4) => {
                    params.push(TypeSig::R4);
                    names.push("System.Single");
                }
                (Arg::Bool, TypeSig::Bool) => {
                    params.push(TypeSig::Bool);
                    names.push("System.Boolean");
                }
                (Arg::Bounds, TypeSig::ByRef(s)) if matches!(s.as_ref(), TypeSig::ValueType(_)) => {
                    let b = vm.signature_type(self.asm, s, &[], &[]).ok()?;
                    if b != vm.find_type(self.core, "UnityEngine.Bounds").ok()? {
                        return None;
                    }
                    params.push(ty.clone());
                    names.push("UnityEngine.Bounds&");
                }
                (Arg::Matrix, TypeSig::ByRef(s)) if matches!(s.as_ref(), TypeSig::ValueType(_)) => {
                    let matrix = vm.signature_type(self.asm, s, &[], &[]).ok()?;
                    if matrix != vm.find_type(self.core, "UnityEngine.Matrix4x4").ok()? {
                        return None;
                    }
                    params.push(ty.clone());
                    names.push("UnityEngine.Matrix4x4&");
                }
                (Arg::Vector, TypeSig::ByRef(s)) if matches!(s.as_ref(), TypeSig::ValueType(_)) => {
                    let v = vm.signature_type(self.asm, s, &[], &[]).ok()?;
                    if v != self.vector {
                        return None;
                    }
                    params.push(ty.clone());
                    names.push("UnityEngine.Vector2&");
                }
                _ => return None,
            }
        }
        if params.len() != 1 + args.len() || !mono6::matches_call(&def, &params, ret) {
            return None;
        }
        Some(MethodKey::new(owner, name, &names, true))
    }
}

#[path = "modern_colliders.rs"]
mod modern_colliders;

#[path = "modern_state.rs"]
mod modern_state;

#[path = "modern_ownership.rs"]
mod modern_ownership;

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some(abi) = TypedAbi::check(vm, e) else {
        return;
    };
    modern_state::install(vm, e, &abi);
    modern_colliders::install(vm, e, &abi);
    modern_ownership::install(vm, e, &abi);
    for (name, action) in [
        ("GetPoint_Injected", Action::LocalPoint),
        ("GetRelativePoint_Injected", Action::WorldPoint),
        ("GetVector_Injected", Action::LocalVector),
        ("GetRelativeVector_Injected", Action::WorldVector),
        ("GetPointVelocity_Injected", Action::PointVelocity),
        (
            "GetRelativePointVelocity_Injected",
            Action::RelativePointVelocity,
        ),
        ("get_worldCenterOfMass_Injected", Action::WorldMassCenter),
    ] {
        let args = if action.arity() == 2 {
            &[Arg::Vector][..]
        } else {
            &[Arg::Vector, Arg::Vector][..]
        };
        let Some(key) = abi.find_call(vm, name, args, &TypeSig::Void) else {
            continue;
        };
        let (handle, vec_type, engine) = (abi.owner.clone(), abi.vector.clone(), e.clone());
        vm.bind(key, move |vm, a| {
            query(&engine, vm, &handle, &vec_type, action, a)
        });
    }
}

fn query(
    e: &Engine,
    vm: &mut Runtime,
    owner: &TypeHandle,
    vector: &TypeHandle,
    action: Action,
    args: &[Value],
) -> R<Option<Value>> {
    let (raw, input, result) = match (action.arity(), args) {
        (2, [raw, result]) => (raw, None, result),
        (3, [raw, input, result]) => (raw, Some(input), result),
        _ => return Err(host("Rigidbody2D: malformed injected coordinates")),
    };
    let object = mono6::component_receiver(e, vm, owner, CLASS_RIGIDBODY_2D, raw)?;
    let id = e.world()?.id(&object)?;
    if !mono6::valid_reference(vm, result, Some(vector))? {
        return Err(host("Rigidbody2D: expected Vector2 output storage"));
    }
    let input = if let Some(input) = input {
        if !mono6::valid_reference(vm, input, Some(vector))? {
            return Err(host("Rigidbody2D: expected Vector2 input storage"));
        }
        e.layouts.vec2(vm, input)?
    } else {
        Vec2::ZERO
    };
    e.layouts
        .put_vec2(vm, result, action.query(e, id, input)?)?;
    Ok(None)
}

#[cfg(test)]
#[path = "modern_space_tests.rs"]
mod tests;
