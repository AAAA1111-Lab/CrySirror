use super::*;

/// Explicit, immutable host registration; there are no managed references here.
/// The registry moves with RuntimeDomain and releases its images with the domain.
#[derive(Default)]
pub(crate) struct AssemblyResourceRegistry {
    pub(super) files: HashMap<(usize, u32), ResourceFileContents>,
}

pub(super) enum ResourceFileContents {
    Bytes(Arc<[u8]>),
    Module(Arc<Assembly>),
}

impl Runtime {
    pub(in crate::runtime) fn release_assembly_resources(&mut self, retired: &HashSet<usize>) {
        self.assembly_resource_registry.files.retain(|(assembly, _), _| !retired.contains(assembly));
    }

    /// Register contents for one exact File row before managed execution starts.
    /// This operation never opens a filesystem path. Metadata files must be real
    /// matching netmodules; no executable module types are added to the domain.
    /// Registrations are immutable and retained until this runtime domain closes.
    pub fn register_assembly_resource_file(
        &mut self,
        assembly: usize,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<()> {
        if self.binding_frozen {
            return Err(Error::Host(
                "resource files must be registered before managed execution freezes binding".into(),
            ));
        }
        let image = self.assembly(assembly)?;
        let file = image
            .files
            .iter()
            .find(|file| file.name == file_name)
            .ok_or_else(|| {
                Error::TypeLoad(format!(
                    "assembly has no exact resource File row named '{file_name}'"
                ))
            })?;
        let key = (assembly, file.token);
        if self.assembly_resource_registry.files.contains_key(&key) {
            return Err(Error::Host(
                "resource File contents are immutable and already registered".into(),
            ));
        }
        image.validate_resource_file_contents(file.token, bytes)?;
        if image
            .files
            .iter()
            .filter(|candidate| candidate.name == file_name)
            .count()
            != 1
        {
            return Err(Error::BadImage(
                "ambiguous duplicate resource File name".into(),
            ));
        }
        let contents = if file.contains_metadata() {
            let module = Assembly::parse(bytes)?;
            if module.has_assembly_manifest || module.module_name != file.name {
                return Err(Error::BadImage("registered resource netmodule must have the exact File name and no Assembly row".into()));
            }
            for entry in image
                .manifest_resources
                .iter()
                .filter(|entry| entry.implementation == file.token)
            {
                let target = module
                    .manifest_resources
                    .iter()
                    .find(|candidate| candidate.name == entry.name)
                    .ok_or_else(|| {
                        Error::BadImage(format!(
                            "registered netmodule has no resource named '{}'",
                            entry.name
                        ))
                    })?;
                if entry.offset != target.offset {
                    return Err(Error::BadImage(
                        "resource File offset differs from registered netmodule resource offset"
                            .into(),
                    ));
                }
                if module.manifest_resource_bytes(target.token)?.is_none() {
                    return Err(Error::Unsupported(
                        "nested external-resource forwarding inside a registered netmodule".into(),
                    ));
                }
            }
            ResourceFileContents::Module(Arc::new(module))
        } else {
            if image
                .manifest_resources
                .iter()
                .any(|entry| entry.implementation == file.token && entry.offset != 0)
            {
                return Err(Error::Unsupported(
                    "nonzero offsets into linked raw resource Files are not a verified profile"
                        .into(),
                ));
            }
            ResourceFileContents::Bytes(Arc::from(bytes))
        };
        self.assembly_resource_registry.files.insert(key, contents);
        Ok(())
    }

    pub(super) fn resource_image_bytes(&self, resource: ResolvedResource) -> Result<&[u8]> {
        let image = self.assembly(resource.assembly)?;
        let entry = image.manifest_resource(resource.token)?;
        if let Some(bytes) = image.manifest_resource_bytes(resource.token)? {
            return Ok(bytes);
        }
        if entry.implementation >> 24 != 0x26 {
            return Err(invalid("resource forwarding was not resolved"));
        }
        match self.assembly_resource_registry.files.get(&(resource.assembly, entry.implementation)) {
            Some(ResourceFileContents::Bytes(bytes)) => Ok(bytes),
            Some(ResourceFileContents::Module(module)) => {
                let target = module.manifest_resources.iter().find(|candidate| candidate.name == entry.name)
                    .ok_or_else(|| invalid("registered netmodule resource disappeared"))?;
                module.manifest_resource_bytes(target.token)?.ok_or_else(|| invalid("registered module payload is not embedded"))
            }
            None => Err(Error::Unsupported("linked File/netmodule resource streams require explicit register_assembly_resource_file host contents; no path is inferred".into())),
        }
    }

    pub(crate) fn resource_bytes_for_name(
        &self,
        assembly: usize,
        name: &str,
    ) -> Result<Option<&[u8]>> {
        let name = Self::resource_lookup_name(&name.encode_utf16().collect::<Vec<_>>())?;
        match self.resolve_manifest_resource(assembly, &name)? {
            Some(resource) => Ok(Some(self.resource_image_bytes(resource)?)),
            None => Ok(None),
        }
    }
}
