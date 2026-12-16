// SPDX-License-Identifier: MPL-2.0
//! Avatar queries over the serialized human skeleton: a human bone's
//! skeleton node (`m_Human.data.m_HumanBoneIndex`) selects its axes
//! (`m_Skeleton.data.m_Node[].m_AxesId` → `m_AxesArray[]`) with the pre and
//! post rotations, limit signs and length. Bones without a node or axes
//! report identity rotations and zero vectors/lengths. 2019.4 passes native
//! bone indices to the Internal_* calls; 2017.4 passes HumanBodyBones.
use super::*;
use crate::managed;
use super::super::physics::member;
use glam::{Quat, Vec3};
mod zy2017;

fn ints(v: Option<&managed::Value>) -> Vec<i64> {
    match v {
        Some(managed::Value::Array(items)) => items.iter().map(|i| props::num(Some(i)).unwrap_or(-1.0) as i64).collect(),
        _ => Vec::new(),
    }
}

/// The axes record of a native human bone.
pub(super) fn axes(f: &managed::Fields, bone: usize) -> Option<managed::Fields> {
    let node = *ints(props::field(f, "m_Avatar.m_Human.data.m_HumanBoneIndex")).get(bone)?;
    let node = usize::try_from(node).ok()?;
    let Some(managed::Value::Array(nodes)) = props::field(f, "m_Avatar.m_Human.data.m_Skeleton.data.m_Node") else { return None };
    let managed::Value::Struct(n) = nodes.get(node)? else { return None };
    let axes_id = usize::try_from(props::num(props::field(n, "m_AxesId"))? as i64).ok()?;
    let Some(managed::Value::Array(all)) = props::field(f, "m_Avatar.m_Human.data.m_Skeleton.data.m_AxesArray") else { return None };
    match all.get(axes_id)? {
        managed::Value::Struct(a) => Some(a.clone()),
        _ => None,
    }
}

pub(super) fn quat(a: &managed::Fields, name: &str) -> Quat {
    props::floats(props::field(a, name), 4).map_or(Quat::IDENTITY, |q| Quat::from_xyzw(q[0], q[1], q[2], q[3]))
}

fn bone(id: i32, mono: bool) -> Option<usize> {
    if mono {
        crate::humanoid::from_mono(id)
    } else {
        usize::try_from(id).ok().filter(|&b| b < crate::humanoid::BONES)
    }
}

/// A managed HumanDescription stored under its serialized names
/// (`m_HumanDescription`): bones with their limits, skeleton poses, the
/// twist/stretch parameters, root motion bone and flags.
pub(super) fn description_fields(e: &Engine, vm: &mut Runtime, desc: &Value) -> R<managed::Fields> {
    use managed::Value as F;
    let mut out = managed::Fields::default();
    let s = |vm: &Runtime, v: &Value| -> R<F> { Ok(F::String(if v.is_null() { String::new() } else { crate::native::text(vm, v)? })) };
    let mut human = Vec::new();
    let bones = member(vm, desc, "human")?;
    if !bones.is_null() {
        for b in vm.array_values(&bones)? {
            let lim = member(vm, &b, "limit")?;
            let v3 = |vm: &mut Runtime, n: &str| -> R<F> { let v = member(vm, &lim, n)?; Ok(F::Floats(e.layouts.vec3(vm, &v)?.to_array().into())) };
            let limit = managed::Fields(vec![
                ("m_Min".into(), v3(vm, "m_Min")?),
                ("m_Max".into(), v3(vm, "m_Max")?),
                ("m_Value".into(), v3(vm, "m_Center")?),
                ("m_Length".into(), F::Float(f64::from(crate::native::math::f32_arg(&member(vm, &lim, "m_AxisLength")?)?))),
                ("m_Modified".into(), F::Bool(member(vm, &lim, "m_UseDefaultValues")?.as_i32()? == 0)),
            ]);
            human.push(F::Struct(managed::Fields(vec![
                ("m_BoneName".into(), s(vm, &member(vm, &b, "m_BoneName")?)?),
                ("m_HumanName".into(), s(vm, &member(vm, &b, "m_HumanName")?)?),
                ("m_Limit".into(), F::Struct(limit)),
            ])));
        }
    }
    let mut skeleton = Vec::new();
    let bones = member(vm, desc, "skeleton")?;
    if !bones.is_null() {
        for b in vm.array_values(&bones)? {
            let v = |vm: &mut Runtime, n: &str, k: usize| -> R<F> { let x = member(vm, &b, n)?; Ok(F::Floats(e.layouts.read(vm, if k == 4 { "UnityEngine.Quaternion" } else { "UnityEngine.Vector3" }, &x)?)) };
            skeleton.push(F::Struct(managed::Fields(vec![
                ("m_Name".into(), s(vm, &member(vm, &b, "name")?)?),
                ("m_ParentName".into(), s(vm, &member(vm, &b, "parentName")?)?),
                ("m_Position".into(), v(vm, "position", 3)?),
                ("m_Rotation".into(), v(vm, "rotation", 4)?),
                ("m_Scale".into(), v(vm, "scale", 3)?),
            ])));
        }
    }
    props::set_field(&mut out, "m_Human", F::Array(human));
    props::set_field(&mut out, "m_Skeleton", F::Array(skeleton));
    for name in DESCRIPTION_FLOATS {
        let v = crate::native::math::f32_arg(&member(vm, desc, name)?)?;
        props::set_field(&mut out, name, F::Float(f64::from(v)));
    }
    props::set_field(&mut out, "m_RootMotionBoneName", s(vm, &member(vm, desc, "m_RootMotionBoneName")?)?);
    for name in DESCRIPTION_FLAGS {
        props::set_field(&mut out, name, F::Bool(member(vm, desc, name)?.as_i32()? != 0));
    }
    Ok(out)
}

