use super::*;

fn search(
    vm: &mut Runtime,
    values: &[Value],
    item: &Value,
    ty: &TypeHandle,
    comparer: &Value,
    start: usize,
    count: usize,
    reverse: bool,
) -> VmResult<Option<usize>> {
    for offset in 0..count {
        charge(vm, 1)?;
        let index = if reverse {
            start - offset
        } else {
            start + offset
        };
        if vm.linq_equal(ty, &values[index], item, comparer)? {
            return Ok(Some(index));
        }
    }
    Ok(None)
}
fn input(
    vm: &mut Runtime,
    value: &Value,
    parameter: &TypeHandle,
    item: &TypeHandle,
) -> VmResult<Vec<Value>> {
    source_values(vm, value.clone(), parameter, item)
}
fn publish(
    vm: &mut Runtime,
    this: &Value,
    ty: &TypeHandle,
    kind: Family,
    builder: bool,
    values: Vec<Value>,
    changed: bool,
) -> VmResult<Option<Value>> {
    if builder {
        if changed {
            builder_commit(vm, this, ty, kind, values)?;
        }
        Ok(None)
    } else {
        result_collection(vm, this, ty, kind, values, changed).map(Some)
    }
}
fn sort(
    vm: &mut Runtime,
    values: &mut [Value],
    item: &TypeHandle,
    comparer: &Value,
    comparison: bool,
) -> VmResult<()> {
    // Stable insertion keeps callback exceptions inside managed execution and
    // never commits a partially reordered immutable version.
    for index in 1..values.len() {
        let mut at = index;
        while at > 0 {
            charge(vm, 1)?;
            let order = if comparison {
                vm.linq_delegate(
                    comparer.clone(),
                    &[values[at - 1].clone(), values[at].clone()],
                )?
                .as_i32()?
            } else {
                vm.linq_compare(item, &values[at - 1], &values[at], comparer)?
            };
            if order <= 0 {
                break;
            }
            values.swap(at - 1, at);
            at -= 1;
        }
    }
    Ok(())
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
    ty: &TypeHandle,
    kind: Family,
    builder: bool,
) -> VmResult<Option<Value>> {
    let this = &args[0];
    let item = ty.generic_args[0].clone();
    let own = own_type(vm, ty, kind);
    let void = TypeHandle::builtin(1);
    let boolty = TypeHandle::builtin(2);
    let int = TypeHandle::builtin(8);
    let object = TypeHandle::builtin(28);
    let array = vector(vm, &item)?;
    let byref = reference(vm, &item)?;
    let equality = comparer_type(vm, &item, false);
    let comparer = comparer_type(vm, &item, true);
    let predicate = generic(vm, "System.Predicate`1", std::slice::from_ref(&item));
    let action = generic(vm, "System.Action`1", std::slice::from_ref(&item));
    let comparison = generic(vm, "System.Comparison`1", std::slice::from_ref(&item));
    let declared = vm.base_type_name(&e.owner)?;
    let mutation_result = if builder {
        *r == void
    } else {
        *r == if declared.starts_with("System.Collections.Immutable.IImmutable") {
            e.owner.clone()
        } else {
            own.clone()
        }
    };
    let ng = declared == "System.Collections.IList";
    let mutable_interface = declared == "System.Collections.Generic.IList`1"
        || declared == "System.Collections.Generic.ICollection`1"
        || ng;
    if !builder
        && mutable_interface
        && matches!(
            e.name.as_str(),
            "Add" | "Insert" | "Remove" | "RemoveAt" | "set_Item"
        )
    {
        let scalar = if ng { object.clone() } else { item.clone() };
        let valid = match e.name.as_str() {
            "Add" => p == [scalar] && *r == if ng { int.clone() } else { void.clone() },
            "Remove" => p == [scalar] && *r == if ng { void.clone() } else { boolty.clone() },
            "RemoveAt" => p == [int.clone()] && *r == void,
            _ => p == [int.clone(), scalar] && *r == void,
        };
        require(valid, e)?;
        return Err(readonly());
    }
    if kind == Family::Array && !builder {
        if matches!(
            declared.as_str(),
            "System.Collections.IStructuralComparable" | "System.Collections.IStructuralEquatable"
        ) {
            return structural(vm, e, args, p, r);
        }
        match e.name.as_str() {
            "Equals" => {
                require(
                    (p == [own.clone()] || p == [object.clone()]) && *r == boolty,
                    e,
                )?;
                let value = vm.deref(&args[1])?;
                let candidate = if let Value::Object(object) = value {
                    match vm.heap.get(object)? {
                        ObjectData::Boxed { value, .. } => value.clone(),
                        _ => Value::Null,
                    }
                } else {
                    value
                };
                let valid = vm.value_type(&candidate).ok().is_some_and(|ty| {
                    if p == [object.clone()] {
                        kind_name(vm, &ty, Family::Array.name())
                    } else {
                        ty == own
                    }
                });
                return Ok(boolean(
                    valid && get(vm, this, DATA)? == get(vm, &candidate, DATA)?,
                ));
            }
            "GetHashCode" => {
                require(p.is_empty() && *r == int, e)?;
                let data = get(vm, this, DATA)?;
                return Ok(Some(Value::I32(if matches!(data, Value::Null) {
                    0
                } else {
                    vm.modern_hash(&data, &object)?
                })));
            }
            "AsMemory" => {
                let memory = generic(vm, "System.ReadOnlyMemory`1", std::slice::from_ref(&item));
                require(p.is_empty() && *r == memory, e)?;
                let data = get(vm, this, DATA)?;
                return vm
                    .memory_from_array(r, data, 0, None)
                    .map(Some)
                    .map_err(Into::into);
            }
            "AsSpan" => {
                let span = generic(vm, "System.ReadOnlySpan`1", std::slice::from_ref(&item));
                let range_type = vm.builtin_type("System.Range");
                require(
                    *r == span
                        && (p.is_empty()
                            || p == [int.clone(), int.clone()]
                            || p == [range_type.clone()]),
                    e,
                )?;
                let data = get(vm, this, DATA)?;
                let (start, count) = if p == [range_type] {
                    let len = if matches!(data, Value::Null) {
                        0
                    } else {
                        array_values(vm, data.as_object()?)?.len() as i32
                    };
                    let (start, end) = vm.range_encoded(&args[1])?;
                    let start = if start < 0 { len + start + 1 } else { start };
                    let end = if end < 0 { len + end + 1 } else { end };
                    if start < 0 || end < start || end > len {
                        return Err(parameter(
                            vm,
                            "System.ArgumentOutOfRangeException",
                            "length",
                        ));
                    }
                    (start, Some(end - start))
                } else {
                    (
                        if p.is_empty() { 0 } else { args[1].as_i32()? },
                        if p.is_empty() {
                            None
                        } else {
                            Some(args[2].as_i32()?)
                        },
                    )
                };
                return vm
                    .span_from_array(r, data, start, count)
                    .map(Some)
                    .map_err(Into::into);
            }
            "OfType" => {
                require(
                    p.is_empty()
                        && e.method_args.len() == 1
                        && named(
                            vm,
                            r,
                            "System.Collections.Generic.IEnumerable`1",
                            &e.method_args,
                        ),
                    e,
                )?;
                let output = e.method_args[0].clone();
                let data = snapshot(vm, this)?;
                let mut values = Vec::new();
                for value in data.values {
                    if matches!(value, Value::Null) {
                        continue;
                    }
                    let boxed = vm.box_for_type(value, &item)?;
                    vm.transient_roots.push(boxed.clone());
                    let actual = vm.value_type(&boxed)?;
                    if vm.type_assignable(&actual, &output)?
                        || vm.nullable_inner(&output)?.as_ref() == Some(&actual)
                    {
                        let converted = vm.unbox_for_type(boxed, &output)?;
                        vm.transient_roots.push(converted.clone());
                        values.push(converted);
                    }
                }
                return Ok(Some(Value::Object(vm.make_array(output, values)?)));
            }
            "CastArray" | "As" => {
                require(
                    p.is_empty()
                        && e.method_args.len() == 1
                        && named(vm, r, Family::Array.name(), &e.method_args),
                    e,
                )?;
                let data = get(vm, this, DATA)?;
                if matches!(data, Value::Null) {
                    return default_value(vm, r)?
                        .ok_or_else(|| unsupported(e))
                        .map(Some);
                }
                let desired = vector(vm, &e.method_args[0])?;
                let actual = vm.value_type(&data)?;
                if !vm.type_assignable(&actual, &desired)? {
                    if e.name == "As" {
                        return default_value(vm, r)?
                            .ok_or_else(|| unsupported(e))
                            .map(Some);
                    }
                    return Err(managed(
                        "System.InvalidCastException",
                        "immutable array element type",
                    )
                    .into());
                }
                return make_with_data(
                    vm,
                    r.clone(),
                    kind,
                    data.as_object()?,
                    Value::Null,
                    Value::Null,
                )
                .map(Some);
            }
            _ => {}
        }
    }
    if kind == Family::Array
        && declared.starts_with("System.Collections.")
        && declared != kind.name()
        && matches!(get(vm, this, DATA)?, Value::Null)
    {
        return Err(managed(
            "System.InvalidOperationException",
            "uninitialized immutable array",
        )
        .into());
    }
    let state = snapshot(vm, this)?;
    let mut values = state.values.clone();
    let version = expected_version(vm, this)?;
    let len = values.len();
    match e.name.as_str() {
        "get_Item" | "ItemRef" => {
            require(
                p == [int.clone()]
                    && *r
                        == if e.name == "ItemRef" {
                            byref
                        } else if ng {
                            object.clone()
                        } else {
                            item.clone()
                        },
                e,
            )?;
            let index = args[1].as_i32()?;
            if index < 0 || index as usize >= len {
                return Err(if kind == Family::Array {
                    managed("System.IndexOutOfRangeException", "array index").into()
                } else {
                    parameter(vm, "System.ArgumentOutOfRangeException", "index")
                });
            }
            let value = values[index as usize].clone();
            if e.name == "ItemRef" {
                let data = if builder && kind == Family::Array {
                    array_builder::ensure(vm, this, ty)?
                } else {
                    state.data
                };
                Ok(Some(Value::ByRef(ManagedByRef::ArrayElement {
                    array: data,
                    index: index as usize,
                })))
            } else if ng {
                vm.box_for_type(value, &item).map(Some).map_err(Into::into)
            } else {
                Ok(Some(value))
            }
        }
        "set_Item" | "SetItem" => {
            require(
                p == [int.clone(), if ng { object.clone() } else { item.clone() }]
                    && (mutation_result || builder && *r == void),
                e,
            )?;
            let index = args[1].as_i32()?;
            if builder && kind == Family::Array && (index < 0 || index as usize >= len) {
                return Err(
                    managed("System.IndexOutOfRangeException", "array builder index").into(),
                );
            }
            let index = bounds(vm, index, len, false, "index")?;
            let value = if ng {
                vm.unbox_for_type(args[2].clone(), &item)?
            } else {
                args[2].clone()
            };
            values[index] = value;
            publish(vm, this, ty, kind, builder, values, true)
        }
        "get_Capacity" => {
            require(
                builder && kind == Family::Array && p.is_empty() && *r == int,
                e,
            )?;
            Ok(Some(Value::I32(number(vm, this, CAPACITY, len as i32)?)))
        }
        "set_Capacity" => {
            require(
                builder && kind == Family::Array && p == [int.clone()] && *r == void,
                e,
            )?;
            let capacity = args[1].as_i32()?;
            if capacity < 0 || (capacity as usize) < len {
                return Err(parameter(vm, "System.ArgumentException", "value"));
            }
            array_builder::set_capacity(vm, this, ty, capacity)?;
            Ok(None)
        }
        "set_Count" => {
            require(
                builder && kind == Family::Array && p == [int.clone()] && *r == void,
                e,
            )?;
            let count = args[1].as_i32()?;
            if count < 0 {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "value"));
            }
            charge(vm, count as usize)?;
            let storage = array_builder::ensure(vm, this, ty)?;
            let stored = array_values(vm, storage)?;
            values = stored[..(count as usize).min(stored.len())].to_vec();
            values
                .try_reserve((count as usize).saturating_sub(values.len()))
                .map_err(|_| Error::ResourceLimit("immutable builder allocation".into()))?;
            values.resize(count as usize, vm.default_value(&item)?);
            publish(vm, this, ty, kind, builder, values, true)
        }
        "ToArray" => {
            require(
                builder && kind == Family::Array && p.is_empty() && *r == array,
                e,
            )?;
            if values.is_empty() {
                let empty = empty(vm, &own, kind)?;
                return get(vm, &empty, DATA).map(Some).map_err(Into::into);
            }
            Ok(Some(Value::Object(vm.make_array(item, values)?)))
        }
        "Peek" | "PeekRef" => {
            require(
                matches!(kind, Family::Queue | Family::Stack)
                    && p.is_empty()
                    && *r
                        == if e.name == "PeekRef" {
                            byref
                        } else {
                            item.clone()
                        },
                e,
            )?;
            if len == 0 {
                return Err(
                    managed("System.InvalidOperationException", "collection is empty").into(),
                );
            }
            if e.name == "PeekRef" {
                Ok(Some(Value::ByRef(ManagedByRef::ArrayElement {
                    array: state.data,
                    index: 0,
                })))
            } else {
                Ok(Some(values[0].clone()))
            }
        }
        "Dequeue" | "Pop" => {
            require(
                (kind == Family::Queue && e.name == "Dequeue"
                    || kind == Family::Stack && e.name == "Pop")
                    && (p.is_empty() || p == [byref])
                    && mutation_result,
                e,
            )?;
            if len == 0 {
                return Err(
                    managed("System.InvalidOperationException", "collection is empty").into(),
                );
            }
            let item = values.remove(0);
            if !p.is_empty() {
                let Value::ByRef(address) = &args[1] else {
                    return Err(invalid("dequeue output is not byref").into());
                };
                vm.write_byref(address, item)?;
            }
            publish(vm, this, ty, kind, false, values, true)
        }
        "Enqueue" | "Push" | "Add" => {
            require(
                p == [if ng { object.clone() } else { item.clone() }]
                    && (mutation_result || ng && builder && *r == int),
                e,
            )?;
            let value = if ng {
                vm.unbox_for_type(args[1].clone(), &item)?
            } else {
                args[1].clone()
            };
            if kind == Family::Stack {
                values.insert(0, value);
            } else {
                values.push(value);
            }
            let result = publish(vm, this, ty, kind, builder, values, true)?;
            if ng && builder {
                Ok(Some(Value::I32(len as i32)))
            } else {
                Ok(result)
            }
        }
        "Insert" => {
            require(
                p == [int.clone(), if ng { object.clone() } else { item.clone() }]
                    && mutation_result,
                e,
            )?;
            let index = bounds(vm, args[1].as_i32()?, len, true, "index")?;
            let value = if ng {
                vm.unbox_for_type(args[2].clone(), &item)?
            } else {
                args[2].clone()
            };
            values.insert(index, value);
            publish(vm, this, ty, kind, builder, values, true)
        }
        "AddRange" | "InsertRange" => {
            let insert = e.name == "InsertRange";
            let off = usize::from(insert);
            require(
                p.len() >= off + 1
                    && p.len() <= off + 2
                    && mutation_result
                    && (!insert || p[0] == int),
                e,
            )?;
            let index = if insert {
                bounds(vm, args[1].as_i32()?, len, true, "index")?
            } else {
                len
            };
            let source_ty = &p[off];
            if builder
                && kind == Family::Array
                && !insert
                && named(
                    vm,
                    source_ty,
                    "System.Collections.Generic.IEnumerable`1",
                    std::slice::from_ref(&item),
                )
            {
                require(p.len() == 1, e)?;
                array_builder::add_enumerable(vm, this, ty, args[1].clone())?;
                return Ok(None);
            }
            let mut extra = input(
                vm,
                &args[off + 1],
                source_ty,
                &source_ty
                    .generic_args
                    .first()
                    .filter(|_| kind_name(vm, source_ty, Family::Array.name()))
                    .cloned()
                    .unwrap_or_else(|| item.clone()),
            )?;
            if p.len() == off + 2 {
                require(p[off + 1] == int, e)?;
                let count = bounds(vm, args[off + 2].as_i32()?, extra.len(), true, "length")?;
                extra.truncate(count);
            }
            if builder {
                check_version(vm, this, version)?;
            }
            let changed = !extra.is_empty();
            values.splice(index..index, extra);
            publish(vm, this, ty, kind, builder, values, changed)
        }
        "Contains" | "IndexOf" | "LastIndexOf" => {
            let contains = e.name == "Contains";
            let reverse = e.name == "LastIndexOf";
            require(
                !p.is_empty()
                    && p[0] == if ng { object.clone() } else { item.clone() }
                    && *r == if contains { boolty } else { int.clone() },
                e,
            )?;
            let value = if ng {
                match vm.unbox_for_type(args[1].clone(), &item) {
                    Ok(v) => v,
                    Err(_) => return Ok(Some(Value::I32(if contains { 0 } else { -1 }))),
                }
            } else {
                args[1].clone()
            };
            let mut start = if reverse { len as i32 - 1 } else { 0 };
            let mut count = if reverse { start + 1 } else { len as i32 };
            let mut cmp = Value::Null;
            let mut integers = 0;
            for (index, parameter_ty) in p.iter().enumerate().skip(1) {
                if *parameter_ty == int {
                    integers += 1;
                    if integers == 1 {
                        start = args[index + 1].as_i32()?;
                        count = if reverse {
                            start + 1
                        } else {
                            len as i32 - start
                        };
                    } else if integers == 2 {
                        count = args[index + 1].as_i32()?;
                    } else {
                        return Err(unsupported(e));
                    }
                } else if *parameter_ty == equality && index + 1 == p.len() {
                    cmp = args[index + 1].clone();
                } else {
                    return Err(unsupported(e));
                }
            }
            if count < 0 {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
            }
            if reverse {
                if len == 0 && start == -1 && count == 0 {
                    return Ok(Some(Value::I32(-1)));
                }
                bounds(vm, start, len, false, "startIndex")?;
                if count > start + 1 {
                    return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
                }
            } else {
                range(vm, start, count, len)?;
            }
            let found = search(
                vm,
                &values,
                &value,
                &item,
                &cmp,
                start as usize,
                count as usize,
                reverse,
            )?;
            if builder {
                check_version(vm, this, version)?;
            }
            Ok(Some(Value::I32(if contains {
                i32::from(found.is_some())
            } else {
                found.map(|x| x as i32).unwrap_or(-1)
            })))
        }
        "RemoveAt" => {
            require(p == [int.clone()] && mutation_result, e)?;
            let index = bounds(
                vm,
                args[1].as_i32()?,
                len,
                false,
                if kind == Family::Array && args[1].as_i32()? >= 0 {
                    "length"
                } else {
                    "index"
                },
            )?;
            values.remove(index);
            publish(vm, this, ty, kind, builder, values, true)
        }
        "Remove" | "Replace" => {
            let replace = e.name == "Replace";
            let count = if replace { 2 } else { 1 };
            require(
                p.len() >= count
                    && p.len() <= count + 1
                    && p[..count]
                        .iter()
                        .all(|x| *x == if ng { object.clone() } else { item.clone() })
                    && (p.len() == count || p[count] == equality)
                    && (mutation_result || !replace && builder && *r == boolty),
                e,
            )?;
            let target = if ng {
                match vm.unbox_for_type(args[1].clone(), &item) {
                    Ok(v) => v,
                    Err(_) => return Ok(None),
                }
            } else {
                args[1].clone()
            };
            let cmp = if p.len() > count {
                args[count + 1].clone()
            } else {
                Value::Null
            };
            let found = search(vm, &values, &target, &item, &cmp, 0, len, false)?;
            if builder {
                check_version(vm, this, version)?;
            }
            if let Some(index) = found {
                if replace {
                    values[index] = args[2].clone();
                } else {
                    values.remove(index);
                }
            } else if replace {
                return Err(parameter(vm, "System.ArgumentException", "oldValue"));
            }
            let result = publish(vm, this, ty, kind, builder, values, found.is_some())?;
            if !replace && builder && *r == boolty {
                Ok(boolean(found.is_some()))
            } else {
                Ok(result)
            }
        }
        "RemoveRange" => {
            require(mutation_result, e)?;
            if p == [int.clone(), int.clone()] {
                let (index, count) = range(vm, args[1].as_i32()?, args[2].as_i32()?, len)?;
                values.drain(index..index + count);
            } else {
                require(p.len() == 1 || p.len() == 2 && p[1] == equality, e)?;
                let extra = input(vm, &args[1], &p[0], &item)?;
                let cmp = args.get(2).cloned().unwrap_or(Value::Null);
                for target in extra {
                    if let Some(index) =
                        search(vm, &values, &target, &item, &cmp, 0, values.len(), false)?
                    {
                        values.remove(index);
                    }
                }
                if builder {
                    check_version(vm, this, version)?;
                }
            }
            let changed = values.len() != len;
            publish(vm, this, ty, kind, builder, values, changed)
        }
        "RemoveAll" | "FindAll" | "Exists" | "TrueForAll" | "Find" | "FindLast" | "ForEach" => {
            let name = e.name.as_str();
            require(p == [if name == "ForEach" { action } else { predicate }], e)?;
            null_item(
                vm,
                &args[1],
                if name == "ForEach" { "action" } else { "match" },
            )?;
            if name == "ForEach" {
                require(*r == void, e)?;
                for value in &values {
                    charge(vm, 1)?;
                    action_delegate(vm, args[1].clone(), value.clone())?;
                    if builder {
                        check_version(vm, this, version)?;
                    }
                }
                return Ok(None);
            }
            let mut found = Vec::new();
            let mut selected = None;
            let mut keep = Vec::new();
            let reverse = name == "FindLast";
            for offset in 0..len {
                charge(vm, 1)?;
                let index = if reverse { len - 1 - offset } else { offset };
                let value = &values[index];
                let yes = vm
                    .linq_delegate(args[1].clone(), std::slice::from_ref(value))?
                    .as_i32()?
                    != 0;
                if builder {
                    check_version(vm, this, version)?;
                }
                if yes {
                    found.push(value.clone());
                    if selected.is_none() {
                        selected = Some(value.clone());
                    }
                } else {
                    keep.push(value.clone());
                }
                if yes && matches!(name, "Exists" | "Find" | "FindLast")
                    || !yes && name == "TrueForAll"
                {
                    break;
                }
            }
            match name {
                "Exists" => {
                    require(*r == boolty, e)?;
                    Ok(boolean(selected.is_some()))
                }
                "TrueForAll" => {
                    require(*r == boolty, e)?;
                    Ok(boolean(keep.is_empty()))
                }
                "Find" | "FindLast" => {
                    require(*r == item, e)?;
                    Ok(Some(selected.unwrap_or(vm.default_value(&item)?)))
                }
                "FindAll" => {
                    require(*r == own, e)?;
                    make(vm, own, kind, found, Value::Null, Value::Null).map(Some)
                }
                _ => {
                    require(
                        mutation_result || builder && kind == Family::List && *r == int,
                        e,
                    )?;
                    let count = len - keep.len();
                    let result = publish(vm, this, ty, kind, builder, keep, count != 0)?;
                    if builder && *r == int {
                        Ok(Some(Value::I32(count as i32)))
                    } else {
                        Ok(result)
                    }
                }
            }
        }
        "FindIndex" | "FindLastIndex" => {
            require(
                *r == int
                    && p.len() >= 1
                    && p.len() <= 3
                    && p.last() == Some(&predicate)
                    && p[..p.len() - 1].iter().all(|x| *x == int),
                e,
            )?;
            let reverse = e.name == "FindLastIndex";
            let delegate = args.last().unwrap();
            null_item(vm, delegate, "match")?;
            let start = if p.len() > 1 {
                args[1].as_i32()?
            } else if reverse {
                len as i32 - 1
            } else {
                0
            };
            let count = if p.len() > 2 {
                args[2].as_i32()?
            } else if reverse {
                start + 1
            } else {
                len as i32 - start
            };
            if reverse {
                if len == 0 && start == -1 && count == 0 {
                    return Ok(Some(Value::I32(-1)));
                }
                bounds(vm, start, len, false, "startIndex")?;
                if count < 0 || count > start + 1 {
                    return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
                }
            } else {
                range(vm, start, count, len)?;
            }
            for offset in 0..count {
                charge(vm, 1)?;
                let index = if reverse {
                    start - offset
                } else {
                    start + offset
                };
                let yes = vm
                    .linq_delegate(delegate.clone(), &[values[index as usize].clone()])?
                    .as_i32()?
                    != 0;
                if builder {
                    check_version(vm, this, version)?;
                }
                if yes {
                    return Ok(Some(Value::I32(index)));
                }
            }
            Ok(Some(Value::I32(-1)))
        }
        "GetRange" | "Slice" => {
            require(p == [int.clone(), int.clone()] && *r == own, e)?;
            let (index, count) = range(vm, args[1].as_i32()?, args[2].as_i32()?, len)?;
            make(
                vm,
                own,
                kind,
                values[index..index + count].to_vec(),
                Value::Null,
                Value::Null,
            )
            .map(Some)
        }
        "Reverse" => {
            require(
                (p.is_empty() || p == [int.clone(), int.clone()]) && mutation_result,
                e,
            )?;
            let (start, count) = if p.is_empty() {
                (0, len)
            } else {
                range(vm, args[1].as_i32()?, args[2].as_i32()?, len)?
            };
            values[start..start + count].reverse();
            publish(vm, this, ty, kind, builder, values, count > 1)
        }
        "Sort" => {
            require(mutation_result, e)?;
            let (start, count, cmp, comparison) = if p.is_empty() {
                (0, len, Value::Null, false)
            } else if p == [comparer.clone()] || p == [comparison.clone()] {
                let is_comparison = p[0] == comparison;
                if is_comparison {
                    null_item(vm, &args[1], "comparison")?;
                }
                (0, len, args[1].clone(), is_comparison)
            } else if p == [int.clone(), int.clone(), comparer.clone()] {
                let index = args[1].as_i32()?;
                let count = args[2].as_i32()?;
                let (start, count) = if builder && kind == Family::Array {
                    if index < 0 {
                        return Err(parameter(vm, "System.ArgumentOutOfRangeException", "index"));
                    }
                    if count < 0 || index as u64 + count as u64 > len as u64 {
                        return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
                    }
                    (index as usize, count as usize)
                } else {
                    range(vm, index, count, len)?
                };
                (start, count, args[3].clone(), false)
            } else {
                return Err(unsupported(e));
            };
            if builder && kind == Family::Array {
                let storage = array_builder::ensure(vm, this, ty)?;
                vm.array_sort_in_place(storage, item, start, count, cmp, comparison)?;
                return Ok(None);
            }
            if kind == Family::List {
                let captured_root = tree::root(vm, this)?;
                vm.transient_roots.push(captured_root.clone());
                let data = vm.make_array(item.clone(), values)?;
                let _keep = vm.heap.root(data)?;
                vm.array_sort_in_place(data, item, start, count, cmp, comparison)?;
                let mut values = array_values(vm, data)?;
                let length = tree::size(vm, &captured_root)? as usize;
                if length > values.len() {
                    return Err(parameter(vm, "System.ArgumentOutOfRangeException", "index"));
                }
                values.truncate(length);
                return publish(vm, this, ty, kind, builder, values, true);
            }
            let sorted = vm.with_exception_boundary(|vm| {
                sort(
                    vm,
                    &mut values[start..start + count],
                    &item,
                    &cmp,
                    comparison,
                )
            });
            wrap_comparison(vm, sorted, true)?;
            if builder {
                check_version(vm, this, version)?;
            }
            publish(vm, this, ty, kind, builder, values, count > 1)
        }
        "BinarySearch" => {
            require(*r == int, e)?;
            let (start, count, target, cmp) = if p == [item.clone()] {
                (0, len, &args[1], Value::Null)
            } else if p == [item.clone(), comparer.clone()] {
                (0, len, &args[1], args[2].clone())
            } else if p == [int.clone(), int.clone(), item.clone(), comparer]
                || p == [int.clone(), int.clone(), item.clone()]
            {
                let (start, count) = range(vm, args[1].as_i32()?, args[2].as_i32()?, len)?;
                (
                    start,
                    count,
                    &args[3],
                    args.get(4).cloned().unwrap_or(Value::Null),
                )
            } else {
                return Err(unsupported(e));
            };
            let mut low = start;
            let mut high = start + count;
            while low < high {
                charge(vm, 1)?;
                let middle = low + (high - low) / 2;
                let order = vm.linq_compare(&item, &values[middle], target, &cmp)?;
                if builder {
                    check_version(vm, this, version)?;
                }
                if order == 0 {
                    return Ok(Some(Value::I32(middle as i32)));
                }
                if order < 0 {
                    low = middle + 1
                } else {
                    high = middle
                }
            }
            Ok(Some(Value::I32(!(low as i32))))
        }
        "ConvertAll" => {
            require(
                e.method_args.len() == 1
                    && p.len() == 1
                    && named(
                        vm,
                        &p[0],
                        "System.Func`2",
                        &[item, e.method_args[0].clone()],
                    )
                    && named(vm, r, Family::List.name(), &e.method_args),
                e,
            )?;
            null_item(vm, &args[1], "converter")?;
            let mut result = Vec::new();
            for value in values {
                charge(vm, 1)?;
                let converted = vm.linq_delegate(args[1].clone(), &[value])?;
                vm.transient_roots.push(converted.clone());
                result.push(converted);
                if builder {
                    check_version(vm, this, version)?;
                }
            }
            make(
                vm,
                r.clone(),
                Family::List,
                result,
                Value::Null,
                Value::Null,
            )
            .map(Some)
        }
        _ => Err(unsupported(e)),
    }
}

