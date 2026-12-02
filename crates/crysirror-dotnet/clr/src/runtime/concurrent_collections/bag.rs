//! CoreCLR 8's public bag contract over traced, thread-owned managed queues.
//!
//! Local operations take the newest item; stealing takes another thread's
//! oldest item. The shared runtime gate serializes these commits. No queue
//! pointer escapes the heap and no native pointer/word width represents an ID.
//! Snapshot creation and commits do not yield or call managed user code.
use super::*;

#[cfg(test)]
mod tests;

const PREVIOUS: u32 = 0xfb10_0030;

impl Runtime {
    fn cc_bag_initialize(&mut self, object: ObjectRef) -> Result<()> {
        self.cc_put(object, HEAD, Value::Null)?;
        self.cc_put(object, COUNT, Value::I32(0))
    }

    fn cc_bag_local(&mut self, object: ObjectRef) -> Result<Option<ObjectRef>> {
        let mut queue = self.cc_link(object, HEAD)?;
        while let Some(current) = queue {
            self.cc_charge(1)?;
            // I64 is only a lossless container for all 64 identity bits.
            if self.cc_get(current, OWNER)?.as_i64()? as u64 == self.thread_id {
                return Ok(Some(current));
            }
            queue = self.cc_link(current, NEXT)?;
        }
        Ok(None)
    }

    fn cc_bag_queue(&mut self, object: ObjectRef, element: &TypeHandle) -> Result<ObjectRef> {
        let ty = self.cc_generic(
            "UnityClr.ConcurrentBagQueue`1",
            std::slice::from_ref(element),
        );
        self.cc_instance(
            ty,
            vec![
                (OWNER, Value::I64(self.thread_id as i64)),
                (NEXT, self.cc_get(object, HEAD)?),
                (HEAD, Value::Null),
                (TAIL, Value::Null),
                (COUNT, Value::I32(0)),
            ],
        )
    }

    fn cc_bag_add(
        &mut self,
        object: ObjectRef,
        element: &TypeHandle,
        value: Value,
    ) -> VmResult<()> {
        if !self.value_fits(&value, element)? {
            return Err(invalid("ConcurrentBag item has the wrong type").into());
        }
        let count = self
            .cc_number(object, COUNT)?
            .checked_add(1)
            .ok_or_else(|| managed("System.OutOfMemoryException", "ConcurrentBag count"))?;
        let local = self.cc_bag_local(object)?;
        let queue = match local {
            Some(queue) => queue,
            None => self.cc_bag_queue(object, element)?,
        };
        let head = self.cc_link(queue, HEAD)?;
        let queue_count = self
            .cc_number(queue, COUNT)?
            .checked_add(1)
            .ok_or_else(|| managed("System.OutOfMemoryException", "ConcurrentBag queue count"))?;
        let ty = self.cc_generic(
            "UnityClr.ConcurrentBagNode`1",
            std::slice::from_ref(element),
        );
        let node = self.cc_instance(
            ty,
            vec![
                (VALUE, value),
                (NEXT, head.map(Value::Object).unwrap_or(Value::Null)),
                (PREVIOUS, Value::Null),
            ],
        )?;
        // Allocation and budget admission have all succeeded. Publish the
        // entire queue/node change without a safepoint or callback.
        if let Some(head) = head {
            self.cc_put(head, PREVIOUS, Value::Object(node))?;
        } else {
            self.cc_put(queue, TAIL, Value::Object(node))?;
        }
        self.cc_put(queue, HEAD, Value::Object(node))?;
        self.cc_put(queue, COUNT, Value::I32(queue_count))?;
        if local.is_none() {
            self.cc_put(object, HEAD, Value::Object(queue))?;
        }
        self.cc_put(object, COUNT, Value::I32(count))?;
        Ok(())
    }

    fn cc_bag_steal_from(
        &mut self,
        mut queue: Option<ObjectRef>,
        stop: Option<ObjectRef>,
    ) -> Result<Option<(ObjectRef, ObjectRef)>> {
        while queue != stop {
            let Some(current) = queue else { break };
            self.cc_charge(1)?;
            if let Some(node) = self.cc_link(current, TAIL)? {
                return Ok(Some((current, node)));
            }
            queue = self.cc_link(current, NEXT)?;
        }
        Ok(None)
    }

