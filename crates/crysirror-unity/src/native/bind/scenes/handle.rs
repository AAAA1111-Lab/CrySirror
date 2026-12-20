// SPDX-License-Identifier: MPL-2.0
//! Scene identity changed from Int32 to SceneHandle wrapping EntityId in Unity 6.
//! The guest encoding is checked against actual metadata, not a version string.
use crate::native::{R, host};
use crysirror_dotnet::clr::{
    Runtime, TypeHandle, Value,
    metadata::TypeSig,
    value::{FieldHandle, StructValue},
};

pub(super) const SCENE: &str = "UnityEngine.SceneManagement.Scene";
pub(super) const HANDLE: &str = "UnityEngine.SceneManagement.SceneHandle";
const ENTITY: &str = "UnityEngine.EntityId";

pub(super) struct SceneHandleLayout {
    pub ty: TypeHandle,
    entity: TypeHandle,
    inner: FieldHandle,
    raw: FieldHandle,
    native_width: bool,
}

fn instance_field(vm: &Runtime, ty: &TypeHandle, name: &str) -> R<(FieldHandle, TypeSig)> {
    let a = vm.assembly(ty.assembly)?;
    let def = a.type_def(ty.token)?;
    let field = def
        .fields
        .iter()
        .filter_map(|t| a.field(*t).ok())
        .find(|f| f.name == name && f.flags & 0x10 == 0)
        .ok_or_else(|| host(format!("missing scene identity field {name}")))?;
    Ok((
        FieldHandle::new(ty.assembly, field.token, ty.clone()),
        field.ty.clone(),
    ))
}

fn field_value<'a>(s: &'a StructValue, field: &FieldHandle) -> R<&'a Value> {
    s.fields
        .get(field)
        .ok_or_else(|| host("missing scene identity value"))
}

fn typed_struct<'a>(value: &'a Value, ty: &TypeHandle) -> R<&'a StructValue> {
    match value {
        Value::Struct(s) if &s.ty == ty => Ok(s),
        _ => Err(host("scene identity requires its exact managed value type")),
    }
}

impl SceneHandleLayout {
    pub(super) fn from_scene(vm: &Runtime, scene: &TypeHandle) -> R<(FieldHandle, Option<Self>)> {
        let (outer, sig) = instance_field(vm, scene, "m_Handle")?;
        if sig == TypeSig::I4 {
            return Ok((outer, None));
        }
        let ty = vm.find_type(scene.assembly, HANDLE)?;
        if sig != TypeSig::ValueType(ty.token) {
            return Err(host("unknown Scene.m_Handle layout"));
        }
        let entity = vm.find_type(scene.assembly, ENTITY)?;
        let (inner, ty_sig) = instance_field(vm, &ty, "m_Value")?;
        if ty_sig != TypeSig::ValueType(entity.token) {
            return Err(host("unknown SceneHandle.m_Value layout"));
        }
        let (raw, native_width) = match instance_field(vm, &entity, "m_Data") {
            Ok((raw, TypeSig::I4)) => (raw, false),
            _ => match instance_field(vm, &entity, "m_rawData")? {
                (raw, TypeSig::U8) => (raw, true),
                _ => return Err(host("unknown EntityId encoding for SceneHandle")),
            },
        };
        Ok((
            outer,
            Some(Self {
                ty,
                entity,
                inner,
                raw,
                native_width,
            }),
        ))
    }

    fn make(&self, id: i32) -> Value {
        // Original Int32->SceneHandle conversion writes an Int32 payload
        // (6000.3/.4) or conv.i8 followed by FromRawData (6000.5+).
        // Preserve the complete encoding; none of these are host pointers.
        let mut entity = StructValue::new(self.entity.clone());
        let raw = if self.native_width {
            Value::I64(i64::from(id))
        } else {
            Value::I32(id)
        };
        entity.fields.insert(self.raw.clone(), raw);
        let mut handle = StructValue::new(self.ty.clone());
        handle
            .fields
            .insert(self.inner.clone(), Value::Struct(Box::new(entity)));
        Value::Struct(Box::new(handle))
    }

    fn read(&self, value: &Value) -> R<i32> {
        let handle = typed_struct(value, &self.ty)?;
        let entity = typed_struct(field_value(handle, &self.inner)?, &self.entity)?;
        let raw = field_value(entity, &self.raw)?;
        if self.native_width {
            // A raw foreign/versioned handle must not alias our world id
            // through lossy narrowing. 0 is the invalid scene with no roots.
            Ok(i32::try_from(raw.as_i64()?).unwrap_or(0))
        } else {
            raw.as_i32()
        }
    }

    pub(super) fn read_ref(&self, vm: &Runtime, value: &Value) -> R<i32> {
        let Value::ByRef(r) = value else {
            return Err(host("Scene call requires SceneHandle&"));
        };
        self.read(&vm.read_byref(r)?)
    }
}

pub(in crate::native::bind) fn scene_value(vm: &Runtime, ty: TypeHandle, id: i32) -> R<Value> {
    let (outer, layout) = SceneHandleLayout::from_scene(vm, &ty)?;
    let mut s = StructValue::new(ty);
    let value = match layout {
        Some(layout) => layout.make(id),
        None => Value::I32(id),
    };
    s.fields.insert(outer, value);
    Ok(Value::Struct(Box::new(s)))
}

pub(super) fn scene_id(vm: &Runtime, ty: &TypeHandle, value: &Value) -> R<i32> {
    let owned;
    let value = match value {
        Value::ByRef(r) => {
            owned = vm.read_byref(r)?;
            &owned
        }
        v => v,
    };
    let (outer, layout) = SceneHandleLayout::from_scene(vm, ty)?;
    let raw = field_value(typed_struct(value, ty)?, &outer)?;
    match layout {
        Some(layout) => layout.read(raw),
        None => raw.as_i32(),
    }
}
