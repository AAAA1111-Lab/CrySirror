//! Node traversal is observable when a callback edits an unfrozen builder.
//! Keep the captured cursor/remaining count, not a flattened value snapshot.
use super::*;
fn binary(
    vm: &mut Runtime,
    root: Value,
    index: i32,
    count: i32,
    wanted: &Value,
    ty: &TypeHandle,
    cmp: &Value,
) -> VmResult<i32> {
    charge(vm, 1)?;
    if tree::is_empty(&root) || count <= 0 {
        return Ok(!index);
    }
    let left = tree::child(vm, &root, tree::LEFT)?;
    let n = tree::size(vm, &left)?;
    if i64::from(index) + i64::from(count) <= i64::from(n) {
        return binary(vm, left, index, count, wanted, ty, cmp);
    }
    if index > n {
        let right = tree::child(vm, &root, tree::RIGHT)?;
        let result = binary(vm, right, index - n - 1, count, wanted, ty, cmp)?;
        return Ok(if result < 0 {
            result - (n + 1)
        } else {
            result + n + 1
        });
    }
    vm.transient_roots.push(root.clone());
    let value = tree::item(vm, &root)?;
    let order = vm.linq_compare(ty, wanted, &value, cmp)?;
    if order == 0 {
        Ok(n)
    } else if order > 0 {
        let adjusted = count - (n - index) - 1;
        let right = tree::child(vm, &root, tree::RIGHT)?;
        let result = if adjusted < 0 {
            -1
        } else {
            binary(vm, right, 0, adjusted, wanted, ty, cmp)?
        };
        Ok(if result < 0 {
            result - (n + 1)
        } else {
            result + n + 1
        })
    } else if index == n {
        Ok(!index)
    } else {
        let left = tree::child(vm, &root, tree::LEFT)?;
        binary(vm, left, index, count, wanted, ty, cmp)
    }
}
fn contains(vm: &mut Runtime, root: Value, wanted: &Value, ty: &TypeHandle) -> VmResult<bool> {
    if tree::is_empty(&root) {
        return Ok(false);
    }
    charge(vm, 1)?;
    vm.transient_roots.push(root.clone());
    let value = tree::item(vm, &root)?;
    if vm.linq_equal(ty, wanted, &value, &Value::Null)? {
        return Ok(true);
    }
    let left = tree::child(vm, &root, tree::LEFT)?;
    if contains(vm, left, wanted, ty)? {
        return Ok(true);
    }
    let right = tree::child(vm, &root, tree::RIGHT)?;
    contains(vm, right, wanted, ty)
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
    let name = e.name.as_str();
    if !matches!(
        name,
        "Contains"
            | "IndexOf"
            | "LastIndexOf"
            | "BinarySearch"
            | "Exists"
            | "TrueForAll"
            | "Find"
            | "FindLast"
            | "FindAll"
            | "FindIndex"
            | "FindLastIndex"
            | "ForEach"
            | "GetRange"
    ) {
        return None;
    }
    Some((|| {
        let this = &args[0];
        let item = ty.generic_args[0].clone();
        let int = TypeHandle::builtin(8);
        let boolty = TypeHandle::builtin(2);
        let object = TypeHandle::builtin(28);
        let root = tree::root(vm, this)?;
        vm.transient_roots.push(root.clone());
        let len = tree::size(vm, &root)?;
        let declared = vm.base_type_name(&e.owner)?;
        let ng = declared == "System.Collections.IList";
        if name == "GetRange" {
            let own = own_type(vm, ty, Family::List);
            require(p == [int.clone(), int.clone()] && *r == own, e)?;
            let (start, count) = range(vm, args[1].as_i32()?, args[2].as_i32()?, len as usize)?;
            let cursor = tree_enum::range_cursor(
                vm,
                root,
                Value::Null,
                ty,
                start as i32,
                count as i32,
                false,
            )?;
            let result = (|| {
                let mut items = Vec::new();
                while tree_enum::advance(vm, &cursor, Family::List)? {
                    items.push(tree_enum::current(vm, &cursor)?);
                }
                if items.is_empty() {
                    empty(vm, &own, Family::List).map(Some)
                } else {
                    make(vm, own, Family::List, items, Value::Null, Value::Null).map(Some)
                }
            })();
            return vm.complete_with_cleanup(result, std::slice::from_ref(&cursor), |vm| {
                tree_enum::dispose(vm, &cursor)
            });
        }
        if name == "BinarySearch" {
            let cmp = comparer_type(vm, &item, true);
            require(*r == int, e)?;
            let (index, count, value, comparer) = if p == [item.clone()] {
                (0, len, args[1].clone(), Value::Null)
            } else if p == [item.clone(), cmp.clone()] {
                (0, len, args[1].clone(), args[2].clone())
            } else if p == [int.clone(), int.clone(), item.clone(), cmp]
                || p == [int.clone(), int.clone(), item.clone()]
            {
                (
                    args[1].as_i32()?,
                    args[2].as_i32()?,
                    args[3].clone(),
                    args.get(4).cloned().unwrap_or(Value::Null),
                )
            } else {
                return Err(unsupported(e));
            };
            if index < 0 {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "index"));
            }
            if count < 0 {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
            }
            return binary(vm, root, index, count, &value, &item, &comparer)
                .map(|n| Some(Value::I32(n)));
        }
        if matches!(name, "Contains" | "IndexOf" | "LastIndexOf") {
            let reverse = name == "LastIndexOf";
            let is_contains = name == "Contains";
            let eq = comparer_type(vm, &item, false);
            require(
                !p.is_empty()
                    && p[0] == if ng { object } else { item.clone() }
                    && *r == if is_contains { boolty } else { int.clone() },
                e,
            )?;
            if is_contains {
                require(p.len() == 1, e)?;
            }
            let wanted = if ng {
                match vm.unbox_for_type(args[1].clone(), &item) {
                    Ok(v) => v,
                    Err(_) => return Ok(Some(Value::I32(if is_contains { 0 } else { -1 }))),
                }
            } else {
                args[1].clone()
            };
            if is_contains && !builder {
                return contains(vm, root, &wanted, &item).map(boolean);
            }
            let mut start = if reverse { len - 1 } else { 0 };
            let mut count = len;
            let mut cmp = Value::Null;
            let mut integers = 0;
            for (offset, param) in p.iter().enumerate().skip(1) {
                if *param == int {
                    integers += 1;
                    if integers == 1 {
                        start = args[offset + 1].as_i32()?;
                        count = if reverse { start + 1 } else { len - start };
                    } else if integers == 2 {
                        count = args[offset + 1].as_i32()?;
                    } else {
                        return Err(unsupported(e));
                    }
                } else if *param == eq && offset + 1 == p.len() {
                    cmp = args[offset + 1].clone();
                } else {
                    return Err(unsupported(e));
                }
            }
            if reverse && len == 0 && integers == 0 {
                return Ok(Some(Value::I32(-1)));
            }
            if start < 0 {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "index"));
            }
            if count < 0 || count > len {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
            }
            if reverse {
                if i64::from(start) - i64::from(count) + 1 < 0 {
                    return Err(managed("System.ArgumentException", "invalid reverse range").into());
                }
            } else if i64::from(start) + i64::from(count) > i64::from(len) {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
            }
            let cursor = tree_enum::range_cursor(vm, root, Value::Null, ty, start, count, reverse)?;
            let result = (|| {
                let mut index = start;
                while tree_enum::advance(vm, &cursor, Family::List)? {
                    let value = tree_enum::current(vm, &cursor)?;
                    if vm.linq_equal(&item, &wanted, &value, &cmp)? {
                        return Ok(Some(Value::I32(if is_contains { 1 } else { index })));
                    }
                    index += if reverse { -1 } else { 1 };
                }
                Ok(Some(Value::I32(if is_contains { 0 } else { -1 })))
            })();
            return vm.complete_with_cleanup(result, std::slice::from_ref(&cursor), |vm| {
                tree_enum::dispose(vm, &cursor)
            });
        }
        let for_each = name == "ForEach";
        let predicate = generic(
            vm,
            if for_each {
                "System.Action`1"
            } else {
                "System.Predicate`1"
            },
            &[item.clone()],
        );
        let indexed = name == "FindIndex" || name == "FindLastIndex";
        let reverse = name == "FindLast" || name == "FindLastIndex";
        require(
            if indexed {
                p.len() >= 1
                    && p.len() <= 3
                    && p.last() == Some(&predicate)
                    && p[..p.len() - 1].iter().all(|t| *t == int)
                    && *r == int
            } else {
                p == [predicate]
            },
            e,
        )?;
        let delegate = args[p.len()].clone();
        null_item(vm, &delegate, if for_each { "action" } else { "match" })?;
        let mut start = if reverse { len - 1 } else { 0 };
        let mut count = len;
        if indexed && p.len() >= 2 {
            start = args[1].as_i32()?;
            count = if reverse { start + 1 } else { len - start };
        }
        if indexed && p.len() == 3 {
            count = args[2].as_i32()?;
        }
        if indexed {
            if p.len() == 1 && len == 0 {
                return Ok(Some(Value::I32(-1)));
            }
            if start < 0 || start > len || reverse && start == len && len > 0 {
                return Err(parameter(
                    vm,
                    "System.ArgumentOutOfRangeException",
                    "startIndex",
                ));
            }
            if count < 0
                || count > len
                || !reverse && i64::from(start) + i64::from(count) > i64::from(len)
            {
                return Err(parameter(vm, "System.ArgumentOutOfRangeException", "count"));
            }
            if reverse && i64::from(start) - i64::from(count) + 1 < 0 {
                return Err(parameter(
                    vm,
                    "System.ArgumentOutOfRangeException",
                    "startIndex",
                ));
            }
        }
        let own = own_type(vm, ty, Family::List);
        require(
            *r == if indexed {
                int.clone()
            } else if for_each {
                TypeHandle::builtin(1)
            } else if matches!(name, "Exists" | "TrueForAll") {
                boolty
            } else if name == "FindAll" {
                own.clone()
            } else {
                item.clone()
            },
            e,
        )?;
        let owner = if for_each && builder {
            vm.deref(this)?
        } else {
            Value::Null
        };
        let cursor = tree_enum::range_cursor(vm, root, owner, ty, start, count, reverse)?;
        let result = (|| {
            let mut index = start;
            let mut found = Vec::new();
            while tree_enum::advance(vm, &cursor, Family::List)? {
                let value = tree_enum::current(vm, &cursor)?;
                vm.transient_roots.push(value.clone());
                if for_each {
                    sequence::action_delegate(vm, delegate.clone(), value)?;
                    continue;
                }
                let yes = vm
                    .linq_delegate(delegate.clone(), std::slice::from_ref(&value))?
                    .as_i32()?
                    != 0;
                if yes {
                    if indexed {
                        return Ok(Some(Value::I32(index)));
                    }
                    match name {
                        "Exists" => return Ok(boolean(true)),
                        "Find" => return Ok(Some(value)),
                        "FindLast" => return tree_enum::current(vm, &cursor).map(Some),
                        "FindAll" => found.push(value),
                        _ => {}
                    }
                } else if name == "TrueForAll" {
                    return Ok(boolean(false));
                }
                index += if reverse { -1 } else { 1 };
            }
            if indexed {
                Ok(Some(Value::I32(-1)))
            } else {
                match name {
                    "ForEach" => Ok(None),
                    "Exists" => Ok(boolean(false)),
                    "TrueForAll" => Ok(boolean(true)),
                    "FindAll" => {
                        if found.is_empty() {
                            empty(vm, &own, Family::List).map(Some)
                        } else {
                            make(vm, own, Family::List, found, Value::Null, Value::Null).map(Some)
                        }
                    }
                    _ => Ok(Some(vm.default_value(&item)?)),
                }
            }
        })();
        vm.complete_with_cleanup(result, std::slice::from_ref(&cursor), |vm| {
            tree_enum::dispose(vm, &cursor)
        })
    })())
}
