use super::*;
use tree::{child, is_empty, item, key, size, LEFT, RIGHT};

pub(super) fn find(
    vm: &mut Runtime,
    mut root: Value,
    wanted: &Value,
    ty: &TypeHandle,
    kind: Family,
    cmp: &Value,
) -> VmResult<(Value, i32)> {
    if hash_tree::hash_kind(kind) {
        return hash_tree::find(vm, root, wanted, ty, kind, cmp);
    }
    if kind.dictionary() {
        null_item(vm, wanted, "key")?;
    }
    let mut offset = 0;
    while !is_empty(&root) {
        charge(vm, 1)?;
        let stored = key(vm, &root, kind)?;
        let order = vm.linq_compare(&ty.generic_args[0], wanted, &stored, cmp)?;
        let left = child(vm, &root, LEFT)?;
        let n = size(vm, &left)?;
        if order == 0 {
            return Ok((root, offset + n));
        }
        if order < 0 {
            root = left;
        } else {
            offset += n + 1;
            root = child(vm, &root, RIGHT)?;
        }
    }
    Ok((Value::Null, !offset))
}
pub(super) fn add(
    vm: &mut Runtime,
    root: Value,
    entry: Value,
    ty: &TypeHandle,
    kind: Family,
    cmp: &Value,
    vcmp: &Value,
    replace: bool,
) -> VmResult<(Value, i32, bool)> {
    if hash_tree::hash_kind(kind) {
        return hash_tree::add(vm, root, entry, ty, kind, cmp, vcmp, replace);
    }
    charge(vm, 1)?;
    if is_empty(&root) {
        return tree::node(vm, ty, kind, entry, Value::Null, Value::Null, false)
            .map(|n| (n, 1, true));
    }
    let wanted = if kind.dictionary() {
        let Value::Struct(pair) = &entry else {
            return Err(invalid("AVL entry").into());
        };
        vm.ordered_pair_parts(&entry, &pair.ty)?.0
    } else {
        entry.clone()
    };
    let stored = key(vm, &root, kind)?;
    let order = vm.linq_compare(&ty.generic_args[0], &wanted, &stored, cmp)?;
    if order == 0 {
        if !kind.dictionary() {
            return Ok((root, 0, false));
        }
        let Value::Struct(pair) = &entry else {
            return Err(invalid("AVL entry").into());
        };
        let value = vm.ordered_pair_parts(&entry, &pair.ty)?.1;
        let before = get(vm, &root, tree::VALUE)?;
        if vm.linq_equal(&ty.generic_args[1], &before, &value, vcmp)? {
            return Ok((root, 0, false));
        }
        if !replace {
            return Err(error_format::duplicate_key(vm, wanted, &ty.generic_args[0]));
        }
        // SortedDictionary's key/value are readonly. Even an unfrozen matching
        // node is replaced, using the caller's new canonical key.
        let left = child(vm, &root, LEFT)?;
        let right = child(vm, &root, RIGHT)?;
        return tree::node(vm, ty, kind, entry, left, right, false).map(|n| (n, 0, true));
    }
    let which = if order < 0 { LEFT } else { RIGHT };
    let branch = child(vm, &root, which)?;
    let (next, delta, changed) = add(vm, branch, entry, ty, kind, cmp, vcmp, replace)?;
    if !changed {
        return Ok((root, 0, false));
    }
    let result = if which == LEFT {
        tree::mutate(vm, &root, Some(next), None, None)?
    } else {
        tree::mutate(vm, &root, None, Some(next), None)?
    };
    tree::balance(vm, result, false).map(|n| (n, delta, true))
}
pub(super) fn remove(
    vm: &mut Runtime,
    root: Value,
    wanted: &Value,
    ty: &TypeHandle,
    kind: Family,
    cmp: &Value,
    vcmp: &Value,
) -> VmResult<(Value, bool)> {
    if hash_tree::hash_kind(kind) {
        return hash_tree::remove(vm, root, wanted, ty, kind, cmp, vcmp);
    }
    charge(vm, 1)?;
    if is_empty(&root) {
        return Ok((root, false));
    }
    let stored = key(vm, &root, kind)?;
    let order = vm.linq_compare(&ty.generic_args[0], wanted, &stored, cmp)?;
    let left = child(vm, &root, LEFT)?;
    let right = child(vm, &root, RIGHT)?;
    let (result, changed) = if order == 0 {
        if is_empty(&left) {
            return Ok((right, true));
        }
        if is_empty(&right) {
            return Ok((left, true));
        }
        let successor = tree::at(vm, right.clone(), 0)?;
        let target = key(vm, &successor, kind)?;
        let (right, _) = remove(vm, right, &target, ty, kind, cmp, vcmp)?;
        (
            tree::mutate(vm, &successor, Some(left), Some(right), None)?,
            true,
        )
    } else if order < 0 {
        let (next, changed) = remove(vm, left, wanted, ty, kind, cmp, vcmp)?;
        (
            if changed {
                tree::mutate(vm, &root, Some(next), None, None)?
            } else {
                root.clone()
            },
            changed,
        )
    } else {
        let (next, changed) = remove(vm, right, wanted, ty, kind, cmp, vcmp)?;
        (
            if changed {
                tree::mutate(vm, &root, None, Some(next), None)?
            } else {
                root.clone()
            },
            changed,
        )
    };
    tree::balance(vm, result, false).map(|n| (n, changed))
}
fn unbox_key(
    vm: &mut Runtime,
    value: &Value,
    ty: &TypeHandle,
    ng: bool,
) -> VmResult<Option<Value>> {
    null_item(vm, value, "key")?;
    Ok(if ng {
        vm.unbox_for_type(value.clone(), ty).ok()
    } else {
        Some(value.clone())
    })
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
) -> Option<VmResult<Option<Value>>> {
    let relation = matches!(
        e.name.as_str(),
        "IsSubsetOf"
            | "IsProperSubsetOf"
            | "IsSupersetOf"
            | "IsProperSupersetOf"
            | "Overlaps"
            | "SetEquals"
    );
    if relation && builder && matches!(kind, Family::SortedSet | Family::HashSet) {
        let enumerable = generic(
            vm,
            "System.Collections.Generic.IEnumerable`1",
            &ty.generic_args,
        );
        if p != [enumerable] || *r != TypeHandle::builtin(2) {
            return Some(Err(unsupported(e)));
        }
        if kind == Family::HashSet {
            // SetEquals recognizes the builder itself before constructing the
            // count-checked MutationInput used by its other relation queries.
            if e.name == "SetEquals" && args[0] == args[1] {
                return Some(Ok(boolean(true)));
            }
            if let Err(error) = hash_builder_input(vm, &args[0], kind, builder) {
                return Some(Err(error));
            }
        } else {
            // Sorted-set builder reads explicitly delegate through ToImmutable.
            if let Err(error) = tree::to_immutable(vm, &args[0], ty, kind) {
                return Some(Err(error));
            }
        }
        return None;
    }
    if matches!(
        e.name.as_str(),
        "WithComparer" | "WithComparers" | "set_KeyComparer" | "set_ValueComparer"
    ) {
        return Some(comparer_change(vm, e, args, p, r, ty, kind, builder));
    }
    if !matches!(
        e.name.as_str(),
        "get_Item"
            | "ItemRef"
            | "ValueRef"
            | "IndexOf"
            | "get_Min"
            | "get_Max"
            | "get_Keys"
            | "get_Values"
            | "ContainsKey"
            | "Contains"
            | "ContainsValue"
            | "TryGetValue"
            | "TryGetKey"
            | "GetValueOrDefault"
            | "Add"
            | "SetItem"
            | "set_Item"
            | "Remove"
            | "AddRange"
            | "SetItems"
            | "RemoveRange"
            | "Union"
            | "UnionWith"
            | "Except"
            | "ExceptWith"
            | "Intersect"
            | "IntersectWith"
            | "SymmetricExcept"
            | "SymmetricExceptWith"
            | "Reverse"
    ) {
        return None;
    }
    Some((|| {
        let this = &args[0];
        let declared = vm.base_type_name(&e.owner)?;
        let keyty = ty.generic_args[0].clone();
        let valty = ty.generic_args.get(1).cloned().unwrap_or(keyty.clone());
        let itemty = element(vm, ty, kind);
        let int = TypeHandle::builtin(8);
        let void = TypeHandle::builtin(1);
        let b = TypeHandle::builtin(2);
        let object = TypeHandle::builtin(28);
        let own = own_type(vm, ty, kind);
        let ng = declared == "System.Collections.IDictionary";
        let nglist = declared == "System.Collections.IList";
        let mutable = ng
            || nglist
            || declared == "System.Collections.Generic.IDictionary`2"
            || declared == "System.Collections.Generic.ICollection`1"
            || declared == "System.Collections.Generic.ISet`1"
            || declared == "System.Collections.Generic.IList`1";
        if !builder
            && mutable
            && matches!(
                e.name.as_str(),
                "Add"
                    | "Remove"
                    | "set_Item"
                    | "UnionWith"
                    | "IntersectWith"
                    | "ExceptWith"
                    | "SymmetricExceptWith"
            )
        {
            return Err(readonly());
        }
        let mutation = *r
            == if builder {
                void.clone()
            } else if declared.starts_with("System.Collections.Immutable.IImmutable") {
                e.owner.clone()
            } else {
                own
            };
        let mut root = tree::root(vm, this)?;
        vm.transient_roots.push(root.clone());
        let mut count = tree::count(vm, this)?;
        let cmp = get(vm, this, KEY_COMPARER)?;
        let vcmp = get(vm, this, VALUE_COMPARER)?;
        let en = generic(
            vm,
            "System.Collections.Generic.IEnumerable`1",
            &[itemty.clone()],
        );
        let keys_en = generic(
            vm,
            "System.Collections.Generic.IEnumerable`1",
            &[keyty.clone()],
        );
        match e.name.as_str() {
            "get_Keys" | "get_Values" => {
                require(kind.dictionary() && p.is_empty(), e)?;
                let values = e.name == "get_Values";
                let output = if values { valty.clone() } else { keyty.clone() };
                let enumerable = generic(
                    vm,
                    "System.Collections.Generic.IEnumerable`1",
                    &[output.clone()],
                );
                let collection = generic(
                    vm,
                    "System.Collections.Generic.ICollection`1",
                    &[output.clone()],
                );
                let ng = vm.builtin_type("System.Collections.ICollection");
                require(*r == enumerable || *r == collection || *r == ng, e)?;
                if !builder || *r == enumerable {
                    return views::new(vm, this, ty, kind, builder, values, *r != enumerable)
                        .map(Some);
                }
                let state = snapshot(vm, this)?;
                let mut items = Vec::new();
                for entry in state.values {
                    let (k, v) = vm.ordered_pair_parts(&entry, &itemty)?;
                    items.push(if values { v } else { k });
                }
                Ok(Some(Value::Object(vm.make_array(output, items)?)))
            }
            "get_Item" | "ValueRef" if kind.dictionary() => {
                let byref = e.name == "ValueRef";
                let out = if byref {
                    reference(vm, &valty)?
                } else if ng {
                    object.clone()
                } else {
                    valty.clone()
                };
                require(
                    p == [if ng { object } else { keyty.clone() }]
                        && *r == out
                        && (!byref || kind == Family::SortedDictionary),
                    e,
                )?;
                let wanted = unbox_key(vm, &args[1], &keyty, ng)?.ok_or_else(|| {
                    managed("System.InvalidCastException", "key has incompatible type")
                })?;
                let (found, _) = find(vm, root, &wanted, ty, kind, &cmp)?;
                if is_empty(&found) {
                    return Err(managed(
                        "System.Collections.Generic.KeyNotFoundException",
                        "key was not present",
                    )
                    .into());
                }
                if byref {
                    tree::address(vm, &found, true)
                        .map(Some)
                        .map_err(Into::into)
                } else {
                    let value = get(vm, &found, tree::VALUE)?;
                    if ng {
                        vm.box_for_type(value, &valty).map(Some).map_err(Into::into)
                    } else {
                        Ok(Some(value))
                    }
                }
            }
            "get_Item" | "ItemRef" | "IndexOf" | "get_Min" | "get_Max"
                if kind == Family::SortedSet =>
            {
                if e.name == "IndexOf" {
                    require(
                        p == [if nglist {
                            object.clone()
                        } else {
                            keyty.clone()
                        }] && *r == int,
                        e,
                    )?;
                    let wanted = if nglist {
                        match vm.unbox_for_type(args[1].clone(), &keyty) {
                            Ok(x) => x,
                            Err(_) => return Ok(Some(Value::I32(-1))),
                        }
                    } else {
                        args[1].clone()
                    };
                    let (_, index) = find(vm, root, &wanted, ty, kind, &cmp)?;
                    return Ok(Some(Value::I32(index)));
                }
                let extrema = e.name == "get_Min" || e.name == "get_Max";
                let address = e.name == "ItemRef";
                let ret = if address {
                    reference(vm, &keyty)?
                } else if nglist {
                    object.clone()
                } else {
                    keyty.clone()
                };
                require(
                    p == if extrema { vec![] } else { vec![int] } && *r == ret,
                    e,
                )?;
                if extrema && count == 0 {
                    return Ok(Some(vm.default_value(&keyty)?));
                }
                let index = if extrema {
                    if e.name == "get_Min" {
                        0
                    } else {
                        count - 1
                    }
                } else {
                    bounds(vm, args[1].as_i32()?, count as usize, false, "index")? as i32
                };
                let found = tree::at(vm, root, index)?;
                if address {
                    tree::address(vm, &found, false)
                        .map(Some)
                        .map_err(Into::into)
                } else {
                    let value = item(vm, &found)?;
                    if nglist {
                        vm.box_for_type(value, &keyty).map(Some).map_err(Into::into)
                    } else {
                        Ok(Some(value))
                    }
                }
            }
            "ContainsKey" | "Contains" | "ContainsValue" => {
                require(*r == b, e)?;
                if e.name == "ContainsValue" {
                    require(kind.dictionary() && p == [valty.clone()], e)?;
                    if hash_tree::hash_kind(kind) {
                        let state = snapshot(vm, this)?;
                        for entry in state.values {
                            charge(vm, 1)?;
                            let (_, v) = vm.ordered_pair_parts(&entry, &itemty)?;
                            if vm.linq_equal(&valty, &v, &args[1], &vcmp)? {
                                return Ok(boolean(true));
                            }
                        }
                        return Ok(boolean(false));
                    }
                    let mut stack = Vec::new();
                    tree_list::push_left(vm, &mut stack, root)?;
                    while let Some(n) = stack.pop() {
                        vm.transient_roots.extend_from_slice(&stack);
                        vm.transient_roots.push(n.clone());
                        charge(vm, 1)?;
                        let v = get(vm, &n, tree::VALUE)?;
                        if vm.linq_equal(&valty, &v, &args[1], &vcmp)? {
                            return Ok(boolean(true));
                        }
                        let right = child(vm, &n, RIGHT)?;
                        tree_list::push_left(vm, &mut stack, right)?;
                    }
                    return Ok(boolean(false));
                }
                let paired = kind.dictionary() && e.name == "Contains" && !ng;
                require(
                    p == [if ng || nglist {
                        object
                    } else if paired {
                        itemty.clone()
                    } else {
                        keyty.clone()
                    }],
                    e,
                )?;
                let (wanted, value) = if paired {
                    let (k, v) = vm.ordered_pair_parts(&args[1], &itemty)?;
                    (k, Some(v))
                } else if ng || nglist {
                    match unbox_key(vm, &args[1], &keyty, true)? {
                        Some(k) => (k, None),
                        None => return Ok(boolean(false)),
                    }
                } else {
                    (args[1].clone(), None)
                };
                hash_builder_input(vm, this, kind, builder)?;
                let (found, _) = find(vm, root, &wanted, ty, kind, &cmp)?;
                let result = if is_empty(&found) {
                    false
                } else if let Some(value) = value {
                    let stored = get(vm, &found, tree::VALUE)?;
                    vm.linq_equal(&valty, &stored, &value, &vcmp)?
                } else {
                    true
                };
                Ok(boolean(result))
            }
            "TryGetKey" | "TryGetValue" | "GetValueOrDefault" => {
                let keyout = e.name == "TryGetKey";
                let default = e.name == "GetValueOrDefault";
                let out = if keyout || !kind.dictionary() {
                    keyty.clone()
                } else {
                    valty.clone()
                };
                if default {
                    require(
                        kind.dictionary()
                            && (p == [keyty.clone()] || p == [keyty.clone(), valty.clone()])
                            && *r == valty,
                        e,
                    )?;
                } else {
                    let byref = reference(vm, &out)?;
                    require(p == [keyty.clone(), byref] && *r == b, e)?;
                }
                let (found, _) = find(vm, root, &args[1], ty, kind, &cmp)?;
                let exists = !is_empty(&found);
                let value = if exists {
                    if keyout || !kind.dictionary() {
                        key(vm, &found, kind)?
                    } else {
                        get(vm, &found, tree::VALUE)?
                    }
                } else if default && p.len() == 2 {
                    args[2].clone()
                } else if keyout || kind.set() {
                    args[1].clone()
                } else {
                    vm.default_value(&out)?
                };
                if default {
                    Ok(Some(value))
                } else {
                    let Value::ByRef(address) = &args[2] else {
                        return Err(invalid("lookup output").into());
                    };
                    vm.write_byref(address, value)?;
                    Ok(boolean(exists))
                }
            }
            "Add" | "SetItem" | "set_Item" => {
                let replace = e.name != "Add";
                require(mutation || builder && *r == b, e)?;
                let entry = if kind.dictionary() {
                    if p == [itemty.clone()] {
                        require(!replace, e)?;
                        args[1].clone()
                    } else {
                        require(
                            p == if ng {
                                vec![object.clone(), object]
                            } else {
                                vec![keyty.clone(), valty.clone()]
                            },
                            e,
                        )?;
                        let k = if ng {
                            vm.unbox_for_type(args[1].clone(), &keyty)?
                        } else {
                            args[1].clone()
                        };
                        null_item(vm, &k, "key")?;
                        let v = if ng {
                            vm.unbox_for_type(args[2].clone(), &valty)?
                        } else {
                            args[2].clone()
                        };
                        vm.ordered_pair(&itemty, k, v)
                    }
                } else {
                    require(p == [keyty] && !replace, e)?;
                    args[1].clone()
                };
                if kind.dictionary() {
                    let (k, _) = vm.ordered_pair_parts(&entry, &itemty)?;
                    null_item(vm, &k, "key")?;
                }
                hash_builder_input(vm, this, kind, builder)?;
                let (next, delta, changed) = add(vm, root, entry, ty, kind, &cmp, &vcmp, replace)?;
                let count = if builder && kind == Family::SortedDictionary {
                    tree::count(vm, this)?.wrapping_add(delta)
                } else {
                    count + delta
                };
                let result = tree::publish(vm, this, ty, kind, builder, next, count)?;
                if builder && *r == b {
                    Ok(boolean(changed))
                } else {
                    Ok(result)
                }
            }
            "Remove" => {
                require(mutation || builder && *r == b || ng && *r == void, e)?;
                let paired = kind.dictionary() && p == [itemty.clone()];
                require(paired || p == [if ng { object } else { keyty.clone() }], e)?;
                let (wanted, value) = if paired {
                    let (k, v) = vm.ordered_pair_parts(&args[1], &itemty)?;
                    (k, Some(v))
                } else if kind.dictionary() {
                    match unbox_key(vm, &args[1], &keyty, ng)? {
                        Some(k) => (k, None),
                        None => return Ok(if *r == b { boolean(false) } else { None }),
                    }
                } else {
                    (args[1].clone(), None)
                };
                if let Some(value) = value {
                    let (found, _) = find(vm, root.clone(), &wanted, ty, kind, &cmp)?;
                    if is_empty(&found) {
                        return Ok(boolean(false));
                    }
                    let stored = get(vm, &found, tree::VALUE)?;
                    if !vm.linq_equal(&valty, &stored, &value, &vcmp)? {
                        return Ok(boolean(false));
                    }
                }
                if kind.dictionary() {
                    null_item(vm, &wanted, "key")?;
                }
                hash_builder_input(vm, this, kind, builder)?;
                let (next, changed) = remove(vm, root, &wanted, ty, kind, &cmp, &vcmp)?;
                let count = if builder && kind == Family::SortedDictionary {
                    tree::count(vm, this)?.wrapping_sub(i32::from(changed))
                } else {
                    count - i32::from(changed)
                };
                let result = tree::publish(
                    vm,
                    this,
                    ty,
                    kind,
                    builder,
                    next,
                    count,
                )?;
                if builder && *r == b {
                    Ok(boolean(changed))
                } else {
                    Ok(result)
                }
            }
            "AddRange" | "SetItems" | "RemoveRange" if kind.dictionary() => {
                let rem = e.name == "RemoveRange";
                require(p == [if rem { keys_en } else { en }] && mutation, e)?;
                if kind == Family::SortedDictionary && !builder && !rem && count == 0 {
                    return sorted_dictionary::fill_from_empty(
                        vm, this, ty, args[1].clone(), e.name == "SetItems",
                    ).map(Some);
                }
                visit_source(
                    vm,
                    args[1].clone(),
                    if rem { &keyty } else { &itemty },
                    |vm, entry| {
                        // Builder.AddRange calls the public Add/Remove for each
                        // yielded item. Enumerator callbacks may change the
                        // builder, its root and either comparer between items.
                        let (cmp, vcmp) = if builder && kind == Family::SortedDictionary {
                            root = tree::root(vm, this)?;
                            count = tree::count(vm, this)?;
                            (get(vm, this, KEY_COMPARER)?, get(vm, this, VALUE_COMPARER)?)
                        } else {
                            (cmp.clone(), vcmp.clone())
                        };
                        if rem {
                            null_item(vm, &entry, "key")?;
                            let (next, changed) =
                                remove(vm, root.clone(), &entry, ty, kind, &cmp, &vcmp)?;
                            root = next;
                            count = if builder && kind == Family::SortedDictionary {
                                tree::count(vm, this)?.wrapping_sub(i32::from(changed))
                            } else {
                                count - i32::from(changed)
                            };
                        } else {
                            let (k, _) = vm.ordered_pair_parts(&entry, &itemty)?;
                            null_item(vm, &k, "key")?;
                            let (next, delta, _) = add(
                                vm,
                                root.clone(),
                                entry,
                                ty,
                                kind,
                                &cmp,
                                &vcmp,
                                e.name == "SetItems",
                            )?;
                            root = next;
                            count = if builder && kind == Family::SortedDictionary {
                                tree::count(vm, this)?.wrapping_add(delta)
                            } else {
                                count + delta
                            };
                        }
                        if builder && (!hash_tree::hash_kind(kind) || rem) {
                            tree::commit(vm, this, root.clone(), count)?;
                        }
                        Ok(true)
                    },
                )?;
                if builder && (!hash_tree::hash_kind(kind) || rem) {
                    Ok(None)
                } else {
                    tree::publish(vm, this, ty, kind, builder, root, count)
                }
            }
            "Reverse" if kind == Family::SortedSet => {
                require(p.is_empty() && *r == en, e)?;
                tree_enum::reverse_view(vm, root, ty).map(Some)
            }
            "Union"
            | "UnionWith"
            | "Except"
            | "ExceptWith"
            | "Intersect"
            | "IntersectWith"
            | "SymmetricExcept"
            | "SymmetricExceptWith"
                if kind.set() =>
            {
                require(p == [en] && mutation, e)?;
                let name = e.name.trim_end_matches("With");
                if name != "Except" {
                    hash_builder_input(vm, this, kind, builder)?;
                }
                if kind == Family::SortedSet && name == "SymmetricExcept" {
                    return sorted_set::symmetric_difference(
                        vm,
                        this,
                        ty,
                        builder,
                        args[1].clone(),
                    );
                }
                null_item(vm, &args[1], "other")?;
                if kind == Family::SortedSet && name == "Union" && !builder {
                    return sorted_set::union(vm, this, ty, args[1].clone()).map(Some);
                }
                if hash_tree::hash_kind(kind) || name == "Intersect" {
                    return hash_set_operation(
                        vm,
                        this,
                        ty,
                        kind,
                        builder,
                        root,
                        count,
                        &cmp,
                        &vcmp,
                        name,
                        args[1].clone(),
                    );
                }
                // The remaining paths are Builder.UnionWith and Except /
                // ExceptWith. Sorted immutable Union and SymmetricExcept use
                // their dedicated bulk protocols above.
                visit_source(vm, args[1].clone(), &keyty, |vm, value| {
                    root = if name == "Union" {
                        add(vm, root.clone(), value, ty, kind, &cmp, &vcmp, false)?.0
                    } else {
                        remove(vm, root.clone(), &value, ty, kind, &cmp, &vcmp)?.0
                    };
                    if builder {
                        let n = size(vm, &root)?;
                        tree::commit(vm, this, root.clone(), n)?;
                    }
                    Ok(true)
                })?;
                count = size(vm, &root)?;
                if builder {
                    Ok(None)
                } else {
                    tree::publish(vm, this, ty, kind, builder, root, count)
                }
            }
            _ => Err(unsupported(e)),
        }
    })())
}
fn hash_builder_input(vm: &mut Runtime, this: &Value, kind: Family, builder: bool) -> VmResult<()> {
    if builder && kind == Family::HashSet && tree::count(vm, this)? < 0 {
        return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
    }
    Ok(())
}

