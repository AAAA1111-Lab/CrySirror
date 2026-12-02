use super::*;
impl Runtime {
    pub(super) fn cc_new_snapshot_enum(
        &mut self,
        element: TypeHandle,
        values: Vec<Value>,
        strict: bool,
    ) -> VmResult<Value> {
        let data = self.make_array(element.clone(), values)?;
        self.cc_snapshot_enum_array(element, data, strict)
    }
    fn cc_snapshot_enum_array(
        &mut self,
        element: TypeHandle,
        data: ObjectRef,
        strict: bool,
    ) -> VmResult<Value> {
        let ty = self.cc_generic(SNAP_ENUM, std::slice::from_ref(&element));
        let current = self.default_value(&element)?;
        Ok(Value::Object(self.cc_instance(
            ty,
            vec![
                (DATA, Value::Object(data)),
                (POSITION, Value::I32(-1)),
                (CURRENT, current),
                (MODE, Value::I32(i32::from(strict))),
            ],
        )?))
    }
    pub(super) fn cc_new_snapshot_collection(
        &mut self,
        element: TypeHandle,
        values: Vec<Value>,
    ) -> VmResult<Value> {
        let data = self.make_array(element.clone(), values)?;
        let ty = self.cc_generic(SNAP_COLLECTION, &[element]);
        Ok(Value::Object(
            self.cc_instance(ty, vec![(DATA, Value::Object(data))])?,
        ))
    }
    pub(super) fn cc_new_dictionary_enum(
        &mut self,
        object: ObjectRef,
        ty: &TypeHandle,
        nongeneric: bool,
    ) -> VmResult<Value> {
        let iterator = self.cc_generic(
            if nongeneric {
                DICT_OBJECT_ENUM
            } else {
                DICT_ENUM
            },
            &ty.generic_args,
        );
        let pair = self.cc_generic(PAIR, &ty.generic_args);
        let current = self.default_value(&pair)?;
        Ok(Value::Object(self.cc_instance(
            iterator,
            vec![
                (OWNER, Value::Object(object)),
                (BUCKETS, Value::Null),
                (NODE, Value::Null),
                (POSITION, Value::I32(-1)),
                (CURRENT, current),
                (MODE, Value::I32(i32::from(nongeneric))),
            ],
        )?))
    }
    pub(super) fn cc_enum_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        ty: &TypeHandle,
        dictionary: bool,
    ) -> VmResult<Option<Value>> {
        let owner = self.base_type_name(&e.owner)?;
        let own = e.owner == *ty;
        let generic = owner == "System.Collections.Generic.IEnumerator`1";
        let nongeneric = owner == "System.Collections.IEnumerator";
        let entry = owner == "System.Collections.IDictionaryEnumerator";
        let disposable = owner == "System.IDisposable";
        let element = if dictionary {
            self.cc_generic(PAIR, &ty.generic_args)
        } else {
            ty.generic_args[0].clone()
        };
        let void = TypeHandle::builtin(1);
        let bool_ty = TypeHandle::builtin(2);
        let object_ty = TypeHandle::builtin(28);
        let valid = match e.name.as_str() {
            "MoveNext" if own || generic || nongeneric || entry => {
                self.cc_signature(e, args, &[], &bool_ty, 0)
            }
            "Reset" if own || generic || nongeneric || entry => {
                self.cc_signature(e, args, &[], &void, 0)
            }
            "Dispose" if own || generic || disposable => self.cc_signature(e, args, &[], &void, 0),
            "get_Current" if own || generic || nongeneric || entry => {
                let result = if nongeneric || entry {
                    object_ty.clone()
                } else if generic {
                    e.owner.generic_args[0].clone()
                } else {
                    element.clone()
                };
                self.cc_signature(e, args, &[], &result, 0)
            }
            "get_Key" | "get_Value" if entry => self.cc_signature(e, args, &[], &object_ty, 0),
            "get_Entry" if entry => {
                let result = self.builtin_type(ENTRY);
                self.cc_signature(e, args, &[], &result, 0)
            }
            _ => false,
        };
        if !valid {
            return Err(unsupported(e));
        }
        let object = args[0].as_object()?;
        let position = self.cc_number(object, POSITION)?;
        let mode = self.cc_number(object, MODE)?;
        if e.name.starts_with("get_") {
            if !dictionary && mode == 1 {
                let data = self.cc_get(object, DATA)?.as_object()?;
                if position < 0 || position as usize >= self.cc_array_len(data)? {
                    return Err(managed(
                        "System.InvalidOperationException",
                        "enumeration position is invalid",
                    )
                    .into());
                }
            }
            let current = self.cc_get(object, CURRENT)?;
            if dictionary && mode == 1 {
                let (key, value) = self.ordered_pair_parts(&current, &element)?;
                if e.name == "get_Key" {
                    return self
                        .box_for_type(key, &ty.generic_args[0])
                        .map(Some)
                        .map_err(Into::into);
                }
                if e.name == "get_Value" {
                    return self
                        .box_for_type(value, &ty.generic_args[1])
                        .map(Some)
                        .map_err(Into::into);
                }
                let key = self.box_for_type(key, &ty.generic_args[0])?;
                let value = self.box_for_type(value, &ty.generic_args[1])?;
                let entry_type = self.builtin_type(ENTRY);
                let entry = self.ordered_pair(&entry_type, key, value);
                return if e.name == "get_Entry" {
                    Ok(Some(entry))
                } else {
                    self.box_for_type(entry, &entry_type)
                        .map(Some)
                        .map_err(Into::into)
                };
            }
            return if nongeneric {
                self.box_for_type(current, &element)
                    .map(Some)
                    .map_err(Into::into)
            } else {
                Ok(Some(current))
            };
        }
        match e.name.as_str() {
            "Dispose" => Ok(None),
            "Reset" => {
                if !dictionary && mode == 0 {
                    return Err(not_supported().into());
                }
                self.cc_put(object, POSITION, Value::I32(-1))?;
                if dictionary {
                    self.cc_put(object, BUCKETS, Value::Null)?;
                    self.cc_put(object, NODE, Value::Null)?;
                    let empty = self.default_value(&element)?;
                    self.cc_put(object, CURRENT, empty)?;
                }
                Ok(None)
            }
            "MoveNext" if !dictionary => {
                if position == -2 {
                    return Ok(boolean(false));
                }
                let data = self.cc_get(object, DATA)?.as_object()?;
                let next = (position + 1) as usize;
                let length = self.cc_array_len(data)?;
                if next < length {
                    let value = self.cc_array_get(data, next)?;
                    self.cc_put(object, CURRENT, value)?;
                    self.cc_put(object, POSITION, Value::I32(next as i32))?;
                    Ok(boolean(true))
                } else {
                    self.cc_put(object, POSITION, Value::I32(length as i32))?;
                    Ok(boolean(false))
                }
            }
            "MoveNext" => {
                if position == -2 {
                    return Ok(boolean(false));
                }
                let buckets = if let Some(array) = self.cc_link(object, BUCKETS)? {
                    array
                } else {
                    let owner = self.cc_get(object, OWNER)?.as_object()?;
                    let array = self.cc_get(owner, BUCKETS)?.as_object()?;
                    self.cc_put(object, BUCKETS, Value::Object(array))?;
                    array
                };
                let mut index = position;
                let mut node = if let Some(current) = self.cc_link(object, NODE)? {
                    self.cc_get(current, NEXT)?
                } else {
                    Value::Null
                };
                while matches!(node, Value::Null) {
                    self.cc_charge(1)?;
                    index += 1;
                    if index as usize >= self.cc_array_len(buckets)? {
                        self.cc_put(object, POSITION, Value::I32(-2))?;
                        return Ok(boolean(false));
                    }
                    node = self.cc_array_get(buckets, index as usize)?;
                }
                let current = node.as_object()?;
                let pair = self.ordered_pair(
                    &element,
                    self.cc_get(current, KEY)?,
                    self.cc_get(current, VALUE)?,
                );
                self.cc_put(object, CURRENT, pair)?;
                self.cc_put(object, POSITION, Value::I32(index))?;
                self.cc_put(object, NODE, node)?;
                Ok(boolean(true))
            }
            _ => Err(unsupported(e)),
        }
    }
    pub(super) fn cc_snapshot_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        ty: &TypeHandle,
    ) -> VmResult<Option<Value>> {
        let owner = self.base_type_name(&e.owner)?;
        let generic_list = owner == "System.Collections.Generic.IList`1";
        let generic_collection = owner == "System.Collections.Generic.ICollection`1";
        let readonly_list = owner == "System.Collections.Generic.IReadOnlyList`1";
        let readonly_collection = owner == "System.Collections.Generic.IReadOnlyCollection`1";
        let nglist = owner == "System.Collections.IList";
        let ngcollection = owner == "System.Collections.ICollection";
        let enumerable = matches!(
            owner.as_str(),
            "System.Collections.IEnumerable" | "System.Collections.Generic.IEnumerable`1"
        );
        let element = ty.generic_args[0].clone();
        let void = TypeHandle::builtin(1);
        let int = TypeHandle::builtin(8);
        let bool_ty = TypeHandle::builtin(2);
        let object_ty = TypeHandle::builtin(28);
        let input = if nglist {
            object_ty.clone()
        } else {
            element.clone()
        };
        let valid = match e.name.as_str() {
            "get_Count"
                if generic_list
                    || generic_collection
                    || readonly_list
                    || readonly_collection
                    || nglist
                    || ngcollection =>
            {
                self.cc_signature(e, args, &[], &int, 0)
            }
            "get_IsReadOnly" if generic_list || generic_collection || nglist => {
                self.cc_signature(e, args, &[], &bool_ty, 0)
            }
            "get_IsFixedSize" if nglist => self.cc_signature(e, args, &[], &bool_ty, 0),
            "get_IsSynchronized" if nglist || ngcollection => {
                self.cc_signature(e, args, &[], &bool_ty, 0)
            }
            "get_SyncRoot" if nglist || ngcollection => {
                self.cc_signature(e, args, &[], &object_ty, 0)
            }
            "get_Item" if generic_list || readonly_list || nglist => {
                self.cc_signature(e, args, &[int.clone()], &input, 0)
            }
            "set_Item" if generic_list || nglist => {
                self.cc_signature(e, args, &[int.clone(), input.clone()], &void, 0)
            }
            "Contains" if generic_list || generic_collection || nglist => {
                self.cc_signature(e, args, std::slice::from_ref(&input), &bool_ty, 0)
            }
            "IndexOf" if generic_list || nglist => {
                self.cc_signature(e, args, std::slice::from_ref(&input), &int, 0)
            }
            "Add" if generic_list || generic_collection || nglist => self.cc_signature(
                e,
                args,
                std::slice::from_ref(&input),
                if nglist { &int } else { &void },
                0,
            ),
            "Remove" if generic_list || generic_collection || nglist => self.cc_signature(
                e,
                args,
                std::slice::from_ref(&input),
                if nglist { &void } else { &bool_ty },
                0,
            ),
            "Clear" if generic_list || generic_collection || nglist => {
                self.cc_signature(e, args, &[], &void, 0)
            }
            "Insert" if generic_list || nglist => {
                self.cc_signature(e, args, &[int.clone(), input.clone()], &void, 0)
            }
            "RemoveAt" if generic_list || nglist => {
                self.cc_signature(e, args, &[int.clone()], &void, 0)
            }
            "CopyTo" if generic_list || generic_collection || nglist || ngcollection => {
                let array = if nglist || ngcollection {
                    self.builtin_type("System.Array")
                } else {
                    self.compound_type(element.clone(), CompoundTypeKind::Vector)?
                };
                self.cc_signature(e, args, &[array, int.clone()], &void, 0)
            }
            "GetEnumerator"
                if generic_list
                    || generic_collection
                    || readonly_list
                    || readonly_collection
                    || nglist
                    || ngcollection
                    || enumerable =>
            {
                self.cc_enum_signature(e, args, &element, false)
            }
            _ => false,
        };
        if !valid {
            return Err(unsupported(e));
        }
        let object = args[0].as_object()?;
        let data = self.cc_get(object, DATA)?.as_object()?;
        match e.name.as_str() {
            "get_Count" => Ok(Some(Value::I32(self.cc_array_len(data)? as i32))),
            "get_IsReadOnly" | "get_IsFixedSize" => Ok(boolean(true)),
            "get_IsSynchronized" => Ok(boolean(false)),
            "get_SyncRoot" => Ok(Some(Value::Object(data))),
            "get_Item" => {
                let index = args[1].as_i32()?;
                if index < 0 || index as usize >= self.cc_array_len(data)? {
                    return Err(range("index").into());
                }
                let value = self.cc_array_get(data, index as usize)?;
                if nglist {
                    self.box_for_type(value, &element)
                        .map(Some)
                        .map_err(Into::into)
                } else {
                    Ok(Some(value))
                }
            }
            "GetEnumerator" => Ok(Some(self.cc_snapshot_enum_array(element, data, true)?)),
            "CopyTo" => {
                let (_, values) = self.cc_array(&Value::Object(data))?;
                let nongeneric = nglist || ngcollection;
                let (target, _) = self.cc_array(&args[1])?;
                let typed = target == element
                    || !self.is_value_type(&target)?
                        && !self.is_value_type(&element)?
                        && self.type_assignable(&target, &element)?;
                if !nongeneric || typed {
                    self.cc_linear_copy(
                        &values,
                        &element,
                        &args[1],
                        args[2].as_i32()?,
                        false,
                        true,
                    )?;
                } else {
                    self.cc_copy(
                        &values,
                        &element,
                        &args[1],
                        args[2].as_i32()?,
                        true,
                        CopyMode::ReadOnly,
                    )?;
                }
                Ok(None)
            }
            "Contains" | "IndexOf" => {
                let mut candidate = args[1].clone();
                if nglist {
                    if !self.assignable(&candidate, &element)? {
                        return if e.name == "Contains" {
                            Ok(boolean(false))
                        } else {
                            Ok(Some(Value::I32(-1)))
                        };
                    }
                    candidate = self.unbox_for_type(candidate, &element)?;
                }
                for index in 0..self.cc_array_len(data)? {
                    self.cc_work()?;
                    let value = self.cc_array_get(data, index)?;
                    if self.linq_equal(&element, &value, &candidate, &Value::Null)? {
                        return if e.name == "Contains" {
                            Ok(boolean(true))
                        } else {
                            Ok(Some(Value::I32(index as i32)))
                        };
                    }
                }
                if e.name == "Contains" {
                    Ok(boolean(false))
                } else {
                    Ok(Some(Value::I32(-1)))
                }
            }
            _ => Err(not_supported().into()),
        }
    }
}
