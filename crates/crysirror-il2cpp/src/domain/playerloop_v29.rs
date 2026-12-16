// SPDX-License-Identifier: MPL-2.0
//! Original Win64 LitMotion v29 PlayerLoop boot call-site verification.
use super::*;
use crate::{RuntimeMetadata, UsageIdentity};
use anyhow::bail;

const ORIGINAL_GAME: [u8; 32] = [
    0xb6, 0xa1, 0xa2, 0xa3, 0xba, 0xb9, 0xd8, 0xd6, 0x27, 0xb9, 0x81, 0x2f, 0xeb, 0xbe, 0x25, 0x2e,
    0xaa, 0x15, 0xfb, 0x8f, 0x33, 0x81, 0x5e, 0x87, 0xaf, 0x04, 0xa5, 0x6f, 0x3d, 0xcd, 0x06, 0x68,
];

pub(super) const START: u32 = 0x22e22b3;
pub(super) const END: u32 = 0x22e2324;
const CORE: &str = "UnityEngine.CoreModule.dll";

pub(super) struct Insert {
    pub phase_index: u32,
    pub new_index: u32,
    pub method_slot: u32,
    pub cache_offset: u32,
}
pub(super) struct MotionPlan {
    pub delegate: u32,
    pub ctor: u64,
    pub closure: u32,
    pub inserts: Vec<Insert>,
}

fn registered_type(types: &RegisteredTypes, slot: u32) -> Result<(u32, u32)> {
    let UsageIdentity::Type { type_index } = RuntimeMetadata::describe(types, slot)? else {
        bail!("LitMotion descriptor slot {slot:#x} does not name a managed type");
    };
    let (def, flags) = crate::types::type_row(&types.pe, types.table, type_index)?;
    let def = u32::try_from(def)?;
    let index = types.metadata.definition_byval(def)?;
    ensure!(
        type_index == index && flags >> 16 == 0x8011,
        "invalid original PlayerLoop value type descriptor"
    );
    Ok((def, index))
}

