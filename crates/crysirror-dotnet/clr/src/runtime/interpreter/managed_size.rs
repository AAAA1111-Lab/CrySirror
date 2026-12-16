//! FE1C's managed storage size, never the host Rust Value enum or a pinned ABI.
//! Reference-free struct sizes use the shared native-endian layout engine.
use super::*;

pub(crate) fn of(vm: &mut Runtime, ty: &TypeHandle) -> Result<i32> {
    if let Some(size) = numeric_types::simd_size(vm, ty)? {
        return Ok(size);
    }
    let storage = vm.enum_storage_type(ty)?.unwrap_or_else(|| ty.clone());
    if storage.is_builtin() && storage.generic_args.is_empty() {
        let size = match vm.base_type_name(&storage)?.as_str() {
            "System.Boolean" | "System.Byte" | "System.SByte" => Some(1),
            "System.Char" | "System.Int16" | "System.UInt16" | "System.Half" => Some(2),
            "System.Int32" | "System.UInt32" | "System.Single" => Some(4),
            "System.Int64" | "System.UInt64" | "System.Double" => Some(8),
            "System.Int128" | "System.UInt128" | "System.Decimal" => Some(16),
            "System.IntPtr" | "System.UIntPtr" => Some(std::mem::size_of::<usize>() as i32),
            "System.Void" => return Err(Error::Unsupported("sizeof System.Void".into())),
            _ => None,
        };
        if let Some(size) = size {
            return Ok(size);
        }
    }
    if !vm.is_value_type(ty)? {
        return Ok(std::mem::size_of::<usize>() as i32);
    }
    i32::try_from(vm.cil_layout(ty)?.size)
        .map_err(|_| Error::ResourceLimit("managed sizeof exceeds Int32".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn platform_sizeof_uses_managed_numeric_width_and_explicit_layout_boundary() {
        let mut vm = Runtime::new();
        for (name, expected) in [
            ("System.Boolean", 1),
            ("System.Char", 2),
            ("System.Half", 2),
            ("System.Int32", 4),
            ("System.Double", 8),
            ("System.Int128", 16),
            ("System.UInt128", 16),
            ("System.Decimal", 16),
            ("System.IntPtr", std::mem::size_of::<usize>() as i32),
            ("System.UIntPtr", std::mem::size_of::<usize>() as i32),
            ("System.String", std::mem::size_of::<usize>() as i32),
        ] {
            let ty = vm.builtin_type(name);
            assert_eq!(of(&mut vm, &ty).unwrap(), expected, "{name}");
        }
        let module = vm
            .load_assembly(include_bytes!(
                "../../../tests/fixtures/JsonGraphFixture.dll"
            ))
            .unwrap();
        let point = vm.find_type(module, "JsonGraphFixtures.Point").unwrap();
        let point_fields = vm.assembly(module).unwrap().type_def(point.token).unwrap().fields.clone();
        assert_eq!(point_fields.len(), 1);
        let field = vm.assembly(module).unwrap().field(point_fields[0]).unwrap();
        assert_eq!(field.name, "<X>k__BackingField");
        assert_eq!(field.ty, TypeSig::I4);
        // The unchanged fixture has one Int32 backing field. Both pinned
        // CoreCLR and the original dev33 CLI measure 4; see the independently
        // recorded validation/dev34/managed-size-unit-migration evidence.
        assert_eq!(of(&mut vm, &point).unwrap(), 4);
        let cached = vm.cil_layouts[&point].clone();
        assert!(Arc::ptr_eq(&cached, &vm.cil_layout(&point).unwrap()));
        let reference = TypeHandle::builtin(14);
        assert!(vm.cil_layout(&reference).is_err());
        assert!(!vm.cil_layouts.contains_key(&reference));
        let pair = vm.find_type(module, "JsonGraphFixtures.ImmutablePoint").unwrap();
        assert_eq!(of(&mut vm, &pair).unwrap(), 8);
        let enumeration = vm.find_type(module, "JsonGraphFixtures.Small").unwrap();
        assert_eq!(of(&mut vm, &enumeration).unwrap(), 4);
        assert_eq!(vm.heap.stats().allocated_objects, 0);
    }
}
