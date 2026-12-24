// SPDX-License-Identifier: MPL-2.0
//! Calls which Unity 6 players declare around memory labels, UI Toolkit
//! start-up, style storage and renamed scene data accessors.
use super::generated_wrappers::shared;
use super::*;
use crate::native::math::{boolean, put};
use crate::native::host;
use std::sync::atomic::{AtomicU32, Ordering};

const INSTANCE: bool = false;
const STATIC: bool = true;

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !e.since(6000, 0) {
        return;
    }
    labels(vm, e);
    style_data(vm, e);
    sprites(vm, e);
    misc(vm, e);
}

/// Memory labels only name an allocation for the profiler. Every label is
/// the persistent one, so memory taken with it is released normally.
fn labels(vm: &mut Runtime, e: &Shared) {
    const PERSISTENT: isize = 4;
    for owner in ["Unity.Collections.MemoryLabelBindings", "Unity.Profiling.LowLevel.Unsafe.ProfilerUnsafeUtility"] {
        on(vm, e, owner, &["GetOrCreateMemLabel"], 2, STATIC, |_, _, _| Ok(Some(Value::NativeInt(PERSISTENT))));
        on(vm, e, owner, &["GetOrCreateMemLabel__Unmanaged"], 4, STATIC, |_, _, _| Ok(Some(Value::NativeInt(PERSISTENT))));
        on(vm, e, owner, &["GetMemLabelRelatedMemorySize"], 1, STATIC, |_, _, _| Ok(Some(Value::I64(0))));
    }
}

/// Style groups live in native blocks `{ refcount, id, value }`. The player
/// hands a block out with one reference and an id no other block had.
fn style_data(vm: &mut Runtime, e: &Shared) {
    const OWNER: &str = "UnityEngine.UIElements.StyleDataAllocator";
    const HEADER: usize = 8;
    static NEXT: AtomicU32 = AtomicU32::new(1);
    // The kinds are numbered alphabetically; 6000.7 added two.
    const KINDS: [&str; 8] =
        ["AnimationData", "GridData", "InheritedData", "LayoutData", "RareData", "TransformData", "TransitionData", "VisualData"];
    fn size(e: &Engine, vm: &mut Runtime, kind: &Value) -> R<usize> {
        let mut present = Vec::with_capacity(KINDS.len());
        for name in KINDS {
            if let Some(ty) = e.managed_type_if_loaded(vm, &format!("UnityEngine.UIElements.{name}"))? {
                present.push(ty);
            }
        }
        let ty = usize::try_from(kind.as_i32()?).ok().and_then(|i| present.get(i)).ok_or_else(|| host("unknown UI Toolkit style data type"))?;
        vm.unmanaged_size(ty)?.ok_or_else(|| host("UI Toolkit style data holds references"))
    }
    on(vm, e, OWNER, &["Allocate"], 1, STATIC, |e, vm, a| {
        let mut block = vec![0u8; HEADER + size(e, vm, &a[0])?.next_multiple_of(HEADER)];
        block[..4].copy_from_slice(&1i32.to_ne_bytes());
        block[4..HEADER].copy_from_slice(&NEXT.fetch_add(1, Ordering::Relaxed).to_ne_bytes());
        Ok(Some(Value::NativeInt(collections::persistent_bytes(e, vm, &block)? as isize)))
    });
    on(vm, e, OWNER, &["Free"], 2, STATIC, |e, vm, a| {
        let address = a[0].as_native_int()? as usize;
        if address != 0 {
            collections::release_bytes(e, vm, address)?;
        }
        Ok(None)
    });
    on(vm, e, OWNER, &["SizeOf"], 1, STATIC, |e, vm, a| Ok(Some(Value::I32(size(e, vm, &a[0])? as i32))));
    on(vm, e, OWNER, &["BlockSizeOf"], 1, STATIC, |e, vm, a| {
        Ok(Some(Value::I32((HEADER + size(e, vm, &a[0])?.next_multiple_of(HEADER)) as i32)))
    });
    on(vm, e, OWNER, &["GetPoolBytesReserved", "GetPoolBytesUsed"], 1, STATIC, |_, _, _| Ok(Some(Value::I64(0))));
}