pub(super) fn motion_plan(types: &RegisteredTypes) -> Result<Option<MotionPlan>> {
    if types.arch != il2cpp_code::Architecture::Amd64
        || types.metadata.version() != 29
        || types.pe.sha256() != ORIGINAL_GAME
    {
        return Ok(None);
    }
    let pe = &types.pe;
    let m = &types.metadata;
    let lit = il2cpp_code::module_table(pe, types.arch, "LitMotion.dll")?;
    let core = il2cpp_code::module_table(pe, types.arch, CORE)?;
    let code_at = |r: &str, t: u32| -> Result<u32> {
        Ok(il2cpp_code::method_body(pe, if r == CORE { core } else { lit }, r, t)?.0)
    };
    ensure!(
        code_at("LitMotion.dll", 0x0600020d)? == 0x22e1430
            && code_at("LitMotion.dll", 0x0600020e)? == 0x22e23b0
            && code_at(CORE, 0x06001055)? == 0x31e07a0
            && code_at(CORE, 0x06001053)? == 0x31e00f0,
        "original LitMotion Get/Convert/Insert/Set edges differ"
    );
    let d = match RuntimeMetadata::describe(types, 0x41402d0)? {
        UsageIdentity::Class { type_def } => type_def,
        _ => bail!("original UpdateFunction allocation must have a Class"),
    };
    let ctor = m
        .owner_methods(d)?
        .find_map(|i| {
            let def = types.method_definition(i as u32).ok()?;
            (def.name == ".ctor" && def.parameters.len() == 2 && def.image == CORE)
                .then_some(def.token)
        })
        .context("missing exact UpdateFunction constructor")?;
    let ctor = pe.image_base() + u64::from(code_at(CORE, ctor)?);
    ensure!(ctor == pe.image_base() + 0x48a710);
    let closure = match RuntimeMetadata::describe(types, 0x41403d0)? {
        UsageIdentity::Class { type_def } => type_def,
        _ => bail!("missing original delegate cache owner"),
    };
    let slots = [
        (0x4140380, 0x4140398, 0x4140310, 0x48),
        (0x4140370, 0x4140388, 0x4140298, 0x50),
        (0x4140378, 0x4140390, 0x41402a0, 0x58),
        (0x4140300, 0x41402d8, 0x41402a8, 0x60),
        (0x4140338, 0x41402e8, 0x41402b0, 0x68),
        (0x41402f8, 0x41403a8, 0x41402b8, 0x70),
        (0x41402f0, 0x41403a0, 0x41402c0, 0x78),
        (0x4140308, 0x41402e0, 0x41402c8, 0x80),
    ];
    let mut inserts = Vec::new();
    for (i, (phase, new, method_slot, cache_offset)) in slots.into_iter().enumerate() {
        let (phase, phase_index) = registered_type(types, phase)?;
        let (new, new_index) = registered_type(types, new)?;
        let (phase_image, phase_ns, phase_name, _) = m.layout_owner(phase)?;
        let (new_image, _, new_name, _) = m.layout_owner(new)?;
        ensure!(
            phase_image == CORE
                && phase_ns == "UnityEngine.PlayerLoop"
                && new_image == "LitMotion.dll"
        );
        let cache = types.class_layout(closure)?;
        ensure!(types.class_definition(cache.static_field_at(cache_offset)?.type_index)? == d);
        let UsageIdentity::Method {
            method_def,
            class_arguments,
            method_arguments,
        } = RuntimeMetadata::describe(types, method_slot)?
        else {
            bail!("invalid original UpdateFunction target slot");
        };
        let target = types.method_definition(method_def)?;
        ensure!(
            target.image == "LitMotion.dll"
                && target.owner == closure
                && target.parameters.is_empty()
                && target.flags & 0x10 == 0
                && types.primitive(target.return_type)? == Primitive::Void
                && class_arguments.is_empty()
                && method_arguments.is_empty(),
            "non-exact original Motion update callback"
        );
        #[cfg(test)]
        eprintln!(
            "original insert {i}: {phase_name} <- {new_name} via {} token {:x} cache {cache_offset:#x}",
            target.name, target.token
        );
        #[cfg(not(test))]
        let _ = (i, phase_name, new_name);
        inserts.push(Insert {
            phase_index,
            new_index,
            method_slot,
            cache_offset,
        });
    }
    Ok(Some(MotionPlan {
        delegate: d,
        ctor,
        closure,
        inserts,
    }))
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_litmotion_insertion_plan_uses_registered_descriptors() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let meta =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let native = std::fs::read(root.join("GameAssembly.dll"))?;
    let module = LoadedModule::load(meta, native)?;
    module.0.with_dependent(|_, d| {
        let plan = motion_plan(&d.types)?.context("original insertion plan")?;
        assert_eq!(plan.inserts.len(), 8);
        Ok(())
    })
}

