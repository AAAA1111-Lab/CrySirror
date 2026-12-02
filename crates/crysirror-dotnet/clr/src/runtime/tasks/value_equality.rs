//! ValueTask equality observes the stored operation identity and short token.
//! It must not query or consume an IValueTaskSource, even for an obsolete token.
use super::*;

fn supported(vm: &Runtime, ty: &TypeHandle) -> Result<bool> {
    Ok(ty.is_builtin()
        && match vm.base_type_name(ty)?.as_str() {
            "System.Threading.Tasks.ValueTask" => ty.generic_args.is_empty(),
            "System.Threading.Tasks.ValueTask`1" => ty.generic_args.len() == 1,
            _ => false,
        })
}

fn roots(vm: &Runtime, values: &[&Value]) -> Result<Vec<RootedObject>> {
    let mut objects = Vec::new();
    for value in values {
        value.visit_object_refs(|object| objects.push(object));
    }
    objects
        .into_iter()
        .map(|value| vm.heap.root(value))
        .collect()
}

fn operation(vm: &Runtime, value: &Value) -> Result<Value> {
    let source = vm.async_get(value, SOURCE)?;
    if matches!(source, Value::Null) {
        vm.async_get(value, TASK)
    } else {
        Ok(source)
    }
}

fn equal(vm: &mut Runtime, ty: &TypeHandle, left: &Value, right: &Value) -> VmResult<bool> {
    let _inputs = roots(vm, &[left, right])?;
    let a = operation(vm, left)?;
    let b = operation(vm, right)?;
    if ty.generic_args.is_empty() || !matches!((&a, &b), (Value::Null, Value::Null)) {
        return Ok(a == b
            && vm.async_i32(left, VALUE_TASK_TOKEN, 0)? as i16
                == vm.async_i32(right, VALUE_TASK_TOKEN, 0)? as i16);
    }
    let left = vm
        .async_value_task_result(left, ty)?
        .ok_or_else(|| invalid("generic ValueTask lacks its result"))?;
    let right = vm
        .async_value_task_result(right, ty)?
        .ok_or_else(|| invalid("generic ValueTask lacks its result"))?;
    let _results = roots(vm, &[&left, &right])?;
    vm.linq_equal(&ty.generic_args[0], &left, &right, &Value::Null)
}

fn hash(vm: &mut Runtime, ty: &TypeHandle, value: &Value) -> VmResult<i32> {
    let _input = roots(vm, &[value])?;
    let operation = operation(vm, value)?;
    if !matches!(operation, Value::Null) {
        let ty = vm.value_type(&operation)?;
        vm.modern_hash(&operation, &ty)
    } else if let Some(result_type) = ty.generic_args.first() {
        let result = vm
            .async_value_task_result(value, ty)?
            .ok_or_else(|| invalid("generic ValueTask lacks its result"))?;
        vm.modern_hash(&result, result_type)
    } else {
        Ok(0)
    }
}

impl Runtime {
    pub(crate) fn value_task_equal(
        &mut self,
        left: &Value,
        right: &Value,
    ) -> VmResult<Option<bool>> {
        if !matches!(left, Value::Struct(_) | Value::Object(_)) {
            return Ok(None);
        }
        let ty = self.value_type(left)?;
        if !supported(self, &ty)? {
            return Ok(None);
        }
        if matches!(right, Value::Null) || self.value_type(right)? != ty {
            return Ok(Some(false));
        }
        equal(self, &ty, left, right).map(Some)
    }

    pub(crate) fn value_task_hash(&mut self, value: &Value) -> VmResult<Option<i32>> {
        if !matches!(value, Value::Struct(_) | Value::Object(_)) {
            return Ok(None);
        }
        let ty = self.value_type(value)?;
        if !supported(self, &ty)? {
            return Ok(None);
        }
        hash(self, &ty, value).map(Some)
    }

    pub(crate) fn value_task_equality_virtual_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !e.signature.has_this || args.is_empty() || !e.owner.is_builtin() {
            return None;
        }
        let declared = self.base_type_name(&e.owner).ok()?;
        if !matches!(
            declared.as_str(),
            "System.Object" | "System.ValueType" | "System.IEquatable`1"
        ) || !matches!(e.name.as_str(), "Equals" | "GetHashCode")
        {
            return None;
        }
        let actual = self.value_type(&args[0]).ok()?;
        if !supported(self, &actual).ok()? {
            return None;
        }
        Some((|| {
            let interface = declared == "System.IEquatable`1";
            if interface && e.owner.generic_args != [actual.clone()] {
                return Err(unsupported(e));
            }
            if e.name == "GetHashCode" {
                if interface
                    || !self.async_signature_shape(e, args, true, 0, &[], &TypeHandle::builtin(8))
                {
                    return Err(unsupported(e));
                }
                return Ok(Some(Value::I32(hash(self, &actual, &args[0])?)));
            }
            let parameter = if interface {
                actual.clone()
            } else {
                TypeHandle::builtin(28)
            };
            if !self.async_signature_shape(e, args, true, 0, &[parameter], &TypeHandle::builtin(2))
            {
                return Err(unsupported(e));
            }
            let result = self
                .value_task_equal(&self.deref(&args[0])?, &self.deref(&args[1])?)?
                .ok_or_else(|| invalid("ValueTask equality receiver changed"))?;
            Ok(Some(Value::I32(i32::from(result))))
        })())
    }
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> VmResult<Option<Value>> {
    if !supported(vm, &e.owner)? {
        return Err(unsupported(e));
    }
    let boolean = TypeHandle::builtin(2);
    let object = TypeHandle::builtin(28);
    match e.name.as_str() {
        "Equals"
            if vm.async_signature(e, args, true, 0, &[e.owner.clone()], &boolean)
                || vm.async_signature(e, args, true, 0, &[object], &boolean) =>
        {
            let other = vm.deref(&args[1])?;
            if matches!(other, Value::Null) || vm.value_type(&other)? != e.owner {
                return Ok(Some(Value::I32(0)));
            }
            let result = equal(vm, &e.owner, &args[0], &other)?;
            Ok(Some(Value::I32(i32::from(result))))
        }
        "op_Equality" | "op_Inequality"
            if vm.async_signature(
                e,
                args,
                false,
                0,
                &[e.owner.clone(), e.owner.clone()],
                &boolean,
            ) && args
                .iter()
                .all(|value| vm.value_type(value).ok().as_ref() == Some(&e.owner)) =>
        {
            let result = equal(vm, &e.owner, &args[0], &args[1])?;
            Ok(Some(Value::I32(i32::from(
                result == (e.name == "op_Equality"),
            ))))
        }
        "GetHashCode" if vm.async_signature(e, args, true, 0, &[], &TypeHandle::builtin(8)) => {
            Ok(Some(Value::I32(hash(vm, &e.owner, &args[0])?)))
        }
        _ => Err(unsupported(e)),
    }
}
