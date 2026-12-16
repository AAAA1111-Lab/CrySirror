// SPDX-License-Identifier: MPL-2.0
//! Verified Windows v29 BurstCompilerOptions static constructor.
//! The portable player supports the same explicit disable switch as v27;
//! it neither reads the host process argv nor assumes a Windows C++ layout.
use super::*;
use crate::{
    UsageIdentity,
    burst_delegate::{Reader, executable, helper_target},
    class_layout::FieldLayout,
};

struct Options<'a> {
    disable: FieldLayout<'a>,
    sync: FieldLayout<'a>,
}

fn find_value(types: &RegisteredTypes, slot: u32, expected: &str) -> Result<()> {
    let UsageIdentity::StringLiteral { index } = crate::RuntimeMetadata::describe(types, slot)?
    else {
        anyhow::bail!("v29 Burst option is not a string literal")
    };
    ensure!(
        types.metadata.string_literal(index)? == expected,
        "unknown v29 Burst option"
    );
    Ok(())
}

fn verify<'m>(types: &RegisteredTypes<'m, '_>, owner: u32, entry: u32) -> Result<Options<'m>> {
    let pe = &types.pe;
    let instructions = executable(pe, entry, 0x22d)?;
    let mut r = Reader {
        base: entry,
        bytes: instructions,
        pc: 0x41,
    };

    // These four operations are the same in the registered
    // mscorlib Environment.GetCommandLineArgs and the inlined .cctor.
    let read_args = |r: &mut Reader| -> Result<(u32, u32, u32, u32)> {
        let string = r.slot(0x0d)?;
        r.take(&[0x45, 0x33, 0xc0])?;
        let argc = r.rel(&[0x48, 0x63, 0x1d], &[])?;
        r.take(&[0xba, 1, 0, 0, 0])?;
        let array_class = r.call()?;
        r.take(&[0x48, 0x8b, 0xd3, 0x48, 0x8b, 0xc8])?;
        let array = r.call()?;
        Ok((string, argc, array_class, array))
    };
    let (string, argc, class, allocate) = read_args(&mut r)?;
    let core = il2cpp_code::module_table(pe, types.arch, "mscorlib.dll")?;
    let env = types.metadata.static_method_token(
        "mscorlib.dll",
        "System",
        "Environment",
        "GetCommandLineArgs",
    )?;
    let (env, _) = il2cpp_code::method_body(pe, core, "mscorlib.dll", env)?;
    let mut original = Reader {
        base: env,
        bytes: executable(pe, env, 0x80)?,
        pc: 0x0a,
    };
    ensure!(
        read_args(&mut original)? == (string, argc, class, allocate),
        "v29 options does not scan original guest arguments"
    );
    let string_def = types
        .metadata
        .by_value_type_index("mscorlib.dll", "System", "String")?
        .0;
    ensure!(
        crate::RuntimeMetadata::describe(types, string)?
            == (UsageIdentity::Class {
                type_def: string_def
            }),
        "v29 argv does not build original String[]"
    );
    ensure!(
        helper_target(
            pe,
            pe.export_rva("il2cpp_array_class_get")?,
            &[0x45, 0x33, 0xc0, 0xe9]
        )? == class
            && helper_target(pe, pe.export_rva("il2cpp_array_new_specific")?, &[0xe9])? == allocate,
        "v29 argv does not use original vector helpers"
    );
    for (export, at) in [
        ("il2cpp_set_commandline_arguments", 0x21),
        ("il2cpp_set_commandline_arguments_utf16", 0x1f),
    ] {
        let body = helper_target(
            pe,
            pe.export_rva(export)?,
            &[0x48, 0x8b, 0xc2, 0x8b, 0xd1, 0x48, 0x8b, 0xc8, 0xe9],
        )?;
        let mut setter = Reader {
            base: body,
            bytes: executable(pe, body, 0x2c)?,
            pc: at,
        };
        ensure!(
            setter.rel(&[0x89, 0x1d], &[])? == argc,
            "v29 guest argument count mismatch"
        );
    }

    let layout = types.class_layout(owner)?;
    let disable = layout.static_field_at(0)?.clone();
    let sync = layout.static_field_at(1)?.clone();
    ensure!(
        disable.name == "ForceDisableBurstCompilation"
            && sync.name == "ForceBurstCompilationSynchronously"
            && [&disable, &sync].iter().all(|field| field.type_tag == 2
                && field.width == Some(1)
                && field.type_modifiers == 0),
        "v29 Burst option field layout mismatch"
    );
    let compare = |r: &mut Reader| -> Result<u32> {
        r.take(&[
            0x4c, 0x63, 0x43, 0x10, 0x48, 0x8d, 0x4b, 0x14, 0x4d, 0x03, 0xc0, 0x48, 0x83, 0xc2,
            0x14, 0x45, 0x33, 0xc9,
        ])?;
        r.call()
    };
    r.pc = 0x172;
    find_value(types, r.slot(0x15)?, "--burst-disable-compilation")?;
    r.pc = 0x184;
    ensure!(
        r.rel(&[0x0f, 0x84], &[])? == entry + 0x20b,
        "v29 disable identity join"
    );
    r.pc = 0x19c;
    let equals = compare(&mut r)?;
    r.take(&[0x84, 0xc0, 0x75, 0x54])?;
    r.pc = 0x1b7;
    find_value(types, r.slot(0x15)?, "--burst-force-sync-compilation")?;
    r.take(&[0x48, 0x3b, 0xda, 0x74, 0x2d])?;
    r.pc = 0x1d5;
    ensure!(
        compare(&mut r)? == equals,
        "v29 command-line options use different comparisons"
    );
    r.take(&[0x84, 0xc0, 0x74, 0x2c])?;
    let sync_owner = r.slot(5)?;
    r.take(&[
        0x48, 0x8b, 0x88, 0xb8, 0, 0, 0, 0xc6, 0x41, 1, 1, 0xff, 0xc7, 0x8b, 0xc7,
    ])?;
    ensure!(
        r.rel(&[0xe9], &[])? == entry + 0x160,
        "v29 force-sync loop destination"
    );
    r.pc = 0x20b;
    let disable_owner = r.slot(5)?;
    r.take(&[
        0x48, 0x8b, 0x88, 0xb8, 0, 0, 0, 0xc6, 1, 1, 0xff, 0xc7, 0x8b, 0xc7,
    ])?;
    ensure!(
        r.rel(&[0xe9], &[])? == entry + 0x160,
        "v29 force-disable loop destination"
    );
    ensure!(
        disable_owner == sync_owner
            && crate::RuntimeMetadata::describe(types, sync_owner)?
                == (UsageIdentity::Class { type_def: owner }),
        "v29 options modify another class"
    );
    r.take(&[0x48, 0x83, 0xc4, 0x40, 0x5f, 0x5d, 0x5b, 0xc3])?;
    Ok(Options { disable, sync })
}