const DESCRIPTION_FLOATS: [&str; 8] =
    ["m_ArmTwist", "m_ForeArmTwist", "m_UpperLegTwist", "m_LegTwist", "m_ArmStretch", "m_LegStretch", "m_FeetSpacing", "m_GlobalScale"];
const DESCRIPTION_FLAGS: [&str; 3] = ["m_HasTranslationDoF", "m_HasExtraRoot", "m_SkeletonHasParents"];

/// `Avatar.humanDescription` (2019.4 35ADB0): copies the description held
/// at Avatar +144. An avatar without one has the constructor's (CF8690)
/// values: twists 0.5, stretches 0.05, global scale 1, skeleton parents.
fn human_description(e: &Engine, vm: &mut Runtime, f: &managed::Fields) -> R<Value> {
    use managed::Value as F;
    let get = |name: &str| props::field(f, &format!("m_HumanDescription.{name}"));
    let string = |vm: &mut Runtime, v: Option<&F>| -> R<Value> {
        let s = match v { Some(F::String(s)) => s.as_str(), _ => "" };
        Ok(e.string(vm, s)?.unwrap_or(Value::Null))
    };
    let v3 = |vm: &mut Runtime, v: Option<&F>, d: [f32; 3]| e.layouts.make(vm, "UnityEngine.Vector3", &props::floats(v, 3).unwrap_or(d.to_vec()));
    let mut human = Vec::new();
    if let Some(F::Array(items)) = get("m_Human") {
        for item in items {
            let F::Struct(b) = item else { continue };
            let lim = match props::field(b, "m_Limit") { Some(F::Struct(l)) => l.clone(), _ => managed::Fields::default() };
            let fields = [
                ("m_Min", v3(vm, props::field(&lim, "m_Min"), [0.; 3])?),
                ("m_Max", v3(vm, props::field(&lim, "m_Max"), [0.; 3])?),
                ("m_Center", v3(vm, props::field(&lim, "m_Value"), [0.; 3])?),
                ("m_AxisLength", Value::F32(props::num(props::field(&lim, "m_Length")).unwrap_or(0.) as f32)),
                ("m_UseDefaultValues", Value::I32(i32::from(!lim.bool("m_Modified").unwrap_or(false)))),
            ];
            let limit = super::super::physics::named(e, vm, "UnityEngine.HumanLimit", &fields)?;
            let fields = [
                ("m_BoneName", string(vm, props::field(b, "m_BoneName"))?),
                ("m_HumanName", string(vm, props::field(b, "m_HumanName"))?),
                ("limit", limit),
            ];
            human.push(super::super::physics::named(e, vm, "UnityEngine.HumanBone", &fields)?);
        }
    }
    let mut skeleton = Vec::new();
    if let Some(F::Array(items)) = get("m_Skeleton") {
        for item in items {
            let F::Struct(b) = item else { continue };
            let rotation = props::floats(props::field(b, "m_Rotation"), 4).unwrap_or(vec![0., 0., 0., 1.]);
            let fields = [
                ("name", string(vm, props::field(b, "m_Name"))?),
                ("parentName", string(vm, props::field(b, "m_ParentName"))?),
                ("position", v3(vm, props::field(b, "m_Position"), [0.; 3])?),
                ("rotation", e.layouts.make(vm, "UnityEngine.Quaternion", &rotation)?),
                ("scale", v3(vm, props::field(b, "m_Scale"), [1.; 3])?),
            ];
            skeleton.push(super::super::physics::named(e, vm, "UnityEngine.SkeletonBone", &fields)?);
        }
    }
    let bone_ty = e.managed_type(vm, "UnityEngine.HumanBone")?;
    let skeleton_ty = e.managed_type(vm, "UnityEngine.SkeletonBone")?;
    let mut fields = vec![
        ("human", Value::Object(vm.new_array(bone_ty, human)?)),
        ("skeleton", Value::Object(vm.new_array(skeleton_ty, skeleton)?)),
    ];
    for (name, default) in DESCRIPTION_FLOATS.into_iter().zip([0.5, 0.5, 0.5, 0.5, 0.05, 0.05, 0., 1.]) {
        fields.push((name, Value::F32(props::num(get(name)).unwrap_or(default) as f32)));
    }
    fields.push(("m_RootMotionBoneName", string(vm, get("m_RootMotionBoneName"))?));
    for (name, default) in DESCRIPTION_FLAGS.into_iter().zip([false, false, true]) {
        let v = match get(name) { Some(F::Bool(b)) => *b, Some(other) => props::num(Some(other)).unwrap_or(0.) != 0., None => default };
        fields.push((name, Value::I32(i32::from(v))));
    }
    super::super::physics::named(e, vm, "UnityEngine.HumanDescription", &fields)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    zy2017::install(vm, e);
    on(vm, e, "UnityEngine.Avatar", &["get_humanDescription_Injected"], 1, false, |e, vm, a| {
        let id = e.world()?.id(&a[0])?;
        let (f, _) = props::component_fields(e, id)?;
        let value = human_description(e, vm, &f)?;
        crate::native::math::put(vm, &a[1], value)?;
        Ok(None)
    });
    const AV: &str = "UnityEngine.Avatar";
    fn fields(e: &Engine, v: &Value) -> R<managed::Fields> {
        let id = e.world()?.id(v)?;
        Ok(props::component_fields(e, id)?.0)
    }
    on(vm, e, AV, &["get_isValid"], 0, false, |e, _, a| Ok(Some(Value::I32(i32::from(props::field(&fields(e, &a[0])?, "m_Avatar").is_some())))));
    // Editor-side tuning (muscle limits in degrees, human parameters such
    // as twist and stretch): kept on the avatar; muscle-space retargeting
    // does not consume them yet.
    on(vm, e, AV, &["SetMuscleMinMax"], 3, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        let (muscle, min, max) = (a[1].as_i32()?, crate::native::math::f32_arg(&a[2])?, crate::native::math::f32_arg(&a[3])?);
        props::update_fields(e, id, |f| props::set_field(f, &format!("crysirror.muscleLimit{muscle}"), managed::Value::Floats(vec![min, max])))?;
        Ok(None)
    });
    on(vm, e, AV, &["SetParameter"], 2, false, |e, _, a| {
        let id = e.world()?.id(&a[0])?;
        let (parameter, value) = (a[1].as_i32()?, crate::native::math::f32_arg(&a[2])?);
        props::update_fields(e, id, |f| props::set_field(f, &format!("crysirror.humanParameter{parameter}"), managed::Value::Float(f64::from(value))))?;
        Ok(None)
    });
    on(vm, e, AV, &["get_isHuman"], 0, false, |e, _, a| {
        Ok(Some(Value::I32(i32::from(!ints(props::field(&fields(e, &a[0])?, "m_Avatar.m_HumanSkeletonIndexArray")).is_empty()))))
    });
    for (name, mono) in [("Internal_GetAxisLength", false), ("GetAxisLength", true)] {
        on(vm, e, AV, &[name], 1, false, move |e, _, a| {
            let f = fields(e, &a[0])?;
            let len = bone(a[1].as_i32()?, mono).and_then(|b| axes(&f, b)).and_then(|x| props::num(props::field(&x, "m_Length")));
            Ok(Some(Value::F32(len.unwrap_or(0.0) as f32)))
        });
    }
    // (field, 2019 name, 2017 name)
    for (field, modern, legacy) in [("m_PreQ", "Internal_GetPreRotation_Injected", "INTERNAL_CALL_GetPreRotation"), ("m_PostQ", "Internal_GetPostRotation_Injected", "INTERNAL_CALL_GetPostRotation")] {
        let get = move |e: &Engine, vm: &mut Runtime, this: &Value, human: &Value, out: &Value, mono: bool| -> R<()> {
            let f = fields(e, this)?;
            let q = bone(human.as_i32()?, mono).and_then(|b| axes(&f, b)).map_or(Quat::IDENTITY, |x| quat(&x, field));
            let v = e.layouts.make(vm, "UnityEngine.Quaternion", &q.to_array())?;
            crate::native::math::put(vm, out, v)
        };
        on(vm, e, AV, &[modern], 2, false, move |e, vm, a| { get(e, vm, &a[0], &a[1], &a[2], false)?; Ok(None) });
        on(vm, e, AV, &[legacy], 3, true, move |e, vm, a| { get(e, vm, &a[0], &a[1], &a[2], true)?; Ok(None) });
    }
    let sign = |e: &Engine, vm: &mut Runtime, this: &Value, human: &Value, out: &Value, mono: bool| -> R<()> {
        let f = fields(e, this)?;
        let s = bone(human.as_i32()?, mono).and_then(|b| axes(&f, b)).and_then(|x| props::floats(props::field(&x, "m_Sgn"), 3)).map_or(Vec3::ZERO, |v| Vec3::new(v[0], v[1], v[2]));
        e.layouts.put_vec3(vm, out, s)
    };
    on(vm, e, AV, &["Internal_GetLimitSign_Injected"], 2, false, move |e, vm, a| { sign(e, vm, &a[0], &a[1], &a[2], false)?; Ok(None) });
    on(vm, e, AV, &["INTERNAL_CALL_GetLimitSign"], 3, true, move |e, vm, a| { sign(e, vm, &a[0], &a[1], &a[2], true)?; Ok(None) });
}