    fn cc_bag_candidate(&mut self, object: ObjectRef) -> Result<Option<(ObjectRef, ObjectRef)>> {
        let local = self.cc_bag_local(object)?;
        if let Some(queue) = local {
            if let Some(node) = self.cc_link(queue, HEAD)? {
                return Ok(Some((queue, node)));
            }
            let next = self.cc_link(queue, NEXT)?;
            if let Some(found) = self.cc_bag_steal_from(next, None)? {
                return Ok(Some(found));
            }
        }
        let head = self.cc_link(object, HEAD)?;
        self.cc_bag_steal_from(head, local)
    }

    fn cc_bag_out_ref(&mut self, value: &Value, element: &TypeHandle) -> Result<ManagedByRef> {
        let Value::ByRef(address) = value else {
            return Err(invalid(
                "ConcurrentBag Try operation requires an out reference",
            ));
        };
        let mut owner = address;
        while let ManagedByRef::StructField { parent, .. } = owner {
            owner = parent;
        }
        if matches!(owner, ManagedByRef::StringElement { .. })
            || matches!(owner, ManagedByRef::Static(field) if field.owner.is_builtin())
        {
            return Err(invalid("ConcurrentBag output reference is readonly"));
        }
        let previous = self.read_byref(address)?;
        if !self.value_fits(&previous, element)? {
            return Err(invalid("ConcurrentBag output reference has the wrong type"));
        }
        Ok(address.clone())
    }

    fn cc_bag_try(
        &mut self,
        object: ObjectRef,
        element: &TypeHandle,
        output: &Value,
        take: bool,
    ) -> VmResult<Option<Value>> {
        let output = self.cc_bag_out_ref(output, element)?;
        let found = self.cc_bag_candidate(object)?;
        let Some((queue, node)) = found else {
            let empty = self.default_value(element)?;
            self.write_byref(&output, empty)?;
            return Ok(boolean(false));
        };
        let value = self.cc_get(node, VALUE)?;
        if !take {
            self.write_byref(&output, value)?;
            return Ok(boolean(true));
        }
        let next = self.cc_link(node, NEXT)?;
        let previous = self.cc_link(node, PREVIOUS)?;
        let count = self.cc_number(object, COUNT)?;
        let queue_count = self.cc_number(queue, COUNT)?;
        if count <= 0 || queue_count <= 0 {
            return Err(invalid("ConcurrentBag queue count is inconsistent").into());
        }
        let empty = self.default_value(element)?;
        // Validate and perform the only externally supplied write before
        // consuming an item. A stale/readonly destination cannot lose data.
        self.write_byref(&output, value)?;
        if let Some(previous) = previous {
            self.cc_put(
                previous,
                NEXT,
                next.map(Value::Object).unwrap_or(Value::Null),
            )?;
        } else {
            self.cc_put(queue, HEAD, next.map(Value::Object).unwrap_or(Value::Null))?;
        }
        if let Some(next) = next {
            self.cc_put(
                next,
                PREVIOUS,
                previous.map(Value::Object).unwrap_or(Value::Null),
            )?;
        } else {
            self.cc_put(
                queue,
                TAIL,
                previous.map(Value::Object).unwrap_or(Value::Null),
            )?;
        }
        self.cc_put(queue, COUNT, Value::I32(queue_count - 1))?;
        self.cc_put(object, COUNT, Value::I32(count - 1))?;
        self.cc_put(node, VALUE, empty)?;
        self.cc_put(node, NEXT, Value::Null)?;
        self.cc_put(node, PREVIOUS, Value::Null)?;
        Ok(boolean(true))
    }

