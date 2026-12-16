//! CoreCLR 8 collection constructors inspect Count before initializing the
//! destination, then select exact Dictionary/array/List paths or enumeration.
//! Comparer identity is reference identity here; Object.Equals is not called.
use super::*;

impl Runtime {
    pub(super) fn dict_source_capacity(
        &mut self,
        source: &Value,
        pair: &TypeHandle,
        dictionary: bool,
    ) -> VmResult<i32> {
        if matches!(source, Value::Null) {
            return Ok(0);
        }
        let collection = self.dict_type(
            "System.Collections.Generic.ICollection`1",
            std::slice::from_ref(pair),
        );
        if !dictionary && !self.assignable(source, &collection)? {
            return Ok(0);
        }
        self.linq_interface(
            source.clone(),
            "System.Collections.Generic.ICollection`1",
            vec![pair.clone()],
            "get_Count",
            vec![],
            TypeSig::I4,
            &[],
        )?
        .ok_or_else(|| invalid("Dictionary source Count returned void"))?
        .as_i32()
        .map_err(Into::into)
    }

    fn dict_copy_existing_entries(
        &mut self,
        object: ObjectRef,
        source: ObjectRef,
        same_comparer: bool,
        ty: &TypeHandle,
    ) -> VmResult<()> {
        let length = self.dict_number(source, USED)? as usize;
        let data = self.dict_array(source, DATA)?;
        let next = self.dict_array(source, NEXT)?;
        let hashes = self.dict_array(source, HASHES)?;
        // CoreCLR captures the old Entry[] and its used length. A comparer
        // callback can resize or clear the source, but must not invalidate the
        // captured storage or collect values in it.
        let _data = self.heap.root(data)?;
        let _next = self.heap.root(next)?;
        let _hashes = self.heap.root(hashes)?;
        if !same_comparer {
            let pair = self.dict_type(PAIR, &ty.generic_args);
            for index in 0..length {
                self.dict_tick()?;
                if self.dict_at(next, index)?.as_i32()? >= -1 {
                    let entry = self.dict_at(data, index)?;
                    let (key, value) = self.ordered_pair_parts(&entry, &pair)?;
                    self.dict_insert(object, ty, key, value, 0)?;
                }
            }
            return Ok(());
        }
        let target_data = self.dict_array(object, DATA)?;
        let target_hashes = self.dict_array(object, HASHES)?;
        let target_next = self.dict_array(object, NEXT)?;
        let target_buckets = self.dict_array(object, BUCKETS)?;
        let _target_roots = [target_data, target_hashes, target_next, target_buckets]
            .into_iter()
            .map(|array| self.heap.root(array))
            .collect::<Result<Vec<_>>>()?;
        let capacity = self.dict_number(object, CAPACITY)? as usize;
        let mut destination = 0;
        for index in 0..length {
            self.dict_tick()?;
            if self.dict_at(next, index)?.as_i32()? < -1 {
                continue;
            }
            let hash = self.dict_at(hashes, index)?.as_i32()?;
            if capacity == 0 || destination >= capacity {
                return Err(invalid("Dictionary source changed during copying").into());
            }
            let bucket = hash as u32 as usize % capacity;
            let head = self.dict_at(target_buckets, bucket)?;
            // Internal packed numeric pairs contain no GC references.
            // Copy the exact eight bytes (including signed zero / NaN bits)
            // without allocating a temporary managed KeyValuePair. Reborrow
            // after dict_tick: it can switch managed threads.
            let raw = match self.heap.get(data)? {
                ObjectData::Array { elements, .. } => elements.packed()
                    .filter(|p| p.stride() == 8)
                    .and_then(|p| p.bytes().chunks_exact(8).nth(index))
                    .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok()),
                _ => None,
            };
            if let Some(raw) = raw
                && let ObjectData::Array { elements, .. } = self.heap.get_mut(target_data)?
                && let Some(slot) = elements.packed_mut().filter(|p| p.stride() == 8)
                    .and_then(|p| p.bytes_mut().chunks_exact_mut(8).nth(destination))
            {
                slot.copy_from_slice(&raw);
            } else {
                let entry = self.dict_at(data, index)?;
                self.dict_set(target_data, destination, entry)?;
            }
            self.dict_set(target_hashes, destination, Value::I32(hash))?;
            self.dict_set(target_next, destination, head)?;
            self.dict_set(target_buckets, bucket, Value::I32(count(destination)?))?;
            destination += 1;
        }
        self.dict_put(object, USED, Value::I32(count(destination)?))?;
        self.dict_put(object, COUNT, Value::I32(count(destination)?))?;
        self.dict_put(object, FREE, Value::I32(-1))?;
        // CopyEntries does not increment the constructor's zero version.
        self.dict_bump(object, false)?;
        Ok(())
    }

    pub(super) fn dict_construct_from_source(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        source: Value,
    ) -> VmResult<()> {
        let pair = self.dict_type(PAIR, &ty.generic_args);
        let actual = self.value_type(&source)?;
        if actual == *ty {
            let other = source.as_object()?;
            if self.dict_number(other, COUNT)? == 0 {
                return Ok(());
            }
            let comparer = self.dict_comparer(object, ty, true)?;
            let source_comparer = self.dict_comparer(other, ty, true)?;
            return self.dict_copy_existing_entries(object, other, comparer == source_comparer, ty);
        }
        let span = match self.heap.get(source.as_object()?)? {
            ObjectData::Array {
                element_type,
                lengths,
                lower_bounds,
                elements,
            } if element_type == &pair && lengths.len() == 1 && lower_bounds == &[0] => {
                Some((source.as_object()?, elements.len()))
            }
            ObjectData::Instance { ty: actual, .. }
                if actual.is_builtin()
                    && actual.generic_args == [pair.clone()]
                    && self.base_type_name(actual)? == "System.Collections.Generic.List`1" =>
            {
                self.linq_list_span(source.as_object()?)?
            }
            _ => None,
        };
        if let Some((array, length)) = span {
            let _array = self.heap.root(array)?;
            for index in 0..length {
                self.dict_tick()?;
                let entry = self.dict_at(array, index)?;
                let (key, value) = self.ordered_pair_parts(&entry, &pair)?;
                self.dict_insert(object, ty, key, value, 0)?;
            }
            return Ok(());
        }
        let iterator = self.linq_enumerator(source, &pair)?;
        let mark = self.transient_roots.len();
        self.transient_roots.push(iterator.clone());
        let result = (|| {
            while self.linq_next(&iterator)? {
                self.dict_tick()?;
                let entry = self.linq_current(&iterator, &pair)?;
                let (key, value) = self.ordered_pair_parts(&entry, &pair)?;
                self.dict_insert(object, ty, key, value, 0)?;
            }
            Ok(())
        })();
        let result =
            self.complete_with_cleanup(result, std::slice::from_ref(&iterator), |runtime| {
                runtime.linq_dispose(iterator.clone())
            });
        self.transient_roots.truncate(mark);
        result
    }
}
