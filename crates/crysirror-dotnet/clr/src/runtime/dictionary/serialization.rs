use super::*;
const INFO: &str = "System.Runtime.Serialization.SerializationInfo";
const CONTEXT: &str = "System.Runtime.Serialization.StreamingContext";
const SERIALIZED_INFO: u32 = 0xfb20_0015;
const SERIALIZED_CTOR: u32 = 0xfb20_0016;

fn serialization_error(message: &str) -> Error {
    managed(
        "System.Runtime.Serialization.SerializationException",
        message,
    )
}

impl Runtime {
    pub(crate) fn serialization_index_add(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        name: Value,
        index: i32,
    ) -> VmResult<bool> {
        self.dict_insert(object, ty, name, Value::I32(index), 2)
    }
    pub(crate) fn serialization_index_get(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        name: &Value,
    ) -> VmResult<Option<Value>> {
        self.dict_lookup(object, ty, name)
    }
    pub(super) fn dict_serialization_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        object: ObjectRef,
        ty: &TypeHandle,
        own: bool,
    ) -> Option<VmResult<Option<Value>>> {
        let owner = self.base_type_name(&e.owner).ok()?;
        let name = e.name.as_str();
        let info = self.builtin_type(INFO);
        let context = self.builtin_type(CONTEXT);
        if name == ".ctor" {
            // Let ordinary constructors retain their existing exact contract.
            let params = e
                .signature
                .params
                .iter()
                .map(|sig| self.resolve_sig(e.assembly, sig, &e.owner.generic_args, &[]))
                .collect::<Result<Vec<_>>>()
                .ok()?;
            if params != [info.clone(), context.clone()] {
                return None;
            }
        } else if !matches!(name, "GetObjectData" | "OnDeserialization") {
            return None;
        }
        Some((|| {
            let allowed = match name {
                ".ctor" => own,
                "GetObjectData" => own || owner == "System.Runtime.Serialization.ISerializable",
                "OnDeserialization" => {
                    own || owner == "System.Runtime.Serialization.IDeserializationCallback"
                }
                _ => false,
            };
            let params = if name == "OnDeserialization" {
                vec![TypeHandle::builtin(28)]
            } else {
                vec![info, context]
            };
            if !allowed || !self.dict_signature(e, args, &params, &TypeHandle::builtin(1)) {
                return Err(unsupported(e));
            }
            match name {
                ".ctor" => {
                    self.dict_initialize(object, ty, 0, Value::Null)?;
                    self.dict_put(object, SERIALIZED_CTOR, Value::I32(1))?;
                    self.dict_put(object, SERIALIZED_INFO, args[1].clone())?;
                }
                "GetObjectData" => self.dict_get_object_data(object, ty, &args[1])?,
                "OnDeserialization" => self.dict_on_deserialization(object, ty)?,
                _ => unreachable!(),
            }
            Ok(None)
        })())
    }
    fn dict_get_object_data(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        info: &Value,
    ) -> VmResult<()> {
        if matches!(info, Value::Null) {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "info"));
        }
        let info = info.as_object()?;
        let version = self.dict_number(object, VERSION)?;
        let integer = TypeHandle::builtin(8);
        let version = self.box_for_type(Value::I32(version), &integer)?;
        self.serialization_info_add(info, "Version", version, integer.clone())?;
        let comparer = self.dict_comparer(object, ty, false)?;
        let comparer_type = self.dict_type(
            "System.Collections.Generic.IEqualityComparer`1",
            &ty.generic_args[..1],
        );
        self.serialization_info_add(info, "Comparer", comparer, comparer_type)?;
        let capacity = self.dict_number(object, CAPACITY)?;
        let size = self.box_for_type(Value::I32(capacity), &integer)?;
        self.serialization_info_add(info, "HashSize", size, integer)?;
        if capacity != 0 {
            let pair = self.dict_type(PAIR, &ty.generic_args);
            let mut values = Vec::new();
            values
                .try_reserve_exact(self.dict_number(object, COUNT)? as usize)
                .map_err(|_| {
                    managed(
                        "System.OutOfMemoryException",
                        "serialized dictionary entries",
                    )
                })?;
            let data = self.dict_array(object, DATA)?;
            let next = self.dict_array(object, NEXT)?;
            for at in 0..self.dict_number(object, USED)? as usize {
                if self.dict_at(next, at)?.as_i32()? >= -1 {
                    values.push(self.dict_at(data, at)?);
                }
            }
            let array = Value::Object(self.make_array(pair.clone(), values)?);
            let array_type = self.compound_type(pair, CompoundTypeKind::Vector)?;
            self.serialization_info_add(info, "KeyValuePairs", array, array_type)?;
        }
        Ok(())
    }
    pub(super) fn dict_deserialization_initialize(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        requested: i32,
    ) -> VmResult<()> {
        if requested < 0 {
            return Err(
                managed("System.ArgumentException", "Hash table capacity overflow.").into(),
            );
        }
        let capacity = storage::prime(requested as usize)?;
        let pair = self.dict_type(PAIR, &ty.generic_args);
        let default = self.default_value(&pair)?;
        let mut replacements = Vec::new();
        for (token, element, default) in [
            (DATA, pair, default),
            (HASHES, TypeHandle::builtin(8), Value::I32(0)),
            (NEXT, TypeHandle::builtin(8), Value::I32(0)),
            (BUCKETS, TypeHandle::builtin(8), Value::I32(-1)),
        ] {
            let mut data = Vec::new();
            data.try_reserve_exact(capacity).map_err(|_| {
                managed(
                    "System.OutOfMemoryException",
                    "deserialized dictionary capacity",
                )
            })?;
            data.resize(capacity, default);
            replacements.push((token, Value::Object(self.make_array(element, data)?)));
        }
        // CoreCLR Initialize replaces arrays and the free-list head, but does
        // not reset count/freeCount/version. This matters after a failed callback.
        replacements.extend([
            (CAPACITY, Value::I32(count(capacity)?)),
            (FREE, Value::I32(-1)),
        ]);
        for (token, value) in replacements {
            self.dict_put(object, token, value)?;
        }
        self.dict_bump(object, false)?;
        Ok(())
    }
    fn dict_on_deserialization(&mut self, object: ObjectRef, ty: &TypeHandle) -> VmResult<()> {
        let info = self
            .dict_get(object, SERIALIZED_INFO)
            .unwrap_or(Value::Null);
        if matches!(info, Value::Null) {
            return Ok(());
        }
        let mark = self.transient_roots.len();
        self.transient_roots
            .extend([Value::Object(object), info.clone()]);
        let result = (|| {
            let info = info.as_object()?;
            let integer = TypeHandle::builtin(8);
            let version = self
                .serialization_info_get(info, "Version", &integer, true)?
                .as_i32()?;
            let capacity = self
                .serialization_info_get(info, "HashSize", &integer, true)?
                .as_i32()?;
            let comparer_type = self.dict_type(
                "System.Collections.Generic.IEqualityComparer`1",
                &ty.generic_args[..1],
            );
            let comparer = self.serialization_info_get(info, "Comparer", &comparer_type, false)?;
            if !matches!(comparer, Value::Null) && !self.assignable(&comparer, &comparer_type)? {
                return Err(managed(
                    "System.InvalidCastException",
                    "serialized comparer has the wrong type",
                )
                .into());
            }
            self.dict_put(object, COMPARER, comparer)?;
            if capacity != 0 {
                self.dict_deserialization_initialize(object, ty, capacity)?;
                let pair = self.dict_type(PAIR, &ty.generic_args);
                let array_type = self.compound_type(pair.clone(), CompoundTypeKind::Vector)?;
                let array =
                    self.serialization_info_get(info, "KeyValuePairs", &array_type, false)?;
                self.transient_roots.push(array.clone());
                if matches!(array, Value::Null) {
                    return Err(
                        serialization_error("The keys for this dictionary are missing.").into(),
                    );
                }
                if !self.assignable(&array, &array_type)? {
                    return Err(managed(
                        "System.InvalidCastException",
                        "serialized entries have the wrong type",
                    )
                    .into());
                }
                let length = match self.heap.get(array.as_object()?)? {
                    ObjectData::Array { elements, .. } => elements.len(),
                    _ => return Err(invalid("serialized pairs require an array").into()),
                };
                for at in 0..length {
                    self.dict_tick()?;
                    let value = self.dict_at(array.as_object()?, at)?;
                    let (key, value) = self.ordered_pair_parts(&value, &pair)?;
                    if matches!(key, Value::Null) {
                        return Err(
                            serialization_error("One of the serialized keys is null.").into()
                        );
                    }
                    self.dict_insert(object, ty, key, value, 0)?;
                }
            } else {
                // The zero-size branch ignores KeyValuePairs entirely.
                self.dict_put(object, CAPACITY, Value::I32(0))?;
            }
            self.dict_put(object, VERSION, Value::I32(version))?;
            self.dict_put(object, SERIALIZED_INFO, Value::Null)?;
            Ok(())
        })();
        self.transient_roots.truncate(mark);
        result
    }
    pub(super) fn dict_serialized_null_comparer(&self, object: ObjectRef) -> bool {
        self.dict_get(object, SERIALIZED_CTOR)
            .is_ok_and(|value| value == Value::I32(1))
            && self
                .dict_get(object, COMPARER)
                .is_ok_and(|value| matches!(value, Value::Null))
    }
}
