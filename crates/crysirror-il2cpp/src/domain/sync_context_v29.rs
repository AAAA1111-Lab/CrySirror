// SPDX-License-Identifier: MPL-2.0
//! Exact main-thread, no-flow boot path; does not service Post, Send or
//! ExecuteTasks and does not substitute the CLR's ambient context.
use super::*;
use std::sync::Arc;

const CORE: &str = "UnityEngine.CoreModule.dll";
const CALLER: &str = "UniTask";
const INIT: u32 = 0x2dc9df0;
const CALL: u32 = INIT + 0x2b;
const GET_CURRENT: u32 = 0x271ca10;

pub(super) struct OriginalBootSync {
    thread: u64,
    id: i32,
    owner: u32,
    getter: Option<MethodHandle>,
    queue_ctor: Option<MethodHandle>,
    runner_ctor: Option<MethodHandle>,
    thread_getter: Option<MethodHandle>,
    data_path_getter: Option<(MethodHandle, u32)>,
    loop_install: Option<MethodHandle>,
}

fn current(rt: &crate::clr::Runtime, thread: u64, id: i32) -> crate::clr::Result<i32> {
    if rt.managed_thread_id() != thread || !rt.has_unset_ambient_contexts() {
        return Err(crate::clr::Error::Unsupported(
            "original v29 Unity synchronization context outside main-thread no-flow bootstrap"
                .into(),
        ));
    }
    Ok(id)
}

impl Domain<'_, '_> {
    pub(super) fn initialize_original_boot_sync(&mut self) -> Result<()> {
        ensure!(
            self.original_playerloop.is_some() && self.original_sync.is_none(),
            "unadmitted or duplicate v29 Unity main-thread bootstrap"
        );
        // PlayerLoop admission already requires the exact original UnityPlayer
        // AND GameAssembly digest. Verify the distinct registered edges here.
        let pe = &self.types.pe;
        let bound = |image, token, expected| -> Result<()> {
            let table = il2cpp_code::module_table(pe, self.types.arch, image)?;
            ensure!(
                il2cpp_code::method_body(pe, table, image, token)?.0 == expected,
                "v29 bootstrap context: wrong {image} {token:#010x}"
            );
            Ok(())
        };
        bound(CORE, 0x06000d16, 0x31c4100)?;
        bound("mscorlib.dll", 0x06001303, GET_CURRENT)?;
        bound(CALLER, 0x06000024, INIT)?;
        let code = crate::burst_delegate::executable;
        ensure!(
            code(pe, CALL - 2, 7)? == [0x33, 0xc9, 0xe8, 0xf0, 0x2b, 0x95, 0xff]
                && code(pe, 0x31c4173, 6)? == [0x8b, 0xb8, 0xb8, 0, 0, 0]
                && code(pe, 0x31c41a9, 5)? == [0xe9, 0x72, 0x87, 0x55, 0xff],
            "different Unity sync initializer/caller bytes"
        );
        let owner = self
            .metadata
            .named_type(CORE, "UnityEngine", "UnitySynchronizationContext")?;
        let method = self.link_initializer(owner, &mut Vec::new())?.method;
        let constructor =
            self.objects
                .original_v29_sync_context_ctor(&self.vm, &self.types, method.assembly)?;
        let shared = self.vm.shared_runtime();
        let mut rt = shared.lock()?;
        ensure!(
            rt.has_unset_ambient_contexts(),
            "v29 boot context expected fresh main thread"
        );
        let thread = rt.managed_thread_id();
        let id = constructor.construct(&mut rt)?;
        self.original_sync = Some(OriginalBootSync {
            thread,
            id,
            owner,
            getter: None,
            queue_ctor: None,
            runner_ctor: None,
            thread_getter: None,
            data_path_getter: None,
            loop_install: None,
        });
        Ok(())
    }

