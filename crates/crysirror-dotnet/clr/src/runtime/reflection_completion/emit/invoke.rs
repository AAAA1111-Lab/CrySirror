use super::*;

impl Runtime {
    pub(super) fn emit_parameter_api(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        params: &[&str],
        returned: &str,
    ) -> VmResult<Option<Value>> {
        if !params.is_empty() {
            return Err(emit_unsupported(e));
        }
        let parameter = &args[0];
        let value = match (e.name.as_str(), returned) {
            ("get_Name", "System.String") => self.emit_get(parameter, NAME)?,
            ("get_Position", "System.Int32") => self.emit_get(parameter, INDEX)?,
            ("get_Attributes", "System.Reflection.ParameterAttributes") => {
                self.emit_get(parameter, FLAGS)?
            }
            ("get_Member", "System.Reflection.MemberInfo") => self.emit_get(parameter, METHOD)?,
            ("get_ParameterType", "System.Type") => {
                let Value::Token(RuntimeToken::Type(ty)) =
                    self.emit_get(parameter, LOCAL_TYPE_FIELD)?
                else {
                    return Err(invalid("emitted parameter type").into());
                };
                Value::Object(self.reflection_object(RuntimeToken::Type(ty))?)
            }
            (
                "get_IsIn" | "get_IsOut" | "get_IsOptional" | "get_IsLcid" | "get_IsRetval",
                "System.Boolean",
            ) => {
                let mask = match e.name.as_str() {
                    "get_IsIn" => 1,
                    "get_IsOut" => 2,
                    "get_IsLcid" => 4,
                    "get_IsRetval" => 8,
                    _ => 16,
                };
                Value::I32(i32::from(
                    self.emit_get(parameter, FLAGS)?.as_i32()? & mask != 0,
                ))
            }
            ("get_HasDefaultValue", "System.Boolean") => Value::I32(0),
            ("get_DefaultValue" | "get_RawDefaultValue", "System.Object") => self
                .reflection_sentinel(if self.emit_get(parameter, FLAGS)?.as_i32()? & 16 != 0 {
                    MISSING
                } else {
                    DBNULL
                })?,
            ("GetRequiredCustomModifiers" | "GetOptionalCustomModifiers", "System.Type[]") => {
                self.emit_array("System.Type", Vec::new())?
            }
            _ => return Err(emit_unsupported(e)),
        };
        Ok(Some(value))
    }

    pub(super) fn emit_reflect_invoke(
        &mut self,
        method: &Value,
        input: &Value,
        flags: i32,
        binder: &Value,
        culture: &Value,
    ) -> VmResult<Value> {
        self.emit_freeze(method)?;
        let (parameters, returned) = self.emit_signature(method)?;
        let originals = if matches!(input, Value::Null) {
            Vec::new()
        } else {
            self.array_elements(input)?
        };
        if parameters.len() != originals.len() {
            return Err(managed(
                "System.Reflection.TargetParameterCountException",
                "emitted method parameter count",
            )
            .into());
        }
        let mut values = Vec::new();
        let mut writebacks = Vec::new();
        for (index, (ty, original)) in parameters.iter().zip(&originals).enumerate() {
            if self.reflection_is_sentinel(original, MISSING)? {
                return Err(argument("dynamic parameter has no default value").into());
            }
            let (value, copied) =
                self.reflection_convert_argument(original.clone(), ty, binder, culture, flags)?;
            self.transient_roots.push(value.clone());
            if let Some((element, CompoundTypeKind::ByRef)) =
                self.compound_elements.get(ty).cloned()
            {
                let cell = self.make_array(element.clone(), vec![value])?;
                let address = ManagedByRef::ArrayElement {
                    array: cell,
                    index: 0,
                };
                let value = Value::ByRef(address.clone());
                self.transient_roots.push(value.clone());
                values.push(value);
                writebacks.push((index, element, Some(address), Value::Null));
            } else {
                if copied == Some(true) {
                    writebacks.push((index, ty.clone(), None, value.clone()));
                }
                values.push(value);
            }
        }
        let outcome = self.with_exception_boundary(|vm| vm.emit_execute(method, &values));
        let result = match outcome {
            Ok(value) => value,
            Err(error) => {
                let error = self.normalize_trap(error);
                if flags & DO_NOT_WRAP != 0 {
                    return Err(error);
                }
                return Err(match error {
                    Trap::Exception(inner) => {
                        self.transient_roots.push(Value::Object(inner));
                        let ty = self.builtin_type("System.Reflection.TargetInvocationException");
                        Trap::Exception(self.heap.allocate(ObjectData::Exception {
                            ty,
                            message:
                                "Exception has been thrown by the target of an invocation.".into(),
                            inner: Some(inner),
                            stack_trace: Vec::new(),
                        })?)
                    }
                    error => error,
                });
            }
        };
        if let Some(value) = &result {
            self.transient_roots.push(value.clone());
        }
        for (index, ty, address, direct) in writebacks {
            let value = if let Some(address) = address {
                self.read_byref(&address)?
            } else {
                direct
            };
            let value = self.box_for_type(value, &ty)?;
            self.transient_roots.push(value.clone());
            let array = input.as_object()?;
            let element = match self.heap.get(array)? {
                ObjectData::Array { element_type, .. } => element_type.clone(),
                _ => return Err(invalid("emitted parameter list storage").into()),
            };
            if !self.assignable(&value, &element)? {
                return Err(managed(
                    "System.ArrayTypeMismatchException",
                    "emitted parameter copyback mismatch",
                )
                .into());
            }
            self.write_byref(&ManagedByRef::ArrayElement { array, index }, value)?;
        }
        match result {
            None => Ok(Value::Null),
            Some(Value::ByRef(address)) => {
                let Some((element, CompoundTypeKind::ByRef)) =
                    self.compound_elements.get(&returned).cloned()
                else {
                    return Err(invalid_il().into());
                };
                self.box_for_type(self.read_byref(&address)?, &element)
                    .map_err(Into::into)
            }
            Some(value) => self.box_for_type(value, &returned).map_err(Into::into),
        }
    }
}
