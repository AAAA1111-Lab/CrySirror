// SPDX-License-Identifier: MPL-2.0
//! CPU-owned global properties of the original Win64 5.5.6f1 Player.
use super::{Engine, R, Runtime, Shared, Value, f32_arg, host};
use crate::native::gfx::Gfx;
use crysirror_dotnet::clr::{
    TypeHandle,
    metadata::TypeSig,
    runtime::MethodKey,
    value::{ObjectData, ObjectRef},
};
use glam::{Mat4, Vec4};

const OWNER: &str = "UnityEngine.Shader";
const WIN64_MVID: [u8; 16] = [
    0xd2, 0xa1, 0x61, 0x50, 0xff, 0x0e, 0xa6, 0x40, 0xbe, 0x16, 0xa6, 0xc1, 0x75, 0x23, 0xd8, 0x09,
];

#[derive(Clone, Copy)]
enum Kind {
    Float = 0,
    Vector = 1,
    Matrix = 2,
}

#[derive(Clone, Copy)]
enum Mode {
    Set,
    Get,
    GetInt,
    GetColor,
    SetArray,
    GetArray,
    SetList,
    GetList,
}

struct Slot {
    token: u32,
    name: &'static str,
    kind: Kind,
    mode: Mode,
}

const SLOTS: [Slot; 20] = {
    use Kind::*;
    use Mode::*;
    [
        Slot::new(0x06000c42, "INTERNAL_CALL_SetGlobalVector", Vector, Set),
        Slot::new(0x06000c46, "SetGlobalFloat", Float, Set),
        Slot::new(0x06000c4b, "INTERNAL_CALL_SetGlobalMatrix", Matrix, Set),
        Slot::new(0x06000c63, "GetGlobalFloat", Float, Get),
        Slot::new(0x06000c65, "GetGlobalInt", Float, GetInt),
        Slot::new(0x06000c68, "INTERNAL_CALL_GetGlobalVector", Vector, Get),
        Slot::new(0x06000c6b, "INTERNAL_CALL_GetGlobalColor", Vector, GetColor),
        Slot::new(0x06000c6e, "INTERNAL_CALL_GetGlobalMatrix", Matrix, Get),
        Slot::new(0x06000c53, "SetGlobalFloatArrayImpl", Float, SetArray),
        Slot::new(0x06000c59, "SetGlobalVectorArrayImpl", Vector, SetArray),
        Slot::new(0x06000c5f, "SetGlobalMatrixArrayImpl", Matrix, SetArray),
        Slot::new(0x06000c76, "GetGlobalFloatArrayImpl", Float, GetArray),
        Slot::new(0x06000c7c, "GetGlobalVectorArrayImpl", Vector, GetArray),
        Slot::new(0x06000c82, "GetGlobalMatrixArrayImpl", Matrix, GetArray),
        Slot::new(0x06000c50, "SetGlobalFloatArrayImplList", Float, SetList),
        Slot::new(0x06000c56, "SetGlobalVectorArrayImplList", Vector, SetList),
        Slot::new(0x06000c5c, "SetGlobalMatrixArrayImplList", Matrix, SetList),
        Slot::new(0x06000c73, "GetGlobalFloatArrayImplList", Float, GetList),
        Slot::new(0x06000c79, "GetGlobalVectorArrayImplList", Vector, GetList),
        Slot::new(0x06000c7f, "GetGlobalMatrixArrayImplList", Matrix, GetList),
    ]
};

