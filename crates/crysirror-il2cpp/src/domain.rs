// SPDX-License-Identifier: MPL-2.0
//! Per-installation IL2CPP code domain. Resolve image-local method tokens,
//! translate on first use, then invoke the cached CIL in the resident Rust CLR.
use crate::{
    clr::{MethodHandle, RuntimeConfig, Value},
    metadata::Metadata,
    native_image::{self, ImageRuntime},
};
use crate::{
    code as il2cpp_code,
    types::{Primitive, RegisteredTypes, StaticSignature},
};
use anyhow::{Context, Result, ensure};
use std::collections::HashMap;

/// Windows PE section initialization at the preferred image base. The CLR owns
/// later mutations. Executable bytes and host pointers never become data fields.
pub(crate) fn module_byte(
    pe: &crysirror_resource::pe::PeData<'_>,
    rva: u32,
    write: bool,
) -> Result<u8> {
    let mut matches = pe.sections().iter().filter(|section| {
        rva.checked_sub(section.rva)
            .is_some_and(|off| off < section.virtual_size)
    });
    let section = matches
        .next()
        .with_context(|| format!("unmapped guest data RVA {rva:#x}"))?;
    ensure!(
        matches.next().is_none(),
        "overlapping guest data sections at RVA {rva:#x}"
    );
    ensure!(
        section.characteristics & 0x6000_0000 == 0x4000_0000,
        "guest data RVA {rva:#x} outside readable non-code section"
    );
    ensure!(
        !write || section.characteristics & 0x8000_0000 != 0,
        "write to read-only guest data RVA {rva:#x}"
    );
    if rva - section.rva >= section.file_size {
        Ok(0)
    } else {
        Ok(pe.rva_slice(rva, 1)?[0])
    }
}

struct Compiled {
    method: MethodHandle,
    signature: StaticSignature,
}

pub struct Domain<'m, 'p> {
    modules: HashMap<String, il2cpp_code::Pointers<'p>>,
    metadata: Metadata<'m>,
    types: RegisteredTypes<'m, 'p>,
    methods: HashMap<(String, u32), Compiled>,
    call_targets: Option<il2cpp_code::CallIndex<'m>>,
    objects: crate::managed_objects::ManagedObjects,
    statics: crate::class_statics::Statics,
    pending_constructors: HashMap<(String, u32), crate::class_statics::Initializer>,
    unity_api: crate::xr_system::UnityApi,
    unity_objects: crate::unity_objects::UnityObjects,
    burst: crate::burst_delegate::Bindings,
    direct: crate::burst_direct::DirectCalls,
    vm: ImageRuntime,
}

struct MethodResolver<'a, 'm, 'p> {
    domain: &'a mut Domain<'m, 'p>,
    callers: &'a mut Vec<(String, u32)>,
}

impl native_image::Resolver for MethodResolver<'_, '_, '_> {
    fn call(&mut self, va: u64, argument: Option<u64>) -> Result<native_image::CallTarget> {
        self.domain.link_native_call(va, argument, self.callers)
    }

    fn allocator(&mut self, va: u64, slot: u32) -> Result<Option<(crate::clr::MethodHandle, u32)>> {
        let d = &mut self.domain;
        if !crate::object_new::is_object_new(&d.types, va) {
            return Ok(None);
        }
        let crate::UsageIdentity::Class { type_def } =
            crate::RuntimeMetadata::describe(&d.types, slot)?
        else {
            anyhow::bail!("IL2CPP object allocation requires an ordinary reference class");
        };
        let init = d.link_initializer(type_def, self.callers)?;
        Ok(Some((
            d.objects
                .allocator(&mut d.vm, &d.types, type_def, init.method)?,
            type_def,
        )))
    }

    fn immediate_return(&mut self, va: u64) -> Result<bool> {
        let d = &mut self.domain;
        let Ok(rva) = u32::try_from(
            va.checked_sub(d.types.pe.image_base())
                .context("call outside image")?,
        ) else {
            return Ok(false);
        };
        let body = crate::burst_delegate::executable(&d.types.pe, rva, 3)?;
        if !body.starts_with(&[0xc3]) && body != [0xc2, 0, 0] {
            return Ok(false);
        }
        Ok(d.call_index()?.contains(va))
    }

    fn is_barrier(&self, va: u64) -> bool {
        crate::array_empty::is_write_barrier(&self.domain.types, va)
    }

    fn empty_array(&mut self, va: u64, slot: u32) -> Result<crate::clr::MethodHandle> {
        let d = &mut self.domain;
        let element = crate::array_empty::element(&d.types, slot, va)?
            .context("unrecognized closed generic native call")?;
        d.objects.link_empty(&mut d.vm, &d.types, element)
    }
    fn class(
        &mut self,
        request: native_image::ClassRequest<'_>,
    ) -> Result<native_image::ClassBinding> {
        self.domain.link_class(request, self.callers)
    }
}

