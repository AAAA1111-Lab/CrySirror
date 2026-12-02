//! MemoryHandle owns a real existing GCHandle/native mirror registration. Its
//! pointer obeys native width/layout and is never a fabricated object address.
use super::*;
use crate::heap::{GcHandleKind, NativeObjectLayout};

const HANDLE: &str = "System.Buffers.MemoryHandle";
const PINNABLE: &str = "System.Buffers.IPinnable";
const POINTER: u32 = 0xfe11_0040;
const REGISTRATION: u32 = 0xfe11_0041;
const OWNER: u32 = 0xfe11_0042;
const GC_ID: u32 = 0xf9d0_0001;

fn handle(vm: &mut Runtime, pointer: isize, id: isize, pinnable: Value) -> Value {
    let ty = vm.builtin_type(HANDLE);
    vm.async_struct(
        ty,
        &[
            (POINTER, Value::NativeInt(pointer)),
            (REGISTRATION, Value::NativeInt(id)),
            (OWNER, pinnable),
        ],
    )
}
fn number(vm: &Runtime, value: &Value, key: u32) -> Result<isize> {
    match vm.async_get(value, key)? {
        Value::Null => Ok(0),
        value => value.as_native_int(),
    }
}

pub(super) fn pin(vm: &mut Runtime, value: &Value) -> VmResult<Value> {
    let (memory_type, array, start, _) = vm.memory_parts(value)?;
    if matches!(array, Value::Null) {
        return Ok(handle(vm, 0, 0, Value::Null));
    }
    let object = array.as_object()?;
    let _root = vm.heap.root(object)?;
    if let Some(manager) = manager::owner_type(vm, &array)? {
        if manager.generic_args != memory_type.generic_args {
            return Err(invalid("Memory.Pin manager element identity").into());
        }
        let returned = vm.builtin_type(HANDLE);
        return vm
            .async_interface_call(
                array,
                manager,
                "Pin",
                &[TypeHandle::builtin(8)],
                returned,
                &[Value::I32(start)],
            )?
            .ok_or_else(|| invalid("MemoryManager.Pin returned void").into());
    }
    let layout = vm.gc_object_layout(object)?;
    let stride = match &layout {
        NativeObjectLayout::Array { element, .. } => element.size,
        NativeObjectLayout::String { .. } => 2,
        _ => return Err(invalid("Memory.Pin requires an array or readonly string").into()),
    };
    let offset = (start as usize)
        .checked_mul(stride)
        .ok_or_else(|| Error::ResourceLimit("memory pin byte offset overflow".into()))?;
    let id = vm
        .heap
        .allocate_gc_handle(GcHandleKind::Pinned, Some(object), Some(layout))?;
    let pointer = match vm.heap.gc_handle_address(id) {
        Ok(address) => match (address as usize).checked_add(offset) {
            Some(pointer) => pointer as isize,
            None => {
                vm.heap.free_gc_handle(id)?;
                return Err(Error::ResourceLimit("memory pin address overflow".into()).into());
            }
        },
        Err(error) => {
            vm.heap.free_gc_handle(id)?;
            return Err(error.into());
        }
    };
    Ok(handle(vm, pointer, id, Value::Null))
}

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
    name: &str,
) -> Option<VmResult<Option<Value>>> {
    let interface = name == "System.IDisposable"
        && e.name == "Dispose"
        && e.signature.has_this
        && !args.is_empty()
        && vm
            .value_type(&args[0])
            .ok()
            .and_then(|ty| vm.base_type_name(&ty).ok())
            .as_deref()
            == Some(HANDLE);
    if name != HANDLE && !interface {
        return None;
    }
    Some((|| {
        if !e.owner.is_builtin() || !e.owner.generic_args.is_empty() {
            return Err(unsupported(e));
        }
        let pointer = vm.compound_type(TypeHandle::builtin(1), CompoundTypeKind::Pointer)?;
        let gc = vm.builtin_type("System.Runtime.InteropServices.GCHandle");
        let pinnable = vm.builtin_type(PINNABLE);
        let (parameters, returned) = match e.name.as_str() {
            ".ctor" => (vec![pointer.clone(), gc, pinnable], TypeHandle::builtin(1)),
            "get_Pointer" => (vec![], pointer),
            "Dispose" => (vec![], TypeHandle::builtin(1)),
            _ => return Err(unsupported(e)),
        };
        if !shape(vm, e, args, true, 0, &parameters, &returned) {
            return Err(unsupported(e));
        }
        match e.name.as_str() {
            ".ctor" => {
                let id = number(vm, &args[2], GC_ID)?;
                let value = handle(vm, args[1].as_native_int()?, id, args[3].clone());
                write_value(vm, &args[0], value)?;
                Ok(None)
            }
            "get_Pointer" => Ok(Some(Value::NativeInt(number(vm, &args[0], POINTER)?))),
            "Dispose" => {
                let id = number(vm, &args[0], REGISTRATION)?;
                if id != 0 {
                    vm.heap.free_gc_handle(id)?;
                    if !matches!(args[0], Value::Struct(_)) {
                        vm.async_set(&args[0], REGISTRATION, Value::NativeInt(0))?;
                    }
                }
                let owner = vm.async_get(&args[0], OWNER)?;
                if !matches!(owner, Value::Null) {
                    let contract = vm.builtin_type(PINNABLE);
                    vm.async_interface_call(
                        owner,
                        contract,
                        "Unpin",
                        &[],
                        TypeHandle::builtin(1),
                        &[],
                    )?;
                }
                if !matches!(args[0], Value::Struct(_)) {
                    // Unpin is arbitrary managed code and may replace this
                    // addressable MemoryHandle with another registration.
                    // CoreCLR clears only _pinnable and _pointer after Unpin;
                    // preserve a GCHandle installed by that callback so that
                    // its next Dispose can release it instead of leaking it.
                    vm.async_set(&args[0], OWNER, Value::Null)?;
                    vm.async_set(&args[0], POINTER, Value::NativeInt(0))?;
                }
                Ok(None)
            }
            _ => Err(unsupported(e)),
        }
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heap::NativeScalar;

    fn memory(vm: &mut Runtime, count: usize) -> Value {
        let array = vm
            .async_array(TypeHandle::builtin(8), vec![Value::I32(9); count])
            .unwrap();
        let ty = vm.async_named_type(MEMORY, &[TypeHandle::builtin(8)]);
        vm.memory_from_array(&ty, Value::Object(array), 0, None)
            .unwrap()
    }
    #[test]
    fn memory_pin_budget_failure_preserves_existing_registration_and_address() {
        let mut vm = Runtime::new();
        let first = memory(&mut vm, 2);
        let first = pin(&mut vm, &first).unwrap();
        let id = number(&vm, &first, REGISTRATION).unwrap();
        let address = number(&vm, &first, POINTER).unwrap();
        let second = memory(&mut vm, 32);
        let before = vm.heap.stats();
        let usage = vm.heap.resource_usage().unwrap();
        let mut limits = vm.resource_limits();
        limits.heap.max_pinned_buffer_bytes = Some(usage.pinned_buffer_bytes);
        vm.set_resource_limits(limits).unwrap();
        assert!(matches!(
            pin(&mut vm, &second),
            Err(Trap::Error(Error::ResourceLimit(_)))
        ));
        assert_eq!(
            vm.heap.stats().root_registrations,
            before.root_registrations
        );
        assert_eq!(
            vm.heap.resource_usage().unwrap().pinned_buffer_bytes,
            usage.pinned_buffer_bytes
        );
        assert_eq!(vm.heap.gc_handle_address(id).unwrap(), address);
        assert_eq!(
            vm.heap
                .read_native_scalar(address, NativeScalar::I32)
                .unwrap(),
            Value::I32(9)
        );
        vm.heap.free_gc_handle(id).unwrap();
    }
    #[test]
    fn copied_memory_handle_rejects_stale_dispose_without_freeing_other_pin() {
        let mut vm = Runtime::new();
        let memory = memory(&mut vm, 2);
        let first = pin(&mut vm, &memory).unwrap();
        let other = pin(&mut vm, &memory).unwrap();
        let ty = vm.builtin_type(HANDLE);
        let a = vm
            .heap
            .allocate(ObjectData::Boxed {
                ty: ty.clone(),
                value: first.clone(),
            })
            .unwrap();
        let _a = vm.heap.root(a).unwrap();
        let b = vm
            .heap
            .allocate(ObjectData::Boxed {
                ty: ty.clone(),
                value: first,
            })
            .unwrap();
        let _b = vm.heap.root(b).unwrap();
        let method = ExternalMethod {
            owner: ty,
            name: "Dispose".into(),
            signature: MethodSig {
                has_this: true,
                explicit_this: false,
                calling_convention: 0,
                generic_arity: 0,
                params: vec![],
                return_type: TypeSig::Void,
                sentinel: None,
            },
            assembly: usize::MAX,
            method_args: vec![],
            method_token: None,
        };
        call(&mut vm, &method, &[Value::Object(a)], HANDLE)
            .unwrap()
            .unwrap();
        call(&mut vm, &method, &[Value::Object(a)], HANDLE)
            .unwrap()
            .unwrap();
        assert!(
            matches!(call(&mut vm,&method,&[Value::Object(b)],HANDLE).unwrap(),Err(Trap::Error(Error::Managed{type_name,..})) if type_name=="System.InvalidOperationException")
        );
        let id = number(&vm, &other, REGISTRATION).unwrap();
        let address = vm.heap.gc_handle_address(id).unwrap();
        vm.collect_garbage().unwrap();
        assert_eq!(
            vm.heap
                .read_native_scalar(address, NativeScalar::I32)
                .unwrap(),
            Value::I32(9)
        );
        vm.heap.free_gc_handle(id).unwrap();
    }
}
