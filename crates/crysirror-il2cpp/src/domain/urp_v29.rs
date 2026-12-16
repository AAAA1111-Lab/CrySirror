// SPDX-License-Identifier: MPL-2.0
//! Installed Win64 URP boot evidence, separate from the actual cold player.
use super::*;

#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_urp_xr_cctor_prefix_publishes_display_list_and_msaa() -> Result<()> {
    use crate::burst_delegate::executable;
    use crate::managed_objects::FieldValue;
    const IMAGE: &str = "Unity.RenderPipelines.Universal.Runtime";
    const START: u32 = 0x2ffa7c0;
    const AFTER_MSAA: u32 = 0x2ffa8be;
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let metadata =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut module = LoadedModule::load(metadata, std::fs::read(root.join("GameAssembly.dll"))?)?;
    module.bind_original_player_loop_v29(&std::fs::read(root.join("UnityPlayer.dll"))?)?;
    module.0.with_dependent_mut(|_, d| -> Result<()> {
        let xr = d
            .metadata
            .named_type(IMAGE, "UnityEngine.Rendering.Universal", "XRSystem")?;
        let (_, item) = d.metadata.by_value_type_index(
            "UnityEngine.XRModule",
            "UnityEngine.XR",
            "XRDisplaySubsystem",
        )?;
        let layout = d.types.class_layout(xr)?;
        assert_eq!(layout.static_field_at(0)?.name, "displayList");
        assert_eq!(layout.static_field_at(8)?.name, "msaaLevel");
        assert_eq!(
            layout.static_field_at(16)?.name,
            "_XRMirrorProfilingSampler"
        );
        let displays = layout.static_field_at(0)?.token;
        let samples = layout.static_field_at(8)?.token;
        let pending_profiler = layout.static_field_at(16)?.token;
        let table = il2cpp_code::module_table(&d.types.pe, d.types.arch, IMAGE)?;
        assert_eq!(
            il2cpp_code::method_body(&d.types.pe, table, IMAGE, 0x0600082f)?.0,
            START
        );
        // The actual cctor prefix allocates List<XRDisplaySubsystem>, calls its
        // shared closed ctor, executes the card path and publishes MSAA=1.
        // It stops before the independent ProfilingSampler allocation.
        let mut bytes = executable(&d.types.pe, START, (AFTER_MSAA - START) as usize)?.to_vec();
        bytes.extend_from_slice(executable(&d.types.pe, 0x2ffa959, 11)?);
        let signature = StaticSignature {
            parameters: vec![],
            result: Primitive::Void,
        };
        let mut callers = vec![(IMAGE.into(), 0x0600082f)];
        let lift = native_image::lift_with_classes(
            d.types.arch,
            &bytes,
            d.types.pe.image_base(),
            START,
            &signature,
            &mut MethodResolver {
                domain: d,
                callers: &mut callers,
            },
        )?;
        let method =
            d.vm.install(&signature, lift, |r, w| module_byte(&d.types.pe, r, w))?;
        assert_eq!(d.objects.static_reference(xr, displays)?, None);
        d.vm.invoke(method, &[])?;
        let live = d
            .objects
            .static_reference(xr, displays)?
            .context("XR display list unpublished")?;
        let shared = d.vm.shared_runtime();
        let mut rt = shared.lock()?;
        rt.collect_garbage()?;
        let list = d.objects.inspect(&rt, live)?;
        let FieldValue::Reference(Some(backing)) = list
            .fields
            .iter()
            .find(|f| f.offset == 16)
            .context("missing XR List backing field")?
            .value
        else {
            anyhow::bail!("XR List backing missing")
        };
        assert_eq!(d.objects.vector(backing)?, (item, 0));
        drop(rt);
        assert_eq!(d.statics.scalar_value(&d.vm, xr, samples)?, Some(1));
        assert_eq!(d.objects.static_reference(xr, pending_profiler)?, None);
        Ok(())
    })
}

