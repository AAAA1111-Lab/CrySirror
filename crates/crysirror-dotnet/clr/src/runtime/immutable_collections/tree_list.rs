use super::*;
use tree::{child, is_empty, item, size, LEFT, RIGHT};

pub(super) fn insert(
    vm: &mut Runtime,
    root: Value,
    index: i32,
    value: Value,
    ty: &TypeHandle,
    kind: Family,
) -> VmResult<Value> {
    charge(vm, 1)?;
    if is_empty(&root) {
        return tree::node(vm, ty, kind, value, Value::Null, Value::Null, false);
    }
    let left = child(vm, &root, LEFT)?;
    let n = size(vm, &left)?;
    let result = if index <= n {
        let next = insert(vm, left, index, value, ty, kind)?;
        tree::mutate(vm, &root, Some(next), None, None)?
    } else {
        let right = child(vm, &root, RIGHT)?;
        let next = insert(vm, right, index - n - 1, value, ty, kind)?;
        tree::mutate(vm, &root, None, Some(next), None)?
    };
    tree::balance(vm, result, false)
}
pub(super) fn replace(vm: &mut Runtime, root: Value, index: i32, value: Value) -> VmResult<Value> {
    charge(vm, 1)?;
    let left = child(vm, &root, LEFT)?;
    let n = size(vm, &left)?;
    if index == n {
        return tree::mutate(vm, &root, None, None, Some(value));
    }
    if index < n {
        let next = replace(vm, left, index, value)?;
        tree::mutate(vm, &root, Some(next), None, None)
    } else {
        let right = child(vm, &root, RIGHT)?;
        let next = replace(vm, right, index - n - 1, value)?;
        tree::mutate(vm, &root, None, Some(next), None)
    }
}
pub(super) fn remove(vm: &mut Runtime, root: Value, index: i32) -> VmResult<Value> {
    charge(vm, 1)?;
    let left = child(vm, &root, LEFT)?;
    let right = child(vm, &root, RIGHT)?;
    let n = size(vm, &left)?;
    let result = if index == n {
        if is_empty(&right) {
            return Ok(left);
        }
        if is_empty(&left) {
            return Ok(right);
        }
        let successor = tree::at(vm, right.clone(), 0)?;
        let next = remove(vm, right, 0)?;
        tree::mutate(vm, &successor, Some(left), Some(next), None)?
    } else if index < n {
        let next = remove(vm, left, index)?;
        tree::mutate(vm, &root, Some(next), None, None)?
    } else {
        let next = remove(vm, right, index - n - 1)?;
        tree::mutate(vm, &root, None, Some(next), None)?
    };
    tree::balance(vm, result, false)
}
fn range_insert(vm: &mut Runtime, root: Value, index: i32, extra: &Value) -> VmResult<Value> {
    charge(vm, 1)?;
    if is_empty(&root) {
        return Ok(extra.clone());
    }
    let left = child(vm, &root, LEFT)?;
    let n = size(vm, &left)?;
    let result = if index <= n {
        let next = range_insert(vm, left, index, extra)?;
        tree::mutate(vm, &root, Some(next), None, None)?
    } else {
        let right = child(vm, &root, RIGHT)?;
        let next = range_insert(vm, right, index - n - 1, extra)?;
        tree::mutate(vm, &root, None, Some(next), None)?
    };
    tree::balance(vm, result, true)
}
pub(super) fn push_left(vm: &Runtime, stack: &mut Vec<Value>, mut root: Value) -> Result<()> {
    while !is_empty(&root) {
        stack.push(root.clone());
        root = child(vm, &root, LEFT)?;
    }
    Ok(())
}
pub(super) fn search(
    vm: &mut Runtime,
    root: Value,
    target: &Value,
    ty: &TypeHandle,
    cmp: &Value,
) -> VmResult<Option<i32>> {
    let mut stack = Vec::new();
    push_left(vm, &mut stack, root)?;
    let mut index = 0;
    while let Some(node) = stack.pop() {
        let right = child(vm, &node, RIGHT)?;
        push_left(vm, &mut stack, right)?;
        vm.transient_roots.extend_from_slice(&stack);
        vm.transient_roots.push(node.clone());
        charge(vm, 1)?;
        let value = item(vm, &node)?;
        if vm.linq_equal(ty, target, &value, cmp)? {
            return Ok(Some(index));
        }
        index += 1;
    }
    Ok(None)
}
pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    p: &[TypeHandle],
    r: &TypeHandle,
    ty: &TypeHandle,
    builder: bool,
) -> Option<VmResult<Option<Value>>> {
    if let Some(result) = tree_list_read::call(vm, e, args, p, r, ty, builder) {
        return Some(result);
    }
    if !matches!(
        e.name.as_str(),
        "get_Item"
            | "ItemRef"
            | "set_Item"
            | "SetItem"
            | "Add"
            | "Insert"
            | "RemoveAt"
            | "Remove"
            | "Replace"
            | "AddRange"
            | "InsertRange"
            | "RemoveRange"
            | "RemoveAll"
            | "Reverse"
    ) {
        return None;
    }
    Some((|| {
        let this = &args[0];
        let kind = Family::List;
        let itemty = ty.generic_args[0].clone();
        let int = TypeHandle::builtin(8);
        let void = TypeHandle::builtin(1);
        let b = TypeHandle::builtin(2);
        let object = TypeHandle::builtin(28);
        let declared = vm.base_type_name(&e.owner)?;
        let ng = declared == "System.Collections.IList";
        let mutable = ng
            || declared == "System.Collections.Generic.IList`1"
            || declared == "System.Collections.Generic.ICollection`1";
        if !builder
            && mutable
            && matches!(
                e.name.as_str(),
                "Add" | "Insert" | "Remove" | "RemoveAt" | "set_Item"
            )
        {
            return Err(readonly());
        }
        let own = own_type(vm, ty, kind);
        let mutation = *r
            == if builder {
                void.clone()
            } else if declared.starts_with("System.Collections.Immutable.IImmutable") {
                e.owner.clone()
            } else {
                own
            };
        let scalar = if ng { object.clone() } else { itemty.clone() };
        let eq = comparer_type(vm, &itemty, false);
        let enumerable = generic(
            vm,
            "System.Collections.Generic.IEnumerable`1",
            &[itemty.clone()],
        );
        let mut root = tree::root(vm, this)?;
        vm.transient_roots.push(root.clone());
        let count = size(vm, &root)?;
        match e.name.as_str() {
            "get_Item" | "ItemRef" => {
                let address = e.name == "ItemRef";
                let ret = if address {
                    reference(vm, &itemty)?
                } else {
                    scalar
                };
                require(p == [int] && *r == ret, e)?;
                let index = bounds(vm, args[1].as_i32()?, count as usize, false, "index")?;
                let node = tree::at(vm, root, index as i32)?;
                if address {
                    tree::address(vm, &node, false)
                        .map(Some)
                        .map_err(Into::into)
                } else {
                    let value = item(vm, &node)?;
                    if ng {
                        vm.box_for_type(value, &itemty)
                            .map(Some)
                            .map_err(Into::into)
                    } else {
                        Ok(Some(value))
                    }
                }
            }
            "set_Item" | "SetItem" => {
                require(p == [int, scalar] && mutation, e)?;
                let index = bounds(vm, args[1].as_i32()?, count as usize, false, "index")?;
                let value = if ng {
                    vm.unbox_for_type(args[2].clone(), &itemty)?
                } else {
                    args[2].clone()
                };
                root = replace(vm, root, index as i32, value)?;
                tree::publish(vm, this, ty, kind, builder, root, count)
            }
            "Add" | "Insert" => {
                let add = e.name == "Add";
                require(
                    p == if add { vec![scalar] } else { vec![int, scalar] }
                        && (mutation || ng && add && builder && *r == TypeHandle::builtin(8)),
                    e,
                )?;
                let index = if add {
                    count
                } else {
                    bounds(vm, args[1].as_i32()?, count as usize, true, "index")? as i32
                };
                let offset = if add { 1 } else { 2 };
                let value = if ng {
                    vm.unbox_for_type(args[offset].clone(), &itemty)?
                } else {
                    args[offset].clone()
                };
                root = insert(vm, root, index, value, ty, kind)?;
                let result = tree::publish(vm, this, ty, kind, builder, root, count + 1)?;
                if ng && add && builder {
                    Ok(Some(Value::I32(count)))
                } else {
                    Ok(result)
                }
            }
            "RemoveAt" => {
                require(p == [int] && mutation, e)?;
                let index = bounds(vm, args[1].as_i32()?, count as usize, false, "index")?;
                root = remove(vm, root, index as i32)?;
                tree::publish(vm, this, ty, kind, builder, root, count - 1)
            }
            "AddRange" | "InsertRange" => {
                let insert = e.name == "InsertRange";
                require(
                    mutation
                        && p == if insert {
                            vec![int, enumerable]
                        } else {
                            vec![enumerable]
                        },
                    e,
                )?;
                let index = if insert {
                    bounds(vm, args[1].as_i32()?, count as usize, true, "index")? as i32
                } else {
                    count
                };
                let source = &args[if insert { 2 } else { 1 }];
                null_item(vm, source, "items")?;
                let actual = vm.value_type(source)?;
                let name = vm.base_type_name(&actual)?;
                let extra = if name == kind.name() {
                    tree::root(vm, source)?
                } else if name == kind.name().to_owned() + "+Builder" {
                    let s = tree::to_immutable(vm, source, &actual, kind)?;
                    tree::root(vm, &s)?
                } else {
                    let items = values_from(vm, source.clone(), &itemty)?;
                    tree::from_ordered(vm, ty, kind, &items)?
                };
                let next_count = count
                    .checked_add(size(vm, &extra)?)
                    .ok_or_else(|| Error::ResourceLimit("AVL count".into()))?;
                root = range_insert(vm, root, index, &extra)?;
                tree::publish(vm, this, ty, kind, builder, root, next_count)
            }
            "Remove" | "Replace" => {
                let rep = e.name == "Replace";
                let n = if rep { 2 } else { 1 };
                require(
                    p.len() >= n
                        && p.len() <= n + 1
                        && p[..n].iter().all(|t| *t == scalar)
                        && (p.len() == n || p[n] == eq)
                        && (mutation || !rep && builder && *r == b),
                    e,
                )?;
                let target = if ng {
                    match vm.unbox_for_type(args[1].clone(), &itemty) {
                        Ok(x) => x,
                        Err(_) => return Ok(None),
                    }
                } else {
                    args[1].clone()
                };
                let cmp = args.get(n + 1).cloned().unwrap_or(Value::Null);
                let found = search(vm, root.clone(), &target, &itemty, &cmp)?;
                if let Some(index) = found {
                    root = if rep {
                        replace(vm, root, index, args[2].clone())?
                    } else {
                        remove(vm, root, index)?
                    };
                } else if rep {
                    return Err(parameter(vm, "System.ArgumentException", "oldValue"));
                }
                if builder && found.is_none() {
                    return Ok(if *r == b { boolean(false) } else { None });
                }
                let result = tree::publish(
                    vm,
                    this,
                    ty,
                    kind,
                    builder,
                    root,
                    count - i32::from(!rep && found.is_some()),
                )?;
                if builder && *r == b {
                    Ok(boolean(found.is_some()))
                } else {
                    Ok(result)
                }
            }
            "RemoveRange" => {
                require(mutation, e)?;
                if p == [int.clone(), int] {
                    let (index, n) =
                        range(vm, args[1].as_i32()?, args[2].as_i32()?, count as usize)?;
                    for _ in 0..n {
                        root = remove(vm, root, index as i32)?;
                        if builder {
                            let c = size(vm, &root)?;
                            tree::commit(vm, this, root.clone(), c)?;
                        }
                    }
                } else {
                    require(p == [enumerable.clone()] || p == [enumerable, eq], e)?;
                    let cmp = args.get(2).cloned().unwrap_or(Value::Null);
                    visit_source(vm, args[1].clone(), &itemty, |vm, value| {
                        if let Some(index) = search(vm, root.clone(), &value, &itemty, &cmp)? {
                            root = remove(vm, root.clone(), index)?;
                            if builder {
                                let c = size(vm, &root)?;
                                tree::commit(vm, this, root.clone(), c)?;
                            }
                        }
                        Ok(true)
                    })?;
                }
                if builder {
                    Ok(None)
                } else {
                    let c = size(vm, &root)?;
                    tree::publish(vm, this, ty, kind, false, root, c)
                }
            }
            "RemoveAll" => {
                let predicate = generic(vm, "System.Predicate`1", &[itemty]);
                require(
                    p == [predicate] && if builder { *r == int } else { mutation },
                    e,
                )?;
                null_item(vm, &args[1], "match")?;
                let mut index = 0;
                let mut stack = Vec::new();
                push_left(vm, &mut stack, root.clone())?;
                while let Some(node) = stack.pop() {
                    let right = child(vm, &node, RIGHT)?;
                    push_left(vm, &mut stack, right)?;
                    vm.transient_roots.extend_from_slice(&stack);
                    vm.transient_roots.push(node.clone());
                    let value = item(vm, &node)?;
                    if vm.linq_delegate(args[1].clone(), &[value])?.as_i32()? != 0 {
                        root = remove(vm, root, index)?;
                        vm.transient_roots.push(root.clone());
                        stack.clear();
                        let mut node = root.clone();
                        let mut skip = index;
                        while !is_empty(&node) {
                            let left = child(vm, &node, LEFT)?;
                            let n = size(vm, &left)?;
                            if skip <= n {
                                stack.push(node.clone());
                                if skip == n {
                                    break;
                                }
                                node = left;
                            } else {
                                skip -= n + 1;
                                node = child(vm, &node, RIGHT)?;
                            }
                        }
                    } else {
                        index += 1;
                    }
                }
                let after = size(vm, &root)?;
                let result = tree::publish(vm, this, ty, kind, builder, root, after)?;
                if builder {
                    Ok(Some(Value::I32(count - after)))
                } else {
                    Ok(result)
                }
            }
            "Reverse" => {
                require(mutation && (p.is_empty() || p == [int.clone(), int]), e)?;
                let (mut index, n) = if p.is_empty() {
                    (0, count as usize)
                } else {
                    range(vm, args[1].as_i32()?, args[2].as_i32()?, count as usize)?
                };
                let mut last = index + n;
                while index + 1 < last {
                    last -= 1;
                    let a = tree::at(vm, root.clone(), index as i32)?;
                    let z = tree::at(vm, root.clone(), last as i32)?;
                    let av = item(vm, &a)?;
                    let zv = item(vm, &z)?;
                    root = replace(vm, root, last as i32, av)?;
                    root = replace(vm, root, index as i32, zv)?;
                    index += 1;
                }
                tree::publish(vm, this, ty, kind, builder, root, count)
            }
            _ => Err(unsupported(e)),
        }
    })())
}