/// Physics shapes were renamed to outlines in 6000.x.
fn sprites(vm: &mut Runtime, e: &Shared) {
    const SPRITE: &str = "UnityEngine.Sprite";
    for (name, before, arity) in [
        ("GetPhysicsOutlineCount", "GetPhysicsShapeCount", 0),
        ("Internal_GetPhysicsOutlinePointCount", "Internal_GetPhysicsShapePointCount", 1),
    ] {
        if let Some(f) = shared(vm, e, SPRITE, before, arity, INSTANCE) {
            on(vm, e, SPRITE, &[name], arity, INSTANCE, move |_, vm, a| f(vm, a));
        }
    }
    if let Some(f) = shared(vm, e, SPRITE, "GetPhysicsShapeImpl", 3, STATIC) {
        on(vm, e, SPRITE, &["GetPhysicsOutlineImpl"], 2, INSTANCE, move |_, vm, a| f(vm, a));
    }
    if let Some(f) = shared(vm, e, SPRITE, "OverridePhysicsShapeCount", 2, STATIC) {
        on(vm, e, SPRITE, &["OverridePhysicsOutlineCount"], 1, INSTANCE, move |_, vm, a| f(vm, a));
    }
    if let Some(f) = shared(vm, e, SPRITE, "OverridePhysicsShape", 3, STATIC) {
        on(vm, e, SPRITE, &["OverridePhysicsOutline"], 2, INSTANCE, move |_, vm, a| f(vm, a));
    }
}

fn misc(vm: &mut Runtime, e: &Shared) {
    const SH: &str = "UnityEngine.Rendering.SphericalHarmonicsL2";
    if let Some(f) = shared(vm, e, SH, "AddAmbientLight_Injected", 2, STATIC) {
        on(vm, e, SH, &["Internal_AddAmbientLight"], 2, STATIC, move |_, vm, a| f(vm, a));
    }
    // Generated text is not kept between frames here.
    on(vm, e, "UnityEngine.TextCore.Text.TextGenerationInfo", &["DestroyAllTempAllocations"], 0, STATIC, |_, _, _| Ok(None));
    // Jobs have finished once scheduled work is waited for; a manual fence
    // has no work and is complete from the start.
    const JOB: &str = "Unity.Jobs.JobHandle";
    on(vm, e, JOB, &["CreateManualJobFence"], 0, STATIC, |e, vm, _| {
        let ty = e.managed_type(vm, "Unity.Jobs.JobHandle")?;
        Ok(Some(vm.default_value(&ty)?))
    });
    on(vm, e, JOB, &["CompleteManualJobFence"], 1, STATIC, |_, _, _| Ok(boolean(true)));
    const INFO: &str = "UnityEngine.SystemInfo";
    for name in [
        "CanStoreMemorylessTextures", "SupportsBackbufferDepthMemoryless", "SupportsBackbufferInMultipleRenderTargets",
        "SupportsDepthAttachmentAsInputAttachment", "SupportsMultiDrawIndirect", "SupportsMultiDrawIndirectCountBuffer",
        "SupportsSwapChainPreTransform",
    ] {
        on(vm, e, INFO, &[name], 0, STATIC, |_, _, _| Ok(boolean(false)));
    }
    on(vm, e, INFO, &["MaxDrawIndirectCount"], 0, STATIC, |_, _, _| Ok(Some(Value::I32(1))));
    const SCREEN: &str = "UnityEngine.Screen";
    if let Some(f) = shared(vm, e, SCREEN, "GetDisplayLayoutImpl", 1, STATIC) {
        on(vm, e, "UnityEngine.DisplayInfo", &["GetLayoutImpl"], 1, STATIC, move |_, vm, a| f(vm, a));
    }
    if let Some(f) = shared(vm, e, SCREEN, "get_resolutions", 0, STATIC) {
        on(vm, e, "UnityEngine.DisplayInfo", &["GetResolutionsImpl"], 1, STATIC, move |_, vm, _| f(vm, &[]));
    }
    on(vm, e, SCREEN, &["GetCurrentBackbufferMSAASamplesInternal"], 0, STATIC, |_, _, _| Ok(Some(Value::I32(1))));
    on(vm, e, "UnityEngineInternal.DisplayInternal", &["PrimaryDisplayIndex"], 0, STATIC, |_, _, _| Ok(Some(Value::I32(0))));
    // Transforms are written directly; nothing waits in a hierarchy queue.
    const ACCESS: &str = "UnityEngine.Jobs.UnsafeTransformAccess";
    on(vm, e, ACCESS, &["QueueTransformDispatch"], 1, STATIC, |_, _, _| Ok(None));
    on(vm, e, ACCESS, &["BatchQueueTransformDispatch"], 2, STATIC, |_, _, _| Ok(None));
    on(vm, e, ACCESS, &["GetHierarchyDependency_Injected"], 2, STATIC, |e, vm, a| {
        let ty = e.managed_type(vm, "Unity.Jobs.JobHandle")?;
        let v = vm.default_value(&ty)?;
        put(vm, &a[1], v)?;
        Ok(None)
    });
}