fn wrap_comparison<T>(vm: &mut Runtime, result: VmResult<T>, sort: bool) -> VmResult<T> {
    match result {
        Ok(value) => Ok(value),
        Err(error) => match vm.normalize_trap(error) {
            Trap::Exception(inner) => {
                let _root = vm.heap.root(inner)?;
                if sort
                    && vm.base_type_name(&vm.object_type_data(vm.heap.get(inner)?))?
                        == "System.IndexOutOfRangeException"
                {
                    return Err(managed("System.ArgumentException", "inconsistent comparer").into());
                }
                let ty = vm.builtin_type("System.InvalidOperationException");
                Err(Trap::Exception(vm.heap.allocate(
                    ObjectData::Exception {
                        ty,
                        message: "Failed to compare two elements in the array.".into(),
                        inner: Some(inner),
                        stack_trace: vec![],
                    },
                )?))
            }
            error => Err(error),
        },
    }
}

pub(super) fn action_delegate(vm: &mut Runtime, delegate: Value, value: Value) -> VmResult<()> {
    let owner = vm.value_type(&delegate)?;
    let call = ExternalMethod {
        owner,
        name: "Invoke".into(),
        assembly: usize::MAX,
        method_args: vec![],
        method_token: None,
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            generic_arity: 0,
            params: vec![TypeSig::Var(0)],
            return_type: TypeSig::Void,
            calling_convention: 0,
            sentinel: None,
        },
    };
    vm.delegate_call(&call, &[delegate, value])?;
    Ok(())
}

