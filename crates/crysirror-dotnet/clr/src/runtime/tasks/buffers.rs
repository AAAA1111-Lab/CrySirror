//! Managed memory views used by asynchronous buffers. Views retain their owner
//! through traced fields and share the existing Span bounds/variance checks.
use super::*;
mod array_pool;
mod array_segment;
mod manager;
mod memory_marshal;
mod pinning;
mod pools;
mod sequence;

pub(super) fn parents(name: &str, ty: &TypeHandle) -> Vec<(&'static str, Vec<TypeHandle>)> {
    let mut parents = pools::parents(name, ty);
    parents.extend(manager::parents(name, ty));
    parents.extend(array_segment::parents(name, ty));
    parents.extend(memory_marshal::parents(name, ty));
    parents.extend(array_pool::parents(name, ty));
    parents
}

const MEMORY: &str = "System.Memory`1";
const READ_ONLY: &str = "System.ReadOnlyMemory`1";
const ARRAY: u32 = 0xfe11_0001;
const START: u32 = 0xfe11_0002;
const LENGTH: u32 = 0xfe11_0003;

fn unsupported(e: &ExternalMethod) -> Trap {
    Error::Unsupported(format!(
        "managed memory signature {} {:?}",
        e.name, e.signature
    ))
    .into()
}

pub(super) fn shape(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    instance: bool,
    arity: usize,
    parameters: &[TypeHandle],
    returned: &TypeHandle,
) -> bool {
    if e.assembly == usize::MAX
        && e.method_token.is_none()
        && arity == 0
        && e.signature.generic_arity == 0
        && !e.method_args.is_empty()
    {
        return e.signature.has_this == instance
            && !e.signature.explicit_this
            && e.signature.calling_convention == 0
            && e.signature.sentinel.is_none()
            && args.len() == parameters.len() + usize::from(instance)
            && e.signature.params
                == (0..parameters.len())
                    .map(|i| TypeSig::MVar(i as u32))
                    .collect::<Vec<_>>()
            && e.signature.return_type == TypeSig::MVar(parameters.len() as u32)
            && e.method_args
                == parameters
                    .iter()
                    .cloned()
                    .chain(std::iter::once(returned.clone()))
                    .collect::<Vec<_>>();
    }
    vm.async_signature_shape(e, args, instance, arity, parameters, returned)
}

fn view(vm: &Runtime, ty: &TypeHandle, array: Value, start: i32, length: i32) -> Value {
    vm.async_struct(
        ty.clone(),
        &[
            (ARRAY, array),
            (START, Value::I32(start)),
            (LENGTH, Value::I32(length)),
        ],
    )
}

pub(super) fn write_value(vm: &mut Runtime, receiver: &Value, value: Value) -> Result<()> {
    match receiver {
        Value::ByRef(reference) => vm.write_byref(reference, value),
        Value::Object(object) => vm.heap.mutate_data(*object, |data| {
            let ObjectData::Boxed {
                value: destination, ..
            } = data
            else {
                return Err(invalid("memory constructor requires an addressable value"));
            };
            *destination = value;
            Ok(())
        }),
        _ => Err(invalid("memory constructor requires an addressable value")),
    }
}

