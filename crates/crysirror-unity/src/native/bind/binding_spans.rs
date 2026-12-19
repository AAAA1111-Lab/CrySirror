// SPDX-License-Identifier: MPL-2.0
//! Unity 2023.2 generated bindings pass UTF-16 in ManagedSpanWrapper. Output
//! storage is owned by BindingsAllocator until OutStringMarshaller frees it.
//! This is distinct from both UnsafeUtility and NativeOwnedMemory.
use super::{R, Runtime, Shared, Value, on, props::mono6::verified_linux_core};
use crate::native::{host, lock};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

pub(super) const SPAN: &str = "UnityEngine.Bindings.ManagedSpanWrapper";
pub(super) const ALLOC: &str = "UnityEngine.Bindings.BindingsAllocator";

#[derive(Clone, Default)]
pub(in crate::native::bind) struct Allocator(Arc<Mutex<HashSet<usize>>>);

impl Allocator {
    fn allocate(&self, vm: &mut Runtime, bytes: usize) -> R<usize> {
        let mut live = lock(&self.0, "bindings allocations")?;
        live.try_reserve(1)
            .map_err(|_| host("bindings allocation table exhausted"))?;
        let address = vm.allocate_domain_storage(bytes, 16)?;
        live.insert(address);
        Ok(address)
    }

    fn release(&self, vm: &mut Runtime, address: usize) -> R<()> {
        if address == 0 {
            return Ok(());
        }
        let mut live = lock(&self.0, "bindings allocations")?;
        if !live.contains(&address) {
            return Err(host("pointer not owned by BindingsAllocator"));
        }
        vm.release_domain_storage(address)?;
        live.remove(&address);
        Ok(())
    }

    pub(in crate::native::bind) fn write_string(
        &self,
        vm: &mut Runtime,
        out: &Value,
        s: &str,
    ) -> R<()> {
        self.write_optional_string(vm, out, Some(s))
    }

    pub(super) fn write_optional_string(
        &self,
        vm: &mut Runtime,
        out: &Value,
        s: Option<&str>,
    ) -> R<()> {
        let Value::ByRef(r) = out else {
            return Err(host("expected a span output reference"));
        };
        let Value::Struct(mut span) = vm.read_byref(r)? else {
            return Err(host("expected a span"));
        };
        if vm.type_name(&span.ty)? != SPAN || span.fields.len() != 2 {
            return Err(host("unexpected span type"));
        }
        {
            let live = lock(&self.0, "bindings allocations")?;
            if span.fields.iter().any(|(_, value)| {
                matches!(value, Value::NativeInt(p) if live.contains(&(*p as usize)))
            }) {
                return Err(host("bindings output still owns a live string"));
            }
        }
        let bytes: Vec<_> = s.unwrap_or_default().encode_utf16().flat_map(u16::to_le_bytes).collect();
        let length =
            i32::try_from(bytes.len() / 2).map_err(|_| host("bindings string too large"))?;
        // The managed marshaller represents an empty, non-null string as
        // begin=1,length=0 and does not free that sentinel.
        let ptr = if length == 0 {
            usize::from(s.is_some())
        } else {
            self.allocate(vm, bytes.len())?
        };
        let written = (|| {
            if length != 0 {
                vm.write_native(ptr, &bytes)?;
            }
            for (field, v) in span.fields.iter_mut() {
                let name = &vm.assembly(field.assembly)?.field(field.token)?.name;
                match (name.as_str(), v) {
                    ("begin", Value::NativeInt(p)) => *p = ptr as isize,
                    ("length", Value::I32(n)) => *n = length,
                    _ => return Err(host("unexpected span layout")),
                }
            }
            vm.write_byref(r, Value::Struct(span))
        })();
        if written.is_err() && length != 0 {
            self.release(vm, ptr)?;
        }
        written
    }
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) -> Option<Allocator> {
    if !vm.assemblies().any(|(_, module)| {
        module.name == "UnityEngine.CoreModule" && verified_linux_core(e, module.module_version_id)
    }) {
        return None;
    }
    let allocator = Allocator::default();
    let malloc = allocator.clone();
    on(
        vm,
        e,
        ALLOC,
        &["Malloc", "Malloc_Internal"],
        1,
        true,
        move |_, vm, a| {
            let bytes = usize::try_from(a[0].as_i32()?)
                .map_err(|_| host("negative bindings allocation"))?;
            Ok(Some(Value::NativeInt(
                malloc.allocate(vm, bytes.max(1))? as isize
            )))
        },
    );
    let free = allocator.clone();
    on(vm, e, ALLOC, &["Free"], 1, true, move |_, vm, a| {
        free.release(vm, a[0].as_native_int()? as usize)?;
        Ok(None)
    });
    Some(allocator)
}