fn structural(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
) -> VmResult<Option<Value>> {
    let data = get(vm, &args[0], DATA)?;
    let object = TypeHandle::builtin(28);
    let equality = vm.builtin_type("System.Collections.IEqualityComparer");
    let comparison = vm.builtin_type("System.Collections.IComparer");
    if e.name == "GetHashCode" {
        require(p == [equality] && *r == TypeHandle::builtin(8), e)?;
        if matches!(data, Value::Null) {
            return Ok(Some(Value::I32(0)));
        }
        return vm.call_external(e, &[data, args[1].clone()]);
    }
    let compare = e.name == "CompareTo";
    require(
        (compare || e.name == "Equals")
            && p == [object, if compare { comparison } else { equality }]
            && *r == TypeHandle::builtin(if compare { 8 } else { 2 }),
        e,
    )?;
    let other = vm.deref(&args[1])?;
    let other_type = vm.value_type(&other).ok();
    let immutable = other_type
        .as_ref()
        .is_some_and(|ty| kind_name(vm, ty, Family::Array.name()));
    let other = if immutable {
        get(vm, &other, DATA)?
    } else if let Value::Object(object) = other {
        if matches!(vm.heap.get(object)?, ObjectData::Array { .. }) {
            Value::Object(object)
        } else {
            Value::Null
        }
    } else {
        Value::Null
    };
    if immutable && matches!(data, Value::Null) && matches!(other, Value::Null) {
        return Ok(Some(Value::I32(if compare { 0 } else { 1 })));
    }
    if compare && (matches!(data, Value::Null) || matches!(other, Value::Null)) {
        return Err(parameter(vm, "System.ArgumentException", "other"));
    }
    if immutable && matches!(data, Value::Null) {
        return Ok(boolean(false));
    }
    if matches!(data, Value::Null) {
        return Err(managed(
            "System.NullReferenceException",
            "uninitialized immutable array",
        )
        .into());
    }
    vm.call_external(e, &[data, other, args[2].clone()])
}