impl Runtime {
    pub(super) fn buffer_shared_pool(&mut self, element: &TypeHandle) -> Result<Value> {
        pools::shared(self, element)
    }
    pub(super) fn buffer_write_span(
        &mut self,
        writer: Value,
        source: &Value,
        element: &TypeHandle,
    ) -> VmResult<()> {
        let (_, storage, start, count) = self.span_parts(source)?;
        let _storage = self.span_root(source)?;
        let _writer = self.heap.root(writer.as_object()?)?;
        let contract = self.async_named_type(
            "System.Buffers.IBufferWriter`1",
            std::slice::from_ref(element),
        );
        let span = self.async_named_type("System.Span`1", std::slice::from_ref(element));
        let readonly =
            self.async_named_type("System.ReadOnlySpan`1", std::slice::from_ref(element));
        let mut copied = 0;
        loop {
            // The public extension requests sizeHint=0 on every iteration,
            // including the zero-length input case, then advances the exact
            // number of elements copied into this particular returned span.
            let destination = self
                .async_interface_call(
                    writer.clone(),
                    contract.clone(),
                    "GetSpan",
                    &[TypeHandle::builtin(8)],
                    span.clone(),
                    &[Value::I32(0)],
                )?
                .ok_or_else(|| invalid("IBufferWriter.GetSpan returned void"))?;
            let (actual, _, _, available) = self.span_parts(&destination)?;
            if actual != span {
                return Err(invalid("IBufferWriter.GetSpan returned an incompatible span").into());
            }
            let _destination = self.span_root(&destination)?;
            self.span_validate(&destination)?;
            let take = available.min(count - copied);
            if take == 0 && copied != count {
                return Err(invalid(
                    "IBufferWriter.GetSpan returned an empty span for a nonempty write",
                )
                .into());
            }
            if take != 0 {
                // GetSpan may mutate or collect the source owner. Read this
                // live source slice only after that callback has completed.
                let slice = self.span_view(&readonly, storage.clone(), start + copied, take);
                let values = self.span_elements(&slice)?.1;
                self.span_write_values(&destination, 0, &values)?;
            }
            self.async_interface_call(
                writer.clone(),
                contract.clone(),
                "Advance",
                &[TypeHandle::builtin(8)],
                TypeHandle::builtin(1),
                &[Value::I32(take)],
            )?;
            copied += take;
            if copied == count {
                return Ok(());
            }
        }
    }

    pub(crate) fn memory_from_array(
        &mut self,
        ty: &TypeHandle,
        array: Value,
        start: i32,
        count: Option<i32>,
    ) -> Result<Value> {
        let name = self.base_type_name(ty)?;
        if !ty.is_builtin()
            || !matches!(name.as_str(), MEMORY | READ_ONLY)
            || ty.generic_args.len() != 1
        {
            return Err(invalid(
                "memory view requires Memory<T> or ReadOnlyMemory<T>",
            ));
        }
        let span_type = self.async_named_type(
            if name == MEMORY {
                "System.Span`1"
            } else {
                "System.ReadOnlySpan`1"
            },
            &ty.generic_args,
        );
        let span = self.span_from_array(&span_type, array, start, count)?;
        let (_, array, start, length) = self.span_parts(&span)?;
        Ok(view(self, ty, array, start, length))
    }

    pub(crate) fn memory_parts(&self, value: &Value) -> Result<(TypeHandle, Value, i32, i32)> {
        let value = self.deref(value)?;
        let ty = match &value {
            Value::Struct(record) => record.ty.clone(),
            Value::Object(object) => match self.heap.get(*object)? {
                ObjectData::Boxed { ty, .. } => ty.clone(),
                _ => return Err(invalid("managed memory is not a value record")),
            },
            _ => return Err(invalid("managed memory is not a value record")),
        };
        if !ty.is_builtin()
            || !matches!(self.base_type_name(&ty)?.as_str(), MEMORY | READ_ONLY)
            || ty.generic_args.len() != 1
        {
            return Err(invalid("expected Memory<T> or ReadOnlyMemory<T>"));
        }
        let array = self.async_get(&value, ARRAY)?;
        let start = self.async_i32(&value, START, 0)?;
        let length = self.async_i32(&value, LENGTH, 0)?;
        if length < 0 {
            return Err(invalid("negative managed memory length"));
        }
        Ok((ty, array, start, length))
    }

    /// Slice or re-type an existing Memory without asking its manager for a Span.
    /// Stream/Pipe views must retain the manager and defer access until needed.
    pub(crate) fn memory_slice_view(
        &mut self,
        ty: &TypeHandle,
        source: &Value,
        offset: i32,
        count: Option<i32>,
    ) -> Result<Value> {
        let (source_type, owner, start, length) = self.memory_parts(source)?;
        if !ty.is_builtin()
            || !matches!(self.base_type_name(ty)?.as_str(), MEMORY | READ_ONLY)
            || ty.generic_args != source_type.generic_args
        {
            return Err(invalid("memory slice element identity differs"));
        }
        let count = count.unwrap_or_else(|| length.saturating_sub(offset));
        if offset < 0 || offset > length || count < 0 || count > length - offset {
            return Err(managed(
                "System.ArgumentOutOfRangeException",
                "memory slice exceeds its bounds",
            ));
        }
        Ok(view(self, ty, owner, start.wrapping_add(offset), count))
    }