impl<'m, 'p> Domain<'m, 'p> {
    pub fn new(metadata: &Metadata<'m>, image: &'p [u8]) -> Result<Self> {
        let burst = crate::burst_delegate::Bindings::default();
        let mut vm = ImageRuntime::new(RuntimeConfig {
            max_steps: Some(8192),
            ..Default::default()
        });
        vm.metadata = burst.metadata().clone();
        Ok(Self {
            metadata: *metadata,
            modules: HashMap::new(),
            types: RegisteredTypes::parse(metadata, image)?,
            methods: HashMap::new(),
            objects: Default::default(),
            statics: Default::default(),
            pending_constructors: HashMap::new(),
            unity_api: Default::default(),
            unity_objects: Default::default(),
            burst,
            direct: Default::default(),
            call_targets: None,
            vm,
        })
    }

    pub fn shared_runtime(&self) -> crate::clr::SharedRuntime {
        self.vm.shared_runtime()
    }

    pub fn compiled_count(&self) -> usize {
        self.methods.len()
            + self.burst.plans()
            + self.direct.plan_count()
            + self.unity_api.plan_count()
    }

    fn resolve_token(&mut self, image: &str, token: u32) -> Result<&Compiled> {
        self.resolve_at_depth(image, token, &mut Vec::new())
    }

