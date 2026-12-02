use super::*;
impl Runtime {
    pub(super) fn list_index_of(
        &mut self,
        data: ObjectRef,
        element: &TypeHandle,
        value: &Value,
        start: usize,
        length: usize,
        reverse: bool,
    ) -> VmResult<i32> {
        let _data_root = self.heap.root(data)?;
        for offset in 0..length {
            self.list_tick()?;
            let at = if reverse {
                start - offset
            } else {
                start + offset
            };
            let item = self.list_at(data, at)?;
            if self.linq_equal(element, &item, value, &Value::Null)? {
                return Ok(at as i32);
            }
        }
        Ok(-1)
    }
    fn list_range(&mut self, object: ObjectRef, index: i32, length: i32) -> VmResult<(usize, usize)> {
        if index < 0 {
            return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "index"));
        }
        if length < 0 {
            return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "count"));
        }
        let size = self.list_storage(object)?.1;
        if index as usize > size || length as usize > size - index as usize {
            return Err(argument("Offset and length were out of bounds.").into());
        }
        Ok((index as usize, length as usize))
    }
    fn list_predicate(&mut self, predicate: &Value, value: Value) -> VmResult<bool> {
        Ok(self.linq_delegate(predicate.clone(), &[value])?.as_i32()? != 0)
    }
    pub(super) fn list_algorithm_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        object: ObjectRef,
        ty: &TypeHandle,
    ) -> VmResult<Option<Value>> {
        let element = &ty.generic_args[0];
        let void = TypeHandle::builtin(1);
        let int = TypeHandle::builtin(8);
        match e.name.as_str() {
            "IndexOf" | "LastIndexOf" => {
                let reverse = e.name == "LastIndexOf";
                let mut params = vec![element.clone()];
                for _ in 2..args.len() {
                    params.push(int.clone());
                }
                if !(2..=4).contains(&args.len()) || !self.list_signature(e, args, &params, &int, 0)
                {
                    return Err(unsupported(e));
                }
                let (data, size) = self.list_storage(object)?;
                let start = if args.len() > 2 {
                    args[2].as_i32()?
                } else if reverse {
                    size as i32 - 1
                } else {
                    0
                };
                let length = if args.len() > 3 {
                    args[3].as_i32()?
                } else if reverse {
                    start.wrapping_add(1)
                } else {
                    (size as i32).wrapping_sub(start)
                };
                // Array.LastIndexOf over an empty List returns -1 before
                // index/count checks, matching the selected CoreCLR 8 route.
                if reverse && size == 0 {
                    return Ok(Some(Value::I32(-1)));
                }
                if reverse {
                    if start < 0 || start as usize >= size {
                        return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "index"));
                    }
                    if length < 0 || length > start + 1 {
                        return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "count"));
                    }
                } else {
                    // List checks its upper bound and explicit count before
                    // Array.IndexOf validates a negative startIndex.
                    if start > size as i32 {
                        return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "index"));
                    }
                    if args.len() == 4
                        && (length < 0 || (start as i64 + length as i64) > size as i64)
                    {
                        return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "count"));
                    }
                    if start < 0 {
                        return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "startIndex"));
                    }
                }
                self.list_index_of(
                    data,
                    element,
                    &args[1],
                    start as usize,
                    length as usize,
                    reverse,
                )
                .map(|v| Some(Value::I32(v)))
            }
            "BinarySearch" => {
                let comparer_type = self.list_type(
                    "System.Collections.Generic.IComparer`1",
                    std::slice::from_ref(element),
                );
                let params = match args.len() {
                    2 => vec![element.clone()],
                    3 => vec![element.clone(), comparer_type],
                    5 => vec![int.clone(), int.clone(), element.clone(), comparer_type],
                    _ => return Err(unsupported(e)),
                };
                if !self.list_signature(e, args, &params, &int, 0) {
                    return Err(unsupported(e));
                }
                let (index, length) = if args.len() == 5 {
                    self.list_range(object, args[1].as_i32()?, args[2].as_i32()?)?
                } else {
                    (0, self.list_storage(object)?.1)
                };
                let value = &args[if args.len() == 5 { 3 } else { 1 }];
                let comparer = if args.len() == 2 {
                    Value::Null
                } else {
                    args.last().unwrap().clone()
                };
                let data = self.list_data(object)?;
                let _data_root = self.heap.root(data)?;
                let found = self.with_exception_boundary(|rt| {
                    let (mut low, mut high) = (index as i64, index as i64 + length as i64 - 1);
                    while low <= high {
                        let mid = low + (high - low) / 2;
                        let candidate = rt.list_at(data, mid as usize)?;
                        let order = rt.list_compare_values(
                            element,
                            candidate,
                            value.clone(),
                            &comparer,
                            false,
                        )?;
                        if order == 0 {
                            return Ok(mid as i32);
                        }
                        if order < 0 {
                            low = mid + 1
                        } else {
                            high = mid - 1
                        }
                    }
                    Ok(!(low as i32))
                });
                self.list_wrap_comparison(found)
                    .map(|v| Some(Value::I32(v)))
            }
            "Reverse" => {
                let params = if args.len() == 1 {
                    vec![]
                } else {
                    vec![int.clone(), int]
                };
                if !self.list_signature(e, args, &params, &void, 0) {
                    return Err(unsupported(e));
                }
                let (index, length) = if args.len() == 1 {
                    (0, self.list_storage(object)?.1)
                } else {
                    self.list_range(object, args[1].as_i32()?, args[2].as_i32()?)?
                };
                let data = self.list_data(object)?;
                for offset in 0..length / 2 {
                    self.list_swap(data, index + offset, index + length - 1 - offset)?;
                }
                self.list_bump(object)?;
                Ok(None)
            }
            "Sort" => {
                let comparer_type = self.list_type(
                    "System.Collections.Generic.IComparer`1",
                    std::slice::from_ref(element),
                );
                let comparison_type =
                    self.list_type("System.Comparison`1", std::slice::from_ref(element));
                let comparison = args.len() == 2
                    && self.list_signature(
                        e,
                        args,
                        std::slice::from_ref(&comparison_type),
                        &void,
                        0,
                    );
                let params = if comparison {
                    vec![comparison_type]
                } else {
                    match args.len() {
                        1 => vec![],
                        2 => vec![comparer_type],
                        4 => vec![int.clone(), int, comparer_type],
                        _ => return Err(unsupported(e)),
                    }
                };
                if !self.list_signature(e, args, &params, &void, 0) {
                    return Err(unsupported(e));
                }
                let comparer = if args.len() == 1 {
                    Value::Null
                } else {
                    args.last().unwrap().clone()
                };
                if comparison && matches!(comparer, Value::Null) {
                    return Err(self.completion_parameter_error("System.ArgumentNullException", "comparison"));
                }
                let (index, length) = if args.len() == 4 {
                    self.list_range(object, args[1].as_i32()?, args[2].as_i32()?)?
                } else {
                    (0, self.list_storage(object)?.1)
                };
                if length > 1 {
                    let data = self.list_data(object)?;
                    let _data_root = self.heap.root(data)?;
                    self.array_sort_in_place(data, element.clone(), index, length, comparer, comparison)?;
                }
                self.list_bump(object)?;
                Ok(None)
            }
            "ForEach" => {
                let action_type = self.list_type("System.Action`1", std::slice::from_ref(element));
                if !self.list_signature(e, args, &[action_type], &void, 0) {
                    return Err(unsupported(e));
                }
                if matches!(args[1], Value::Null) {
                    return Err(self.completion_parameter_error("System.ArgumentNullException", "action"));
                }
                let version = self.list_number(object, VERSION)?;
                let mut at = 0;
                while at < self.list_storage(object)?.1 {
                    self.list_tick()?;
                    if version != self.list_number(object, VERSION)? {
                        break;
                    }
                    let value = self.list_at(self.list_data(object)?, at)?;
                    self.linq_interface(
                        args[1].clone(),
                        "System.Action`1",
                        vec![element.clone()],
                        "Invoke",
                        vec![TypeSig::Var(0)],
                        TypeSig::Void,
                        &[value],
                    )?;
                    at += 1;
                }
                if version != self.list_number(object, VERSION)? {
                    return Err(modified().into());
                }
                Ok(None)
            }
            "ConvertAll" => {
                if e.method_args.len() != 1 {
                    return Err(unsupported(e));
                }
                let output = e.method_args[0].clone();
                let converter_type =
                    self.list_type("System.Converter`2", &[element.clone(), output.clone()]);
                let output_list = self.list_type(LIST, std::slice::from_ref(&output));
                if !self.list_signature(e, args, &[converter_type], &output_list, 1) {
                    return Err(unsupported(e));
                }
                if matches!(args[1], Value::Null) {
                    return Err(self.completion_parameter_error("System.ArgumentNullException", "converter"));
                }
                let size = self.list_storage(object)?.1;
                let result = self.list_new_values(&output_list, vec![], size)?;
                let _root = self.heap.root(result)?;
                let destination = self.list_data(result)?;
                let mut at = 0;
                while at < self.list_storage(object)?.1 {
                    self.list_tick()?;
                    let value = self.list_at(self.list_data(object)?, at)?;
                    let mapped = self.linq_delegate(args[1].clone(), &[value])?;
                    if !self.value_fits(&mapped, &output)? {
                        return Err(invalid("Converter result type mismatch").into());
                    }
                    self.list_set(destination, at, mapped)?;
                    at += 1;
                }
                self.list_put(
                    result,
                    COUNT,
                    Value::I32(count(self.list_storage(object)?.1)?),
                )?;
                Ok(Some(Value::Object(result)))
            }
            "Exists" | "Find" | "FindLast" | "FindAll" | "TrueForAll" | "RemoveAll"
            | "FindIndex" | "FindLastIndex" => self.list_predicate_api(e, args, object, ty),
            _ => Err(unsupported(e)),
        }
    }
    fn list_predicate_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        object: ObjectRef,
        ty: &TypeHandle,
    ) -> VmResult<Option<Value>> {
        let element = &ty.generic_args[0];
        let predicate_type = self.list_type("System.Predicate`1", std::slice::from_ref(element));
        let int = TypeHandle::builtin(8);
        let boolean_type = TypeHandle::builtin(2);
        let indexed = matches!(e.name.as_str(), "FindIndex" | "FindLastIndex");
        let reverse = matches!(e.name.as_str(), "FindLast" | "FindLastIndex");
        let mut params = vec![];
        if indexed {
            for _ in 2..args.len() {
                params.push(int.clone());
            }
        }
        params.push(predicate_type);
        let result_type = match e.name.as_str() {
            "Exists" | "TrueForAll" => &boolean_type,
            "Find" | "FindLast" => element,
            "FindAll" => ty,
            _ => &int,
        };
        if !(2..=if indexed { 4 } else { 2 }).contains(&args.len())
            || !self.list_signature(e, args, &params, result_type, 0)
        {
            return Err(unsupported(e));
        }
        let predicate = args.last().unwrap();
        // FindLastIndex validates its callback before the index/count window;
        // FindIndex performs the range checks first.
        if e.name == "FindLastIndex" && matches!(predicate, Value::Null) {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "match"));
        }
        let size = self.list_storage(object)?.1;
        let mut start = if reverse { size as i32 - 1 } else { 0 };
        let mut length = size as i32;
        if indexed {
            if args.len() >= 3 {
                start = args[1].as_i32()?;
                length = if reverse {
                    start.wrapping_add(1)
                } else {
                    (size as i32).wrapping_sub(start)
                };
            }
            if args.len() == 4 {
                length = args[2].as_i32()?;
            }
            if reverse {
                if size == 0 {
                    if start != -1 {
                        return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "startIndex"));
                    }
                } else if start < 0 || start as usize >= size {
                    return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "startIndex"));
                }
                if length < 0 || length > start + 1 {
                    return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "count"));
                }
            } else {
                if start < 0 || start as usize > size {
                    return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "startIndex"));
                }
                if length < 0 || length as usize > size - start as usize {
                    return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "count"));
                }
            }
        }
        if matches!(predicate, Value::Null) {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "match"));
        }
        if e.name == "RemoveAll" {
            return self
                .list_remove_all(object, ty, predicate)
                .map(|n| Some(Value::I32(n)));
        }
        let found_list = if e.name == "FindAll" {
            Some(self.list_new_values(ty, vec![], 0)?)
        } else {
            None
        };
        let _found_root = found_list
            .map(|object| self.heap.root(object))
            .transpose()?;
        let mut offset = 0i32;
        loop {
            let at = if reverse {
                start - offset
            } else {
                start + offset
            };
            let done = if indexed || reverse {
                offset >= length
            } else {
                at as usize >= self.list_storage(object)?.1
            };
            if done {
                break;
            }
            self.list_tick()?;
            let value = self.list_at(self.list_data(object)?, at as usize)?;
            let mark = self.transient_roots.len();
            self.transient_roots.push(value.clone());
            let matched = self.list_predicate(predicate, value.clone());
            self.transient_roots.truncate(mark);
            let matched = matched?;
            if matched {
                if let Some(list) = found_list {
                    let size = self.list_storage(list)?.1;
                    self.list_insert_one(list, ty, size, value)?;
                } else if e.name == "Exists" {
                    return Ok(boolean(true));
                } else if indexed {
                    return Ok(Some(Value::I32(at)));
                } else if e.name != "TrueForAll" {
                    return Ok(Some(value));
                }
            } else if e.name == "TrueForAll" {
                return Ok(boolean(false));
            }
            offset += 1;
        }
        Ok(Some(if let Some(list) = found_list {
            Value::Object(list)
        } else if indexed {
            Value::I32(-1)
        } else if e.name == "Exists" {
            Value::I32(0)
        } else if e.name == "TrueForAll" {
            Value::I32(1)
        } else {
            self.default_value(element)?
        }))
    }
    fn list_remove_all(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        predicate: &Value,
    ) -> VmResult<i32> {
        let mut free = 0;
        while free < self.list_storage(object)?.1 {
            self.list_tick()?;
            let value = self.list_at(self.list_data(object)?, free)?;
            if self.list_predicate(predicate, value)? {
                break;
            }
            free += 1;
        }
        if free >= self.list_storage(object)?.1 {
            return Ok(0);
        }
        let mut current = free + 1;
        while current < self.list_storage(object)?.1 {
            while current < self.list_storage(object)?.1 {
                self.list_tick()?;
                let value = self.list_at(self.list_data(object)?, current)?;
                if !self.list_predicate(predicate, value)? {
                    break;
                }
                current += 1;
            }
            if current < self.list_storage(object)?.1 {
                let data = self.list_data(object)?;
                let value = self.list_at(data, current)?;
                self.list_set(data, free, value)?;
                free += 1;
                current += 1;
            }
        }
        let (data, size) = self.list_storage(object)?;
        if self.list_has_references(&ty.generic_args[0])? {
            let value = self.default_value(&ty.generic_args[0])?;
            for at in free..size {
                self.list_set(data, at, value.clone())?;
            }
        }
        let removed = size - free;
        self.list_put(object, COUNT, Value::I32(count(free)?))?;
        self.list_bump(object)?;
        count(removed).map_err(Into::into)
    }
    fn list_swap(&mut self, data: ObjectRef, a: usize, b: usize) -> Result<()> {
        let left = self.list_at(data, a)?;
        let right = self.list_at(data, b)?;
        self.list_set(data, a, right)?;
        self.list_set(data, b, left)
    }
    fn list_compare_values(
        &mut self,
        element: &TypeHandle,
        left: Value,
        right: Value,
        comparer: &Value,
        comparison: bool,
    ) -> VmResult<i32> {
        let mark = self.transient_roots.len();
        self.transient_roots.extend([left.clone(), right.clone()]);
        let result = if comparison {
            self.linq_delegate(comparer.clone(), &[left, right])
                .and_then(|value| value.as_i32().map_err(Into::into))
        } else {
            self.linq_compare(element, &left, &right, comparer)
        };
        self.transient_roots.truncate(mark);
        result
    }
    fn list_wrap_comparison<T>(&mut self, result: VmResult<T>) -> VmResult<T> {
        match result {
            Ok(value) => Ok(value),
            Err(error) => match self.normalize_trap(error) {
                Trap::Exception(inner) => {
                    let ty = self.builtin_type("System.InvalidOperationException");
                    let object = self.heap.allocate(ObjectData::Exception {
                        ty,
                        message: "Failed to compare two elements in the array.".into(),
                        inner: Some(inner),
                        stack_trace: vec![],
                    })?;
                    Err(Trap::Exception(object))
                }
                error => Err(error),
            },
        }
    }
}