    pub(crate) fn memory_span(&mut self, value: &Value) -> VmResult<Value> {
        let (ty, array, start, length) = self.memory_parts(value)?;
        // The public representation retains the signed index (also visible to
        // managers' Pin and MemoryMarshal), while Span masks the high flag bit.
        let start = (start as u32 & 0x7fff_ffff) as i32;
        let span = self.async_named_type(
            if self.base_type_name(&ty)? == MEMORY {
                "System.Span`1"
            } else {
                "System.ReadOnlySpan`1"
            },
            &ty.generic_args,
        );
        if let Some(manager) = manager::owner_type(self, &array)? {
            if manager.generic_args != ty.generic_args {
                return Err(invalid("MemoryManager element identity differs from its view").into());
            }
            let _root = self.heap.root(array.as_object()?)?;
            let writable = self.async_named_type("System.Span`1", &ty.generic_args);
            let current = self
                .async_interface_call(array, manager, "GetSpan", &[], writable.clone(), &[])?
                .ok_or_else(|| invalid("MemoryManager.GetSpan returned void"))?;
            let (actual, owner, offset, available) = self.span_parts(&current)?;
            if actual != writable {
                return Err(invalid("MemoryManager.GetSpan returned an incompatible Span").into());
            }
            self.span_validate(&current)?;
            if start > available || length > available - start {
                return Err(managed(
                    "System.ArgumentOutOfRangeException",
                    "memory exceeds manager span",
                )
                .into());
            }
            let offset = offset
                .checked_add(start)
                .ok_or_else(|| invalid("manager span offset overflow"))?;
            return Ok(self.span_view(&span, owner, offset, length));
        }
        // AsMemory may expose a string-backed Memory<char> for reading. Its
        // StringElement references still enforce this VM's immutable-string rule.
        if let Value::Object(object) = &array {
            if matches!(self.heap.get(*object)?, ObjectData::String(_)) {
                let readonly = self.async_named_type("System.ReadOnlySpan`1", &ty.generic_args);
                let checked = self.span_from_array(&readonly, array, start, Some(length))?;
                let (_, owner, offset, count) = self.span_parts(&checked)?;
                return Ok(self.span_view(&span, owner, offset, count));
            }
        }
        Ok(self.span_from_array(&span, array, start, Some(length))?)
    }

    pub(crate) fn memory_elements(&mut self, value: &Value) -> VmResult<Vec<Value>> {
        let span = self.memory_span(value)?;
        Ok(self.span_elements(&span)?.1)
    }

    pub(crate) fn memory_copy(&mut self, source: &Value, destination: &Value) -> VmResult<bool> {
        let (source_type, _, _, _) = self.memory_parts(source)?;
        let (destination_type, _, _, _) = self.memory_parts(destination)?;
        if self.base_type_name(&destination_type)? != MEMORY
            || source_type.generic_args != destination_type.generic_args
        {
            return Err(invalid(
                "memory copy requires a writable destination of the same element type",
            )
            .into());
        }
        let source_span = self.memory_span(source)?;
        let mark = self.transient_roots.len();
        self.transient_roots.push(source_span.clone());
        let result = (|| {
            let destination_span = self.memory_span(destination)?;
            let copied = self
                .copy_span_values(&source_span, &destination_span, true)?
                .ok_or_else(|| invalid("Span.TryCopyTo returned void"))?;
            Ok(copied.as_i32()? != 0)
        })();
        self.transient_roots.truncate(mark);
        result
    }
}