    fn resolve_at_depth(
        &mut self,
        image: &str,
        token: u32,
        callers: &mut Vec<(String, u32)>,
    ) -> Result<&Compiled> {
        let key = (
            image.strip_suffix(".dll").unwrap_or(image).to_owned(),
            token,
        );
        if !self.methods.contains_key(&key) {
            ensure!(self.methods.len() < 8192, "IL2CPP method cache full");
            let signature = self.types.static_signature(image, token)?;
            let module = match self.modules.entry(key.0.clone()) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => *e.insert(
                    il2cpp_code::module_table(&self.types.pe, self.types.arch, image)?,
                ),
            };
            let (rva, bytes) = il2cpp_code::method_body(&self.types.pe, module, image, token)?;
            ensure!(
                callers.len() < 32 && !callers.contains(&key),
                "recursive or excessively deep IL2CPP static call at {image} token {token:#010x}"
            );
            callers.push(key.clone());
            let body = native_image::lift_with_classes(
                self.types.arch,
                bytes,
                self.types.pe.image_base(),
                rva,
                &signature,
                &mut MethodResolver {
                    domain: self,
                    callers,
                },
            );
            callers.pop();
            let compiled = body
                .and_then(|body| {
                    self.vm.install(&signature, body, |rva, write| {
                        module_byte(&self.types.pe, rva, write)
                    })
                })
                .with_context(|| format!("{image} MethodDef {token:#010x} entry RVA {rva:#x}"));
            if let Some(cell) = self.pending_constructors.remove(&key) {
                cell.finish_link(
                    compiled
                        .as_ref()
                        .cloned()
                        .map_err(|e| anyhow::anyhow!("{e:#}")),
                )?;
            }
            let handle = compiled?;
            self.methods.insert(
                key.clone(),
                Compiled {
                    method: handle,
                    signature,
                },
            );
        }
        Ok(&self.methods[&key])
    }

    fn link_native_call(
        &mut self,
        va: u64,
        argument: Option<u64>,
        callers: &mut Vec<(String, u32)>,
    ) -> Result<native_image::CallTarget> {
        if let Some(argument) = argument {
            if self.types.arch == il2cpp_code::Architecture::Amd64
                && self.metadata.version() == 27
                && crate::runtime_metadata::is_initialize_thunk(&self.types.pe, va)
            {
                let slot = argument
                    .checked_sub(self.types.pe.image_base())
                    .and_then(|n| u32::try_from(n).ok())
                    .context("metadata argument outside guest image")?;
                return self.vm.link_metadata(&self.types, slot);
            }
        }
        let (owner, target) = self.callee_token(va)?;
        let callee = self
            .resolve_at_depth(owner, target, callers)
            .with_context(|| format!("callee {owner} MethodDef {target:#010x}"))?;
        Ok(native_image::CallTarget {
            method: callee.method.clone(),
            signature: callee.signature.clone(),
        })
    }

    fn link_class(
        &mut self,
        request: native_image::ClassRequest<'_>,
        callers: &mut Vec<(String, u32)>,
    ) -> Result<native_image::ClassBinding> {
        use native_image::{ClassBinding as B, ClassRequest as R};
        if let R::Reference { address, write } = request {
            let owner = match address.owner {
                native_image::FieldOwner::Definition(owner) => owner,
                native_image::FieldOwner::ClassSlot(slot) => {
                    let crate::UsageIdentity::Class { type_def } =
                        crate::RuntimeMetadata::describe(&self.types, slot)?
                    else {
                        anyhow::bail!("unsupported static reference owner")
                    };
                    type_def
                }
            };
            let static_field = address.receiver.is_none();
            let method = self.objects.link_ref_field(
                &mut self.vm,
                &self.types,
                owner,
                address.offset,
                static_field,
                write,
            )?;
            let layout = self.types.class_layout(owner)?;
            let ty = if static_field {
                Some(layout.static_field_at(address.offset)?)
            } else {
                layout.fields.iter().find(|f| {
                    f.storage
                        == crate::class_layout::FieldStorage::Instance {
                            offset: address.offset,
                        }
                })
            };
            let owner = ty
                .filter(|f| f.type_tag == 0x12)
                .map(|f| self.types.class_definition(f.type_index))
                .transpose()?;
            return Ok(B::Reference { method, owner });
        }
        let slot = match request {
            R::Reference { .. } => unreachable!(),
            R::Load(slot) | R::Initialize { slot, .. } | R::Field { slot, .. } => slot,
        };
        let identity = crate::RuntimeMetadata::describe(&self.types, slot)?;
        if matches!(request, R::Load(_)) {
            let method = matches!(identity, crate::UsageIdentity::Method { .. });
            let load = self.statics.load(&mut self.vm, slot, identity)?;
            return Ok(if method {
                B::MethodLoad(load)
            } else {
                B::ClassLoad(load)
            });
        }
        let crate::UsageIdentity::Class { type_def: owner } = identity else {
            anyhow::bail!("unsupported static storage for {identity:?}");
        };
        match request {
            R::Load(_) | R::Reference { .. } => unreachable!(),
            R::Field { offset, width, .. } => {
                let layout = self.types.class_layout(owner)?;
                let field = layout.static_field_at(offset)?;
                let token = self
                    .statics
                    .field(&mut self.vm, field, width)
                    .with_context(|| {
                        format!(
                            "{}.{} at static offset {offset:#x}",
                            layout.name, field.name
                        )
                    })?;
                Ok(B::Field(token))
            }
            R::Initialize { bytes, pc, .. } => {
                let helper = crate::class_init::helper_va(&self.types)?;
                let guard = crate::class_init::decode(bytes, pc, helper)?
                    .context("unsupported native class initialization guard")?;
                let entry = self.link_initializer(owner, callers)?;
                Ok(B::Initialize(guard, entry.method))
            }
        }
    }

    fn link_initializer(
        &mut self,
        owner: u32,
        callers: &mut Vec<(String, u32)>,
    ) -> Result<crate::class_statics::Initializer> {
        let constructor = self.types.class_initializer(owner)?;
        let entry = self.statics.initializer(&mut self.vm, owner)?;
        if let Some(cctor) = constructor {
            if let Some(cell) = entry.begin_link()? {
                let method = self.types.method_definition(cctor.method_def)?;
                let key = (
                    method.image.trim_end_matches(".dll").to_owned(),
                    cctor.token,
                );
                if callers.contains(&key) {
                    // An explicitly called .cctor can itself use newobj
                    // or request its own guard before its CIL exists.
                    self.pending_constructors.insert(key, cell);
                    return Ok(entry);
                }
                let target = self
                    .resolve_at_depth(method.image, cctor.token, callers)
                    .map(|c| c.method.clone())
                    .with_context(|| {
                        format!(
                            "link {}.{} static constructor",
                            method.namespace, method.class
                        )
                    });
                cell.finish_link(target)?;
            }
        } else {
            entry.no_constructor()?;
        }
        Ok(entry)
    }
    fn callee_token(&mut self, va: u64) -> Result<(&'m str, u32)> {
        self.call_index()?.lookup(va)
    }
    fn call_index(&mut self) -> Result<&il2cpp_code::CallIndex<'m>> {
        if self.call_targets.is_none() {
            self.call_targets = Some(il2cpp_code::CallIndex::build(
                &self.metadata,
                &self.types.pe,
                self.types.arch,
            )?);
        }
        self.call_targets
            .as_ref()
            .context("missing native call index")
    }

    pub fn invoke_static(
        &mut self,
        image: &str,
        ns: &str,
        class: &str,
        method: &str,
        args: &[i32],
    ) -> Result<Option<i32>> {
        let token = self.metadata.static_method_token_with_arity(
            image,
            ns,
            class,
            method,
            args.len().try_into()?,
        )?;
        self.invoke_static_token(image, token, args)
            .with_context(|| format!("{image}!{class}::{method}"))
    }

    /// Invoke an image-local MethodDef, including one of several overloads
    /// with the same arity. Only signatures verified from registration qualify.
    pub fn invoke_static_token(
        &mut self,
        image: &str,
        token: u32,
        args: &[i32],
    ) -> Result<Option<i32>> {
        if let Some(result) = self.unity_api.try_invoke(
            &mut self.unity_objects,
            &self.types,
            &mut self.vm,
            image,
            token,
            args,
        )? {
            return Ok(result);
        }
        if args.is_empty() && self.try_burst_initializer(image, token)? {
            return Ok(None);
        }
        let compiled = self.resolve_token(image, token)?;
        ensure!(
            compiled.signature.parameters.len() == args.len(),
            "IL2CPP argument count mismatch"
        );
        for (ty, arg) in compiled.signature.parameters.iter().zip(args) {
            ensure!(
                *ty != Primitive::Bool || matches!(arg, 0 | 1),
                "noncanonical boolean argument"
            );
        }
        let handle = compiled.method.clone();
        let values: Vec<_> = args.iter().copied().map(Value::I32).collect();
        self.vm
            .invoke(handle, &values)?
            .map(|v| Ok(v.as_i32()?))
            .transpose()
    }

    fn try_burst_initializer(&mut self, image: &str, token: u32) -> Result<bool> {
        if self.types.arch != il2cpp_code::Architecture::Amd64 || self.metadata.version() != 27 {
            return Ok(false);
        }
        let key = (
            image.strip_suffix(".dll").unwrap_or(image).to_string(),
            token,
        );
        if self.methods.contains_key(&key) {
            return Ok(false);
        }
        if !self.burst.cached(&key) {
            let sig = self.types.static_signature(image, token)?;
            if sig.result != Primitive::Void || !sig.parameters.is_empty() {
                return Ok(false);
            }
            let module = match self.modules.entry(key.0.clone()) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => *e.insert(
                    il2cpp_code::module_table(&self.types.pe, self.types.arch, image)?,
                ),
            };
            let (rva, code) = il2cpp_code::method_body(&self.types.pe, module, image, token)?;
            if self.direct.try_initialize(
                &key,
                &self.types,
                module,
                &sig,
                rva,
                code,
                &mut self.burst,
                &mut self.vm,
            )? {
                return Ok(true);
            }
            if !self
                .burst
                .prepare(&key, &self.types, module, &sig, rva, code, &mut self.vm)?
            {
                return Ok(false);
            }
        }
        self.burst.execute(&key, &mut self.vm, &self.types)?;
        Ok(true)
    }

    pub(crate) fn initialize(
        &mut self,
        image: &str,
        ns: &str,
        class: &str,
        name: &str,
    ) -> Result<()> {
        let token = self.metadata.static_method_token(image, ns, class, name)?;
        ensure!(
            self.types.static_signature(image, token)?.result == Primitive::Void,
            "Unity initializer must return void"
        );
        ensure!(
            self.invoke_static_token(image, token, &[])?.is_none(),
            "Unity initializer returned a value"
        );
        Ok(())
    }
}

