// SPDX-License-Identifier: MPL-2.0
use crate::LoadedModule;
use anyhow::{Context, Result};
use std::{fs, path::PathBuf};

fn player() -> Result<LoadedModule> {
    let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
    LoadedModule::load(
        fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?,
        fs::read(root.join("GameAssembly.dll"))?,
    )
}

#[test]
#[ignore = "requires ROOM_GIRL_ROOT"]
fn installed_static_boolean_setter_and_getter_are_domain_local() -> Result<()> {
    let mut first = player()?;
    let mut second = player()?;
    // TriangleNet.Behavior has no .cctor. Both methods address the same
    // Boolean FieldDef 0x04005472 at static offset zero.
    let get = |module: &mut LoadedModule| {
        module.invoke_static(
            "Assembly-CSharp",
            "TriangleNet",
            "Behavior",
            "get_NoExact",
            &[],
        )
    };
    let set = |module: &mut LoadedModule, value| {
        module.invoke_static(
            "Assembly-CSharp",
            "TriangleNet",
            "Behavior",
            "set_NoExact",
            &[value],
        )
    };

    assert_eq!(get(&mut first)?, Some(0));
    assert_eq!(set(&mut first, 1)?, None);
    assert_eq!(get(&mut first)?, Some(1));
    assert_eq!(get(&mut second)?, Some(0));
    assert_eq!(set(&mut second, 1)?, None);
    assert_eq!(set(&mut first, 0)?, None);
    assert_eq!(get(&mut first)?, Some(0));
    assert_eq!(get(&mut second)?, Some(1));
    Ok(())
}

#[test]
#[ignore = "requires ROOM_GIRL_ROOT"]
fn installed_constructor_initializes_both_backlog_limits_on_first_access() -> Result<()> {
    let mut first = player()?;
    let mut second = player()?;
    // ADV.BackLog..cctor stores Int32 100 and 2 at native static offsets
    // 0 and 4 (GameAssembly.dll RVAs 0xbbd47e and 0xbbd492).
    let get = |module: &mut LoadedModule, method| {
        module.invoke_static("Assembly-CSharp", "ADV", "BackLog", method, &[])
    };
    assert_eq!(get(&mut first, "get_LOG_MAX")?, Some(100));
    assert_eq!(get(&mut first, "get_LOG_PAGE_NUM")?, Some(2));
    assert_eq!(get(&mut second, "get_LOG_PAGE_NUM")?, Some(2));
    assert_eq!(get(&mut second, "get_LOG_MAX")?, Some(100));
    Ok(())
}

#[test]
#[ignore = "requires ROOM_GIRL_ROOT"]
fn installed_object_new_allocates_distinct_zeroed_resolvers() -> Result<()> {
    use crate::managed_objects::FieldValue;
    use crysirror_resource::pe::PeData;

    let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
    let mut image = fs::read(root.join("GameAssembly.dll"))?;
    let metadata = fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    // Keep StaticCompositeResolver..cctor's original metadata guard, class
    // load, and its call to Object::New. End the fixture before the original
    // constructor starts assigning empty arrays to the new object's fields.
    let call = 0x0134_5da9;
    let pe = PeData::parse_with_file_limit(&image, crate::code::PLAYER_IMAGE_LIMIT)?;
    let file_offset = |rva, len| -> Result<usize> {
        let section = pe
            .sections()
            .iter()
            .find(|s| crate::code::within_section(s, rva, len))
            .context("test RVA outside the game image")?;
        Ok((section.file_offset + rva - section.rva) as usize)
    };
    let at = file_offset(call, 11)?;
    let setup = file_offset(0x00d3_0a28, 11)?;
    let after_guard = file_offset(0x00d3_0a94, 5)?;
    assert_eq!(
        &image[at..at + 7],
        &[0xe8, 0xa2, 0xec, 0x03, 0xff, 0x80, 0x3d]
    );
    image[at + 5..at + 11].copy_from_slice(&[0x48, 0x83, 0xc4, 0x20, 0x5b, 0xc3]);
    // The second shortened method keeps RG.Setup.Initialize's installed usage
    // guard and the actual StaticCompositeResolver class-init check. Jump
    // directly to that check from the end of the method's metadata prologue.
    assert_eq!(&image[setup..setup + 3], &[0x48, 0x8b, 0x0d]);
    // xor eax,eax; test eax,eax; je original guard; otherwise return.
    image[setup..setup + 11].copy_from_slice(&[
        0x31, 0xc0, 0x85, 0xc0, 0x74, 0x3e, 0x48, 0x83, 0xc4, 0x28, 0xc3,
    ]);
    assert_eq!(&image[after_guard..after_guard + 3], &[0x48, 0x8b, 0x80]);
    image[after_guard..after_guard + 5].copy_from_slice(&[0x48, 0x83, 0xc4, 0x28, 0xc3]);

    let mut module = LoadedModule::load(metadata, image)?;
    let resolver = 6148;
    let run_guard = |module: &mut LoadedModule| {
        module.invoke_static("Assembly-CSharp", "RG", "Setup", "Initialize", &[])
    };
    assert!(module.managed_instances(resolver)?.is_empty());
    assert_eq!(run_guard(&mut module)?, None);
    let initial = module.managed_instances(resolver)?;
    assert_eq!(initial.len(), 1);
    assert_eq!(run_guard(&mut module)?, None);
    assert_eq!(module.managed_instances(resolver)?, initial);
    assert_eq!(
        module.invoke_static(
            "MessagePack",
            "MessagePack.Resolvers",
            "StaticCompositeResolver",
            ".cctor",
            &[]
        )?,
        None
    );
    let handles = module.managed_instances(resolver)?;
    assert_eq!(handles.len(), 2);
    assert_ne!(handles[0], handles[1]);
    assert!(handles.contains(&initial[0]));
    for handle in handles {
        let instance = module.inspect_managed_instance(handle)?;
        assert_eq!(instance.type_def, resolver);
        assert_eq!(instance.fields.len(), 3);
        let field = |token, offset| {
            instance
                .fields
                .iter()
                .find(|f| f.owner == resolver && f.token == token && f.offset == offset)
                .map(|f| &f.value)
        };
        assert_eq!(field(0x0400_018e, 16), Some(&FieldValue::Scalar(vec![0])));
        assert_eq!(field(0x0400_018f, 24), Some(&FieldValue::Reference(None)));
        assert_eq!(field(0x0400_0190, 32), Some(&FieldValue::Reference(None)));
    }
    Ok(())
}