impl Kind {
    fn element(self) -> &'static str {
        match self {
            Self::Float => "System.Single",
            Self::Vector => "UnityEngine.Vector4",
            Self::Matrix => "UnityEngine.Matrix4x4",
        }
    }

    fn width(self) -> usize {
        match self {
            Self::Float => 1,
            Self::Vector => 4,
            Self::Matrix => 16,
        }
    }

    fn element_type(self, e: &Engine, vm: &mut Runtime) -> R<TypeHandle> {
        if self.width() == 1 {
            Ok(vm.builtin(self.element()))
        } else {
            e.managed_type(vm, self.element())
        }
    }

    fn list_parts(
        self,
        e: &Engine,
        vm: &mut Runtime,
        value: &Value,
    ) -> R<(ObjectRef, ObjectRef, usize)> {
        let list = value.as_object()?;
        let expected = self.element_type(e, vm)?;
        let ty = vm.runtime_type(value)?;
        let mut base = ty.clone();
        base.generic_args.clear();
        if ty.generic_args.as_slice() != std::slice::from_ref(&expected)
            || vm.type_name(&base)? != "System.Collections.Generic.List`1"
            || (!base.is_builtin() && vm.assembly(base.assembly)?.name != "mscorlib")
        {
            return Err(host("wrong element type for .555 Shader property list"));
        }
        let (array, count) = vm.list_backing(list)?;
        match vm.heap.get(array)? {
            ObjectData::Array {
                element_type,
                elements,
                lengths,
                lower_bounds,
                ..
            } if *element_type == expected
                && lengths.len() == 1
                && lower_bounds == &[0]
                && count <= elements.len() =>
            {
                Ok((list, array, count))
            }
            _ => Err(host("wrong backing storage for .555 Shader property list")),
        }
    }

    fn owned_list_values(self, e: &Engine, vm: &mut Runtime, value: &Value) -> R<Vec<Value>> {
        let (_, array, count) = self.list_parts(e, vm, value)?;
        let ObjectData::Array { elements, .. } = vm.heap.get(array)? else {
            return Err(host("expected a .555 Shader list backing array"));
        };
        // Copy the logical prefix, not the capacity or caller-managed references.
        Ok(elements.iter().take(count).collect())
    }

    fn has_scalar(self, g: &Gfx, name: &str) -> bool {
        match self {
            Self::Float => g.global_floats.contains_key(name),
            Self::Vector => g.global_vectors.contains_key(name),
            Self::Matrix => g.global_matrices.contains_key(name),
        }
    }

    fn publish_first(self, g: &mut Gfx, name: String, first: &[f32]) {
        match self {
            Self::Float => {
                g.global_floats.insert(name, first[0]);
            }
            Self::Vector => {
                g.global_vectors.insert(name, Vec4::from_slice(first));
            }
            Self::Matrix => {
                g.global_matrices.insert(name, Mat4::from_cols_slice(first));
            }
        }
    }

    fn array<'a>(self, g: &'a Gfx, name: &str) -> Option<&'a Vec<f32>> {
        let kind = self as usize;
        if g.legacy55_shader_projected_array.get(name) == Some(&kind) {
            g.global_arrays.get(name)
        } else {
            g.legacy55_shader_extra_arrays[kind].get(name)
        }
    }

    fn publish(
        self,
        e: &Engine,
        name: String,
        mut flat: Vec<f32>,
        array: bool,
        preserve_list_diagnostics: bool,
    ) -> R<()> {
        let mut g = e.gfx()?;
        let width = self.width();
        let kind = self as usize;
        let active = g.legacy55_shader_projected_array.get(&name).copied();
        if !array {
            let old = if active == Some(kind) {
                g.global_arrays.get_mut(&name)
            } else {
                g.legacy55_shader_extra_arrays[kind].get_mut(&name)
            };
            if let Some(old) = old {
                old[..width].copy_from_slice(&flat);
            }
            self.publish_first(&mut g, name, &flat);
            return Ok(());
        }

        let len = flat.len() / width;
        let old = if active == Some(kind) {
            g.global_arrays.remove(&name)
        } else {
            g.legacy55_shader_extra_arrays[kind].remove(&name)
        };
        let overflow = old
            .as_ref()
            .map(|v| v.len() / width)
            .filter(|&cap| len > cap);
        if let Some(mut old) = old {
            // Keep the previous shape and preserve its tail.
            let n = old.len().min(flat.len());
            old[..n].copy_from_slice(&flat[..n]);
            flat = old;
        } else if self.has_scalar(&g, &name) {
            drop(g);
            // Original scalar-created properties have zero array capacity.
            array_limit_warning(e, &name, len, 0, preserve_list_diagnostics);
            return Ok(());
        }

        // Preserve the existing renderer/list projection. Move an older
        // type's allocation to the side without cloning the array.
        self.publish_first(&mut g, name.clone(), &flat[..width]);
        if let Some(other) = active
            && other != kind
            && let Some(old) = g.global_arrays.remove(&name)
        {
            g.legacy55_shader_extra_arrays[other].insert(name.clone(), old);
        }
        g.legacy55_shader_projected_array.insert(name.clone(), kind);
        g.global_arrays.insert(name.clone(), flat);
        drop(g);
        if let Some(cap) = overflow {
            array_limit_warning(e, &name, len, cap, preserve_list_diagnostics);
        }
        Ok(())
    }
}

