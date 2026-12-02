// SPDX-License-Identifier: MPL-2.0
//! Managed startup code protects its caches with object monitors and discovers
//! configuration attributes on the already-loaded assemblies.
use super::*;

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    key: &MethodKey,
) -> Option<VmResult<Option<Value>>> {
    if !e.owner.is_builtin() {
        return None;
    }
    let sig = &e.signature;
    let plain = sig.generic_arity == 0 && e.method_args.is_empty();
    if key.type_name == "System.Collections.Generic.ICollection`1"
        && e.name == "get_Count"
        && plain
        && sig.has_this
        && sig.params.is_empty()
        && sig.return_type == TypeSig::I4
        && e.owner.generic_args.len() == 1
        && let Some(Value::Object(object)) = args.first()
        && matches!(vm.heap.get(*object), Ok(ObjectData::Array { .. }))
    {
        return Some(vm.array_readonly_interface_call(e, args));
    }
    if !e.owner.generic_args.is_empty() {
        return None;
    }
    match (key.type_name.as_str(), e.name.as_str()) {
        // Managed lock statements use the same per-domain owner and recursion state.
        ("System.Threading.Monitor", "Enter" | "Exit" | "TryEnter" | "IsEntered") if plain => Some(
            vm.validate_intrinsic_modifiers(e)
                .map_err(Trap::from)
                .and_then(|()| vm.monitor_call(e, args)),
        ),
        ("System.Reflection.MemberInfo" | "System.Type", "GetCustomAttributes")
            if plain
                && sig.has_this
                && key.parameter_types == ["System.Type", "System.Boolean"] =>
        {
            vm.custom_attributes_call(e, args)
        }
        ("System.Attribute", ".ctor") if plain && sig.has_this && sig.params.is_empty() => {
            vm.custom_attributes_call(e, args)
        }
        ("System.Linq.Enumerable", "Cast" | "ToArray")
            if !sig.has_this
                && sig.generic_arity == 1
                && e.method_args.len() == 1
                && sig.params.len() == 1 =>
        {
            vm.linq_call(e, args)
        }
        (
            "System.Type",
            "get_IsNested"
            | "get_IsGenericParameter"
            | "get_IsGenericType"
            | "get_IsGenericTypeDefinition"
            | "get_IsByRef"
            | "get_IsPointer",
        ) if plain && sig.has_this && sig.params.is_empty() && sig.return_type == TypeSig::Bool => {
            Some(vm.reflection_call(e, args, key))
        }
        ("System.Type", "GetGenericTypeDefinition" | "GetElementType" | "MakePointerType")
        | ("System.Reflection.MemberInfo", "get_DeclaringType")
            if plain
                && sig.has_this
                && sig.params.is_empty()
                && matches!(sig.return_type, TypeSig::Class(_)) =>
        {
            Some(vm.reflection_call(e, args, key))
        }
        ("System.String", "Trim" | "TrimEnd" | "TrimStart" | "IndexOf")
            if plain
                && sig.has_this
                && (sig.params.is_empty() && e.name == "Trim"
                    || key.parameter_types == ["System.Char[]"]
                        && matches!(e.name.as_str(), "TrimStart" | "TrimEnd")
                    || key.parameter_types == ["System.String", "System.StringComparison"]
                        && e.name == "IndexOf") =>
        {
            vm.text_primitives_call(e, args)
        }
        ("System.String", "Replace")
            if plain
                && sig.has_this
                && sig.params == [TypeSig::Char, TypeSig::Char]
                && sig.return_type == TypeSig::String =>
        {
            Some(vm.string_call(e, args, key))
        }
        _ => None,
    }
}