    pub(super) fn link_original_boot_queue_ctor(
        &mut self,
        callers: &[(String, u32)],
        site: u32,
        target: u64,
        owner: u32,
    ) -> Result<Option<MethodHandle>> {
        if self.original_sync.is_none()
            || target != self.types.pe.image_base() + 0x2def900
            || !callers.last().is_some_and(|(image, token)| {
                image == CALLER
                    && matches!(
                        (site, *token),
                        (0x2dcb50f, 0x0600002b) | (0x2dca445, 0x06000026)
                    )
            })
        {
            return Ok(None);
        }
        let detail = self.metadata.named_type(
            CALLER,
            "Cysharp.Threading.Tasks.Internal",
            "ContinuationQueue",
        )?;
        ensure!(owner == detail, "wrong original UniTask queue receiver");
        if let Some(m) = self
            .original_sync
            .as_ref()
            .and_then(|v| v.queue_ctor.as_ref())
        {
            return Ok(Some(m.clone()));
        }
        let (image, token) = self.callee_token(target)?;
        let method = self
            .metadata
            .owner_methods(owner)?
            .filter_map(|i| self.types.method_definition(i as u32).ok())
            .find(|m| m.token == token)
            .context("original queue constructor registration")?;
        ensure!(
            image == "UniTask.dll"
                && token == 0x0600048a
                && method.name == ".ctor"
                && method.flags & (0x10 | 0x40 | 0x400) == 0
                && method.class_arity == 0
                && method.method_arity == 0
                && method.parameters.len() == 1
                && self
                    .types
                    .win64_v29_scalar_enum_argument(method.parameters[0])?
                    == Some(Primitive::I32)
                && self.types.class_definition(method.parameters[0])?
                    == self.metadata.named_type(
                        CALLER,
                        "Cysharp.Threading.Tasks",
                        "PlayerLoopTiming"
                    )?
                && self.types.primitive(method.return_type)? == Primitive::Void,
            "original UniTask ContinuationQueue constructor ABI changed"
        );
        let pe = &self.types.pe;
        let code = crate::burst_delegate::executable(pe, 0x2def900, 0x11c)?;
        let digest = code.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        ensure!(
            digest == 0xd4136936c0f05c2a,
            "changed original UniTask queue ctor instructions"
        );
        let layout = self.types.class_layout(owner)?;
        ensure!(
            layout.instance_size == 56
                && layout.fields.len() == 7
                && layout.fields[0].name == "timing"
                && layout.fields[1].name == "gate"
                && layout.fields[1].width == Some(4)
                && self.types.class_definition(layout.fields[1].type_index)?
                    == self
                        .metadata
                        .named_type("mscorlib", "System.Threading", "SpinLock")?,
            "unexpected original queue layout"
        );
        let (_, element) = self
            .metadata
            .by_value_type_index("mscorlib", "System", "Action")?;
        let vector = crate::UsageIdentity::VectorClass { element };
        ensure!(
            crate::RuntimeMetadata::describe(&self.types, 0x419e958)? == vector
                && self.types.class_identity(layout.fields[4].type_index)? == vector
                && self.types.class_identity(layout.fields[6].type_index)? == vector,
            "original queue arrays are not Action[]"
        );
        let metadata = self.vm.link_metadata(&self.types, 0x419e958)?.method;
        let array = self.objects.link_vector(
            &mut self.vm,
            &self.types,
            element,
            crate::managed_objects::VectorOp::New,
        )?;
        let active =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x20, false, true)?;
        let waiting =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x30, false, true)?;
        let gate = self
            .objects
            .scalar_field(&mut self.vm, &self.types, owner, 0x14, 4, true)?;
        let timing = self
            .objects
            .scalar_field(&mut self.vm, &self.types, owner, 0x10, 4, true)?;
        let ctor = self.vm.shared_runtime().lock()?.define_scalar_callback(
            2,
            false,
            Arc::new(move |rt, args| {
                let receiver = args[0].as_i32()?;
                let timing_arg = args[1].as_i32()?;
                // Verified native allocation-order/failure-order: metadata then
                // three stack-local fences, gate, active, waiting, timing. The
                // portable ref writes use the traced heap, not raw PE GC cards.
                rt.invoke_preserving_exception(metadata.clone(), &[])?;
                for _ in 0..3 {
                    std::sync::atomic::fence(std::sync::atomic::Ordering::SeqCst);
                }
                rt.invoke_preserving_exception(
                    gate.clone(),
                    &[Value::I32(receiver), Value::I32(i32::MIN)],
                )?;
                for field in [&active, &waiting] {
                    let result = rt
                        .invoke_preserving_exception(array.clone(), &[Value::I32(16)])?
                        .ok_or_else(|| {
                            crate::clr::Error::Host("missing UniTask Action array".into())
                        })?;
                    rt.invoke_preserving_exception(field.clone(), &[Value::I32(receiver), result])?;
                }
                rt.invoke_preserving_exception(
                    timing.clone(),
                    &[Value::I32(receiver), Value::I32(timing_arg)],
                )?;
                Ok(None)
            }),
        )?;
        self.original_sync
            .as_mut()
            .context("lost activated boot thread")?
            .queue_ctor = Some(ctor.clone());
        Ok(Some(ctor))
    }

    pub(super) fn link_original_boot_runner_ctor(
        &mut self,
        callers: &mut Vec<(String, u32)>,
        site: u32,
        target: u64,
        owner: u32,
    ) -> Result<Option<MethodHandle>> {
        if self.original_sync.is_none()
            || target != self.types.pe.image_base() + 0x2df0630
            || !callers.last().is_some_and(|(im, t)| {
                im == CALLER
                    && matches!(
                        (site, *t),
                        (0x2dcb5a9, 0x0600002b) | (0x2dca520, 0x06000026)
                    )
            })
        {
            return Ok(None);
        }
        ensure!(
            self.metadata.named_type(
                CALLER,
                "Cysharp.Threading.Tasks.Internal",
                "PlayerLoopRunner"
            )? == owner,
            "wrong original UniTask runner receiver"
        );
        if let Some(ctor) = self
            .original_sync
            .as_ref()
            .and_then(|s| s.runner_ctor.as_ref())
        {
            return Ok(Some(ctor.clone()));
        }
        let (image, token) = self.callee_token(target)?;
        let ctor = self
            .metadata
            .owner_methods(owner)?
            .filter_map(|i| self.types.method_definition(i as u32).ok())
            .find(|m| m.token == token)
            .context("missing original PlayerLoopRunner ctor")?;
        ensure!(
            image == "UniTask.dll"
                && token == 0x0600049b
                && ctor.name == ".ctor"
                && ctor.parameters.len() == 1
                && ctor.flags & (0x10 | 0x40 | 0x400) == 0
                && ctor.class_arity == 0
                && ctor.method_arity == 0
                && self
                    .types
                    .win64_v29_scalar_enum_argument(ctor.parameters[0])?
                    == Some(Primitive::I32)
                && self.types.class_definition(ctor.parameters[0])?
                    == self.metadata.named_type(
                        CALLER,
                        "Cysharp.Threading.Tasks",
                        "PlayerLoopTiming"
                    )?
                && self.types.primitive(ctor.return_type)? == Primitive::Void,
            "original UniTask runner constructor ABI changed"
        );
        let bytes = crate::burst_delegate::executable(&self.types.pe, 0x2df0630, 0x3f7)?;
        let digest = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        ensure!(
            digest == 0x4f81cce1f7b87164,
            "original UniTask runner constructor bytes changed"
        );
        let metadata_actions = [
            0x4190268, 0x419e988, 0x419e980, 0x419e978, 0x4196c38, 0x419e998, 0x419e990,
        ]
        .into_iter()
        .map(|slot| {
            self.vm
                .link_metadata(&self.types, slot)
                .map(|step| step.method)
        })
        .collect::<Result<Vec<_>>>()?;
        // The binary initializes both distinct synchronization objects before
        // the item array and then constructs the exact fresh wait queue.
        let object = self.metadata.named_type("mscorlib", "System", "Object")?;
        let object_guard = self.link_initializer(object, callers)?.method;
        let lock = self
            .objects
            .allocator(&mut self.vm, &self.types, object, object_guard)?;
        let crate::UsageIdentity::VectorClass { element } =
            crate::RuntimeMetadata::describe(&self.types, 0x419e988)?
        else {
            anyhow::bail!("missing runner item vector")
        };
        let array = self.objects.link_vector(
            &mut self.vm,
            &self.types,
            element,
            crate::managed_objects::VectorOp::New,
        )?;
        let wait = self.objects.original_v29_runner_wait_queue(
            &mut self.vm,
            &self.types,
            element,
            array.clone(),
        )?;
        let put_lock_a =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x18, false, true)?;
        let put_lock_b =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x20, false, true)?;
        let put_action =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x28, false, true)?;
        let put_items =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x38, false, true)?;
        let put_wait =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, owner, 0x40, false, true)?;
        let put_timing =
            self.objects
                .scalar_field(&mut self.vm, &self.types, owner, 0x10, 4, true)?;
        let crate::UsageIdentity::Class { type_def: closure } =
            crate::RuntimeMetadata::describe(&self.types, 0x419e990)?
        else {
            anyhow::bail!("missing runner cache class");
        };
        let closure_layout = self.types.class_layout(closure)?;
        ensure!(
            closure_layout.static_field_at(0)?.name == "<>9"
                && closure_layout.static_field_at(8)?.name == "<>9__9_0"
        );
        let closure_guard = self.link_initializer(closure, callers)?.method;
        let get_closure =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, closure, 0, true, false)?;
        let get_cache =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, closure, 8, true, false)?;
        let put_cache =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, closure, 8, true, true)?;
        let identity = crate::RuntimeMetadata::describe(&self.types, 0x4190268)?;
        let alloc_action = self
            .objects
            .allocator_for(&mut self.vm, &self.types, identity, None)?;
        let bind_action = self
            .objects
            .v29_unitask_runner_exception_action(&mut self.vm, &self.types)?;
        let ctor = self.vm.shared_runtime().lock()?.define_scalar_callback(
            2,
            false,
            Arc::new(move |rt, args| {
                use crate::clr::Runtime;
                let receiver = args[0].as_i32()?;
                let timing = args[1].as_i32()?;
                let invoke = |rt: &mut Runtime, m: &MethodHandle, a: &[Value]| {
                    rt.invoke_preserving_exception(m.clone(), a)
                };
                let result = |rt: &mut Runtime,
                              m: &MethodHandle,
                              a: &[Value]|
                 -> crate::clr::Result<Value> {
                    invoke(rt, m, a)?.ok_or_else(|| {
                        crate::clr::Error::Host("missing original runner constructor value".into())
                    })
                };
                for step in &metadata_actions {
                    invoke(rt, step, &[])?;
                }
                for field in [&put_lock_a, &put_lock_b] {
                    let value = result(rt, &lock, &[])?;
                    invoke(rt, field, &[Value::I32(receiver), value])?;
                }
                let items = result(rt, &array, &[Value::I32(16)])?;
                invoke(rt, &put_items, &[Value::I32(receiver), items])?;
                let queue = result(rt, &wait, &[])?;
                invoke(rt, &put_wait, &[Value::I32(receiver), queue])?;
                invoke(rt, &closure_guard, &[])?;
                let mut handler = result(rt, &get_cache, &[])?;
                if handler.as_i32()? == 0 {
                    let closure = result(rt, &get_closure, &[])?;
                    handler = result(rt, &alloc_action, &[])?;
                    invoke(rt, &bind_action, &[handler.clone(), closure])?;
                    invoke(rt, &put_cache, &[handler.clone()])?;
                }
                invoke(rt, &put_action, &[Value::I32(receiver), handler])?;
                invoke(rt, &put_timing, &[Value::I32(receiver), Value::I32(timing)])?;
                Ok(None)
            }),
        )?;
        self.original_sync
            .as_mut()
            .context("lost v29 original boot thread")?
            .runner_ctor = Some(ctor.clone());
        Ok(Some(ctor))
    }

    pub(super) fn link_original_boot_thread_id(
        &mut self,
        callers: &[(String, u32)],
        site: u32,
    ) -> Result<Option<(MethodHandle, usize)>> {
        const START: u32 = 0x2dc9ea9;
        const LENGTH: usize = 0x5e;
        if site != START
            || !callers
                .last()
                .is_some_and(|(im, t)| im == CALLER && *t == 0x06000024)
        {
            return Ok(None);
        }
        let Some(sync) = self.original_sync.as_mut() else {
            return Ok(None);
        };
        if let Some(handle) = &sync.thread_getter {
            return Ok(Some((handle.clone(), LENGTH)));
        }
        let pe = &self.types.pe;
        let token = self.metadata.static_method_token(
            "mscorlib",
            "System.Threading",
            "Thread",
            "get_CurrentThread",
        )?;
        let table = il2cpp_code::module_table(pe, self.types.arch, "mscorlib")?;
        let (entry, _) = il2cpp_code::method_body(pe, table, "mscorlib", token)?;
        let bytes = crate::burst_delegate::executable(pe, START, LENGTH)?;
        let digest = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        ensure!(
            digest == 0xb82d58e6f6e2254c && entry == 0x271f720,
            "unverified original v29 main-thread read"
        );
        let (thread, id) = (sync.thread, sync.id);
        let m = self.vm.shared_runtime().lock()?.define_scalar_callback(
            0,
            true,
            Arc::new(move |rt, _| {
                // The admitted engine bootstrap already initialized the real
                // current main thread. Original getters do not allocate an
                // InternalThread on this subsequent path, and use only its ID.
                current(rt, thread, id)?;
                let signed = i32::try_from(rt.managed_thread_id()).map_err(|_| {
                    crate::clr::Error::Host("v29 thread ID is outside Int32".into())
                })?;
                Ok(Some(Value::I32(signed)))
            }),
        )?;
        sync.thread_getter = Some(m.clone());
        Ok(Some((m, LENGTH)))
    }

    pub(super) fn link_original_boot_data_path(
        &mut self,
        callers: &[(String, u32)],
        site: u32,
    ) -> Result<Option<(MethodHandle, u32, usize)>> {
        if site != 0x2dc9f18
            || !callers
                .last()
                .is_some_and(|(im, t)| im == CALLER && *t == 0x06000024)
        {
            return Ok(None);
        }
        let Some(sync) = &mut self.original_sync else {
            return Ok(None);
        };
        const LENGTH: usize = 0x2a;
        if let Some((getter, ty)) = &sync.data_path_getter {
            return Ok(Some((getter.clone(), *ty, LENGTH)));
        }
        let Some(path) = self.original_data_path.clone() else {
            return Ok(None);
        };
        let pe = &self.types.pe;
        let bytes = crate::burst_delegate::executable(pe, site, LENGTH)?;
        let digest = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        let name = b"UnityEngine.Application::get_dataPath()\0";
        ensure!(
            digest == 0x332aa85ade61a3de && pe.rva_slice(0x35c8250, name.len())? == name,
            "unverified original v29 dataPath lookup"
        );
        let (getter, ty) =
            self.objects
                .original_v29_data_path_string(&mut self.vm, &self.types, path)?;
        sync.data_path_getter = Some((getter.clone(), ty));
        Ok(Some((getter, ty, LENGTH)))
    }

    pub(super) fn link_original_unitask_full_loop(
        &mut self,
        callers: &[(String, u32)],
        site: u32,
    ) -> Result<Option<(MethodHandle, usize)>> {
        use crate::{
            RuntimeMetadata, UsageIdentity,
            burst_delegate::{executable, helper_target},
            managed_objects::{
                VectorOp,
                playerloop_v29::{UniTaskInsert, UniTaskInstall},
            },
        };
        const LENGTH: usize = 0x90;
        if site != 0x2dc9ff9
            || !callers
                .last()
                .is_some_and(|(im, t)| im == CALLER && *t == 0x06000024)
        {
            return Ok(None);
        }
        let Some(sync) = self.original_sync.as_ref() else {
            return Ok(None);
        };
        if let Some(h) = &sync.loop_install {
            return Ok(Some((h.clone(), LENGTH)));
        }
        let (_, bridge) = self.live_playerloop.clone().context(
            "UniTask original boot requires the live current-loop backend established by LitMotion",
        )?;
        let pe = &self.types.pe;
        let base = pe.image_base();
        let bytes = executable(pe, site, LENGTH)?;
        let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        let core_loop = il2cpp_code::module_table(pe, self.types.arch, CORE)?;
        let uni = il2cpp_code::module_table(pe, self.types.arch, CALLER)?;
        ensure!(
            hash == 0xb0dafb14a86e5582
                && pe
                    .rva_slice(0x35e0a90, 62)?
                    .starts_with(b"UnityEngine.LowLevel.PlayerLoop::GetCurrentPlayerLoopInternal")
                && il2cpp_code::method_body(pe, core_loop, CORE, 0x06001055)?.0 == 0x31e07a0
                && il2cpp_code::method_body(pe, uni, CALLER, 0x06000027)?.0 == 0x2dca6c0
                && il2cpp_code::method_body(pe, uni, CALLER, 0x06000026)?.0 == 0x2dca1f0,
            "unverified original UniTask Current/hidden sret/full-mask call edge"
        );
        let declared = |slot: u32, image: &str| -> Result<(u32, u32)> {
            let UsageIdentity::Type { type_index } = RuntimeMetadata::describe(&self.types, slot)?
            else {
                anyhow::bail!("missing original UniTask loop type");
            };
            let (def, flags) = crate::types::type_row(pe, self.types.table, type_index)?;
            let def = u32::try_from(def)?;
            let (actual, _, _, _) = self.metadata.layout_owner(def)?;
            ensure!(
                actual == image
                    && self.metadata.definition_byval(def)? == type_index
                    && matches!(flags >> 16, 0x12 | 0x8011),
                "unverified original UniTask loop name lane"
            );
            Ok((def, type_index))
        };
        let mut inserts = Vec::new();
        // Verified exact Native Initialize call arguments, 36 mask/GC
        // cases preserve phase/flag/start-vs-end/type ordering.
        let rows = [
            (0x4140380, 0x419fe10, 0x419ffe8),
            (0x4140380, 0x41a0020, 0x419ffc0),
            (0x4140370, 0x419fdc8, 0x419ff88),
            (0x4140370, 0x41a0038, 0x419ffe0),
            (0x4140378, 0x419fdb8, 0x419ff80),
            (0x4140378, 0x41a0030, 0x419ffd0),
            (0x4140300, 0x419fde8, 0x419fd88),
            (0x4140300, 0x419fd68, 0x419fff8),
            (0x4140338, 0x419fe38, 0x419fdd0),
            (0x4140338, 0x419fdb0, 0x41a0040),
            (0x41402f8, 0x419fdf0, 0x419fd90),
            (0x41402f8, 0x419fd70, 0x41a0000),
            (0x41402f0, 0x419fe00, 0x419fda8),
            (0x41402f0, 0x419fd80, 0x41a0010),
            (0x4140308, 0x419fe48, 0x419fdd8),
            (0x4140308, 0x419fd60, 0x419fff0),
        ];
        for (i, (p, y, r)) in rows.into_iter().enumerate() {
            let begin = 0x2dcaa86 + u32::try_from(i)? * 0x68;
            // The first phase's metadata load goes through a class guard;
            // subsequent calls use the same fixed direct-call spacing.
            ensure!(helper_target(pe, 0x2dcaaf7 + u32::try_from(i)? * 0x68, &[0xe8])? == 0x2dca1f0);
            let code = executable(pe, begin, 0x71)?;
            ensure!(
                code.windows(4)
                    .any(|w| w == [0x41, 0xb9, (1u32 << i) as u8, ((1u32 << i) >> 8) as u8]),
                "wrong original UniTask timing mask"
            );
            let (phase_def, phase) = declared(p, CORE)?;
            let phase_name = self.metadata.layout_owner(phase_def)?.2;
            let (yd, yielder) = declared(y, "UniTask.dll")?;
            let (rd, runner) = declared(r, "UniTask.dll")?;
            let order = if i % 2 == 0 { "" } else { "Last" };
            ensure!(
                self.metadata.layout_owner(yd)?.2
                    == format!("UniTaskLoopRunner{order}Yield{phase_name}")
                    && self.metadata.layout_owner(rd)?.2
                        == format!("UniTaskLoopRunner{order}{phase_name}"),
                "original UniTask marker identity changed at phase {i}"
            );
            inserts.push(UniTaskInsert {
                phase,
                timing: u8::try_from(i)?,
                first: i % 2 == 0,
                yielder,
                runner,
            });
        }
        let matches_name = |slot: u32, expected: &str| -> Result<Vec<u32>> {
            let UsageIdentity::StringLiteral { index } =
                RuntimeMetadata::describe(&self.types, slot)?
            else {
                anyhow::bail!("missing original UniTask sync anchor predicate literal");
            };
            let name = self.metadata.string_literal(index)?;
            ensure!(
                name == expected,
                "original UniTask sync anchor name changed"
            );
            let matches = self.metadata.by_value_indices_for_simple_name(name)?;
            ensure!(
                !matches.is_empty(),
                "original UniTask sync anchor type absent"
            );
            Ok(matches)
        };
        ensure!(
            helper_target(pe, 0x2dcb810, &[0x48, 0x8b, 0x15])? == 0x419fbe8
                && helper_target(pe, 0x2dcb8a0, &[0x48, 0x8b, 0x15])? == 0x419fc20
                && helper_target(pe, 0x2dcb79c, &[0x48, 0x8b, 0x1d])? == 0x419ff30
                && executable(pe, 0x2dc9d67, 3)? == [0x8d, 0x50, 0x01],
            "wrong original UniTask synchronization predicates/insertion index"
        );
        let sync_primary = matches_name(0x419fbe8, "ScriptRunDelayedTasks")?;
        let sync_fallback = matches_name(0x419fc20, "UniTaskLoopRunnerUpdate")?;
        let sync_phase = declared(0x4140338, CORE)?.1;
        let (sync_owner, sync_name) = declared(0x419ff30, "UniTask.dll")?;
        ensure!(self.metadata.layout_owner(sync_owner)?.2 == "UniTaskSynchronizationContext");
        let UsageIdentity::Method {
            method_def,
            class_arguments,
            method_arguments,
            ..
        } = RuntimeMetadata::describe(&self.types, 0x4156c28)?
        else {
            anyhow::bail!(
                "missing original UniTask Enumerable.ToArray<PlayerLoopSystem> MethodInfo"
            );
        };
        let to_array = self.metadata.runtime_method(method_def)?;
        let (_, row) =
            self.metadata
                .by_value_type_index(CORE, "UnityEngine.LowLevel", "PlayerLoopSystem")?;
        ensure!(
            to_array.class == "Enumerable"
                && to_array.namespace == "System.Linq"
                && to_array.name == "ToArray"
                && to_array.token == 0x0600008b
                && class_arguments.is_empty()
                && method_arguments == [row],
            "wrong original UniTask child copy MethodSpec"
        );
        let mut all_slots = Vec::new();
        for i in 0..45 {
            let a = 0x2dca6e1 + i * 12;
            ensure!(helper_target(pe, a + 7, &[0xe8])? == 0x338ee0);
            all_slots.push(helper_target(pe, a, &[0x48, 0x8d, 0x0d])?);
        }
        // The two allocation call bodies and all three UpdateFunction leaves
        // maintain their separate registered MethodInfos.
        for slot in [0x41a00b0, 0x41a00d8, 0x419fee8] {
            all_slots.push(slot);
        }
        let actions = all_slots
            .into_iter()
            .map(|slot| {
                self.vm
                    .link_metadata(&self.types, slot)
                    .map(|r| r.method)
                    .with_context(|| format!("original UniTask Initialize metadata slot {slot:#x}"))
            })
            .collect::<Result<Vec<_>>>()?;
        let mut callers = callers.to_vec();
        callers.push((CALLER.into(), 0x06000026));
        let helper =
            self.metadata
                .named_type(CALLER, "Cysharp.Threading.Tasks", "PlayerLoopHelper")?;
        let (_, qe) = self.metadata.by_value_type_index(
            CALLER,
            "Cysharp.Threading.Tasks.Internal",
            "ContinuationQueue",
        )?;
        let (_, re) = self.metadata.by_value_type_index(
            CALLER,
            "Cysharp.Threading.Tasks.Internal",
            "PlayerLoopRunner",
        )?;
        let qi = self.types.class_definition(qe)?;
        let ri = self.types.class_definition(re)?;
        ensure!(
            RuntimeMetadata::describe(&self.types, 0x419ffb0)?
                == (UsageIdentity::VectorClass { element: qe })
                && RuntimeMetadata::describe(&self.types, 0x419ff98)?
                    == (UsageIdentity::VectorClass { element: re }),
            "original UniTask timing arrays changed"
        );
        let qguard = self.link_initializer(qi, &mut callers)?.method;
        let rguard = self.link_initializer(ri, &mut callers)?.method;
        let update = match RuntimeMetadata::describe(&self.types, 0x41402d0)? {
            UsageIdentity::Class { type_def } => type_def,
            _ => anyhow::bail!("missing original UpdateFunction allocation"),
        };
        let uguard = self.link_initializer(update, &mut callers)?.method;
        let qctor = self
            .link_original_boot_queue_ctor(&callers, 0x2dca445, base + 0x2def900, qi)?
            .context("missing original timed ContinuationQueue")?;
        let rctor = self
            .link_original_boot_runner_ctor(&mut callers, 0x2dca520, base + 0x2df0630, ri)?
            .context("missing original timed PlayerLoopRunner")?;
        let plan = UniTaskInstall {
            inserts,
            sync_phase,
            sync_name,
            sync_primary,
            sync_fallback,
            metadata: actions,
            new_arrays: [
                self.objects
                    .link_vector(&mut self.vm, &self.types, qe, VectorOp::New)?,
                self.objects
                    .link_vector(&mut self.vm, &self.types, re, VectorOp::New)?,
            ],
            publish_arrays: [
                self.objects
                    .link_ref_field(&mut self.vm, &self.types, helper, 0x28, true, true)?,
                self.objects
                    .link_ref_field(&mut self.vm, &self.types, helper, 0x30, true, true)?,
            ],
            allocate_queues: [
                self.objects
                    .allocator(&mut self.vm, &self.types, qi, qguard)?,
                self.objects
                    .allocator(&mut self.vm, &self.types, ri, rguard)?,
            ],
            construct_queues: [qctor, rctor],
            store_vectors: [
                self.objects
                    .link_vector(&mut self.vm, &self.types, qe, VectorOp::Store)?,
                self.objects
                    .link_vector(&mut self.vm, &self.types, re, VectorOp::Store)?,
            ],
            allocate_delegate: self
                .objects
                .allocator(&mut self.vm, &self.types, update, uguard)?,
            construct_delegates: [
                self.objects.link_v29_loop_update_ctor(
                    &mut self.vm,
                    &self.types,
                    base + 0x48a710,
                    update,
                    qi,
                    0x41a00b0,
                )?,
                self.objects.link_v29_loop_update_ctor(
                    &mut self.vm,
                    &self.types,
                    base + 0x48a710,
                    update,
                    ri,
                    0x41a00d8,
                )?,
                self.objects.link_v29_loop_update_ctor(
                    &mut self.vm,
                    &self.types,
                    base + 0x48a710,
                    update,
                    sync_owner,
                    0x419fee8,
                )?,
            ],
        };
        let m = self.vm.shared_runtime().lock()?.define_scalar_callback(
            0,
            false,
            Arc::new(move |rt, _| {
                bridge.install_unitask(rt, &plan)?;
                Ok(None)
            }),
        )?;
        self.original_sync
            .as_mut()
            .context("lost UniTask startup state")?
            .loop_install = Some(m.clone());
        Ok(Some((m, LENGTH)))
    }

    pub(super) fn link_original_boot_current_sync(
        &mut self,
        callers: &[(String, u32)],
        site: u32,
        target: u64,
    ) -> Result<Option<(MethodHandle, u32)>> {
        if site != CALL
            || target != self.types.pe.image_base() + u64::from(GET_CURRENT)
            || !callers
                .last()
                .is_some_and(|(image, token)| image == CALLER && *token == 0x06000024)
        {
            return Ok(None);
        }
        let Some(sync) = &mut self.original_sync else {
            return Ok(None);
        };
        if let Some(method) = &sync.getter {
            return Ok(Some((method.clone(), sync.owner)));
        }
        let (thread, id) = (sync.thread, sync.id);
        let method = self.vm.shared_runtime().lock()?.define_scalar_callback(
            0,
            true,
            Arc::new(move |rt, _| Ok(Some(Value::I32(current(rt, thread, id)?)))),
        )?;
        sync.getter = Some(method.clone());
        Ok(Some((method, sync.owner)))
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_main_thread_current_returns_same_typed_sync_context() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let metadata =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut module = LoadedModule::load(metadata, std::fs::read(root.join("GameAssembly.dll"))?)?;
    assert!(module.initialize_original_v29_boot_thread().is_err());
    module.bind_original_player_loop_v29(&std::fs::read(root.join("UnityPlayer.dll"))?)?;
    module.initialize_original_v29_boot_thread()?;
    assert!(module.initialize_original_v29_boot_thread().is_err());
    module.0.with_dependent_mut(|_, d| {
        let target = d.types.pe.image_base() + u64::from(GET_CURRENT);
        let callers = [(CALLER.to_owned(), 0x06000024)];
        assert!(
            d.link_original_boot_current_sync(&callers, CALL + 1, target)?
                .is_none()
        );
        assert!(
            d.link_original_boot_current_sync(&[], CALL, target)?
                .is_none()
        );
        let (getter, owner) = d
            .link_original_boot_current_sync(&callers, CALL, target)?
            .context("missing context getter")?;
        let sync = d
            .original_sync
            .as_ref()
            .context("missing published context")?;
        assert_eq!(owner, sync.owner);
        let id = sync.id;
        let shared = d.vm.shared_runtime();
        {
            let mut rt = shared.lock()?;
            assert!(current(&rt, sync.thread + 1, id).is_err());
            rt.collect_garbage()?;
        }
        for _ in 0..2 {
            assert_eq!(
                d.vm.invoke(getter.clone(), &[])?
                    .context("missing context result")?
                    .as_i32()?,
                id
            );
        }
        Ok(())
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_original_unitask_prefix_publishes_sync_field() -> Result<()> {
    use crate::burst_delegate::executable;
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let metadata =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut module = LoadedModule::load(metadata, std::fs::read(root.join("GameAssembly.dll"))?)?;
    module.bind_original_player_loop_v29(&std::fs::read(root.join("UnityPlayer.dll"))?)?;
    assert!(module.bind_original_v29_data_directory("../wrong").is_err());
    module.bind_original_v29_data_directory("SamabakeScramble_Data")?;
    module.initialize_original_v29_boot_thread()?;
    module.0.with_dependent_mut(|_, d| {
        let helper =
            d.metadata
                .named_type(CALLER, "Cysharp.Threading.Tasks", "PlayerLoopHelper")?;
        let field = d.types.class_layout(helper)?.static_field_at(0x20)?.token;
        let boot = d.original_sync.as_ref().context("no typed context")?.id;
        // Original prologue, initialization, context call, static store and
        // both card paths and the original Thread ID/dataPath field stores.
        // Stop before UniTask walks and replaces the full recursive loop.
        let mut bytes = executable(&d.types.pe, INIT, 0x2dc9fcb - INIT as usize)?.to_vec();
        bytes.extend_from_slice(executable(&d.types.pe, 0x2dca089, 17)?);
        let signature = StaticSignature {
            parameters: Vec::new(),
            result: Primitive::Void,
        };
        let mut callers = vec![(CALLER.to_owned(), 0x06000024)];
        let lift = native_image::lift_with_classes(
            d.types.arch,
            &bytes,
            d.types.pe.image_base(),
            INIT,
            &signature,
            &mut MethodResolver {
                domain: d,
                callers: &mut callers,
            },
        )?;
        let method =
            d.vm.install(&signature, lift, |r, w| module_byte(&d.types.pe, r, w))?;
        assert_eq!(d.objects.static_reference(helper, field)?, None);
        assert!(d.vm.invoke(method.clone(), &[])?.is_none());
        assert_eq!(d.objects.static_reference(helper, field)?, Some(boot));
        let layout = d.types.class_layout(helper)?;
        let thread_field = layout.static_field_at(0x10)?.token;
        let path_field = layout.static_field_at(0x18)?.token;
        let path = d
            .objects
            .static_reference(helper, path_field)?
            .context("no original dataPath publication")?;
        let path_value = d.objects.original_v29_test_string(path)?;
        assert_eq!(
            d.vm.shared_runtime().lock()?.get_string(path_value)?,
            "C:/game/SamabakeScramble_Data"
        );
        for slot in [
            0x41a00b0, 0x41a00d8, 0x419fee8, 0x419ff10, 0x419ff00, 0x41a00e8, 0x41a00d0, 0x419ff30,
            0x419fbe8, 0x419fc20,
        ] {
            match crate::RuntimeMetadata::describe(&d.types, slot)? {
                crate::UsageIdentity::Method { method_def, .. } => {
                    let method = d.types.method_definition(method_def)?;
                    let table = il2cpp_code::module_table(&d.types.pe, d.types.arch, method.image)?;
                    let (entry, _) =
                        il2cpp_code::method_body(&d.types.pe, table, method.image, method.token)?;
                    eprintln!(
                        "Original UniTask slot {slot:#x}: {}!{}.{}::{} token {:#x} RVA {entry:#x}",
                        method.image, method.namespace, method.class, method.name, method.token
                    );
                }
                crate::UsageIdentity::Type { type_index } => {
                    let (def, _) = crate::types::type_row(&d.types.pe, d.types.table, type_index)?;
                    let names = d.metadata.layout_owner(u32::try_from(def)?)?;
                    eprintln!(
                        "Original UniTask slot {slot:#x}: {}!{}.{} byval {type_index}",
                        names.0, names.1, names.2
                    );
                }
                crate::UsageIdentity::StringLiteral { index } => {
                    eprintln!(
                        "Original UniTask slot {slot:#x}: literal {index}: {:?}",
                        d.metadata.string_literal(index)?
                    );
                }
                _ => {}
            }
        }
        let thread = i32::try_from(d.vm.shared_runtime().lock()?.managed_thread_id())?;
        assert_eq!(
            d.statics.scalar_value(&d.vm, helper, thread_field)?,
            Some(thread)
        );
        let queue = d
            .objects
            .static_reference(helper, layout.static_field_at(0)?.token)?
            .context("missing queue marker")?;
        let runner = d
            .objects
            .static_reference(helper, layout.static_field_at(8)?.token)?
            .context("missing runner marker")?;
        let shared = d.vm.shared_runtime();
        {
            use crate::managed_objects::FieldValue;
            let mut rt = shared.lock()?;
            rt.collect_garbage()?;
            let marker = d.objects.inspect(&rt, queue)?;
            assert_eq!(
                marker.type_def,
                d.metadata.named_type(
                    CALLER,
                    "Cysharp.Threading.Tasks.Internal",
                    "ContinuationQueue"
                )?
            );
            let instance = d.objects.inspect(&rt, runner)?;
            assert_eq!(
                instance.type_def,
                d.metadata.named_type(
                    CALLER,
                    "Cysharp.Threading.Tasks.Internal",
                    "PlayerLoopRunner"
                )?
            );
            let field = |offset| {
                instance
                    .fields
                    .iter()
                    .find(|f| f.offset == offset)
                    .map(|f| &f.value)
            };
            let Some(FieldValue::Reference(Some(lock_a))) = field(0x18) else {
                anyhow::bail!("missing runner lock A")
            };
            let Some(FieldValue::Reference(Some(lock_b))) = field(0x20) else {
                anyhow::bail!("missing runner lock B")
            };
            assert_ne!(lock_a, lock_b);
            for at in [0x28, 0x38, 0x40] {
                assert!(matches!(field(at), Some(FieldValue::Reference(Some(_)))));
            }
            let Some(FieldValue::Reference(Some(items))) = field(0x38) else {
                anyhow::bail!("missing runner IPlayerLoopItem[]")
            };
            let item = d
                .metadata
                .by_value_type_index(CALLER, "Cysharp.Threading.Tasks", "IPlayerLoopItem")?
                .1;
            assert_eq!(d.objects.vector(*items)?, (item, 16));
        }
        assert!(d.vm.invoke(method, &[])?.is_none());
        assert_eq!(d.objects.static_reference(helper, field)?, Some(boot));
        let fresh = d
            .objects
            .static_reference(helper, path_field)?
            .context("no subsequent original dataPath publication")?;
        assert_ne!(fresh, path);
        let fresh_value = d.objects.original_v29_test_string(fresh)?;
        assert_eq!(
            d.vm.shared_runtime().lock()?.get_string(fresh_value)?,
            "C:/game/SamabakeScramble_Data"
        );
        Ok(())
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_original_unitask_continuation_queue_matches_ctor() -> Result<()> {
    use crate::managed_objects::FieldValue;
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let metadata =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut module = LoadedModule::load(metadata, std::fs::read(root.join("GameAssembly.dll"))?)?;
    module.bind_original_player_loop_v29(&std::fs::read(root.join("UnityPlayer.dll"))?)?;
    module.initialize_original_v29_boot_thread()?;
    module.0.with_dependent_mut(|_, d| {
        let owner = d.metadata.named_type(
            CALLER,
            "Cysharp.Threading.Tasks.Internal",
            "ContinuationQueue",
        )?;
        let initializer = d.link_initializer(owner, &mut Vec::new())?.method;
        let alloc = d
            .objects
            .allocator(&mut d.vm, &d.types, owner, initializer)?;
        let callers = [(CALLER.to_owned(), 0x0600002b)];
        let target = d.types.pe.image_base() + 0x2def900;
        assert!(
            d.link_original_boot_queue_ctor(&callers, 0x2dcb510, target, owner)?
                .is_none()
        );
        assert!(
            d.link_original_boot_queue_ctor(&[], 0x2dcb50f, target, owner)?
                .is_none()
        );
        let ctor = d
            .link_original_boot_queue_ctor(&callers, 0x2dcb50f, target, owner)?
            .context("unbound queue ctor")?;
        assert!(
            d.vm.invoke(ctor.clone(), &[Value::I32(0), Value::I32(0)])
                .is_err()
        );
        let (_, action) = d
            .metadata
            .by_value_type_index("mscorlib", "System", "Action")?;
        let shared = d.vm.shared_runtime();
        let mut arrays = std::collections::HashSet::new();
        for n in [-128i32, 0, 1, 15, 127] {
            let obj =
                d.vm.invoke(alloc.clone(), &[])?
                    .context("no queue object")?
                    .as_i32()?;
            d.vm.invoke(ctor.clone(), &[Value::I32(obj), Value::I32(n)])?;
            let mut rt = shared.lock()?;
            rt.collect_garbage()?;
            let snapshot = d.objects.inspect(&rt, obj)?;
            assert_eq!(snapshot.type_def, owner);
            for (offset, field) in [
                (0x10, FieldValue::Scalar(n.to_le_bytes().to_vec())),
                (0x14, FieldValue::Scalar(i32::MIN.to_le_bytes().to_vec())),
                (0x18, FieldValue::Scalar(vec![0])),
                (0x1c, FieldValue::Scalar(vec![0; 4])),
                (0x28, FieldValue::Scalar(vec![0; 4])),
            ] {
                assert_eq!(
                    &snapshot
                        .fields
                        .iter()
                        .find(|f| f.offset == offset)
                        .context("no scalar field")?
                        .value,
                    &field
                );
            }
            for offset in [0x20, 0x30] {
                let FieldValue::Reference(Some(array)) = snapshot
                    .fields
                    .iter()
                    .find(|f| f.offset == offset)
                    .context("no array field")?
                    .value
                else {
                    anyhow::bail!("missing queue Action array");
                };
                assert!(arrays.insert(array));
                assert_eq!(d.objects.vector(array)?, (action, 16));
                let crate::clr::heap::ObjectData::Array { elements, .. } = rt.heap.get(array)?
                else {
                    anyhow::bail!("not a traced CLR Action array");
                };
                for i in 0..16 {
                    assert!(matches!(elements.get(i), Some(Value::Null)));
                }
            }
        }
        Ok(())
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_original_unitask_init_installs_its_actual_live_loop() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let meta =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let mut module = LoadedModule::load(meta, std::fs::read(root.join("GameAssembly.dll"))?)?;
    module.bind_original_player_loop_v29(&std::fs::read(root.join("UnityPlayer.dll"))?)?;
    module.bind_original_v29_data_directory("SamabakeScramble_Data")?;
    module.initialize_original_v29_boot_thread()?;
    module.initialize("LitMotion", "LitMotion", "PlayerLoopHelper", "Init")?;
    let before = module.0.with_dependent_mut(|_, d| -> Result<Vec<Value>> {
        let shared = d.vm.shared_runtime();
        let mut rt = shared.lock()?;
        d.live_playerloop
            .as_ref()
            .context("missing live PlayerLoop")?
            .1
            .flat_current_for_test(&mut rt)
    })?;
    module.initialize(
        CALLER,
        "Cysharp.Threading.Tasks",
        "PlayerLoopHelper",
        "Init",
    )?;
    let verify = |d: &mut super::Domain<'_, '_>| -> Result<([i32; 2], Vec<Value>)> {
        let helper =
            d.metadata
                .named_type(CALLER, "Cysharp.Threading.Tasks", "PlayerLoopHelper")?;
        let mut arrays = [0; 2];
        for (i, offset) in [0x28, 0x30].into_iter().enumerate() {
            let field = d.types.class_layout(helper)?.static_field_at(offset)?.token;
            arrays[i] = d
                .objects
                .static_reference(helper, field)?
                .context("missing static vector")?;
        }
        let shared = d.vm.shared_runtime();
        let mut rt = shared.lock()?;
        rt.collect_garbage()?;
        let receivers = |name| -> Result<Vec<i32>> {
            let (_, element) =
                d.metadata
                    .by_value_type_index(CALLER, "Cysharp.Threading.Tasks.Internal", name)?;
            let mut vectors = d.objects.vector_elements(&rt, element, 16)?;
            assert_eq!(vectors.len(), 1);
            Ok(vectors.pop().unwrap())
        };
        let queues = receivers("ContinuationQueue")?;
        let runners = receivers("PlayerLoopRunner")?;
        let candidates = d
            .metadata
            .by_value_indices_for_simple_name("ScriptRunDelayedTasks")?;
        assert_eq!(candidates.len(), 1);
        let primary = candidates[0];
        let (_, sync) = d.metadata.by_value_type_index(
            CALLER,
            "Cysharp.Threading.Tasks",
            "UniTaskSynchronizationContext",
        )?;
        let bridge = &d
            .live_playerloop
            .as_ref()
            .context("missing live PlayerLoop")?
            .1;
        bridge.verify_unitask_for_test(&mut rt, &before, &queues, &runners, primary, sync)?;
        Ok((arrays, bridge.flat_current_for_test(&mut rt)?))
    };
    let after = module.0.with_dependent_mut(|_, d| verify(d))?;
    // The original runners!=null guard is a distinct control.
    module.initialize(
        CALLER,
        "Cysharp.Threading.Tasks",
        "PlayerLoopHelper",
        "Init",
    )?;
    assert_eq!(module.0.with_dependent_mut(|_, d| verify(d))?, after);
    Ok(())
}
