use super::*;

fn constant_type(value: &Constant) -> Option<TypeHandle> {
    Some(TypeHandle::builtin(match value {
        Constant::Bool(_) => 2,
        Constant::Char(_) => 3,
        Constant::I1(_) => 4,
        Constant::U1(_) => 5,
        Constant::I2(_) => 6,
        Constant::U2(_) => 7,
        Constant::I4(_) => 8,
        Constant::U4(_) => 9,
        Constant::I8(_) => 10,
        Constant::U8(_) => 11,
        Constant::R4(_) => 12,
        Constant::R8(_) => 13,
        Constant::String(_) => 14,
        Constant::Null => return None,
    }))
}

impl Runtime {
    pub(super) fn reflection_parameter_default_call(
        &mut self,
        parameter: &Value,
        name: &str,
    ) -> VmResult<Value> {
        let (method, token, ty, flags, constant) = self.reflection_parameter_metadata(parameter)?;
        let object = parameter.as_object()?;
        let actual = self.value_type(parameter)?;
        let cache_key = field(&actual, NO_DEFAULT);
        let missing = match self.heap.get(object)? {
            ObjectData::Instance { fields, .. } => fields.get(&cache_key) == Some(&Value::I32(1)),
            _ => return Err(invalid("ParameterInfo storage is not an instance").into()),
        };
        let value = if missing || token == 0 {
            None
        } else if let Some(constant) = constant {
            let value = self.constant_value(constant.clone())?;
            let boxed = if let Some(mut storage) = constant_type(&constant) {
                if name != "get_RawDefaultValue" && self.enum_storage_type(&ty)?.is_some() {
                    storage = ty;
                }
                self.box_for_type(value, &storage)?
            } else {
                value
            };
            Some(boxed)
        } else if method.assembly == usize::MAX {
            None
        } else {
            self.reflection_attribute_constant(
                method.assembly,
                token,
                name == "get_RawDefaultValue",
            )?
        };
        let value = match value {
            Some(value) if !self.reflection_is_sentinel(&value, DBNULL)? => Some(value),
            _ => None,
        };
        if value.is_none() {
            if let ObjectData::Instance { fields, .. } = self.heap.get_mut(object)? {
                fields.insert(cache_key, Value::I32(1));
            }
        }
        if name == "get_HasDefaultValue" {
            return Ok(Value::I32(i32::from(value.is_some())));
        }
        match value {
            Some(value) => Ok(value),
            None => self
                .reflection_sentinel(if flags & 16 != 0 { MISSING } else { DBNULL })
                .map_err(Into::into),
        }
    }

    pub(super) fn reflection_argument_default(
        &mut self,
        method: &MethodHandle,
        index: usize,
    ) -> VmResult<Value> {
        let parameters = self.reflection_parameter_objects(method, false)?;
        let values = self.array_elements(&parameters)?;
        let parameter = values
            .get(index)
            .ok_or_else(|| invalid("default parameter index is out of range"))?;
        let value = self.reflection_parameter_default_call(parameter, "get_DefaultValue")?;
        if self.reflection_is_sentinel(&value, DBNULL)? {
            return Err(argument("Missing requires a default value").into());
        }
        // MethodBase.HandleTypeMissing deliberately reads DefaultValue twice;
        // a custom constant constructor/getter can observe both reads.
        let value = self.reflection_parameter_default_call(parameter, "get_DefaultValue")?;
        let (_, _, ty, _, _) = self.reflection_parameter_metadata(parameter)?;
        if !matches!(value, Value::Null) {
            if let Some(inner) = self.nullable_inner(&ty)? {
                if let Some(storage) = self.enum_storage_type(&inner)? {
                    let actual = self.value_type(&value)?;
                    let raw = self.unbox_for_type(value, &actual)?;
                    let number = match raw {
                        Value::I32(n) => i64::from(n),
                        Value::I64(n) => n,
                        _ => return Err(argument("invalid nullable enum default").into()),
                    };
                    let raw = match storage.token {
                        4 => Value::I32(number as i8 as i32),
                        5 => Value::I32(number as u8 as i32),
                        6 => Value::I32(number as i16 as i32),
                        7 => Value::I32(number as u16 as i32),
                        8 | 9 => Value::I32(number as i32),
                        10 | 11 => Value::I64(number),
                        _ => return Err(argument("invalid enum underlying type").into()),
                    };
                    return self.box_for_type(raw, &inner).map_err(Into::into);
                }
            }
        }
        Ok(value)
    }
}
