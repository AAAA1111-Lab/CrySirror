// SPDX-License-Identifier: MPL-2.0
//! Typed CPU arrays on the original Win64 Unity 5.5.6f1 Material instance.
use super::{
    CLASS_MATERIAL, Engine, MaterialData, R, Runtime, Shared, Value, declared_property, f32_arg,
    fix_array_length, host, material, update_material,
};
use crate::native::gfx::LegacyBlockArrayKind as Lane;
use crysirror_dotnet::clr::{
    TypeHandle,
    metadata::TypeSig,
    runtime::MethodKey,
    value::{ObjectData, ObjectRef},
};

const OWNER: &str = "UnityEngine.Material";
const FLOAT: &str = "System.Single";
const VECTOR: &str = "UnityEngine.Vector4";
const COLOR: &str = "UnityEngine.Color";
const MATRIX: &str = "UnityEngine.Matrix4x4";

#[derive(Clone, Copy)]
enum Element {
    Float,
    Vector,
    Color,
    Matrix,
}

impl Element {
    fn lane(self) -> Lane {
        match self {
            Self::Float => Lane::Float,
            Self::Vector | Self::Color => Lane::Vector,
            Self::Matrix => Lane::Matrix,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Float => FLOAT,
            Self::Vector => VECTOR,
            Self::Color => COLOR,
            Self::Matrix => MATRIX,
        }
    }

    fn width(self) -> usize {
        match self.lane() {
            Lane::Float => 1,
            Lane::Vector => 4,
            Lane::Matrix => 16,
        }
    }

    fn declared_lane(self, ty: i64) -> bool {
        match self.lane() {
            Lane::Float => matches!(ty, 2 | 3),
            Lane::Vector => matches!(ty, 0 | 1),
            Lane::Matrix => false,
        }
    }

    fn typed(self, e: &Engine, vm: &mut Runtime) -> R<TypeHandle> {
        if self.lane() == Lane::Float {
            Ok(vm.builtin(FLOAT))
        } else {
            e.managed_type(vm, self.name())
        }
    }

    fn array_key(self) -> &'static [&'static str] {
        match self {
            Self::Float => &["System.Int32", "System.Single[]"],
            Self::Vector => &["System.Int32", "UnityEngine.Vector4[]"],
            Self::Color => &["System.Int32", "UnityEngine.Color[]"],
            Self::Matrix => &["System.Int32", "UnityEngine.Matrix4x4[]"],
        }
    }

    fn list_storage(
        self,
        e: &Engine,
        vm: &mut Runtime,
        value: &Value,
    ) -> R<(ObjectRef, ObjectRef, usize)> {
        let reference = value.as_object()?;
        let ty = vm.runtime_type(value)?;
        let expected = self.typed(e, vm)?;
        let mut base = ty.clone();
        base.generic_args.clear();
        if ty.generic_args.as_slice() != std::slice::from_ref(&expected)
            || vm.type_name(&base)? != "System.Collections.Generic.List`1"
            || (!base.is_builtin() && vm.assembly(base.assembly)?.name != "mscorlib")
        {
            return Err(host("invalid .555 Material List element"));
        }
        let (array, count) = vm.list_backing(reference)?;
        if !matches!(vm.heap.get(array)?, ObjectData::Array { element_type, lengths, lower_bounds, elements, .. }
            if *element_type == expected && lengths.len() == 1 && lower_bounds == &[0] && count <= elements.len())
        {
            return Err(host("invalid .555 Material List backing"));
        }
        Ok((reference, array, count))
    }

    fn list_values(self, e: &Engine, vm: &mut Runtime, value: &Value) -> R<Vec<Value>> {
        let (_, array, count) = self.list_storage(e, vm, value)?;
        let ObjectData::Array { elements, .. } = vm.heap.get(array)? else {
            return Err(host("invalid .555 Material List storage"));
        };
        Ok(elements.iter().take(count).collect())
    }
}

#[derive(Clone, Copy)]
enum Route {
    ReadArray,
    ReadList,
    WriteArray,
    WriteList,
}

