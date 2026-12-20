// SPDX-License-Identifier: MPL-2.0
//! Stock Linux Mono primitive collider dimensions and queries.
//! The only geometry is the existing owned World collider.
use super::{Engine, R, Runtime, Shared, Vec3, geometry, hit_value, host, named, put, ray};
use crate::{
    managed::{Fields, Value as Field},
    native::{
        bind::{auto, props::mono6},
        world::{self, Kind},
    },
};
use crysirror_dotnet::clr::{TypeHandle, Value, metadata::TypeSig, runtime::MethodKey};

const CORE: &str = "UnityEngine.CoreModule";
const PHYSICS: &str = "UnityEngine.PhysicsModule";
const OWNERS: &[(&str, i32)] = &[
    ("UnityEngine.BoxCollider", 65),
    ("UnityEngine.SphereCollider", 135),
    ("UnityEngine.CapsuleCollider", 136),
    ("UnityEngine.Collider", 0),
];
const VECTOR: &str = "UnityEngine.Vector3";
const BOUNDS: &str = "UnityEngine.Bounds";
const RAY: &str = "UnityEngine.Ray";
const HIT: &str = "UnityEngine.RaycastHit";
const BASE: usize = 3;

#[derive(Clone, Copy)]
enum KindOf {
    Vector(Vec3),
    Float(f32),
    Int(i32),
    Bool,
}
#[derive(Clone, Copy)]
enum Action {
    Get(&'static str, KindOf),
    Set(&'static str, KindOf),
    Bounds,
    Closest,
    ClosestBounds,
    Raycast,
}
#[derive(Clone, Copy)]
struct Entry {
    owner: usize,
    leaf: &'static str,
    action: Action,
}
use Action::*;
use KindOf::{Float, Int, Vector};
macro_rules! property {
    ($owner:literal, $field:literal, $kind:expr, $get:literal, $set:literal) => {
        [
            Entry {
                owner: $owner,
                leaf: $get,
                action: Get($field, $kind),
            },
            Entry {
                owner: $owner,
                leaf: $set,
                action: Set($field, $kind),
            },
        ]
    };
}
const CALLS: [Entry; 24] = {
    let [bcg, bcs] = property!(
        0,
        "m_Center",
        Vector(Vec3::ZERO),
        "get_center_Injected",
        "set_center_Injected"
    );
    let [bzg, bzs] = property!(
        0,
        "m_Size",
        Vector(Vec3::ONE),
        "get_size_Injected",
        "set_size_Injected"
    );
    let [scg, scs] = property!(
        1,
        "m_Center",
        Vector(Vec3::ZERO),
        "get_center_Injected",
        "set_center_Injected"
    );
    let [srg, srs] = property!(
        1,
        "m_Radius",
        Float(0.5),
        "get_radius_Injected",
        "set_radius_Injected"
    );
    let [ccg, ccs] = property!(
        2,
        "m_Center",
        Vector(Vec3::ZERO),
        "get_center_Injected",
        "set_center_Injected"
    );
    let [crg, crs] = property!(
        2,
        "m_Radius",
        Float(0.5),
        "get_radius_Injected",
        "set_radius_Injected"
    );
    let [chg, chs] = property!(
        2,
        "m_Height",
        Float(2.),
        "get_height_Injected",
        "set_height_Injected"
    );
    let [cdg, cds] = property!(
        2,
        "m_Direction",
        Int(1),
        "get_direction_Injected",
        "set_direction_Injected"
    );
    let [eg, es] = property!(
        3,
        "m_Enabled",
        KindOf::Bool,
        "get_enabled_Injected",
        "set_enabled_Injected"
    );
    let [tg, ts] = property!(
        3,
        "m_IsTrigger",
        KindOf::Bool,
        "get_isTrigger_Injected",
        "set_isTrigger_Injected"
    );
    [
        bcg,
        bcs,
        bzg,
        bzs,
        scg,
        scs,
        srg,
        srs,
        ccg,
        ccs,
        crg,
        crs,
        chg,
        chs,
        cdg,
        cds,
        eg,
        es,
        tg,
        ts,
        Entry {
            owner: BASE,
            leaf: "get_bounds_Injected",
            action: Bounds,
        },
        Entry {
            owner: BASE,
            leaf: "ClosestPoint_Injected",
            action: Closest,
        },
        Entry {
            owner: BASE,
            leaf: "Internal_ClosestPointOnBounds_Injected",
            action: ClosestBounds,
        },
        Entry {
            owner: BASE,
            leaf: "Raycast_Injected",
            action: Raycast,
        },
    ]
};

struct Profile {
    version: &'static str,
    physics_mvid: u128,
    old_hit: bool,
    /// Exact leaf, CIL forwarder, and call site in the forwarder.
    slots: [(u32, u32, usize); 24],
}
const PROFILES: &[Profile] = &[
    Profile {
        version: "2023.2.22f1",
        physics_mvid: 0x8973aa0434fd0880454dab6f12d4b3ba,
        old_hit: true,
        slots: [
            (0x0600043c, 0x06000435, 0x12),
            (0x0600043d, 0x06000436, 0x12),
            (0x0600043e, 0x06000437, 0x12),
            (0x0600043f, 0x06000438, 0x12),
            (0x06000445, 0x06000440, 0x12),
            (0x06000446, 0x06000441, 0x12),
            (0x06000447, 0x06000442, 0x10),
            (0x06000448, 0x06000443, 0x11),
            (0x0600042b, 0x06000420, 0x12),
            (0x0600042c, 0x06000421, 0x12),
            (0x0600042d, 0x06000422, 0x10),
            (0x0600042e, 0x06000423, 0x11),
            (0x0600042f, 0x06000424, 0x10),
            (0x06000430, 0x06000425, 0x11),
            (0x06000431, 0x06000426, 0x10),
            (0x06000432, 0x06000427, 0x11),
            (0x060003c3, 0x060003a4, 0x10),
            (0x060003c4, 0x060003a5, 0x11),
            (0x060003c7, 0x060003a8, 0x10),
            (0x060003c8, 0x060003a9, 0x11),
            (0x060003cc, 0x060003ad, 0x12),
            (0x060003cb, 0x060003ac, 0x14),
            (0x060003dd, 0x060003c0, 0x14),
            (0x060003dc, 0x060003be, 0x16),
        ],
    },
    Profile {
        version: "6000.0.85f2",
        physics_mvid: 0x58b801e78bc4c4a74f31812d169a8efe,
        old_hit: true,
        slots: [
            (0x06000177, 0x06000170, 0x12),
            (0x06000178, 0x06000171, 0x12),
            (0x06000179, 0x06000172, 0x12),
            (0x0600017a, 0x06000173, 0x12),
            (0x0600066d, 0x06000668, 0x12),
            (0x0600066e, 0x06000669, 0x12),
            (0x0600066f, 0x0600066a, 0x10),
            (0x06000670, 0x0600066b, 0x11),
            (0x06000184, 0x0600017b, 0x12),
            (0x06000185, 0x0600017c, 0x12),
            (0x06000186, 0x0600017d, 0x10),
            (0x06000187, 0x0600017e, 0x11),
            (0x06000188, 0x0600017f, 0x10),
            (0x06000189, 0x06000180, 0x11),
            (0x0600018a, 0x06000181, 0x10),
            (0x0600018b, 0x06000182, 0x11),
            (0x06000211, 0x060001f2, 0x10),
            (0x06000212, 0x060001f3, 0x11),
            (0x06000215, 0x060001f6, 0x10),
            (0x06000216, 0x060001f7, 0x11),
            (0x0600021a, 0x060001fb, 0x12),
            (0x06000219, 0x060001fa, 0x14),
            (0x0600022b, 0x0600020e, 0x14),
            (0x0600022a, 0x0600020c, 0x16),
        ],
    },
    Profile {
        version: "6000.7.0f1",
        physics_mvid: 0xb9ad36d1ba5f01ba4898e708cf922c7f,
        old_hit: false,
        slots: [
            (0x060001a8, 0x060001a3, 0x12),
            (0x060001a9, 0x060001a4, 0x12),
            (0x060001aa, 0x060001a5, 0x12),
            (0x060001ab, 0x060001a6, 0x12),
            (0x060006c1, 0x060006bc, 0x12),
            (0x060006c2, 0x060006bd, 0x12),
            (0x060006c3, 0x060006be, 0x10),
            (0x060006c4, 0x060006bf, 0x11),
            (0x060001b5, 0x060001ac, 0x12),
            (0x060001b6, 0x060001ad, 0x12),
            (0x060001b7, 0x060001ae, 0x10),
            (0x060001b8, 0x060001af, 0x11),
            (0x060001b9, 0x060001b0, 0x10),
            (0x060001ba, 0x060001b1, 0x11),
            (0x060001bb, 0x060001b2, 0x10),
            (0x060001bc, 0x060001b3, 0x11),
            (0x0600024e, 0x0600022f, 0x10),
            (0x0600024f, 0x06000230, 0x11),
            (0x06000252, 0x06000233, 0x10),
            (0x06000253, 0x06000234, 0x11),
            (0x06000257, 0x06000238, 0x12),
            (0x06000256, 0x06000237, 0x14),
            (0x06000267, 0x0600024b, 0x14),
            (0x06000266, 0x06000249, 0x16),
        ],
    },
];

#[derive(Clone, Copy)]
enum Arg {
    I32,
    F32,
    Bool,
    StructRef(&'static str),
    FloatRef,
    BoolRef,
}
use Arg::*;
#[derive(Clone)]
enum Checked {
    Scalar(Arg),
    Structure(TypeHandle),
}
impl Arg {
    fn name(self) -> String {
        match self {
            I32 => "System.Int32".into(),
            F32 => "System.Single".into(),
            Self::Bool => "System.Boolean".into(),
            StructRef(name) => format!("{name}&"),
            FloatRef => "System.Single&".into(),
            BoolRef => "System.Boolean&".into(),
        }
    }

    fn check(
        self,
        vm: &mut Runtime,
        physics: usize,
        core: usize,
        declared: &TypeSig,
    ) -> Option<Checked> {
        let scalar = match self {
            I32 => TypeSig::I4,
            F32 => TypeSig::R4,
            Self::Bool => TypeSig::Bool,
            FloatRef => TypeSig::ByRef(Box::new(TypeSig::R4)),
            BoolRef => TypeSig::ByRef(Box::new(TypeSig::Bool)),
            StructRef(name) => {
                let TypeSig::ByRef(inner) = declared else {
                    return None;
                };
                let TypeSig::ValueType(token) = **inner else {
                    return None;
                };
                let expected = vm
                    .find_type(if name == HIT { physics } else { core }, name)
                    .ok()?;
                let actual = vm.resolve_type(physics, token, &[], &[]).ok()?;
                return (actual == expected).then_some(Checked::Structure(expected));
            }
        };
        (declared == &scalar).then_some(Checked::Scalar(self))
    }
}
impl Checked {
    fn accepts(&self, vm: &mut Runtime, value: &Value) -> R<bool> {
        Ok(match self {
            Checked::Structure(ty) => mono6::valid_reference(vm, value, Some(ty))?,
            Checked::Scalar(a) => match (a, value) {
                (I32 | Arg::Bool, Value::I32(_)) | (F32, Value::F32(_)) => true,
                (FloatRef, Value::ByRef(r)) => matches!(vm.read_byref(r)?, Value::F32(_)),
                (BoolRef, Value::ByRef(r)) => matches!(vm.read_byref(r)?, Value::I32(_)),
                _ => false,
            },
        })
    }
}
fn signatures(action: Action) -> (&'static [Arg], TypeSig) {
    match action {
        Get(_, Int(_)) => (&[], TypeSig::I4),
        Get(_, Float(_)) => (&[], TypeSig::R4),
        Get(_, KindOf::Bool) => (&[], TypeSig::Bool),
        Set(_, Int(_)) => (&[I32], TypeSig::Void),
        Set(_, Float(_)) => (&[F32], TypeSig::Void),
        Set(_, KindOf::Bool) => (&[Arg::Bool], TypeSig::Void),
        Get(_, Vector(_)) | Set(_, Vector(_)) => (&[StructRef(VECTOR)], TypeSig::Void),
        Bounds => (&[StructRef(BOUNDS)], TypeSig::Void),
        Closest => (&[StructRef(VECTOR), StructRef(VECTOR)], TypeSig::Void),
        ClosestBounds => (
            &[StructRef(VECTOR), StructRef(VECTOR), FloatRef],
            TypeSig::Void,
        ),
        Raycast => (
            &[StructRef(RAY), F32, BoolRef, StructRef(HIT)],
            TypeSig::Void,
        ),
    }
}
fn mounted(e: &Engine) -> bool {
    let Some(i) = e.bundles().ok().and_then(|b| b.resource_file) else {
        return false;
    };
    e.files()
        .ok()
        .and_then(|f| f.files.get(i).map(|m| m.file.platform))
        == Some(24)
}
fn admitted(vm: &Runtime, e: &Engine) -> Option<(&'static Profile, usize, usize)> {
    if !mounted(e) {
        return None;
    }
    let profile = PROFILES.iter().find(|p| p.version == e.unity_version)?;
    let (core, _) = vm
        .assemblies()
        .find(|(_, a)| a.name == CORE && mono6::verified_linux_core(e, a.module_version_id))?;
    let (physics, _) = vm.assemblies().find(|(_, a)| {
        a.name == PHYSICS && u128::from_le_bytes(a.module_version_id) == profile.physics_mvid
    })?;
    Some((profile, core, physics))
}

// These sibling 3D colliders share the exact mounted .NET PhysicsModule
// and Core owner; each caller still verifies its own MethodDefs and types.
pub(super) fn verified_modules(vm: &Runtime, e: &Engine) -> Option<(usize, usize)> {
    admitted(vm, e).map(|(_, core, physics)| (core, physics))
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((profile, core, physics)) = admitted(vm, e) else {
        return;
    };
    let Some(types) = OWNERS
        .iter()
        .map(|(owner, _)| vm.find_type(physics, owner).ok())
        .collect::<Option<Vec<_>>>()
    else {
        return;
    };
    for (index, entry) in CALLS.into_iter().enumerate() {
        // 6000.7's returned Collider EntityId is not an old World i32.
        if matches!(entry.action, Raycast) && !profile.old_hit {
            continue;
        }
        let (leaf, caller, at) = profile.slots[index];
        let Ok(m) = vm.assembly(physics) else {
            continue;
        };
        let (Ok(l), Ok(c)) = (m.method(leaf), m.method(caller)) else {
            continue;
        };
        let (owner, _) = OWNERS[entry.owner];
        let ty = &types[entry.owner];
        if l.owner != ty.token
            || c.owner != ty.token
            || l.name != entry.leaf
            || c.name != entry.leaf.trim_end_matches("_Injected")
            || !c
                .body
                .as_ref()
                .and_then(|b| b.code.get(at..at + 5))
                .is_some_and(|op| op[0] == 0x28 && op[1..] == leaf.to_le_bytes())
        {
            continue;
        }
        let (args, ret) = signatures(entry.action);
        let Some((TypeSig::I, tail)) = l.signature.params.split_first() else {
            continue;
        };
        if tail.len() != args.len()
            || !mono6::matches_call(l, &l.signature.params, &ret)
            || vm.has_any_binding(owner, entry.leaf, 1 + args.len(), true)
        {
            continue;
        }
        if matches!(entry.action, Raycast) {
            let Ok(hit) = vm.find_type(physics, HIT) else {
                continue;
            };
            let typed = m
                .fields
                .iter()
                .any(|f| f.owner == hit.token && f.name == "m_Collider" && f.ty == TypeSig::I4);
            if !typed {
                continue;
            }
        }
        let tail = tail.to_vec();
        let Some(checked) = args
            .iter()
            .zip(&tail)
            .map(|(n, t)| n.check(vm, physics, core, t))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let key = MethodKey {
            type_name: owner.into(),
            name: entry.leaf.into(),
            is_static: true,
            parameter_types: std::iter::once("System.IntPtr".into())
                .chain(args.iter().map(|a| a.name()))
                .collect(),
        };
        let (e, types) = (e.clone(), types.clone());
        vm.bind(key, move |vm, a| {
            let (Some(Value::NativeInt(raw)), rest) = (a.first(), a.get(1..).unwrap_or_default())
            else {
                return Err(host("primitive collider requires a typed IntPtr receiver"));
            };
            if *raw == 0 {
                return Err(world::null_reference());
            }
            let id = i32::try_from(*raw).map_err(|_| world::destroyed())?;
            let class = e.world()?.obj(id)?.class;
            let Some(expected) = OWNERS[..BASE].iter().position(|&(_, c)| c == class) else {
                return Err(host("Collider receiver is not a supported owned primitive"));
            };
            if entry.owner != BASE && entry.owner != expected {
                return Err(world::destroyed());
            }
            mono6::component_receiver(&e, vm, &types[expected], class, &a[0])?;
            if rest.len() != checked.len() {
                return Err(host("primitive collider argument arity"));
            }
            for (arg, check) in rest.iter().zip(&checked) {
                if !check.accepts(vm, arg)? {
                    return Err(host("primitive collider argument type"));
                }
            }
            invoke(&e, vm, id, entry.action, rest)
        });
    }
}

fn read(f: &Fields, key: &'static str, kind: KindOf, enabled: bool) -> R<Field> {
    Ok(match kind {
        Vector(default) => {
            let values = f
                .components(key)
                .unwrap_or_else(|| default.to_array().to_vec());
            if values.len() != 3 {
                return Err(host(format!("malformed collider {key}")));
            }
            Field::Floats(values)
        }
        Float(default) => Field::Float(f.float(key).unwrap_or(default.into())),
        Int(default) => Field::Int(f.int(key).unwrap_or(default.into())),
        KindOf::Bool => Field::Bool(f.bool(key).unwrap_or(key == "m_Enabled" && enabled)),
    })
}

fn invoke(e: &Engine, vm: &mut Runtime, id: i32, action: Action, a: &[Value]) -> R<Option<Value>> {
    match action {
        Get(key, kind) => {
            let data = {
                let w = e.world()?;
                let Kind::Component(c) = &w.obj(id)?.kind else {
                    return Err(world::destroyed());
                };
                read(&c.fields, key, kind, c.enabled)?
            };
            Ok(Some(match data {
                Field::Floats(v) => {
                    e.layouts.put_vec3(vm, &a[0], Vec3::from_slice(&v))?;
                    return Ok(None);
                }
                Field::Float(v) => Value::F32(v as f32),
                Field::Int(v) => Value::I32(v as i32),
                Field::Bool(v) => Value::I32(i32::from(v)),
                _ => return Err(host("primitive collider field has wrong shape")),
            }))
        }
        Set(key, kind) => {
            let value = match (kind, &a[0]) {
                (Vector(_), v) => Field::Floats(e.layouts.vec3(vm, v)?.to_array().to_vec()),
                (Float(_), Value::F32(v)) => Field::Float((*v).into()),
                (Int(_), Value::I32(v)) => Field::Int((*v).into()),
                (KindOf::Bool, Value::I32(v)) => Field::Bool(*v != 0),
                _ => return Err(host("invalid primitive collider setter")),
            };
            let mut w = e.world()?;
            let Kind::Component(c) = &w.obj(id)?.kind else {
                return Err(world::destroyed());
            };
            if read(&c.fields, key, kind, c.enabled)? == value {
                return Ok(None);
            }
            let Kind::Component(c) = &mut w.obj_mut(id)?.kind else {
                return Err(world::destroyed());
            };
            if !c.fields.set(key, value.clone()) {
                c.fields.0.push((key.into(), value.clone()));
            }
            if key == "m_Enabled"
                && let Field::Bool(enabled) = value
            {
                c.enabled = enabled;
            }
            Ok(None)
        }
        Bounds => {
            let (lo, hi) =
                geometry::placed(e, vm, id)?.map_or((Vec3::ZERO, Vec3::ZERO), |s| s.bounds());
            let center = e.layouts.new_vec3(vm, (lo + hi) * 0.5)?;
            let extents = e.layouts.new_vec3(vm, (hi - lo) * 0.5)?;
            let result = named(
                e,
                vm,
                BOUNDS,
                &[("m_Center", center), ("m_Extents", extents)],
            )?;
            put(vm, &a[0], result)?;
            Ok(None)
        }
        Closest | ClosestBounds => {
            let point = e.layouts.vec3(vm, &a[0])?;
            let shape = geometry::placed(e, vm, id)?;
            let closest = match (shape, action) {
                (Some(s), Closest) => s.closest_point(point),
                (Some(s), ClosestBounds) => {
                    let (lo, hi) = s.bounds();
                    point.clamp(lo, hi)
                }
                (None, Closest) => point,
                (None, ClosestBounds) => {
                    let w = e.world()?;
                    let tr = w.transform_of(w.owner(id)?)?;
                    w.world_matrix(tr)?.transform_point3(Vec3::ZERO)
                }
                _ => unreachable!(),
            };
            e.layouts.put_vec3(vm, &a[1], closest)?;
            if matches!(action, ClosestBounds) {
                // The official helper writes squared distance; public
                // ClosestPointOnBounds only returns out-position.
                put(vm, &a[2], Value::F32(closest.distance_squared(point)))?;
            }
            Ok(None)
        }
        Raycast => {
            let (origin, direction) = ray(e, vm, &a[0])?;
            let Value::F32(distance) = a[1] else {
                return Err(host("invalid ray max distance"));
            };
            let backfaces = auto::physics_flag(e, vm, "m_QueriesHitBackfaces", false)?;
            let hit = geometry::placed(e, vm, id)?
                .and_then(|s| s.ray_from_outside(origin, direction, distance, backfaces));
            let value = hit_value(e, vm, hit.as_ref().map(|h| (id, h)))?;
            put(vm, &a[3], value)?;
            put(vm, &a[2], Value::I32(i32::from(hit.is_some())))?;
            Ok(None)
        }
    }
}

#[cfg(test)]
#[path = "primitive_mono_tests.rs"]
mod tests;
