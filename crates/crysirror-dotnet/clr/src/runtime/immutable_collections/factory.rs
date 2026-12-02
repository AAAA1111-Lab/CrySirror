use super::*;

fn static_family(name: &str) -> Option<Family> {
    match name {
        "System.Collections.Immutable.ImmutableArray" => Some(Family::Array),
        "System.Collections.Immutable.ImmutableList" => Some(Family::List),
        "System.Collections.Immutable.ImmutableDictionary" => Some(Family::Dictionary),
        "System.Collections.Immutable.ImmutableHashSet" => Some(Family::HashSet),
        "System.Collections.Immutable.ImmutableSortedDictionary" => Some(Family::SortedDictionary),
        "System.Collections.Immutable.ImmutableSortedSet" => Some(Family::SortedSet),
        "System.Collections.Immutable.ImmutableQueue" => Some(Family::Queue),
        "System.Collections.Immutable.ImmutableStack" => Some(Family::Stack),
        "System.Collections.Frozen.FrozenDictionary" => Some(Family::FrozenDictionary),
        "System.Collections.Frozen.FrozenSet" => Some(Family::FrozenSet),
        _ => None,
    }
}
fn source_type(vm: &Runtime, ty: &TypeHandle, item: &TypeHandle) -> bool {
    named(
        vm,
        ty,
        "System.Collections.Generic.IEnumerable`1",
        std::slice::from_ref(item),
    ) || named(vm, ty, "System.Span`1", std::slice::from_ref(item))
        || named(vm, ty, "System.ReadOnlySpan`1", std::slice::from_ref(item))
        || vm
            .base_type_name(ty)
            .ok()
            .and_then(|n| family(&n))
            .is_some()
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
) -> VmResult<Option<Value>> {
    let declared = vm.base_type_name(&e.owner)?;
    let name = e.name.as_str();
    if name == "get_Empty" {
        let kind = family(&declared).ok_or_else(|| unsupported(e))?;
        require(
            p.is_empty()
                && e.method_args.is_empty()
                && *r == e.owner
                && matches!(
                    kind,
                    Family::Queue | Family::Stack | Family::FrozenDictionary | Family::FrozenSet
                ),
            e,
        )?;
        return empty(vm, &e.owner, kind).map(Some);
    }
    if matches!(name, "op_Equality" | "op_Inequality") && declared == Family::Array.name() {
        let own = e.owner.clone();
        let nullable = generic(vm, "System.Nullable`1", std::slice::from_ref(&own));
        require(
            *r == TypeHandle::builtin(2)
                && (p == [own.clone(), own.clone()] || p == [nullable.clone(), nullable]),
            e,
        )?;
        let equal = if p[0] == own {
            get(vm, &args[0], DATA)? == get(vm, &args[1], DATA)?
        } else {
            let (left, a) = vm.nullable_parts(&args[0])?;
            let (right, b) = vm.nullable_parts(&args[1])?;
            left == right && (!left || get(vm, &a, DATA)? == get(vm, &b, DATA)?)
        };
        return Ok(boolean(if name == "op_Equality" { equal } else { !equal }));
    }
    if name == "CastUp" && declared == Family::Array.name() {
        require(
            e.method_args.len() == 1
                && p.len() == 1
                && named(vm, &p[0], Family::Array.name(), &e.method_args)
                && *r == e.owner,
            e,
        )?;
        let data = get(vm, &args[0], DATA)?;
        return if matches!(data, Value::Null) {
            default_value(vm, r)?
                .ok_or_else(|| unsupported(e))
                .map(Some)
        } else {
            make_with_data(
                vm,
                r.clone(),
                Family::Array,
                data.as_object()?,
                Value::Null,
                Value::Null,
            )
            .map(Some)
        };
    }
    let kind = static_family(&declared).ok_or_else(|| unsupported(e))?;
    if !matches!(
        name,
        "Create"
            | "CreateRange"
            | "CreateBuilder"
            | "ToImmutableArray"
            | "ToImmutableList"
            | "ToImmutableDictionary"
            | "ToImmutableHashSet"
            | "ToImmutableSortedDictionary"
            | "ToImmutableSortedSet"
            | "ToFrozenDictionary"
            | "ToFrozenSet"
    ) {
        return extension(vm, e, args, p, r, kind);
    }
    if name.starts_with("To") {
        let expected = match kind {
            Family::Array => "ToImmutableArray",
            Family::List => "ToImmutableList",
            Family::Dictionary => "ToImmutableDictionary",
            Family::HashSet => "ToImmutableHashSet",
            Family::SortedDictionary => "ToImmutableSortedDictionary",
            Family::SortedSet => "ToImmutableSortedSet",
            Family::FrozenDictionary => "ToFrozenDictionary",
            Family::FrozenSet => "ToFrozenSet",
            _ => "",
        };
        require(name == expected, e)?;
    }
    if kind == Family::Array && name == "CreateRange" && e.method_args.len() >= 2 {
        return project_array(vm, e, args, p, r);
    }
    let result_name = vm.base_type_name(r)?;
    require(
        family(&result_name) == Some(kind)
            && r.generic_args.len() == kind.arity()
            && !e.method_args.is_empty(),
        e,
    )?;
    let builder = result_name.ends_with("+Builder");
    require(builder == (name == "CreateBuilder"), e)?;
    let item = element(vm, r, kind);
    let item_array = vector(vm, &item)?;
    let keycmp = if kind.sequence() {
        None
    } else {
        Some(comparer_type(vm, &r.generic_args[0], kind.sorted()))
    };
    let valcmp = if kind.dictionary() {
        Some(comparer_type(vm, &r.generic_args[1], false))
    } else {
        None
    };
    let mut key_comparer = Value::Null;
    let mut value_comparer = Value::Null;
    let mut source = None;
    let mut selectors = Vec::new();
    let mut scalars = Vec::new();
    let mut indices = Vec::new();
    let mut key_seen = false;
    let mut value_seen = false;
    for (index, parameter_ty) in p.iter().enumerate() {
        if !key_seen && keycmp.as_ref() == Some(parameter_ty) {
            key_comparer = args[index].clone();
            key_seen = true;
            continue;
        }
        if !value_seen && valcmp.as_ref() == Some(parameter_ty) {
            value_comparer = args[index].clone();
            value_seen = true;
            continue;
        }
        if name == "Create" && source.is_none() && *parameter_ty == item {
            scalars.push(args[index].clone());
            continue;
        }
        if *parameter_ty == TypeHandle::builtin(8) && (builder || source.is_some()) {
            indices.push(args[index].as_i32()?);
            continue;
        }
        if kind_name(vm, parameter_ty, "System.Func`2")
            || kind_name(vm, parameter_ty, "System.Func`3")
        {
            null_item(
                vm,
                &args[index],
                if selectors.is_empty() {
                    "keySelector"
                } else {
                    "elementSelector"
                },
            )?;
            selectors.push((parameter_ty.clone(), args[index].clone()));
            continue;
        }
        if source.is_none()
            && (*parameter_ty == item_array
                || source_type(vm, parameter_ty, &item)
                || kind_name(vm, parameter_ty, "System.Collections.Generic.IEnumerable`1"))
        {
            source = Some((parameter_ty.clone(), args[index].clone()));
            continue;
        }
        return Err(unsupported(e));
    }
    if !kind.sequence() {
        key_comparer = effective_comparer(vm, &r.generic_args[0], kind.sorted(), key_comparer)?;
        if kind.dictionary() {
            value_comparer = effective_comparer(vm, &r.generic_args[1], false, value_comparer)?;
        }
    }
    require(
        !(source.is_some() && !scalars.is_empty())
            && scalars.len() <= if kind == Family::Array { 4 } else { 1 },
        e,
    )?;
    if builder {
        require(
            source.is_none()
                && scalars.is_empty()
                && selectors.is_empty()
                && (indices.is_empty() || kind == Family::Array && indices.len() == 1),
            e,
        )?;
        let capacity = indices.first().copied().unwrap_or(8);
        if capacity < 0 {
            return Err(parameter(
                vm,
                "System.ArgumentOutOfRangeException",
                "initialCapacity",
            ));
        }
        if hash_tree::hash_kind(kind) || kind == Family::SortedDictionary {
            // CreateBuilder delegates through Create(...).ToBuilder(), so its
            // first publication retains that immutable wrapper's identity.
            let own = own_type(vm, r, kind);
            let initial = keyed::build(
                vm,
                own.clone(),
                kind,
                vec![],
                key_comparer,
                value_comparer,
                false,
            )?;
            return tree::to_builder(vm, &initial, &own, kind).map(Some);
        }
        let result = if kind.sequence() {
            make(vm, r.clone(), kind, vec![], Value::Null, Value::Null)?
        } else {
            keyed::build(
                vm,
                r.clone(),
                kind,
                vec![],
                key_comparer,
                value_comparer,
                false,
            )?
        };
        if kind == Family::Array {
            put(vm, &result, CAPACITY, Value::I32(capacity))?;
            vm.transient_roots.push(result.clone());
            array_builder::ensure(vm, &result, r)?;
        }
        return Ok(Some(result));
    }
    if let Some((source_ty, source_value)) = &source {
        let name = vm.base_type_name(source_ty)?;
        if name.ends_with("+Builder") && family(&name) == Some(kind) && p.len() == 1 {
            return to_immutable(vm, source_value, source_ty, kind, "ToImmutable").map(Some);
        }
        let actual = vm.value_type(source_value).ok();
        if actual
            .as_ref()
            .and_then(|ty| vm.base_type_name(ty).ok())
            .as_deref()
            .and_then(family)
            == Some(kind)
            && indices.is_empty()
            && selectors.is_empty()
        {
            if kind.sequence()
                || key_comparer == get(vm, source_value, KEY_COMPARER)?
                    && value_comparer == get(vm, source_value, VALUE_COMPARER)?
            {
                if let Some(actual) = &actual {
                    if vm.base_type_name(actual)?.ends_with("+Builder") {
                        return to_immutable(vm, source_value, actual, kind, "ToImmutable")
                            .map(Some);
                    }
                }
                return vm.deref(source_value).map(Some).map_err(Into::into);
            }
        }
    }
    if !kind.sequence() {
        if let Some((source_ty, source_value)) = &source {
            if !kind_name(vm, source_ty, "System.Span`1")
                && !kind_name(vm, source_ty, "System.ReadOnlySpan`1")
            {
                null_item(
                    vm,
                    source_value,
                    if name.starts_with("To") {
                        "source"
                    } else {
                        "items"
                    },
                )?;
                require(
                    indices.is_empty()
                        && (selectors.is_empty() || kind.dictionary() && selectors.len() <= 2),
                    e,
                )?;
                let input = if selectors.is_empty() {
                    item.clone()
                } else {
                    selectors[0].0.generic_args[0].clone()
                };
                return keyed::from_source(
                    vm,
                    r.clone(),
                    kind,
                    source_value.clone(),
                    input,
                    key_comparer,
                    value_comparer,
                    selectors,
                )
                .map(Some);
            }
        }
    }
    let mut items = if let Some((source_ty, source_value)) = source {
        if matches!(source_value, Value::Null) {
            if name == "Create" && kind == Family::Array {
                vec![]
            } else {
                return Err(parameter(
                    vm,
                    "System.ArgumentNullException",
                    if name.starts_with("To") {
                        "source"
                    } else {
                        "items"
                    },
                ));
            }
        } else {
            let input_type = if selectors.is_empty() {
                item.clone()
            } else {
                selectors[0].0.generic_args[0].clone()
            };
            let mut values = source_values(vm, source_value, &source_ty, &input_type)?;
            if !indices.is_empty() {
                require(indices.len() == 2, e)?;
                let (start, count) = range(vm, indices[0], indices[1], values.len())?;
                values = values[start..start + count].to_vec();
            }
            if selectors.is_empty() {
                values
            } else {
                require(
                    kind.dictionary() && selectors.len() <= 2
                        || kind == Family::Array && selectors.len() == 1,
                    e,
                )?;
                let mut output = Vec::new();
                for value in values {
                    charge(vm, 1)?;
                    let selected =
                        vm.linq_delegate(selectors[0].1.clone(), std::slice::from_ref(&value))?;
                    vm.transient_roots.push(selected.clone());
                    let result = if kind.dictionary() {
                        let value = if selectors.len() == 2 {
                            vm.linq_delegate(selectors[1].1.clone(), std::slice::from_ref(&value))?
                        } else {
                            value
                        };
                        vm.transient_roots.push(value.clone());
                        vm.ordered_pair(&item, selected, value)
                    } else {
                        selected
                    };
                    vm.transient_roots.push(result.clone());
                    output.push(result);
                }
                output
            }
        }
    } else {
        require(
            indices.is_empty()
                && selectors.is_empty()
                && (name == "Create" || name.starts_with("To") && p.is_empty()),
            e,
        )?;
        scalars
    };
    if kind == Family::Stack {
        items.reverse();
    }
    if kind.sequence() {
        if items.is_empty() {
            empty(vm, r, kind).map(Some)
        } else {
            make(vm, r.clone(), kind, items, Value::Null, Value::Null).map(Some)
        }
    } else {
        keyed::build(
            vm,
            r.clone(),
            kind,
            items,
            key_comparer,
            value_comparer,
            kind.frozen(),
        )
        .map(Some)
    }
}
fn extension(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
    kind: Family,
) -> VmResult<Option<Value>> {
    require(!p.is_empty() && !args.is_empty(), e)?;
    let value = vm.deref(&args[0])?;
    let ty = vm.value_type(&value)?;
    let actual = vm.base_type_name(&ty)?;
    require(family(&actual) == Some(kind), e)?;
    let mut instance = e.clone();
    instance.owner = p[0].clone();
    instance.signature.has_this = true;
    instance.signature.params = instance.signature.params[1..].to_vec();
    instance.signature.generic_arity = 0;
    instance.method_args.clear();
    // Extension helpers are lowered to the same real operation with already
    // resolved types, preserving one receiver and one set of argument roots.
    let mut parameters = p[1..].to_vec();
    let mut arguments = args.to_vec();
    let item = ty.generic_args[0].clone();
    let int = TypeHandle::builtin(8);
    if matches!(e.name.as_str(), "IndexOf" | "LastIndexOf")
        && parameters.len() == 2
        && parameters[1] != int
    {
        let len = snapshot(vm, &value)?.values.len() as i32;
        let cmp = parameters.remove(1);
        let comparison = arguments.pop().unwrap();
        parameters.extend([int.clone(), int, cmp]);
        arguments.extend([
            Value::I32(if e.name == "LastIndexOf" { len - 1 } else { 0 }),
            Value::I32(len),
            comparison,
        ]);
    }
    let _ = item;
    if kind.sequence() {
        sequence::call(vm, &instance, &arguments, &parameters, r, &ty, kind, false)
    } else if e.name == "Contains" && parameters.len() == 2 {
        let pair = element(vm, &ty, kind);
        let value = vm.ordered_pair(&pair, arguments[1].clone(), arguments[2].clone());
        keyed::call(
            vm,
            &instance,
            &[arguments[0].clone(), value],
            &[pair],
            r,
            &ty,
            kind,
            false,
        )
    } else {
        keyed::call(vm, &instance, &arguments, &parameters, r, &ty, kind, false)
    }
}