    fn cc_bag_values(&mut self, object: ObjectRef) -> Result<Vec<Value>> {
        let count = usize::try_from(self.cc_number(object, COUNT)?)
            .map_err(|_| invalid("negative ConcurrentBag count"))?;
        self.cc_charge(count)?;
        let mut values = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| managed("System.OutOfMemoryException", "ConcurrentBag snapshot"))?;
        let mut queue = self.cc_link(object, HEAD)?;
        while let Some(current) = queue {
            self.cc_charge(1)?;
            let mut node = self.cc_link(current, HEAD)?;
            while let Some(item) = node {
                if values.len() >= count {
                    return Err(invalid("ConcurrentBag snapshot count is inconsistent"));
                }
                values.push(self.cc_get(item, VALUE)?);
                node = self.cc_link(item, NEXT)?;
            }
            queue = self.cc_link(current, NEXT)?;
        }
        if values.len() != count {
            return Err(invalid("ConcurrentBag snapshot count is inconsistent"));
        }
        Ok(values)
    }

    fn cc_bag_array(&mut self, object: ObjectRef, element: &TypeHandle) -> Result<Value> {
        let values = self.cc_bag_values(object)?;
        if values.is_empty() {
            self.arr_empty(element)
        } else {
            self.make_array(element.clone(), values).map(Value::Object)
        }
    }

    fn cc_bag_clear(&mut self, object: ObjectRef) -> Result<()> {
        let mut queues = Vec::new();
        let mut queue = self.cc_link(object, HEAD)?;
        while let Some(current) = queue {
            self.cc_charge(1)?;
            queues
                .try_reserve(1)
                .map_err(|_| managed("System.OutOfMemoryException", "ConcurrentBag clear"))?;
            queues.push(current);
            queue = self.cc_link(current, NEXT)?;
        }
        self.cc_charge(self.cc_number(object, COUNT)? as usize)?;
        for queue in queues {
            // Queue identity/order survive Clear, like CoreCLR's thread-local
            // work queues. Only their managed item graph is released.
            self.cc_put(queue, HEAD, Value::Null)?;
            self.cc_put(queue, TAIL, Value::Null)?;
            self.cc_put(queue, COUNT, Value::I32(0))?;
        }
        self.cc_put(object, COUNT, Value::I32(0))
    }

    fn cc_bag_copy(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        object: ObjectRef,
        element: &TypeHandle,
        nongeneric: bool,
    ) -> VmResult<()> {
        if matches!(args[1], Value::Null) {
            return Err(null("array").into());
        }
        let vector = self.compound_type(element.clone(), CompoundTypeKind::Vector)?;
        let typed = !nongeneric || self.assignable(&args[1], &vector)?;
        if !typed {
            // ICollection's fallback snapshots, releases the bag operation,
            // and then uses Array.CopyTo (including its widening, unboxing,
            // rank, lower-bound and partial-write behavior).
            let source = self.cc_bag_array(object, element)?;
            let mut call = e.clone();
            call.owner = self.builtin_type("System.Array");
            return self
                .array_completion_call(&call, &[source, args[1].clone(), args[2].clone()])
                .ok_or_else(|| invalid("ConcurrentBag Array.CopyTo fallback was not routed"))?
                .map(|_| ());
        }
        let index = args[2].as_i32()?;
        if index < 0 {
            return Err(range("index").into());
        }
        let Some(mut queue) = self.cc_link(object, HEAD)? else {
            // The fixed CoreCLR contract returns before checking capacity
            // when this bag has never created a thread-local queue.
            return Ok(());
        };
        let destination = args[1].as_object()?;
        let length = match self.heap.get(destination)? {
            ObjectData::Array {
                elements,
                lengths,
                lower_bounds,
                ..
            } if lengths.len() == 1 && lower_bounds == &[0] => elements.len(),
            _ => return Err(argument("destination must be a vector").into()),
        };
        let count = usize::try_from(self.cc_number(object, COUNT)?)
            .map_err(|_| invalid("negative ConcurrentBag count"))?;
        let mut offset = index as usize;
        if offset > length || count > length - offset {
            return Err(argument("destination array is too short").into());
        }
        self.cc_charge(count)?;
        loop {
            self.cc_charge(1)?;
            let queue_count = usize::try_from(self.cc_number(queue, COUNT)?)
                .map_err(|_| invalid("negative ConcurrentBag queue count"))?;
            let end = offset
                .checked_add(queue_count)
                .filter(|end| *end <= length)
                .ok_or_else(|| invalid("ConcurrentBag copy count is inconsistent"))?;
            let mut destination_index = end;
            let mut item = self.cc_link(queue, TAIL)?;
            while let Some(node) = item {
                if destination_index == offset {
                    return Err(invalid("ConcurrentBag copy chain is inconsistent").into());
                }
                destination_index -= 1;
                let value = self.cc_get(node, VALUE)?;
                let value = self
                    .array_typed_store_value(destination, element, value)
                    .map_err(|error| match error {
                        Error::Managed { ref type_name, .. }
                            if type_name == "System.ArrayTypeMismatchException" =>
                        {
                            managed(
                                "System.InvalidCastException",
                                "ConcurrentBag array element type mismatch",
                            )
                        }
                        error => error,
                    })?;
                self.cc_array_set(destination, destination_index, value)?;
                item = self.cc_link(node, PREVIOUS)?;
            }
            if destination_index != offset {
                return Err(invalid("ConcurrentBag copy chain is inconsistent").into());
            }
            offset = end;
            let Some(next) = self.cc_link(queue, NEXT)? else {
                break;
            };
            queue = next;
        }
        Ok(())
    }

    pub(super) fn cc_bag_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        ty: &TypeHandle,
    ) -> VmResult<Option<Value>> {
        let owner = self.base_type_name(&e.owner)?;
        let own = e.owner == *ty;
        let producer = owner == "System.Collections.Concurrent.IProducerConsumerCollection`1";
        let collection = owner == "System.Collections.ICollection";
        let enumerable = matches!(
            owner.as_str(),
            "System.Collections.IEnumerable" | "System.Collections.Generic.IEnumerable`1"
        );
        let readonly = owner == "System.Collections.Generic.IReadOnlyCollection`1";
        let element = ty.generic_args[0].clone();
        let array = self.compound_type(element.clone(), CompoundTypeKind::Vector)?;
        let byref = self.compound_type(element.clone(), CompoundTypeKind::ByRef)?;
        let void = TypeHandle::builtin(1);
        let bool_ty = TypeHandle::builtin(2);
        let int = TypeHandle::builtin(8);
        let valid = match e.name.as_str() {
            ".ctor" if own => {
                let source = self.cc_generic(
                    "System.Collections.Generic.IEnumerable`1",
                    std::slice::from_ref(&element),
                );
                self.cc_signature(e, args, &[], &void, 0)
                    || self.cc_signature(e, args, &[source], &void, 0)
            }
            "Add" if own => self.cc_signature(e, args, std::slice::from_ref(&element), &void, 0),
            "TryAdd" if producer => {
                self.cc_signature(e, args, std::slice::from_ref(&element), &bool_ty, 0)
            }
            "TryTake" if own || producer => {
                self.cc_signature(e, args, &[byref.clone()], &bool_ty, 0)
            }
            "TryPeek" if own => self.cc_signature(e, args, &[byref], &bool_ty, 0),
            "get_Count" if own || producer || collection || readonly => {
                self.cc_signature(e, args, &[], &int, 0)
            }
            "get_IsEmpty" if own => self.cc_signature(e, args, &[], &bool_ty, 0),
            "Clear" if own => self.cc_signature(e, args, &[], &void, 0),
            "ToArray" if own || producer => self.cc_signature(e, args, &[], &array, 0),
            "CopyTo" if own || producer || collection => {
                let target = if collection {
                    self.builtin_type("System.Array")
                } else {
                    array
                };
                self.cc_signature(e, args, &[target, int], &void, 0)
            }
            "GetEnumerator" if own || producer || collection || enumerable || readonly => {
                self.cc_enum_signature(e, args, &element, false)
            }
            "get_IsSynchronized" if collection || producer => {
                self.cc_signature(e, args, &[], &bool_ty, 0)
            }
            "get_SyncRoot" if collection || producer => {
                self.cc_signature(e, args, &[], &TypeHandle::builtin(28), 0)
            }
            _ => false,
        };
        if !valid {
            return Err(unsupported(e));
        }
        let object = args[0].as_object()?;
        match e.name.as_str() {
            ".ctor" => {
                if args.len() == 2 && matches!(args[1], Value::Null) {
                    return Err(null("collection").into());
                }
                self.cc_bag_initialize(object)?;
                if args.len() == 2 {
                    // IEnumerable construction creates the owner's queue even
                    // for an empty source, before invoking GetEnumerator.
                    let queue = self.cc_bag_queue(object, &element)?;
                    self.cc_put(object, HEAD, Value::Object(queue))?;
                    self.cc_source(args[1].clone(), &element, |vm, value| {
                        vm.cc_bag_add(object, &element, value)
                    })?;
                }
                Ok(None)
            }
            "Add" | "TryAdd" => {
                self.cc_bag_add(object, &element, args[1].clone())?;
                Ok(if producer { boolean(true) } else { None })
            }
            "TryTake" | "TryPeek" => {
                self.cc_bag_try(object, &element, &args[1], e.name == "TryTake")
            }
            "get_Count" => Ok(Some(Value::I32(self.cc_number(object, COUNT)?))),
            "get_IsEmpty" => Ok(boolean(self.cc_number(object, COUNT)? == 0)),
            "get_IsSynchronized" => Ok(boolean(false)),
            "get_SyncRoot" => Err(not_supported().into()),
            "Clear" => {
                self.cc_bag_clear(object)?;
                Ok(None)
            }
            "ToArray" => self
                .cc_bag_array(object, &element)
                .map(Some)
                .map_err(Into::into),
            "CopyTo" => {
                self.cc_bag_copy(e, args, object, &element, collection)?;
                Ok(None)
            }
            "GetEnumerator" => {
                let data = self.cc_bag_array(object, &element)?;
                let current = self.default_value(&element)?;
                let iterator = self.cc_generic(BAG_ENUM, &[element]);
                Ok(Some(Value::Object(self.cc_instance(
                    iterator,
                    vec![(DATA, data), (POSITION, Value::I32(-1)), (CURRENT, current)],
                )?)))
            }
            _ => Err(unsupported(e)),
        }
    }

    pub(super) fn cc_bag_enum_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        ty: &TypeHandle,
    ) -> VmResult<Option<Value>> {
        let owner = self.base_type_name(&e.owner)?;
        let own = e.owner == *ty;
        let generic = owner == "System.Collections.Generic.IEnumerator`1";
        let nongeneric = owner == "System.Collections.IEnumerator";
        let disposable = owner == "System.IDisposable";
        let element = ty.generic_args[0].clone();
        let valid = match e.name.as_str() {
            "MoveNext" if own || generic || nongeneric => {
                self.cc_signature(e, args, &[], &TypeHandle::builtin(2), 0)
            }
            "Reset" if own || generic || nongeneric => {
                self.cc_signature(e, args, &[], &TypeHandle::builtin(1), 0)
            }
            "Dispose" if own || generic || disposable => {
                self.cc_signature(e, args, &[], &TypeHandle::builtin(1), 0)
            }
            "get_Current" if own || generic || nongeneric => {
                let result = if nongeneric {
                    TypeHandle::builtin(28)
                } else if generic {
                    e.owner.generic_args[0].clone()
                } else {
                    element.clone()
                };
                self.cc_signature(e, args, &[], &result, 0)
            }
            _ => false,
        };
        if !valid {
            return Err(unsupported(e));
        }
        let object = args[0].as_object()?;
        let position = self.cc_number(object, POSITION)?;
        let data = self.cc_get(object, DATA)?.as_object()?;
        let length = self.cc_array_len(data)?;
        match e.name.as_str() {
            "get_Current" => {
                if nongeneric && (position < 0 || position as usize >= length) {
                    return Err(managed(
                        "System.InvalidOperationException",
                        "enumeration position is invalid",
                    )
                    .into());
                }
                let current = self.cc_get(object, CURRENT)?;
                if nongeneric {
                    self.box_for_type(current, &element)
                        .map(Some)
                        .map_err(Into::into)
                } else {
                    Ok(Some(current))
                }
            }
            "MoveNext" => {
                if position >= 0 && position as usize >= length {
                    return Ok(boolean(false));
                }
                let next = (position + 1) as usize;
                if next < length {
                    let value = self.cc_array_get(data, next)?;
                    self.cc_put(object, CURRENT, value)?;
                    self.cc_put(object, POSITION, Value::I32(next as i32))?;
                    Ok(boolean(true))
                } else {
                    self.cc_put(object, POSITION, Value::I32(length as i32))?;
                    Ok(boolean(false))
                }
            }
            "Reset" => {
                let empty = self.default_value(&element)?;
                self.cc_put(object, POSITION, Value::I32(-1))?;
                self.cc_put(object, CURRENT, empty)?;
                Ok(None)
            }
            "Dispose" => Ok(None),
            _ => Err(unsupported(e)),
        }
    }
}
