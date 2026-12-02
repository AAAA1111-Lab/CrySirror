use super::*;

struct Table {
    items: Vec<Value>,
    hashes: Vec<i32>,
    key_comparer: Value,
    value_comparer: Value,
}
impl Table {
    fn empty(key: Value, value: Value) -> Self {
        Self {
            items: vec![],
            hashes: vec![],
            key_comparer: key,
            value_comparer: value,
        }
    }
}
fn key(vm: &Runtime, value: &Value, ty: &TypeHandle, kind: Family) -> Result<Value> {
    if kind.dictionary() {
        let _ = ty;
        let record = vm.deref(value)?;
        let Value::Struct(record) = record else {
            return Err(invalid("immutable dictionary entry is not a value"));
        };
        vm.ordered_pair_parts(value, &record.ty).map(|p| p.0)
    } else {
        Ok(value.clone())
    }
}
fn parts(vm: &mut Runtime, value: &Value, ty: &TypeHandle) -> Result<(Value, Value)> {
    let pair = generic(vm, PAIR, &ty.generic_args);
    vm.ordered_pair_parts(value, &pair)
}
fn hash(
    vm: &mut Runtime,
    ty: &TypeHandle,
    kind: Family,
    value: &Value,
    comparer: &Value,
) -> VmResult<i32> {
    if kind.dictionary() {
        null_item(vm, value, "key")?;
    }
    if kind.sorted() {
        Ok(0)
    } else {
        vm.linq_hash(&ty.generic_args[0], value, comparer)
    }
}
fn locate(
    vm: &mut Runtime,
    table: &Table,
    ty: &TypeHandle,
    kind: Family,
    wanted: &Value,
    hashed: i32,
) -> VmResult<std::result::Result<usize, usize>> {
    if kind.sorted() {
        let mut low = 0;
        let mut high = table.items.len();
        while low < high {
            charge(vm, 1)?;
            let mid = low + (high - low) / 2;
            let stored = key(vm, &table.items[mid], ty, kind)?;
            let order =
                vm.linq_compare(&ty.generic_args[0], &stored, wanted, &table.key_comparer)?;
            if order == 0 {
                return Ok(Ok(mid));
            }
            if order < 0 {
                low = mid + 1
            } else {
                high = mid
            }
        }
        return Ok(Err(low));
    }
    for index in 0..table.items.len() {
        charge(vm, 1)?;
        if table.hashes[index] == hashed {
            let stored = key(vm, &table.items[index], ty, kind)?;
            if vm.linq_equal(&ty.generic_args[0], &stored, wanted, &table.key_comparer)? {
                return Ok(Ok(index));
            }
        }
    }
    let at = if kind.frozen() {
        table.items.len()
    } else {
        table
            .hashes
            .partition_point(|candidate| *candidate <= hashed)
    };
    Ok(Err(at))
}
fn find(
    vm: &mut Runtime,
    table: &Table,
    ty: &TypeHandle,
    kind: Family,
    wanted: &Value,
) -> VmResult<Option<usize>> {
    let hashed = hash(vm, ty, kind, wanted, &table.key_comparer)?;
    Ok(locate(vm, table, ty, kind, wanted, hashed)?.ok())
}
fn insert(
    vm: &mut Runtime,
    table: &mut Table,
    ty: &TypeHandle,
    kind: Family,
    item: Value,
    replace: bool,
) -> VmResult<bool> {
    let wanted = key(vm, &item, ty, kind)?;
    let hashed = hash(vm, ty, kind, &wanted, &table.key_comparer)?;
    match locate(vm, table, ty, kind, &wanted, hashed)? {
        Ok(index) => {
            if !kind.dictionary() {
                return Ok(false);
            }
            let (_, before) = parts(vm, &table.items[index], ty)?;
            let (_, after) = parts(vm, &item, ty)?;
            if vm.linq_equal(&ty.generic_args[1], &before, &after, &table.value_comparer)? {
                return Ok(false);
            }
            if !replace {
                return Err(error_format::duplicate_key(vm, wanted, &ty.generic_args[0]));
            }
            let (stored, _) = parts(vm, &table.items[index], ty)?;
            let pair = generic(vm, PAIR, &ty.generic_args);
            table.items[index] = vm.ordered_pair(&pair, stored, after);
            Ok(true)
        }
        Err(index) => {
            table
                .items
                .try_reserve(1)
                .map_err(|_| Error::ResourceLimit("immutable keyed storage allocation".into()))?;
            table
                .hashes
                .try_reserve(1)
                .map_err(|_| Error::ResourceLimit("immutable hash storage allocation".into()))?;
            table.items.insert(index, item);
            table.hashes.insert(index, hashed);
            Ok(true)
        }
    }
}
fn load(vm: &mut Runtime, receiver: &Value, ty: &TypeHandle, kind: Family) -> VmResult<Table> {
    let data = snapshot(vm, receiver)?;
    vm.transient_roots.push(Value::Object(data.data));
    vm.transient_roots.extend_from_slice(&data.values);
    let hashes = get(vm, receiver, HASHES)?;
    let hashes = if matches!(hashes, Value::Null) {
        vec![]
    } else {
        array_values(vm, hashes.as_object()?)?
            .iter()
            .map(Value::as_i32)
            .collect::<Result<Vec<_>>>()?
    };
    let mut table = Table {
        items: data.values,
        hashes,
        key_comparer: get(vm, receiver, KEY_COMPARER)?,
        value_comparer: get(vm, receiver, VALUE_COMPARER)?,
    };
    if table.hashes.len() != table.items.len() {
        for value in &table.items {
            let value = key(vm, value, ty, kind)?;
            table
                .hashes
                .push(hash(vm, ty, kind, &value, &table.key_comparer)?);
        }
    }
    Ok(table)
}
fn aux(
    vm: &mut Runtime,
    value: &Value,
    ty: &TypeHandle,
    kind: Family,
    table: &Table,
) -> VmResult<()> {
    if kind.tree() {
        return Ok(());
    }
    let hashes = vm.make_array(
        TypeHandle::builtin(8),
        table.hashes.iter().copied().map(Value::I32).collect(),
    )?;
    put(vm, value, HASHES, Value::Object(hashes))?;
    if kind.dictionary() {
        let mut values = Vec::new();
        let mut keys = Vec::new();
        for entry in &table.items {
            let (key, value) = parts(vm, entry, ty)?;
            values.push(value);
            if kind.frozen() {
                keys.push(key);
            }
        }
        let values = if kind.frozen() && values.is_empty() {
            vm.arr_empty(&ty.generic_args[1])?.as_object()?
        } else {
            vm.make_array(ty.generic_args[1].clone(), values)?
        };
        put(vm, value, VALUES, Value::Object(values))?;
        if kind.frozen() {
            let keys = if keys.is_empty() {
                vm.arr_empty(&ty.generic_args[0])?.as_object()?
            } else {
                vm.make_array(ty.generic_args[0].clone(), keys)?
            };
            put(vm, value, KEYS, Value::Object(keys))?;
        }
    }
    Ok(())
}
fn finish(vm: &mut Runtime, ty: TypeHandle, kind: Family, table: Table) -> VmResult<Value> {
    if table.items.is_empty()
        && matches!(table.key_comparer, Value::Null)
        && matches!(table.value_comparer, Value::Null)
        && !vm.base_type_name(&ty)?.ends_with("+Builder")
    {
        return empty(vm, &ty, kind);
    }
    let actual = if kind.frozen() {
        generic(
            vm,
            if kind.dictionary() {
                "System.Collections.Frozen.DefaultFrozenDictionary`2"
            } else {
                "System.Collections.Frozen.DefaultFrozenSet`1"
            },
            &ty.generic_args,
        )
    } else {
        ty.clone()
    };
    let result = make(
        vm,
        actual,
        kind,
        table.items.clone(),
        table.key_comparer.clone(),
        table.value_comparer.clone(),
    )?;
    vm.transient_roots.push(result.clone());
    aux(vm, &result, &ty, kind, &table)?;
    Ok(result)
}
pub(super) fn build(
    vm: &mut Runtime,
    ty: TypeHandle,
    kind: Family,
    items: Vec<Value>,
    key_comparer: Value,
    value_comparer: Value,
    replace: bool,
) -> VmResult<Value> {
    vm.transient_roots.extend_from_slice(&items);
    vm.transient_roots.push(key_comparer.clone());
    vm.transient_roots.push(value_comparer.clone());
    if kind == Family::SortedSet {
        return sorted_set::from_values(vm, ty, items, key_comparer);
    }
    if kind == Family::SortedDictionary {
        return sorted_dictionary::from_values(vm, ty, items, key_comparer, value_comparer, replace);
    }
    if hash_tree::hash_kind(kind) {
        let mut root = Value::Null;
        let mut count = 0;
        for item in items {
            let (next, delta, _) = hash_tree::add(
                vm,
                root,
                item,
                &ty,
                kind,
                &key_comparer,
                &value_comparer,
                replace,
            )?;
            root = next;
            count += delta;
        }
        tree::freeze(vm, &root)?;
        if count == 0
            && matches!(key_comparer, Value::Null)
            && matches!(value_comparer, Value::Null)
            && !vm.base_type_name(&ty)?.ends_with("+Builder")
        {
            return empty(vm, &ty, kind);
        }
        return tree::wrap(vm, ty, kind, root, count, key_comparer, value_comparer);
    }
    let mut table = Table::empty(key_comparer, value_comparer);
    for item in items {
        insert(vm, &mut table, &ty, kind, item, replace)?;
    }
    finish(vm, ty, kind, table)
}
pub(super) fn from_source(
    vm: &mut Runtime,
    ty: TypeHandle,
    kind: Family,
    source: Value,
    input_type: TypeHandle,
    key_comparer: Value,
    value_comparer: Value,
    selectors: Vec<(TypeHandle, Value)>,
) -> VmResult<Value> {
    if kind == Family::SortedSet {
        let initial = sorted_set::empty_with_comparer(vm, &ty, key_comparer)?;
        return sorted_set::union(vm, &initial, &ty, source);
    }
    if kind == Family::SortedDictionary {
        return sorted_dictionary::from_source(
            vm, ty, source, input_type, key_comparer, value_comparer, selectors,
        );
    }
    if hash_tree::hash_kind(kind) {
        let mut root = Value::Null;
        let mut count = 0;
        let pair = element(vm, &ty, kind);
        visit_source(vm, source, &input_type, |vm, value| {
            let entry = if selectors.is_empty() {
                value
            } else {
                let key = vm.linq_delegate(selectors[0].1.clone(), std::slice::from_ref(&value))?;
                vm.transient_roots.push(key.clone());
                let value = if selectors.len() == 2 {
                    vm.linq_delegate(selectors[1].1.clone(), &[value])?
                } else {
                    value
                };
                vm.ordered_pair(&pair, key, value)
            };
            vm.transient_roots.push(entry.clone());
            let (next, delta, _) = hash_tree::add(
                vm,
                root.clone(),
                entry,
                &ty,
                kind,
                &key_comparer,
                &value_comparer,
                false,
            )?;
            root = next;
            count += delta;
            Ok(true)
        })?;
        tree::freeze(vm, &root)?;
        if count == 0
            && matches!(key_comparer, Value::Null)
            && matches!(value_comparer, Value::Null)
        {
            return empty(vm, &ty, kind);
        }
        return tree::wrap(vm, ty, kind, root, count, key_comparer, value_comparer);
    }
    let mut table = Table::empty(key_comparer, value_comparer);
    let pair = element(vm, &ty, kind);
    visit_source(vm, source, &input_type, |vm, value| {
        let item = if selectors.is_empty() {
            value
        } else {
            let key = vm.linq_delegate(selectors[0].1.clone(), std::slice::from_ref(&value))?;
            vm.transient_roots.push(key.clone());
            let value = if selectors.len() == 2 {
                vm.linq_delegate(selectors[1].1.clone(), &[value])?
            } else {
                value
            };
            let value = vm.ordered_pair(&pair, key, value);
            vm.transient_roots.push(value.clone());
            value
        };
        insert(vm, &mut table, &ty, kind, item, kind.frozen())?;
        Ok(true)
    })?;
    finish(vm, ty, kind, table)
}
fn publish(
    vm: &mut Runtime,
    this: &Value,
    ty: &TypeHandle,
    kind: Family,
    builder: bool,
    table: Table,
    changed: bool,
) -> VmResult<Option<Value>> {
    if builder {
        if changed {
            builder_commit(vm, this, ty, kind, table.items.clone())?;
            put(vm, this, KEY_COMPARER, table.key_comparer.clone())?;
            put(vm, this, VALUE_COMPARER, table.value_comparer.clone())?;
            aux(vm, this, ty, kind, &table)?;
        } else {
            let version = expected_version(vm, this)?.wrapping_add(1);
            put(vm, this, VERSION, Value::I32(version))?;
        }
        Ok(None)
    } else if changed {
        let own = own_type(vm, ty, kind);
        finish(vm, own, kind, table).map(Some)
    } else {
        vm.deref(this).map(Some).map_err(Into::into)
    }
}
fn key_input(
    vm: &mut Runtime,
    value: &Value,
    ty: &TypeHandle,
    nongeneric: bool,
) -> VmResult<Option<Value>> {
    null_item(vm, value, "key")?;
    if nongeneric {
        match vm.unbox_for_type(value.clone(), ty) {
            Ok(value) => Ok(Some(value)),
            Err(_) => Ok(None),
        }
    } else {
        Ok(Some(value.clone()))
    }
}
pub(super) fn view_contains(
    vm: &mut Runtime,
    receiver: &Value,
    ty: &TypeHandle,
    values: bool,
    wanted: &Value,
) -> VmResult<bool> {
    let kind = family(&vm.base_type_name(ty)?).ok_or_else(|| invalid("dictionary view owner"))?;
    if kind.tree() {
        let cmp = get(
            vm,
            receiver,
            if values { VALUE_COMPARER } else { KEY_COMPARER },
        )?;
        if !values {
            let root = tree::root(vm, receiver)?;
            let (found, _) = tree_keyed::find(vm, root, wanted, ty, kind, &cmp)?;
            return Ok(!tree::is_empty(&found));
        }
        let pair = element(vm, ty, kind);
        let state = snapshot(vm, receiver)?;
        for entry in state.values {
            charge(vm, 1)?;
            let (_, v) = vm.ordered_pair_parts(&entry, &pair)?;
            if vm.linq_equal(&ty.generic_args[1], &v, wanted, &cmp)? {
                return Ok(true);
            }
        }
        return Ok(false);
    }
    let table = load(vm, receiver, ty, kind)?;
    if values {
        for entry in &table.items {
            charge(vm, 1)?;
            let (_, value) = parts(vm, entry, ty)?;
            if vm.linq_equal(&ty.generic_args[1], &value, wanted, &table.value_comparer)? {
                return Ok(true);
            }
        }
        Ok(false)
    } else {
        Ok(find(vm, &table, ty, kind, wanted)?.is_some())
    }
}
pub(super) fn atomic_lookup(
    vm: &mut Runtime,
    receiver: &Value,
    ty: &TypeHandle,
    wanted: &Value,
) -> VmResult<Option<Value>> {
    let root = tree::root(vm, receiver)?;
    let cmp = get(vm, receiver, KEY_COMPARER)?;
    let (found, _) = hash_tree::find(vm, root, wanted, ty, Family::Dictionary, &cmp)?;
    return if tree::is_empty(&found) {
        Ok(None)
    } else {
        get(vm, &found, tree::VALUE).map(Some).map_err(Into::into)
    };
}

