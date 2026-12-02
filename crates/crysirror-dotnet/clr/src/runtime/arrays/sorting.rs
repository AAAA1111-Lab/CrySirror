use super::*;

pub(super) struct SortContext {
    keys: ObjectRef,
    items: Option<ObjectRef>,
    element: TypeHandle,
    comparer: Value,
    comparison: bool,
    nongeneric: bool,
}

impl Runtime {
    pub(super) fn arr_sort_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<Option<Value>> {
        let generic = e.method_args.len();
        let binary = e.name == "BinarySearch";
        if generic > if binary { 1 } else { 2 } || args.is_empty() {
            return Err(unsupported(e));
        }
        let element = e
            .method_args
            .first()
            .cloned()
            .unwrap_or_else(|| TypeHandle::builtin(28));
        let array_ty = self.builtin_type(ARRAY);
        let shape = if generic > 0 {
            Shape::Vector(element.clone())
        } else {
            Shape::Ty(array_ty.clone())
        };
        let pair = !binary
            && (generic == 2
                || generic == 0
                    && e.signature
                        .params
                        .get(1)
                        .is_some_and(|s| self.arr_shape(e, s, &Shape::Ty(array_ty.clone()))));
        let mut params = vec![shape];
        let mut cursor = 1;
        if pair {
            params.push(if generic == 2 {
                Shape::Vector(e.method_args[1].clone())
            } else {
                Shape::Ty(array_ty)
            });
            cursor += 1;
        }
        let ranged = matches!(e.signature.params.get(cursor), Some(TypeSig::I4))
            && (!binary || args.len() >= 4);
        if ranged {
            params.extend([ty(8), ty(8)]);
            cursor += 2;
        }
        let value_index = cursor;
        if binary {
            params.push(if generic > 0 {
                Shape::Ty(element.clone())
            } else {
                ty(28)
            });
            cursor += 1;
        }
        let mut comparison = false;
        let comparer = if args.len() == cursor + 1 {
            let comparer_ty = if generic > 0 {
                self.arr_type(
                    "System.Collections.Generic.IComparer`1",
                    std::slice::from_ref(&element),
                )
            } else {
                self.builtin_type("System.Collections.IComparer")
            };
            let comparison_ty =
                self.arr_type("System.Comparison`1", std::slice::from_ref(&element));
            if !binary
                && !ranged
                && !pair
                && generic == 1
                && e.signature
                    .params
                    .get(cursor)
                    .is_some_and(|s| self.arr_shape(e, s, &Shape::Ty(comparison_ty.clone())))
            {
                comparison = true;
                params.push(Shape::Ty(comparison_ty));
            } else {
                params.push(Shape::Ty(comparer_ty));
            }
            args[cursor].clone()
        } else if args.len() == cursor {
            Value::Null
        } else {
            return Err(unsupported(e));
        };
        if !self.arr_signature(
            e,
            args,
            false,
            generic,
            &params,
            &ty(if binary { 8 } else { 1 }),
        ) {
            return Err(unsupported(e));
        }
        let name = if pair || generic == 0 && !binary && ranged {
            "keys"
        } else {
            "array"
        };
        let info = self.arr_info(&args[0], name)?;
        if generic > 0 {
            self.arr_generic_info(&args[0], &element)?;
        }
        let items = if pair && !matches!(args[1], Value::Null) {
            Some(self.arr_info(&args[1], "items")?)
        } else {
            None
        };
        if !binary
            && generic == 0
            && (info.lengths.len() != 1 || items.as_ref().is_some_and(|i| i.lengths.len() != 1))
        {
            return Err(rank().into());
        }
        if items.as_ref().is_some_and(|i| i.lower[0] != info.lower[0]) {
            return Err(argument().into());
        }
        let range_at = if pair { 2 } else { 1 };
        let start = if ranged {
            i64::from(args[range_at].as_i32()?)
        } else {
            info.lower[0] as i64
        };
        let count = if ranged {
            i64::from(args[range_at + 1].as_i32()?)
        } else {
            info.len as i64
        };
        let (start, count) =
            self.arr_algorithm_range(&info, start, count, "index", "length", false)?;
        if items
            .as_ref()
            .is_some_and(|i| start > i.len || count > i.len - start)
        {
            return Err(argument().into());
        }
        if binary && info.lengths.len() != 1 {
            return Err(rank().into());
        }
        if comparison && matches!(comparer, Value::Null) {
            return Err(
                self.completion_parameter_error("System.ArgumentNullException", "comparison")
            );
        }
        let context = SortContext {
            keys: info.object,
            items: items.map(|i| i.object),
            element: if generic > 0 {
                element
            } else {
                info.element.clone()
            },
            comparer,
            comparison,
            nongeneric: generic == 0,
        };
        if binary {
            let result = self.with_exception_boundary(|rt| {
                let (mut low, mut high) = (start as i64, start as i64 + count as i64 - 1);
                while low <= high {
                    let mid = low + (high - low) / 2;
                    let v = rt.arr_get(info.object, mid as usize, &context.element)?;
                    let order = rt.arr_compare(&context, v, args[value_index].clone(), true)?;
                    if order == 0 {
                        return Ok((mid + info.lower[0] as i64) as i32);
                    }
                    if order < 0 {
                        low = mid + 1;
                    } else {
                        high = mid - 1;
                    }
                }
                Ok(!((low + info.lower[0] as i64) as i32))
            });
            return self
                .arr_wrap_comparison(result, false)
                .map(|i| Some(Value::I32(i)));
        }
        self.arr_sort_context(&context, start, count)?;
        Ok(None)
    }
    /// Sort a real managed vector in place. Collection builders use this entry
    /// so callback-visible writes and failure states share Array.Sort's engine.
    pub(crate) fn array_sort_in_place(
        &mut self,
        array: ObjectRef,
        element: TypeHandle,
        start: usize,
        count: usize,
        comparer: Value,
        comparison: bool,
    ) -> VmResult<()> {
        let info = self.arr_generic_info(&Value::Object(array), &element)?;
        if start > info.len || count > info.len - start {
            return Err(argument().into());
        }
        let context = SortContext {
            keys: array,
            items: None,
            element,
            comparer,
            comparison,
            nongeneric: false,
        };
        self.arr_sort_context(&context, start, count)
    }
    fn arr_sort_context(
        &mut self,
        context: &SortContext,
        start: usize,
        count: usize,
    ) -> VmResult<()> {
        // A comparer can resize its builder and collect, detaching this array
        // from the receiver. Keep both old storage and callback alive until the
        // entire sort (including managed exception wrapping) has completed.
        let mark = self.transient_roots.len();
        self.transient_roots.push(Value::Object(context.keys));
        self.transient_roots.push(context.comparer.clone());
        if let Some(items) = context.items {
            self.transient_roots.push(Value::Object(items));
        }
        let outcome = (|| {
            if count > 1 {
                let result = self.with_exception_boundary(|rt| {
                    let mut start = start;
                    let mut count = count;
                    if matches!(context.comparer, Value::Null)
                        && !context.comparison
                        && context.element.is_builtin()
                        && matches!(context.element.token, 12 | 13)
                    {
                        let mut first = start;
                        for i in start..start + count {
                            rt.arr_tick()?;
                            let value = rt.arr_get(context.keys, i, &context.element)?;
                            if matches!(value,Value::F32(v) if v.is_nan())
                                || matches!(value,Value::F64(v) if v.is_nan())
                            {
                                if i != first {
                                    rt.arr_swap(context.keys, context.items, i, first)?;
                                }
                                first += 1;
                            }
                        }
                        count -= first - start;
                        start = first;
                    }
                    if count > 1 {
                        rt.arr_intro_sort(
                            context,
                            start,
                            count,
                            2 * (usize::BITS - count.leading_zeros()) as usize,
                        )?;
                    }
                    Ok(())
                });
                self.arr_wrap_comparison(result, true)?;
            }
            Ok(())
        })();
        self.transient_roots.truncate(mark);
        outcome
    }
    pub(super) fn arr_compare(
        &mut self,
        c: &SortContext,
        left: Value,
        right: Value,
        binary: bool,
    ) -> VmResult<i32> {
        self.arr_tick()?;
        let mark = self.transient_roots.len();
        self.transient_roots.extend([left.clone(), right.clone()]);
        let result = (|| {
            if c.comparison {
                return Ok(self
                    .linq_delegate(c.comparer.clone(), &[left, right])?
                    .as_i32()?);
            }
            if !c.nongeneric {
                return self.linq_compare(&c.element, &left, &right, &c.comparer);
            }
            if matches!(c.comparer, Value::Null) {
                if let Some(storage) = self.enum_storage_type(&c.element)? {
                    let right = if binary {
                        if matches!(right, Value::Null) {
                            return Ok(1);
                        }
                        if self.value_type(&right)? != c.element {
                            return Err(managed(
                                "System.ArgumentException",
                                "Object must have the same enum type.",
                            )
                            .into());
                        }
                        self.unbox_for_type(right, &c.element)?
                    } else {
                        right
                    };
                    return self.linq_compare(&storage, &left, &right, &Value::Null);
                }
            }
            let left = self.box_for_type(left, &c.element)?;
            self.transient_roots.push(left.clone());
            let right = if binary {
                right
            } else {
                self.box_for_type(right, &c.element)?
            };
            self.transient_roots.push(right.clone());
            if matches!(c.comparer, Value::Null) {
                return self.linq_compare(&TypeHandle::builtin(28), &left, &right, &Value::Null);
            }
            Ok(self
                .linq_interface(
                    c.comparer.clone(),
                    "System.Collections.IComparer",
                    vec![],
                    "Compare",
                    vec![TypeSig::Object, TypeSig::Object],
                    TypeSig::I4,
                    &[left, right],
                )?
                .ok_or_else(|| invalid("IComparer returned void"))?
                .as_i32()?)
        })();
        self.transient_roots.truncate(mark);
        result
    }
    pub(super) fn arr_wrap_comparison<T>(
        &mut self,
        result: VmResult<T>,
        sort: bool,
    ) -> VmResult<T> {
        match result {
            Ok(v) => Ok(v),
            Err(error) => match self.normalize_trap(error) {
                Trap::Exception(inner) => {
                    if sort
                        && self.base_type_name(&self.object_type_data(self.heap.get(inner)?))?
                            == "System.IndexOutOfRangeException"
                    {
                        return Err(managed(
                            "System.ArgumentException",
                            "comparer produced inconsistent results",
                        )
                        .into());
                    }
                    let _root = self.heap.root(inner)?;
                    let ty = self.builtin_type("System.InvalidOperationException");
                    Err(Trap::Exception(self.heap.allocate(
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
    pub(super) fn arr_swap(
        &mut self,
        keys: ObjectRef,
        items: Option<ObjectRef>,
        a: usize,
        b: usize,
    ) -> Result<()> {
        if a == b {
            return Ok(());
        }
        let element = self.arr_info_object(keys)?.element;
        let left = self.arr_get(keys, a, &element)?;
        let right = self.arr_get(keys, b, &element)?;
        let pair = if let Some(items) = items {
            let t = self.arr_info_object(items)?.element;
            Some((
                items,
                self.arr_get(items, a, &t)?,
                self.arr_get(items, b, &t)?,
            ))
        } else {
            None
        };
        self.arr_put(keys, a, right)?;
        self.arr_put(keys, b, left)?;
        if let Some((items, left, right)) = pair {
            self.arr_put(items, a, right)?;
            self.arr_put(items, b, left)?;
        }
        Ok(())
    }
    pub(super) fn arr_sort_pair(
        &mut self,
        c: &SortContext,
        index: usize,
    ) -> Result<(Value, Option<Value>)> {
        let key = self.arr_get(c.keys, index, &c.element)?;
        let item = if let Some(items) = c.items {
            let element = self.arr_info_object(items)?.element;
            Some(self.arr_get(items, index, &element)?)
        } else {
            None
        };
        Ok((key, item))
    }
    pub(super) fn arr_sort_put(
        &mut self,
        c: &SortContext,
        index: usize,
        pair: (Value, Option<Value>),
    ) -> Result<()> {
        self.arr_put(c.keys, index, pair.0)?;
        if let (Some(array), Some(value)) = (c.items, pair.1) {
            self.arr_put(array, index, value)?;
        }
        Ok(())
    }
    pub(super) fn arr_swap_greater(&mut self, c: &SortContext, a: usize, b: usize) -> VmResult<()> {
        if a != b {
            let left = self.arr_get(c.keys, a, &c.element)?;
            let right = self.arr_get(c.keys, b, &c.element)?;
            if self.arr_compare(c, left, right, false)? > 0 {
                self.arr_swap(c.keys, c.items, a, b)?;
            }
        }
        Ok(())
    }
    pub(super) fn arr_intro_sort(
        &mut self,
        c: &SortContext,
        first: usize,
        mut count: usize,
        mut depth: usize,
    ) -> VmResult<()> {
        while count > 1 {
            if count <= 16 {
                if count == 2 {
                    return self.arr_swap_greater(c, first, first + 1);
                }
                if count == 3 {
                    self.arr_swap_greater(c, first, first + 1)?;
                    self.arr_swap_greater(c, first, first + 2)?;
                    return self.arr_swap_greater(c, first + 1, first + 2);
                }
                for i in 0..count - 1 {
                    let pair = self.arr_sort_pair(c, first + i + 1)?;
                    let mark = self.transient_roots.len();
                    self.transient_roots.push(pair.0.clone());
                    if let Some(item) = &pair.1 {
                        self.transient_roots.push(item.clone());
                    }
                    let result: VmResult<()> = (|| {
                        let mut j = i as isize;
                        while j >= 0 {
                            let key = self.arr_get(c.keys, first + j as usize, &c.element)?;
                            if self.arr_compare(c, pair.0.clone(), key, false)? >= 0 {
                                break;
                            }
                            let shift = self.arr_sort_pair(c, first + j as usize)?;
                            self.arr_sort_put(c, first + j as usize + 1, shift)?;
                            j -= 1;
                        }
                        self.arr_sort_put(c, (first as isize + j + 1) as usize, pair)?;
                        Ok(())
                    })();
                    self.transient_roots.truncate(mark);
                    result?;
                }
                return Ok(());
            }
            if depth == 0 {
                return self.arr_heap_sort(c, first, count);
            }
            depth -= 1;
            let pivot = self.arr_partition(c, first, count)?;
            self.arr_intro_sort(c, first + pivot + 1, count - pivot - 1, depth)?;
            count = pivot;
        }
        Ok(())
    }
    pub(super) fn arr_partition(
        &mut self,
        c: &SortContext,
        first: usize,
        count: usize,
    ) -> VmResult<usize> {
        let high = count - 1;
        let mid = high / 2;
        self.arr_swap_greater(c, first, first + mid)?;
        self.arr_swap_greater(c, first, first + high)?;
        self.arr_swap_greater(c, first + mid, first + high)?;
        let pivot = self.arr_get(c.keys, first + mid, &c.element)?;
        let mark = self.transient_roots.len();
        self.transient_roots.push(pivot.clone());
        let result = (|| {
            self.arr_swap(c.keys, c.items, first + mid, first + high - 1)?;
            let (mut left, mut right) = (0, high - 1);
            loop {
                loop {
                    left += 1;
                    if left >= count {
                        return Err(bounds().into());
                    }
                    let value = self.arr_get(c.keys, first + left, &c.element)?;
                    if self.arr_compare(c, value, pivot.clone(), false)? >= 0 {
                        break;
                    }
                }
                loop {
                    if right == 0 {
                        return Err(bounds().into());
                    }
                    right -= 1;
                    let value = self.arr_get(c.keys, first + right, &c.element)?;
                    if self.arr_compare(c, pivot.clone(), value, false)? >= 0 {
                        break;
                    }
                }
                if left >= right {
                    break;
                }
                self.arr_swap(c.keys, c.items, first + left, first + right)?;
            }
            if left != high - 1 {
                self.arr_swap(c.keys, c.items, first + left, first + high - 1)?;
            }
            Ok(left)
        })();
        self.transient_roots.truncate(mark);
        result
    }
    pub(super) fn arr_heap_sort(
        &mut self,
        c: &SortContext,
        first: usize,
        count: usize,
    ) -> VmResult<()> {
        for i in (1..=count / 2).rev() {
            self.arr_down_heap(c, first, i, count)?;
        }
        for i in (2..=count).rev() {
            self.arr_swap(c.keys, c.items, first, first + i - 1)?;
            self.arr_down_heap(c, first, 1, i - 1)?;
        }
        Ok(())
    }
    pub(super) fn arr_down_heap(
        &mut self,
        c: &SortContext,
        first: usize,
        mut i: usize,
        count: usize,
    ) -> VmResult<()> {
        let pair = self.arr_sort_pair(c, first + i - 1)?;
        let mark = self.transient_roots.len();
        self.transient_roots.push(pair.0.clone());
        if let Some(v) = &pair.1 {
            self.transient_roots.push(v.clone());
        }
        let result = (|| {
            while i <= count / 2 {
                let mut child = 2 * i;
                if child < count {
                    let a = self.arr_get(c.keys, first + child - 1, &c.element)?;
                    let b = self.arr_get(c.keys, first + child, &c.element)?;
                    if self.arr_compare(c, a, b, false)? < 0 {
                        child += 1;
                    }
                }
                let value = self.arr_get(c.keys, first + child - 1, &c.element)?;
                if self.arr_compare(c, pair.0.clone(), value, false)? >= 0 {
                    break;
                }
                let value = self.arr_sort_pair(c, first + child - 1)?;
                self.arr_sort_put(c, first + i - 1, value)?;
                i = child;
            }
            self.arr_sort_put(c, first + i - 1, pair)?;
            Ok(())
        })();
        self.transient_roots.truncate(mark);
        result
    }
}
