//! A module-level intrinsic family keeps its constants separate from the
//! Runtime impl home code-generation unit. This avoids the PPC32 ELF small-GOT
//! overflow in unoptimized builds; the checked linker enforces the object limit.
use super::*;

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> VmResult<Option<Value>> {
    let expected = e.signature.params.len() + usize::from(e.signature.has_this);
    if args.len() != expected {
        return Err(invalid(format!(
            "{} requires {expected} arguments, got {}",
            e.name,
            args.len()
        ))
        .into());
    }
    let key = vm.external_key(e)?;
    if let Some(callback) = vm.bindings.get(&key).cloned() {
        return vm.call_host_binding(&callback, args).map_err(Trap::from);
    }
    if vm.game_host {
        return game_intrinsics::call(vm, e, args, &key);
    }
    // MethodDef-backed extern methods may carry an ECMA-335 ImplMap row.
    // Host bindings intentionally win so an embedder can override native
    // imports for sandboxing or platform adaptation.
    if let Some(map) = vm.pinvoke_map(e)? {
        return vm.call_pinvoke(e, &map, args);
    }
    // Intrinsics belong to the explicitly bound core/facade type identities,
    // not to arbitrary user types that happen to have a System.* name.
    // User delegates have genuine CLR runtime-implemented methods, and an
    // abstract/interface call may still dispatch to an ordinary IL body.
    if !e.owner.is_builtin() {
        if vm.delegate_type(&e.owner)? {
            return vm.delegate_call(e, args);
        }
        if e.signature.has_this && e.name != ".ctor" {
            if let CallTarget::Managed(method) =
                vm.virtual_target(CallTarget::External(e.clone()), &args[0])?
            {
                if vm
                    .assembly(method.assembly)?
                    .method(method.token)?
                    .body
                    .is_some()
                {
                    return vm.invoke_managed(method, args.to_vec());
                }
            }
        }
        return Err(Error::Unsupported(format!(
            "extern method {}::{} in '{}' requires an explicit host binding or supported runtime implementation",
            key.type_name, key.name, vm.assembly(e.owner.assembly)?.name,
        )).into());
    }
    vm.validate_intrinsic_modifiers(e)?;
    if e.signature.has_this && matches!(vm.deref(&args[0])?, Value::Null) {
        return Err(managed("System.NullReferenceException", "null method receiver").into());
    }
    if let Some(result) = legacy_policy::call(vm, e, args) {
        return result;
    }
    if let Some(result) = reference_tuple::call(vm, e, args) {
        return result;
    }
    if let Some(result) = bit_array::call(vm, e, args) {
        return result;
    }
    if let Some(result) = uri::call(vm, e, args) {
        return result;
    }
    if let Some(result) = string_normalization::call(vm, e, args) {
        return result;
    }
    if let Some(result) = guid::call(vm, e, args) {
        return result;
    }
    if let Some(result) = random::call(vm, e, args) {
        return result;
    }
    if let Some(result) = base64::call(vm, e, args) {
        return result;
    }
    if let Some(result) = cryptography::call(vm, e, args) {
        return result;
    }
    if let Some(result) = managed_loading::call(vm, e, args) {
        return result;
    }
    if let Some(result) = vm.globalization_call(e, args) {
        return result;
    }
    if let Some(result) = vm.safe_handles_call(e, args) {
        return result;
    }
    if let Some(result) = vm.native_memory_call(e, args) {
        return result;
    }
    if let Some(result) = vm.unsafe_memory_call(e, args) {
        return result;
    }
    if let Some(result) = vm.typed_references_call(e, args) {
        return result;
    }
    if let Some(result) = vm.serialization_info_call(e, args) {
        return result;
    }
    if let Some(result) = immutable_collections::call(vm, e, args) {
        return result;
    }
    if let Some(result) = vm.buffers_call(e, args) {
        return result;
    }
    if let Some(result) = vm.pipelines_call(e, args) {
        return result;
    }
    if let Some(result) = vm.channels_call(e, args) {
        return result;
    }
    if let Some(result) = app_context::call(vm, e, args) {
        return result;
    }
    if let Some(result) = regex::call(vm, e, args) {
        return result;
    }
    if let Some(result) = core_identity::call(vm, e, args) {
        return result;
    }
    if let Some(result) = json::call(vm, e, args) {
        return result;
    }
    if let Some(result) = xml::call(vm, e, args) {
        return result;
    }
    if let Some(result) = vm.compression_call(e, args) {
        return result;
    }
    if let Some(result) = zip::call(vm, e, args) {
        return result;
    }
    if let Some(result) = vm.text_primitives_call(e, args) {
        return result;
    }
    if let Some(result) = vm.scalar_contract_call(e, args) {
        return result;
    }
    if let Some(result) = vm.array_completion_call(e, args) {
        return result;
    }
    if let Some(result) = vm.reflection_completion_call(e, args) {
        return result;
    }
    if let Some(result) = vm.custom_attributes_call(e, args) {
        return result;
    }
    if let Some(result) = vm.assembly_resources_call(e, args) {
        return result;
    }
    if let Some(result) = vm.resource_manager_call(e, args) {
        return result;
    }
    if let Some(result) = vm.gc_handles_call(e, args) {
        return result;
    }
    if let Some(result) = vm.weak_references_call(e, args) {
        return result;
    }
    if let Some(result) = vm.dictionary_runtime_call(e, args) {
        return result;
    }
    if let Some(result) = vm.list_runtime_call(e, args) {
        return result;
    }
    if let Some(result) = vm.timer_runtime_call(e, args) {
        return result;
    }
    if let Some(result) = vm.time_provider_call(e, args) {
        return result;
    }
    if let Some(result) = vm.numeric_types_call(e, args) {
        return result;
    }
    if let Some(result) = vm.bit_converter_call(e, args) {
        return result;
    }
    if let Some(result) = vm.blocking_enumeration_call(e, args) {
        return result;
    }
    if let Some(result) = vm.concurrent_collections_call(e, args) {
        return result;
    }
    if let Some(result) = vm.execution_context_call(e, args) {
        return result;
    }
    if let Some(result) = vm.wait_handle_call(e, args) {
        return result;
    }
    if let Some(result) = vm.semaphore_slim_call(e, args) {
        return result;
    }
    if let Some(result) = vm.synchronization_slim_call(e, args) {
        return result;
    }
    if let Some(result) = vm.thread_local_call(e, args) {
        return result;
    }
    if let Some(result) = vm.decimal_virtual_call(e, args) {
        return result;
    }
    if let Some(result) = vm.decimal_call(e, args) {
        return result;
    }
    if let Some(result) = vm.threading_call(e, args) {
        return result;
    }
    if let Some(result) = vm.big_integer_virtual_call(e, args) {
        return result;
    }
    if let Some(result) = vm.big_integer_call(e, args) {
        return result;
    }
    if let Some(result) = vm.time_call(e, args) {
        return result;
    }
    if let Some(result) = vm.comparers_call(e, args) {
        return result;
    }
    if let Some(result) = vm.ordinal_string_comparer_call(e, args) {
        return result;
    }
    if let Some(result) = vm.collections_extra_call(e, args) {
        return result;
    }
    if let Some(result) = vm.ordered_collections_call(e, args) {
        return result;
    }
    if let Some(result) = vm.linked_priority_call(e, args) {
        return result;
    }
    if let Some(result) = vm.linq_call(e, args) {
        return result;
    }
    if let Some(result) = vm.value_task_equality_virtual_call(e, args) {
        return result;
    }
    if let Some(result) = vm.modern_virtual_call(e, args) {
        return result;
    }
    if tasks::is_task_intrinsic(&key.type_name) {
        return vm.task_call(e, args);
    }
    if key.type_name == "System.Runtime.InteropServices.CollectionsMarshal" {
        return vm.collections_marshal_call(e, args);
    }
    if let Some(result) = vm.task_auxiliary_call(e, args) {
        return result;
    }
    if Runtime::modern_handles(&key.type_name, &e.name) {
        return vm.modern_call(e, args);
    }
    if let Some(result) = vm.encoding_runtime_call(e, args) {
        return result;
    }
    if let Some(result) = vm.io_call(e, args) {
        return result;
    }
    if e.signature.has_this {
        let receiver = vm.deref(&args[0])?;
        if matches!(
            e.name.as_str(),
            "MoveNext" | "get_Current" | "Reset" | "Dispose"
        ) && vm.is_native_enumerator(&receiver)?
        {
            return vm.enumerator_call(e, args);
        }
        if let Value::Object(object) = receiver {
            if matches!(vm.heap.get(object)?, ObjectData::Delegate { .. }) && e.name == "Invoke" {
                return vm.delegate_call(e, args);
            }
            let actual = vm.object_type_data(vm.heap.get(object)?);
            let actual_name = vm.base_type_name(&actual)?;
            if actual.is_builtin()
                && tasks::is_task_intrinsic(&actual_name)
                && key.type_name == "System.IDisposable"
                && e.name == "Dispose"
            {
                let mut actual_method = e.clone();
                actual_method.owner = actual;
                return vm.task_call(&actual_method, args);
            }
            if matches!(vm.heap.get(object)?, ObjectData::Array { .. }) && e.name == "GetEnumerator"
            {
                return vm.array_call(e, args);
            }
            if matches!(vm.heap.get(object)?, ObjectData::Array { .. })
                && matches!(e.name.as_str(), "get_Count" | "get_Item")
                && matches!(
                    key.type_name.as_str(),
                    "System.Collections.Generic.ICollection`1"
                        | "System.Collections.Generic.IReadOnlyCollection`1"
                        | "System.Collections.Generic.IList`1"
                        | "System.Collections.Generic.IReadOnlyList`1"
                        | "System.Collections.ICollection"
                )
            {
                return vm.array_readonly_interface_call(e, args);
            }
            if actual.is_builtin()
                && actual_name == "System.Collections.Generic.List`1"
                && key.type_name.starts_with("System.Collections.")
            {
                return vm.list_call(e, args, &actual);
            }
            if actual.is_builtin()
                && actual_name == "System.Collections.Generic.Dictionary`2"
                && (key.type_name.starts_with("System.Collections.")
                    || matches!(
                        key.type_name.as_str(),
                        "System.Runtime.Serialization.ISerializable"
                            | "System.Runtime.Serialization.IDeserializationCallback"
                    ))
            {
                return vm.dictionary_call(e, args, &actual);
            }
        }
    }
    if vm.array_types.contains_key(&e.owner) || key.type_name == "System.Array" {
        return vm.array_call(e, args);
    }
    if key.type_name == "System.String" {
        return vm.string_call(e, args, &key);
    }
    if key.type_name == "System.Console" {
        return vm.console_call(e, args, &key);
    }
    if key.type_name == "System.Math" || key.type_name == "System.MathF" {
        return vm.math_call(e, args, &key);
    }
    if key.type_name == "System.Collections.Generic.List`1" {
        return vm.list_call(e, args, &e.owner);
    }
    if key.type_name == "System.Collections.Generic.Dictionary`2" {
        return vm.dictionary_call(e, args, &e.owner);
    }
    if vm.delegate_type(&e.owner)? {
        return vm.delegate_call(e, args);
    }
    if key.type_name.ends_with("Exception") {
        return vm.exception_call(e, args, &key);
    }
    if key.type_name == "System.Type"
        || key.type_name == "System.RuntimeType"
        || key.type_name.starts_with("System.Reflection.")
        || key.type_name == "System.Activator"
    {
        return vm.reflection_call(e, args, &key);
    }
    if key.type_name == "System.Threading.Interlocked" {
        return vm.interlocked_call(e, args);
    }
    if key.type_name == "System.Threading.Monitor" {
        return vm.monitor_call(e, args);
    }
    if key.type_name == "System.Threading.Volatile" {
        return vm.volatile_call(e, args);
    }
    if key.type_name == "System.Runtime.CompilerServices.RuntimeHelpers"
        && e.name == "RunClassConstructor"
    {
        return vm.run_class_constructor_call(e, args);
    }
    if key.type_name == "System.Runtime.CompilerServices.RuntimeHelpers"
        && e.name == "InitializeArray"
        && args.len() == 2
    {
        vm.initialize_array(&args[0], &args[1])?;
        return Ok(None);
    }
    if key.type_name == "System.GC" {
        return vm.gc_call(e, args);
    }
    if key.type_name == "System.Runtime.GCSettings" {
        return vm.gc_settings_call(e, args);
    }
    if key.type_name == "System.Object" || key.type_name == "System.ValueType" {
        return vm.object_call(e, args);
    }
    // The fieldless EventArgs base constructor is reached by retained IL in
    // framework ReadyToRun images (for example CancelEventArgs).
    if key.type_name == "System.EventArgs"
        && e.name == ".ctor"
        && e.signature.has_this
        && !e.signature.explicit_this
        && e.signature.params.is_empty()
        && e.signature.return_type == TypeSig::Void
        && e.signature.generic_arity == 0
        && e.signature.calling_convention == 0
        && e.signature.sentinel.is_none()
    {
        vm.heap.get(args[0].as_object()?)?;
        return Ok(None);
    }
    if matches!(
        key.type_name.as_str(),
        "System.Boolean"
            | "System.Char"
            | "System.SByte"
            | "System.Byte"
            | "System.Int16"
            | "System.UInt16"
            | "System.Int32"
            | "System.UInt32"
            | "System.Int64"
            | "System.UInt64"
            | "System.Single"
            | "System.Double"
            | "System.IntPtr"
            | "System.UIntPtr"
    ) {
        return vm.scalar_call(e, args, &key);
    }
    // A managed implementation may satisfy an interface method even if a
    // caller reached the native fallback without virtual dispatch.
    if e.signature.has_this && e.name != ".ctor" {
        if let CallTarget::Managed(method) =
            vm.virtual_target(CallTarget::External(e.clone()), &args[0])?
        {
            return vm.invoke_managed(method, args.to_vec());
        }
    }
    Err(Error::Unsupported(format!(
        "{}::{}({})",
        key.type_name,
        key.name,
        key.parameter_types.join(", ")
    ))
    .into())
}