type Slot = (u32, &'static str, Element, Route);
const SLOTS: &[Slot] = {
    use Element::*;
    use Route::*;
    &[
        (0x06000cb3, "SetFloatArrayImplList", Float, WriteList),
        (0x06000cb6, "SetFloatArrayImpl", Float, WriteArray),
        (0x06000cb9, "SetVectorArrayImplList", Vector, WriteList),
        (0x06000cbc, "SetVectorArrayImpl", Vector, WriteArray),
        (0x06000cc2, "SetColorArrayImpl", Color, WriteArray),
        (0x06000cc8, "SetMatrixArrayImpl", Matrix, WriteArray),
        (0x06000ccb, "GetFloatArrayImplList", Float, ReadList),
        (0x06000cce, "GetFloatArrayImpl", Float, ReadArray),
        (0x06000cd1, "GetVectorArrayImplList", Vector, ReadList),
        (0x06000cd4, "GetVectorArrayImpl", Vector, ReadArray),
        (0x06000cd7, "GetColorArrayImplList", Color, ReadList),
        (0x06000cda, "GetColorArrayImpl", Color, ReadArray),
        (0x06000cdd, "GetMatrixArrayImplList", Matrix, ReadList),
        (0x06000ce0, "GetMatrixArrayImpl", Matrix, ReadArray),
    ]
};

pub(super) fn values<'a>(d: &'a MaterialData, name: &str, lane: Lane) -> Option<&'a [f32]> {
    Some(
        d.legacy_material55_transient
            .as_ref()?
            .arrays
            .get(name)?
            .values
            .get(&lane)?
            .as_slice(),
    )
}

pub(super) fn contains_array(d: &MaterialData, name: &str) -> bool {
    d.legacy_material55_transient
        .as_ref()
        .is_some_and(|state| state.arrays.contains_key(name))
}

pub(super) fn update_array_head(d: &mut MaterialData, name: &str, k: Lane, value: &[f32]) {
    let Some(group) = d
        .legacy_material55_transient
        .as_mut()
        .and_then(|t| t.arrays.get_mut(name))
    else {
        return;
    };
    let Some(head) = group
        .values
        .get_mut(&k)
        .and_then(|v| v.get_mut(..value.len()))
    else {
        return;
    };
    head.copy_from_slice(value);
    if group.projected == Some(k)
        && let Some(head) = d
            .arrays
            .get_mut(name)
            .and_then(|v| v.get_mut(..value.len()))
    {
        head.copy_from_slice(value);
    }
}

fn has_scalar(d: &MaterialData, name: &str, lane: Lane) -> bool {
    match lane {
        Lane::Float => d.floats.contains_key(name),
        Lane::Vector => d.colors.contains_key(name),
        Lane::Matrix => d.matrices.contains_key(name),
    }
}

fn limit(e: &Engine, name: &str, incoming: usize, previous: usize) {
    // The original lists emit one entry per typed call; do not globally
    // change Engine::warn, write a file, or resize the app's log ledger.
    if let Ok(mut log) = e.log.lock()
        && log.len() < 10_000
    {
        log.push(format!(
            "Property ({name}) exceeds previous array size ({incoming} vs {previous}). Cap to previous size."
        ));
    }
}