fn portable_flags(arguments: &[&str]) -> (bool, bool) {
    (
        arguments.contains(&"--burst-disable-compilation"),
        arguments.contains(&"--burst-force-sync-compilation"),
    )
}

impl Domain<'_, '_> {
    pub(super) fn portable_burst_options(
        &mut self,
        image: &str,
        token: u32,
        rva: u32,
    ) -> Result<Option<Compiled>> {
        if self.metadata.version() != 29
            || self.types.arch != il2cpp_code::Architecture::Amd64
            || image.trim_end_matches(".dll") != "Unity.Burst"
            || self
                .metadata
                .static_method_token(
                    "Unity.Burst.dll",
                    "Unity.Burst",
                    "BurstCompilerOptions",
                    ".cctor",
                )
                .ok()
                != Some(token)
        {
            return Ok(None);
        }
        let owner =
            self.metadata
                .named_type("Unity.Burst.dll", "Unity.Burst", "BurstCompilerOptions")?;
        let plan = verify(&self.types, owner, rva)?;
        // The portable CLR lacks the Windows native Burst compiler. Reuse
        // the intentionally selected v27 guest command-line policy. The
        // original constructor only turns matching options on, never
        // clears unrelated fields or reads host-private argv.
        let (disable, sync) = portable_flags(crate::burst_delegate::PORTABLE_BURST_ARGUMENTS);
        let mut il = Vec::new();
        for (enabled, field) in [(disable, plan.disable), (sync, plan.sync)] {
            if enabled {
                let field = self.statics.field(&mut self.vm, &field, 1, false)?;
                il.extend([0x17, 0x80]); // ldc.i4.1; stsfld
                il.extend(field.to_le_bytes());
            }
        }
        il.push(0x2a);
        let method = self
            .vm
            .shared_runtime()
            .lock()?
            .define_scalar_il(0, false, 1, il)?;
        Ok(Some(Compiled {
            method,
            signature: StaticSignature {
                parameters: Vec::new(),
                result: Primitive::Void,
            },
        }))
    }
}

