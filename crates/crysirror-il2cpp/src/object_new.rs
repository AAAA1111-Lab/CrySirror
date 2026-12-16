// SPDX-License-Identifier: MPL-2.0
//! Unity 2020.3 and 2021.3 Windows x64 codegen object allocation. The generated entry
//! tailcalls the same implementation as il2cpp_object_new. The exported API
//! wraps it with a separate null-return path; it is not a generated thunk.
//! Recognition identifies the call, not which concrete types our heap supports.
//! The heap must validate the resolved class and reject unsupported object
//! layouts, finalization and runtime-special allocation before admitting it.
use crate::{
    burst_delegate::{executable, helper_target},
    class_init,
    code::Architecture,
    types::RegisteredTypes,
};
use anyhow::{Context, Result, ensure};

pub(crate) fn is_object_new(types: &RegisteredTypes<'_, '_>, target_va: u64) -> bool {
    matches_allocator(types, target_va).is_ok()
}

fn matches_allocator(types: &RegisteredTypes<'_, '_>, target_va: u64) -> Result<()> {
    ensure!(types.arch == Architecture::Amd64, "unknown allocator architecture");
    if types.metadata.version() == 29 {
        return matches_allocator_v29(types, target_va);
    }
    ensure!(types.metadata.version() == 27, "unknown allocator ABI");
    let pe = &types.pe;
    let target = u32::try_from(
        target_va
            .checked_sub(pe.image_base())
            .context("allocator outside image")?,
    )?;
    let wrapper = pe.export_rva("il2cpp_object_new")?;
    let implementation = helper_target(pe, wrapper, &[0x48, 0x83, 0xec, 0x28, 0xe8])?;
    ensure!(
        target == implementation || helper_target(pe, target, &[0xe9])? == implementation,
        "different allocation helper"
    );
    let api = executable(pe, wrapper, 18)?;
    ensure!(
        api[9..] == [0xeb, 2, 0x33, 0xc0, 0x48, 0x83, 0xc4, 0x28, 0xc3],
        "unknown object_new export wrapper"
    );
    implementation
        .checked_add(0x110)
        .context("allocator body RVA overflow")?;
    let body = executable(pe, implementation, 0x111)?;
    let operation = |at: usize, bytes: &[u8]| -> Result<()> {
        ensure!(
            body.get(at..at + bytes.len()) == Some(bytes),
            "unsupported object_new operation at +{at:#x}"
        );
        Ok(())
    };

    let init_layout = helper_target(pe, implementation + 0x0d, &[0xe8])?;
    ensure!(
        executable(pe, init_layout, 20)?[13..] == [0xf6, 0x81, 0x32, 1, 0, 0, 4],
        "unknown class layout initializer"
    );
    let special = helper_target(pe, implementation + 0x15, &[0xe8])?;
    ensure!(
        executable(pe, special, 13)?[4..] == [0x48, 0x8b, 0x41, 0x60, 0x48, 0x85, 0xc0, 0x74, 0x57],
        "unknown generic substitution predicate"
    );
    operation(
        0x1a,
        &[
            0x84, 0xc0, 0x74, 0x19, 0x48, 0x8b, 0x43, 0x60, 0xb2, 1, 0x48, 0x8b, 0x48, 8, 0x48,
            0x8b, 0x49, 8, 0x48, 0x8b, 9,
        ],
    )?;
    // The has_references and instance_size exports independently define the
    // two class members that select and size the atomic/scanned allocations.
    let size = helper_target(pe, pe.export_rva("il2cpp_class_instance_size")?, &[0xe9])?;
    ensure!(
        executable(pe, size, 7)? == [0x8b, 0x81, 0xf8, 0, 0, 0, 0xc3],
        "different instance size field"
    );
    let refs = helper_target(pe, pe.export_rva("il2cpp_class_has_references")?, &[0xe9])?;
    ensure!(
        executable(pe, refs, 35)?[23..]
            == [0x0f, 0xb6, 0x83, 0x32, 1, 0, 0, 0xc0, 0xe8, 5, 0x24, 1],
        "different GC references flag"
    );
    operation(0x37, &[0xf6, 0x83, 0x32, 1, 0, 0, 0x20, 0x75, 0x67])?;
    operation(0x45, &[0x8b, 0xb3, 0xf8, 0, 0, 0, 0x8b, 0xce])?;
    operation(
        0x52,
        &[
            0x33, 0xd2, 0x48, 0x8b, 0xf8, 0x48, 0x89, 0x18, 0x48, 0x8d, 0x48, 0x10, 0x48, 0x89,
            0x50, 8,
        ],
    )?;
    // The same zero-fill helper receives rdx=0 and either the rounded
    // small payload length or instance_size minus the two-word object header.
    let clear = helper_target(pe, implementation + 0x8b, &[0xe8])?;
    ensure!(
        helper_target(pe, implementation + 0x9b, &[0xe8])? == clear,
        "large and small object payload initialization differ"
    );
    executable(pe, clear, 1)?;
    operation(0x97, &[0x4c, 0x8d, 0x46, 0xf0])?;
    operation(
        0xa7,
        &[
            0x48, 0x83, 0x7b, 8, 0, 0x8b, 0x8b, 0xf8, 0, 0, 0, 0x74, 0x0a,
        ],
    )?;
    operation(0xc3, &[0x48, 0x89, 0x18, 0x48, 0x8b, 0xf8])?;
    operation(
        0xd1,
        &[0xf6, 0x83, 0x33, 1, 0, 0, 2, 0x74, 8, 0x48, 0x8b, 0xcf],
    )?;
    // The object is allocated first. ClassInit runs before exposing the new
    // reference; failures must propagate through the managed call.
    let ctor_export = u32::try_from(class_init::helper_va(types)? - pe.image_base())?;
    let ctor_impl = helper_target(pe, ctor_export, &[0xe9])?;
    operation(0xfb, &[0x48, 0x8b, 0xcb])?;
    ensure!(
        helper_target(pe, implementation + 0xfe, &[0xe8])? == ctor_impl,
        "allocator calls a different class initializer"
    );
    operation(
        0x103,
        &[
            0x48, 0x8b, 0x5c, 0x24, 0x38, 0x48, 0x8b, 0xc7, 0x48, 0x83, 0xc4, 0x20, 0x5f, 0xc3,
        ],
    )?;
    Ok(())
}

