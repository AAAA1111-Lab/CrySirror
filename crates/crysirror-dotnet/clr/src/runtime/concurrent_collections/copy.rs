use super::*;

/// The non-generic queue copy falls through Array.Copy; stack copy falls
/// through List<T>.CopyTo. The latter translates ArrayTypeMismatchException
/// only for ICollection.CopyTo, while element casts still throw InvalidCast.
impl Runtime {
    pub(super) fn cc_linear_copy(
        &mut self,
        values: &[Value],
        element: &TypeHandle,
        array: &Value,
        index: i32,
        nongeneric: bool,
        stack: bool,
    ) -> VmResult<()> {
        let (target, destination) = self.cc_array(array)?;
        if index < 0 {
            return Err(range("index").into());
        }
        let index = index as usize;
        if index > destination.len() || values.len() > destination.len() - index {
            return Err(argument("destination array is too short").into());
        }
        let source_value = self.is_value_type(element)?;
        let target_value = self.is_value_type(&target)?;
        let fast_store = !stack
            && (!nongeneric
                || &target == element
                || !source_value && !target_value && self.type_assignable(&target, element)?);
        let invalid_array = || {
            if stack && nongeneric {
                argument("invalid array type")
            } else {
                managed("System.ArrayTypeMismatchException", "invalid array type")
            }
        };
        let source_storage = self
            .enum_storage_type(element)?
            .unwrap_or_else(|| element.clone());
        let target_storage = self
            .enum_storage_type(&target)?
            .unwrap_or_else(|| target.clone());
        let numeric = !fast_store && source_value && target_value && element != &target;
        if numeric
            && (!source_storage.is_builtin()
                || !target_storage.is_builtin()
                || !primitive_copy_allowed(source_storage.token, target_storage.token))
        {
            return Err(invalid_array().into());
        }
        if !fast_store && source_value != target_value {
            let (concrete, reference) = if source_value {
                (element, &target)
            } else {
                (&target, element)
            };
            let concrete = self
                .nullable_inner(concrete)?
                .unwrap_or_else(|| concrete.clone());
            if !self.type_assignable(&concrete, reference)? {
                return Err(invalid_array().into());
            }
        }
        if !fast_store
            && !source_value
            && !target_value
            && !self.type_assignable(element, &target)?
            && !self.type_assignable(&target, element)?
            && !self.cc_copy_interface(element)?
            && !self.cc_copy_interface(&target)?
        {
            return Err(invalid_array().into());
        }
        let mark = self.transient_roots.len();
        self.transient_roots.extend_from_slice(values);
        let result = (|| {
            for (offset, value) in values.iter().enumerate() {
                let value = if numeric {
                    primitive_copy_value(value, source_storage.token, target_storage.token)?
                } else if !fast_store && source_value && !target_value {
                    self.box_for_type(value.clone(), element)?
                } else if !fast_store && !source_value && target_value {
                    self.unbox_for_type(value.clone(), &target)?
                } else {
                    value.clone()
                };
                if !self.value_fits(&value, &target)? {
                    return Err(managed(
                        if fast_store {
                            "System.ArrayTypeMismatchException"
                        } else {
                            "System.InvalidCastException"
                        },
                        "array element type mismatch",
                    )
                    .into());
                }
                self.cc_array_set(array.as_object()?, index + offset, value)?;
            }
            Ok(())
        })();
        self.transient_roots.truncate(mark);
        result
    }

