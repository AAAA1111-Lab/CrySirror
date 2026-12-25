// SPDX-License-Identifier: MPL-2.0
//! Serves every engine call of a GameAssembly.dll with the handlers bound to
//! the engine's CLR. The image names each call with its parameter types;
//! arguments are converted by those types. Engine objects are matched by the
//! instance id both sides keep in `UnityEngine.Object.m_CachedPtr`.
use crysirror_dotnet::clr::{Runtime, SharedRuntime, TypeHandle, Value, value::ManagedByRef};
use crysirror_guest_x64::{
    Machine, Out, Res, Stop,
    il2cpp::{Handle, Il2Cpp},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

/// How one type crosses between the guest and the CLR.
#[derive(Clone)]
enum Shape {
    Void,
    /// Integers, enums, `bool` and `char`: bytes and signedness.
    Integer(u8, bool),
    F32,
    F64,
    Pointer,
    Text,
    /// A reference-free value of this size.
    Plain(TypeHandle, usize),
    PlainRef(TypeHandle, usize),
    PlainArray(TypeHandle, usize),
    /// A `UnityEngine.Object`, with the type its parameter declares.
    Engine(TypeHandle),
}

struct Call {
    signature: String,
    owner: String,
    name: String,
    parameters: Vec<String>,
}

/// What `install` could and could not connect.
pub(super) struct Coverage {
    pub(super) connected: usize,
    /// Calls the engine does not implement.
    pub(super) unbound: Vec<String>,
    /// Calls whose types have no conversion yet.
    pub(super) unconverted: Vec<String>,
}

struct Bridge {
    guest: Arc<Il2Cpp>,
    clr: SharedRuntime,
    /// Guest wrappers by instance id.
    wrappers: RefCell<HashMap<i64, Handle>>,
    cached_ptr: u64,
}

fn clr<T, E: std::fmt::Display>(r: Result<T, E>) -> Res<T> {
    r.map_err(|e| Stop::Error(format!("engine call: {e}")))
}

/// The `Type::Method(parameters)` names compiled into the image.
fn calls(image: &[u8]) -> Vec<Call> {
    let mut found = std::collections::BTreeSet::new();
    for text in image.split(|b| *b == 0) {
        if (text.starts_with(b"UnityEngine") || text.starts_with(b"Unity."))
            && text.ends_with(b")")
            && let Ok(text) = std::str::from_utf8(text)
        {
            found.insert(text);
        }
    }
    found
        .into_iter()
        .filter_map(|text| {
            let (head, parameters) = text.strip_suffix(')')?.split_once('(')?;
            let (owner, name) = head.split_once("::")?;
            Some(Call {
                signature: text.to_owned(),
                owner: owner.to_owned(),
                name: name.to_owned(),
                parameters: split(parameters),
            })
        })
        .collect()
}

/// Splits at the commas outside generic argument lists.
fn split(list: &str) -> Vec<String> {
    let (mut out, mut depth, mut start) = (vec![], 0, 0);
    for (i, c) in list.char_indices() {
        match c {
            '<' | '[' => depth += 1,
            '>' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(list[start..i].to_owned());
                start = i + 1;
            }
            _ => {}
        }
    }
    if !list.is_empty() {
        out.push(list[start..].to_owned());
    }
    out
}

fn find(vm: &Runtime, name: &str) -> Option<TypeHandle> {
    let name = name.replace('/', "+");
    let ids: Vec<usize> = vm.assemblies().map(|(id, _)| id).collect();
    ids.into_iter().find_map(|id| vm.find_type(id, &name).ok())
}

