use super::*;
impl Runtime {
    /// Stages a List payload for identity-preserving host graph restoration.
    /// The caller roots the returned backing array until publishing this data.
    pub(crate) fn serialization_list_payload(
        &mut self,
        ty: &TypeHandle,
        values: Vec<Value>,
    ) -> Result<(ObjectData, RootedObject)> {
        if !ty.is_builtin() || self.base_type_name(ty)? != LIST || ty.generic_args.len() != 1 {
            return Err(argument("expected a constructed List<T>"));
        }
        let length = count(values.len())?;
        let data = if length == 0 {
            self.list_empty_array(&ty.generic_args[0])?
        } else {
            self.make_array(ty.generic_args[0].clone(), values)?
        };
        let root = self.root(data)?;
        let fields = [
            (field(ty, DATA), Value::Object(data)),
            (field(ty, COUNT), Value::I32(length)),
            (field(ty, CAPACITY), Value::I32(length)),
            (field(ty, VERSION), Value::I32(0)),
        ]
        .into_iter()
        .collect();
        Ok((
            ObjectData::Instance {
                ty: ty.clone(),
                fields,
            },
            root,
        ))
    }
    pub(super) fn list_has_references(&mut self, ty: &TypeHandle) -> Result<bool> {
        if !self.is_value_type(ty)? {
            return Ok(true);
        }
        fn contains(value: &Value) -> bool {
            match value {
                Value::Null | Value::Object(_) | Value::ByRef(_) => true,
                Value::Struct(record) => record.fields.values().any(contains),
                _ => false,
            }
        }
        Ok(contains(&self.default_value(ty)?))
    }
    pub(super) fn list_source_copy(
        &mut self,
        source: Value,
        element: &TypeHandle,
        target: ObjectRef,
        index: usize,
        length: usize,
    ) -> VmResult<()> {
        if let Value::Object(object) = &source {
            let direct = match self.heap.get(*object)? {
                ObjectData::Array { elements, .. } => Some(elements.to_vec()),
                _ => None,
            };
            let direct = if direct.is_none() {
                let ty = self.object_type_data(self.heap.get(*object)?);
                if ty.is_builtin() && self.base_type_name(&ty)? == LIST {
                    let (data, size) = self.list_storage(*object)?;
                    Some(
                        (0..size)
                            .map(|i| self.list_at(data, i))
                            .collect::<Result<Vec<_>>>()?,
                    )
                } else {
                    None
                }
            } else {
                direct
            };
            if let Some(values) = direct {
                if values.len() != length {
                    return Err(argument("Collection count changed during copying").into());
                }
                for (at, value) in values.into_iter().enumerate() {
                    self.list_set(target, index + at, value)?;
                }
                return Ok(());
            }
        }
        self.linq_interface(
            source,
            "System.Collections.Generic.ICollection`1",
            vec![element.clone()],
            "CopyTo",
            vec![TypeSig::SzArray(Box::new(TypeSig::Var(0))), TypeSig::I4],
            TypeSig::Void,
            &[Value::Object(target), Value::I32(index as i32)],
        )?;
        Ok(())
    }
    pub(crate) fn list_storage(&self, object: ObjectRef) -> Result<(ObjectRef, usize)> {
        let array = self.list_data(object)?;
        let physical = match self.heap.get(array)? {
            ObjectData::Array { elements, .. } => elements.len(),
            _ => return Err(invalid("List backing store")),
        };
        let logical = match self.list_get(object, COUNT) {
            Ok(value) => {
                usize::try_from(value.as_i32()?).map_err(|_| invalid("negative List count"))?
            }
            Err(_) => physical,
        };
        if logical > physical {
            return Err(invalid("List count exceeds physical storage"));
        }
        Ok((array, logical))
    }
    pub(crate) fn list_new_values(
        &mut self,
        ty: &TypeHandle,
        values: Vec<Value>,
        capacity: usize,
    ) -> Result<ObjectRef> {
        self.builtin(LIST);
        let object = self.heap.allocate(ObjectData::Instance {
            ty: ty.clone(),
            fields: crate::value::FieldMap::new(),
        })?;
        self.list_initialize(object, ty, values, capacity)?;
        Ok(object)
    }
    pub(super) fn list_initialize(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        mut values: Vec<Value>,
        capacity: usize,
    ) -> Result<()> {
        if values.len() > capacity {
            return Err(range("capacity"));
        }
        let logical = count(values.len())?;
        let capacity_i32 = count(capacity)?;
        values
            .try_reserve_exact(capacity - values.len())
            .map_err(|_| managed("System.OutOfMemoryException", "List allocation"))?;
        values.resize(capacity, self.default_value(&ty.generic_args[0])?);
        let data = if capacity == 0 {
            self.list_empty_array(&ty.generic_args[0])?
        } else {
            self.make_array(ty.generic_args[0].clone(), values)?
        };
        for (token, value) in [
            (DATA, Value::Object(data)),
            (COUNT, Value::I32(logical)),
            (CAPACITY, Value::I32(capacity_i32)),
            (VERSION, Value::I32(0)),
        ] {
            self.list_put(object, token, value)?;
        }
        Ok(())
    }
    pub(super) fn list_set_capacity(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        capacity: usize,
    ) -> Result<()> {
        let (data, size) = self.list_storage(object)?;
        if capacity < size {
            return Err(range("capacity"));
        }
        count(capacity)?;
        let physical = match self.heap.get(data)? {
            ObjectData::Array { elements, .. } => elements.len(),
            _ => return Err(invalid("List backing array")),
        };
        if capacity == self.list_number(object, CAPACITY)? as usize && physical == capacity {
            return Ok(());
        }
        let mut values = vec![];
        values
            .try_reserve_exact(capacity)
            .map_err(|_| managed("System.OutOfMemoryException", "List capacity"))?;
        for at in 0..size {
            values.push(self.list_at(data, at)?);
        }
        values.resize(capacity, self.default_value(&ty.generic_args[0])?);
        let replacement = if capacity == 0 {
            self.list_empty_array(&ty.generic_args[0])?
        } else {
            self.make_array(ty.generic_args[0].clone(), values)?
        };
        self.list_put(object, DATA, Value::Object(replacement))?;
        self.list_put(object, CAPACITY, Value::I32(capacity as i32))?;
        self.list_put(object, COUNT, Value::I32(size as i32))?;
        Ok(())
    }
    pub(super) fn list_ensure(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        required: usize,
    ) -> Result<usize> {
        count(required)?;
        let current = self.list_number(object, CAPACITY)? as usize;
        let capacity = if required <= current {
            current
        } else {
            current
                .saturating_mul(2)
                .max(4)
                .max(required)
                .min(i32::MAX as usize)
        };
        self.list_set_capacity(object, ty, capacity)?;
        Ok(capacity)
    }
    pub(super) fn list_insert_one(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        index: usize,
        value: Value,
    ) -> VmResult<()> {
        let (_, size) = self.list_storage(object)?;
        if index > size {
            return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "index"));
        }
        if !self.value_fits(&value, &ty.generic_args[0])? {
            return Err(argument("List element type").into());
        }
        self.list_ensure(object, ty, size + 1)?;
        let data = self.list_data(object)?;
        for at in (index..size).rev() {
            let item = self.list_at(data, at)?;
            self.list_set(data, at + 1, item)?;
        }
        self.list_set(data, index, value)?;
        self.list_put(object, COUNT, Value::I32(count(size + 1)?))?;
        self.list_bump(object)?;
        Ok(())
    }
    pub(super) fn list_remove_range(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        index: usize,
        remove: usize,
    ) -> Result<()> {
        let (data, size) = self.list_storage(object)?;
        if index > size || remove > size - index {
            return Err(argument("Offset and length were out of bounds."));
        }
        if remove == 0 {
            return Ok(());
        }
        for at in index + remove..size {
            let value = self.list_at(data, at)?;
            self.list_set(data, at - remove, value)?;
        }
        let default = self.default_value(&ty.generic_args[0])?;
        if self.list_has_references(&ty.generic_args[0])? {
            for at in size - remove..size {
                self.list_set(data, at, default.clone())?;
            }
        }
        self.list_put(object, COUNT, Value::I32((size - remove) as i32))?;
        self.list_bump(object)
    }
    /// Clear a typed managed List, preserve sufficient capacity or reserve the
    /// requested exact capacity, then publish its logical output size.
    /// Equivalent to Clear, an optional Capacity setter and direct count
    /// publication.
    pub fn list_prepare_for_output(&mut self, object: ObjectRef, requested: usize) -> Result<()> {
        let requested_i32 = count(requested)?;
        let actual = self.object_type_data(self.heap.get(object)?);
        let ty = self.collection_native_base(&actual)?;
        if self.base_type_name(&ty)? != LIST || ty.generic_args.len() != 1 {
            return Err(argument("expected a typed List<T> output"));
        }
        if requested > self.list_number(object, CAPACITY)? as usize {
            self.list_set_capacity(object, &ty, requested)?;
        }
        let (data, old_length) = self.list_storage(object)?;
        if self.list_has_references(&ty.generic_args[0])? {
            let default = self.default_value(&ty.generic_args[0])?;
            for at in 0..old_length {
                self.list_set(data, at, default.clone())?;
            }
        }
        self.list_put(object, COUNT, Value::I32(0))?;
        self.list_bump(object)?;
        if requested != 0 {
            self.list_put(object, COUNT, Value::I32(requested_i32))?;
            self.list_bump(object)?;
        }
        Ok(())
    }

    /// Replace a host-owned output payload in a caller-owned reference List<T>.
    ///
    /// Unlike List.AddRange or list_assign, the native marshaler grows only to
    /// the required size, clears every unused reference, and publishes one edit.
    /// Validation and any fallible allocation precede publication. This does
    /// not alter normal managed List<T> allocation or mutation policy.
    pub fn list_replace_reference_output(
        &mut self,
        object: ObjectRef,
        element: &TypeHandle,
        values: Vec<Value>,
    ) -> Result<()> {
        let actual = self.object_type_data(self.heap.get(object)?);
        let ty = self.collection_native_base(&actual)?;
        if !ty.is_builtin()
            || self.base_type_name(&ty)? != LIST
            || ty.generic_args.as_slice() != std::slice::from_ref(element)
            || self.is_value_type(element)?
        {
            return Err(argument("expected the exact reference List<T> output"));
        }
        let ObjectData::Instance { fields, .. } = self.heap.get(object)? else {
            return Err(invalid("List requires an instance"));
        };
        // Pre-resolve these keys using the same mechanics as the ordinary
        // List methods, including Mono's selected corlib storage overlay.
        let data_key = self.list_storage_field(&actual, DATA)?;
        let count_key = self.list_storage_field(&actual, COUNT)?;
        let version_key = self.list_storage_field(&actual, VERSION)?;
        let field = |key| {
            fields
                .get(key)
                .ok_or_else(|| invalid("List output storage is uninitialized"))
        };
        let old = field(&data_key)?.as_object()?;
        let old_count = usize::try_from(field(&count_key)?.as_i32()?)
            .map_err(|_| invalid("negative List count"))?;
        let new_version = field(&version_key)?.as_i32()?.wrapping_add(1);
        let ObjectData::Array {
            element_type,
            lengths,
            lower_bounds,
            elements: crate::value::Elements::Values(items),
        } = self.heap.get(old)?
        else {
            return Err(invalid("List output requires a reference vector"));
        };
        let capacity = items.len();
        if element_type != element
            || lengths.as_slice() != [capacity]
            || lower_bounds.as_slice() != [0]
            || old_count > capacity
        {
            return Err(invalid("List output has inconsistent storage"));
        }
        let length = values.len();
        let new_count = count(length)?;
        for value in &values {
            if !matches!(value, Value::Null | Value::Object(_))
                || !self.value_fits(value, element)?
            {
                return Err(argument("List output element type"));
            }
        }

        let replacement = if length > capacity {
            // Construct the complete new vector first. A rejected allocation
            // cannot change the caller's object, version, or old array.
            Some(self.make_array(element.clone(), values)?)
        } else {
            let ObjectData::Array {
                elements: crate::value::Elements::Values(items),
                ..
            } = self.heap.get_mut(old)?
            else {
                return Err(invalid("List output backing changed"));
            };
            for (slot, value) in items[..length].iter_mut().zip(values) {
                *slot = value;
            }
            items[length..].fill(Value::Null);
            None
        };

        let ObjectData::Instance { fields, .. } = self.heap.get_mut(object)? else {
            return Err(invalid("List output receiver changed"));
        };
        // The instance's field map is unchanged since validation; no guest
        // call or collection re-entry occurs in the publication phase.
        if let Some(data) = replacement {
            *fields.get_mut(&data_key).expect("validated List backing field") = Value::Object(data);
        }
        *fields.get_mut(&count_key).expect("validated List count field") = Value::I32(new_count);
        *fields.get_mut(&version_key).expect("validated List version field") =
            Value::I32(new_version);
        Ok(())
    }

    /// Grow a typed List with an exact, live read-only span payload.
    /// This preserves the List's identity and installs a new typed
    /// backing atomically after validating and copying the span contents.
    /// Used by verified engine interop without a List layout reinterpretation.
    pub fn list_grow_from_readonly_span(
        &mut self,
        object: ObjectRef,
        source: &Value,
        max_items: usize,
    ) -> Result<()> {
        let actual = self.object_type_data(self.heap.get(object)?);
        let list = self.collection_native_base(&actual)?;
        if self.base_type_name(&list)? != LIST || list.generic_args.len() != 1 {
            return Err(argument("expected constructed List<T> output"));
        }
        let (span, _, _, length) = self.span_parts(source)?;
        let size = usize::try_from(length).map_err(|_| argument("invalid span length"))?;
        let element = &list.generic_args[0];
        if self.base_type_name(&span)? != "System.ReadOnlySpan`1"
            || span.generic_args.as_slice() != std::slice::from_ref(element)
            || self.list_has_references(element)?
            || size > max_items
            || size <= self.list_number(object, CAPACITY)? as usize
        {
            return Err(argument("invalid typed List growth from readonly span"));
        }
        let size = count(size)?;
        let (copied_type, values) = self.span_elements(source)?;
        if &copied_type != element || values.len() != size as usize {
            return Err(argument("inconsistent typed List span contents"));
        }
        let replacement = self.make_array(element.clone(), values)?;
        let _root = self.root(replacement)?;
        self.list_put(object, DATA, Value::Object(replacement))?;
        self.list_put(object, CAPACITY, Value::I32(size))?;
        self.list_put(object, COUNT, Value::I32(size))?;
        self.list_bump(object)
    }

    pub(crate) fn list_marshal_set_count(
        &mut self,
        object: ObjectRef,
        count: usize,
    ) -> VmResult<()> {
        let actual = self.object_type_data(self.heap.get(object)?);
        let ty = self.collection_native_base(&actual)?;
        let (data, old) = self.list_storage(object)?;
        self.list_ensure(object, &ty, count)?;
        if count < old && self.list_has_references(&ty.generic_args[0])? {
            let default = self.default_value(&ty.generic_args[0])?;
            for at in count..old {
                self.list_set(data, at, default.clone())?;
            }
        }
        self.list_put(object, COUNT, Value::I32(super::count(count)?))?;
        self.list_bump(object)?;
        Ok(())
    }
    pub(super) fn list_construct_source(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        source: Value,
    ) -> VmResult<()> {
        if matches!(source, Value::Null) {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "collection"));
        }
        let element = &ty.generic_args[0];
        let collection = self.list_type(
            "System.Collections.Generic.ICollection`1",
            std::slice::from_ref(element),
        );
        if self.assignable(&source, &collection)? {
            let size = self
                .linq_interface(
                    source.clone(),
                    "System.Collections.Generic.ICollection`1",
                    vec![element.clone()],
                    "get_Count",
                    vec![],
                    TypeSig::I4,
                    &[],
                )?
                .ok_or_else(|| invalid("Count returned void"))?
                .as_i32()?;
            if size < 0 {
                return Err(
                    managed("System.OverflowException", "negative collection count").into(),
                );
            }
            self.list_initialize(object, ty, vec![], size as usize)?;
            if size > 0 {
                let data = self.list_data(object)?;
                self.list_source_copy(source, element, data, 0, size as usize)?;
                self.list_put(object, COUNT, Value::I32(size))?;
            }
            return Ok(());
        }
        self.list_initialize(object, ty, vec![], 0)?;
        self.list_insert_source(object, ty, 0, source, false)
    }
    pub(super) fn list_insert_source(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        index: usize,
        source: Value,
        insertion: bool,
    ) -> VmResult<()> {
        if matches!(source, Value::Null) {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "collection"));
        }
        let (_, size) = self.list_storage(object)?;
        if index > size {
            return Err(self.completion_parameter_error("System.ArgumentOutOfRangeException", "index"));
        }
        let element = &ty.generic_args[0];
        let collection = self.list_type(
            "System.Collections.Generic.ICollection`1",
            std::slice::from_ref(element),
        );
        if self.assignable(&source, &collection)? {
            let amount = self
                .linq_interface(
                    source.clone(),
                    "System.Collections.Generic.ICollection`1",
                    vec![element.clone()],
                    "get_Count",
                    vec![],
                    TypeSig::I4,
                    &[],
                )?
                .ok_or_else(|| invalid("Count returned void"))?
                .as_i32()?;
            if amount < 0 {
                return Err(
                    managed("System.OverflowException", "negative collection count").into(),
                );
            }
            if amount == 0 {
                return Ok(());
            }
            let amount = amount as usize;
            // ICollection.Count is guest code and may mutate the destination.
            // CoreCLR reads the live size after that callback; AddRange appends
            // there while InsertRange retains its caller-supplied index.
            let (_, size) = self.list_storage(object)?;
            let index = if insertion { index } else { size };
            self.list_ensure(
                object,
                ty,
                size.checked_add(amount).ok_or_else(|| range("count"))?,
            )?;
            let data = self.list_data(object)?;
            for at in (index..size).rev() {
                let value = self.list_at(data, at)?;
                self.list_set(data, at + amount, value)?;
            }
            if source == Value::Object(object) {
                // The preceding shift preserves the original prefix and moves
                // the suffix out of the insertion window.
                for at in 0..index {
                    let value = self.list_at(data, at)?;
                    self.list_set(data, index + at, value)?;
                }
                for at in index..size {
                    let value = self.list_at(data, at + amount)?;
                    self.list_set(data, index + at, value)?;
                }
            } else {
                self.list_source_copy(source, element, data, index, amount)?;
            }
            // CopyTo can also mutate Count or replace storage. Preserve its
            // observable effects and apply the final += count to the live field.
            let live_size = self.list_storage(object)?.1;
            self.list_put(object, COUNT, Value::I32(count(live_size.checked_add(amount)
                .ok_or_else(|| range("count"))?)?))?;
            self.list_bump(object)?;
            return Ok(());
        }
        let en = self.linq_enumerator(source, element)?;
        let mark = self.transient_roots.len();
        self.transient_roots.push(en.clone());
        let result = (|| {
            let mut at = index;
            while self.linq_next(&en)? {
                self.list_tick()?;
                let value = self.linq_current(&en, element)?;
                let target = if insertion { at } else { self.list_storage(object)?.1 };
                self.list_insert_one(object, ty, target, value)?;
                at += 1;
            }
            Ok(())
        })();
        let result = self.complete_with_cleanup(result, std::slice::from_ref(&en), |rt| {
            rt.linq_dispose(en.clone())
        });
        self.transient_roots.truncate(mark);
        result
    }
}
