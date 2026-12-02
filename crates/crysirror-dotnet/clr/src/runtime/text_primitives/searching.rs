//! Selected String search overloads with UTF-16 range and validation contracts.
use super::*;

impl Runtime {
    pub(super) fn text_search_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        p: &[&str],
        r: &str,
    ) -> VmResult<Option<Value>> {
        let name = e.name.as_str();
        let contains = name == "Contains";
        let last = name.starts_with("Last");
        let any = name.ends_with("Any");
        if !e.signature.has_this
            || !e.owner.generic_args.is_empty()
            || r != if contains {
                "System.Boolean"
            } else {
                "System.Int32"
            }
        {
            return Err(unsupported(e));
        }
        let character = p.first() == Some(&"System.Char");
        let allowed = if any {
            matches!(
                p,
                ["System.Char[]"]
                    | ["System.Char[]", "System.Int32"]
                    | ["System.Char[]", "System.Int32", "System.Int32"]
            )
        } else if contains {
            matches!(
                p,
                ["System.Char"]
                    | ["System.String"]
                    | ["System.Char", "System.StringComparison"]
                    | ["System.String", "System.StringComparison"]
            )
        } else if character {
            matches!(
                p,
                ["System.Char"]
                    | ["System.Char", "System.Int32"]
                    | ["System.Char", "System.Int32", "System.Int32"]
            ) || !last && p == ["System.Char", "System.StringComparison"]
        } else {
            matches!(
                p,
                ["System.String"]
                    | ["System.String", "System.Int32"]
                    | ["System.String", "System.Int32", "System.Int32"]
                    | ["System.String", "System.StringComparison"]
                    | ["System.String", "System.Int32", "System.StringComparison"]
                    | [
                        "System.String",
                        "System.Int32",
                        "System.Int32",
                        "System.StringComparison"
                    ]
            )
        };
        if !allowed {
            return Err(unsupported(e));
        }
        if matches!(args[0], Value::Null) {
            return Err(managed("System.NullReferenceException", "string receiver is null").into());
        }
        if !character && matches!(args[1], Value::Null) {
            return Err(self.completion_parameter_error(
                "System.ArgumentNullException",
                if any { "anyOf" } else { "value" },
            ));
        }
        let comparison = if p.last() == Some(&"System.StringComparison") {
            args.last().unwrap().as_i32()?
        } else if character || contains || any {
            4
        } else {
            0
        };
        if !(0..=5).contains(&comparison) {
            return Err(
                self.completion_parameter_error("System.ArgumentException", "comparisonType")
            );
        }
        let text = self.string_value(&args[0])?;
        let integers = p
            .iter()
            .zip(&args[1..])
            .filter(|(kind, _)| **kind == "System.Int32")
            .map(|(_, value)| value.as_i32())
            .collect::<Result<Vec<_>>>()?;
        let mut start =
            integers
                .first()
                .copied()
                .unwrap_or(if last { text.len() as i32 - 1 } else { 0 });
        let mut count = integers.get(1).copied().unwrap_or_else(|| {
            if last {
                start.wrapping_add(1)
            } else {
                (text.len() as i32).wrapping_sub(start)
            }
        });
        let (begin, end) = if last {
            if character || any {
                if text.is_empty() {
                    return Ok(Some(Value::I32(-1)));
                }
                if start < 0 || start as usize >= text.len() {
                    return Err(self.completion_parameter_error(
                        "System.ArgumentOutOfRangeException",
                        "startIndex",
                    ));
                }
            } else {
                if start == text.len() as i32 {
                    start -= 1;
                    if count > 0 {
                        count -= 1
                    }
                }
                if start == -1 && text.is_empty() {
                    count = 0
                } else if start < 0 || start as usize >= text.len() {
                    return Err(self.completion_parameter_error(
                        "System.ArgumentOutOfRangeException",
                        "startIndex",
                    ));
                }
            }
            if count < 0 || i64::from(count) > i64::from(start) + 1 {
                return Err(
                    self.completion_parameter_error("System.ArgumentOutOfRangeException", "count")
                );
            }
            let end = (i64::from(start) + 1) as usize;
            (end - count as usize, end)
        } else {
            if start < 0 || start as usize > text.len() {
                return Err(self.completion_parameter_error(
                    "System.ArgumentOutOfRangeException",
                    "startIndex",
                ));
            }
            if count < 0 || count as usize > text.len() - start as usize {
                return Err(
                    self.completion_parameter_error("System.ArgumentOutOfRangeException", "count")
                );
            }
            (start as usize, start as usize + count as usize)
        };
        let found = if any {
            let values = match self.heap.get(args[1].as_object()?)? {
                ObjectData::Array {
                    element_type,
                    lengths,
                    lower_bounds,
                    elements,
                } if *element_type == TypeHandle::builtin(3)
                    && lengths.len() == 1
                    && lower_bounds == &[0] =>
                {
                    elements
                        .iter()
                        .map(|v| v.as_i32().map(|n| n as u16))
                        .collect::<Result<Vec<_>>>()?
                }
                _ => return Err(invalid("IndexOfAny requires char[]").into()),
            };
            self.text_work((end - begin).saturating_mul(values.len().max(1)))?;
            let source = &text[begin..end];
            let at = if last {
                source.iter().rposition(|u| values.contains(u))
            } else {
                source.iter().position(|u| values.contains(u))
            };
            at.map(|index| index as i32).unwrap_or(-1)
        } else {
            let pattern = if character {
                vec![args[1].as_i32()? as u16]
            } else {
                self.string_value(&args[1])?
            };
            self.globalization_find_string(&text[begin..end], &pattern, comparison, last)?
        };
        Ok(Some(Value::I32(if contains {
            i32::from(found >= 0)
        } else if found >= 0 {
            found + begin as i32
        } else {
            -1
        })))
    }
}