fn shape(vm: &mut Runtime, name: &str) -> Option<Shape> {
    let plain = |vm: &mut Runtime, name: &str| {
        let ty = match name.strip_prefix("System.") {
            Some(_) => vm.builtin(name),
            None => find(vm, name)?,
        };
        if !vm.value_type_handle(&ty).ok()? {
            return None;
        }
        let size = vm.unmanaged_size(&ty).ok()??;
        Some((ty, size))
    };
    Some(match name {
        "System.Void" => Shape::Void,
        "System.Boolean" | "System.Byte" => Shape::Integer(1, false),
        "System.SByte" => Shape::Integer(1, true),
        "System.Char" | "System.UInt16" => Shape::Integer(2, false),
        "System.Int16" => Shape::Integer(2, true),
        "System.Int32" => Shape::Integer(4, true),
        "System.UInt32" => Shape::Integer(4, false),
        "System.Int64" | "System.UInt64" => Shape::Integer(8, true),
        "System.Single" => Shape::F32,
        "System.Double" => Shape::F64,
        "System.IntPtr" | "System.UIntPtr" => Shape::Pointer,
        "System.String" => Shape::Text,
        _ if name.ends_with('*') => Shape::Pointer,
        _ if name.ends_with('&') => {
            let (ty, size) = plain(vm, name.trim_end_matches('&'))?;
            Shape::PlainRef(ty, size)
        }
        _ if name.ends_with("[]") => {
            let (ty, size) = plain(vm, name.trim_end_matches("[]"))?;
            Shape::PlainArray(ty, size)
        }
        _ => {
            let ty = find(vm, name)?;
            if vm.value_type_handle(&ty).ok()? {
                match vm.enum_underlying(&ty).ok()? {
                    Some(underlying) => {
                        let name = vm.type_name(&underlying).ok()?;
                        return shape(vm, &name);
                    }
                    None => {
                        let (ty, size) = plain(vm, name)?;
                        Shape::Plain(ty, size)
                    }
                }
            } else {
                let object = find(vm, "UnityEngine.Object")?;
                if !vm.type_assignable(&ty, &object).ok()? {
                    return None;
                }
                Shape::Engine(ty)
            }
        }
    })
}

fn integer(bits: u64, size: u8, signed: bool) -> Value {
    match (size, signed) {
        (1, false) => Value::I32(i32::from(bits as u8)),
        (1, true) => Value::I32(i32::from(bits as i8)),
        (2, false) => Value::I32(i32::from(bits as u16)),
        (2, true) => Value::I32(i32::from(bits as i16)),
        (4, _) => Value::I32(bits as i32),
        _ => Value::I64(bits as i64),
    }
}

/// Work that remains after the handler returned.
enum After {
    /// Copy a by-reference value back to the guest.
    Store {
        from: ManagedByRef,
        ty: TypeHandle,
        to: u64,
    },
    /// Copy array elements back to the guest.
    Elements {
        array: Value,
        ty: TypeHandle,
        to: u64,
        size: usize,
    },
    /// Adopt the instance id a constructor call assigned.
    Adopt { object: Value, guest: u64 },
}

impl Bridge {
    fn argument(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        i: usize,
        shape: &Shape,
        after: &mut Vec<After>,
    ) -> Res<Value> {
        let raw = match shape {
            Shape::F32 | Shape::F64 => m.float_arg(i)?,
            _ => m.arg(i)?,
        };
        Ok(match shape {
            Shape::Void => return Err(Stop::Error("void engine call argument".into())),
            Shape::Integer(size, signed) => integer(raw, *size, *signed),
            Shape::F32 => Value::F32(f32::from_bits(raw as u32)),
            Shape::F64 => Value::F64(f64::from_bits(raw)),
            Shape::Pointer => Value::NativeInt(raw as isize),
            _ if raw == 0 && !matches!(shape, Shape::Plain(..)) => Value::Null,
            Shape::Text => {
                let text = self.guest.string(m, raw)?;
                Value::Object(clr(vm.string(&text))?)
            }
            // The Windows ABI passes other sizes by address.
            Shape::Plain(ty, size) => {
                let bytes = if matches!(size, 1 | 2 | 4 | 8) {
                    raw.to_le_bytes()[..*size].to_vec()
                } else {
                    m.read(raw, *size)?
                };
                clr(vm.native_value_from_image(ty, &bytes))?
            }
            Shape::PlainRef(ty, size) => {
                let bytes = m.read(raw, *size)?;
                let value = clr(vm.native_value_from_image(ty, &bytes))?;
                let boxed = clr(clr(vm.box_value(value, ty))?.as_object())?;
                let from = ManagedByRef::Boxed(boxed);
                after.push(After::Store {
                    from: from.clone(),
                    ty: ty.clone(),
                    to: raw,
                });
                Value::ByRef(from)
            }
            Shape::PlainArray(ty, size) => {
                let (data, length, stride) = self.guest.array(m, raw)?;
                if stride != *size as u64 {
                    return Err(Stop::Error(format!(
                        "guest array elements have {stride} bytes, not {size}"
                    )));
                }
                let bytes = m.read(data, *size * length as usize)?;
                let mut values = Vec::with_capacity(length as usize);
                for element in bytes.chunks_exact((*size).max(1)) {
                    values.push(clr(vm.native_value_from_image(ty, element))?);
                }
                let array = Value::Object(clr(vm.new_array(ty.clone(), values))?);
                after.push(After::Elements {
                    array: array.clone(),
                    ty: ty.clone(),
                    to: data,
                    size: *size,
                });
                array
            }
            Shape::Engine(ty) => self.engine_object(m, vm, raw, ty, after)?,
        })
    }

