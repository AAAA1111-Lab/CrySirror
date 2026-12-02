// SPDX-License-Identifier: MPL-2.0
//! The v27 Win64 Burst IL postprocessor emits a startup method that calls
//! il2cpp_runtime_class_init on each generated direct-call class. Its .cctor
//! compiles a method pair and writes the deferred compilation handle into an
//! IntPtr static. Recognize the full control flow and trace each target through
//! the loaded image's own type, method, field-offset and usage registrations.
use crate::{
    RuntimeMetadata,
    burst_delegate::{Bindings, Reader, class, only_method},
    clr::MethodHandle,
    code::{Architecture, Pointers, method_body, module_table},
    domain::module_byte,
    native_image::{ImageRuntime, Primitive, StaticSignature},
    types::{RegisteredTypes, data},
};
use anyhow::{Context, Result, ensure};
use crysirror_resource::pe::PeData;
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct DirectCalls {
    plans: HashMap<(String, u32), Plan>,
    // A completed .cctor publishes even a zero IntPtr. Absence denotes a
    // class that hasn't run (or failed before the native field write).
    fields: HashMap<(u32, u32), u64>,
    failed_classes: HashMap<u32, String>,
}

struct Guard {
    slots: Vec<u32>,
    byte: u32,
}
struct Plan {
    guard: MethodHandle,
    constructors: Vec<(Constructor, MethodHandle)>,
}
struct Constructor {
    class: u32,
    field: u32,
    guard_byte: u32,
    burst: u32,
    managed: u32,
    delegate: u32,
}

fn metadata_guard(d: &mut Reader, pe: &PeData, resolver: u32) -> Result<Guard> {
    let byte = d.rel(&[0x80, 0x3d], &[0])?;
    ensure!(
        module_byte(pe, byte, true)? == 0,
        "invalid initial metadata state"
    );
    d.take(&[0x75])?;
    let skip = d.byte()?;
    let end = d.pc + usize::from(skip);
    let mut slots = Vec::new();
    let mut helper = None;
    while d.starts(&[0x48, 0x8d, 0x0d]) {
        slots.push(d.rel(&[0x48, 0x8d, 0x0d], &[])?);
        let call = d.call()?;
        ensure!(
            helper.is_none_or(|h| h == call),
            "inconsistent runtime metadata helper"
        );
        helper = Some(call);
    }
    ensure!(
        d.rel(&[0xc6, 5], &[1])? == byte && d.pc == end,
        "invalid metadata guard destination"
    );
    ensure!(
        helper == Some(resolver),
        "unrecognized metadata initialization helper"
    );
    Ok(Guard { slots, byte })
}

fn class_guard(d: &mut Reader, init: u32, tail: bool) -> Result<()> {
    // Branch to the next class if !has_cctor or cctor_finished.
    d.take(&[0xf6, 0x81, 0x33, 1, 0, 0, 4])?;
    if tail {
        d.take(&[
            0x74, 0x12, 0x83, 0xb9, 0xe0, 0, 0, 0, 0, 0x75, 9, 0x48, 0x83, 0xc4, 0x28,
        ])?;
        ensure!(
            d.rel(&[0xe9], &[])? == init,
            "unexpected class-init tail call"
        );
        d.take(&[0x48, 0x83, 0xc4, 0x28, 0xc3])
    } else {
        d.take(&[0x74, 0x0e, 0x83, 0xb9, 0xe0, 0, 0, 0, 0, 0x75, 5])?;
        ensure!(d.call()? == init, "unexpected class initializer target");
        Ok(())
    }
}

