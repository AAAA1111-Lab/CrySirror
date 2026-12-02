use super::*;

impl Runtime {
    pub(super) fn linq_dictionary_complete(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<Value> {
        let (parameters, result) = self.linq_completion_shape(e, args)?;
        let arity = e.method_args.len();
        if !(2..=3).contains(&arity) || parameters.is_empty() {
            return Err(unsupported(e));
        }
        let source = &parameters[0];
        if self.base_type_name(source)? != "System.Collections.Generic.IEnumerable`1"
            || source.generic_args.len() != 1
        {
            return Err(unsupported(e));
        }
        let input = source.generic_args[0].clone();
        let mut pair_input = false;
        let mut tuple_input = false;
        let mut key_selector = None;
        let mut element_selector = None;
        let mut comparer = Value::Null;
        let entry_source = arity == 2
            && input.generic_args == e.method_args
            && matches!(
                self.base_type_name(&input)?.as_str(),
                "System.Collections.Generic.KeyValuePair`2" | "System.ValueTuple`2"
            );
        let (key, value) = if entry_source && args.len() <= 2 {
            let key = e.method_args[0].clone();
            let value = e.method_args[1].clone();
            let pair = self.linq_completion_type(
                "System.Collections.Generic.KeyValuePair`2",
                &[key.clone(), value.clone()],
            );
            let tuple =
                self.linq_completion_type("System.ValueTuple`2", &[key.clone(), value.clone()]);
            pair_input = input == pair;
            tuple_input = input == tuple;
            if !pair_input && !tuple_input {
                return Err(unsupported(e));
            }
            let mut expected = vec![source.clone()];
            if args.len() == 2 {
                expected.push(self.linq_completion_type(
                    "System.Collections.Generic.IEqualityComparer`1",
                    std::slice::from_ref(&key),
                ));
                comparer = args[1].clone();
            }
            if parameters != expected {
                return Err(unsupported(e));
            }
            (key, value)
        } else {
            if input != e.method_args[0] {
                return Err(unsupported(e));
            }
            let key = e.method_args[1].clone();
            let value = if arity == 3 {
                e.method_args[2].clone()
            } else {
                input.clone()
            };
            let mut expected = vec![
                source.clone(),
                self.linq_completion_type("System.Func`2", &[input.clone(), key.clone()]),
            ];
            key_selector = args.get(1).cloned();
            if arity == 3 {
                expected.push(
                    self.linq_completion_type("System.Func`2", &[input.clone(), value.clone()]),
                );
                element_selector = args.get(2).cloned();
            }
            if args.len() == expected.len() + 1 {
                expected.push(self.linq_completion_type(
                    "System.Collections.Generic.IEqualityComparer`1",
                    std::slice::from_ref(&key),
                ));
                comparer = args.last().cloned().unwrap();
            }
            if parameters != expected {
                return Err(unsupported(e));
            }
            (key, value)
        };
        let dictionary = self.linq_completion_type(
            "System.Collections.Generic.Dictionary`2",
            &[key.clone(), value],
        );
        if result != dictionary {
            return Err(unsupported(e));
        }
        not_null(&args[0], "source")?;
        if let Some(selector) = &key_selector {
            not_null(selector, "keySelector")?;
        }
        if let Some(selector) = &element_selector {
            not_null(selector, "elementSelector")?;
        }
        let known_count = self.linq_completion_count(&args[0], &input)?;
        let capacity = known_count.unwrap_or(0);
        let result = self.dictionary_new(&dictionary, capacity, comparer)?;
        if known_count == Some(0) {
            return Ok(result);
        }
        let mark = self.transient_roots.len();
        self.transient_roots
            .extend([result.clone(), Value::Null, Value::Null]);
        let current_root = mark + 1;
        let key_root = mark + 2;
        let built = (|| {
            let consume = |rt: &mut Runtime, current: Value| -> VmResult<()> {
                rt.transient_roots[current_root] = current.clone();
                let (k, v) = if pair_input {
                    rt.ordered_pair_parts(&current, &input)?
                } else if tuple_input {
                    let values = rt.tuple_values(&current)?;
                    (values[0].clone(), values[1].clone())
                } else {
                    let k = rt.linq_delegate(
                        key_selector.clone().unwrap(),
                        std::slice::from_ref(&current),
                    )?;
                    rt.transient_roots[key_root] = k.clone();
                    let v = if let Some(selector) = &element_selector {
                        rt.linq_delegate(selector.clone(), &[current])?
                    } else {
                        current
                    };
                    (k, v)
                };
                rt.dictionary_add(result.as_object()?, k, v)
            };
            // The selected CoreCLR 8 materializer uses List<T>'s enumerator.
            // Newer framework span optimizations have different reentrant
            // mutation behavior; do not infer a host version from AssemblyRef.
            let array_source = matches!(&args[0], Value::Object(object) if matches!(self.heap.get(*object)?, ObjectData::Array { .. }));
            if let Some((array, length)) = if array_source {
                self.linq_completion_span(&args[0], &input)?
            } else {
                None
            } {
                let _array_root = self.heap.root(array)?;
                for index in 0..length {
                    self.linq_work()?;
                    consume(self, self.linq_at(&Value::Object(array), index)?)?;
                }
                return Ok(result.clone());
            }
            let en = self.linq_enumerator(args[0].clone(), &input)?;
            self.transient_roots.push(en.clone());
            let built = (|| {
                while self.linq_next(&en)? {
                    self.linq_work()?;
                    let current = self.linq_current(&en, &input)?;
                    consume(self, current)?;
                }
                Ok(result.clone())
            })();
            self.complete_with_cleanup(built, &[en.clone(), result.clone()], |rt| {
                rt.linq_dispose(en)
            })
        })();
        self.transient_roots.truncate(mark);
        built
    }

    fn linq_completion_span(
        &self,
        source: &Value,
        element: &TypeHandle,
    ) -> Result<Option<(ObjectRef, usize)>> {
        let Value::Object(object) = source else {
            return Ok(None);
        };
        match self.heap.get(*object)? {
            ObjectData::Array {
                element_type,
                lengths,
                lower_bounds,
                elements,
            } if element_type == element && lengths.len() == 1 && lower_bounds == &[0] => {
                Ok(Some((*object, elements.len())))
            }
            ObjectData::Instance { ty, .. }
                if ty.is_builtin()
                    && ty.generic_args == [element.clone()]
                    && self.base_type_name(ty)? == "System.Collections.Generic.List`1" =>
            {
                self.linq_list_span(*object)
            }
            _ => Ok(None),
        }
    }

    pub(super) fn linq_materialize_complete(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<Value> {
        let (parameters, result) = self.linq_completion_shape(e, args)?;
        if e.method_args.len() != 1 {
            return Err(unsupported(e));
        }
        let input = e.method_args[0].clone();
        let array_type = self.compound_type(input.clone(), CompoundTypeKind::Vector)?;
        let list_type = self.linq_completion_type(
            "System.Collections.Generic.List`1",
            std::slice::from_ref(&input),
        );
        if parameters != [self.linq_completion_sequence(&input)]
            || result
                != if e.name == "ToArray" {
                    array_type
                } else {
                    list_type.clone()
                }
        {
            return Err(unsupported(e));
        }
        not_null(&args[0], "source")?;
        if let Some(source) = self.linq_shuffle_source(&args[0])? {
            let value = self.linq_materialize_complete(e, &[source])?;
            if e.name == "ToArray" {
                self.linq_shuffle_array(&value, self.linq_len(&value)?)?;
            } else {
                let (array, count) = self.list_storage(value.as_object()?)?;
                self.linq_shuffle_array(&Value::Object(array), count)?;
            }
            return Ok(value);
        }
        let (array, known) = self.linq_completion_buffer(args[0].clone(), &input)?;
        if e.name == "ToArray" {
            return Ok(array);
        }
        let values = self.linq_items(&array)?;
        let count = values.len();
        let list = self.serialization_new_list(&list_type, values)?;
        if !known && count != 0 {
            let mut capacity = 4usize;
            while capacity < count {
                capacity = capacity.saturating_mul(2);
            }
            let owner = list_type;
            let method = ExternalMethod {
                owner,
                name: "set_Capacity".into(),
                signature: sig(vec![TypeSig::I4], TypeSig::Void),
                assembly: usize::MAX,
                method_args: vec![],
                method_token: None,
            };
            self.call_external(
                &method,
                &[
                    Value::Object(list),
                    Value::I32(i32::try_from(capacity).map_err(|_| overflow())?),
                ],
            )?;
        }
        Ok(Value::Object(list))
    }
    pub(super) fn linq_completion_buffer(
        &mut self,
        source: Value,
        input: &TypeHandle,
    ) -> VmResult<(Value, bool)> {
        let collection = self.linq_completion_type(
            "System.Collections.Generic.ICollection`1",
            std::slice::from_ref(input),
        );
        let known = self.assignable(&source, &collection)?;
        let array = if let Some((array, len)) = self.linq_completion_span(&source, input)? {
            let values = (0..len)
                .map(|n| self.linq_at(&Value::Object(array), n))
                .collect::<Result<Vec<_>>>()?;
            self.linq_array(input.clone(), values)?
        } else if known {
            let count = self
                .linq_interface(
                    source.clone(),
                    "System.Collections.Generic.ICollection`1",
                    vec![input.clone()],
                    "get_Count",
                    vec![],
                    TypeSig::I4,
                    &[],
                )?
                .ok_or_else(|| invalid("ICollection.Count returned void"))?
                .as_i32()?;
            if count < 0 {
                return Err(overflow().into());
            }
            let mut values = Vec::new();
            values
                .try_reserve_exact(count as usize)
                .map_err(|_| managed("System.OutOfMemoryException", "LINQ materialization"))?;
            values.resize(count as usize, self.default_value(input)?);
            let array = self.linq_array(input.clone(), values)?;
            if count != 0 {
                let _array_root = self.heap.root(array.as_object()?)?;
                self.linq_interface(
                    source.clone(),
                    "System.Collections.Generic.ICollection`1",
                    vec![input.clone()],
                    "CopyTo",
                    vec![TypeSig::SzArray(Box::new(TypeSig::Var(0))), TypeSig::I4],
                    TypeSig::Void,
                    &[array.clone(), Value::I32(0)],
                )?;
            }
            array
        } else {
            self.linq_materialize(source.clone(), input)?
        };
        Ok((array, known))
    }
}
