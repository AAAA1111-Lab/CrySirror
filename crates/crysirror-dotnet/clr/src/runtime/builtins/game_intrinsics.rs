//! Allowed CLR-to-Rust calls for an embedded game. The standalone dispatcher
//! also serves OS-backed APIs and native libraries, so it is never a fallback.
use super::*;
mod metadata_queries;

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    key: &MethodKey,
) -> VmResult<Option<Value>> {
    let denied = || {
        Error::Unsupported(format!(
            "game host denies CLR method {}::{}",
            key.type_name, e.name
        ))
    };
    let sig = &e.signature;
    if sig.explicit_this || sig.calling_convention != 0 || sig.sentinel.is_some() {
        return Err(denied().into());
    }
    if let Some(result) = metadata_queries::call(vm, e, args, key) {
        return result;
    }
    // C# field-like events subscribe using Interlocked.CompareExchange<T>.
    if e.owner.is_builtin()
        && key.type_name == "System.Threading.Interlocked"
        && e.name == "CompareExchange"
        && !sig.has_this
        && sig.generic_arity == 1
        && e.method_args.len() == 1
        && sig.return_type == TypeSig::MVar(0)
        && matches!(&sig.params[..], [TypeSig::ByRef(ty), TypeSig::MVar(0), TypeSig::MVar(0)]
            if **ty == TypeSig::MVar(0))
    {
        return vm.interlocked_call(e, args);
    }
    if !e.owner.is_builtin() && vm.pinvoke_map(e)?.is_some() {
        return Err(denied().into());
    }
    if matches!(
        e.name.as_str(),
        ".ctor"
            | "Invoke"
            | "Combine"
            | "Remove"
            | "Equals"
            | "op_Equality"
            | "op_Inequality"
            | "GetInvocationList"
    ) && vm.delegate_type(&e.owner)?
    {
        // The constructor accepts only a CLR MethodPtr. Each invocation goes
        // through begin_target again, including the check on native imports.
        return vm.delegate_call(e, args);
    }
    if !e.owner.is_builtin() {
        if sig.has_this
            && e.name != ".ctor"
            && let CallTarget::Managed(method) =
                vm.virtual_target(CallTarget::External(e.clone()), &args[0])?
            && vm
                .assembly(method.assembly)?
                .method(method.token)?
                .body
                .is_some()
        {
            return vm.invoke_managed(method, args.to_vec());
        }
        return Err(denied().into());
    }
    if sig.generic_arity != 0 || !e.method_args.is_empty() {
        return Err(denied().into());
    }
    vm.validate_intrinsic_modifiers(e)?;
    if sig.has_this && matches!(args[0], Value::Null) {
        return Err(managed("System.NullReferenceException", "null method receiver").into());
    }
    // These families validate the declared owner, receiver, and overload. Their
    // child callbacks use the normal restricted method dispatcher.
    if let Some(result) = vm.dictionary_runtime_call(e, args) {
        return result;
    }
    if let Some(result) = vm.list_runtime_call(e, args) {
        return result;
    }
    if let Some(result) = vm.collections_extra_call(e, args) {
        return result;
    }
    if (key.type_name == "System.AppDomain" && matches!(e.name.as_str(),
        "get_CurrentDomain" | "GetAssemblies" | "add_AssemblyLoad" | "remove_AssemblyLoad")
        || key.type_name == "System.AssemblyLoadEventArgs"
            && matches!(e.name.as_str(), ".ctor" | "get_LoadedAssembly"))
        && let Some(result) = legacy_policy::call(vm, e, args)
    {
        return result;
    }
    if matches!(key.type_name.as_str(), "System.Reflection.Assembly" | "System.Reflection.RuntimeAssembly") {
        if matches!(e.name.as_str(), "GetName" | "get_FullName" | "get_IsDynamic" | "ToString" | "GetAssembly")
            && let Some(result) = core_identity::call(vm, e, args) {
            return result;
        }
        if matches!(e.name.as_str(), "get_Location" | "GetExecutingAssembly" | "GetEntryAssembly"
            | "op_Equality" | "op_Inequality")
            && let Some(result) = vm.assembly_resources_call(e, args) {
            return result;
        }
        if matches!(e.name.as_str(), "get_ReflectionOnly" | "GetReferencedAssemblies" | "GetTypes" | "GetExportedTypes")
            && let Some(result) = managed_loading::call(vm, e, args) {
            return result;
        }
    }
    if key.type_name == "System.Reflection.AssemblyName" && matches!(e.name.as_str(), "get_Name" | "get_FullName")
        && let Some(result) = core_identity::call(vm, e, args) {
        return result;
    }
    if key.type_name == "System.Threading.Thread"
        && (e.name == ".ctor" && key.parameter_types.len() == 1
            || matches!(e.name.as_str(), "Start" | "get_IsBackground" | "set_IsBackground")) {
        if matches!(e.name.as_str(), ".ctor" | "Start")
            && (vm.resource_limits().max_guest_threads.is_none() || vm.config.max_steps.is_none()) {
            return Err(Error::ResourceLimit("game threads require finite guest thread and execution budgets".into()).into());
        }
        if let Some(result) = vm.threading_call(e, args) {
            return result;
        }
    }
    if matches!(key.type_name.as_str(), "System.Type" | "System.RuntimeType")
        && e.name == "get_Assembly" && let Some(result) = core_identity::call(vm, e, args) {
        return result;
    }
    if matches!(
        key.type_name.as_str(),
        "System.Collections.Generic.EqualityComparer`1"
            | "System.Collections.Generic.IEqualityComparer`1"
    ) && matches!(e.name.as_str(), "get_Default" | "Equals" | "GetHashCode")
        && let Some(result) = vm.comparers_call(e, args)
    {
        return result;
    }
    if matches!(
        key.type_name.as_str(),
        "System.Type" | "System.RuntimeType" | "System.Reflection.MemberInfo"
    ) && matches!(
        e.name.as_str(),
        "GetTypeFromHandle"
            | "get_TypeHandle"
            | "get_Name"
            | "get_Namespace"
            | "get_FullName"
            | "get_AssemblyQualifiedName"
            | "op_Equality"
            | "op_Inequality"
            | "get_BaseType"
            | "IsAssignableFrom"
            | "IsInstanceOfType"
            | "get_IsValueType"
            | "get_IsEnum"
            | "get_IsArray"
            | "get_IsClass"
            | "get_IsInterface"
    ) {
        return vm.reflection_call(e, args, key);
    }
    use TypeSig::*;
    let params = sig.params.as_slice();
    match (
        key.type_name.as_str(),
        e.name.as_str(),
        sig.has_this,
        params,
        &sig.return_type,
    ) {
        (
            "System.Runtime.CompilerServices.RuntimeHelpers",
            "InitializeArray",
            false,
            [Class(_), ValueType(_)],
            Void,
        ) if key.parameter_types == ["System.Array", "System.RuntimeFieldHandle"] => {
            vm.initialize_array(&args[0], &args[1])?;
            Ok(None)
        }
        ("System.Object", ".ctor", true, [], Void)
        | ("System.Object", "GetType", true, [], Class(_))
        | ("System.Object", "GetHashCode", true, [], I4)
        | ("System.Object", "ReferenceEquals", false, [Object, Object], Bool) => {
            vm.object_call(e, args)
        }
        ("System.String", "get_Length", true, [], I4)
        | ("System.String", "get_Chars", true, [I4], Char)
        | ("System.String", "Substring", true, [I4] | [I4, I4], String)
        | ("System.String", "op_Equality" | "op_Inequality", false, [String, String], Bool)
        | (
            "System.String",
            "Concat",
            false,
            [String, String] | [String, String, String] | [String, String, String, String],
            String,
        ) => {
            // Only the string overloads are admitted. Reject invalid IL stack
            // types before Concat could dispatch a user-provided ToString.
            for (param, value) in params.iter().zip(&args[usize::from(sig.has_this)..]) {
                if *param == String && !matches!(value, Value::Null) {
                    if !matches!(vm.heap.get(value.as_object()?)?, ObjectData::String(_)) {
                        return Err(invalid("string argument expected").into());
                    }
                }
            }
            vm.string_call(e, args, key)
        }
        ("System.Math" | "System.MathF", _, false, _, _) if pure_math_signature(key, sig) => {
            vm.math_call(e, args, key)
        }
        ("System.Console", "Write" | "WriteLine", false, _, Void) => {
            let text = match (params, args) {
                ([], []) if e.name == "WriteLine" => std::string::String::new(),
                ([String], [Value::Null]) => std::string::String::new(),
                ([String], [value]) => {
                    std::string::String::from_utf16_lossy(&vm.string_value(value)?)
                }
                ([Char], [Value::I32(v)]) => std::string::String::from_utf16_lossy(&[*v as u16]),
                ([Bool], [Value::I32(v)]) => if *v == 0 { "False" } else { "True" }.to_owned(),
                ([I4], [Value::I32(v)]) => v.to_string(),
                ([U4], [Value::I32(v)]) => (*v as u32).to_string(),
                ([I8], [Value::I64(v)]) => v.to_string(),
                ([U8], [Value::I64(v)]) => (*v as u64).to_string(),
                ([R4], [Value::F32(v)]) if v.is_finite() => v.to_string(),
                ([R4], [Value::F32(v)]) => float_text(f64::from(*v)),
                ([R8], [Value::F64(v)]) => float_text(*v),
                _ => return Err(denied().into()),
            };
            vm.output.push_str(&text);
            if e.name == "WriteLine" {
                vm.output.push('\n');
            }
            Ok(None)
        }
        _ => Err(denied().into()),
    }
}

