use super::*;

pub(super) fn prime(requested: usize) -> Result<usize> {
    const SIZES: &[usize] = &[
        3, 7, 11, 17, 23, 29, 37, 47, 59, 71, 89, 107, 131, 163, 197, 239, 293, 353, 431, 521, 631,
        761, 919, 1103, 1327, 1597, 1931, 2333, 2801, 3371, 4049, 4861, 5839, 7013, 8419, 10103,
        12143, 14591, 17519, 21023, 25229, 30293, 36353, 43627, 52361, 62851, 75431, 90523, 108631,
        130363, 156437, 187751, 225307, 270371, 324449, 389357, 467237, 560689, 672827, 807403,
        968897, 1162687, 1395263, 1674319, 2009191, 2411033, 2893249, 3471899, 4166287, 4999559,
        5999471, 7199369,
    ];
    count(requested)?;
    if let Some(size) = SIZES.iter().copied().find(|n| *n >= requested) {
        return Ok(size);
    }
    let mut n = requested | 1;
    while n <= i32::MAX as usize {
        let mut d = 3;
        let mut good = true;
        while d <= n / d {
            if n % d == 0 {
                good = false;
                break;
            }
            d += 2;
        }
        if good && (n - 1) % 101 != 0 {
            return Ok(n);
        }
        n += 2;
    }
    Err(managed(
        "System.OutOfMemoryException",
        "dictionary capacity",
    ))
}
struct Search {
    hash: i32,
    index: Option<usize>,
    previous: Option<usize>,
    bucket: usize,
}

