//! Immediate operators with explicit defaults, from-end indices and selected keys.
use super::*;

impl Runtime {
    pub(super) fn linq_index_terminal(
        &mut self,
        source: Value,
        input: &TypeHandle,
        encoded: i32,
        or_default: bool,
    ) -> VmResult<Value> {
        let mut requested = encoded;
        let from_end = encoded < 0;
        let count = if from_end {
            self.linq_try_count(&source, input)?
        } else {
            None
        };
        if let Some(count) = count {
            requested = count - !encoded;
        }
        let list = self.linq_modern_type(
            "System.Collections.Generic.IList`1",
            std::slice::from_ref(input),
        );
        if self.assignable(&source, &list)? {
            if !or_default {
                return self.linq_list_item(source, input, requested);
            }
            let count = self
                .linq_try_count(&source, input)?
                .ok_or_else(|| invalid("list Count unavailable"))?;
            return if requested >= 0 && requested < count {
                self.linq_list_item(source, input, requested)
            } else {
                Ok(self.default_value(input)?)
            };
        }
        let unknown_tail = from_end && count.is_none();
        let result = if (!unknown_tail && requested < 0) || (unknown_tail && !encoded == 0) {
            None
        } else {
            let mark = self.transient_roots.len();
            self.transient_roots.push(source.clone());
            let outcome: VmResult<Option<Value>> = (|| {
                let en = self.linq_enumerator(source, input)?;
                self.transient_roots.push(en.clone());
                let result = (|| {
                    if unknown_tail {
                        let data = self.linq_array(input.clone(), vec![])?;
                        self.transient_roots.push(data.clone());
                        let limit = (!encoded) as usize;
                        let mut head = 0;
                        while self.linq_next(&en)? {
                            self.linq_work()?;
                            let value = self.linq_current(&en, input)?;
                            self.linq_ring_push(&data, &mut head, limit, value)?;
                        }
                        Ok(if self.linq_len(&data)? == limit {
                            Some(self.linq_at(&data, head)?)
                        } else {
                            None
                        })
                    } else {
                        let mut index = 0;
                        while self.linq_next(&en)? {
                            self.linq_work()?;
                            if index == requested {
                                return Ok(Some(self.linq_current(&en, input)?));
                            }
                            index += 1;
                        }
                        Ok(None)
                    }
                })();
                // A selected reference must stay live while guest Dispose runs.
                let mut roots = vec![en.clone()];
                if let Ok(Some(value)) = &result {
                    roots.push(value.clone());
                }
                self.complete_with_cleanup(result, &roots, |rt| rt.linq_dispose(en))
            })();
            self.transient_roots.truncate(mark);
            outcome?
        };
        match result {
            Some(value) => Ok(value),
            None if or_default => Ok(self.default_value(input)?),
            None => Err(managed("System.ArgumentOutOfRangeException", "index").into()),
        }
    }