impl Domain<'_, '_> {
    pub(super) fn link_original_playerloop_install(
        &mut self,
        site: u32,
        callers: &mut Vec<(String, u32)>,
    ) -> Result<Option<MethodHandle>> {
        if site != START
            || callers
                .last()
                .is_none_or(|(im, t)| im != "LitMotion" || *t != 0x0600020d)
        {
            return Ok(None);
        }
        // Conditional lowering can revisit the same native continuation from
        // different dataflow paths. Every copy must capture one live state.
        if let Some((hook, _)) = &self.live_playerloop {
            return Ok(Some(hook.clone()));
        }
        let Some(profile) = self.original_playerloop.clone() else {
            return Ok(None);
        };
        let Some(plan) = motion_plan(&self.types)? else {
            return Ok(None);
        };
        let ty = self
            .metadata
            .named_type("mscorlib", "System", "RuntimeType")?;
        let init = self.link_initializer(ty, callers)?.method;
        let named_type = self.metadata.named_type("mscorlib", "System", "Type")?;
        ensure!(
            RuntimeMetadata::describe(&self.types, 0x4199620)?
                == (UsageIdentity::Class {
                    type_def: named_type
                }),
            "original type conversion class changed"
        );
        let type_guard = self.link_initializer(named_type, callers)?.method;
        let bridge = self
            .objects
            .v29_player_loop(&mut self.vm, &self.types, &profile, init)?;
        let closure = plan.closure;
        let guard = self.link_initializer(closure, callers)?.method;
        let subject_type = self
            .types
            .class_layout(closure)?
            .static_field_at(0)?
            .type_index;
        ensure!(
            self.types.class_definition(subject_type)? == closure,
            "original LitMotion <>c.Singleton class changed"
        );
        let subject =
            self.objects
                .link_ref_field(&mut self.vm, &self.types, closure, 0, true, false)?;
        let init = self.link_initializer(plan.delegate, callers)?.method;
        let allocate = self
            .objects
            .allocator(&mut self.vm, &self.types, plan.delegate, init)?;
        let mut inserts = Vec::new();
        for insert in plan.inserts {
            let metadata = self
                .vm
                .link_metadata(&self.types, insert.method_slot)?
                .method;
            let ctor = self.objects.link_v29_loop_update_ctor(
                &mut self.vm,
                &self.types,
                plan.ctor,
                plan.delegate,
                closure,
                insert.method_slot,
            )?;
            let read_cache = self.objects.link_ref_field(
                &mut self.vm,
                &self.types,
                closure,
                insert.cache_offset,
                true,
                false,
            )?;
            let write_cache = self.objects.link_ref_field(
                &mut self.vm,
                &self.types,
                closure,
                insert.cache_offset,
                true,
                true,
            )?;
            inserts.push(crate::managed_objects::playerloop_v29::NativeInsert {
                phase_index: insert.phase_index,
                new_index: insert.new_index,
                metadata,
                ctor,
                read_cache,
                write_cache,
            });
        }
        // Domain owns Current/Set state even after the boot callback returns.
        let install = bridge.clone();
        let hook = self
            .vm
            .shared_runtime()
            .lock()?
            .define_scalar_runtime_action(move |rt| {
                install.install_litmotion(
                    rt,
                    guard.clone(),
                    type_guard.clone(),
                    subject.clone(),
                    allocate.clone(),
                    &inserts,
                )
            })?;
        self.live_playerloop = Some((hook.clone(), bridge));
        Ok(Some(hook))
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires SAMABAKE_ROOT and private v29 bringup flags"]
fn installed_v29_original_litmotion_boot_registers_real_playerloop_values() -> Result<()> {
    if !std::env::var_os("CRYSIRROR_V29_LITMOTION_BRINGUP").is_some_and(|v| v == "1")
        || !std::env::var_os("CRYSIRROR_V29_ACTION_MULTICAST_BRINGUP").is_some_and(|v| v == "1")
    {
        return Ok(());
    }
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let meta =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let code = std::fs::read(root.join("GameAssembly.dll"))?;
    let player = std::fs::read(root.join("UnityPlayer.dll"))?;
    let mut module = LoadedModule::load(meta, code)?;
    module.bind_original_player_loop_v29(&player)?;
    module.initialize("LitMotion", "LitMotion", "PlayerLoopHelper", "Init")?;
    module.0.with_dependent_mut(|_, d| {
        let (again, bridge) = d
            .live_playerloop
            .as_ref()
            .context("original PlayerLoop bridge not linked")?;
        let shared = d.vm.shared_runtime();
        let mut rt = shared.lock()?;
        bridge.verify_original_inserts(&mut rt)?;
        assert!(rt.invoke(again.clone(), &[])?.is_none());
        bridge.verify_original_inserts(&mut rt)?;
        let helper = d
            .metadata
            .named_type("LitMotion", "LitMotion", "PlayerLoopHelper")?;
        for i in 0..8 {
            assert!(
                d.objects
                    .static_reference(helper, 0x040000c9 + i)?
                    .is_some(),
                "missing added Action event #{i}"
            );
        }
        Ok(())
    })
}

// All eight cache miss diamonds merge through the same immutable native
// continuation pattern. Compile them as runtime checked operations so that
// successive joins do not multiply the outer translator's paths.
pub(super) const GROUP: u32 = 0x22e153f;
impl MethodResolver<'_, '_, '_> {
    pub(super) fn link_original_playerloop_subscriptions(
        &mut self,
        site: u32,
    ) -> Result<Option<MethodHandle>> {
        use native_image::Resolver;
        if site != GROUP
            || self.domain.original_playerloop.is_none()
            || self
                .callers
                .last()
                .is_none_or(|(im, t)| im != "LitMotion" || *t != 0x0600020d)
            || self.domain.types.pe.sha256() != ORIGINAL_GAME
        {
            return Ok(None);
        }
        if let Some(action) = &self.domain.original_loop_subscriptions {
            return Ok(Some(action.clone()));
        }
        let d = &mut self.domain;
        let action = d.metadata.named_type("mscorlib", "System", "Action")?;
        let UsageIdentity::Class { type_def: closure } =
            RuntimeMetadata::describe(&d.types, 0x41403d0)?
        else {
            bail!("missing original closure owner");
        };
        let guard = d.link_initializer(closure, self.callers)?.method;
        let subject = d
            .objects
            .link_ref_field(&mut d.vm, &d.types, closure, 0, true, false)?;
        let init = d.link_initializer(action, self.callers)?.method;
        let allocate = d.objects.allocator(&mut d.vm, &d.types, action, init)?;
        let ctor_va = d.types.pe.image_base() + 0x48a710;
        let add_va = d.types.pe.image_base() + 0x22e0bb0;
        let mut specs = Vec::new();
        for (i, (slot, event_site, register)) in [
            (0x4140350, 0x22e1609, 7),
            (0x4140358, 0x22e17cb, 7),
            (0x4140360, 0x22e199b, 7),
            (0x4140368, 0x22e1b6b, 7),
            (0x41403b0, 0, 7),
            (0x41403b8, 0x22e1e39, 7),
            (0x41403c0, 0x22e2009, 7),
            (0x41403c8, 0x22e21d9, 6),
        ]
        .into_iter()
        .enumerate()
        {
            let off = (i as u32 + 1) * 8;
            let field = self
                .domain
                .types
                .class_layout(closure)?
                .static_field_at(off)?
                .clone();
            ensure!(
                field.name == format!("<>9__25_{i}")
                    && self.domain.types.class_definition(field.type_index)? == action
            );
            let ctor = self
                .ordinary_delegate(ctor_va, action, slot)?
                .context("original Action cache constructor")?;
            let d = &mut self.domain;
            let read = d
                .objects
                .link_ref_field(&mut d.vm, &d.types, closure, off, true, false)?;
            let write = d
                .objects
                .link_ref_field(&mut d.vm, &d.types, closure, off, true, true)?;
            let metadata = d.vm.link_metadata(&d.types, slot)?.method;
            let add = if event_site == 0 {
                d.litmotion_subscribe(add_va, Some(action))?
                    .context("registered OnUpdate subscription")?
            } else {
                d.v29_inline_litmotion_event(event_site, 0x4383200, register, action)?
                    .context("registered inline subscription")?
                    .0
            };
            specs.push((read, write, metadata, ctor, add));
        }
        let callback = self
            .domain
            .vm
            .shared_runtime()
            .lock()?
            .define_scalar_runtime_action(move |rt| {
                let get = |rt: &mut crate::clr::Runtime,
                           method: MethodHandle|
                 -> crate::clr::Result<i32> {
                    rt.invoke_preserving_exception(method, &[])?
                        .ok_or_else(|| {
                            crate::clr::Error::Host(
                                "original closure cache read returned nothing".into(),
                            )
                        })?
                        .as_i32()
                };
                rt.invoke_preserving_exception(guard.clone(), &[])?;
                for (read, write, meta, ctor, add) in &specs {
                    let mut code = get(rt, read.clone())?;
                    if code == 0 {
                        let receiver = get(rt, subject.clone())?;
                        rt.invoke_preserving_exception(meta.clone(), &[])?;
                        code = get(rt, allocate.clone())?;
                        rt.invoke_preserving_exception(
                            ctor.clone(),
                            &[Value::I32(code), Value::I32(receiver)],
                        )?;
                        rt.invoke_preserving_exception(write.clone(), &[Value::I32(code)])?;
                    }
                    rt.invoke_preserving_exception(add.clone(), &[Value::I32(code)])?;
                }
                Ok(())
            })?;
        self.domain.original_loop_subscriptions = Some(callback.clone());
        Ok(Some(callback))
    }
}

#[cfg(test)]
#[test]
#[ignore = "read-only audit; requires installed SAMABAKE_ROOT Win64 player"]
fn inspect_installed_samabake_authored_init_class() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let meta =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let code = std::fs::read(root.join("GameAssembly.dll"))?;
    let module = LoadedModule::load(meta, code)?;
    module.0.with_dependent(|_, d| {
        let name = "Assembly-CSharp.dll";
        let init = d.metadata.named_type(name, "", "InitScene")?;
        let base =
            d.metadata
                .named_type("UnityEngine.CoreModule", "UnityEngine", "MonoBehaviour")?;
        ensure!(crate::unity_objects::derives(&d.types, init, base)?);
        let layout = d.types.class_layout(init)?;
        eprintln!(
            "authored {name}!InitScene exact TypeDef {init}, boxed {} bytes",
            layout.instance_size
        );
        for field in &layout.fields {
            eprintln!(
                "  {} {:#x} {:?} width {:?} tag {:#x} index {} attrs {:#x}",
                field.name,
                field.token,
                field.storage,
                field.width,
                field.type_tag,
                field.type_index,
                field.attributes
            );
        }
        let table = il2cpp_code::module_table(&d.types.pe, d.types.arch, name)?;
        for method in d.metadata.owner_methods(init)? {
            let m = d.types.method_definition(method as u32)?;
            let addr = il2cpp_code::method_body(&d.types.pe, table, name, m.token).map(|p| p.0);
            eprintln!(
                "  {} {:#x}, {} args, RVA {:x?}",
                m.name,
                m.token,
                m.parameters.len(),
                addr
            );
        }
        let uni = "UniTask.dll";
        let owner = d
            .metadata
            .named_type(uni, "Cysharp.Threading.Tasks", "PlayerLoopHelper")?;
        let table = il2cpp_code::module_table(&d.types.pe, d.types.arch, uni)?;
        for method in d.metadata.owner_methods(owner)? {
            let m = d.types.method_definition(method as u32)?;
            let addr = il2cpp_code::method_body(&d.types.pe, table, uni, m.token).map(|p| p.0);
            eprintln!(
                "  UniTask {} {:#x}, {} args, RVA {:x?}",
                m.name,
                m.token,
                m.parameters.len(),
                addr
            );
        }
        for (image, ns, ty) in [
            (CORE, "UnityEngine", "UnitySynchronizationContext"),
            ("mscorlib.dll", "System.Threading", "SynchronizationContext"),
        ] {
            let def = d.metadata.named_type(image, ns, ty)?;
            let module = il2cpp_code::module_table(&d.types.pe, d.types.arch, image)?;
            for method in d.metadata.owner_methods(def)? {
                let m = d.types.method_definition(method as u32)?;
                let addr =
                    il2cpp_code::method_body(&d.types.pe, module, image, m.token).map(|p| p.0);
                eprintln!(
                    "  {ty} {} {:#x}, {} args, RVA {:x?}",
                    m.name,
                    m.token,
                    m.parameters.len(),
                    addr
                );
            }
        }
        let (sync, sync_type) =
            d.metadata
                .by_value_type_index(CORE, "UnityEngine", "UnitySynchronizationContext")?;
        let (work, _) = d
            .metadata
            .named_nested_type_v29(CORE, sync_type, "WorkRequest")?;
        for row in [sync, work] {
            let lay = d.types.class_layout(row)?;
            eprintln!(
                "  {} #{} instance size {}",
                lay.name, row, lay.instance_size
            );
            for f in lay.fields {
                eprintln!(
                    "    {} {:?} width {:?}, raw flags {:08x}, nominal {:?}",
                    f.name,
                    f.storage,
                    f.width,
                    crate::types::type_row(&d.types.pe, d.types.table, f.type_index)?.1,
                    d.types.class_identity(f.type_index)
                );
            }
        }
        Ok(())
    })
}

#[cfg(test)]
#[test]
#[ignore = "requires installed SAMABAKE_ROOT Win64 player"]
fn installed_v29_constructs_original_typed_sync_work_queues() -> Result<()> {
    let root =
        std::path::PathBuf::from(std::env::var_os("SAMABAKE_ROOT").context("SAMABAKE_ROOT")?);
    let meta =
        std::fs::read(root.join("SamabakeScramble_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
    let code = std::fs::read(root.join("GameAssembly.dll"))?;
    let mut module = LoadedModule::load(meta, code)?;
    module.0.with_dependent_mut(|_, d| {
        let owner = d
            .metadata
            .named_type(CORE, "UnityEngine", "UnitySynchronizationContext")?;
        let guard = d.link_initializer(owner, &mut Vec::new())?.method;
        let ctor = d
            .objects
            .original_v29_sync_context_ctor(&d.vm, &d.types, guard.assembly)?;
        let shared = d.vm.shared_runtime();
        let mut rt = shared.lock()?;
        let id = ctor.construct(&mut rt)?;
        ctor.verify(&mut rt, id)
    })
}