#[cfg(test)]
#[test]
fn v29_burst_option_matching_preserves_case_and_independent_switches() {
    let disable = "--burst-disable-compilation";
    let sync = "--burst-force-sync-compilation";
    for (arguments, expected) in [
        (&[][..], (false, false)),
        (&["game.exe"][..], (false, false)),
        (&[disable][..], (true, false)),
        (&[sync][..], (false, true)),
        (&[disable, sync][..], (true, true)),
        (&[sync, disable][..], (true, true)),
        (&["--burst-disable-compilatioN"][..], (false, false)),
        (&["game.exe", disable, disable][..], (true, false)),
    ] {
        assert_eq!(portable_flags(arguments), expected);
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT"]
fn installed_v29_burst_options_constructor_uses_original_field_identities() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let image = std::fs::read(dir.join("GameAssembly.dll"))?;
    let mut bytes =
        std::fs::read(dir.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let directory = crate::metadata::player_directory::read(&mut bytes, &image)?
        .context("installed v29 directory")?;
    let metadata = directory.metadata(&bytes)?;
    let mut domain = Domain::new(&metadata, &image)?;
    let owner = metadata.named_type("Unity.Burst.dll", "Unity.Burst", "BurstCompilerOptions")?;
    let plan = verify(&domain.types, owner, 0x2e21cf0)?;
    assert_eq!(plan.disable.token, 0x04000019);
    assert_eq!(plan.sync.token, 0x0400001a);
    let force_disable = domain
        .statics
        .field(&mut domain.vm, &plan.disable, 1, false)?;
    let force_sync = domain.statics.field(&mut domain.vm, &plan.sync, 1, false)?;
    let read = |domain: &mut Domain, field: u32| -> Result<i32> {
        let mut il = vec![0x7e];
        il.extend(field.to_le_bytes());
        il.push(0x2a);
        let probe = domain
            .vm
            .shared_runtime()
            .lock()?
            .define_scalar_il(0, true, 1, il)?;
        Ok(domain
            .vm
            .invoke(probe, &[])?
            .context("lost option probe")?
            .as_i32()?)
    };
    assert_eq!(read(&mut domain, force_disable)?, 0);
    assert_eq!(read(&mut domain, force_sync)?, 0);
    let entry = domain
        .resolve_token("Unity.Burst.dll", 0x06000028)?
        .method
        .clone();
    domain.vm.invoke(entry.clone(), &[])?;
    assert_eq!(read(&mut domain, force_disable)?, 1);
    assert_eq!(read(&mut domain, force_sync)?, 0);
    // The original only sets matching switches. It never clears the other.
    let mut il = vec![0x17, 0x80];
    il.extend(force_sync.to_le_bytes());
    il.push(0x2a);
    let probe = domain
        .vm
        .shared_runtime()
        .lock()?
        .define_scalar_il(0, false, 1, il)?;
    domain.vm.invoke(probe, &[])?;
    domain.vm.invoke(entry, &[])?;
    assert_eq!(read(&mut domain, force_sync)?, 1);
    Ok(())
}