pub(super) fn atomic_change(
    vm: &mut Runtime,
    receiver: &Value,
    ty: &TypeHandle,
    wanted: &Value,
    value: Option<Value>,
    replace: bool,
) -> VmResult<Value> {
    let root = tree::root(vm, receiver)?;
    let cmp = get(vm, receiver, KEY_COMPARER)?;
    let vcmp = get(vm, receiver, VALUE_COMPARER)?;
    let count = tree::count(vm, receiver)?;
    let (root, count) = if let Some(value) = value {
        let pair = generic(vm, PAIR, &ty.generic_args);
        let entry = vm.ordered_pair(&pair, wanted.clone(), value);
        vm.transient_roots.push(entry.clone());
        let (root, delta, _) = hash_tree::add(
            vm,
            root,
            entry,
            ty,
            Family::Dictionary,
            &cmp,
            &vcmp,
            replace,
        )?;
        (root, count + delta)
    } else {
        let (root, changed) =
            hash_tree::remove(vm, root, wanted, ty, Family::Dictionary, &cmp, &vcmp)?;
        (root, count - i32::from(changed))
    };
    return tree::publish(vm, receiver, ty, Family::Dictionary, false, root, count)?
        .ok_or_else(|| invalid("immutable atomic result").into());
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
    let keyty = ty.generic_args[0].clone();
    let valuety = ty
        .generic_args
        .get(1)
        .cloned()
        .unwrap_or_else(|| keyty.clone());
    let item = element(vm, ty, kind);
    let own = own_type(vm, ty, kind);
    let void = TypeHandle::builtin(1);
    let boolty = TypeHandle::builtin(2);
    let int = TypeHandle::builtin(8);
    let object = TypeHandle::builtin(28);
    let keycmp = comparer_type(vm, &keyty, kind.sorted());
    let valcmp = comparer_type(vm, &valuety, false);
    let keyref = reference(vm, &keyty)?;
    let valueref = reference(vm, &valuety)?;
    let enumerable = generic(
        vm,
        "System.Collections.Generic.IEnumerable`1",
        std::slice::from_ref(&item),
    );
    let keys_enumerable = generic(
        vm,
        "System.Collections.Generic.IEnumerable`1",
        std::slice::from_ref(&keyty),
    );
    let declared = vm.base_type_name(&e.owner)?;
    let ng = declared == "System.Collections.IDictionary";
    let ng_list = declared == "System.Collections.IList";
    let pair_collection = declared == "System.Collections.Generic.ICollection`1";
    let mutable_interface = ng
        || declared == "System.Collections.Generic.IDictionary`2"
        || pair_collection
        || declared == "System.Collections.Generic.ISet`1"
        || declared == "System.Collections.IList"
        || declared == "System.Collections.Generic.IList`1";
    if !builder
        && (kind.frozen() || mutable_interface)
        && matches!(
            e.name.as_str(),
            "Add"
                | "Remove"
                | "Insert"
                | "RemoveAt"
                | "set_Item"
                | "UnionWith"
                | "IntersectWith"
                | "ExceptWith"
                | "SymmetricExceptWith"
        )
    {
        return Err(readonly());
    }
    let mut table = load(vm, this, ty, kind)?;
    let version = expected_version(vm, this)?;
    let mutation = if builder {
        *r == void
    } else {
        *r == if declared.starts_with("System.Collections.Immutable.IImmutable") {
            e.owner.clone()
        } else {
            own.clone()
        }
    };
    match e.name.as_str() {
        "get_Keys" | "get_Values" | "get_Items" => {
            require(
                p.is_empty() && (kind.dictionary() || kind.frozen() && e.name == "get_Items"),
                e,
            )?;
            let values = e.name == "get_Values";
            let output_type = if values {
                valuety.clone()
            } else {
                keyty.clone()
            };
            if !kind.frozen() {
                let enumerable = generic(
                    vm,
                    "System.Collections.Generic.IEnumerable`1",
                    &[output_type.clone()],
                );
                let collection = generic(
                    vm,
                    "System.Collections.Generic.ICollection`1",
                    &[output_type.clone()],
                );
                let nongeneric = vm.builtin_type("System.Collections.ICollection");
                require(*r == enumerable || *r == collection || *r == nongeneric, e)?;
                if *r == enumerable || !builder {
                    return views::new(vm, this, ty, kind, builder, values, *r != enumerable)
                        .map(Some);
                }
            }
            let mut output = Vec::new();
            for entry in &table.items {
                output.push(if kind.dictionary() {
                    let pair = parts(vm, entry, ty)?;
                    if values {
                        pair.1
                    } else {
                        pair.0
                    }
                } else {
                    entry.clone()
                });
            }
            let array = if kind.frozen() {
                let token = if kind.dictionary() {
                    if values {
                        VALUES
                    } else {
                        KEYS
                    }
                } else {
                    DATA
                };
                let mut array = get(vm, this, token)?;
                if matches!(array, Value::Null) {
                    aux(vm, this, ty, kind, &table)?;
                    array = get(vm, this, token)?;
                }
                array.as_object()?
            } else {
                vm.make_array(output_type.clone(), output)?
            };
            if kind_name(vm, r, Family::Array.name()) {
                require(r.generic_args == [output_type], e)?;
                make_with_data(
                    vm,
                    r.clone(),
                    Family::Array,
                    array,
                    Value::Null,
                    Value::Null,
                )
                .map(Some)
            } else {
                let generic_enumerable = generic(
                    vm,
                    "System.Collections.Generic.IEnumerable`1",
                    std::slice::from_ref(&output_type),
                );
                let collection = generic(
                    vm,
                    "System.Collections.Generic.ICollection`1",
                    std::slice::from_ref(&output_type),
                );
                let non_generic = vm.builtin_type("System.Collections.ICollection");
                require(
                    *r == generic_enumerable || *r == collection || *r == non_generic,
                    e,
                )?;
                if kind.frozen()
                    && (declared == "System.Collections.IDictionary" || !table.items.is_empty())
                {
                    let ty = generic(vm, Family::Array.name(), &[output_type]);
                    let wrapped = make_with_data(
                        vm,
                        ty.clone(),
                        Family::Array,
                        array,
                        Value::Null,
                        Value::Null,
                    )?;
                    return vm.box_for_type(wrapped, &ty).map(Some).map_err(Into::into);
                }
                Ok(Some(Value::Object(array)))
            }
        }
        "get_Item" | "ValueRef" | "GetValueRefOrNullRef" if kind.dictionary() => {
            require(
                p == [if ng { object.clone() } else { keyty.clone() }]
                    && (*r == valuety || *r == valueref || ng && *r == object),
                e,
            )?;
            let Some(wanted) = key_input(vm, &args[1], &keyty, ng)? else {
                if kind.frozen() {
                    return Ok(Some(Value::Null));
                }
                return Err(
                    managed("System.InvalidCastException", "key has incompatible type").into(),
                );
            };
            let found = find(vm, &table, ty, kind, &wanted)?;
            if builder {
                check_version(vm, this, version)?;
            }
            let Some(index) = found else {
                if ng && kind.frozen() || e.name == "GetValueRefOrNullRef" {
                    return Ok(Some(if ng { Value::Null } else { Value::NativeInt(0) }));
                }
                return Err(managed(
                    "System.Collections.Generic.KeyNotFoundException",
                    "key was not present",
                )
                .into());
            };
            if *r == valueref {
                let mut values = get(vm, this, VALUES)?;
                if matches!(values, Value::Null) {
                    aux(vm, this, ty, kind, &table)?;
                    values = get(vm, this, VALUES)?;
                }
                return Ok(Some(Value::ByRef(ManagedByRef::ArrayElement {
                    array: values.as_object()?,
                    index,
                })));
            }
            let (_, value) = parts(vm, &table.items[index], ty)?;
            if ng {
                vm.box_for_type(value, &valuety)
                    .map(Some)
                    .map_err(Into::into)
            } else {
                Ok(Some(value))
            }
        }
        "get_Item" | "ItemRef" | "IndexOf" | "get_Min" | "get_Max" if kind == Family::SortedSet => {
            if e.name == "IndexOf" {
                require(
                    p == [if ng_list {
                        object.clone()
                    } else {
                        keyty.clone()
                    }] && *r == int,
                    e,
                )?;
                let wanted = if ng_list {
                    match vm.unbox_for_type(args[1].clone(), &keyty) {
                        Ok(value) => value,
                        Err(_) => return Ok(Some(Value::I32(-1))),
                    }
                } else {
                    args[1].clone()
                };
                let found = locate(vm, &table, ty, kind, &wanted, 0)?;
                return Ok(Some(Value::I32(match found {
                    Ok(index) => index as i32,
                    Err(index) => !(index as i32),
                })));
            }
            let extrema = matches!(e.name.as_str(), "get_Min" | "get_Max");
            require(
                if extrema {
                    p.is_empty() && *r == keyty
                } else {
                    p == [int]
                        && *r
                            == if e.name == "ItemRef" {
                                keyref
                            } else if ng_list {
                                object.clone()
                            } else {
                                keyty.clone()
                            }
                },
                e,
            )?;
            let index = if e.name == "get_Min" {
                0
            } else if e.name == "get_Max" {
                table.items.len().saturating_sub(1)
            } else {
                bounds(vm, args[1].as_i32()?, table.items.len(), false, "index")?
            };
            if table.items.is_empty() && extrema {
                return Ok(Some(vm.default_value(&keyty)?));
            }
            if e.name == "ItemRef" {
                let data = get(vm, this, DATA)?.as_object()?;
                Ok(Some(Value::ByRef(ManagedByRef::ArrayElement {
                    array: data,
                    index,
                })))
            } else if ng_list {
                vm.box_for_type(table.items[index].clone(), &keyty)
                    .map(Some)
                    .map_err(Into::into)
            } else {
                Ok(Some(table.items[index].clone()))
            }
        }
        "ContainsKey" | "Contains" | "ContainsValue" => {
            require(*r == boolty, e)?;
            let name = e.name.as_str();
            if name == "ContainsValue" {
                require(kind.dictionary() && p == [valuety.clone()], e)?;
                for value in &table.items {
                    charge(vm, 1)?;
                    let (_, value) = parts(vm, value, ty)?;
                    if vm.linq_equal(&valuety, &value, &args[1], &table.value_comparer)? {
                        if builder {
                            check_version(vm, this, version)?;
                        }
                        return Ok(boolean(true));
                    }
                }
                return Ok(boolean(false));
            }
            let paired = kind.dictionary() && name == "Contains" && !ng;
            require(
                p == [if ng || ng_list {
                    object.clone()
                } else if paired {
                    item.clone()
                } else {
                    keyty.clone()
                }],
                e,
            )?;
            let (wanted, check) = if paired {
                let (k, v) = parts(vm, &args[1], ty)?;
                (k, Some(v))
            } else if kind.dictionary() {
                let Some(k) = key_input(vm, &args[1], &keyty, ng)? else {
                    return Ok(boolean(false));
                };
                (k, None)
            } else if ng_list {
                match vm.unbox_for_type(args[1].clone(), &keyty) {
                    Ok(value) => (value, None),
                    Err(_) => return Ok(boolean(false)),
                }
            } else {
                (args[1].clone(), None)
            };
            let found = find(vm, &table, ty, kind, &wanted)?;
            let found = if let (Some(index), Some(check)) = (found, check) {
                let (_, value) = parts(vm, &table.items[index], ty)?;
                vm.linq_equal(&valuety, &value, &check, &table.value_comparer)?
            } else {
                found.is_some()
            };
            if builder {
                check_version(vm, this, version)?;
            }
            Ok(boolean(found))
        }
        "TryGetValue" | "TryGetKey" => {
            let get_key = e.name == "TryGetKey";
            let output = if get_key || !kind.dictionary() {
                keyty.clone()
            } else {
                valuety.clone()
            };
            let output_ref = reference(vm, &output)?;
            require(
                p == [keyty.clone(), output_ref] && *r == boolty && (!get_key || kind.dictionary()),
                e,
            )?;
            let found = find(vm, &table, ty, kind, &args[1])?;
            if builder {
                check_version(vm, this, version)?;
            }
            let value = if let Some(index) = found {
                if kind.dictionary() {
                    let (k, v) = parts(vm, &table.items[index], ty)?;
                    if get_key {
                        k
                    } else {
                        v
                    }
                } else {
                    table.items[index].clone()
                }
            } else if get_key || kind.set() && !kind.frozen() {
                args[1].clone()
            } else {
                vm.default_value(&output)?
            };
            let Value::ByRef(address) = &args[2] else {
                return Err(invalid("lookup output is not byref").into());
            };
            vm.write_byref(address, value)?;
            Ok(boolean(found.is_some()))
        }
        "GetValueOrDefault" => {
            require(
                kind.dictionary()
                    && (p == [keyty.clone()] || p == [keyty.clone(), valuety.clone()])
                    && *r == valuety,
                e,
            )?;
            let found = find(vm, &table, ty, kind, &args[1])?;
            if let Some(index) = found {
                parts(vm, &table.items[index], ty)
                    .map(|p| Some(p.1))
                    .map_err(Into::into)
            } else {
                Ok(Some(if p.len() == 2 {
                    args[2].clone()
                } else {
                    vm.default_value(&valuety)?
                }))
            }
        }
        "Add" | "SetItem" | "set_Item" => {
            let replace = e.name != "Add";
            require(mutation || builder && *r == boolty, e)?;
            let value = if kind.dictionary() {
                if p == [item.clone()] {
                    require(!replace, e)?;
                    args[1].clone()
                } else {
                    require(
                        p == if ng {
                            vec![object.clone(), object.clone()]
                        } else {
                            vec![keyty.clone(), valuety.clone()]
                        },
                        e,
                    )?;
                    let k = if ng {
                        vm.unbox_for_type(args[1].clone(), &keyty)?
                    } else {
                        args[1].clone()
                    };
                    let v = if ng {
                        vm.unbox_for_type(args[2].clone(), &valuety)?
                    } else {
                        args[2].clone()
                    };
                    vm.ordered_pair(&item, k, v)
                }
            } else {
                require(p == [keyty] && !replace, e)?;
                args[1].clone()
            };
            let changed = insert(vm, &mut table, ty, kind, value, replace)?;
            if builder {
                check_version(vm, this, version)?;
            }
            let result = publish(vm, this, ty, kind, builder, table, changed)?;
            if builder && *r == boolty {
                Ok(boolean(changed))
            } else {
                Ok(result)
            }
        }
        "Remove" => {
            require(mutation || builder && *r == boolty || ng && *r == void, e)?;
            let paired = kind.dictionary() && p == [item.clone()];
            require(
                paired || p == [if ng { object.clone() } else { keyty.clone() }],
                e,
            )?;
            let (wanted, value) = if paired {
                let (k, v) = parts(vm, &args[1], ty)?;
                (k, Some(v))
            } else if kind.dictionary() {
                let Some(k) = key_input(vm, &args[1], &keyty, ng)? else {
                    return Ok(if *r == boolty { boolean(false) } else { None });
                };
                (k, None)
            } else {
                (args[1].clone(), None)
            };
            let mut found = find(vm, &table, ty, kind, &wanted)?;
            if let (Some(index), Some(value)) = (found, value) {
                let (_, stored) = parts(vm, &table.items[index], ty)?;
                if !vm.linq_equal(&valuety, &stored, &value, &table.value_comparer)? {
                    found = None;
                }
            }
            if builder {
                check_version(vm, this, version)?;
            }
            if let Some(index) = found {
                table.items.remove(index);
                table.hashes.remove(index);
            }
            let result = publish(vm, this, ty, kind, builder, table, found.is_some())?;
            if builder && *r == boolty {
                Ok(boolean(found.is_some()))
            } else {
                Ok(result)
            }
        }
        "AddRange" | "SetItems" | "RemoveRange" if kind.dictionary() => {
            let remove = e.name == "RemoveRange";
            require(
                p == [if remove { keys_enumerable } else { enumerable }] && mutation,
                e,
            )?;
            let mut changed = false;
            let mut current_version = version;
            visit_source(
                vm,
                args[1].clone(),
                if remove { &keyty } else { &item },
                |vm, entry| {
                    if builder {
                        check_version(vm, this, current_version)?;
                    }
                    if remove {
                        if let Some(index) = find(vm, &table, ty, kind, &entry)? {
                            table.items.remove(index);
                            table.hashes.remove(index);
                            changed = true;
                            if builder {
                                builder_commit(vm, this, ty, kind, table.items.clone())?;
                                aux(vm, this, ty, kind, &table)?;
                                current_version = expected_version(vm, this)?;
                            }
                        }
                    } else {
                        changed |= insert(vm, &mut table, ty, kind, entry, e.name == "SetItems")?;
                    }
                    Ok(true)
                },
            )?;
            if builder {
                check_version(vm, this, current_version)?;
            }
            if builder && remove {
                Ok(None)
            } else {
                publish(vm, this, ty, kind, builder, table, changed)
            }
        }
        "WithComparer" | "WithComparers" | "set_KeyComparer" | "set_ValueComparer" => {
            let setter = e.name.starts_with("set_");
            let value = e.name == "set_ValueComparer";
            require(
                (setter && builder && *r == void || !setter && !builder && *r == own)
                    && if value {
                        p == [valcmp.clone()]
                    } else {
                        p == [keycmp.clone()] || kind.dictionary() && p == [keycmp.clone(), valcmp]
                    },
                e,
            )?;
            if setter {
                null_item(vm, &args[1], "value")?;
            }
            let keycmp = if value {
                table.key_comparer.clone()
            } else {
                effective_comparer(vm, &keyty, kind.sorted(), args[1].clone())?
            };
            let valuecmp = if value {
                effective_comparer(vm, &valuety, false, args[1].clone())?
            } else if p.len() == 2 {
                effective_comparer(vm, &valuety, false, args[2].clone())?
            } else {
                table.value_comparer.clone()
            };
            let changed = keycmp != table.key_comparer || valuecmp != table.value_comparer;
            if !changed {
                return if setter {
                    Ok(None)
                } else {
                    vm.deref(this).map(Some).map_err(Into::into)
                };
            }
            let mut output = Table::empty(keycmp, valuecmp);
            for entry in table.items {
                insert(vm, &mut output, ty, kind, entry, false)?;
            }
            if builder {
                check_version(vm, this, version)?;
            }
            publish(vm, this, ty, kind, builder, output, true)
        }
        "Reverse" if kind == Family::SortedSet => {
            require(p.is_empty() && *r == enumerable, e)?;
            table.items.reverse();
            Ok(Some(Value::Object(vm.make_array(keyty, table.items)?)))
        }
        "Union"
        | "Intersect"
        | "Except"
        | "SymmetricExcept"
        | "UnionWith"
        | "IntersectWith"
        | "ExceptWith"
        | "SymmetricExceptWith"
        | "IsSubsetOf"
        | "IsProperSubsetOf"
        | "IsSupersetOf"
        | "IsProperSupersetOf"
        | "Overlaps"
        | "SetEquals"
            if kind.set() =>
        {
            require(p == [enumerable], e)?;
            let name = e.name.trim_end_matches("With");
            let relation = matches!(
                name,
                "IsSubsetOf"
                    | "IsProperSubsetOf"
                    | "IsSupersetOf"
                    | "IsProperSupersetOf"
                    | "Overlaps"
                    | "SetEquals"
            );
            require(if relation { *r == boolty } else { mutation }, e)?;
            null_item(vm, &args[1], "other")?;
            if builder
                && kind == Family::SortedSet
                && matches!(e.name.as_str(), "UnionWith" | "ExceptWith")
            {
                let mut current_version = version;
                visit_source(vm, args[1].clone(), &keyty, |vm, value| {
                    check_version(vm, this, current_version)?;
                    let changed = if name == "Union" {
                        insert(vm, &mut table, ty, kind, value, false)?
                    } else if let Some(index) = find(vm, &table, ty, kind, &value)? {
                        table.items.remove(index);
                        table.hashes.remove(index);
                        true
                    } else {
                        false
                    };
                    if changed {
                        builder_commit(vm, this, ty, kind, table.items.clone())?;
                        aux(vm, this, ty, kind, &table)?;
                        current_version = expected_version(vm, this)?;
                    }
                    Ok(true)
                })?;
                return Ok(None);
            }
            if relation && matches!(name, "Overlaps" | "IsSupersetOf" | "IsProperSupersetOf") {
                if table.items.is_empty() && name != "IsSupersetOf" {
                    return Ok(boolean(false));
                }
                let mut count = 0;
                let mut result = name != "Overlaps";
                visit_source(vm, args[1].clone(), &keyty, |vm, value| {
                    count += 1;
                    let found = find(vm, &table, ty, kind, &value)?.is_some();
                    if builder {
                        check_version(vm, this, version)?;
                    }
                    if name == "Overlaps" {
                        if found {
                            result = true;
                            return Ok(false);
                        }
                    } else if !found {
                        result = false;
                        return Ok(false);
                    }
                    Ok(true)
                })?;
                if name == "IsProperSupersetOf" {
                    result &= table.items.len() > count;
                }
                return Ok(boolean(result));
            }
            if relation && name == "IsSubsetOf" && table.items.is_empty() {
                return Ok(boolean(true));
            }
            if relation && name == "IsProperSubsetOf" && table.items.is_empty() {
                let mut any = false;
                visit_source(vm, args[1].clone(), &keyty, |_, _| {
                    any = true;
                    Ok(false)
                })?;
                return Ok(boolean(any));
            }
            let input = values_from(vm, args[1].clone(), &keyty)?;
            let input_count = input.len();
            let mut other = Table::empty(table.key_comparer.clone(), Value::Null);
            for value in input {
                insert(vm, &mut other, ty, kind, value, false)?;
            }
            let mut included = Vec::new();
            for value in &table.items {
                included.push(find(vm, &other, ty, kind, value)?.is_some());
            }
            if builder {
                check_version(vm, this, version)?;
            }
            if relation {
                let all = included.iter().all(|x| *x);
                let matching = included.iter().filter(|x| **x).count();
                let value = match name {
                    "IsSubsetOf" => all,
                    "IsProperSubsetOf" => all && table.items.len() < other.items.len(),
                    "IsSupersetOf" => matching == other.items.len(),
                    "IsProperSupersetOf" => {
                        matching == other.items.len()
                            && table.items.len()
                                > if kind.frozen() {
                                    other.items.len()
                                } else {
                                    input_count
                                }
                    }
                    "Overlaps" => matching > 0,
                    _ => all && table.items.len() == other.items.len(),
                };
                return Ok(boolean(value));
            }
            let before = table.items.len();
            let mut changed = false;
            match name {
                "Union" => {
                    for value in other.items {
                        changed |= insert(vm, &mut table, ty, kind, value, false)?;
                    }
                }
                "Intersect" => {
                    let mut output = Table::empty(table.key_comparer.clone(), Value::Null);
                    for value in other.items {
                        if find(vm, &table, ty, kind, &value)?.is_some() {
                            insert(vm, &mut output, ty, kind, value, false)?;
                        }
                    }
                    table = output;
                    changed = true;
                }
                "Except" => {
                    let mut index = 0;
                    table.items.retain(|_| {
                        let take = !included[index];
                        index += 1;
                        take
                    });
                    let mut index = 0;
                    table.hashes.retain(|_| {
                        let take = !included[index];
                        index += 1;
                        take
                    });
                    changed = before != table.items.len();
                }
                "SymmetricExcept" => {
                    for value in other.items {
                        if let Some(index) = find(vm, &table, ty, kind, &value)? {
                            table.items.remove(index);
                            table.hashes.remove(index);
                        } else {
                            insert(vm, &mut table, ty, kind, value, false)?;
                        }
                        changed = true;
                    }
                }
                _ => unreachable!(),
            }
            if builder {
                check_version(vm, this, version)?;
            }
            publish(vm, this, ty, kind, builder, table, changed)
        }
        _ => Err(unsupported(e)),
    }
}
