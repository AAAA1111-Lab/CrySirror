use super::*;

impl Runtime {
    pub(in crate::runtime::concurrent_collections) fn cc_dictionary_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        ty: &TypeHandle,
    ) -> VmResult<Option<Value>> {
        let owner = self.base_type_name(&e.owner)?;
        let own = e.owner == *ty;
        let dict = owner == "System.Collections.Generic.IDictionary`2";
        let readonly_dict = owner == "System.Collections.Generic.IReadOnlyDictionary`2";
        let pairs = owner == "System.Collections.Generic.ICollection`1";
        let readonly_collection = owner == "System.Collections.Generic.IReadOnlyCollection`1";
        let ngdict = owner == "System.Collections.IDictionary";
        let ngcollection = owner == "System.Collections.ICollection";
        let enumerable = matches!(
            owner.as_str(),
            "System.Collections.IEnumerable" | "System.Collections.Generic.IEnumerable`1"
        );
        let key = ty.generic_args[0].clone();
        let value = ty.generic_args[1].clone();
        let pair = self.cc_generic(PAIR, &ty.generic_args);
        let array = self.compound_type(pair.clone(), CompoundTypeKind::Vector)?;
        let byref = self.compound_type(value.clone(), CompoundTypeKind::ByRef)?;
        let source = self.cc_generic(
            "System.Collections.Generic.IEnumerable`1",
            std::slice::from_ref(&pair),
        );
        let comparer = self.cc_generic(
            "System.Collections.Generic.IEqualityComparer`1",
            std::slice::from_ref(&key),
        );
        let add_factory = self.cc_generic("System.Func`2", &[key.clone(), value.clone()]);
        let update_factory = self.cc_generic(
            "System.Func`3",
            &[key.clone(), value.clone(), value.clone()],
        );
        let void = TypeHandle::builtin(1);
        let bool_ty = TypeHandle::builtin(2);
        let int = TypeHandle::builtin(8);
        let object_ty = TypeHandle::builtin(28);
        let input_key = if ngdict {
            object_ty.clone()
        } else {
            key.clone()
        };
        let input_value = if ngdict {
            object_ty.clone()
        } else {
            value.clone()
        };
        let valid = match e.name.as_str() {
            ".ctor" if own => {
                self.cc_signature(e, args, &[], &void, 0)
                    || self.cc_signature(e, args, std::slice::from_ref(&comparer), &void, 0)
                    || self.cc_signature(e, args, std::slice::from_ref(&source), &void, 0)
                    || self.cc_signature(e, args, &[source.clone(), comparer.clone()], &void, 0)
                    || self.cc_signature(e, args, &[int.clone(), int.clone()], &void, 0)
                    || self.cc_signature(
                        e,
                        args,
                        &[int.clone(), int.clone(), comparer.clone()],
                        &void,
                        0,
                    )
                    || self.cc_signature(
                        e,
                        args,
                        &[int.clone(), source.clone(), comparer.clone()],
                        &void,
                        0,
                    )
            }
            "get_Count"
                if own
                    || dict
                    || readonly_dict
                    || pairs
                    || readonly_collection
                    || ngdict
                    || ngcollection =>
            {
                self.cc_signature(e, args, &[], &int, 0)
            }
            "get_IsEmpty" if own => self.cc_signature(e, args, &[], &bool_ty, 0),
            "get_Comparer" if own => self.cc_signature(e, args, &[], &comparer, 0),
            "get_IsReadOnly" if dict || pairs || ngdict => {
                self.cc_signature(e, args, &[], &bool_ty, 0)
            }
            "get_IsFixedSize" if ngdict => self.cc_signature(e, args, &[], &bool_ty, 0),
            "get_IsSynchronized" if ngcollection || ngdict => {
                self.cc_signature(e, args, &[], &bool_ty, 0)
            }
            "get_SyncRoot" if ngcollection || ngdict => {
                self.cc_signature(e, args, &[], &object_ty, 0)
            }
            "get_Keys" | "get_Values" if own || dict || readonly_dict || ngdict => {
                let t = if e.name == "get_Keys" { &key } else { &value };
                let result = if ngdict {
                    self.builtin_type("System.Collections.ICollection")
                } else {
                    self.cc_generic(
                        if readonly_dict {
                            "System.Collections.Generic.IEnumerable`1"
                        } else {
                            "System.Collections.Generic.ICollection`1"
                        },
                        std::slice::from_ref(t),
                    )
                };
                self.cc_signature(e, args, &[], &result, 0)
            }
            "Clear" if own || dict || pairs || ngdict => self.cc_signature(e, args, &[], &void, 0),
            "ToArray" if own => self.cc_signature(e, args, &[], &array, 0),
            "CopyTo" if dict || pairs || ngdict || ngcollection => {
                let target = if ngdict || ngcollection {
                    self.builtin_type("System.Array")
                } else {
                    array.clone()
                };
                self.cc_signature(e, args, &[target, int.clone()], &void, 0)
            }
            "GetEnumerator"
                if own
                    || dict
                    || readonly_dict
                    || pairs
                    || readonly_collection
                    || ngdict
                    || ngcollection
                    || enumerable =>
            {
                self.cc_enum_signature(e, args, &pair, true)
            }
            "get_Item" if own || dict || readonly_dict || ngdict => {
                self.cc_signature(e, args, std::slice::from_ref(&input_key), &input_value, 0)
            }
            "set_Item" if own || dict || ngdict => {
                self.cc_signature(e, args, &[input_key.clone(), input_value.clone()], &void, 0)
            }
            "ContainsKey" if own || dict || readonly_dict => {
                self.cc_signature(e, args, std::slice::from_ref(&key), &bool_ty, 0)
            }
            "Contains" if pairs || dict || ngdict => self.cc_signature(
                e,
                args,
                &[if ngdict {
                    object_ty.clone()
                } else {
                    pair.clone()
                }],
                &bool_ty,
                0,
            ),
            "TryGetValue" if own || dict || readonly_dict => {
                self.cc_signature(e, args, &[key.clone(), byref.clone()], &bool_ty, 0)
            }
            "TryAdd" if own => {
                self.cc_signature(e, args, &[key.clone(), value.clone()], &bool_ty, 0)
            }
            "TryUpdate" if own => self.cc_signature(
                e,
                args,
                &[key.clone(), value.clone(), value.clone()],
                &bool_ty,
                0,
            ),
            "TryRemove" if own => {
                self.cc_signature(e, args, &[key.clone(), byref.clone()], &bool_ty, 0)
            }
            "Add" if pairs => self.cc_signature(e, args, std::slice::from_ref(&pair), &void, 0),
            "Add" if dict || ngdict => {
                self.cc_signature(e, args, &[input_key.clone(), input_value.clone()], &void, 0)
            }
            "Remove" if pairs => {
                self.cc_signature(e, args, std::slice::from_ref(&pair), &bool_ty, 0)
            }
            "Remove" if dict || ngdict => self.cc_signature(
                e,
                args,
                std::slice::from_ref(&input_key),
                if ngdict { &void } else { &bool_ty },
                0,
            ),
            "GetOrAdd" if own && e.method_args.is_empty() => {
                self.cc_signature(e, args, &[key.clone(), value.clone()], &value, 0)
                    || self.cc_signature(e, args, &[key.clone(), add_factory.clone()], &value, 0)
            }
            "GetOrAdd" if own && e.method_args.len() == 1 => {
                let arg = e.method_args[0].clone();
                let factory =
                    self.cc_generic("System.Func`3", &[key.clone(), arg.clone(), value.clone()]);
                self.cc_signature(e, args, &[key.clone(), factory, arg], &value, 1)
            }
            "AddOrUpdate" if own && e.method_args.is_empty() => {
                self.cc_signature(
                    e,
                    args,
                    &[key.clone(), value.clone(), update_factory.clone()],
                    &value,
                    0,
                ) || self.cc_signature(
                    e,
                    args,
                    &[key.clone(), add_factory.clone(), update_factory.clone()],
                    &value,
                    0,
                )
            }
            "AddOrUpdate" if own && e.method_args.len() == 1 => {
                let arg = e.method_args[0].clone();
                let add =
                    self.cc_generic("System.Func`3", &[key.clone(), arg.clone(), value.clone()]);
                let update = self.cc_generic(
                    "System.Func`4",
                    &[key.clone(), value.clone(), arg.clone(), value.clone()],
                );
                self.cc_signature(e, args, &[key.clone(), add, update, arg], &value, 1)
            }
            _ => false,
        };
        if !valid {
            return Err(unsupported(e));
        }
        let object = args[0].as_object()?;
        match e.name.as_str() {
            ".ctor" => {
                let mut capacity = 31usize;
                let mut comparison = Value::Null;
                let mut input = None;
                if self.cc_signature(e, args, std::slice::from_ref(&comparer), &void, 0) {
                    comparison = args[1].clone();
                } else if self.cc_signature(e, args, std::slice::from_ref(&source), &void, 0) {
                    input = Some(args[1].clone());
                } else if self.cc_signature(e, args, &[source.clone(), comparer.clone()], &void, 0)
                {
                    input = Some(args[1].clone());
                    comparison = args[2].clone();
                } else if args.len() >= 3 {
                    let concurrency = args[1].as_i32()?;
                    if concurrency == 0 || concurrency < -1 {
                        return Err(range("concurrencyLevel").into());
                    }
                    if self.cc_signature(
                        e,
                        args,
                        &[int.clone(), source.clone(), comparer.clone()],
                        &void,
                        0,
                    ) {
                        input = Some(args[2].clone());
                        comparison = args[3].clone();
                    } else {
                        let requested = args[2].as_i32()?;
                        if requested < 0 {
                            return Err(range("capacity").into());
                        }
                        capacity = (requested as usize).max(concurrency.max(1) as usize);
                        if args.len() == 4 {
                            comparison = args[3].clone();
                        }
                    }
                }
                if matches!(input, Some(Value::Null)) {
                    return Err(null("collection").into());
                }
                self.cc_dict_initialize(object, capacity, comparison)?;
                if let Some(input) = input {
                    self.cc_source(input, &pair, |vm, item| {
                        let (key, value) = vm.ordered_pair_parts(&item, &pair)?;
                        if !vm.cc_dict_add(object, ty, key, value)?.0 {
                            return Err(argument("duplicate key").into());
                        }
                        Ok(())
                    })?;
                }
                Ok(None)
            }
            "get_Count" => Ok(Some(Value::I32(self.cc_number(object, COUNT)?))),
            "get_IsEmpty" => Ok(boolean(self.cc_number(object, COUNT)? == 0)),
            "get_Comparer" => self.cc_dict_comparer(object, ty, false).map(Some),
            "get_IsReadOnly" | "get_IsFixedSize" | "get_IsSynchronized" => Ok(boolean(false)),
            "get_SyncRoot" => Err(not_supported().into()),
            "Clear" => {
                if self.cc_number(object, COUNT)? != 0 {
                    let buckets = self.make_array(object_ty, vec![Value::Null; 31])?;
                    self.cc_put(object, BUCKETS, Value::Object(buckets))?;
                    self.cc_put(object, COUNT, Value::I32(0))?;
                    self.cc_bump(object)?;
                }
                Ok(None)
            }
            "ToArray" => {
                let data = self.cc_dict_pairs(object, ty)?;
                Ok(Some(Value::Object(self.make_array(pair, data)?)))
            }
            "CopyTo" => {
                let data = self.cc_dict_pairs(object, ty)?;
                let (target, _) = self.cc_array(&args[1])?;
                let entry_type = self.builtin_type(ENTRY);
                if (ngdict || ngcollection) && target == entry_type {
                    let mut entries = Vec::new();
                    for item in data {
                        let (k, v) = self.ordered_pair_parts(&item, &pair)?;
                        let k = self.box_for_type(k, &key)?;
                        let v = self.box_for_type(v, &value)?;
                        entries.push(self.ordered_pair(&entry_type, k, v));
                    }
                    self.cc_copy(
                        &entries,
                        &entry_type,
                        &args[1],
                        args[2].as_i32()?,
                        false,
                        CopyMode::Dictionary,
                    )?;
                } else {
                    self.cc_copy(
                        &data,
                        &pair,
                        &args[1],
                        args[2].as_i32()?,
                        ngdict || ngcollection,
                        CopyMode::Dictionary,
                    )?;
                }
                Ok(None)
            }
            "get_Keys" | "get_Values" => {
                let data = self.cc_dict_pairs(object, ty)?;
                let mut values = Vec::new();
                for item in data {
                    let (k, v) = self.ordered_pair_parts(&item, &pair)?;
                    values.push(if e.name == "get_Keys" { k } else { v });
                }
                let element = if e.name == "get_Keys" { key } else { value };
                Ok(Some(self.cc_new_snapshot_collection(element, values)?))
            }
            "GetEnumerator" => Ok(Some(self.cc_new_dictionary_enum(object, ty, ngdict)?)),
            _ => {
                let pair_operation = pairs || dict && e.name == "Contains";
                let (mut item, mut input) = if pair_operation {
                    self.ordered_pair_parts(&args[1], &pair)?
                } else {
                    (args[1].clone(), args.get(2).cloned().unwrap_or(Value::Null))
                };
                if matches!(item, Value::Null) {
                    return Err(null("key").into());
                }
                if ngdict {
                    if !self.assignable(&item, &key)? {
                        return match e.name.as_str() {
                            "get_Item" => Ok(Some(Value::Null)),
                            "Contains" => Ok(boolean(false)),
                            "Remove" => Ok(None),
                            _ => Err(argument("incorrect dictionary key type").into()),
                        };
                    }
                    item = self.unbox_for_type(item, &key)?;
                    if matches!(e.name.as_str(), "Add" | "set_Item") {
                        if matches!(input, Value::Null)
                            && self.is_value_type(&value)?
                            && self.nullable_inner(&value)?.is_none()
                        {
                            return Err(argument("incorrect dictionary value type").into());
                        }
                        input = self
                            .unbox_for_type(input, &value)
                            .map_err(|_| argument("incorrect dictionary value type"))?;
                    }
                }
                if self.nullable_inner(&key)?.is_some() && !self.nullable_parts(&item)?.0 {
                    return Err(null("key").into());
                }
                match e.name.as_str() {
                    "TryAdd" | "Add" => {
                        let added = self.cc_dict_add(object, ty, item, input)?.0;
                        if e.name == "Add" {
                            if !added {
                                return Err(argument("duplicate key").into());
                            }
                            Ok(None)
                        } else {
                            Ok(boolean(added))
                        }
                    }
                    "get_Item" => match self.cc_dict_get(object, ty, &item)? {
                        Some(item) => {
                            if ngdict {
                                self.box_for_type(item, &value)
                                    .map(Some)
                                    .map_err(Into::into)
                            } else {
                                Ok(Some(item))
                            }
                        }
                        None if ngdict => Ok(Some(Value::Null)),
                        None => Err(managed(
                            "System.Collections.Generic.KeyNotFoundException",
                            "key was not present",
                        )
                        .into()),
                    },
                    "set_Item" => {
                        self.cc_dict_set(object, ty, item, input)?;
                        Ok(None)
                    }
                    "ContainsKey" => Ok(boolean(self.cc_dict_get(object, ty, &item)?.is_some())),
                    "Contains" => {
                        let found = if pair_operation {
                            self.cc_dict_conditional(object, ty, &item, Some(&input), None, false)?
                                .is_some()
                        } else {
                            self.cc_dict_get(object, ty, &item)?.is_some()
                        };
                        Ok(boolean(found))
                    }
                    "TryGetValue" | "TryRemove" => {
                        let Value::ByRef(output) = &args[2] else {
                            return Err(invalid("dictionary Try requires an out reference").into());
                        };
                        let found = if e.name == "TryGetValue" {
                            self.cc_dict_get(object, ty, &item)?
                        } else {
                            self.cc_dict_conditional(object, ty, &item, None, None, true)?
                        };
                        let result = found.clone().unwrap_or(self.default_value(&value)?);
                        self.write_byref(output, result)?;
                        Ok(boolean(found.is_some()))
                    }
                    "TryUpdate" => Ok(boolean(
                        self.cc_dict_conditional(
                            object,
                            ty,
                            &item,
                            Some(&args[3]),
                            Some(input),
                            false,
                        )?
                        .is_some(),
                    )),
                    "Remove" => {
                        let removed = self
                            .cc_dict_conditional(
                                object,
                                ty,
                                &item,
                                if pair_operation { Some(&input) } else { None },
                                None,
                                true,
                            )?
                            .is_some();
                        Ok(if ngdict { None } else { boolean(removed) })
                    }
                    "GetOrAdd" => {
                        if !e.method_args.is_empty() {
                            return self
                                .cc_dict_get_or_add(object, ty, item, input, Some(args[3].clone()))
                                .map(Some);
                        }
                        if self.cc_signature(e, args, &[key, add_factory], &value, 0) {
                            self.cc_dict_get_or_add(object, ty, item, input, None)
                                .map(Some)
                        } else {
                            self.cc_dict_add(object, ty, item, input)
                                .map(|(_, value)| Some(value))
                        }
                    }
                    "AddOrUpdate" => {
                        let factory = !e.method_args.is_empty()
                            || self.cc_signature(
                                e,
                                args,
                                &[key, add_factory, update_factory],
                                &value,
                                0,
                            );
                        self.cc_dict_add_or_update(
                            object,
                            ty,
                            item,
                            input,
                            args[3].clone(),
                            factory,
                            args.get(4).cloned(),
                        )
                        .map(Some)
                    }
                    _ => Err(unsupported(e)),
                }
            }
        }
    }
}
