//! PE native-code policy and checked debug-directory access.
//!
//! This module never maps executable memory. ReadyToRun may be used only as a
//! container for its retained CLI metadata and IL; native-only and mixed-mode
//! images require an engine which this runtime does not provide.
use super::Assembly;
use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeImageKind {
    Il,
    ReadyToRun {
        major: u16,
        minor: u16,
        flags: u32,
        sections: u32,
    },
    MixedMode,
    UnknownManagedNative,
    UnmanagedPe,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeImageInfo {
    pub kind: NativeImageKind,
    pub machine: u16,
    pub pe_magic: u16,
    pub cli_flags: u32,
    pub native_entry_point: bool,
    pub managed_native_rva: u32,
    pub managed_native_size: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NativeImagePolicy {
    /// Accept only an IL image, even if a native image also retains IL.
    RejectNative,
    /// Ignore recognized ReadyToRun code and interpret retained IL.
    #[default]
    IlFallback,
}

impl NativeImageInfo {
    pub fn enforce(&self, policy: NativeImagePolicy) -> Result<()> {
        match (&self.kind, policy, self.native_entry_point) {
            (NativeImageKind::Il, _, false) => Ok(()),
            (NativeImageKind::ReadyToRun { .. }, NativeImagePolicy::IlFallback, false) => Ok(()),
            _ => Err(Error::Unsupported(format!(
                "native-image policy {policy:?} rejects {:?} (native entry point: {}); no native image code is executed",
                self.kind, self.native_entry_point
            ))),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeViewRecord {
    pub content_id: [u8; 20],
    pub age: u32,
    pub portable: bool,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdbChecksum {
    pub algorithm: String,
    pub checksum: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DebugDirectory {
    pub code_view: Option<CodeViewRecord>,
    pub checksum: Option<PdbChecksum>,
    /// Raw MPDB header and DEFLATE payload, bounded by the PE section.
    pub embedded_portable_pdb: Option<Vec<u8>>,
    pub deterministic: bool,
}

fn bad(message: &str) -> Error {
    Error::BadImage(format!("PE directory: {message}"))
}
fn bytes(data: &[u8], at: usize, length: usize) -> Result<&[u8]> {
    data.get(
        at..at
            .checked_add(length)
            .ok_or_else(|| bad("offset overflow"))?,
    )
    .ok_or_else(|| bad("truncated range"))
}
fn u16_at(data: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(bytes(data, at, 2)?.try_into().unwrap()))
}
fn u32_at(data: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(bytes(data, at, 4)?.try_into().unwrap()))
}
struct Pe<'a> {
    image: &'a [u8],
    optional: &'a [u8],
    sections: &'a [u8],
    directories: usize,
    directory_count: usize,
    headers: u32,
    machine: u16,
    magic: u16,
}
impl<'a> Pe<'a> {
    fn parse(image: &'a [u8]) -> Result<Self> {
        if bytes(image, 0, 2)? != b"MZ" {
            return Err(bad("missing DOS signature"));
        }
        let pe = u32_at(image, 0x3c)? as usize;
        if bytes(image, pe, 4)? != b"PE\0\0" {
            return Err(bad("missing PE signature"));
        }
        let coff = bytes(
            image,
            pe.checked_add(4).ok_or_else(|| bad("offset overflow"))?,
            20,
        )?;
        let count = u16_at(coff, 2)? as usize;
        if count > 4096 {
            return Err(Error::ResourceLimit(
                "PE section count exceeds directory inspection budget".into(),
            ));
        }
        let optional_size = u16_at(coff, 16)? as usize;
        let optional_at = pe.checked_add(24).ok_or_else(|| bad("offset overflow"))?;
        let optional = bytes(image, optional_at, optional_size)?;
        let magic = u16_at(optional, 0)?;
        let (number_at, directories) = match magic {
            0x10b => (92, 96),
            0x20b => (108, 112),
            _ => return Err(bad("unsupported optional header")),
        };
        let directory_count = u32_at(optional, number_at)? as usize;
        bytes(
            optional,
            directories,
            directory_count
                .checked_mul(8)
                .ok_or_else(|| bad("directory overflow"))?,
        )?;
        let sections = bytes(
            image,
            optional_at
                .checked_add(optional_size)
                .ok_or_else(|| bad("offset overflow"))?,
            count * 40,
        )?;
        let headers = u32_at(optional, 60)?;
        bytes(image, 0, headers as usize)?;
        Ok(Self {
            image,
            optional,
            sections,
            directories,
            directory_count,
            headers,
            machine: u16_at(coff, 0)?,
            magic,
        })
    }
    fn directory(&self, index: usize) -> Result<(u32, u32)> {
        if index >= self.directory_count {
            return Ok((0, 0));
        }
        let at = self.directories + index * 8;
        let pair = (u32_at(self.optional, at)?, u32_at(self.optional, at + 4)?);
        if (pair.0 == 0) != (pair.1 == 0) {
            return Err(bad("inconsistent directory RVA and size"));
        }
        Ok(pair)
    }
    fn rva(&self, rva: u32, size: u32) -> Result<&'a [u8]> {
        let end = rva.checked_add(size).ok_or_else(|| bad("RVA overflow"))?;
        if end <= self.headers {
            return bytes(self.image, rva as usize, size as usize);
        }
        let mut result = None;
        for section in self.sections.chunks_exact(40) {
            let start = u32_at(section, 12)?;
            let length = u32_at(section, 16)?;
            if rva >= start
                && end
                    <= start
                        .checked_add(length)
                        .ok_or_else(|| bad("section overflow"))?
            {
                if result.is_some() {
                    return Err(bad("ambiguous overlapping RVA sections"));
                }
                let offset = u32_at(section, 20)?
                    .checked_add(rva - start)
                    .ok_or_else(|| bad("file offset overflow"))?;
                result = Some(bytes(self.image, offset as usize, size as usize)?);
            }
        }
        result.ok_or_else(|| bad("RVA has no file-backed section"))
    }
}

/// Classify a PE without executing or loading it. Native ELF/Mach-O files are
/// not PE images and fail this parser instead of being called managed images.
pub fn inspect_native_image(image: &[u8]) -> Result<NativeImageInfo> {
    let pe = Pe::parse(image)?;
    let mut info = NativeImageInfo {
        kind: NativeImageKind::UnmanagedPe,
        machine: pe.machine,
        pe_magic: pe.magic,
        cli_flags: 0,
        native_entry_point: false,
        managed_native_rva: 0,
        managed_native_size: 0,
    };
    let (rva, size) = pe.directory(14)?;
    if rva == 0 {
        return Ok(info);
    }
    if size < 72 {
        return Err(bad("CLI header is too small"));
    }
    let cli = pe.rva(rva, size)?;
    if u32_at(cli, 0)? < 72 {
        return Err(bad("CLI header cb is too small"));
    }
    info.cli_flags = u32_at(cli, 16)?;
    info.native_entry_point = info.cli_flags & 0x10 != 0;
    info.managed_native_rva = u32_at(cli, 64)?;
    info.managed_native_size = u32_at(cli, 68)?;
    if (info.managed_native_rva == 0) != (info.managed_native_size == 0) {
        return Err(bad("inconsistent managed native header"));
    }
    info.kind = if info.managed_native_rva != 0 {
        let header = pe.rva(info.managed_native_rva, info.managed_native_size)?;
        if header.starts_with(b"RTR\0") {
            if header.len() < 16 {
                return Err(bad("truncated ReadyToRun header"));
            }
            let sections = u32_at(header, 12)?;
            if sections > 4096 {
                return Err(Error::ResourceLimit(
                    "ReadyToRun section count exceeds inspection budget".into(),
                ));
            }
            let entry_size = 12;
            bytes(
                header,
                16,
                (sections as usize)
                    .checked_mul(entry_size)
                    .ok_or_else(|| bad("ReadyToRun sections overflow"))?,
            )?;
            for entry in header[16..16 + sections as usize * entry_size].chunks_exact(entry_size) {
                let section_rva = u32_at(entry, 4)?;
                let section_size = u32_at(entry, 8)?;
                if section_size != 0 {
                    pe.rva(section_rva, section_size)?;
                }
            }
            NativeImageKind::ReadyToRun {
                major: u16_at(header, 4)?,
                minor: u16_at(header, 6)?,
                flags: u32_at(header, 8)?,
                sections,
            }
        } else {
            NativeImageKind::UnknownManagedNative
        }
    } else if info.cli_flags & 1 == 0 || info.native_entry_point {
        NativeImageKind::MixedMode
    } else {
        NativeImageKind::Il
    };
    Ok(info)
}

impl Assembly {
    pub fn native_image_info(&self) -> Result<NativeImageInfo> {
        inspect_native_image(&self.image)
    }
    /// Parse only file-backed records. Symbol paths are data, never filesystem
    /// authority; no path from an image is opened by this method.
    pub fn debug_directory(&self) -> Result<DebugDirectory> {
        let pe = Pe::parse(&self.image)?;
        let (rva, size) = pe.directory(6)?;
        let mut result = DebugDirectory::default();
        if rva == 0 {
            return Ok(result);
        }
        if size % 28 != 0 {
            return Err(bad("debug directory size is not a multiple of 28"));
        }
        if size / 28 > 4096 {
            return Err(Error::ResourceLimit(
                "PE debug record count exceeds inspection budget".into(),
            ));
        }
        for record in pe.rva(rva, size)?.chunks_exact(28) {
            if u32_at(record, 0)? != 0 {
                return Err(bad("reserved debug-directory field is nonzero"));
            }
            let stamp = u32_at(record, 4)?;
            let major = u16_at(record, 8)?;
            let minor = u16_at(record, 10)?;
            let kind = u32_at(record, 12)?;
            let count = u32_at(record, 16)?;
            let payload_rva = u32_at(record, 20)?;
            let offset = u32_at(record, 24)?;
            let payload = bytes(&self.image, offset as usize, count as usize)?;
            if payload_rva != 0 && pe.rva(payload_rva, count)? != payload {
                return Err(bad("debug record RVA and file offset disagree"));
            }
            match kind {
                2 => {
                    if result.code_view.is_some() {
                        return Err(bad("duplicate CodeView record"));
                    }
                    if !payload.starts_with(b"RSDS") {
                        return Err(Error::Unsupported(
                            "only RSDS CodeView records are supported".into(),
                        ));
                    }
                    let mut content_id = [0; 20];
                    content_id[..16].copy_from_slice(bytes(payload, 4, 16)?);
                    content_id[16..].copy_from_slice(&stamp.to_le_bytes());
                    let age = u32_at(payload, 20)?;
                    let name = payload
                        .get(24..)
                        .ok_or_else(|| bad("truncated CodeView path"))?;
                    let terminator = name
                        .iter()
                        .position(|b| *b == 0)
                        .ok_or_else(|| bad("unterminated CodeView path"))?;
                    if name[terminator + 1..].iter().any(|b| *b != 0) {
                        return Err(bad("trailing CodeView path data"));
                    }
                    let path = std::str::from_utf8(&name[..terminator])
                        .map_err(|_| bad("non UTF-8 CodeView path"))?
                        .to_string();
                    let portable = minor == 0x504d;
                    if portable && age != 1 {
                        return Err(bad("Portable PDB CodeView age must be one"));
                    }
                    result.code_view = Some(CodeViewRecord {
                        content_id,
                        age,
                        portable,
                        path,
                    });
                }
                16 => {
                    if count != 0 {
                        return Err(bad("deterministic debug record must be empty"));
                    }
                    result.deterministic = true;
                }
                17 => {
                    if result.embedded_portable_pdb.is_some() {
                        return Err(bad("duplicate embedded PDB"));
                    }
                    if major < 0x100
                        || minor != 0x100
                        || !payload.starts_with(b"MPDB")
                        || payload.len() < 8
                    {
                        return Err(bad("unsupported embedded Portable PDB header"));
                    }
                    result.embedded_portable_pdb = Some(payload.to_vec());
                }
                19 => {
                    if result.checksum.is_some() {
                        return Err(bad("duplicate PDB checksum"));
                    }
                    let at = payload
                        .iter()
                        .position(|b| *b == 0)
                        .ok_or_else(|| bad("unterminated PDB checksum algorithm"))?;
                    let algorithm = std::str::from_utf8(&payload[..at])
                        .map_err(|_| bad("non UTF-8 checksum algorithm"))?
                        .to_string();
                    let checksum = payload[at + 1..].to_vec();
                    if algorithm.is_empty() || checksum.is_empty() {
                        return Err(bad("empty PDB checksum"));
                    }
                    result.checksum = Some(PdbChecksum {
                        algorithm,
                        checksum,
                    });
                }
                _ => (),
            }
        }
        Ok(result)
    }
}