fn extension(vm: &mut Runtime, e: &ExternalMethod, args: &[Value]) -> VmResult<Option<Value>> {
    let key = vm.external_key(e)?;
    let string = key.parameter_types.first().map(String::as_str) == Some("System.String");
    let element = if string {
        TypeHandle::builtin(3)
    } else if e.method_args.len() == 1 {
        e.method_args[0].clone()
    } else {
        return Err(unsupported(e));
    };
    let ty = vm.async_named_type(if string { READ_ONLY } else { MEMORY }, &[element.clone()]);
    let input = if string {
        TypeHandle::builtin(14)
    } else {
        vm.compound_type(element, CompoundTypeKind::Vector)?
    };
    let params = e
        .signature
        .params
        .iter()
        .map(|p| vm.resolve_sig(e.assembly, p, &e.owner.generic_args, &e.method_args))
        .collect::<Result<Vec<_>>>()?;
    let index = vm.builtin_type("System.Index");
    let range = vm.builtin_type("System.Range");
    if !(1..=3).contains(&params.len())
        || params[0] != input
        || !(params[1..].iter().all(|p| *p == TypeHandle::builtin(8))
            || params.len() == 2 && (params[1] == index || params[1] == range))
    {
        return Err(unsupported(e));
    }
    if !shape(vm, e, args, false, usize::from(!string), &params, &ty) {
        return Err(unsupported(e));
    }
    let (start, count) = if params.get(1).is_some_and(|p| *p == index || *p == range) {
        let whole = vm.memory_from_array(&ty, args[0].clone(), 0, None)?;
        let length = vm.memory_parts(&whole)?.3;
        let offset = |encoded: i32| {
            if encoded < 0 {
                length as i64 + encoded as i64 + 1
            } else {
                encoded as i64
            }
        };
        let (start, end) = if params[1] == index {
            (offset(vm.index_encoded(&args[1])?), length as i64)
        } else {
            let (a, b) = vm.range_encoded(&args[1])?;
            (offset(a), offset(b))
        };
        if start < 0 || end < start || end > length as i64 {
            return Err(vm.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                if params[1] == index {
                    "startIndex"
                } else {
                    "range"
                },
            ));
        }
        (start as i32, Some((end - start) as i32))
    } else {
        (
            args.get(1).map(Value::as_i32).transpose()?.unwrap_or(0),
            args.get(2).map(Value::as_i32).transpose()?,
        )
    };
    Ok(Some(vm.memory_from_array(
        &ty,
        args[0].clone(),
        start,
        count,
    )?))
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> Option<VmResult<Option<Value>>> {
    let name = vm.base_type_name(&e.owner).ok()?;
    if let Some(result) = array_pool::call(vm, e, args, &name) {
        return Some(result);
    }
    if let Some(result) = memory_marshal::call(vm, e, args, &name) {
        return Some(result);
    }
    if let Some(result) = manager::call(vm, e, args, &name) {
        return Some(result);
    }
    if let Some(result) = array_segment::call(vm, e, args, &name) {
        return Some(result);
    }
    if let Some(result) = pools::call(vm, e, args, &name) {
        return Some(result);
    }
    if let Some(result) = pinning::call(vm, e, args, &name) {
        return Some(result);
    }
    if matches!(
        name.as_str(),
        "System.Object" | "System.ValueType" | "System.IEquatable`1"
    ) && e.signature.has_this
        && !args.is_empty()
    {
        if let Ok(actual) = vm.value_type(&args[0]) {
            let actual_name = vm.base_type_name(&actual).ok();
            if matches!(
                actual_name.as_deref(),
                Some("System.SequencePosition" | "System.Buffers.ReadOnlySequence`1")
            ) && matches!(name.as_str(), "System.Object" | "System.ValueType")
                && matches!(e.name.as_str(), "Equals" | "GetHashCode" | "ToString")
            {
                let mut forwarded = e.clone();
                forwarded.owner = actual;
                return sequence::call(vm, &forwarded, args, actual_name.as_deref().unwrap());
            }
            if matches!(
                vm.base_type_name(&actual).ok().as_deref(),
                Some(MEMORY | READ_ONLY)
            ) {
                if name == "System.IEquatable`1" {
                    if e.owner.generic_args == [actual.clone()]
                        && e.name == "Equals"
                        && shape(
                            vm,
                            e,
                            args,
                            true,
                            0,
                            &[actual.clone()],
                            &TypeHandle::builtin(2),
                        )
                    {
                        return Some((|| {
                            let (_, a, i, n) = vm.memory_parts(&args[0])?;
                            let (_, b, j, m) = vm.memory_parts(&args[1])?;
                            Ok(Some(Value::I32(i32::from(a == b && i == j && n == m))))
                        })());
                    }
                    return Some(Err(unsupported(e)));
                }
                if matches!(e.name.as_str(), "Equals" | "GetHashCode" | "ToString") {
                    let actual_name = match vm.base_type_name(&actual) {
                        Ok(name) => name,
                        Err(error) => return Some(Err(error.into())),
                    };
                    let mut forwarded = e.clone();
                    forwarded.owner = actual;
                    return Some(memory_call(vm, &forwarded, args, &actual_name));
                }
            }
        }
    }
    if let Some(result) = sequence::call(vm, e, args, &name) {
        return Some(result);
    }
    if name == "System.MemoryExtensions" && e.name == "AsMemory" {
        return Some(extension(vm, e, args));
    }
    if !matches!(name.as_str(), MEMORY | READ_ONLY) {
        return None;
    }
    Some(memory_call(vm, e, args, &name))
}