fn array_limit_warning(e: &Engine, name: &str, incoming: usize, previous: usize, repeat: bool) {
    let message = format!(
        "Property ({name}) exceeds previous array size ({incoming} vs {previous}). Cap to previous size."
    );
    if !repeat {
        e.warn(message);
    } else if let Ok(mut log) = e.log.lock()
        && log.len() < 10_000
    {
        // The stock List leaves each report the warning even when their
        // property and sizes are identical. Honor the existing app log
        // bound without changing Engine::warn or writing outside the app.
        log.push(message);
    }
}

// win64 cvttss2si gives the signed indefinite value for invalid conversion,
// not a saturating conversion, and truncates finite fractions toward zero.
fn legacy_int(x: f32) -> i32 {
    if (-2_147_483_648.0..2_147_483_648.0).contains(&x) {
        x as i32
    } else {
        i32::MIN
    }
}

impl Slot {
    const fn new(token: u32, name: &'static str, kind: Kind, mode: Mode) -> Self {
        Self {
            token,
            name,
            kind,
            mode,
        }
    }

    fn signature_keys(&self) -> &'static [&'static str] {
        use Kind::*;
        use Mode::*;
        match (self.kind, self.mode) {
            (_, GetInt | GetArray) | (Float, Get) => &["System.Int32"],
            (_, GetColor) => &["System.Int32", "UnityEngine.Color&"],
            (Float, Set) => &["System.Int32", "System.Single"],
            (Vector, Set | Get) => &["System.Int32", "UnityEngine.Vector4&"],
            (Matrix, Set | Get) => &["System.Int32", "UnityEngine.Matrix4x4&"],
            (Float, SetArray) => &["System.Int32", "System.Single[]"],
            (Vector, SetArray) => &["System.Int32", "UnityEngine.Vector4[]"],
            (Matrix, SetArray) => &["System.Int32", "UnityEngine.Matrix4x4[]"],
            (_, SetList | GetList) => &["System.Int32", "System.Object"],
        }
    }

    fn run(&self, e: &Engine, vm: &mut Runtime, a: &[Value]) -> R<Option<Value>> {
        use Mode::*;
        let id = a[0].as_i32()?;
        let name = e.gfx()?.registered_property_name(id).map(str::to_owned);
        let kind = self.kind;
        let width = kind.width();
        match self.mode {
            Set | SetArray | SetList => {
                let name = name.ok_or_else(|| host("unregistered Shader.PropertyToID"))?;
                let uses_array = matches!(self.mode, SetArray | SetList);
                let flat = if uses_array {
                    let items = if matches!(self.mode, SetList) {
                        kind.owned_list_values(e, vm, &a[1])?
                    } else {
                        vm.array_values(&a[1])?
                    };
                    if items.is_empty() {
                        return Err(host("empty global shader array"));
                    }
                    let mut flat = Vec::new();
                    for value in items {
                        if width == 1 {
                            flat.push(f32_arg(&value)?);
                        } else {
                            flat.extend(e.layouts.read(vm, kind.element(), &value)?);
                        }
                    }
                    flat
                } else if width == 1 {
                    vec![f32_arg(&a[1])?]
                } else {
                    e.layouts.read(vm, kind.element(), &a[1])?
                };
                kind.publish(e, name, flat, uses_array, matches!(self.mode, SetList))?;
                Ok(None)
            }
            GetArray | GetList => {
                let destination = if matches!(self.mode, GetList) {
                    Some(kind.list_parts(e, vm, &a[1])?.0)
                } else {
                    None
                };
                let flat = {
                    let g = e.gfx()?;
                    name.as_deref().and_then(|n| kind.array(&g, n)).cloned()
                };
                if flat.is_none() && destination.is_none() {
                    return Ok(Some(Value::Null));
                }
                let element = kind.element();
                let flat = flat.unwrap_or_default();
                let items = flat
                    .chunks_exact(width)
                    .map(|v| {
                        if width == 1 {
                            Ok(Value::F32(v[0]))
                        } else {
                            e.layouts.make(vm, element, v)
                        }
                    })
                    .collect::<R<Vec<_>>>()?;
                if let Some(list) = destination {
                    vm.list_assign(list, items)?;
                    return Ok(None);
                }
                let ty = kind.element_type(e, vm)?;
                Ok(Some(Value::Object(vm.new_array(ty, items)?)))
            }
            Get | GetColor | GetInt => {
                let g = e.gfx()?;
                let n = name.as_deref();
                if matches!(kind, Kind::Float) {
                    let x = n
                        .and_then(|n| g.global_floats.get(n))
                        .copied()
                        .unwrap_or(0.);
                    return Ok(Some(if matches!(self.mode, GetInt) {
                        Value::I32(legacy_int(x))
                    } else {
                        Value::F32(x)
                    }));
                }
                if matches!(kind, Kind::Matrix) {
                    let m = n
                        .and_then(|n| g.global_matrices.get(n))
                        .copied()
                        .unwrap_or(Mat4::IDENTITY);
                    drop(g);
                    e.layouts.put_mat4(vm, &a[1], m)?;
                } else {
                    let v = n
                        .and_then(|n| g.global_vectors.get(n))
                        .copied()
                        .unwrap_or(Vec4::ZERO);
                    drop(g);
                    if matches!(self.mode, GetColor) {
                        e.layouts.put_color(vm, &a[1], v.to_array())?;
                    } else {
                        e.layouts.put_vec4(vm, &a[1], v)?;
                    }
                }
                Ok(None)
            }
        }
    }
}