/// v29's generated call directly targets Object::New. Its PE export uses
/// the same catch/null wrapper as v27, but class initialization, GC paths
/// and the large-object payload clear have a different codegen shape.
fn matches_allocator_v29(types: &RegisteredTypes, va: u64) -> Result<()> {
    let pe = &types.pe;
    let wrapper = pe.export_rva("il2cpp_object_new")?;
    let implementation = helper_target(pe, wrapper, &[0x48, 0x83, 0xec, 0x28, 0xe8])?;
    ensure!(
        va == pe.image_base().checked_add(u64::from(implementation)).context("v29 object_new target overflow")?,
        "different v29 allocation helper"
    );
    ensure!(
        executable(pe, wrapper, 18)?[9..] == [0xeb, 2, 0x33, 0xc0, 0x48, 0x83, 0xc4, 0x28, 0xc3],
        "unknown v29 catching allocation wrapper"
    );
    let body = executable(pe, implementation, 0x113)?;
    let op = |at: usize, expected: &[u8]| -> Result<()> {
        ensure!(
            body.get(at..at + expected.len()) == Some(expected),
            "unsupported v29 object_new operation at +{at:#x}"
        );
        Ok(())
    };
    let call = |offset: u32| -> Result<u32> {
        helper_target(
            pe,
            implementation.checked_add(offset).context("v29 allocator call overflow")?,
            &[0xe8],
        )
    };
    op(0, &[0x48,0x89,0x5c,0x24,0x18,0x57,0x48,0x83,0xec,0x30,0x48,0x8b,0xd9])?;
    let layout = call(0x0d)?;
    ensure!(
        executable(pe, layout, 16)?[9..] == [0xf6,0x81,0x32,1,0,0,2],
        "unknown v29 class layout initializer"
    );
    // Generic substitution uses non-null generic_class and vtype flag.
    // Only the ordinary instance/closed types backed by our managed heap
    // pass the caller's separate registered type/instance-layout checks.
    op(0x12, &[0x48,0x83,0x7b,0x60,0,0x74,0x0d,0xf6,0x83,0x32,1,0,0,8,0x74,4,0x48,0x8b,0x5b,0x40])?;
    let size = pe.export_rva("il2cpp_class_instance_size")?;
    ensure!(
        executable(pe, size, 7)? == [0x8b,0x81,0xf8,0,0,0,0xc3],
        "different v29 instance_size field"
    );
    let refs = pe.export_rva("il2cpp_class_has_references")?;
    ensure!(
        executable(pe, refs, 44)?[32..] == [0x0f,0xb6,0x83,0x32,1,0,0,0xc0,0xe8,5,0x24,1],
        "different v29 has_references flag"
    );
    op(0x26, &[0xf6,0x83,0x32,1,0,0,0x20,0x8b,0x8b,0xf8,0,0,0,0x75,0x5d,0x33,0xd2])?;
    op(0x3c, &[0x33,0xd2,0x48,0x8b,0xf8,0x48,0x89,0x18,0x48,0x8d,0x48,0x10,0x48,0x89,0x50,8])?;
    // Instance size decides whether the same clear helper receives the
    // rounded small payload or size minus the two-word header. All success
    // edges rejoin after initialization, without skipping class-init.
    op(0x4c, &[0x81,0xbb,0xf8,0,0,0,0x80,0,0,0,0x44,0x8b,0x83,0xf8,0,0,0,0x73,0x28])?;
    op(0x7a, &[0x74,0x3a,0x49,0xc1,0xe0,3])?;
    op(0x85, &[0xeb,0x2f,0x49,0x83,0xc0,0xf0])?;
    op(0x90, &[0xeb,0x24])?;
    let clear = call(0x80)?;
    ensure!(clear == call(0x8b)?, "v29 large/small objects use different payload clearing");
    executable(pe, clear, 1)?;
    op(0x92, &[0x48,0x83,0x7b,8,0,0x74,0x0d,0x48,0x8b,0xd3])?;
    executable(pe, call(0x9c)?, 1)?;
    op(0xa1, &[0x48,0x8b,0xf8,0xeb,0x18])?;
    op(0xa6, &[0xba,1,0,0,0])?;
    ensure!(call(0x37)? == call(0xab)?, "v29 atomic and untyped-scanned allocation disagree");
    op(0xb0, &[0x48,0x8b,0xf8,0x48,0x89,0x18])?;
    op(0xbe, &[0xf6,0x83,0x33,1,0,0,2,0x74,0x1e])?; // native finalizer
    op(0xfd, &[0x48,0x8b,0xcb])?;
    let initializer = u32::try_from(class_init::helper_va(types)? - pe.image_base())?;
    ensure!(call(0x100)? == initializer, "v29 allocator class-init target mismatch");
    op(0x105, &[0x48,0x8b,0x5c,0x24,0x50,0x48,0x8b,0xc7,0x48,0x83,0xc4,0x30,0x5f,0xc3])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    #[test]
    #[ignore = "requires installed SAMABAKE_ROOT"]
    fn installed_v29_object_new_requires_real_registration_gc_and_class_init() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
        let mut metadata = fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let mut bytes = fs::read(root.join("GameAssembly.dll"))?;
        let directory = crate::metadata::player_directory::read(&mut metadata, &bytes)?
            .context("installed v29 player directory")?;
        let metadata = directory.metadata(&metadata)?;
        let types = RegisteredTypes::parse(&metadata, &bytes)?;
        let pe = &types.pe;
        let base = pe.image_base();
        for call in [0x2e20c38, 0x2e200bc] {
            let target = helper_target(pe, call, &[0xe8])?;
            assert_eq!(target, 0x3121c0);
            matches_allocator(&types, base + u64::from(target))?;
        }
        for other in [0x35b9b0, 0x3122e0, 0x311c80, 0x311680, 0x312780] {
            assert!(!is_object_new(&types, base + other));
        }
        let positions = [0x35b9b9, 0x35a403, 0x35a509, 0x3121e8, 0x312246, 0x31224c, 0x3122c1];
        let offsets = positions.map(|rva| {
            let section = pe.sections().iter()
                .find(|section| crate::code::within_section(section, rva, 1)).unwrap();
            (section.file_offset + rva - section.rva) as usize
        });
        for offset in offsets {
            bytes[offset] ^= 1;
            let other = RegisteredTypes::parse(&metadata, &bytes)?;
            assert!(!is_object_new(&other, base + 0x3121c0), "accepted damaged allocator at {offset:#x}");
            bytes[offset] ^= 1;
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn installed_generated_object_new_is_distinct_from_catching_api_and_other_allocators()
    -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let metadata =
            fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let metadata = crate::Metadata::parse(&metadata)?;
        let mut bytes = fs::read(root.join("GameAssembly.dll"))?;
        let types = RegisteredTypes::parse(&metadata, &bytes)?;
        let pe = &types.pe;
        let base = pe.image_base();
        for call in [0x1345da9, 0x71e812, 0x71e88f, 0x5fb0a2] {
            let target = helper_target(pe, call, &[0xe8])?;
            assert_eq!(target, 0x384a50);
            matches_allocator(&types, base + u64::from(target))?;
        }
        assert!(is_object_new(&types, base + 0x34fbf0));
        for other in [0x384520, 0x384a40, 0x30a1d0, 0x384a90] {
            assert!(!is_object_new(&types, base + other));
        }
        assert!(!is_object_new(&types, 0));
        let offset = |rva| -> Result<usize> {
            let section = pe
                .sections()
                .iter()
                .find(|s| crate::code::within_section(s, rva, 1))
                .context("test allocation RVA")?;
            Ok((section.file_offset + rva - section.rva) as usize)
        };
        let redirects = [
            offset(0x384a51)?,
            offset(0x34fcc7)?,
            offset(0x34fc37)?,
            offset(0x34fcef)?,
            offset(0x30a1db)?,
        ];
        for at in redirects {
            bytes[at] ^= 1;
            let damaged = RegisteredTypes::parse(&metadata, &bytes)?;
            assert!(
                !is_object_new(&damaged, base + 0x384a50),
                "accepted damaged allocator at {at:#x}"
            );
            bytes[at] ^= 1;
        }
        Ok(())
    }
}
