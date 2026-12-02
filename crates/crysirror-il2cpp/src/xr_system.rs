// SPDX-License-Identifier: MPL-2.0
//! Unity 2020.3 Win64 HDRP bootstrap. Resolve original cross-assembly managed
//! calls, closed generic list operations, and engine internal-call names before
//! admitting their managed object / subsystem semantics.
use crate::{
    RuntimeMetadata, UsageIdentity,
    burst_delegate::{Reader, check_generic_target, executable, generic_table, only_method},
    clr::MethodHandle,
    code::{Architecture, Pointers, method_body, module_table},
    domain::module_byte,
    native_image::ImageRuntime,
    types::RegisteredTypes,
    unity_objects::{HdrpStatics, UnityObjects},
};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;
const CORE: &str = "UnityEngine.CoreModule.dll";
const HDRP: &str = "Unity.RenderPipelines.HighDefinition.Runtime.dll";
const XR: &str = "UnityEngine.XRModule.dll";
const SUB: &str = "UnityEngine.SubsystemsModule.dll";
const NS: &str = "UnityEngine.Rendering.HighDefinition";
type Types<'a, 'b> = RegisteredTypes<'a, 'b>;

struct Method<'a> {
    entry: u32,
    body: &'a [u8],
}
impl<'a> Method<'a> {
    fn at(&self, pc: usize) -> Reader<'a> {
        Reader {
            base: self.entry,
            bytes: self.body,
            pc,
        }
    }
    fn check(&self, pc: usize, bytes: &[u8]) -> Result<()> {
        self.at(pc).take(bytes)
    }
    fn call(&self, pc: usize, target: u32) -> Result<()> {
        ensure!(
            self.at(pc).call()? == target,
            "unexpected IL2CPP call at RVA {:#x}",
            self.entry + pc as u32
        );
        Ok(())
    }
    fn icall(&self, types: &Types, pc: usize, name: &str) -> Result<()> {
        let ptr = self.at(pc).rel(&[0x48, 0x8d, 0x0d], &[])?;
        let end = types.pe.rva_slice(ptr, name.len() + 1)?;
        ensure!(
            end[..name.len()] == *name.as_bytes() && end[name.len()] == 0,
            "unexpected native internal call at RVA {:#x}",
            self.entry + pc as u32
        );
        Ok(())
    }
}