fn memory_call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    name: &str,
) -> VmResult<Option<Value>> {
    if !e.owner.is_builtin() || e.owner.generic_args.len() != 1 {
        return Err(unsupported(e));
    }
    let element = e.owner.generic_args[0].clone();
    let memory = vm.async_named_type(MEMORY, &[element.clone()]);
    let readonly = vm.async_named_type(READ_ONLY, &[element.clone()]);
    let array = vm.compound_type(element.clone(), CompoundTypeKind::Vector)?;
    let span = vm.async_named_type(
        if name == MEMORY {
            "System.Span`1"
        } else {
            "System.ReadOnlySpan`1"
        },
        &[element.clone()],
    );
    let params = e
        .signature
        .params
        .iter()
        .map(|p| vm.resolve_sig(e.assembly, p, &e.owner.generic_args, &e.method_args))
        .collect::<Result<Vec<_>>>()?;
    let int = TypeHandle::builtin(8);
    let boolean = TypeHandle::builtin(2);
    let void = TypeHandle::builtin(1);
    let object = TypeHandle::builtin(28);
    let memory_handle = vm.builtin_type("System.Buffers.MemoryHandle");
    let (instance, expected, returned) = match (e.name.as_str(), params.as_slice()) {
        (".ctor", [a]) if *a == array => (true, vec![array.clone()], void),
        (".ctor", [a, b, c]) if *a == array && *b == int && *c == int => {
            (true, params.clone(), void)
        }
        ("get_Empty", []) => (false, vec![], e.owner.clone()),
        ("op_Implicit", [a]) if *a == array => (false, params.clone(), e.owner.clone()),
        ("op_Implicit", [a]) if name == MEMORY && *a == memory => (false, params.clone(), readonly),
        ("get_Length" | "GetHashCode", []) => (true, vec![], int.clone()),
        ("get_IsEmpty", []) => (true, vec![], boolean.clone()),
        ("get_Span", []) => (true, vec![], span),
        ("ToArray", []) => (true, vec![], array),
        ("ToString", []) => (true, vec![], TypeHandle::builtin(14)),
        ("Pin", []) => (true, vec![], memory_handle),
        ("Slice", [a]) if *a == int => (true, params.clone(), e.owner.clone()),
        ("Slice", [a, b]) if *a == int && *b == int => (true, params.clone(), e.owner.clone()),
        ("CopyTo", [a]) if *a == memory => (true, params.clone(), void),
        ("TryCopyTo", [a]) if *a == memory => (true, params.clone(), boolean.clone()),
        ("Equals", [a]) if *a == e.owner || *a == object => (true, params.clone(), boolean),
        _ => return Err(unsupported(e)),
    };
    if !shape(vm, e, args, instance, 0, &expected, &returned) {
        return Err(unsupported(e));
    }
    if e.name == "get_Empty" {
        return Ok(Some(view(vm, &e.owner, Value::Null, 0, 0)));
    }
    if e.name == ".ctor" {
        let value = vm.memory_from_array(
            &e.owner,
            args[1].clone(),
            args.get(2).map(Value::as_i32).transpose()?.unwrap_or(0),
            args.get(3).map(Value::as_i32).transpose()?,
        )?;
        write_value(vm, &args[0], value)?;
        return Ok(None);
    }
    if e.name == "op_Implicit" {
        let value = if params[0] == memory {
            let (_, array, start, length) = vm.memory_parts(&args[0])?;
            view(vm, &returned, array, start, length)
        } else {
            vm.memory_from_array(&returned, args[0].clone(), 0, None)?
        };
        return Ok(Some(value));
    }
    let (actual, array, start, length) = vm.memory_parts(&args[0])?;
    if actual != e.owner {
        return Err(unsupported(e));
    }
    match e.name.as_str() {
        "get_Length" => Ok(Some(Value::I32(length))),
        "get_IsEmpty" => Ok(Some(Value::I32(i32::from(length == 0)))),
        "get_Span" => Ok(Some(vm.memory_span(&args[0])?)),
        "Pin" => pinning::pin(vm, &args[0]).map(Some),
        "Slice" => {
            let offset = args[1].as_i32()?;
            let count = args
                .get(2)
                .map(Value::as_i32)
                .transpose()?
                .unwrap_or_else(|| length.saturating_sub(offset));
            if offset < 0 || count < 0 || offset > length || count > length - offset {
                return Err(if args.len() == 2 {
                    vm.completion_parameter_error("System.ArgumentOutOfRangeException", "start")
                } else {
                    managed(
                        "System.ArgumentOutOfRangeException",
                        "memory slice exceeds its bounds",
                    )
                    .into()
                });
            }
            Ok(Some(view(
                vm,
                &e.owner,
                array,
                start.wrapping_add(offset),
                count,
            )))
        }
        "ToArray" => {
            let elements = vm.memory_elements(&args[0])?;
            Ok(Some(Value::Object(vm.async_array(element, elements)?)))
        }
        "ToString" => {
            let value = if element == TypeHandle::builtin(3) {
                let text = vm
                    .memory_elements(&args[0])?
                    .into_iter()
                    .map(|v| v.as_i32().map(|n| n as u16))
                    .collect::<Result<Vec<_>>>()?;
                vm.string_utf16(text)?
            } else {
                let element_name = vm.base_type_name(&element)?;
                let element_name = element_name
                    .rsplit(['.', '+'])
                    .next()
                    .unwrap_or(&element_name);
                let text = format!(
                    "{}<{}>[{}]",
                    if name == MEMORY {
                        "System.Memory"
                    } else {
                        "System.ReadOnlyMemory"
                    },
                    element_name,
                    length
                );
                vm.string(&text)?
            };
            Ok(Some(Value::Object(value)))
        }
        "CopyTo" | "TryCopyTo" => {
            let copied = vm.memory_copy(&args[0], &args[1])?;
            if e.name == "TryCopyTo" {
                Ok(Some(Value::I32(i32::from(copied))))
            } else if copied {
                Ok(None)
            } else {
                Err(vm.reflection_instantiation_error(
                    "System.ArgumentException",
                    "Destination is too short.",
                    Some("destination"),
                ))
            }
        }
        "Equals" => {
            let equal = match vm.memory_parts(&args[1]) {
                Ok((other, storage, offset, count)) => {
                    other.generic_args == e.owner.generic_args
                        && array == storage
                        && start == offset
                        && length == count
                }
                Err(_) => false,
            };
            Ok(Some(Value::I32(i32::from(equal))))
        }
        "GetHashCode" => {
            if matches!(array, Value::Null) {
                return Ok(Some(Value::I32(0)));
            }
            let owner = array.as_object()?;
            vm.heap.get(owner)?;
            let identity = (owner.slot.wrapping_mul(0x9e37_79b9) ^ owner.generation) as i32;
            Ok(Some(Value::I32(
                identity
                    .wrapping_mul(31)
                    .wrapping_add(start)
                    .wrapping_mul(31)
                    .wrapping_add(length),
            )))
        }
        _ => Err(unsupported(e)),
    }
}