    fn engine_object(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        guest: u64,
        ty: &TypeHandle,
        after: &mut Vec<After>,
    ) -> Res<Value> {
        let id = m.r64(guest + self.cached_ptr)? as i64;
        let object = Value::Object(clr(vm.new_object(ty))?);
        if id == 0 {
            // A constructor passes the wrapper it is about to fill.
            after.push(After::Adopt {
                object: object.clone(),
                guest,
            });
        } else {
            clr(vm.set_field(
                clr(object.as_object())?,
                "m_CachedPtr",
                Value::NativeInt(id as isize),
            ))?;
        }
        Ok(object)
    }

    fn id(vm: &mut Runtime, object: &Value) -> Res<i64> {
        match clr(vm.get_field(clr(object.as_object())?, "m_CachedPtr"))? {
            Value::NativeInt(id) => Ok(id as i64),
            other => clr(other.as_i64()),
        }
    }

    fn finish(&self, m: &mut Machine, vm: &mut Runtime, after: Vec<After>) -> Res<()> {
        for step in after {
            match step {
                After::Store { from, ty, to } => {
                    let value = clr(vm.read_byref(&from))?;
                    let bytes = clr(vm.native_value_image(&ty, &value))?;
                    m.write(to, &bytes)?;
                }
                After::Elements {
                    array,
                    ty,
                    to,
                    size,
                } => {
                    for (i, value) in clr(vm.array_values(&array))?.iter().enumerate() {
                        let bytes = clr(vm.native_value_image(&ty, value))?;
                        m.write(to + (i * size) as u64, &bytes)?;
                    }
                }
                After::Adopt { object, guest } => {
                    let id = Self::id(vm, &object)?;
                    if id != 0 {
                        m.w64(guest + self.cached_ptr, id as u64)?;
                        let handle = self.guest.retain(m, guest)?;
                        self.wrappers.borrow_mut().insert(id, handle);
                    }
                }
            }
        }
        Ok(())
    }

    fn result(
        &self,
        m: &mut Machine,
        vm: &mut Runtime,
        shape: &Shape,
        value: Option<Value>,
    ) -> Res<u64> {
        let Some(value) = value else { return Ok(0) };
        Ok(match shape {
            Shape::Void => 0,
            Shape::Integer(..) => clr(value.as_i64())? as u64,
            Shape::F32 => {
                m.return_float(u64::from(clr(value.as_f32())?.to_bits()));
                0
            }
            Shape::F64 => {
                m.return_float(clr(value.as_f64())?.to_bits());
                0
            }
            Shape::Pointer => match value {
                Value::NativeInt(p) => p as u64,
                Value::Null => 0,
                other => clr(other.as_i64())? as u64,
            },
            _ if value.is_null() => 0,
            Shape::Text => {
                let units = clr(vm.string_value(&value))?;
                self.guest
                    .new_string(m, &String::from_utf16_lossy(&units))?
            }
            Shape::Plain(ty, size) => {
                let mut bytes = clr(vm.native_value_image(ty, &value))?;
                if !matches!(size, 1 | 2 | 4 | 8) {
                    return Err(Stop::Error(format!("engine call result of {size} bytes")));
                }
                bytes.resize(8, 0);
                u64::from_le_bytes(bytes.try_into().unwrap_or_default())
            }
            Shape::PlainRef(..) => {
                return Err(Stop::Error("engine call returns a reference".into()));
            }
            Shape::PlainArray(ty, size) => {
                let name = clr(vm.type_name(ty))?;
                let values = clr(vm.array_values(&value))?;
                let class = self.class(m, &name)?;
                let array = self.guest.new_array(m, class, values.len() as u64)?;
                let (data, ..) = self.guest.array(m, array)?;
                for (i, value) in values.iter().enumerate() {
                    let bytes = clr(vm.native_value_image(ty, value))?;
                    m.write(data + (i * size) as u64, &bytes)?;
                }
                array
            }
            Shape::Engine(_) => {
                let id = Self::id(vm, &value)?;
                let known = self.wrappers.borrow().get(&id).copied();
                if let Some(handle) = known {
                    return self.guest.target(m, handle);
                }
                let ty = clr(vm.runtime_type(&value))?;
                let name = clr(vm.type_name(&ty))?;
                let class = self.class(m, &name)?;
                let object = self.guest.new_object(m, class)?;
                m.w64(object + self.cached_ptr, id as u64)?;
                let handle = self.guest.retain(m, object)?;
                self.wrappers.borrow_mut().insert(id, handle);
                object
            }
        })
    }