type ImageDomain<'a> = Domain<'a, 'a>;

struct PlayerImage {
    metadata: Vec<u8>,
    native: Vec<u8>,
}

self_cell::self_cell!(
    struct Resident {
        owner: PlayerImage,
        #[not_covariant]
        dependent: ImageDomain,
    }
);

/// A loaded IL2CPP image with owned original bytes, registration tables and
/// a CLR that persists across calls. Dropping it releases this session.
pub struct LoadedModule(Resident);

impl LoadedModule {
    pub fn load(metadata: Vec<u8>, native: Vec<u8>) -> Result<Self> {
        let resident = Resident::try_new(PlayerImage { metadata, native }, |files| {
            let tables = Metadata::parse(&files.metadata)?;
            Domain::new(&tables, &files.native)
        })?;
        Ok(Self(resident))
    }

    #[cfg(test)]
    pub(crate) fn vector(&self, object: crate::clr::ObjectRef) -> Result<(u32, usize)> {
        self.0.with_dependent(|_, d| d.objects.vector(object))
    }
    #[cfg(test)]
    pub(crate) fn static_reference(&self, owner: u32, field: u32) -> Result<Option<i32>> {
        self.0
            .with_dependent(|_, d| d.objects.static_reference(owner, field))
    }
    #[cfg(test)]
    pub(crate) fn managed_instances(&self, owner: u32) -> Result<Vec<i32>> {
        self.0.with_dependent(|_, d| d.objects.instances(owner))
    }
    #[cfg(test)]
    pub(crate) fn inspect_managed_instance(
        &self,
        handle: i32,
    ) -> Result<crate::managed_objects::InstanceSnapshot> {
        self.0.with_dependent(|_, d| {
            let runtime = d.vm.shared_runtime();
            let clr = runtime.lock()?;
            d.objects.inspect(&clr, handle)
        })
    }
    pub fn shared_runtime(&self) -> crate::clr::SharedRuntime {
        self.0.with_dependent(|_, domain| domain.shared_runtime())
    }