fn intptr_field(types: &RegisteredTypes, owner: u32, offset: u8) -> Result<u32> {
    let (intptr, _) = types
        .metadata
        .by_value_type_index("mscorlib", "System", "IntPtr")?;
    let mut found = None;
    for (i, (ty, token)) in types.metadata.owner_fields(owner)?.enumerate() {
        if types.field_offset(owner, i)? != i32::from(offset) {
            continue;
        }
        let ptr = types
            .table
            .get(ty as usize)
            .context("invalid static field type pointer")?;
        let native = data(&types.pe, types.arch, ptr, 16)?;
        let flags = u32::from_le_bytes(native[8..12].try_into()?);
        ensure!(
            u64::from_le_bytes(native[..8].try_into()?) == u64::from(intptr)
                && flags >> 16 == 0x18
                && flags & 0x10 != 0,
            "direct-call destination is not a static IntPtr"
        );
        ensure!(
            found.replace(token).is_none(),
            "ambiguous direct-call static field"
        );
    }
    found.context("missing direct-call static field")
}

fn native_method<'p>(types: &RegisteredTypes<'_, 'p>, method: u32) -> Result<(u32, &'p [u8])> {
    let def = types.method_definition(method)?;
    let table = module_table(&types.pe, types.arch, def.image)?;
    method_body(&types.pe, table, def.image, def.token)
}

fn constructor(
    types: &RegisteredTypes,
    usage: &RuntimeMetadata,
    owner: u32,
    init: u32,
    compiler: u32,
    compile_rva: u32,
) -> Result<Constructor> {
    ensure!(
        types.metadata.has_type_initializer(owner)?,
        "direct-call class has no type initializer flag"
    );
    let index = only_method(&types.metadata, types, owner, ".cctor")?;
    let def = types.method_definition(index)?;
    let sig = types.static_signature(def.image, def.token)?;
    ensure!(
        def.owner == owner
            && def.flags & 0x1810 == 0x1810
            && sig.parameters.is_empty()
            && sig.result == Primitive::Void,
        "incompatible generated class initializer"
    );
    let (base, bytes) = native_method(types, index)?;
    let mut d = Reader { base, bytes, pc: 0 };
    d.take(&[
        0x48, 0x89, 0x5c, 0x24, 8, 0x48, 0x89, 0x74, 0x24, 16, 0x57, 0x48, 0x83, 0xec, 0x20,
    ])?;
    let guard = metadata_guard(&mut d, &types.pe, usage.ilpp_metadata_helper(types)?)?;
    for &slot in &guard.slots {
        usage.resolve(types, slot)?;
    }
    let compiler_slot = d.slot(0x0d)?;
    let burst = d.slot(0x1d)?;
    let managed = d.slot(0x3d)?;
    let delegate = d.slot(0x35)?;
    ensure!(
        class(usage, types, compiler_slot)? == compiler,
        "cctor targets different compiler class"
    );
    class_guard(&mut d, init, false)?;
    d.take(&[
        0x45, 0x33, 0xc9, 0x4c, 0x8b, 0xc6, 0x48, 0x8b, 0xd7, 0x48, 0x8b, 0xcb,
    ])?;
    ensure!(
        d.call()? == compile_rva,
        "cctor call does not match registered CompileILPPMethod"
    );
    let self_slot = d.slot(0x15)?;
    ensure!(
        class(usage, types, self_slot)? == owner,
        "cctor writes another class's fields"
    );
    ensure!(
        [compiler_slot, burst, managed, delegate, self_slot]
            .iter()
            .all(|v| guard.slots.contains(v)),
        "cctor uses uninitialized metadata slot"
    );
    // The self class_init is reentrant on this thread. Both continuations
    // select this owner's static storage; preserve the declared store offset.
    d.take(&[
        0x48, 0x8b, 0xd8, 0xf6, 0x82, 0x33, 1, 0, 0, 4, 0x74, 0x21, 0x83, 0xba, 0xe0, 0, 0, 0, 0,
        0x75, 0x18, 0x48, 0x8b, 0xca,
    ])?;
    ensure!(
        d.call()? == init && d.slot(0x0d)? == self_slot,
        "invalid cctor self initialization"
    );
    d.take(&[
        0x48, 0x8b, 0x91, 0xb8, 0, 0, 0, 0xeb, 7, 0x48, 0x8b, 0x92, 0xb8, 0, 0, 0, 0x48, 0x8b,
        0x74, 0x24, 0x38, 0x48, 0x89, 0x5a,
    ])?;
    let field = intptr_field(types, owner, d.byte()?)?;
    d.take(&[
        0x48, 0x8b, 0x5c, 0x24, 0x30, 0x48, 0x83, 0xc4, 0x20, 0x5f, 0xc3,
    ])?;
    Ok(Constructor {
        class: owner,
        field,
        guard_byte: guard.byte,
        burst,
        managed,
        delegate,
    })
}

