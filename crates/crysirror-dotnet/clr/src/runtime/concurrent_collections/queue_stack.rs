use super::*;
impl Runtime {
    fn cc_linear_initialize(&mut self, object: ObjectRef) -> Result<()> {
        for (token, value) in [
            (HEAD, Value::Null),
            (TAIL, Value::Null),
            (COUNT, Value::I32(0)),
        ] {
            self.cc_put(object, token, value)?;
        }
        Ok(())
    }
    fn cc_linear_push(
        &mut self,
        object: ObjectRef,
        element: &TypeHandle,
        value: Value,
        stack: bool,
    ) -> VmResult<()> {
        let count = self
            .cc_number(object, COUNT)?
            .checked_add(1)
            .ok_or_else(|| managed("System.OutOfMemoryException", "concurrent collection count"))?;
        let old_head = self.cc_get(object, HEAD)?;
        let node_type = self.cc_generic(
            "UnityClr.ConcurrentLinearNode`1",
            std::slice::from_ref(element),
        );
        let node = self.cc_instance(
            node_type,
            vec![
                (VALUE, value),
                (NEXT, if stack { old_head } else { Value::Null }),
            ],
        )?;
        // No callback, safepoint or fallible allocation occurs after this point.
        if stack || count == 1 {
            self.cc_put(object, HEAD, Value::Object(node))?;
        }
        if !stack {
            if let Some(tail) = self.cc_link(object, TAIL)? {
                self.cc_put(tail, NEXT, Value::Object(node))?;
            }
            self.cc_put(object, TAIL, Value::Object(node))?;
        }
        self.cc_put(object, COUNT, Value::I32(count))?;
        Ok(())
    }
    fn cc_linear_values(&mut self, object: ObjectRef) -> Result<Vec<Value>> {
        let count = self.cc_number(object, COUNT)? as usize;
        self.cc_charge(count)?;
        let mut values = Vec::new();
        values.try_reserve_exact(count).map_err(|_| {
            managed(
                "System.OutOfMemoryException",
                "concurrent collection snapshot",
            )
        })?;
        let mut node = self.cc_link(object, HEAD)?;
        while let Some(current) = node {
            values.push(self.cc_get(current, VALUE)?);
            node = self.cc_link(current, NEXT)?;
        }
        Ok(values)
    }
    pub(super) fn cc_linear_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        ty: &TypeHandle,
        stack: bool,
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
        let boolean_type = TypeHandle::builtin(2);
        let int = TypeHandle::builtin(8);
        let object_type = TypeHandle::builtin(28);
        let valid = match e.name.as_str() {
            ".ctor" if own => {
                let source = self.cc_generic(
                    "System.Collections.Generic.IEnumerable`1",
                    std::slice::from_ref(&element),
                );
                self.cc_signature(e, args, &[], &void, 0)
                    || self.cc_signature(e, args, &[source], &void, 0)
            }
            "get_Count" if own || producer || collection || readonly => {
                self.cc_signature(e, args, &[], &int, 0)
            }
            "get_IsEmpty" if own => self.cc_signature(e, args, &[], &boolean_type, 0),
            "Enqueue" if own && !stack => {
                self.cc_signature(e, args, std::slice::from_ref(&element), &void, 0)
            }
            "Push" if own && stack => {
                self.cc_signature(e, args, std::slice::from_ref(&element), &void, 0)
            }
            "TryAdd" if producer => {
                self.cc_signature(e, args, std::slice::from_ref(&element), &boolean_type, 0)
            }
            "TryPeek" if own => {
                self.cc_signature(e, args, std::slice::from_ref(&byref), &boolean_type, 0)
            }
            "TryDequeue" if own && !stack => {
                self.cc_signature(e, args, std::slice::from_ref(&byref), &boolean_type, 0)
            }
            "TryPop" if own && stack => {
                self.cc_signature(e, args, std::slice::from_ref(&byref), &boolean_type, 0)
            }
            "TryTake" if producer => {
                self.cc_signature(e, args, std::slice::from_ref(&byref), &boolean_type, 0)
            }
            "Clear" if own => self.cc_signature(e, args, &[], &void, 0),
            "ToArray" if own || producer => self.cc_signature(e, args, &[], &array, 0),
            "CopyTo" if own || producer || collection => {
                let target = if collection {
                    self.builtin_type("System.Array")
                } else {
                    array.clone()
                };
                self.cc_signature(e, args, &[target, int.clone()], &void, 0)
            }
            "GetEnumerator" if own || producer || collection || enumerable || readonly => {
                self.cc_enum_signature(e, args, &element, false)
            }
            "get_IsSynchronized" if collection || producer => {
                self.cc_signature(e, args, &[], &boolean_type, 0)
            }
            "get_SyncRoot" if collection || producer => {
                self.cc_signature(e, args, &[], &object_type, 0)
            }
            "PushRange" | "TryPopRange" if own && stack => {
                let result = if e.name == "PushRange" { &void } else { &int };
                self.cc_signature(e, args, std::slice::from_ref(&array), result, 0)
                    || self.cc_signature(
                        e,
                        args,
                        &[array.clone(), int.clone(), int.clone()],
                        result,
                        0,
                    )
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
                self.cc_linear_initialize(object)?;
                if args.len() == 2 {
                    self.cc_source(args[1].clone(), &element, |vm, value| {
                        vm.cc_linear_push(object, &element, value, stack)
                    })?;
                }
                Ok(None)
            }
            "get_Count" => Ok(Some(Value::I32(self.cc_number(object, COUNT)?))),
            "get_IsEmpty" => Ok(boolean(self.cc_number(object, COUNT)? == 0)),
            "get_IsSynchronized" => Ok(boolean(false)),
            "get_SyncRoot" => Err(not_supported().into()),
            "Enqueue" | "Push" | "TryAdd" => {
                self.cc_linear_push(object, &element, args[1].clone(), stack)?;
                Ok(if producer { boolean(true) } else { None })
            }
            "TryPeek" | "TryDequeue" | "TryPop" | "TryTake" => {
                let Value::ByRef(output) = &args[1] else {
                    return Err(invalid("Try operation requires an out reference").into());
                };
                let node = self.cc_link(object, HEAD)?;
                let value = if let Some(node) = node {
                    self.cc_get(node, VALUE)?
                } else {
                    self.default_value(&element)?
                };
                if e.name != "TryPeek" {
                    if let Some(node) = node {
                        let next = self.cc_get(node, NEXT)?;
                        let count = self.cc_number(object, COUNT)? - 1;
                        self.cc_put(object, HEAD, next)?;
                        if count == 0 {
                            self.cc_put(object, TAIL, Value::Null)?;
                        }
                        self.cc_put(object, COUNT, Value::I32(count))?;
                        // Snapshots contain copied values, so detached nodes can
                        // release their links and payload immediately.
                        self.cc_put(node, NEXT, Value::Null)?;
                        let empty = self.default_value(&element)?;
                        self.cc_put(node, VALUE, empty)?;
                    }
                }
                self.write_byref(output, value)?;
                Ok(boolean(node.is_some()))
            }
            "Clear" => {
                self.cc_linear_initialize(object)?;
                Ok(None)
            }
            "ToArray" => {
                let values = self.cc_linear_values(object)?;
                Ok(Some(Value::Object(self.make_array(element, values)?)))
            }
            "CopyTo" => {
                let values = self.cc_linear_values(object)?;
                self.cc_linear_copy(
                    &values,
                    &element,
                    &args[1],
                    args[2].as_i32()?,
                    collection,
                    stack,
                )?;
                Ok(None)
            }
            "GetEnumerator" => {
                let values = self.cc_linear_values(object)?;
                Ok(Some(self.cc_new_snapshot_enum(element, values, false)?))
            }
            "PushRange" | "TryPopRange" => {
                let (target_type, items) = self.cc_array(&args[1])?;
                let (start, amount) = if args.len() == 2 {
                    (0, i32::try_from(items.len()).map_err(|_| range("count"))?)
                } else {
                    (args[2].as_i32()?, args[3].as_i32()?)
                };
                if start < 0 || start as usize > items.len() {
                    return Err(range("startIndex").into());
                }
                if amount < 0 {
                    return Err(range("count").into());
                }
                if amount as usize > items.len() - start as usize {
                    return Err(argument("range exceeds array").into());
                }
                self.cc_charge(amount as usize)?;
                if e.name == "PushRange" {
                    let count = self
                        .cc_number(object, COUNT)?
                        .checked_add(amount)
                        .ok_or_else(|| {
                            managed("System.OutOfMemoryException", "concurrent stack count")
                        })?;
                    let mut head = self.cc_get(object, HEAD)?;
                    let node_type = self.cc_generic(
                        "UnityClr.ConcurrentLinearNode`1",
                        std::slice::from_ref(&element),
                    );
                    for value in &items[start as usize..(start + amount) as usize] {
                        let node = self.cc_instance(
                            node_type.clone(),
                            vec![(VALUE, value.clone()), (NEXT, head)],
                        )?;
                        head = Value::Object(node);
                    }
                    self.cc_put(object, HEAD, head)?;
                    self.cc_put(object, COUNT, Value::I32(count))?;
                    Ok(None)
                } else {
                    let amount = amount.min(self.cc_number(object, COUNT)?);
                    let mut head = self.cc_link(object, HEAD)?;
                    let mut values = Vec::new();
                    values
                        .try_reserve_exact(amount as usize)
                        .map_err(|_| managed("System.OutOfMemoryException", "pop range"))?;
                    for _ in 0..amount {
                        let node = head.ok_or_else(|| invalid("stack count mismatch"))?;
                        values.push(self.cc_get(node, VALUE)?);
                        head = self.cc_link(node, NEXT)?;
                    }
                    self.cc_put(object, HEAD, head.map(Value::Object).unwrap_or(Value::Null))?;
                    self.cc_put(
                        object,
                        COUNT,
                        Value::I32(self.cc_number(object, COUNT)? - amount),
                    )?;
                    for (offset, value) in values.into_iter().enumerate() {
                        if !self.value_fits(&value, &target_type)? {
                            return Err(managed(
                                "System.ArrayTypeMismatchException",
                                "pop range array element",
                            )
                            .into());
                        }
                        self.cc_array_set(args[1].as_object()?, start as usize + offset, value)?;
                    }
                    Ok(Some(Value::I32(amount)))
                }
            }
            _ => Err(unsupported(e)),
        }
    }
}
