// SPDX-License-Identifier: MPL-2.0
//! Typed native AABB operations on verified Linux standalone Mono modules.
//! Both override spaces feed the same live renderer and culling path.
use super::{
    BoundsPair, default_local_bounds, modern_mono::receiver, transform_bounds,
    world_bounds_override,
};
use crate::native::{
    Engine, R, Shared,
    bind::{
        props,
        props::mono6::{matches_call, valid_reference, verified_linux_core},
    },
    host,
};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value, metadata::TypeSig, runtime::MethodKey, value::FieldHandle,
};
use glam::Vec3;

const RENDERER: &str = "UnityEngine.Renderer";
const BOUNDS: &str = "UnityEngine.Bounds";

#[derive(Clone, Copy)]
enum Space {
    World,
    Local,
}

#[derive(Clone, Copy)]
enum Operation {
    Get,
    Set,
    Reset,
    Has,
}

#[derive(Clone)]
struct Aabb {
    ty: TypeHandle,
    center: FieldHandle,
    extents: FieldHandle,
}

impl Aabb {
    fn new(vm: &mut Runtime, ty: TypeHandle, vec_ty: &TypeHandle) -> R<Self> {
        let fields = vm.instance_fields(&ty)?;
        let mut center = None;
        let mut extents = None;
        for field in fields {
            let def = vm.assembly(field.assembly)?.field(field.token)?.clone();
            if def.ty != TypeSig::ValueType(vec_ty.token) || field.assembly != ty.assembly {
                return Err(host("Renderer Bounds has a foreign field layout"));
            }
            match def.name.as_str() {
                "m_Center" => center = Some(field),
                "m_Extents" => extents = Some(field),
                _ => return Err(host("unknown Renderer Bounds field")),
            }
        }
        Ok(Self {
            ty,
            center: center.ok_or_else(|| host("missing Renderer Bounds center"))?,
            extents: extents.ok_or_else(|| host("missing Renderer Bounds extents"))?,
        })
    }

    fn read(&self, e: &Engine, vm: &mut Runtime, value: &Value) -> R<BoundsPair> {
        if !valid_reference(vm, value, Some(&self.ty))? {
            return Err(host("Renderer Bounds needs a typed reference"));
        }
        let Value::ByRef(addr) = value else {
            return Err(host("Renderer Bounds needs a reference"));
        };
        let inner = vm.read_byref(addr)?;
        self.unpack(e, vm, &inner)
    }

    fn unpack(&self, e: &Engine, vm: &mut Runtime, value: &Value) -> R<BoundsPair> {
        let Value::Struct(x) = value else {
            return Err(host("Renderer Bounds needs a struct"));
        };
        if x.ty != self.ty {
            return Err(host("Renderer Bounds has a mismatched type"));
        }
        let c = x
            .fields
            .get(&self.center)
            .ok_or_else(|| host("Renderer Bounds center"))?;
        let n = x
            .fields
            .get(&self.extents)
            .ok_or_else(|| host("Renderer Bounds extents"))?;
        let c = e.layouts.vec3(vm, c)?;
        let n = e.layouts.vec3(vm, n)?;
        if !c.is_finite() || !n.is_finite() || n.min_element() < 0.0 {
            return Err(host(
                "Renderer Bounds must be finite with nonnegative extents",
            ));
        }
        Ok((c, n))
    }

    fn write(&self, e: &Engine, vm: &mut Runtime, value: &Value, (c, n): BoundsPair) -> R<()> {
        if !valid_reference(vm, value, Some(&self.ty))? {
            return Err(host("Renderer Bounds output needs a typed reference"));
        }
        let Value::ByRef(addr) = value else {
            return Err(host("Renderer Bounds output requires a reference"));
        };
        let v = self.pack(e, vm, (c, n))?;
        vm.write_byref(addr, v)
    }

    fn pack(&self, e: &Engine, vm: &mut Runtime, (c, n): BoundsPair) -> R<Value> {
        let Value::Struct(mut s) = vm.default_value(&self.ty)? else {
            return Err(host("Renderer Bounds layout"));
        };
        s.fields
            .insert(self.center.clone(), e.layouts.new_vec3(vm, c)?);
        s.fields
            .insert(self.extents.clone(), e.layouts.new_vec3(vm, n)?);
        Ok(Value::Struct(s))
    }
}