#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_original_sampler_sentinels_and_recorder_lifetime_boundary() -> Result<()> {
    const CORE: &str = "UnityEngine.CoreModule.dll";
    const NS: &str = "UnityEngine.Profiling";
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let metadata =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut player = LoadedModule::load(metadata, std::fs::read(root.join("GameAssembly.dll"))?)?;
    player.bind_original_player_loop_v29(&std::fs::read(root.join("UnityPlayer.dll"))?)?;
    player.0.with_dependent_mut(|_, d| -> Result<()> {
        use crate::managed_objects::FieldValue;
        for (name, expect) in [
            ("Sampler", &[(16, 8)][..]),
            ("CustomSampler", &[(16, 8)][..]),
        ] {
            let owner = d.metadata.named_type(CORE, NS, name)?;
            let layout = d.types.class_layout(owner)?;
            let invalid = layout
                .fields
                .iter()
                .find(|f| f.name == format!("s_Invalid{name}"))
                .context("no original invalid profiler sentinel field")?
                .token;
            let init = d.link_initializer(owner, &mut Vec::new())?;
            assert!(d.objects.static_reference(owner, invalid)?.is_none());
            d.vm.invoke(init.method.clone(), &[])
                .with_context(|| format!("original {name} guard"))?;
            let id = d
                .objects
                .static_reference(owner, invalid)?
                .context("no static sentinel allocated")?;
            d.vm.invoke(init.method, &[])?;
            assert_eq!(d.objects.static_reference(owner, invalid)?, Some(id));
            let shared = d.vm.shared_runtime();
            let mut rt = shared.lock()?;
            rt.collect_garbage()?;
            let info = d.objects.inspect(&rt, id)?;
            assert_eq!(info.type_def, owner);
            for &(at, width) in expect {
                assert_eq!(
                    info.fields
                        .iter()
                        .find(|f| f.offset == at)
                        .with_context(|| format!("missing {name} offset {at}"))?
                        .value,
                    FieldValue::Scalar(vec![0; width])
                );
            }
        }
        // Unlike the two sentinel wrappers, a Recorder owns two native
        // profiler resources. Keep the allocation rejected until IL2CPP
        // has an owner/finalizer path for each handle.
        let recorder = d.metadata.named_type(CORE, NS, "Recorder")?;
        let (flags, features) = d.metadata.object_flags(recorder)?;
        assert_eq!(flags, 0x00100101);
        assert_ne!(features & 4, 0);
        let finalizer = d.metadata.runtime_method(64298)?;
        assert_eq!(
            (finalizer.owner, finalizer.name, finalizer.token),
            (recorder, "Finalize", 0x06000efa)
        );
        let table = il2cpp_code::module_table(&d.types.pe, d.types.arch, CORE)?;
        let (rva, _) = il2cpp_code::method_body(&d.types.pe, table, CORE, finalizer.token)?;
        assert_eq!(rva, 0x31d74e0);
        for (call, field) in [(0x31d7507, 0x10), (0x31d7517, 0x18)] {
            assert_eq!(
                crate::burst_delegate::executable(&d.types.pe, call - 6, 6)?,
                [0x48, 0x83, 0xc1, field, 0x33, 0xd2]
            );
            assert_eq!(
                crate::burst_delegate::helper_target(&d.types.pe, call, &[0xe8])?,
                0x3166140
            );
        }
        match d.link_initializer(recorder, &mut Vec::new()) {
            Err(e)
                if format!("{e:#}").contains(
                    "object needs interface, explicit, value-type, finalizer, or interop semantics",
                ) =>
            {
                ()
            }
            Err(e) => anyhow::bail!("unexpected profiled Recorder cutoff: {e:#}"),
            Ok(_) => {
                anyhow::bail!("Recorder unexpectedly admitted without verified handle lifecycle")
            }
        }
        Ok(())
    })
}