impl DirectCalls {
    pub(crate) fn plan_count(&self) -> usize {
        self.plans.len()
    }
    pub(crate) fn static_pointer(&self, owner: u32, field: u32) -> Option<u64> {
        self.fields.get(&(owner, field)).copied()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_initialize(
        &mut self,
        key: &(String, u32),
        types: &RegisteredTypes,
        module: Pointers,
        sig: &StaticSignature,
        entry: u32,
        bytes: &[u8],
        bindings: &mut Bindings,
        vm: &mut ImageRuntime,
    ) -> Result<bool> {
        if !self.plans.contains_key(key) {
            if types.arch != Architecture::Amd64
                || types.metadata.version() != 27
                || sig.result != Primitive::Void
                || !sig.parameters.is_empty()
                || !bytes.starts_with(&[0x48, 0x83, 0xec, 0x28, 0x80, 0x3d])
                || types
                    .metadata
                    .static_method_token(&key.0, "", "$BurstDirectCallInitializer", "Initialize")
                    .ok()
                    != Some(key.1)
            {
                return Ok(false);
            }
            let (module_entry, _) = method_body(&types.pe, module, &key.0, key.1)?;
            ensure!(
                entry == module_entry,
                "direct-call initializer registration mismatch"
            );
            let init = types.pe.export_rva("il2cpp_runtime_class_init")?;
            let mut d = Reader {
                base: entry,
                bytes,
                pc: 0,
            };
            d.take(&[0x48, 0x83, 0xec, 0x28])?;
            let usage = bindings.metadata();
            let guard = metadata_guard(&mut d, &types.pe, usage.ilpp_metadata_helper(types)?)?;
            for &slot in &guard.slots {
                usage.resolve(types, slot)?;
            }
            let compiler =
                types
                    .metadata
                    .named_type("Unity.Burst.dll", "Unity.Burst", "BurstCompiler")?;
            let compile = only_method(&types.metadata, types, compiler, "CompileILPPMethod")?;
            let (compile_rva, _) = native_method(types, compile)?;
            let mut constructors = Vec::new();
            loop {
                let slot = d.slot(0x0d)?;
                ensure!(
                    guard.slots.contains(&slot),
                    "class guard uses unprepared type"
                );
                let owner = class(usage, types, slot)?;
                let tail = d.bytes.get(d.pc + 8) == Some(&0x12);
                class_guard(&mut d, init, tail)?;
                constructors.push(constructor(
                    types,
                    usage,
                    owner,
                    init,
                    compiler,
                    compile_rva,
                )?);
                if tail {
                    break;
                }
            }
            ensure!(
                self.plans.len() < 8192,
                "direct-call initializer cache full"
            );
            // Admit every constructor before creating any CLR image fields.
            let constructors = constructors
                .into_iter()
                .map(|ctor| {
                    let guard = vm.set_initialized_byte(ctor.guard_byte, 0)?;
                    Ok((ctor, guard))
                })
                .collect::<Result<_>>()?;
            self.plans.insert(
                key.clone(),
                Plan {
                    guard: vm.set_initialized_byte(guard.byte, 0)?,
                    constructors,
                },
            );
        }
        let plan = &self.plans[key];
        vm.invoke(plan.guard.clone(), &[])?;
        for (c, guard) in &plan.constructors {
            let field = (c.class, c.field);
            if self.fields.contains_key(&field) {
                continue;
            }
            if let Some(reason) = self.failed_classes.get(&c.class) {
                anyhow::bail!("class initializer {} previously failed: {reason}", c.class);
            }
            let result = (|| -> Result<u64> {
                vm.invoke(guard.clone(), &[])?;
                let compiler = bindings.initialize_compiler(types)?;
                ensure!(
                    compiler.force_disable_compilation && !compiler.enable_compilation,
                    "unsupported enabled Burst ILPP compiler"
                );
                ensure!(
                    compiler.on_compile_ilpp_method.is_none(),
                    "Burst OnCompileILPPMethod callback requires delegate dispatch"
                );
                bindings
                    .metadata()
                    .ilpp_fallback(types, c.burst, c.managed, c.delegate)
            })();
            match result {
                Ok(pointer) => {
                    self.fields.insert(field, pointer);
                }
                Err(error) => {
                    self.failed_classes.insert(c.class, format!("{error:#}"));
                    return Err(error).with_context(|| {
                        format!("Burst direct-call class initializer {}", c.class)
                    });
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LoadedModule;
    use std::{fs, path::PathBuf};

    #[test]
    #[ignore = "set ROOM_GIRL_ROOT to the installed v27 AMD64 player"]
    fn changed_ctor_call_is_rejected_before_field_publication() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let bytes = fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let mut native = fs::read(root.join("GameAssembly.dll"))?;
        // Corrupt the LAST generated constructor's call displacement in a
        // private byte buffer. Earlier class fields must not be published.
        let image = PeData::parse(&native)?;
        let call = 0x0279_0c8a;
        let section = image
            .sections()
            .iter()
            .find(|s| crate::code::within_section(s, call, 5))
            .context("test constructor call RVA")?;
        let offset = (section.file_offset + call - section.rva) as usize;
        assert_eq!(native[offset], 0xe8);
        native[offset + 1] ^= 1;
        let mut player = LoadedModule::load(bytes, native)?;
        let err = player
            .initialize(
                "Unity.Collections",
                "",
                "$BurstDirectCallInitializer",
                "Initialize",
            )
            .unwrap_err();
        assert!(format!("{err:#}").contains("CompileILPPMethod"), "{err:#}");
        assert_eq!(player.direct_static_pointer(10278, 0x0400_0017), None);
        Ok(())
    }

    #[test]
    #[ignore = "set ROOM_GIRL_ROOT to the installed v27 AMD64 player"]
    fn installed_burst_direct_initializer_publishes_all_deferred_fields_once() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let bytes = fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let pe = fs::read(root.join("GameAssembly.dll"))?;
        let mut player = LoadedModule::load(bytes, pe)?;
        // Native class-init order: two allocator direct calls, a collections
        // allocator and the two generated xxHash3 direct calls.
        let fields = [
            (10278, 0x0400_0017),
            (10281, 0x0400_001f),
            (10320, 0x0400_01f6),
            (10325, 0x0400_01fb),
            (10327, 0x0400_01fd),
        ];
        for &(owner, field) in &fields {
            assert_eq!(player.direct_static_pointer(owner, field), None);
        }
        for _ in 0..2 {
            player.initialize(
                "Unity.Collections",
                "",
                "$BurstDirectCallInitializer",
                "Initialize",
            )?;
            for &(owner, field) in &fields {
                assert_eq!(player.direct_static_pointer(owner, field), Some(0));
                // Adjacent Pointer is lazily populated by GetFunctionPointerDiscard.
                assert_eq!(player.direct_static_pointer(owner, field - 1), None);
            }
            assert_eq!(player.compiled_count(), 1);
        }
        assert!(
            player
                .burst_compiler()
                .context("compiler state")?
                .force_disable_compilation
        );
        Ok(())
    }
}