fn default_bound(e: &Engine, vm: &mut Runtime, id: i32) -> R<BoundsPair> {
    if e.world()?.obj(id)?.class == super::CLASS_SKINNED_MESH_RENDERER {
        // Skinned assets can have precomputed instance-local animation
        // bounds not equal to their source mesh's rest-pose bounds.
        let (f, _) = props::component_fields(e, id)?;
        if let Some(aabb) = f.fields("m_AABB")
            && let (Some(c), Some(n)) = (aabb.components("m_Center"), aabb.components("m_Extent"))
            && let (Ok(c), Ok(n)) = (
                <[f32; 3]>::try_from(c.as_slice()),
                <[f32; 3]>::try_from(n.as_slice()),
            )
            && c.into_iter().all(f32::is_finite)
            && n.into_iter().all(|x| x.is_finite() && x >= 0.0)
        {
            return Ok((Vec3::from_array(c), Vec3::from_array(n)));
        }
    }
    default_local_bounds(e, vm, id)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    let Some((asm, _)) = vm.assemblies().find(|(_, a)| {
        a.name == "UnityEngine.CoreModule" && verified_linux_core(e, a.module_version_id)
    }) else {
        return;
    };
    let (Ok(renderer), Ok(bounds), Ok(vec)) = (
        vm.find_type(asm, RENDERER),
        vm.find_type(asm, BOUNDS),
        vm.find_type(asm, "UnityEngine.Vector3"),
    ) else {
        return;
    };
    let Ok(layout) = Aabb::new(vm, bounds, &vec) else {
        return;
    };
    for (name, space, op) in [
        ("get_bounds_Injected", Space::World, Operation::Get),
        ("set_bounds_Injected", Space::World, Operation::Set),
        ("get_localBounds_Injected", Space::Local, Operation::Get),
        ("set_localBounds_Injected", Space::Local, Operation::Set),
        ("ResetBounds_Injected", Space::World, Operation::Reset),
        ("ResetLocalBounds_Injected", Space::Local, Operation::Reset),
        (
            "Internal_HasCustomBounds_Injected",
            Space::World,
            Operation::Has,
        ),
        (
            "Internal_HasCustomLocalBounds_Injected",
            Space::Local,
            Operation::Has,
        ),
    ] {
        let by_ref = [
            TypeSig::I,
            TypeSig::ByRef(Box::new(TypeSig::ValueType(layout.ty.token))),
        ];
        let (sig, names, ret): (&[TypeSig], &[&str], TypeSig) = match op {
            Operation::Get | Operation::Set => (
                &by_ref,
                &["System.IntPtr", "UnityEngine.Bounds&"],
                TypeSig::Void,
            ),
            Operation::Reset => (&[TypeSig::I], &["System.IntPtr"], TypeSig::Void),
            Operation::Has => (&[TypeSig::I], &["System.IntPtr"], TypeSig::Bool),
        };
        let Ok(method) = vm.find_method(asm, RENDERER, name, sig.len()) else {
            continue;
        };
        let Ok(def) = vm.assembly(asm).and_then(|a| a.method(method.token)) else {
            continue;
        };
        if !matches_call(def, sig, &ret) || vm.has_any_binding(RENDERER, name, sig.len(), true) {
            continue;
        }
        let (e, renderer, layout) = (e.clone(), renderer.clone(), layout.clone());
        vm.bind(
            MethodKey::new(RENDERER, name, names, true),
            move |vm, args| {
                let raw = args
                    .first()
                    .ok_or_else(|| host("missing Renderer Bounds receiver"))?;
                let id = receiver(&e, vm, &renderer, raw)?;
                let state = e
                    .gfx()?
                    .renderer_bounds
                    .get(&id)
                    .copied()
                    .unwrap_or_default();
                let previous = match space {
                    Space::World => state.world,
                    Space::Local => state.local,
                };
                match (op, args) {
                    (Operation::Get, [_, out]) => {
                        let resolved = match space {
                            Space::Local => match previous {
                                Some(bounds) => bounds,
                                None => default_bound(&e, vm, id)?,
                            },
                            Space::World => match world_bounds_override(&e, id)? {
                                Some(bounds) => bounds,
                                None => {
                                    let local = default_bound(&e, vm, id)?;
                                    transform_bounds(&e, id, local)?
                                }
                            },
                        };
                        layout.write(&e, vm, out, resolved)?;
                        Ok(None)
                    }
                    (Operation::Has, [_]) => Ok(Some(Value::I32(i32::from(previous.is_some())))),
                    (Operation::Reset | Operation::Set, _) => {
                        let next = match (op, args) {
                            (Operation::Set, [_, input]) => Some(layout.read(&e, vm, input)?),
                            (Operation::Reset, [_]) => None,
                            _ => return Err(host("unexpected Renderer Bounds arguments")),
                        };
                        let mut state = state;
                        match space {
                            Space::World => state.world = next,
                            Space::Local => state.local = next,
                        }
                        let mut gfx = e.gfx()?;
                        if state.world.is_some() || state.local.is_some() {
                            gfx.renderer_bounds.insert(id, state);
                        } else {
                            gfx.renderer_bounds.remove(&id);
                        }
                        Ok(None)
                    }
                    _ => Err(host("unexpected Renderer Bounds calling shape")),
                }
            },
        );
    }
}

#[cfg(test)]
#[path = "modern_bounds_tests.rs"]
mod tests;
