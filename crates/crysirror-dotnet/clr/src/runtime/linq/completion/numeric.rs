use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Number {
    I32,
    I64,
    F32,
    F64,
    Decimal,
}

#[cfg(test)]
mod integer_sum_host_tests {
    use super::*;

    #[test]
    fn integer_sum_budget_error_releases_list_and_backing_array_roots() {
        for mode in [
            LinqIntegerSumMode::Scalar,
            LinqIntegerSumMode::CoreClr8Vector128,
            LinqIntegerSumMode::CoreClr8Vector256,
        ] {
            for stress in [false, true] {
                let mut vm = Runtime::with_config(RuntimeConfig {
                    gc_stress: stress,
                    linq_integer_sum_mode: mode,
                    ..RuntimeConfig::default()
                });
                let mut ty = vm.builtin_type("System.Collections.Generic.List`1");
                ty.generic_args.push(TypeHandle::builtin(8));
                let object = vm
                    .list_new_values(&ty, vec![Value::I32(0); 1024], 2048)
                    .unwrap();
                let root = vm.root(object).unwrap();
                let (array, length) = vm.list_storage(object).unwrap();
                let mark = vm.transient_roots.len();
                vm.config.max_steps = Some(8);
                let result =
                    vm.linq_integer_sum_span(Value::Object(object), array, length, Number::I32);
                assert!(matches!(result, Err(Trap::Error(Error::ResourceLimit(_)))));
                assert_eq!(vm.transient_roots.len(), mark);
                vm.config.max_steps = None;
                drop(root);
                vm.collect_garbage().unwrap();
                assert!(matches!(vm.root(object), Err(Error::InvalidHandle(_))));
                assert!(matches!(vm.root(array), Err(Error::InvalidHandle(_))));
            }
        }
    }
}
fn floating(value: &Value) -> Result<f64> {
    match value {
        Value::F32(n) => Ok(f64::from(*n)),
        Value::F64(n) => Ok(*n),
        _ => Err(invalid("expected LINQ floating number")),
    }
}
struct NumericShape {
    input: TypeHandle,
    number: TypeHandle,
    result: TypeHandle,
    kind: Option<Number>,
    nullable: bool,
    selector: Option<Value>,
    comparer: Value,
    specialized: bool,
}

fn integer_sum_add(left: i64, right: i64, kind: Number) -> (i64, bool) {
    match kind {
        Number::I32 => {
            let (value, overflow) = (left as i32).overflowing_add(right as i32);
            (i64::from(value), overflow)
        }
        Number::I64 => left.overflowing_add(right),
        _ => unreachable!(),
    }
}

fn integer_sum_checked(left: i64, right: i64, kind: Number) -> Result<i64> {
    let (value, did_overflow) = integer_sum_add(left, right, kind);
    if did_overflow {
        Err(overflow())
    } else {
        Ok(value)
    }
}

