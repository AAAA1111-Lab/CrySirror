use super::*;

mod buffers;

pub(super) fn call(
    vm: &mut Runtime,
    e: &ExternalMethod,
    args: &[Value],
) -> Option<VmResult<Option<Value>>> {
    if let Some(result) = buffers::call(vm, e, args) {
        return Some(result);
    }
    let kind = if e.name.contains("HGlobal") {
        AllocationKind::HGlobal
    } else {
        AllocationKind::CoTask
    };
    match e.name.as_str() {
        "AllocHGlobal" | "AllocCoTaskMem" | "ReAllocHGlobal" | "ReAllocCoTaskMem"
        | "FreeHGlobal" | "FreeCoTaskMem" | "ReadByte" | "ReadInt16" | "ReadInt32"
        | "ReadInt64" | "ReadIntPtr" | "WriteByte" | "WriteInt16" | "WriteInt32" | "WriteInt64"
        | "WriteIntPtr" => {}
        _ => return None,
    }
    Some((|| {
        let i = "System.Int32";
        let p = "System.IntPtr";
        let size = |value: &Value| -> Result<usize> {
            let size = match value {
                Value::I32(n) => *n as isize,
                Value::NativeInt(n) => *n,
                _ => return Err(invalid("native allocation size")),
            };
            if size < 0 {
                return Err(managed(
                    "System.OutOfMemoryException",
                    "negative allocation size",
                ));
            }
            Ok(size as usize)
        };
        match e.name.as_str() {
            "AllocHGlobal" | "AllocCoTaskMem"
                if shape(vm, e, args, &[i], p)
                    || e.name == "AllocHGlobal" && shape(vm, e, args, &[p], p) =>
            {
                Ok(Some(Value::NativeInt(vm.allocate_native_memory(
                    size(&args[0])?,
                    default_alignment(),
                    kind,
                )? as isize)))
            }
            "ReAllocHGlobal" | "ReAllocCoTaskMem"
                if e.name == "ReAllocHGlobal" && shape(vm, e, args, &[p, p], p)
                    || e.name == "ReAllocCoTaskMem" && shape(vm, e, args, &[p, i], p) =>
            {
                Ok(Some(Value::NativeInt(vm.reallocate_native_memory(
                    pointer(&args[0])?,
                    size(&args[1])?,
                    default_alignment(),
                    kind,
                )? as isize)))
            }
            "FreeHGlobal" | "FreeCoTaskMem" if shape(vm, e, args, &[p], "System.Void") => {
                vm.free_native_memory(pointer(&args[0])?, kind)?;
                Ok(None)
            }
            name => {
                let (suffix, write) = if let Some(suffix) = name.strip_prefix("Read") {
                    (suffix, false)
                } else if let Some(suffix) = name.strip_prefix("Write") {
                    (suffix, true)
                } else {
                    return Err(unsupported(e));
                };
                let (scalar, value_type) = match suffix {
                    "Byte" => (NativeScalar::U8, "System.Byte"),
                    "Int16" => (NativeScalar::I16, "System.Int16"),
                    "Int32" => (NativeScalar::I32, i),
                    "Int64" => (NativeScalar::I64, "System.Int64"),
                    "IntPtr" => (NativeScalar::NativeInt, p),
                    _ => return Err(unsupported(e)),
                };
                let has_offset = if write {
                    if shape(vm, e, args, &[p, i, value_type], "System.Void") {
                        true
                    } else if shape(vm, e, args, &[p, value_type], "System.Void") {
                        false
                    } else {
                        return Err(unsupported(e));
                    }
                } else if shape(vm, e, args, &[p, i], value_type) {
                    true
                } else if shape(vm, e, args, &[p], value_type) {
                    false
                } else {
                    return Err(unsupported(e));
                };
                let address = pointer(&args[0])?.wrapping_add_signed(if has_offset {
                    args[1].as_i32()? as isize
                } else {
                    0
                });
                if write {
                    vm.native_scalar_write(address as isize, scalar, args.last().unwrap())?;
                    Ok(None)
                } else {
                    Ok(Some(vm.native_scalar_read(address as isize, scalar)?))
                }
            }
        }
    })())
}