fn comparer_change(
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
    let setter = e.name.starts_with("set_");
    let value = e.name == "set_ValueComparer";
    let keyty = ty.generic_args[0].clone();
    let valty = ty.generic_args.get(1).cloned().unwrap_or(keyty.clone());
    let keycmp = comparer_type(vm, &keyty, kind.sorted());
    let valcmp = comparer_type(vm, &valty, false);
    let own = own_type(vm, ty, kind);
    require(
        (setter && builder && *r == TypeHandle::builtin(1) || !setter && !builder && *r == own)
            && if value {
                kind.dictionary() && p == [valcmp.clone()]
            } else {
                p == [keycmp.clone()] || kind.dictionary() && p == [keycmp, valcmp]
            },
        e,
    )?;
    if setter {
        null_item(vm, &args[1], "value")?;
    }
    let before = get(vm, this, KEY_COMPARER)?;
    let before_value = get(vm, this, VALUE_COMPARER)?;
    let after = if value {
        before.clone()
    } else {
        effective_comparer(vm, &keyty, kind.sorted(), args[1].clone())?
    };
    let after_value = if value {
        effective_comparer(vm, &valty, false, args[1].clone())?
    } else if p.len() == 2 {
        effective_comparer(vm, &valty, false, args[2].clone())?
    } else {
        before_value.clone()
    };
    if before == after && before_value == after_value {
        return if setter {
            Ok(None)
        } else {
            Ok(Some(vm.deref(this)?))
        };
    }
    if kind == Family::SortedSet && !setter {
        return sorted_set::with_comparer(vm, this, &own, after).map(Some);
    }
    if kind == Family::SortedDictionary && !setter {
        return sorted_dictionary::with_comparers(vm, this, &own, after, after_value).map(Some);
    }
    let mut root = tree::root(vm, this)?;
    let mut count = tree::count(vm, this)?;
    if before != after {
        root = Value::Null;
        count = 0;
        let item = element(vm, ty, kind);
        visit_source(vm, vm.deref(this)?, &item, |vm, entry| {
            let item_value_comparer = if setter && kind == Family::SortedDictionary {
                get(vm, this, VALUE_COMPARER)?
            } else {
                after_value.clone()
            };
            let (next, delta, _) = add(
                vm,
                root.clone(),
                entry,
                ty,
                kind,
                &after,
                &item_value_comparer,
                false,
            )?;
            root = next;
            count += delta;
            Ok(true)
        })?;
    }
    if setter {
        put(vm, this, KEY_COMPARER, after)?;
        // KeyComparer rebuilds may reenter ValueComparer without changing the
        // enumeration version. Preserve that setter's side effect.
        if kind != Family::SortedDictionary || value {
            put(vm, this, VALUE_COMPARER, after_value)?;
        }
        if before != get(vm, this, KEY_COMPARER)? {
            // SortedDictionary's empty-root comparer setter preserves its
            // already cached wrapper; the CLR's Root setter only clears on
            // node-identity changes. Other builders explicitly clear first.
            if kind != Family::SortedDictionary {
                put(vm, this, CACHED, Value::Null)?;
            }
            tree::commit(vm, this, root, count)?;
        } else {
            put(vm, this, CACHED, Value::Null)?;
        }
        Ok(None)
    } else {
        tree::freeze(vm, &root)?;
        tree::wrap(vm, own, kind, root, count, after, after_value).map(Some)
    }
}
fn hash_set_operation(
    vm: &mut Runtime,
    this: &Value,
    ty: &TypeHandle,
    kind: Family,
    builder: bool,
    mut root: Value,
    mut count: i32,
    cmp: &Value,
    vcmp: &Value,
    name: &str,
    source: Value,
) -> VmResult<Option<Value>> {
    let itemty = ty.generic_args[0].clone();
    let original = root.clone();
    if name == "Union" || name == "Except" {
        visit_source(vm, source, &itemty, |vm, value| {
            if name == "Union" {
                let (next, delta, _) = add(vm, root.clone(), value, ty, kind, cmp, vcmp, false)?;
                root = next;
                count += delta;
            } else {
                let (next, changed) = remove(vm, root.clone(), &value, ty, kind, cmp, vcmp)?;
                root = next;
                count -= i32::from(changed);
            }
            Ok(true)
        })?;
    } else if name == "Intersect" {
        root = Value::Null;
        count = 0;
        visit_source(vm, source, &itemty, |vm, value| {
            let (found, _) = find(vm, original.clone(), &value, ty, kind, cmp)?;
            if !is_empty(&found) {
                let (next, delta, _) = add(vm, root.clone(), value, ty, kind, cmp, vcmp, false)?;
                root = next;
                count += delta;
            }
            Ok(true)
        })?;
    } else {
        let mut other = Value::Null;
        visit_source(vm, source, &itemty, |vm, value| {
            other = add(vm, other.clone(), value, ty, kind, cmp, vcmp, false)?.0;
            Ok(true)
        })?;
        tree::freeze(vm, &other)?;
        root = Value::Null;
        count = 0;
        for (from, except) in [(original.clone(), other.clone()), (other, original)] {
            let holder = tree::wrap(vm, ty.clone(), kind, from, 0, cmp.clone(), vcmp.clone())?;
            let state = snapshot(vm, &holder)?;
            for value in state.values {
                let (found, _) = find(vm, except.clone(), &value, ty, kind, cmp)?;
                if is_empty(&found) {
                    let (next, delta, _) = add(vm, root, value, ty, kind, cmp, vcmp, false)?;
                    root = next;
                    count += delta;
                }
            }
        }
    }
    tree::publish(vm, this, ty, kind, builder, root, count)
}