#[test]
#[ignore = "requires ROOM_GIRL_ROOT; executes the original MessagePack constructor"]
fn installed_static_composite_resolver_publishes_typed_empty_arrays() -> Result<()> {
    use crate::managed_objects::FieldValue;

    let mut game = player()?;
    let owner = 6148; // MessagePack.dll, MessagePack.Resolvers.StaticCompositeResolver
    let instance = 0x0400_018d;
    assert_eq!(game.static_reference(owner, instance)?, None);
    let inspect = |game: &mut LoadedModule| -> Result<_> {
        assert_eq!(
            game.invoke_static(
                "MessagePack",
                "MessagePack.Resolvers",
                "StaticCompositeResolver",
                ".cctor",
                &[]
            )?,
            None
        );
        let handle = game
            .static_reference(owner, instance)?
            .context("Instance was not published")?;
        let snapshot = game.inspect_managed_instance(handle)?;
        assert_eq!(snapshot.type_def, owner);
        let field = |token| {
            snapshot
                .fields
                .iter()
                .find(|f| (f.owner, f.token) == (owner, token))
                .map(|f| &f.value)
        };
        assert_eq!(field(0x0400_018e), Some(&FieldValue::Scalar(vec![0])));
        let Some(FieldValue::Reference(Some(formatters))) = field(0x0400_018f) else {
            anyhow::bail!("StaticCompositeResolver.formatters has no managed array")
        };
        let Some(FieldValue::Reference(Some(resolvers))) = field(0x0400_0190) else {
            anyhow::bail!("StaticCompositeResolver.resolvers has no managed array")
        };
        // The original MethodSpecs for Array.Empty<T>() are different. The
        // expected Il2CppType indices are from the installation's TypeDefs.
        assert_eq!(game.vector(*formatters)?, (29643, 0)); // IMessagePackFormatter[]
        assert_eq!(game.vector(*resolvers)?, (29522, 0)); // IFormatterResolver[]
        assert_ne!(formatters, resolvers);
        Ok((handle, *formatters, *resolvers))
    };
    let (first, formatters, resolvers) = inspect(&mut game)?;
    let (next, again_formatters, again_resolvers) = inspect(&mut game)?;
    assert_ne!(first, next);
    assert_eq!(formatters, again_formatters);
    assert_eq!(resolvers, again_resolvers);
    Ok(())
}

#[test]
#[ignore = "requires ROOM_GIRL_ROOT; executes the original generated resolver constructor"]
fn installed_generated_resolver_publishes_its_concrete_instance() -> Result<()> {
    let mut game = player()?;
    let owner = 13004; // The resolver generated into Assembly-CSharp.dll.
    let field = 0x0400_3fe5; // static readonly MessagePack.IFormatterResolver Instance
    assert_eq!(game.static_reference(owner, field)?, None);
    game.invoke_static(
        "Assembly-CSharp",
        "MessagePack.Resolvers",
        "GeneratedResolver",
        ".cctor",
        &[],
    )?;
    let handle = game
        .static_reference(owner, field)?
        .context("GeneratedResolver.Instance was not published")?;
    let instance = game.inspect_managed_instance(handle)?;
    assert_eq!(instance.type_def, owner);
    assert!(instance.fields.is_empty());
    Ok(())
}