    fn class(&self, m: &mut Machine, name: &str) -> Res<u64> {
        match guest_class(&self.guest, m, name)? {
            Some(class) => Ok(class),
            None => Err(Stop::Error(format!("the player stripped {name}"))),
        }
    }
}

/// Finds `Namespace.Outer/Nested`.
fn guest_class(guest: &Il2Cpp, m: &mut Machine, name: &str) -> Res<Option<u64>> {
    let mut parts = name.split(['/', '+']);
    let outer = parts.next().unwrap_or(name);
    let (ns, simple) = outer.rsplit_once('.').unwrap_or(("", outer));
    let Some(mut class) = guest.class(m, ns, simple)? else {
        return Ok(None);
    };
    for part in parts {
        let Some((_, nested)) = guest.nested(m, class)?.into_iter().find(|(n, _)| n == part) else {
            return Ok(None);
        };
        class = nested;
    }
    Ok(Some(class))
}

/// Connects every call the image names that the CLR has a handler for.
pub(super) fn install(
    m: &mut Machine,
    guest: &Arc<Il2Cpp>,
    runtime: SharedRuntime,
    image: &[u8],
) -> Res<Coverage> {
    let Some(object) = guest.class(m, "UnityEngine", "Object")? else {
        return Err(Stop::Error("the player has no UnityEngine.Object".into()));
    };
    let cached_ptr = guest.field_offset(m, object, "m_CachedPtr")?;
    let bridge = Rc::new(Bridge {
        guest: guest.clone(),
        clr: runtime,
        wrappers: Default::default(),
        cached_ptr,
    });
    let mut coverage = Coverage {
        connected: 0,
        unbound: vec![],
        unconverted: vec![],
    };
    for call in calls(image) {
        let Some(class) = guest_class(guest, m, &call.owner)? else {
            continue;
        };
        // The wrapper of a call nothing uses is stripped with its caller.
        let arity = call.parameters.len();
        let Some((is_static, result)) = guest.shape(m, class, &call.name, arity as u64)? else {
            continue;
        };
        let mut vm = clr(bridge.clr.lock())?;
        let Some(handler) =
            vm.named_callback(&call.owner.replace('/', "+"), &call.name, arity, is_static)
        else {
            coverage.unbound.push(call.signature);
            continue;
        };
        let receiver = if is_static {
            None
        } else {
            Some(call.owner.clone())
        };
        let shapes: Option<Vec<Shape>> = receiver
            .iter()
            .chain(&call.parameters)
            .map(|name| shape(&mut vm, name))
            .collect();
        let (Some(shapes), Some(result)) = (shapes, shape(&mut vm, &result)) else {
            coverage.unconverted.push(call.signature);
            continue;
        };
        drop(vm);
        let own = bridge.clone();
        let signature = call.signature.clone();
        guest.provide(
            m,
            &call.signature,
            Arc::new(move |m| {
                let mut vm = clr(own.clr.lock())?;
                let (mut values, mut after) = (Vec::with_capacity(shapes.len()), vec![]);
                for (i, shape) in shapes.iter().enumerate() {
                    values.push(own.argument(m, &mut vm, i, shape, &mut after)?);
                }
                let value = handler(&mut vm, &values)
                    .map_err(|e| Stop::Error(format!("{signature}: {e}")))?;
                own.finish(m, &mut vm, after)?;
                Ok(Out::Ret(own.result(m, &mut vm, &result, value)?))
            }),
        )?;
        coverage.connected += 1;
    }
    Ok(coverage)
}

#[test]
fn signatures_are_read_from_the_image() {
    let found = calls(b"\0UnityEngine.Time::get_time()\0junk\0UnityEngine.A/B::Set(System.Int32,X<Y,Z>&)\0UnityEngine.Text\0");
    assert_eq!(found.len(), 2);
    let nested = found.iter().find(|c| c.owner == "UnityEngine.A/B").unwrap();
    assert_eq!(
        (nested.name.as_str(), nested.parameters.as_slice()),
        (
            "Set",
            &["System.Int32".to_owned(), "X<Y,Z>&".to_owned()][..]
        )
    );
    assert!(
        found
            .iter()
            .any(|c| c.name == "get_time" && c.parameters.is_empty())
    );
}