fn verified(vm: &Runtime, e: &Engine) -> bool {
    use Kind::*;
    use Mode::*;
    if e.unity_version != "5.5.6f1" || e.build_target != Some(19) {
        return false;
    }
    let Some((id, module)) = vm
        .assemblies()
        .find(|(_, m)| m.name == "UnityEngine" && m.module_version_id == WIN64_MVID)
    else {
        return false;
    };
    let (Ok(owner), Ok(vec), Ok(color), Ok(mat)) = (
        vm.find_type(id, OWNER),
        vm.find_type(id, "UnityEngine.Vector4"),
        vm.find_type(id, "UnityEngine.Color"),
        vm.find_type(id, "UnityEngine.Matrix4x4"),
    ) else {
        return false;
    };
    SLOTS.iter().all(|slot| {
        let Ok(m) = module.method(slot.token) else {
            return false;
        };
        let element = match slot.kind {
            Float => TypeSig::R4,
            Vector => TypeSig::ValueType(vec.token),
            Matrix => TypeSig::ValueType(mat.token),
        };
        let byref = |x| TypeSig::ByRef(Box::new(x));
        let arr = || TypeSig::SzArray(Box::new(element.clone()));
        let mut params = vec![TypeSig::I4];
        let result = match (slot.kind, slot.mode) {
            (_, GetInt) => TypeSig::I4,
            (Float, Get) => TypeSig::R4,
            (_, GetArray) => arr(),
            (_, GetColor) => {
                params.push(byref(TypeSig::ValueType(color.token)));
                TypeSig::Void
            }
            (_, SetArray) => {
                params.push(arr());
                TypeSig::Void
            }
            (_, SetList | GetList) => {
                params.push(TypeSig::Object);
                TypeSig::Void
            }
            (Float, Set) => {
                params.push(TypeSig::R4);
                TypeSig::Void
            }
            (_, Set | Get) => {
                params.push(byref(element));
                TypeSig::Void
            }
        };
        let s = &m.signature;
        m.owner == owner.token
            && m.name == slot.name
            && m.body.is_none()
            && m.flags & (0x10 | 0x400 | 0x2000) == 0x10
            && m.impl_flags == 0x1000
            && !s.has_this
            && !s.explicit_this
            && s.calling_convention == 0
            && s.generic_arity == 0
            && s.sentinel.is_none()
            && s.params == params
            && s.return_type == result
    })
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !verified(vm, e) {
        return;
    }
    for slot in &SLOTS {
        let e = e.clone();
        vm.bind(
            MethodKey::new(OWNER, slot.name, slot.signature_keys(), true),
            move |vm, a| slot.run(&e, vm, a),
        );
    }
}

#[cfg(test)]
#[path = "legacy_global_lists55_tests.rs"]
mod list_tests;
#[cfg(test)]
#[path = "legacy_globals55_tests.rs"]
mod tests;