fn run(
    e: &Engine,
    vm: &mut Runtime,
    a: &[Value],
    element: Element,
    route: Route,
) -> R<Option<Value>> {
    let id = {
        let w = e.world()?;
        let id = w.id(&a[0])?;
        if w.obj(id)?.class != CLASS_MATERIAL {
            return Err(host(".555 typed array requires a live Material"));
        }
        id
    };
    let key = a[1].as_i32()?;
    let name = e
        .gfx()?
        .registered_property_name(key)
        .ok_or_else(|| host("unregistered .555 Material property ID"))?
        .to_string();
    let d = material(e, vm, id)?;
    let lane = element.lane();
    let width = element.width();
    match route {
        Route::ReadArray | Route::ReadList => {
            let flat = values(&d, &name, lane);
            if flat.is_none() && matches!(route, Route::ReadArray) {
                return Ok(Some(Value::Null));
            }
            let cells = flat
                .unwrap_or_default()
                .chunks_exact(width)
                .map(|v| {
                    if lane == Lane::Float {
                        Ok(Value::F32(v[0]))
                    } else {
                        e.layouts.make(vm, element.name(), v)
                    }
                })
                .collect::<R<Vec<_>>>()?;
            if let Route::ReadList = route {
                let (list, _, _) = element.list_storage(e, vm, &a[2])?;
                vm.list_assign(list, cells)?;
                return Ok(None);
            }
            let ty = element.typed(e, vm)?;
            Ok(Some(Value::Object(vm.new_array(ty, cells)?)))
        }
        Route::WriteArray | Route::WriteList => {
            let input = if let Route::WriteList = route {
                element.list_values(e, vm, &a[2])?
            } else {
                vm.array_values(&a[2])?
            };
            if input.is_empty() {
                return Err(host("empty .555 Material property array"));
            }

            // A shader-declared property in this same scalar lane belongs
            // to the material's saved shader properties. It does not
            // become a runtime array. Different types at that ID can.
            if declared_property(e, &d, &name)?.is_some_and(|(ty, _)| element.declared_lane(ty)) {
                return Ok(None);
            }
            let old = values(&d, &name, lane);
            let capacity = old
                .map(|v| v.len() / width)
                .or_else(|| has_scalar(&d, &name, lane).then_some(0));
            let incoming = input.len();
            if capacity.is_some_and(|cap| incoming > cap) {
                limit(e, &name, incoming, capacity.unwrap_or_default());
            }
            if capacity == Some(0) {
                return Ok(None);
            }
            let count = capacity.map_or(incoming, |cap| incoming.min(cap));
            let mut flat = Vec::with_capacity(
                count
                    .checked_mul(width)
                    .ok_or_else(|| host(".555 Material array size overflow"))?,
            );
            for v in input.iter().take(count) {
                if lane == Lane::Float {
                    flat.push(f32_arg(v)?);
                } else {
                    flat.extend(e.layouts.read(vm, element.name(), v)?);
                }
            }
            if let Some(old) = old {
                fix_array_length(&mut flat, old);
            }
            drop(d);
            update_material(e, vm, id, move |d| {
                let t = d
                    .legacy_material55_transient
                    .get_or_insert_with(Default::default);
                let group = t.arrays.entry(name.clone()).or_default();
                group.values.insert(lane, flat.clone());
                group.projected = Some(lane);
                // Typed ownership is authoritative for CPU access. Keep
                // the existing Material renderer projection separate.
                d.arrays.insert(name, flat);
            })?;
            Ok(None)
        }
    }
}

fn verified(vm: &Runtime, asm: usize) -> bool {
    let Ok(image) = vm.assembly(asm) else {
        return false;
    };
    let Ok(owner) = vm.find_type(asm, OWNER) else {
        return false;
    };
    SLOTS.iter().all(|&(token, name, kind, route)| {
        let element = if kind.lane() == Lane::Float {
            TypeSig::R4
        } else {
            let Ok(t) = vm.find_type(asm, kind.name()) else {
                return false;
            };
            TypeSig::ValueType(t.token)
        };
        let array = TypeSig::SzArray(Box::new(element));
        let mut args = vec![TypeSig::I4];
        let ret = match route {
            Route::ReadArray => array,
            Route::ReadList | Route::WriteList => {
                args.push(TypeSig::Object);
                TypeSig::Void
            }
            Route::WriteArray => {
                args.push(array);
                TypeSig::Void
            }
        };
        image.method(token).is_ok_and(|m| {
            let s = &m.signature;
            m.owner == owner.token
                && m.name == name
                && m.body.is_none()
                && m.flags & (0x10 | 0x0400 | 0x2000) == 0
                && m.impl_flags == 0x1000
                && s.has_this
                && !s.explicit_this
                && s.calling_convention == 0
                && s.generic_arity == 0
                && s.sentinel.is_none()
                && s.params == args
                && s.return_type == ret
        })
    })
}

pub(super) fn install(vm: &mut Runtime, e: &Shared, asm: usize) {
    if !verified(vm, asm) {
        return;
    }
    for &(_, name, kind, route) in SLOTS {
        let keys = match route {
            Route::ReadArray => &["System.Int32"][..],
            Route::ReadList | Route::WriteList => &["System.Int32", "System.Object"],
            Route::WriteArray => kind.array_key(),
        };
        let e = e.clone();
        vm.bind(MethodKey::new(OWNER, name, keys, false), move |vm, a| {
            run(&e, vm, a, kind, route)
        });
    }
}

#[cfg(test)]
#[path = "legacy_material_lists55_tests.rs"]
mod tests;