impl Runtime {
    pub(crate) fn dictionary_new(
        &mut self,
        ty: &TypeHandle,
        capacity: i32,
        comparer: Value,
    ) -> VmResult<Value> {
        if capacity < 0 {
            return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "capacity"));
        }
        if self.base_type_name(ty)? != DICT || ty.generic_args.len() != 2 {
            return Err(invalid("Dictionary type shape").into());
        }
        let object = self.heap.allocate(ObjectData::Instance {
            ty: ty.clone(),
            fields: crate::value::FieldMap::new(),
        })?;
        let mark = self.transient_roots.len();
        self.transient_roots
            .extend([Value::Object(object), comparer.clone()]);
        let result = self.dict_initialize(object, ty, capacity as usize, comparer);
        self.transient_roots.truncate(mark);
        result.map(|()| Value::Object(object))
    }
    /// A new, rooted int/int table created by the host decoder. No guest
    /// can observe it until publication. Preserve bucket order, replacement
    /// semantics, version, collision ticks and scheduling boundaries.
    pub(in crate::runtime) fn populate_integer_table(
        &mut self,
        object: ObjectRef,
        entries: &[(Value, Value)],
    ) -> VmResult<()> {
        let capacity = self.dict_number(object, CAPACITY)? as usize;
        let data = self.dict_array(object, DATA)?;
        let hashes = self.dict_array(object, HASHES)?;
        let next = self.dict_array(object, NEXT)?;
        let buckets = self.dict_array(object, BUCKETS)?;
        let mut used = 0i32;
        for (key, value) in entries {
            self.dict_tick()?;
            let (key, value) = (key.as_i32()?, value.as_i32()?);
            // Int32.GetHashCode is the identity. Equal hashes are equal keys.
            let bucket = key as u32 as usize % capacity;
            let head = self.dict_at(buckets, bucket)?.as_i32()?;
            let mut at = head;
            while at >= 0 {
                self.dict_tick()?;
                if self.dict_at(hashes, at as usize)?.as_i32()? == key {
                    break;
                }
                at = self.dict_at(next, at as usize)?.as_i32()?;
            }
            if at < 0 {
                at = used;
                used += 1;
                self.dict_set(hashes, at as usize, Value::I32(key))?;
                self.dict_set(next, at as usize, Value::I32(head))?;
                self.dict_set(buckets, bucket, Value::I32(at))?;
            }
            // The private entry layout is defined by numeric_entry_layout.
            // Reborrow after each possible safepoint, never pin a heap slice.
            let ObjectData::Array { elements, .. } = self.heap.get_mut(data)? else {
                return Err(invalid("Dictionary data array").into());
            };
            let record = elements.packed_mut()
                .filter(|p| p.stride() == 8)
                .and_then(|p| p.bytes_mut().get_mut(at as usize * 8..at as usize * 8 + 8))
                .ok_or_else(|| invalid("Dictionary integer entry layout"))?;
            record[..4].copy_from_slice(&key.to_ne_bytes());
            record[4..].copy_from_slice(&value.to_ne_bytes());
        }
        self.dict_put(object, USED, Value::I32(used))?;
        self.dict_put(object, COUNT, Value::I32(used))?;
        self.dict_put(object, VERSION, Value::I32(used))?;
        self.dict_put(object, EPOCH, Value::I64(entries.len() as i64))?;
        Ok(())
    }

    pub(super) fn dict_initialize(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        capacity: usize,
        comparer: Value,
    ) -> VmResult<()> {
        let capacity = if capacity == 0 { 0 } else { prime(capacity)? };
        // A zero-capacity table has no writable element. The first insertion
        // replaces all four arrays before writing, and any other mutation
        // (including Keys/Values creation) detaches the instance field map.
        // The cache is not a GC root. Check heap, slot and generation for
        // every array before publishing a snapshot after a collection.
        let share = capacity == 0
            && matches!(comparer, Value::Null)
            && self.game_host
            && !self.config.gc_stress
            && !self.heap.payload_limited()
            && matches!(self.heap.get(object)?, ObjectData::Instance {ty: actual, fields}
                if ty == actual && fields.is_empty());
        if share
            && let Some(image) = self.empty_dictionary_templates.get(ty)
            && image.iter().all(|(_, value)| match value {
                Value::Object(id) => self.heap.get(*id).is_ok(),
                _ => true,
            })
        {
            let image = image.clone();
            let ObjectData::Instance { fields, .. } = self.heap.get_mut(object)? else {
                unreachable!()
            };
            *fields = image;
            return Ok(());
        }
        let pair = self.dict_type(PAIR, &ty.generic_args);
        let default = self.default_value(&pair)?;
        let mut replacements = Vec::with_capacity(13);
        for (token, element, value) in [
            (DATA, pair, default),
            (HASHES, TypeHandle::builtin(8), Value::I32(0)),
            (NEXT, TypeHandle::builtin(8), Value::I32(-2)),
            (BUCKETS, TypeHandle::builtin(8), Value::I32(-1)),
        ] {
            self.heap
                .check_array_allocation_for_type(&element, capacity, 1, &value)?;
            let elements = self.dict_slots(token, &element, capacity, value)?;
            replacements.push((token, Value::Object(self.dict_allocate(element, elements)?)));
        }
        replacements.extend([
            (COUNT, Value::I32(0)),
            (USED, Value::I32(0)),
            (FREE, Value::I32(-1)),
            (CAPACITY, Value::I32(count(capacity)?)),
            (VERSION, Value::I32(0)),
            (EPOCH, Value::I64(0)),
            (COMPARER, comparer),
            (KEYS, Value::Null),
            (VALUES, Value::Null),
        ]);
        if let ObjectData::Instance { ty, fields } = self.heap.get_mut(object)?
            && fields.is_empty()
        {
            fields
                .try_reserve(replacements.len())
                .map_err(|_| managed("System.OutOfMemoryException", "dictionary fields"))?;
            for (token, value) in replacements {
                fields.insert(field(ty, token), value);
            }
            if share {
                fields.freeze();
                let (key, image) = (ty.clone(), fields.clone());
                let cache = &mut self.empty_dictionary_templates;
                if cache.len() < 128 || cache.contains_key(&key) {
                    cache.insert(key, image);
                }
            }
            return Ok(());
        }
        for (token, value) in replacements {
            self.dict_put(object, token, value)?;
        }
        Ok(())
    }
    pub(super) fn dict_comparer(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        effective: bool,
    ) -> VmResult<Value> {
        if self.dict_serialized_null_comparer(object) {
            if effective && !self.is_value_type(&ty.generic_args[0])? {
                return Err(managed(
                    "System.NullReferenceException",
                    "deserialized reference-key comparer is null",
                )
                .into());
            }
            if !effective && ty.generic_args[0] == TypeHandle::builtin(14) {
                return Ok(Value::Null);
            }
        }
        let comparer = self.dict_get(object, COMPARER)?;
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
        let owner = self.dict_type(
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
        .ok_or_else(|| invalid("default comparer returned void").into())
    }
    pub(super) fn dict_resize(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        requested: usize,
        compact: bool,
    ) -> VmResult<i32> {
        let capacity = prime(requested)?;
        let oldcapacity = self.dict_number(object, CAPACITY)? as usize;
        if !compact && capacity <= oldcapacity {
            return Ok(oldcapacity as i32);
        }
        if compact && capacity >= oldcapacity {
            return Ok(oldcapacity as i32);
        }
        let used = self.dict_number(object, USED)? as usize;
        let pair = self.dict_type(PAIR, &ty.generic_args);
        let default = self.default_value(&pair)?;
        let int = TypeHandle::builtin(8);
        let mut data = self.dict_slots(DATA, &pair, capacity, default)?;
        let mut hashes = self.dict_slots(HASHES, &int, capacity, Value::I32(0))?;
        let mut next = self.dict_slots(NEXT, &int, capacity, Value::I32(-2))?;
        let mut buckets = self.dict_slots(BUCKETS, &int, capacity, Value::I32(-1))?;
        let olddata = self.dict_array(object, DATA)?;
        let oldhash = self.dict_array(object, HASHES)?;
        let oldnext = self.dict_array(object, NEXT)?;
        let mut destination = 0;
        for at in 0..used {
            let link = self.dict_at(oldnext, at)?.as_i32()?;
            let occupied = link >= -1;
            if compact && !occupied {
                continue;
            }
            let to = if compact {
                let d = destination;
                destination += 1;
                d
            } else {
                at
            };
            if occupied {
                let hash = self.dict_at(oldhash, at)?.as_i32()?;
                let bucket = hash as u32 as usize % capacity;
                // Both arrays have the same closed pair type. Copy only
                // occupied slots, keeping free entries at their CLR default.
                let ObjectData::Array { elements, .. } = self.heap.get(olddata)? else {
                    return Err(invalid("Dictionary data array").into());
                };
                if let (Some(src), Some(dst)) = (elements.packed(), data.packed_mut()) {
                    let record = src.bytes().get(at * 8..at * 8 + 8)
                        .ok_or_else(|| invalid("Dictionary source slot"))?;
                    dst.bytes_mut().chunks_exact_mut(8).nth(to)
                        .ok_or_else(|| invalid("Dictionary destination slot"))?
                        .copy_from_slice(record);
                } else {
                    data.set(to, self.dict_at(olddata, at)?)?;
                }
                hashes.set(to, Value::I32(hash))?;
                next.set(to, buckets.get(bucket).ok_or_else(|| invalid("Dictionary bucket"))?)?;
                buckets.set(bucket, Value::I32(count(to)?))?;
            } else {
                next.set(to, Value::I32(link))?;
            }
        }
        let mut replacements = Vec::with_capacity(4);
        for (token, element, elements) in [
            (DATA, pair, data),
            (HASHES, int.clone(), hashes),
            (NEXT, int.clone(), next),
            (BUCKETS, int, buckets),
        ] {
            replacements.push((token, self.dict_allocate(element, elements)?));
        }
        for (token, array) in replacements {
            self.dict_put(object, token, Value::Object(array))?;
        }
        self.dict_put(object, CAPACITY, Value::I32(count(capacity)?))?;
        if compact {
            self.dict_put(object, USED, Value::I32(count(destination)?))?;
            self.dict_put(object, FREE, Value::I32(-1))?;
        }
        Ok(capacity as i32)
    }
    fn dict_find_int(&mut self, object: ObjectRef, hash: i32) -> VmResult<Option<Search>> {
        let capacity = self.dict_number(object, CAPACITY)? as usize;
        let bucket = hash as u32 as usize % capacity;
        let buckets = self.dict_array(object, BUCKETS)?;
        let mut at = self.dict_at(buckets, bucket)?.as_i32()?;
        let mut previous = None;
        let mut ticks = 1u16;
        if at >= 0 {
            let hashes = self.dict_array(object, HASHES)?;
            let next = self.dict_array(object, NEXT)?;
            while at >= 0 {
                if ticks > 16 || at as usize >= capacity || usize::from(ticks) > capacity {
                    return Ok(None);
                }
                ticks += 1;
                if self.dict_at(hashes, at as usize)?.as_i32()? == hash { break; }
                previous = Some(at as usize);
                at = self.dict_at(next, at as usize)?.as_i32()?;
            }
        }
        if self.thread_quantum + ticks >= 128
            || self.steps.checked_add(u64::from(ticks)).is_none_or(|s|
                self.config.max_steps.is_some_and(|max| s > max))
        {
            return Ok(None);
        }
        self.steps += u64::from(ticks);
        self.thread_quantum += ticks;
        Ok(Some(Search { hash, bucket, previous, index: (at >= 0).then_some(at as usize) }))
    }

    fn dict_find(&mut self, object: ObjectRef, ty: &TypeHandle, key: &Value) -> VmResult<Search> {
        if matches!(key, Value::Null)
            || self.nullable_inner(&ty.generic_args[0])?.is_some() && !self.nullable_parts(key)?.0
        {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "key"));
        }
        // FindValue and Remove do not invoke any comparer when buckets have
        // never been allocated. Insert initializes buckets before reaching here.
        if self.dict_number(object, CAPACITY)? == 0 {
            return Ok(Search {
                hash: 0,
                index: None,
                previous: None,
                bucket: 0,
            });
        }
        let comparer = self.dict_comparer(object, ty, true)?;
        // Int32.GetHashCode is injective. A matching full hash is
        // sufficient with the default comparer. Avoid materializing a
        // KeyValuePair (and rooting four arrays) in the common case.
        // Bound the traversal to this thread quantum. A potential handoff
        // uses the general restart/epoch algorithm without charging twice.
        if matches!(comparer, Value::Null)
            && ty.generic_args[0] == TypeHandle::builtin(8)
            && let Value::I32(hash) = key
            && let Some(found) = self.dict_find_int(object, *hash)?
        {
            return Ok(found);
        }
        // OnDeserialization is allowed to replace the comparer from a managed
        // callback. Keep this search's captured comparer alive independently of
        // the mutable dictionary field, including across a later safepoint.
        let mut comparer_objects = Vec::new();
        comparer.visit_object_refs(|object| comparer_objects.push(object));
        let _comparer_roots = comparer_objects
            .into_iter()
            .map(|object| self.heap.root(object))
            .collect::<Result<Vec<_>>>()?;
        let pair = self.dict_type(PAIR, &ty.generic_args);
        'restart: loop {
            self.dict_tick()?;
            let hash = self.linq_hash(&ty.generic_args[0], key, &comparer)?;
            let epoch = self.dict_epoch(object)?;
            let capacity = self.dict_number(object, CAPACITY)? as usize;
            if capacity == 0 {
                return Ok(Search {
                    hash,
                    index: None,
                    previous: None,
                    bucket: 0,
                });
            }
            let bucket = hash as u32 as usize % capacity;
            let buckets = self.dict_array(object, BUCKETS)?;
            let mut at = self.dict_at(buckets, bucket)?.as_i32()?;
            // No comparer call or safepoint remains for an empty bucket.
            if at < 0 {
                return Ok(Search { hash, index: None, previous: None, bucket });
            }
            let arrays = [
                self.dict_array(object, DATA)?,
                self.dict_array(object, HASHES)?,
                self.dict_array(object, NEXT)?,
                buckets,
            ];
            let _roots = arrays
                .iter()
                .map(|a| self.heap.root(*a))
                .collect::<Result<Vec<_>>>()?;
            let mut previous = None;
            let mut seen = 0usize;
            while at >= 0 {
                self.dict_tick()?;
                if epoch != self.dict_epoch(object)? {
                    continue 'restart;
                }
                if at as usize >= capacity || seen >= capacity {
                    return Err(modified().into());
                }
                seen += 1;
                let index = at as usize;
                if self.dict_at(arrays[1], index)?.as_i32()? == hash {
                    let (candidate, _) =
                        self.ordered_pair_parts(&self.dict_at(arrays[0], index)?, &pair)?;
                    let same = self.linq_equal(&ty.generic_args[0], &candidate, key, &comparer)?;
                    if epoch != self.dict_epoch(object)? {
                        continue 'restart;
                    }
                    if same {
                        return Ok(Search {
                            hash,
                            index: Some(index),
                            previous,
                            bucket,
                        });
                    }
                }
                previous = Some(index);
                at = self.dict_at(arrays[2], index)?.as_i32()?;
            }
            return Ok(Search {
                hash,
                index: None,
                previous,
                bucket,
            });
        }
    }
    pub(crate) fn dictionary_add(
        &mut self,
        object: ObjectRef,
        key: Value,
        value: Value,
    ) -> VmResult<()> {
        let ty = self.object_type_data(self.heap.get(object)?);
        self.dict_insert(object, &ty, key, value, 0).map(|_| ())
    }
    // Numeric DATA stores two native-endian 32-bit fields. A replacement
    // retains the stored key even when a custom comparer equates different keys.
    fn dict_write_pair(
        &mut self, data: ObjectRef, at: usize, ty: &TypeHandle,
        key: Option<&Value>, value: &Value,
    ) -> Result<()> {
        if let ObjectData::Array { elements, .. } = self.heap.get_mut(data)?
            && let Some(packed) = elements.packed_mut()
            && let Some(bits) = match value {
                Value::I32(i) if ty.generic_args[1] == TypeHandle::builtin(8) => Some(i.to_ne_bytes()),
                Value::F32(f) if ty.generic_args[1] == TypeHandle::builtin(12) => Some(f.to_ne_bytes()),
                _ => None,
            }
        {
            let record = packed.bytes_mut().chunks_exact_mut(8).nth(at)
                .ok_or_else(|| invalid("Dictionary numeric entry index"))?;
            if let Some(k) = key {
                record[..4].copy_from_slice(&k.as_i32()?.to_ne_bytes());
            }
            record[4..].copy_from_slice(&bits);
            return Ok(());
        }
        let pair = self.dict_type(PAIR, &ty.generic_args);
        let key = match key {
            Some(k) => k.clone(),
            None => self.ordered_pair_parts(&self.dict_at(data, at)?, &pair)?.0,
        };
        self.dict_set(data, at, self.ordered_pair(&pair, key, value.clone()))
    }

    pub(crate) fn dict_insert(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: Value,
        value: Value,
        mode: i32,
    ) -> VmResult<bool> {
        if !self.value_fits(&key, &ty.generic_args[0])?
            || !self.value_fits(&value, &ty.generic_args[1])?
        {
            return Err(argument("dictionary element type").into());
        }
        if matches!(key, Value::Null)
            || self.nullable_inner(&ty.generic_args[0])?.is_some() && !self.nullable_parts(&key)?.0
        {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "key"));
        }
        if self.dict_number(object, CAPACITY)? == 0 {
            self.dict_deserialization_initialize(object, ty, 0)?;
        }
        let mark = self.transient_roots.len();
        self.transient_roots.extend([key.clone(), value.clone()]);
        let result = (|| {
            let search = self.dict_find(object, ty, &key)?;
            if let Some(at) = search.index {
                if mode == 2 {
                    return Ok(false);
                }
                if mode == 0 {
                    return Err(
                        argument("An item with the same key has already been added.").into(),
                    );
                }
                let data = self.dict_array(object, DATA)?;
                self.dict_write_pair(data, at, ty, None, &value)?;
                self.dict_bump(object, false)?;
                return Ok(true);
            }
            let capacity = self.dict_number(object, CAPACITY)? as usize;
            let used = self.dict_number(object, USED)? as usize;
            let free = self.dict_number(object, FREE)?;
            if free < 0 && used == capacity {
                self.dict_resize(object, ty, capacity.saturating_mul(2).max(3), false)?;
            }
            let capacity = self.dict_number(object, CAPACITY)? as usize;
            let bucket = search.hash as u32 as usize % capacity;
            let data = self.dict_array(object, DATA)?;
            let hashes = self.dict_array(object, HASHES)?;
            let next = self.dict_array(object, NEXT)?;
            let buckets = self.dict_array(object, BUCKETS)?;
            let at = if free >= 0 {
                let at = free as usize;
                let following = -3 - self.dict_at(next, at)?.as_i32()?;
                self.dict_put(object, FREE, Value::I32(following))?;
                at
            } else {
                self.dict_put(object, USED, Value::I32(count(used + 1)?))?;
                used
            };
            self.dict_write_pair(data, at, ty, Some(&key), &value)?;
            self.dict_set(hashes, at, Value::I32(search.hash))?;
            let head = self.dict_at(buckets, bucket)?;
            self.dict_set(next, at, head)?;
            self.dict_set(buckets, bucket, Value::I32(count(at)?))?;
            let size = self
                .dict_number(object, COUNT)?
                .checked_add(1)
                .ok_or_else(|| managed("System.OutOfMemoryException", "dictionary count"))?;
            self.dict_put(object, COUNT, Value::I32(size))?;
            self.dict_bump(object, true)?;
            Ok(true)
        })();
        self.transient_roots.truncate(mark);
        result
    }
    pub(super) fn dict_lookup(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: &Value,
    ) -> VmResult<Option<Value>> {
        let search = self.dict_find(object, ty, key)?;
        if let Some(at) = search.index {
            let pair = self.dict_type(PAIR, &ty.generic_args);
            let (_, value) =
                self.ordered_pair_parts(&self.dict_at(self.dict_array(object, DATA)?, at)?, &pair)?;
            Ok(Some(value))
        } else {
            Ok(None)
        }
    }
    pub(super) fn dict_remove(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        key: &Value,
    ) -> VmResult<Option<Value>> {
        let search = self.dict_find(object, ty, key)?;
        let Some(at) = search.index else {
            return Ok(None);
        };
        let pair = self.dict_type(PAIR, &ty.generic_args);
        let data = self.dict_array(object, DATA)?;
        let next = self.dict_array(object, NEXT)?;
        let buckets = self.dict_array(object, BUCKETS)?;
        let (_, value) = self.ordered_pair_parts(&self.dict_at(data, at)?, &pair)?;
        let following = self.dict_at(next, at)?;
        let default = self.default_value(&pair)?;
        if let Some(previous) = search.previous {
            self.dict_set(next, previous, following)?;
        } else {
            self.dict_set(buckets, search.bucket, following)?;
        }
        self.dict_set(data, at, default)?;
        let free = self.dict_number(object, FREE)?;
        self.dict_set(next, at, Value::I32(-3 - free))?;
        self.dict_put(object, FREE, Value::I32(at as i32))?;
        let count = self.dict_number(object, COUNT)? - 1;
        self.dict_put(object, COUNT, Value::I32(count))?;
        self.dict_bump(object, false)?;
        Ok(Some(value))
    }
    pub(super) fn dict_clear(&mut self, object: ObjectRef, ty: &TypeHandle) -> VmResult<()> {
        if self.dict_number(object, USED)? == 0 {
            return Ok(());
        }
        let pair = self.dict_type(PAIR, &ty.generic_args);
        let default = self.default_value(&pair)?;
        let used = self.dict_number(object, USED)? as usize;
        let capacity = self.dict_number(object, CAPACITY)? as usize;
        let data = self.dict_array(object, DATA)?;
        let next = self.dict_array(object, NEXT)?;
        let hashes = self.dict_array(object, HASHES)?;
        let buckets = self.dict_array(object, BUCKETS)?;
        for at in 0..used {
            self.dict_set(data, at, default.clone())?;
            // Entry[] is cleared to all zeroes. Captured source storage in a
            // collection constructor can observe these slots after reentry.
            self.dict_set(hashes, at, Value::I32(0))?;
            self.dict_set(next, at, Value::I32(0))?;
        }
        for at in 0..capacity {
            self.dict_set(buckets, at, Value::I32(-1))?;
        }
        for (token, value) in [(COUNT, 0), (USED, 0), (FREE, -1)] {
            self.dict_put(object, token, Value::I32(value))?;
        }
        self.dict_bump(object, false)?;
        Ok(())
    }
    pub(crate) fn dictionary_entries(&self, object: ObjectRef) -> Result<Option<Vec<Value>>> {
        // These synthetic fields are created only by the Dictionary base
        // constructor, including when the actual receiver is a guest subclass.
        // Public metadata fields cannot forge their usize::MAX identity.
        let data = match self.dict_array(object, DATA) {
            Ok(data) => data,
            Err(_) => return Ok(None),
        };
        let next = self.dict_array(object, NEXT)?;
        let used = self.dict_number(object, USED)? as usize;
        let mut values = Vec::new();
        values
            .try_reserve_exact(self.dict_number(object, COUNT)? as usize * 2)
            .map_err(|_| managed("System.OutOfMemoryException", "dictionary snapshot"))?;
        for at in 0..used {
            if self.dict_at(next, at)?.as_i32()? >= -1 {
                let pair = self.dict_at(data, at)?;
                let pairty = match &pair {
                    Value::Struct(record) => record.ty.clone(),
                    _ => {
                        return Err(invalid(
                            "Dictionary entry storage must be a KeyValuePair struct",
                        ))
                    }
                };
                let (k, v) = self.ordered_pair_parts(&pair, &pairty)?;
                values.extend([k, v]);
            }
        }
        Ok(Some(values))
    }
}