fn pure_math_signature(key: &MethodKey, sig: &MethodSig) -> bool {
    use TypeSig::*;
    let ret = &sig.return_type;
    let float = if key.type_name == "System.MathF" {
        R4
    } else {
        R8
    };
    let scalar = |ty: &TypeSig| {
        *ty == float
            || (key.type_name == "System.Math"
                && matches!(ty, I1 | I2 | I4 | I8 | U1 | U2 | U4 | U8 | R4))
    };
    match (key.name.as_str(), sig.params.as_slice()) {
        ("Min" | "Max", [a, b]) => scalar(a) && a == b && ret == a,
        ("Abs" | "Sign", [a]) => {
            scalar(a)
                && !matches!(a, U1 | U2 | U4 | U8)
                && if key.name == "Sign" {
                    *ret == I4
                } else {
                    ret == a
                }
        }
        (
            "Sqrt" | "Sin" | "Cos" | "Tan" | "Asin" | "Acos" | "Atan" | "Sinh" | "Cosh" | "Tanh"
            | "Exp" | "Log" | "Log10" | "Floor" | "Ceiling" | "Truncate" | "Round",
            [a],
        ) => *a == float && ret == a,
        ("Pow" | "Atan2" | "Log", [a, b]) => *a == float && a == b && ret == a,
        _ => false,
    }
}