impl Runtime {
    /// CoreCLR's TryGetSpan compares exact runtime types. An enum/unsigned
    /// array that can be viewed through an integer interface is not an exact
    /// integer array; a managed List subclass must also keep its enumerator.
    fn linq_integer_sum_storage(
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
                    && self.base_type_name(ty)? == "System.Collections.Generic.List`1"
                    && ty.generic_args.as_slice() == std::slice::from_ref(element) =>
            {
                self.list_storage(*object).map(Some)
            }
            _ => Ok(None),
        }
    }

    fn linq_integer_sum_at(
        &mut self,
        storage: ObjectRef,
        index: usize,
        kind: Number,
    ) -> VmResult<i64> {
        self.linq_work()?;
        let value = match self.heap.get(storage)? {
            ObjectData::Array { elements, .. } => elements
                .get(index)
                .ok_or_else(|| invalid("LINQ integer Sum span exceeds its backing array"))?,
            _ => return Err(invalid("LINQ integer Sum span is not an array").into()),
        };
        Ok(match kind {
            Number::I32 => i64::from(value.as_i32()?),
            Number::I64 => value.as_i64()?,
            _ => unreachable!(),
        })
    }

    /// Scalar simulation of dotnet/runtime v8.0.22 Sum.cs's MIT-licensed
    /// SumSignedIntegersVectorized reduction. The selected host profile fixes
    /// the lane width; neither the assembly TFM nor this process's CPU guesses
    /// a different overflow contract. This does not execute SIMD instructions.
    fn linq_integer_sum_span(
        &mut self,
        source: Value,
        storage: ObjectRef,
        length: usize,
        kind: Number,
    ) -> VmResult<Value> {
        let lanes = match (self.config.linq_integer_sum_mode, kind) {
            (LinqIntegerSumMode::Scalar, _) => 0,
            (LinqIntegerSumMode::CoreClr8Vector128, Number::I32) => 4,
            (LinqIntegerSumMode::CoreClr8Vector128, Number::I64) => 2,
            (LinqIntegerSumMode::CoreClr8Vector256, Number::I32) => 8,
            (LinqIntegerSumMode::CoreClr8Vector256, Number::I64) => 4,
            _ => unreachable!(),
        };
        let mark = self.transient_roots.len();
        self.transient_roots
            .extend([source, Value::Object(storage)]);
        let result = (|| {
            let mut sum = 0i64;
            if lanes <= 2 || length < lanes * 4 {
                for index in 0..length {
                    let value = self.linq_integer_sum_at(storage, index, kind)?;
                    sum = integer_sum_checked(sum, value, kind)?;
                }
            } else {
                let mut accumulator = [0i64; 8];
                let mut index = 0usize;
                let limit = length - lanes * 4;
                loop {
                    let mut did_overflow = false;
                    for _ in 0..4 {
                        for lane in 0..lanes {
                            let value = self.linq_integer_sum_at(storage, index + lane, kind)?;
                            let (next, overflowed) =
                                integer_sum_add(accumulator[lane], value, kind);
                            accumulator[lane] = next;
                            did_overflow |= overflowed;
                        }
                        index += lanes;
                    }
                    if did_overflow {
                        return Err(overflow().into());
                    }
                    if index >= limit {
                        break;
                    }
                }

                // The reference uses strict '<', so an exactly full final
                // vector can remain for the scalar tail after horizontal Sum.
                let limit = length - lanes;
                if index < limit {
                    let mut did_overflow = false;
                    loop {
                        for lane in 0..lanes {
                            let value = self.linq_integer_sum_at(storage, index + lane, kind)?;
                            let (next, overflowed) =
                                integer_sum_add(accumulator[lane], value, kind);
                            accumulator[lane] = next;
                            did_overflow |= overflowed;
                        }
                        index += lanes;
                        if index >= limit {
                            break;
                        }
                    }
                    if did_overflow {
                        return Err(overflow().into());
                    }
                }
                for value in &accumulator[..lanes] {
                    sum = integer_sum_checked(sum, *value, kind)?;
                }
                while index < length {
                    let value = self.linq_integer_sum_at(storage, index, kind)?;
                    sum = integer_sum_checked(sum, value, kind)?;
                    index += 1;
                }
            }
            Ok(match kind {
                Number::I32 => Value::I32(sum as i32),
                Number::I64 => Value::I64(sum),
                _ => unreachable!(),
            })
        })();
        self.transient_roots.truncate(mark);
        result
    }

    fn linq_number_kind(&self, ty: &TypeHandle) -> Result<Option<Number>> {
        Ok(if *ty == TypeHandle::builtin(8) {
            Some(Number::I32)
        } else if *ty == TypeHandle::builtin(10) {
            Some(Number::I64)
        } else if *ty == TypeHandle::builtin(12) {
            Some(Number::F32)
        } else if *ty == TypeHandle::builtin(13) {
            Some(Number::F64)
        } else if ty.is_builtin()
            && ty.generic_args.is_empty()
            && self.base_type_name(ty)? == "System.Decimal"
        {
            Some(Number::Decimal)
        } else {
            None
        })
    }
    fn linq_numeric_shape(&mut self, e: &ExternalMethod, args: &[Value]) -> VmResult<NumericShape> {
        let (parameters, result) = self.linq_completion_shape(e, args)?;
        let extreme = matches!(e.name.as_str(), "Min" | "Max");
        let arity = e.method_args.len();
        if parameters.is_empty() {
            return Err(unsupported(e));
        }
        let source = &parameters[0];
        if self.base_type_name(source)? != "System.Collections.Generic.IEnumerable`1"
            || source.generic_args.len() != 1
        {
            return Err(unsupported(e));
        }
        let input = source.generic_args[0].clone();
        let mut number = input.clone();
        let mut selector = None;
        let mut comparer = Value::Null;
        let mut specialized = arity == 0;
        let valid = match (arity, args.len()) {
            (0, 1) => true,
            (1, 1) if extreme => input == e.method_args[0],
            (1, 2) => {
                if input != e.method_args[0] {
                    false
                } else if self.base_type_name(&parameters[1])? == "System.Func`2"
                    && parameters[1].generic_args.len() == 2
                {
                    number = parameters[1].generic_args[1].clone();
                    selector = Some(args[1].clone());
                    specialized = true;
                    parameters[1].generic_args[0] == input
                } else if extreme {
                    comparer = args[1].clone();
                    parameters[1]
                        == self.linq_completion_type(
                            "System.Collections.Generic.IComparer`1",
                            std::slice::from_ref(&input),
                        )
                } else {
                    false
                }
            }
            (2, 2) if extreme => {
                number = e.method_args[1].clone();
                selector = Some(args[1].clone());
                input == e.method_args[0]
                    && parameters[1]
                        == self
                            .linq_completion_type("System.Func`2", &[input.clone(), number.clone()])
            }
            _ => false,
        };
        let inner = self.nullable_inner(&number)?;
        let nullable = inner.is_some();
        let scalar = inner.unwrap_or_else(|| number.clone());
        let kind = self.linq_number_kind(&scalar)?;
        if !valid || specialized && kind.is_none() {
            return Err(unsupported(e));
        }
        let mut expected = if e.name == "Average" && matches!(kind, Some(Number::I32 | Number::I64))
        {
            let double = TypeHandle::builtin(13);
            if nullable {
                self.linq_completion_type("System.Nullable`1", &[double])
            } else {
                double
            }
        } else {
            number.clone()
        };
        // All public Sum/Average overloads are the concrete numeric family.
        if !extreme && !specialized {
            return Err(unsupported(e));
        }
        if result != expected {
            return Err(unsupported(e));
        }
        // A generic Min/Max call uses Comparer<T>.Default. Keep its traversal
        // distinct from the dedicated floating overload's NaN short circuit.
        if !specialized {
            expected = number.clone();
        }
        Ok(NumericShape {
            input,
            number: if specialized { scalar } else { number },
            result: expected,
            kind,
            nullable,
            selector,
            comparer,
            specialized,
        })
    }

    pub(super) fn linq_numeric_complete(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<Value> {
        let shape = self.linq_numeric_shape(e, args)?;
        not_null(&args[0], "source")?;
        if let Some(selector) = &shape.selector {
            not_null(selector, "selector")?;
        }
        let name = e.name.as_str();
        let extreme = matches!(name, "Min" | "Max");
        if shape.selector.is_none()
            && !shape.nullable
            && (name == "Sum" || name == "Average" && shape.kind == Some(Number::I64))
        {
            if let Some(kind @ (Number::I32 | Number::I64)) = shape.kind {
                if let Some((storage, length)) =
                    self.linq_integer_sum_storage(&args[0], &shape.number)?
                {
                    // CoreCLR 8 Average<long,long,double> uses this same span
                    // Sum before dividing. Its checked overflow order is
                    // therefore part of the selected integer-Sum profile.
                    if name == "Average" && length == 0 {
                        return Err(no_elements().into());
                    }
                    let value =
                        self.linq_integer_sum_span(args[0].clone(), storage, length, kind)?;
                    return Ok(if name == "Average" {
                        Value::F64(value.as_i64()? as f64 / length as f64)
                    } else {
                        value
                    });
                }
            }
        }
        let span = shape.selector.is_none()
            && shape.specialized
            && !shape.nullable
            && match &args[0] {
                Value::Object(object) => match self.heap.get(*object)? {
                    ObjectData::Array { .. } => true,
                    ObjectData::Instance { ty, .. } => {
                        ty.is_builtin()
                            && self.base_type_name(ty)? == "System.Collections.Generic.List`1"
                    }
                    _ => false,
                },
                _ => false,
            };
        let en = self.linq_enumerator(args[0].clone(), &shape.input)?;
        let mark = self.transient_roots.len();
        self.transient_roots
            .extend([en.clone(), Value::Null, Value::Null]);
        let current_root = mark + 1;
        let accumulator_root = mark + 2;
        let mut acc = self.default_value(&shape.number)?;
        let mut integer_sum = 0i64;
        let mut float_sum = 0f64;
        let mut count = 0i64;
        let result: VmResult<Value> = (|| {
            while self.linq_next(&en)? {
                self.linq_work()?;
                let mut value = self.linq_current(&en, &shape.input)?;
                self.transient_roots[current_root] = value.clone();
                if let Some(selector) = &shape.selector {
                    value = self.linq_delegate(selector.clone(), &[value])?;
                    self.transient_roots[current_root] = value.clone();
                }
                if shape.nullable {
                    let (has, inner) = self.nullable_parts(&value)?;
                    if !has {
                        continue;
                    }
                    if shape.specialized {
                        value = inner;
                        self.transient_roots[current_root] = value.clone();
                    }
                } else if extreme && matches!(value, Value::Null) {
                    // Generic reference Min/Max ignore nulls, including an
                    // explicit comparer: it never receives a null element.
                    continue;
                }
                if extreme {
                    let replace = if count == 0 {
                        true
                    } else if shape.specialized {
                        match shape.kind {
                            Some(Number::I32) => {
                                if name == "Min" {
                                    value.as_i32()? < acc.as_i32()?
                                } else {
                                    value.as_i32()? > acc.as_i32()?
                                }
                            }
                            Some(Number::I64) => {
                                if name == "Min" {
                                    value.as_i64()? < acc.as_i64()?
                                } else {
                                    value.as_i64()? > acc.as_i64()?
                                }
                            }
                            Some(Number::F32 | Number::F64) => {
                                let x = floating(&value)?;
                                let a = floating(&acc)?;
                                if name == "Min" {
                                    x < a || x.is_nan()
                                } else {
                                    x > a || a.is_nan()
                                }
                            }
                            Some(Number::Decimal) => {
                                let order = self.decimal_linq_compare(&value, &acc)?;
                                if name == "Min" {
                                    order < 0
                                } else {
                                    order > 0
                                }
                            }
                            None => unreachable!(),
                        }
                    } else {
                        let order =
                            self.linq_compare(&shape.number, &value, &acc, &shape.comparer)?;
                        if name == "Min" {
                            order < 0
                        } else {
                            order > 0
                        }
                    };
                    if replace {
                        acc = value;
                        self.transient_roots[accumulator_root] = acc.clone();
                    }
                    count = 1;
                    if name == "Min"
                        && shape.specialized
                        && matches!(shape.kind, Some(Number::F32 | Number::F64))
                        && floating(&acc)?.is_nan()
                    {
                        break;
                    }
                    continue;
                }
                match shape.kind.unwrap() {
                    Number::I32 | Number::I64 => {
                        let n = if shape.kind == Some(Number::I32) {
                            i64::from(value.as_i32()?)
                        } else {
                            value.as_i64()?
                        };
                        integer_sum = integer_sum.checked_add(n).ok_or_else(overflow)?;
                        if name == "Sum"
                            && shape.kind == Some(Number::I32)
                            && i32::try_from(integer_sum).is_err()
                        {
                            return Err(overflow().into());
                        }
                    }
                    Number::F32 | Number::F64 => {
                        let n = floating(&value)?;
                        if name == "Average" && count == 0 && !span {
                            float_sum = n;
                        } else {
                            float_sum += n;
                        }
                    }
                    Number::Decimal => {
                        acc = if name == "Average" && count == 0 && !span {
                            value
                        } else {
                            self.decimal_linq_add(&acc, &value)?
                        };
                        self.transient_roots[accumulator_root] = acc.clone();
                    }
                }
                count = count.checked_add(1).ok_or_else(overflow)?;
            }
            if count == 0 && name != "Sum" {
                if shape.nullable {
                    return Ok(self.default_value(&shape.result)?);
                }
                if extreme && !self.is_value_type(&shape.number)? {
                    return Ok(Value::Null);
                }
                return Err(no_elements().into());
            }
            let value = if extreme {
                acc.clone()
            } else {
                match shape.kind.unwrap() {
                    Number::I32 if name == "Sum" => Value::I32(integer_sum as i32),
                    Number::I64 if name == "Sum" => Value::I64(integer_sum),
                    Number::I32 | Number::I64 => Value::F64(integer_sum as f64 / count as f64),
                    Number::F32 => Value::F32(
                        (if name == "Average" {
                            float_sum / count as f64
                        } else {
                            float_sum
                        }) as f32,
                    ),
                    Number::F64 => Value::F64(if name == "Average" {
                        float_sum / count as f64
                    } else {
                        float_sum
                    }),
                    Number::Decimal if name == "Average" => {
                        self.decimal_linq_divide_count(&acc, count)?
                    }
                    Number::Decimal => acc.clone(),
                }
            };
            Ok(if shape.nullable && shape.specialized {
                self.nullable_value(&shape.result, Some(value))?
            } else {
                value
            })
        })();
        if let Ok(value) = &result {
            self.transient_roots.push(value.clone());
        }
        let result = self.complete_with_cleanup(result, std::slice::from_ref(&en), |rt| {
            rt.linq_dispose(en.clone())
        });
        self.transient_roots.truncate(mark);
        result
    }
}
