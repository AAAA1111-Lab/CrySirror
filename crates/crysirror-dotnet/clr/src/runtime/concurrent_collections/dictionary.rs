use super::*;
mod api;

struct Search {
    buckets: ObjectRef,
    bucket: usize,
    hash: i32,
    epoch: i64,
    node: Option<ObjectRef>,
    previous: Option<ObjectRef>,
}

impl Runtime {
    fn cc_dict_initialize(
        &mut self,
        object: ObjectRef,
        capacity: usize,
        comparer: Value,
    ) -> VmResult<()> {
        let capacity = capacity.max(1);
        let mut buckets = Vec::new();
        buckets.try_reserve_exact(capacity).map_err(|_| {
            managed(
                "System.OutOfMemoryException",
                "concurrent dictionary capacity",
            )
        })?;
        buckets.resize(capacity, Value::Null);
        let buckets = self.make_array(TypeHandle::builtin(28), buckets)?;
        for (token, value) in [
            (BUCKETS, Value::Object(buckets)),
            (COUNT, Value::I32(0)),
            (EPOCH, Value::I64(0)),
            (COMPARER, comparer),
        ] {
            self.cc_put(object, token, value)?;
        }
        Ok(())
    }
    fn cc_dict_comparer(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        effective: bool,
    ) -> VmResult<Value> {
        let comparer = self.cc_get(object, COMPARER)?;
        if !matches!(comparer, Value::Null) {
            if effective {
                if self.is_cached_default_comparer(&comparer, &ty.generic_args[0], true)
                {
                    return Ok(Value::Null);
                }
            }
            return Ok(comparer);
        }
        if effective {
            return Ok(Value::Null);
        }
        let owner = self.cc_generic(
            "System.Collections.Generic.EqualityComparer`1",
            &ty.generic_args[..1],
        );
        self.call_external(
            &ExternalMethod {
                owner: owner.clone(),
                name: "get_Default".into(),
                signature: MethodSig {
                    has_this: false,
                    explicit_this: false,
                    generic_arity: 0,
                    params: vec![],
                    return_type: TypeSig::GenericInst { is_value_type: false, base: owner.token, args: vec![TypeSig::Var(0)] },
                    calling_convention: 0,
                    sentinel: None,
                },
                assembly: usize::MAX,
                method_args: vec![],
                method_token: None,
            },
            &[],
        )?
        .ok_or_else(|| invalid("default equality comparer returned void").into())
    }
    fn cc_dict_search(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: &Value,
    ) -> VmResult<Search> {
        if matches!(key, Value::Null)
            || self.nullable_inner(&ty.generic_args[0])?.is_some() && !self.nullable_parts(key)?.0
        {
            return Err(null("key").into());
        }
        let comparer = self.cc_dict_comparer(object, ty, true)?;
        let mark = self.transient_roots.len();
        self.transient_roots
            .extend([Value::Object(object), key.clone(), comparer.clone()]);
        let result = (|| {
            'retry: loop {
                self.cc_work()?;
                // Hash code callbacks may also reenter: take the table/version
                // only after the callback, never before it.
                let hash = self.linq_hash(&ty.generic_args[0], key, &comparer)?;
                let epoch = self.cc_epoch(object)?;
                let buckets = self.cc_get(object, BUCKETS)?.as_object()?;
                let _table_root = self.heap.root(buckets)?;
                let bucket = hash as u32 as usize % self.cc_array_len(buckets)?;
                let mut next = self.cc_array_get(buckets, bucket)?;
                let mut previous = None;
                while !matches!(next, Value::Null) {
                    let node = next.as_object()?;
                    let _node_root = self.heap.root(node)?;
                    self.cc_work()?;
                    if self.cc_epoch(object)? != epoch {
                        continue 'retry;
                    }
                    if self.cc_number(node, HASH)? == hash {
                        let stored = self.cc_get(node, KEY)?;
                        let equal =
                            self.linq_equal(&ty.generic_args[0], &stored, key, &comparer)?;
                        if self.cc_epoch(object)? != epoch {
                            continue 'retry;
                        }
                        if equal {
                            return Ok(Search {
                                buckets,
                                bucket,
                                hash,
                                epoch,
                                node: Some(node),
                                previous,
                            });
                        }
                    }
                    previous = Some(node);
                    next = self.cc_get(node, NEXT)?;
                }
                // The returned predecessor/table are valid until the next
                // managed callback or safepoint. Commit callers never yield.
                return Ok(Search {
                    buckets,
                    bucket,
                    hash,
                    epoch,
                    node: None,
                    previous,
                });
            }
        })();
        self.transient_roots.truncate(mark);
        result
    }
    fn cc_dict_node(
        &mut self,
        ty: &TypeHandle,
        key: Value,
        value: Value,
        hash: i32,
        next: Value,
    ) -> Result<ObjectRef> {
        let node_ty = self.cc_generic("UnityClr.ConcurrentDictionaryNode`2", &ty.generic_args);
        self.cc_instance(
            node_ty,
            vec![
                (KEY, key),
                (VALUE, value),
                (HASH, Value::I32(hash)),
                (NEXT, next),
            ],
        )
    }
    fn cc_dict_insert_search(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: Value,
        value: Value,
        search: Search,
    ) -> VmResult<()> {
        debug_assert!(search.node.is_none());
        let count = self
            .cc_number(object, COUNT)?
            .checked_add(1)
            .ok_or_else(|| managed("System.OverflowException", "concurrent dictionary count"))?;
        let capacity = self.cc_array_len(search.buckets)?;
        if count as usize <= capacity {
            let next = self.cc_array_get(search.buckets, search.bucket)?;
            let node = self.cc_dict_node(ty, key, value, search.hash, next)?;
            self.cc_array_set(search.buckets, search.bucket, Value::Object(node))?;
        } else {
            let capacity = capacity
                .checked_mul(2)
                .and_then(|n| n.checked_add(1))
                .filter(|n| *n <= i32::MAX as usize)
                .ok_or_else(|| {
                    managed(
                        "System.OutOfMemoryException",
                        "concurrent dictionary capacity",
                    )
                })?;
            self.cc_charge(capacity)?;
            let mut buckets = Vec::new();
            buckets.try_reserve_exact(capacity).map_err(|_| {
                managed(
                    "System.OutOfMemoryException",
                    "concurrent dictionary resize",
                )
            })?;
            buckets.resize(capacity, Value::Null);
            // Clone chains so an in-progress weak enumerator can keep using its
            // old table. Nothing is published until every allocation succeeds.
            for index in 0..self.cc_array_len(search.buckets)? {
                let mut next = self.cc_array_get(search.buckets, index)?;
                while !matches!(next, Value::Null) {
                    let node = next.as_object()?;
                    let hash = self.cc_number(node, HASH)?;
                    let destination = hash as u32 as usize % capacity;
                    let clone = self.cc_dict_node(
                        ty,
                        self.cc_get(node, KEY)?,
                        self.cc_get(node, VALUE)?,
                        hash,
                        buckets[destination].clone(),
                    )?;
                    buckets[destination] = Value::Object(clone);
                    next = self.cc_get(node, NEXT)?;
                }
            }
            let destination = search.hash as u32 as usize % capacity;
            let node =
                self.cc_dict_node(ty, key, value, search.hash, buckets[destination].clone())?;
            buckets[destination] = Value::Object(node);
            let array = self.make_array(TypeHandle::builtin(28), buckets)?;
            self.cc_put(object, BUCKETS, Value::Object(array))?;
        }
        self.cc_put(object, COUNT, Value::I32(count))?;
        self.cc_bump(object)?;
        Ok(())
    }
    fn cc_dict_add(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: Value,
        value: Value,
    ) -> VmResult<(bool, Value)> {
        let search = self.cc_dict_search(object, ty, &key)?;
        if let Some(node) = search.node {
            return Ok((false, self.cc_get(node, VALUE)?));
        }
        self.cc_dict_insert_search(object, ty, key, value.clone(), search)?;
        Ok((true, value))
    }
    fn cc_dict_get(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: &Value,
    ) -> VmResult<Option<Value>> {
        let found = self.cc_dict_search(object, ty, key)?;
        found
            .node
            .map(|node| self.cc_get(node, VALUE))
            .transpose()
            .map_err(Into::into)
    }
    fn cc_dict_set(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: Value,
        value: Value,
    ) -> VmResult<()> {
        let search = self.cc_dict_search(object, ty, &key)?;
        if let Some(node) = search.node {
            self.cc_put(node, VALUE, value)?;
            self.cc_bump(object)?;
        } else {
            self.cc_dict_insert_search(object, ty, key, value, search)?;
        }
        Ok(())
    }
    /// Value comparison may run arbitrary managed IEquatable/Equals code. Any
    /// intervening mutation restarts the search before an update/removal.
    fn cc_dict_conditional(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: &Value,
        comparison: Option<&Value>,
        replacement: Option<Value>,
        remove: bool,
    ) -> VmResult<Option<Value>> {
        loop {
            let search = self.cc_dict_search(object, ty, key)?;
            let Some(node) = search.node else {
                return Ok(None);
            };
            let _node_root = self.heap.root(node)?;
            let old = self.cc_get(node, VALUE)?;
            if let Some(comparison) = comparison {
                let mark = self.transient_roots.len();
                self.transient_roots
                    .extend([old.clone(), comparison.clone()]);
                if let Some(value) = &replacement {
                    self.transient_roots.push(value.clone());
                }
                let equal = self.linq_equal(&ty.generic_args[1], &old, comparison, &Value::Null);
                self.transient_roots.truncate(mark);
                let equal = equal?;
                if self.cc_epoch(object)? != search.epoch {
                    continue;
                }
                if !equal {
                    return Ok(None);
                }
            }
            if remove {
                let next = self.cc_get(node, NEXT)?;
                if let Some(previous) = search.previous {
                    self.cc_put(previous, NEXT, next)?;
                } else {
                    self.cc_array_set(search.buckets, search.bucket, next)?;
                }
                self.cc_put(
                    object,
                    COUNT,
                    Value::I32(self.cc_number(object, COUNT)? - 1),
                )?;
                // Removed nodes stay immutable for already acquired enumerators.
                self.cc_bump(object)?;
            } else if let Some(value) = replacement.clone() {
                self.cc_put(node, VALUE, value)?;
                self.cc_bump(object)?;
            }
            return Ok(Some(old));
        }
    }
    pub(super) fn cc_dict_pairs(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
    ) -> VmResult<Vec<Value>> {
        let buckets = self.cc_get(object, BUCKETS)?.as_object()?;
        let length = self.cc_array_len(buckets)?;
        self.cc_charge(length + self.cc_number(object, COUNT)? as usize)?;
        let pair = self.cc_generic(PAIR, &ty.generic_args);
        let mut values = Vec::new();
        values
            .try_reserve_exact(self.cc_number(object, COUNT)? as usize)
            .map_err(|_| {
                managed(
                    "System.OutOfMemoryException",
                    "concurrent dictionary snapshot",
                )
            })?;
        for index in 0..length {
            let mut node = self.cc_array_get(buckets, index)?;
            while !matches!(node, Value::Null) {
                let current = node.as_object()?;
                values.push(self.ordered_pair(
                    &pair,
                    self.cc_get(current, KEY)?,
                    self.cc_get(current, VALUE)?,
                ));
                node = self.cc_get(current, NEXT)?;
            }
        }
        Ok(values)
    }
    fn cc_dict_get_or_add(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: Value,
        factory: Value,
        argument: Option<Value>,
    ) -> VmResult<Value> {
        if matches!(factory, Value::Null) {
            return Err(null("valueFactory").into());
        }
        if let Some(value) = self.cc_dict_get(object, ty, &key)? {
            return Ok(value);
        }
        let mut values = vec![key.clone()];
        if let Some(argument) = argument {
            values.push(argument);
        }
        let candidate = self.linq_delegate(factory, &values)?;
        let mark = self.transient_roots.len();
        self.transient_roots.push(candidate.clone());
        let result = self
            .cc_dict_add(object, ty, key, candidate)
            .map(|(_, value)| value);
        self.transient_roots.truncate(mark);
        result
    }
    fn cc_dict_add_or_update(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: Value,
        add: Value,
        update: Value,
        add_is_factory: bool,
        argument: Option<Value>,
    ) -> VmResult<Value> {
        if add_is_factory && matches!(add, Value::Null) {
            return Err(null("addValueFactory").into());
        }
        if matches!(update, Value::Null) {
            return Err(null("updateValueFactory").into());
        }
        loop {
            if let Some(old) = self.cc_dict_get(object, ty, &key)? {
                let mark = self.transient_roots.len();
                self.transient_roots.push(old.clone());
                let result: VmResult<(bool, Value)> = (|| {
                    let mut values = vec![key.clone(), old.clone()];
                    if let Some(argument) = argument.clone() {
                        values.push(argument);
                    }
                    let candidate = self.linq_delegate(update.clone(), &values)?;
                    self.transient_roots.push(candidate.clone());
                    let changed = self
                        .cc_dict_conditional(
                            object,
                            ty,
                            &key,
                            Some(&old),
                            Some(candidate.clone()),
                            false,
                        )?
                        .is_some();
                    Ok((changed, candidate))
                })();
                self.transient_roots.truncate(mark);
                let (changed, candidate) = result?;
                if changed {
                    return Ok(candidate);
                }
            } else {
                let candidate = if add_is_factory {
                    let mut values = vec![key.clone()];
                    if let Some(argument) = argument.clone() {
                        values.push(argument);
                    }
                    self.linq_delegate(add.clone(), &values)?
                } else {
                    add.clone()
                };
                let mark = self.transient_roots.len();
                self.transient_roots.push(candidate.clone());
                let result = self.cc_dict_add(object, ty, key.clone(), candidate);
                self.transient_roots.truncate(mark);
                let (added, value) = result?;
                if added {
                    return Ok(value);
                }
            }
        }
    }
}