    /// Static delegate published by an IL2CPP initializer, addressed by the
    /// owning global TypeDef row and the original image-local FieldDef token.
    pub fn static_delegate(
        &self,
        owner: u32,
        field: u32,
    ) -> Option<&crate::burst_delegate::StaticDelegate> {
        self.0
            .with_dependent(|_, domain| domain.burst.target(owner, field))
    }

    /// Current value of a generated Burst direct-call static pointer field.
    pub fn direct_static_pointer(&self, owner: u32, field: u32) -> Option<u64> {
        self.0
            .with_dependent(|_, domain| domain.direct.static_pointer(owner, field))
    }

    pub fn burst_compiler(&self) -> Option<&crate::burst_delegate::CompilerState> {
        self.0.with_dependent(|_, domain| domain.burst.compiler())
    }

    /// Set the effective pipeline selected by the original quality and graphics settings.
    /// None represents an explicitly empty serialized PPtr; before this call
    /// the installed player's pipeline selection is unknown.
    pub fn set_render_pipeline(
        &mut self,
        asset: Option<crate::unity_objects::RenderPipelineAsset>,
    ) -> Result<()> {
        self.0
            .with_dependent_mut(|_, d| d.unity_objects.set_pipeline(&d.types, asset))
    }
    pub fn set_xr_displays(
        &mut self,
        displays: Vec<crate::unity_objects::XrDisplay>,
    ) -> Result<()> {
        self.0
            .with_dependent_mut(|_, d| d.unity_objects.set_displays(displays))
    }
    /// None until HDRP's XRSystem static display list is constructed.
    pub fn xr_display_list(&self) -> Option<&[u64]> {
        self.0.with_dependent(|_, d| {
            d.unity_objects
                .hdrp
                .as_ref()
                .map(|s| s.display_list.as_slice())
        })
    }
    pub fn xr_displays(&self) -> &[crate::unity_objects::XrDisplay] {
        self.0.with_dependent(|_, d| d.unity_objects.displays())
    }
    pub fn compiled_count(&self) -> usize {
        self.0.with_dependent(|_, domain| domain.compiled_count())
    }