    fn cc_copy_interface(&mut self, ty: &TypeHandle) -> Result<bool> {
        if !ty.is_builtin() {
            return Ok(self.assembly(ty.assembly)?.type_def(ty.token)?.flags & 0x20 != 0);
        }
        Ok(matches!(
            self.base_type_name(ty)?.as_str(),
            "System.Collections.Concurrent.IProducerConsumerCollection`1"
                | "System.Collections.Generic.IAsyncEnumerable`1"
                | "System.Collections.Generic.IAsyncEnumerator`1"
                | "System.Collections.Generic.ICollection`1"
                | "System.Collections.Generic.IComparer`1"
                | "System.Collections.Generic.IDictionary`2"
                | "System.Collections.Generic.IEnumerable`1"
                | "System.Collections.Generic.IEnumerator`1"
                | "System.Collections.Generic.IEqualityComparer`1"
                | "System.Collections.Generic.IList`1"
                | "System.Collections.Generic.IReadOnlyCollection`1"
                | "System.Collections.Generic.IReadOnlyDictionary`2"
                | "System.Collections.Generic.IReadOnlyList`1"
                | "System.Collections.Generic.IReadOnlySet`1"
                | "System.Collections.Generic.ISet`1"
                | "System.Collections.ICollection"
                | "System.Collections.IComparer"
                | "System.Collections.IDictionary"
                | "System.Collections.IDictionaryEnumerator"
                | "System.Collections.IEnumerable"
                | "System.Collections.IEnumerator"
                | "System.Collections.IEqualityComparer"
                | "System.Collections.IList"
                | "System.IAsyncDisposable"
                | "System.ICloneable"
                | "System.IComparable"
                | "System.IComparable`1"
                | "System.IConvertible"
                | "System.IDisposable"
                | "System.IEquatable`1"
                | "System.IFormatProvider"
                | "System.IFormattable"
                | "System.IObservable`1"
                | "System.IObserver`1"
                | "System.Linq.IGrouping`2"
                | "System.Linq.ILookup`2"
                | "System.Linq.IOrderedEnumerable`1"
                | "System.Runtime.CompilerServices.IAsyncStateMachine"
                | "System.Runtime.CompilerServices.ICriticalNotifyCompletion"
                | "System.Runtime.CompilerServices.INotifyCompletion"
                | "System.Runtime.Serialization.ISerializable"
                | "System.Threading.Tasks.Sources.IValueTaskSource"
                | "System.Threading.Tasks.Sources.IValueTaskSource`1"
        ))
    }
}

fn primitive_copy_allowed(source: u32, target: u32) -> bool {
    match source {
        2 => target == 2,
        3 => matches!(target, 3 | 7..=13),
        4 => matches!(target, 4..=6 | 8 | 10 | 12 | 13),
        5 => matches!(target, 3..=13),
        6 => matches!(target, 6..=8 | 10 | 12 | 13),
        7 => matches!(target, 3 | 6..=13),
        8 => matches!(target, 8..=10 | 12 | 13),
        9 => matches!(target, 8..=13),
        10 | 11 => matches!(target, 10..=13),
        12 => matches!(target, 12 | 13),
        13 => target == 13,
        24 | 25 => matches!(target, 24 | 25),
        _ => false,
    }
}

fn primitive_copy_value(value: &Value, source: u32, target: u32) -> Result<Value> {
    if matches!(source, 24 | 25) {
        return Ok(value.clone());
    }
    let bits = match source {
        2 | 8 | 9 => value.as_i32()? as i64 as u64,
        3 | 7 => value.as_i32()? as u16 as u64,
        4 => value.as_i32()? as i8 as i64 as u64,
        5 => value.as_i32()? as u8 as u64,
        6 => value.as_i32()? as i16 as i64 as u64,
        10 | 11 => value.as_i64()? as u64,
        12 | 13 => 0,
        _ => return Err(invalid("invalid primitive array copy source")),
    };
    let unsigned = matches!(source, 3 | 5 | 7 | 9 | 11);
    let bits = if source == 9 {
        bits as u32 as u64
    } else {
        bits
    };
    Ok(match target {
        2 | 8 | 9 => Value::I32(bits as i32),
        3 | 7 => Value::I32(bits as u16 as i32),
        4 => Value::I32(bits as i8 as i32),
        5 => Value::I32(bits as u8 as i32),
        6 => Value::I32(bits as i16 as i32),
        10 | 11 => Value::I64(bits as i64),
        12 => Value::F32(if source == 12 {
            value.as_f32()?
        } else if unsigned {
            bits as f32
        } else {
            bits as i64 as f32
        }),
        13 => Value::F64(match source {
            12 => value.as_f32()? as f64,
            13 => value.as_f64()?,
            _ if unsigned => bits as f64,
            _ => bits as i64 as f64,
        }),
        _ => return Err(invalid("invalid primitive array copy target")),
    })
}