    pub(super) fn linq_explicit_default(
        &mut self,
        name: &str,
        args: &[Value],
        input: &TypeHandle,
    ) -> VmResult<Value> {
        let predicate = if args.len() == 3 {
            not_null(&args[1], "predicate")?;
            Some(args[1].clone())
        } else {
            None
        };
        let default = args.last().unwrap().clone();
        let source = args[0].clone();
        let first = name == "FirstOrDefault";
        let last = name == "LastOrDefault";
        let list = self.linq_modern_type(
            "System.Collections.Generic.IList`1",
            std::slice::from_ref(input),
        );
        if (predicate.is_none() || last) && self.assignable(&source, &list)? {
            let count = self
                .linq_try_count(&source, input)?
                .ok_or_else(|| invalid("list Count unavailable"))?;
            if let Some(predicate) = predicate.as_ref() {
                for index in (0..count).rev() {
                    self.linq_work()?;
                    let value = self.linq_list_item(source.clone(), input, index)?;
                    let mark = self.transient_roots.len();
                    self.transient_roots.push(value.clone());
                    let result =
                        self.linq_delegate(predicate.clone(), std::slice::from_ref(&value));
                    self.transient_roots.truncate(mark);
                    if result?.as_i32()? != 0 {
                        return Ok(value);
                    }
                }
                return Ok(default);
            }
            if count == 0 {
                return Ok(default);
            }
            if !first && !last && count != 1 {
                return Err(managed(
                    "System.InvalidOperationException",
                    "Sequence contains more than one element",
                )
                .into());
            }
            return self.linq_list_item(source, input, if last { count - 1 } else { 0 });
        }
        let mark = self.transient_roots.len();
        self.transient_roots.push(default.clone());
        let result = (|| {
            let en = self.linq_enumerator(source, input)?;
            self.transient_roots.push(en.clone());
            let best_slot = self.transient_roots.len();
            self.transient_roots.push(default.clone());
            let result = (|| {
                let mut found = false;
                let mut best = default;
                while self.linq_next(&en)? {
                    self.linq_work()?;
                    if found && !last && !first && predicate.is_none() {
                        return Err(managed(
                            "System.InvalidOperationException",
                            "Sequence contains more than one element",
                        )
                        .into());
                    }
                    let value = self.linq_current(&en, input)?;
                    let item_mark = self.transient_roots.len();
                    self.transient_roots.push(value.clone());
                    let matches = if let Some(predicate) = &predicate {
                        self.linq_delegate(predicate.clone(), std::slice::from_ref(&value))
                            .and_then(|v| Ok(v.as_i32()? != 0))
                    } else {
                        Ok(true)
                    };
                    self.transient_roots.truncate(item_mark);
                    if !matches? {
                        continue;
                    }
                    if first {
                        return Ok(value);
                    }
                    if found && !last {
                        return Err(managed(
                            "System.InvalidOperationException",
                            "Sequence contains more than one matching element",
                        )
                        .into());
                    }
                    found = true;
                    best = value;
                    self.transient_roots[best_slot] = best.clone();
                }
                Ok(best)
            })();
            let mut roots = vec![en.clone()];
            if let Ok(value) = &result {
                roots.push(value.clone());
            }
            self.complete_with_cleanup(result, &roots, |rt| rt.linq_dispose(en))
        })();
        self.transient_roots.truncate(mark);
        result
    }

    fn linq_key_is_null(&self, key: &Value, ty: &TypeHandle) -> Result<bool> {
        Ok(matches!(key, Value::Null)
            || self.nullable_inner(ty)?.is_some() && !self.nullable_parts(key)?.0)
    }
    pub(super) fn linq_extreme_by(
        &mut self,
        maximum: bool,
        args: &[Value],
        input: &TypeHandle,
        key_type: &TypeHandle,
    ) -> VmResult<Value> {
        not_null(&args[1], "keySelector")?;
        let comparer = args.get(2).cloned().unwrap_or(Value::Null);
        let mark = self.transient_roots.len();
        let result = (|| {
            let en = self.linq_enumerator(args[0].clone(), input)?;
            self.transient_roots.push(en.clone());
            let best_slot = self.transient_roots.len();
            self.transient_roots.extend([Value::Null, Value::Null]);
            let result = (|| {
                if !self.linq_next(&en)? {
                    return if !self.is_value_type(input)? || self.nullable_inner(input)?.is_some() {
                        Ok(self.default_value(input)?)
                    } else {
                        Err(no_elements().into())
                    };
                }
                let mut best = self.linq_current(&en, input)?;
                self.transient_roots[best_slot] = best.clone();
                let mut best_key =
                    self.linq_delegate(args[1].clone(), std::slice::from_ref(&best))?;
                self.transient_roots[best_slot + 1] = best_key.clone();
                while self.linq_next(&en)? {
                    self.linq_work()?;
                    let value = self.linq_current(&en, input)?;
                    let item_mark = self.transient_roots.len();
                    self.transient_roots.push(value.clone());
                    let update: VmResult<Option<Value>> = (|| {
                        let key =
                            self.linq_delegate(args[1].clone(), std::slice::from_ref(&value))?;
                        self.transient_roots.push(key.clone());
                        if self.linq_key_is_null(&key, key_type)? {
                            return Ok(None);
                        }
                        if self.linq_key_is_null(&best_key, key_type)? {
                            return Ok(Some(key));
                        }
                        let cmp = self.linq_compare(key_type, &key, &best_key, &comparer)?;
                        Ok(if if maximum { cmp > 0 } else { cmp < 0 } {
                            Some(key)
                        } else {
                            None
                        })
                    })();
                    self.transient_roots.truncate(item_mark);
                    if let Some(key) = update? {
                        best = value;
                        best_key = key;
                        self.transient_roots[best_slot] = best.clone();
                        self.transient_roots[best_slot + 1] = best_key.clone();
                    }
                }
                Ok(best)
            })();
            self.complete_with_cleanup(result, std::slice::from_ref(&en), |rt| {
                rt.linq_dispose(en.clone())
            })
        })();
        self.transient_roots.truncate(mark);
        result
    }
}