    pub fn invoke_static(
        &mut self,
        image: &str,
        ns: &str,
        class: &str,
        method: &str,
        args: &[i32],
    ) -> Result<Option<i32>> {
        self.0
            .with_dependent_mut(|_, domain| domain.invoke_static(image, ns, class, method, args))
    }

    pub fn invoke_static_token(
        &mut self,
        image: &str,
        token: u32,
        args: &[i32],
    ) -> Result<Option<i32>> {
        self.0
            .with_dependent_mut(|_, domain| domain.invoke_static_token(image, token, args))
    }

    pub fn initialize(&mut self, image: &str, ns: &str, class: &str, name: &str) -> Result<()> {
        self.0
            .with_dependent_mut(|_, domain| domain.initialize(image, ns, class, name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn conditional_metadata_calls_from_an_unrelated_assembly_publish_only_when_reached()
    -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let mut image = fs::read(root.join("GameAssembly.dll"))?;
        let metadata =
            fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        // Substitute only this test caller in memory. The helper, method and
        // type tables, and encoded target slot come from the unmodified PE.
        let entry = 0x8186a0;
        let slot = 0x34aec98;
        let guard = 0x3514549;
        let pe = crysirror_resource::pe::PeData::parse_with_file_limit(
            &image,
            il2cpp_code::PLAYER_IMAGE_LIMIT,
        )?;
        let sec = pe
            .sections()
            .iter()
            .find(|s| il2cpp_code::within_section(s, entry, 60))
            .context("caller section")?;
        let start = (sec.file_offset + entry - sec.rva) as usize;
        let mut bytes = vec![0x48, 0x83, 0xec, 40];
        let rel = |body: &mut Vec<u8>, op: &[u8], dest: u32, suffix: &[u8]| {
            body.extend(op);
            let next = entry + body.len() as u32 + 4 + suffix.len() as u32;
            body.extend(dest.wrapping_sub(next).to_le_bytes());
            body.extend(suffix);
        };
        rel(&mut bytes, &[0x80, 0x3d], guard, &[0]);
        bytes.extend([0x75, 12]);
        rel(&mut bytes, &[0xc6, 5], guard, &[1]);
        bytes.extend([0x48, 0x83, 0xc4, 40, 0xc3]);
        rel(&mut bytes, &[0x48, 0x8d, 0x0d], slot, &[]);
        rel(&mut bytes, &[0xe8], 0x384930, &[]);
        bytes.extend([0x48, 0x83, 0xc4, 40, 0xc3]);
        image[start..start + bytes.len()].copy_from_slice(&bytes);
        let mut player = LoadedModule::load(metadata, image)?;
        let read = |module: &LoadedModule| {
            module
                .0
                .with_dependent(|_, d| d.burst.metadata().resolved_slot(slot))
        };
        let invoke = |module: &mut LoadedModule| {
            module.invoke_static_token(
                "Unity.RenderPipelines.HighDefinition.Runtime",
                0x060010b7,
                &[],
            )
        };
        invoke(&mut player)?;
        assert_eq!(read(&player), None);
        invoke(&mut player)?;
        let published = read(&player).context("helper did not publish")?;
        invoke(&mut player)?;
        assert_eq!(read(&player), Some(published));
        player.0.with_dependent(|_, d| -> Result<()> {
            ensure!(
                d.burst.metadata().lookup(published)?.identity
                    == crate::UsageIdentity::Class { type_def: 10328 },
                "wrong metadata identity"
            );
            Ok(())
        })?;
        Ok(())
    }

    #[test]
    #[ignore = "requires ROOM_GIRL_ROOT"]
    fn installed_methods_lift_on_first_call_and_execute_in_clr() -> Result<()> {
        let root = PathBuf::from(std::env::var_os("ROOM_GIRL_ROOT").context("ROOM_GIRL_ROOT")?);
        let image = fs::read(root.join("GameAssembly.dll"))?;
        let bytes = fs::read(root.join("RoomGirl_Data/il2cpp_data/Metadata/global-metadata.dat"))?;
        let mut domain = LoadedModule::load(bytes, image)?;
        assert_eq!(domain.compiled_count(), 0);
        for (a, b) in [(7i32, 11i32), (-1, 0), (i32::MAX, i32::MIN)] {
            assert_eq!(
                domain.invoke_static("mscorlib", "System", "Array", "CombineHashCodes", &[a, b])?,
                Some(a.wrapping_mul(33) ^ b)
            );
        }
        assert_eq!(
            domain.invoke_static_token("mscorlib.dll", 0x0600039c, &[2, 3])?,
            Some(65)
        );
        assert!(
            domain
                .invoke_static_token("mscorlib.dll", 0x0600039c, &[2])
                .is_err()
        );
        assert_eq!(domain.compiled_count(), 1);
        assert_eq!(
            domain.invoke_static(
                "Unity.Collections",
                "Unity.Collections",
                "CollectionHelper",
                "AssumePositive",
                &[41]
            )?,
            Some(41)
        );
        assert_eq!(domain.compiled_count(), 2);
        assert!(domain.burst_compiler().is_none());
        assert!(domain.static_delegate(10328, 0x040001f8).is_none());
        domain.initialize(
            "Unity.Collections",
            "Unity.Collections",
            "xxHash3",
            "Initialize",
        )?;
        let original64 = domain
            .static_delegate(10328, 0x040001f8)
            .cloned()
            .context("missing Hash64 delegate")?;
        let original128 = domain
            .static_delegate(10328, 0x040001f9)
            .cloned()
            .context("missing Hash128 delegate")?;
        assert_eq!(
            (
                original64.image.as_str(),
                original64.token,
                original64.delegate_class
            ),
            ("Unity.Collections.dll", 0x060000bf, 10322)
        );
        assert_eq!(
            (
                original128.image.as_str(),
                original128.token,
                original128.delegate_class
            ),
            ("Unity.Collections.dll", 0x060000c0, 10323)
        );
        let compiler = domain.burst_compiler().context("missing Burst compiler")?;
        assert!(
            compiler.force_disable_compilation
                && compiler.is_global
                && compiler.enable_safety_checks
        );
        assert!(!compiler.enable_compilation && !compiler.job_compiler_enabled);
        assert_eq!(compiler.dummy_method_token, 0x06000010);
        assert_eq!(
            domain.invoke_static_token("Unity.Collections.dll", 0x060000be, &[])?,
            None
        );
        assert_eq!(domain.static_delegate(10328, 0x040001f8), Some(&original64));
        assert_eq!(
            domain.static_delegate(10328, 0x040001f9),
            Some(&original128)
        );
        assert_eq!(domain.compiled_count(), 3);
        Ok(())
    }
}