struct Profile<'m, 'p, 'd> {
    types: &'d Types<'m, 'p>,
    tables: HashMap<&'static str, Pointers<'p>>,
}
impl<'m, 'p, 'd> Profile<'m, 'p, 'd> {
    fn table(&mut self, image: &'static str) -> Result<Pointers<'p>> {
        if !self.tables.contains_key(image) {
            self.tables
                .insert(image, module_table(&self.types.pe, self.types.arch, image)?);
        }
        Ok(self.tables[image])
    }
    fn method(
        &mut self,
        image: &'static str,
        ns: &str,
        class: &str,
        name: &str,
        size: usize,
    ) -> Result<(u32, Method<'p>)> {
        let owner = self.types.metadata.named_type(image, ns, class)?;
        let idx = only_method(&self.types.metadata, self.types, owner, name)?;
        let def = self.types.method_definition(idx)?;
        let table = self.table(image)?;
        let (entry, _) = method_body(&self.types.pe, table, image, def.token)?;
        Ok((
            def.token,
            Method {
                entry,
                body: executable(&self.types.pe, entry, size)?,
            },
        ))
    }
    fn prepare_guard(
        &self,
        vm: &mut ImageRuntime,
        m: &Method,
        start: usize,
        kind: &[u8],
    ) -> Result<Guard> {
        self.prepare_guard_with_moves(vm, m, start, kind, &[])
    }
    fn prepare_guard_with_moves(
        &self,
        vm: &mut ImageRuntime,
        m: &Method,
        start: usize,
        kind: &[u8],
        moves: &[u8],
    ) -> Result<Guard> {
        let mut d = m.at(start);
        d.take(kind)?;
        let byte = d.rel(&[0x80, 0x3d], &[0])?;
        let initial = module_byte(&self.types.pe, byte, true)?;
        d.take(moves)?;
        d.take(&[0x75])?;
        let jump = d.byte()?;
        let end = d.pc + usize::from(jump);
        let mut slots = vec![];
        while d.starts(&[0x48, 0x8d, 0x0d]) {
            let slot = d.rel(&[0x48, 0x8d, 0x0d], &[])?;
            let call = d.call()?;
            ensure!(
                crate::runtime_metadata::is_initialize_thunk(
                    &self.types.pe,
                    self.types.pe.image_base() + u64::from(call)
                ),
                "unexpected XR metadata resolver"
            );
            slots.push((slot, RuntimeMetadata::describe(self.types, slot)?));
        }
        ensure!(
            initial == 0 && d.rel(&[0xc6, 5], &[1])? == byte && end == d.pc && !slots.is_empty(),
            "invalid XR metadata guard"
        );
        Ok(Guard {
            slots,
            setter: vm.set_initialized_byte(byte, initial)?,
        })
    }
}
struct Guard {
    slots: Vec<(u32, UsageIdentity)>,
    setter: MethodHandle,
}
impl Guard {
    fn run(&self, types: &Types, vm: &mut ImageRuntime) -> Result<()> {
        for (slot, id) in &self.slots {
            vm.metadata.publish(&types.registration_id, *slot, id)?;
        }
        vm.invoke(self.setter.clone(), &[])?;
        Ok(())
    }
    fn identity(&self, slot: u32) -> Result<&UsageIdentity> {
        self.slots
            .iter()
            .find(|(s, _)| *s == slot)
            .map(|(_, id)| id)
            .context("XR code used an undeclared metadata slot")
    }
}
struct ObjectApi {
    getter: Guard,
    object_class: Guard,
    equality_token: u32,
    getter_token: u32,
}
impl ObjectApi {
    fn prepare(p: &mut Profile, vm: &mut ImageRuntime) -> Result<Self> {
        let (getter_token, m) = p.method(
            CORE,
            "UnityEngine.Rendering",
            "GraphicsSettings",
            "get_currentRenderPipeline",
            0x94,
        )?;
        let getter = p.prepare_guard(vm, &m, 0, &[0x48, 0x83, 0xec, 0x28])?;
        m.icall(
            p.types,
            0x2c,
            "UnityEngine.Rendering.GraphicsSettings::get_INTERNAL_currentRenderPipeline()",
        )?;
        let cast = m.at(0x4e).rel(&[0x4c, 0x8b, 0x05], &[])?;
        let asset =
            p.types
                .metadata
                .named_type(CORE, "UnityEngine.Rendering", "RenderPipelineAsset")?;
        ensure!(
            getter.identity(cast)? == &UsageIdentity::Class { type_def: asset },
            "wrong GraphicsSettings asset cast"
        );
        let (equality_token, e) = p.method(CORE, "UnityEngine", "Object", "op_Equality", 0x161)?;
        e.check(0x79, &[0x48, 0x85, 0xdb, 0x0f, 0x94, 0xc1])?;
        e.check(0x97, &[0x48, 0x3b, 0xdf, 0x0f, 0x94, 0xc0])?;
        e.check(0x13b, &[0x48, 0x8b, 0x4b, 0x10])?;
        e.check(0x159, &[0xb0, 1])?;
        let (_, c) = p.method(CORE, "UnityEngine", "Object", ".cctor", 0x39)?;
        let object_class = p.prepare_guard(vm, &c, 0, &[0x48, 0x83, 0xec, 0x28])?;
        c.check(
            0x2e,
            &[
                0xc7, 1, 0xff, 0xff, 0xff, 0xff, 0x48, 0x83, 0xc4, 0x28, 0xc3,
            ],
        )?;
        Ok(Self {
            getter,
            object_class,
            equality_token,
            getter_token,
        })
    }
    fn current(&self, objects: &UnityObjects, types: &Types, vm: &mut ImageRuntime) -> Result<i32> {
        self.getter.run(types, vm)?;
        objects.pipeline()
    }
    fn equals(
        &self,
        objects: &mut UnityObjects,
        types: &Types,
        vm: &mut ImageRuntime,
        a: i32,
        b: i32,
    ) -> Result<bool> {
        if objects.object_offset.is_none() {
            self.object_class.run(types, vm)?;
            objects.object_offset = Some(-1);
        }
        objects.equal(a, b)
    }
}

#[derive(Default)]
pub(crate) struct UnityApi {
    objects: Option<ObjectApi>,
    xr: Option<XrPlan>,
}
struct XrPlan {
    startup: Guard,
    ctor: Guard,
    subsystems: Guard,
    enumerate: Guard,
    display: u32,
    class_map: bool,
}

fn class_slot(guard: &Guard, m: &Method, pc: usize, reg: u8, row: u32) -> Result<u32> {
    let slot = m.at(pc).slot(reg)?;
    ensure!(
        guard.identity(slot)? == &UsageIdentity::Class { type_def: row },
        "wrong XR class at RVA {:#x}",
        m.entry + pc as u32
    );
    Ok(slot)
}

fn generic_slot(
    types: &Types,
    guard: &Guard,
    slot: u32,
    owner: u32,
    name: &str,
    instance: bool,
    element: u32,
) -> Result<()> {
    let UsageIdentity::Method {
        method_def,
        class_arguments,
        method_arguments,
    } = guard.identity(slot)?
    else {
        anyhow::bail!("expected generic XR operation")
    };
    let method = types.method_definition(*method_def)?;
    let args = if instance {
        class_arguments
    } else {
        method_arguments
    };
    ensure!(
        method.owner == owner
            && method.name == name
            && (method.flags & 0x10 == 0) == instance
            && args.len() == 1
            && types.class_definition(args[0])? == element,
        "wrong XR generic method or element type"
    );
    Ok(())
}

fn backing_list(
    types: &Types,
    guard: &Guard,
    m: &Method,
    pc: usize,
    reg: u8,
    list: u32,
    element: u32,
) -> Result<()> {
    let slot = m.at(pc).slot(reg)?;
    match guard.identity(slot)? {
        UsageIdentity::GenericClass {
            type_def,
            arguments,
        } if *type_def == list
            && arguments.len() == 1
            && types.class_definition(arguments[0])? == element =>
        {
            Ok(())
        }
        _ => anyhow::bail!("wrong XR list allocation type"),
    }
}

impl XrPlan {
    fn prepare(p: &mut Profile, vm: &mut ImageRuntime, entry: u32) -> Result<Self> {
        let types = p.types;
        let meta = &types.metadata;
        let owner = meta.named_type(HDRP, NS, "XRSystem")?;
        let obj = meta.named_type(CORE, "UnityEngine", "Object")?;
        let manager = meta.named_type(SUB, "UnityEngine", "SubsystemManager")?;
        let display = meta.named_type(XR, "UnityEngine.XR", "XRDisplaySubsystem")?;
        let list = meta.named_type("mscorlib.dll", "System.Collections.Generic", "List`1")?;
        let (_, m) = p.method(HDRP, NS, "XRSystem", "XRSystemInit", 0x21b)?;
        ensure!(m.entry == entry, "wrong HDRP initializer");
        let startup = p.prepare_guard(vm, &m, 0, &[0x40, 0x53, 0x48, 0x83, 0xec, 0x20])?;
        ensure!(
            startup.slots.len() == 6,
            "unexpected HDRP initializer metadata"
        );
        generic_slot(
            types,
            &startup,
            startup.slots[0].0,
            list,
            "get_Count",
            true,
            display,
        )?;
        let (_, getter) = p.method(
            CORE,
            "UnityEngine.Rendering",
            "GraphicsSettings",
            "get_currentRenderPipeline",
            1,
        )?;
        let (_, eq) = p.method(CORE, "UnityEngine", "Object", "op_Equality", 1)?;
        m.check(0x5e, &[0x33, 0xc9])?;
        m.call(0x60, getter.entry)?;
        class_slot(&startup, &m, 0x65, 0x0d, obj)?;
        let class_init = types.pe.export_rva("il2cpp_runtime_class_init")?;
        m.call(0x81, class_init)?;
        m.check(0x86, &[0x45, 0x33, 0xc0, 0x33, 0xd2, 0x48, 0x8b, 0xcb])?;
        m.call(0x8e, eq.entry)?;
        m.check(0x93, &[0x84, 0xc0])?;
        ensure!(
            m.at(0x95).rel(&[0x0f, 0x85], &[])? == entry + 0x20f,
            "altered pipeline-null skip"
        );
        for (pc, reg) in [
            (0x9b, 0x05),
            (0xbc, 0x05),
            (0x100, 0x0d),
            (0x11e, 0x0d),
            (0x159, 0x0d),
            (0x198, 0x05),
            (0x1cf, 0x05),
        ] {
            class_slot(&startup, &m, pc, reg, owner)?;
        }
        class_slot(&startup, &m, 0xc3, 0x0d, manager)?;
        for pc in [0xb7, 0xe7, 0x119, 0x154] {
            m.call(pc, class_init)?;
        }
        m.check(0xd8, &[0x48, 0x8b, 0x58, 8])?;
        let enumerate = m.at(0xec).slot(0x15)?;
        generic_slot(
            types,
            &startup,
            enumerate,
            manager,
            "GetSubsystems",
            false,
            display,
        )?;
        let hdrp_table = p.table(HDRP)?;
        let generics = generic_table(meta, types, hdrp_table)?;
        let enumerate_target = m.at(0xf6).call()?;
        check_generic_target(types, generics, enumerate, enumerate_target)?;
        let enumerator = Method {
            entry: enumerate_target,
            body: executable(&types.pe, enumerate_target, 0xd7)?,
        };
        let enumerate = p.prepare_guard_with_moves(
            vm,
            &enumerator,
            0,
            &[0x48, 0x89, 0x5c, 0x24, 8, 0x57, 0x48, 0x83, 0xec, 0x20],
            &[0x48, 0x8b, 0xfa, 0x48, 0x8b, 0xd9],
        )?;
        class_slot(&enumerate, &enumerator, 0x45, 0x0d, manager)?;
        enumerator.call(0x5e, class_init)?;
        enumerator.check(
            0x35,
            &[
                0x48, 0x8b, 0x47, 0x30, 0x48, 0x8b, 0xcb, 0x4c, 0x8b, 0x00, 0x49, 0x8b, 0xd0, 0x41,
                0xff, 0x10,
            ],
        )?;
        // List<T>.Clear precedes all three AddSubsystemSubset calls. Only
        // integrated instances can derive from the sealed XRDisplaySubsystem.
        for (at, field) in [(0x7c, 0x10), (0xa2, 0x18), (0xc5, 0x20)] {
            enumerator.check(at, &[0x48, 0x8b, 0x49, field])?;
        }
        for at in [0x83, 0xa6] {
            enumerator.check(at, &[0x41, 0xff, 0x11])?;
        }
        enumerator.check(0xd3, &[0x49, 0xff, 0x21])?;
        m.check(0xfb, &[0x33, 0xdb])?;
        m.check(0x139, &[0x3b, 0x5a, 0x18])?;
        ensure!(
            m.at(0x13c).rel(&[0x0f, 0x8d], &[])? == entry + 0x20f,
            "invalid XR display loop exit"
        );
        for (slot_pc, call_pc, setup, invoke, name, icall, off) in [
            (
                0x174,
                0x17d,
                0x18b,
                0x193,
                "set_disableLegacyRenderer",
                "UnityEngine.XR.XRDisplaySubsystem::set_disableLegacyRenderer(System.Boolean)",
                0x1c,
            ),
            (
                0x1af,
                0x1b8,
                0x1c2,
                0x1ca,
                "set_sRGB",
                "UnityEngine.XR.XRDisplaySubsystem::set_sRGB(System.Boolean)",
                0x1c,
            ),
            (
                0x1e6,
                0x1ef,
                0x1f9,
                0x203,
                "set_textureLayout",
                "UnityEngine.XR.XRDisplaySubsystem::set_textureLayout(UnityEngine.XR.XRDisplaySubsystem/TextureLayout)",
                0x1b,
            ),
        ] {
            let slot = m.at(slot_pc).rel(&[0x4c, 0x8b, 5], &[])?;
            generic_slot(types, &startup, slot, list, "get_Item", true, display)?;
            // MSVC inlines the shared body into a local helper that performs
            // the original unsigned bounds check and indexes the backing array.
            let get = m.at(call_pc).call()?;
            let helper = Method {
                entry: get,
                body: executable(&types.pe, get, 0x30)?,
            };
            helper.check(0xd, &[0x48, 0x8b, 0xf9, 0x3b, 0x59, 0x18, 0x72, 7])?;
            helper.check(
                0x1c,
                &[0x48, 0x8b, 0x47, 0x10, 0x48, 0x8b, 0x44, 0xd8, 0x20],
            )?;
            if name == "set_textureLayout" {
                m.check(
                    setup,
                    &[0x45, 0x33, 0xc0, 0x48, 0x8b, 0xc8, 0x41, 0x8d, 0x50, 1],
                )?;
            } else {
                m.check(setup, &[0x45, 0x33, 0xc0, 0xb2, 1, 0x48, 0x8b, 0xc8])?;
            }
            let (_, setter) = p.method(XR, "UnityEngine.XR", "XRDisplaySubsystem", name, 0x42)?;
            m.call(invoke, setter.entry)?;
            setter.icall(types, off, icall)?;
        }
        m.check(0x208, &[0xff, 0xc3])?;
        ensure!(
            m.at(0x20a).rel(&[0xe9], &[])? == entry + 0x100,
            "invalid XR iteration"
        );
        m.check(0x20f, &[0x48, 0x83, 0xc4, 0x20, 0x5b, 0xc3])?;

        let (_, c) = p.method(HDRP, NS, "XRSystem", ".cctor", 0x96)?;
        let ctor = p.prepare_guard(vm, &c, 0, &[0x40, 0x53, 0x48, 0x83, 0xec, 0x20])?;
        class_slot(&ctor, &c, 0x3a, 0x05, owner)?;
        c.check(0x4a, &[0x48, 0xc7, 1, 0, 0, 0, 0])?;
        backing_list(types, &ctor, &c, 0x56, 0x0d, list, display)?;
        let make = c.at(0x62).slot(0x15)?;
        generic_slot(types, &ctor, make, list, ".ctor", true, display)?;
        check_generic_target(types, generics, make, c.at(0x6f).call()?)?;
        c.check(0x85, &[0x48, 0x83, 0xc1, 8, 0x48, 0x89, 0x19])?;

        let (_, s) = p.method(SUB, "UnityEngine", "SubsystemManager", ".cctor", 0x141)?;
        let subsystems = p.prepare_guard(vm, &s, 0, &[0x40, 0x53, 0x48, 0x83, 0xec, 0x20])?;
        for (delta, ns, ty) in [
            (0, "UnityEngine", "IntegratedSubsystem"),
            (
                0x3b,
                "UnityEngine.SubsystemsImplementation",
                "SubsystemWithProvider",
            ),
            (0x76, "UnityEngine", "Subsystem"),
        ] {
            let element = meta.named_type(SUB, ns, ty)?;
            backing_list(types, &subsystems, &s, 0x6a + delta, 0x0d, list, element)?;
            let slot = s.at(0x76 + delta).slot(0x15)?;
            generic_slot(types, &subsystems, slot, list, ".ctor", true, element)?;
            check_generic_target(types, generics, slot, s.at(0x83 + delta).call()?)?;
            s.check(
                0x99 + delta,
                &[
                    0x48,
                    0x83,
                    0xc1,
                    0x10 + (delta / 0x3b * 8) as u8,
                    0x48,
                    0x89,
                    0x19,
                ],
            )?;
        }
        s.icall(
            types,
            0x127,
            "UnityEngine.SubsystemManager::StaticConstructScriptingClassMap()",
        )?;
        Ok(Self {
            startup,
            ctor,
            subsystems,
            enumerate,
            display,
            class_map: false,
        })
    }
    fn run(
        &mut self,
        api: &ObjectApi,
        objects: &mut UnityObjects,
        types: &Types,
        vm: &mut ImageRuntime,
    ) -> Result<()> {
        self.startup.run(types, vm)?;
        let pipeline = api.current(objects, types, vm)?;
        if api.equals(objects, types, vm, pipeline, 0)? {
            return Ok(());
        }
        if objects.hdrp.is_none() {
            self.ctor.run(types, vm)?;
            objects.hdrp = Some(HdrpStatics::default());
        }
        if !self.class_map {
            self.subsystems.run(types, vm)?;
            objects.construct_subsystem_class_map(self.display);
            self.class_map = true;
        }
        self.enumerate.run(types, vm)?;
        objects.configure_hdrp_displays(self.display);
        Ok(())
    }
}

impl UnityApi {
    pub(crate) fn plan_count(&self) -> usize {
        usize::from(self.xr.is_some())
    }
    pub(crate) fn try_invoke(
        &mut self,
        objects: &mut UnityObjects,
        types: &Types,
        vm: &mut ImageRuntime,
        image: &str,
        token: u32,
        args: &[i32],
    ) -> Result<Option<Option<i32>>> {
        let image = image.strip_suffix(".dll").unwrap_or(image);
        if types.arch != Architecture::Amd64 || types.metadata.version() != 27 {
            return Ok(None);
        }
        let xr = image == HDRP.strip_suffix(".dll").unwrap()
            && args.is_empty()
            && types
                .metadata
                .static_method_token(HDRP, NS, "XRSystem", "XRSystemInit")
                .ok()
                == Some(token);
        let core = image == "UnityEngine.CoreModule" && matches!(args.len(), 0 | 2);
        if !xr && !core {
            return Ok(None);
        }
        let mut profile = Profile {
            types,
            tables: HashMap::new(),
        };
        if xr && self.xr.is_none() {
            let module = profile.table(HDRP)?;
            let (rva, bytes) = method_body(&types.pe, module, image, token)?;
            if !bytes.starts_with(&[0x40, 0x53, 0x48, 0x83, 0xec, 0x20, 0x80, 0x3d]) {
                return Ok(None);
            }
            self.xr = Some(XrPlan::prepare(&mut profile, vm, rva)?);
        }
        if core {
            let candidate = match args.len() {
                0 => types.metadata.static_method_token(
                    CORE,
                    "UnityEngine.Rendering",
                    "GraphicsSettings",
                    "get_currentRenderPipeline",
                ),
                _ => types.metadata.static_method_token_with_arity(
                    CORE,
                    "UnityEngine",
                    "Object",
                    "op_Equality",
                    2,
                ),
            };
            if candidate.ok() != Some(token) {
                return Ok(None);
            }
        }
        if self.objects.is_none() {
            self.objects = Some(ObjectApi::prepare(&mut profile, vm)?)
        }
        let api = self.objects.as_ref().unwrap();
        match args {
            [] if xr => {
                self.xr.as_mut().unwrap().run(api, objects, types, vm)?;
                Ok(Some(None))
            }
            [] if token == api.getter_token => Ok(Some(Some(api.current(objects, types, vm)?))),
            [a, b] if token == api.equality_token => Ok(Some(Some(i32::from(
                api.equals(objects, types, vm, *a, *b)?,
            )))),
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        LoadedModule,
        unity_objects::{RenderPipelineAsset, XrDisplay},
    };
    fn install() -> Result<LoadedModule> {
        let root =
            std::path::PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        LoadedModule::load(
            std::fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?,
            std::fs::read(root.join("GameAssembly.dll"))?,
        )
    }
    fn asset() -> RenderPipelineAsset {
        RenderPipelineAsset {
            serialized_file: "globalgamemanagers.assets".into(),
            path_id: 3878,
            assembly: HDRP.into(),
            namespace: NS.into(),
            class: "HDRenderPipelineAsset".into(),
        }
    }
    fn display(id: u64) -> XrDisplay {
        XrDisplay {
            id,
            disable_legacy_renderer: false,
            srgb: false,
            texture_layout: 0,
        }
    }

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn installed_xr_uses_real_pipeline_and_updates_each_registered_display() -> Result<()> {
        let mut vm = install()?;
        let current = |p: &mut LoadedModule| {
            p.invoke_static(
                CORE,
                "UnityEngine.Rendering",
                "GraphicsSettings",
                "get_currentRenderPipeline",
                &[],
            )
        };
        let eq = |p: &mut LoadedModule, a, b| {
            p.invoke_static(CORE, "UnityEngine", "Object", "op_Equality", &[a, b])
        };
        assert!(
            format!("{:#}", current(&mut vm).unwrap_err()).contains("needs the selected player")
        );
        vm.set_xr_displays(vec![display(21), display(13)])?;
        vm.set_render_pipeline(None)?;
        assert_eq!(current(&mut vm)?, Some(0));
        vm.initialize(HDRP, NS, "XRSystem", "XRSystemInit")?;
        assert_eq!(vm.xr_displays(), &[display(21), display(13)]);
        assert!(vm.xr_display_list().is_none());
        vm.set_render_pipeline(Some(asset()))?;
        let id = current(&mut vm)?.context("missing render pipeline result")?;
        assert!(id > 0);
        assert_eq!(eq(&mut vm, 0, 0)?, Some(1));
        assert_eq!(eq(&mut vm, id, 0)?, Some(0));
        assert_eq!(eq(&mut vm, 0, id)?, Some(0));
        assert_eq!(eq(&mut vm, id, id)?, Some(1));
        assert!(eq(&mut vm, id, 999).is_err());
        vm.initialize(HDRP, NS, "XRSystem", "XRSystemInit")?;
        assert_eq!(vm.xr_display_list(), Some(&[21, 13][..]));
        for d in vm.xr_displays() {
            assert!(d.disable_legacy_renderer && d.srgb);
            assert_eq!(d.texture_layout, 1);
        }
        vm.set_xr_displays(vec![])?;
        vm.initialize(HDRP, NS, "XRSystem", "XRSystemInit")?;
        assert_eq!(vm.xr_display_list(), Some(&[][..]));
        vm.set_xr_displays(vec![display(50)])?;
        assert!(vm.set_xr_displays(vec![display(51), display(51)]).is_err());
        vm.initialize(HDRP, NS, "XRSystem", "XRSystemInit")?;
        assert_eq!(vm.xr_display_list(), Some(&[50][..]));
        assert!(vm.xr_displays()[0].srgb);
        vm.set_render_pipeline(Some(asset()))?;
        assert_eq!(current(&mut vm)?, Some(id));
        Ok(())
    }
    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn installed_xr_rejects_redirected_setter_before_publication() -> Result<()> {
        let root =
            std::path::PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let metadata =
            std::fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let mut native = std::fs::read(root.join("GameAssembly.dll"))?;
        let image = crysirror_resource::pe::PeData::parse(&native)?;
        // Replace the real set_disableLegacyRenderer call with set_sRGB. The
        // new target is registered, executable and has the same signature.
        let call = 0x818833u32;
        let other = 0x2835e40u32;
        let section = image
            .sections()
            .iter()
            .find(|s| crate::code::within_section(s, call, 5))
            .context("test call RVA")?;
        let offset = (section.file_offset + call - section.rva) as usize;
        assert_eq!(native[offset], 0xe8);
        native[offset + 1..offset + 5].copy_from_slice(&(other - call - 5).to_le_bytes());
        let mut vm = LoadedModule::load(metadata, native)?;
        vm.set_render_pipeline(Some(asset()))?;
        vm.set_xr_displays(vec![display(42)])?;
        let error = vm
            .initialize(HDRP, NS, "XRSystem", "XRSystemInit")
            .unwrap_err();
        assert!(
            format!("{error:#}").contains("unexpected IL2CPP call at RVA 0x818833"),
            "{error:#}"
        );
        assert!(vm.xr_display_list().is_none());
        assert_eq!(vm.xr_displays(), &[display(42)]);
        Ok(())
    }
}
