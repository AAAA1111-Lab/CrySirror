//! ECMA-335 File and ManifestResource records and bounded embedded payloads.
//! A metadata filename is never treated as a trusted host filesystem origin.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssemblyFile {
    pub token: u32,
    /// FileAttributes: zero means metadata; bit zero means no metadata.
    pub flags: u32,
    pub name: String,
    pub hash_value: Vec<u8>,
}

impl AssemblyFile {
    pub fn contains_metadata(&self) -> bool {
        self.flags & 1 == 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestResource {
    pub token: u32,
    pub offset: u32,
    /// ManifestResourceAttributes: Public (1) or Private (2).
    pub flags: u32,
    pub name: String,
    /// Zero for embedded data; otherwise a validated File or AssemblyRef token.
    pub implementation: u32,
}

impl ManifestResource {
    pub fn is_public(&self) -> bool {
        self.flags == 1
    }

    pub fn is_embedded(&self) -> bool {
        self.implementation == 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResourceDirectory {
    pub rva: u32,
    pub size: u32,
}

impl Assembly {
    /// Validate explicitly supplied File contents. No metadata filename is
    /// interpreted as a host path. SHA-1 is the selected CLI file-hash profile;
    /// other nonempty digest algorithms are rejected rather than ignored.
    pub fn validate_resource_file_contents(&self, token: u32, bytes: &[u8]) -> Result<()> {
        let file = self.assembly_file(token)?;
        if file.hash_value.is_empty() {
            return Ok(());
        }
        match self.hash_algorithm {
            0x8004 => {
                if file.hash_value.as_slice() != super::framework::sha1(bytes) {
                    return Err(bad("registered resource File SHA-1 digest mismatch"));
                }
                Ok(())
            }
            algorithm => Err(Error::Unsupported(format!(
                "resource File hash algorithm 0x{algorithm:08x}; only SHA-1 digests are implemented"
            ))),
        }
    }

    pub fn assembly_file(&self, token: u32) -> Result<&AssemblyFile> {
        self.files
            .get(token_index(token, 0x26, self.files.len())?)
            .ok_or_else(|| bad("File token outside table"))
    }

    pub fn manifest_resource(&self, token: u32) -> Result<&ManifestResource> {
        self.manifest_resources
            .get(token_index(token, 0x28, self.manifest_resources.len())?)
            .ok_or_else(|| bad("ManifestResource token outside table"))
    }

    /// Return embedded bytes excluding the four-byte CLI length prefix.
    /// External File and AssemblyRef records return None; this accessor neither
    /// resolves dependencies nor reads the filesystem. All arithmetic and both
    /// the directory and payload extents are checked before exposing a slice.
    pub fn manifest_resource_bytes(&self, token: u32) -> Result<Option<&[u8]>> {
        let resource = self.manifest_resource(token)?;
        if !resource.is_embedded() {
            return Ok(None);
        }
        if self.managed_resources.rva == 0 || self.managed_resources.size == 0 {
            return Err(bad("embedded resource has no CLI resource directory"));
        }
        let directory = self.rva_bytes(
            self.managed_resources.rva,
            self.managed_resources.size as usize,
        )?;
        let offset = resource.offset as usize;
        let data_start = offset
            .checked_add(4)
            .ok_or_else(|| bad("resource prefix offset overflow"))?;
        let prefix = directory
            .get(offset..data_start)
            .ok_or_else(|| bad("resource length prefix outside CLI resource directory"))?;
        let length = u32::from_le_bytes(prefix.try_into().unwrap()) as usize;
        let data_end = data_start
            .checked_add(length)
            .ok_or_else(|| bad("resource payload length overflow"))?;
        let bytes = directory
            .get(data_start..data_end)
            .ok_or_else(|| bad("resource payload outside CLI resource directory"))?;
        Ok(Some(bytes))
    }
}
