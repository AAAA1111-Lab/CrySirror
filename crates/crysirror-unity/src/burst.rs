// SPDX-License-Identifier: MPL-2.0
//! Player-owned Burst shared statics and the managed logging callback used by
//! the 2019 standalone player. No native Burst code is generated or entered.
use crysirror_dotnet::clr::{
    Error, Result, Runtime, Value,
    heap::{ObjectData, RootedObject},
    runtime::MethodKey,
    value::RuntimeToken,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const SERVICE: &str = "Unity.Burst.LowLevel.BurstCompilerService";
const MARSHAL: &str = "System.Runtime.InteropServices.Marshal";
const LOG_DELEGATE: &str = "Unity.Burst.BurstRuntime+NativeLogDelegate";

#[derive(Default)]
struct SharedStatics(HashMap<[u32; 4], (u32, u32, usize)>);

impl SharedStatics {
    // UnityPlayer 2019.4.9f1 x64 RVA 0x59a940. A size or alignment
    // difference rejects even a smaller request. The managed caller throws
    // on a null result. New storage is cleared once and lasts for the domain.
    fn get(&mut self, vm: &mut Runtime, key: [u32; 4], size: u32, align: u32) -> Result<usize> {
        let alignment = if align == 0 { 4 } else { align };
        if size == 0 {
            return Ok(0);
        }
        if let Some(&(previous_size, previous_alignment, address)) = self.0.get(&key) {
            return Ok(
                if (size, alignment) == (previous_size, previous_alignment) {
                    address
                } else {
                    0
                },
            );
        }
        self.0
            .try_reserve(1)
            .map_err(|e| Error::ResourceLimit(e.to_string()))?;
        let address = vm.allocate_domain_storage(size as usize, alignment as usize)?;
        self.0.insert(key, (size, alignment, address));
        Ok(address)
    }
}

fn key(vm: &Runtime, value: &Value) -> Result<[u32; 4]> {
    let Value::ByRef(reference) = value else {
        return Err(Error::InvalidProgram(
            "Burst Hash128 requires a managed reference".into(),
        ));
    };
    let Value::Struct(hash) = vm.read_byref(reference)? else {
        return Err(Error::InvalidProgram(
            "Burst Hash128 reference did not contain a struct".into(),
        ));
    };
    if vm.type_name(&hash.ty)? != "UnityEngine.Hash128"
        || vm.assembly(hash.ty.assembly)?.name != "UnityEngine.CoreModule"
    {
        return Err(Error::InvalidProgram(
            "Burst key must be a CoreModule Hash128".into(),
        ));
    }
    let mut words = [None; 4];
    for (field, value) in &hash.fields {
        let decl = vm.assembly(field.assembly)?.field(field.token)?;
        let i = match decl.name.as_str() {
            "m_u32_0" => 0,
            "m_u32_1" => 1,
            "m_u32_2" => 2,
            "m_u32_3" => 3,
            _ => continue,
        };
        words[i] = Some(value.as_i32()? as u32);
    }
    // Unassigned fields of a CLI value type are zero.
    Ok(words.map(|word| word.unwrap_or(0)))
}

pub fn install(vm: &mut Runtime) {
    let storage = Mutex::new(SharedStatics::default());
    vm.bind(
        MethodKey::new(
            SERVICE,
            "GetOrCreateSharedMemory",
            &["UnityEngine.Hash128&", "System.UInt32", "System.UInt32"],
            true,
        ),
        move |vm, args| {
            let key = key(vm, &args[0])?;
            let address = storage
                .lock()
                .map_err(|_| Error::Host("Burst shared-static lock poisoned".into()))?
                .get(vm, key, args[1].as_i32()? as u32, args[2].as_i32()? as u32)?;
            Ok(Some(Value::NativeInt(address as isize)))
        },
    );

    // FunctionPointer<T>.Invoke round-trips through Marshal in the managed
    // assembly. Negative, domain-local handles never contain executable addresses.
    let delegates = Arc::new(Mutex::new(Vec::<RootedObject>::new()));
    let registry = delegates.clone();
    vm.bind(
        MethodKey::new(
            MARSHAL,
            "GetFunctionPointerForDelegate",
            &[LOG_DELEGATE],
            true,
        ),
        move |vm, args| {
            let obj = args[0].as_object()?;
            let ObjectData::Delegate { ty, .. } = vm.heap.get(obj)? else {
                return Err(Error::InvalidProgram(
                    "expected a managed Burst log delegate".into(),
                ));
            };
            if vm.type_name(ty)? != LOG_DELEGATE || vm.assembly(ty.assembly)?.name != "Unity.Burst"
            {
                return Err(Error::InvalidProgram(
                    "expected Unity.Burst log delegate".into(),
                ));
            }
            let mut callbacks = registry
                .lock()
                .map_err(|_| Error::Host("Burst delegate lock poisoned".into()))?;
            let i = if let Some(i) = callbacks.iter().position(|d| d.object() == obj) {
                i
            } else {
                callbacks
                    .try_reserve(1)
                    .map_err(|e| Error::ResourceLimit(e.to_string()))?;
                callbacks.push(vm.root(obj)?);
                callbacks.len() - 1
            };
            Ok(Some(Value::NativeInt(!(i as isize))))
        },
    );
    vm.bind(
        MethodKey::new(
            MARSHAL,
            "GetDelegateForFunctionPointer",
            &["System.IntPtr", "System.Type"],
            true,
        ),
        move |vm, args| {
            let handle = args[0].as_native_int()?;
            let callbacks = delegates
                .lock()
                .map_err(|_| Error::Host("Burst delegate lock poisoned".into()))?;
            let root = callbacks.get((!handle) as usize).ok_or_else(|| {
                Error::Unsupported(
                    "native function pointer has no managed callback in this game domain".into(),
                )
            })?;
            let ObjectData::Delegate { ty, .. } = vm.heap.get(root.object())? else {
                return Err(Error::InvalidHandle("Burst callback".into()));
            };
            let ObjectData::Reflection {
                target: RuntimeToken::Type(expected),
                ..
            } = vm.heap.get(args[1].as_object()?)?
            else {
                return Err(Error::InvalidProgram(
                    "callback requires a delegate type".into(),
                ));
            };
            if ty != expected {
                return Err(Error::InvalidProgram(
                    "incompatible Burst callback delegate type".into(),
                ));
            }
            Ok(Some(Value::Object(root.object())))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_dotnet::clr::{TypeHandle, value::ManagedByRef};

    #[test]
    fn shared_static_is_zeroed_once_and_checks_identity_size_and_alignment() -> Result<()> {
        let mut vm = Runtime::with_game_config(Default::default());
        let mut statics = SharedStatics::default();
        let a = [1, 2, 3, 4];
        assert_eq!(statics.get(&mut vm, a, 0, 0)?, 0);
        let base = statics.get(&mut vm, a, 8, 0)?;
        assert!(base != 0 && base % 4 == 0);
        let word = ManagedByRef::Native {
            address: base,
            element: TypeHandle::builtin(8),
            read_only: false,
        };
        vm.write_byref(&word, Value::I32(5150))?;
        let untouched = ManagedByRef::Native {
            address: base + 4,
            element: TypeHandle::builtin(8),
            read_only: false,
        };
        assert_eq!(vm.read_byref(&untouched)?, Value::I32(0));
        assert_eq!(statics.get(&mut vm, a, 8, 4)?, base);
        assert_eq!(vm.read_byref(&word)?, Value::I32(5150));
        assert_eq!(statics.get(&mut vm, a, 4, 4)?, 0);
        assert_eq!(statics.get(&mut vm, a, 8, 16)?, 0);
        let other = statics.get(&mut vm, [1, 2, 3, 5], 8, 32)?;
        assert_ne!(base, other);
        assert_eq!(other % 32, 0);
        let mut limits = vm.resource_limits();
        limits.max_native_buffer_bytes = Some(40);
        vm.set_resource_limits(limits)?;
        assert!(statics.get(&mut vm, [2; 4], 1, 4).is_err());
        assert_eq!(vm.resource_usage()?.native_buffer_bytes, 40);
        assert_eq!(statics.get(&mut vm, a, 8, 0)?, base);
        Ok(())
    }

    #[test]
    #[ignore = "set UNITY_DATA to a 2019.4 player containing Unity.Burst.dll"]
    fn installed_burst_initializer_stores_a_managed_logging_callback() -> anyhow::Result<()> {
        use crate::managed_runtime::load_player_domain;
        use anyhow::Context;
        use crysirror_core::{
            path::{Mount, VfsPath},
            service::MemoryAssetReader,
        };
        use crysirror_dotnet::clr::{MethodHandle, metadata::TypeSig};
        let dir = std::path::PathBuf::from(std::env::var_os("UNITY_DATA").context("UNITY_DATA")?);
        let root = VfsPath::new(Mount::Asset, "Managed")?;
        let (mut vm, id) = load_player_domain(
            &root,
            "Unity.Burst.dll",
            &[],
            Default::default(),
            Default::default(),
            |p| {
                Ok(Arc::new(MemoryAssetReader(
                    std::fs::read(dir.join(p.relative()))?.into(),
                )))
            },
        )?;
        install(&mut vm);
        let ty = vm.find_type(id, "Unity.Burst.SharedStatic")?;
        let a = vm.assembly(id)?;
        let token = a
            .type_def(ty.token)?
            .methods
            .iter()
            .copied()
            .find(|t| {
                a.method(*t).is_ok_and(|m| {
                    m.name == "GetOrCreateSharedStaticInternal"
                        && m.signature.params
                            == [TypeSig::I8, TypeSig::I8, TypeSig::U4, TypeSig::U4]
                })
            })
            .context("original Burst method")?;
        let query = MethodHandle::new(id, token);
        let args = [
            Value::I64(0x123),
            Value::I64(0x444),
            Value::I32(8),
            Value::I32(4),
        ];
        let p = vm.invoke(query.clone(), &args)?.unwrap();
        assert_ne!(p.as_native_int()?, 0);
        assert_eq!(vm.invoke(query, &args)?, Some(p));
        let retained = vm.resource_usage()?.native_buffer_bytes;
        vm.invoke_static(id, "Unity.Burst.BurstRuntime", "Initialize", &[])?;
        assert!(vm.resource_usage()?.native_buffer_bytes > retained);
        let static_field = |vm: &Runtime, owner: &str, name: &str| -> anyhow::Result<Value> {
            let ty = vm.find_type(id, owner)?;
            let assembly = vm.assembly(id)?;
            let token = assembly
                .type_def(ty.token)?
                .fields
                .iter()
                .copied()
                .find(|t| assembly.field(*t).is_ok_and(|f| f.name == name))
                .context("original static field")?;
            Ok(vm.read_byref(&ManagedByRef::Static(
                crysirror_dotnet::clr::value::FieldHandle::new(id, token, ty),
            ))?)
        };
        let expected = static_field(&vm, "Unity.Burst.BurstRuntime", "ManagedNativeLog")?;
        let Value::Struct(instance) =
            static_field(&vm, "Unity.Burst.BurstRuntime+LogHelper", "Instance")?
        else {
            anyhow::bail!("missing original SharedStatic");
        };
        let buffer = instance
            .fields
            .iter()
            .find_map(|(f, v)| {
                vm.assembly(f.assembly)
                    .ok()?
                    .field(f.token)
                    .ok()
                    .filter(|f| f.name == "_buffer")
                    .map(|_| v)
            })
            .context("original SharedStatic buffer")?
            .as_native_int()?;
        let pointer_type = instance
            .ty
            .generic_args
            .first()
            .context("original function-pointer type")?;
        let assembly = vm.assembly(id)?;
        let getter_token = assembly
            .type_def(pointer_type.token)?
            .methods
            .iter()
            .copied()
            .find(|t| assembly.method(*t).is_ok_and(|m| m.name == "get_Invoke"))
            .context("original FunctionPointer<T>.Invoke")?;
        let mut getter = MethodHandle::new(id, getter_token);
        getter.type_args = pointer_type.generic_args.clone();
        // BurstRuntime.Log uses ldobj on get_Data's pointer before calling
        // get_Invoke. Use the same checked value copy and the original getter.
        let value = vm.read_domain_storage_value(buffer as usize, pointer_type)?;
        let actual = vm
            .invoke(getter, &[value])
            .context("Burst FunctionPointer.Invoke")?;
        assert_eq!(actual, Some(expected));
        Ok(())
    }
}