fn project_array(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
) -> VmResult<Option<Value>> {
    let types = &e.method_args;
    require(types.len() == 2 || types.len() == 3, e)?;
    let result = types.last().unwrap();
    let input = generic(vm, Family::Array.name(), &[types[0].clone()]);
    let output = generic(vm, Family::Array.name(), std::slice::from_ref(result));
    let int = TypeHandle::builtin(8);
    let ranged = p.get(1) == Some(&int);
    let index = if ranged { 3 } else { 1 };
    let function = generic(
        vm,
        if types.len() == 3 {
            "System.Func`3"
        } else {
            "System.Func`2"
        },
        types,
    );
    let mut expected = vec![input];
    if ranged {
        expected.extend([int.clone(), int]);
    }
    expected.push(function);
    if types.len() == 3 {
        expected.push(types[1].clone());
    }
    require(p == expected && *r == output, e)?;
    null_item(vm, &args[index], "selector")?;
    let source = snapshot(vm, &args[0])?;
    let (start, count) = if ranged {
        range(
            vm,
            args[1].as_i32()?,
            args[2].as_i32()?,
            source.values.len(),
        )?
    } else {
        (0, source.values.len())
    };
    let mut values = Vec::new();
    for value in &source.values[start..start + count] {
        charge(vm, 1)?;
        let mut arguments = vec![value.clone()];
        if types.len() == 3 {
            arguments.push(args[index + 1].clone());
        }
        let converted = vm.linq_delegate(args[index].clone(), &arguments)?;
        vm.transient_roots.push(converted.clone());
        values.push(converted);
    }
    if values.is_empty() {
        empty(vm, r, Family::Array).map(Some)
    } else {
        make(
            vm,
            r.clone(),
            Family::Array,
            values,
            Value::Null,
            Value::Null,
        )
        .map(Some)
    }
}
