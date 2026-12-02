//! Optimistic updates over real managed locations. Managed execution owns the
//! shared domain while the final read/compare/write executes; callbacks may
//! change that location, so every attempt compares again after the callback.
use super::*;
pub(super) const OWNER_NAME: &str = "System.Collections.Immutable.ImmutableInterlocked";
fn address(value: &Value) -> VmResult<ManagedByRef> {
    match value {
        Value::ByRef(address) => Ok(address.clone()),
        _ => Err(invalid("immutable interlocked location must be a managed byref").into()),
    }
}
fn identity(vm: &Runtime, left: &Value, right: &Value, array: bool) -> Result<bool> {
    if array {
        Ok(get(vm, left, DATA)? == get(vm, right, DATA)?)
    } else {
        Ok(left == right)
    }
}
fn exchange(
    vm: &mut Runtime,
    location: &ManagedByRef,
    value: Value,
    comparand: Option<&Value>,
    array: bool,
) -> VmResult<(Value, bool)> {
    let current = vm.read_byref(location)?;
    let changed = match comparand {
        Some(old) => identity(vm, &current, old, array)?,
        None => true,
    };
    if changed {
        vm.write_byref(location, value)?;
    }
    Ok((current, changed))
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
) -> VmResult<Option<Value>> {
    require(
        !e.signature.has_this
            && e.owner.generic_args.is_empty()
            && !e.method_args.is_empty()
            && !p.is_empty(),
        e,
    )?;
    let boolty = TypeHandle::builtin(2);
    let void = TypeHandle::builtin(1);
    let name = e.name.as_str();
    if name == "Update" {
        require(e.method_args.len() == 1 || e.method_args.len() == 2, e)?;
        let element = &e.method_args[0];
        let immutable = generic(vm, Family::Array.name(), &[element.clone()]);
        let is_array = p[0] == reference(vm, &immutable)?;
        let value_type = if is_array { immutable } else { element.clone() };
        let byref = reference(vm, &value_type)?;
        let function = if e.method_args.len() == 1 {
            generic(
                vm,
                "System.Func`2",
                &[value_type.clone(), value_type.clone()],
            )
        } else {
            generic(
                vm,
                "System.Func`3",
                &[
                    value_type.clone(),
                    e.method_args[1].clone(),
                    value_type.clone(),
                ],
            )
        };
        let mut expected = vec![byref, function];
        if e.method_args.len() == 2 {
            expected.push(e.method_args[1].clone());
        }
        require(
            p == expected && *r == boolty && (is_array || !vm.is_value_type(&value_type)?),
            e,
        )?;
        null_item(vm, &args[1], "transformer")?;
        let location = address(&args[0])?;
        let mark = vm.transient_roots.len();
        let mut old = vm.read_byref(&location)?;
        loop {
            vm.transient_roots.truncate(mark);
            vm.transient_roots.push(old.clone());
            charge(vm, 1)?;
            let mut input = vec![old.clone()];
            if args.len() == 3 {
                input.push(args[2].clone());
            }
            let new = vm.linq_delegate(args[1].clone(), &input)?;
            vm.transient_roots.push(new.clone());
            if !vm.value_fits(&new, &value_type)? {
                return Err(invalid("immutable transformer returned incompatible value").into());
            }
            if identity(vm, &old, &new, is_array)? {
                return Ok(boolean(false));
            }
            let (current, changed) = exchange(vm, &location, new, Some(&old), is_array)?;
            if changed {
                return Ok(boolean(true));
            }
            old = current;
        }
    }
    if matches!(
        name,
        "InterlockedExchange" | "InterlockedCompareExchange" | "InterlockedInitialize"
    ) {
        require(e.method_args.len() == 1, e)?;
        let ty = generic(vm, Family::Array.name(), &e.method_args);
        let byref = reference(vm, &ty)?;
        let mut expected = vec![byref, ty.clone()];
        if name == "InterlockedCompareExchange" {
            expected.push(ty.clone());
        }
        require(
            p == expected
                && *r
                    == if name == "InterlockedInitialize" {
                        boolty
                    } else {
                        ty.clone()
                    },
            e,
        )?;
        let location = address(&args[0])?;
        let comparand = if name == "InterlockedInitialize" {
            vm.default_value(&ty)?
        } else {
            args.get(2).cloned().unwrap_or(Value::Null)
        };
        let (old, _) = exchange(
            vm,
            &location,
            args[1].clone(),
            if name == "InterlockedExchange" {
                None
            } else {
                Some(&comparand)
            },
            true,
        )?;
        return if name == "InterlockedInitialize" {
            Ok(boolean(matches!(get(vm, &old, DATA)?, Value::Null)))
        } else {
            Ok(Some(old))
        };
    }
    if matches!(name, "Push" | "Enqueue" | "TryPop" | "TryDequeue") {
        require(e.method_args.len() == 1, e)?;
        let kind = if matches!(name, "Push" | "TryPop") {
            Family::Stack
        } else {
            Family::Queue
        };
        let ty = generic(vm, kind.name(), &e.method_args);
        let item = &e.method_args[0];
        let remove = name.starts_with("Try");
        require(
            p == [
                reference(vm, &ty)?,
                if remove {
                    reference(vm, item)?
                } else {
                    item.clone()
                },
            ] && *r == if remove { boolty } else { void },
            e,
        )?;
        let location = address(&args[0])?;
        let mark = vm.transient_roots.len();
        let mut old = vm.read_byref(&location)?;
        loop {
            vm.transient_roots.truncate(mark);
            vm.transient_roots.push(old.clone());
            charge(vm, 1)?;
            null_item(vm, &old, "location")?;
            let state = snapshot(vm, &old)?;
            let mut items = state.values.clone();
            if remove && items.is_empty() {
                let empty = vm.default_value(item)?;
                vm.write_byref(&address(&args[1])?, empty)?;
                return Ok(boolean(false));
            }
            let removed = if remove {
                Some(items.remove(0))
            } else {
                items.try_reserve(1).map_err(|_| {
                    Error::ResourceLimit("immutable interlocked collection allocation".into())
                })?;
                if kind == Family::Stack {
                    items.insert(0, args[1].clone());
                } else {
                    items.push(args[1].clone());
                }
                None
            };
            let new = result_collection(vm, &old, &ty, kind, items, true)?;
            vm.transient_roots.push(new.clone());
            let (current, changed) = exchange(vm, &location, new, Some(&old), false)?;
            if changed {
                if let Some(value) = removed {
                    vm.write_byref(&address(&args[1])?, value)?;
                    return Ok(boolean(true));
                }
                return Ok(None);
            }
            old = current;
        }
    }
    require(
        matches!(
            name,
            "GetOrAdd" | "AddOrUpdate" | "TryAdd" | "TryUpdate" | "TryRemove"
        ) && (e.method_args.len() == 2 || name == "GetOrAdd" && e.method_args.len() == 3),
        e,
    )?;
    let key = &e.method_args[0];
    let value = &e.method_args[1];
    let ty = generic(vm, Family::Dictionary.name(), &e.method_args[..2]);
    let key_factory = generic(vm, "System.Func`2", &[key.clone(), value.clone()]);
    let updater = generic(
        vm,
        "System.Func`3",
        &[key.clone(), value.clone(), value.clone()],
    );
    let argument_factory = if e.method_args.len() == 3 {
        Some(generic(
            vm,
            "System.Func`3",
            &[key.clone(), e.method_args[2].clone(), value.clone()],
        ))
    } else {
        None
    };
    let mut expected = vec![reference(vm, &ty)?, key.clone()];
    let factory = if name == "GetOrAdd" {
        if let Some(factory) = &argument_factory {
            expected.push(factory.clone());
            expected.push(e.method_args[2].clone());
            true
        } else if p.get(2) == Some(&key_factory) {
            expected.push(key_factory.clone());
            true
        } else {
            expected.push(value.clone());
            false
        }
    } else if name == "AddOrUpdate" {
        let factory = p.get(2) == Some(&key_factory);
        expected.push(if factory {
            key_factory.clone()
        } else {
            value.clone()
        });
        expected.push(updater);
        factory
    } else {
        expected.push(if name == "TryRemove" {
            reference(vm, value)?
        } else {
            value.clone()
        });
        if name == "TryUpdate" {
            expected.push(value.clone());
        }
        false
    };
    require(
        p == expected
            && *r
                == if name.starts_with("Try") {
                    boolty
                } else {
                    value.clone()
                },
        e,
    )?;
    if name == "AddOrUpdate" {
        if factory {
            null_item(vm, &args[2], "addValueFactory")?;
        }
        null_item(vm, &args[3], "updateValueFactory")?;
    } else if name == "GetOrAdd" && factory {
        null_item(vm, &args[2], "valueFactory")?;
    }
    let location = address(&args[0])?;
    // GetOrAdd computes its factory value at most once, then races the concrete
    // value against the latest dictionary. AddOrUpdate re-runs on every retry.
    let fixed = if name == "GetOrAdd" && factory {
        let map = vm.read_byref(&location)?;
        vm.transient_roots.push(map.clone());
        null_item(vm, &map, "location")?;
        if let Some(found) = keyed::atomic_lookup(vm, &map, &ty, &args[1])? {
            return Ok(Some(found));
        }
        let mut input = vec![args[1].clone()];
        if let Some(argument) = args.get(3) {
            input.push(argument.clone());
        }
        let result = vm.linq_delegate(args[2].clone(), &input)?;
        vm.transient_roots.push(result.clone());
        result
    } else {
        args[2].clone()
    };
    let mark = vm.transient_roots.len();
    let mut old = vm.read_byref(&location)?;
    loop {
        vm.transient_roots.truncate(mark);
        vm.transient_roots.push(old.clone());
        charge(vm, 1)?;
        null_item(vm, &old, "location")?;
        let found = keyed::atomic_lookup(vm, &old, &ty, &args[1])?;
        if let Some(found) = &found {
            vm.transient_roots.push(found.clone());
        }
        if name == "GetOrAdd" {
            if let Some(found) = &found {
                return Ok(Some(found.clone()));
            }
        }
        if name == "TryAdd" && found.is_some() {
            return Ok(boolean(false));
        }
        if name == "TryRemove" {
            let out = found.clone().unwrap_or(vm.default_value(value)?);
            vm.write_byref(&address(&args[2])?, out)?;
            if found.is_none() {
                return Ok(boolean(false));
            }
        }
        if name == "TryUpdate" {
            let Some(found) = &found else {
                return Ok(boolean(false));
            };
            if !vm.linq_equal(value, found, &args[3], &Value::Null)? {
                return Ok(boolean(false));
            }
        }
        let new_value = if name == "TryRemove" {
            None
        } else if name == "AddOrUpdate" {
            let result = if let Some(prior) = found {
                vm.linq_delegate(args[3].clone(), &[args[1].clone(), prior])?
            } else if factory {
                vm.linq_delegate(args[2].clone(), &[args[1].clone()])?
            } else {
                args[2].clone()
            };
            vm.transient_roots.push(result.clone());
            Some(result)
        } else {
            Some(fixed.clone())
        };
        let new = keyed::atomic_change(
            vm,
            &old,
            &ty,
            &args[1],
            new_value.clone(),
            matches!(name, "TryUpdate" | "AddOrUpdate"),
        )?;
        vm.transient_roots.push(new.clone());
        let (current, changed) = exchange(vm, &location, new, Some(&old), false)?;
        if changed {
            return if name.starts_with("Try") {
                Ok(boolean(true))
            } else {
                Ok(new_value)
            };
        }
        old = current;
    }
}
