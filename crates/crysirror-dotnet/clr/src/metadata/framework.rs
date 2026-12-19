//! Assembly identity and declared target-framework metadata.
//!
//! A metadata version such as `v4.0.30319` is not a .NET target framework.
//! None of the information here asserts that this interpreter implements the
//! framework or can execute all assemblies that declare it.

use std::fmt;

use super::signature::Reader;
use super::{bad, Assembly, AssemblyReference, CustomAttribute, MemberRefSig, TypeSig};
use crate::Result;

/// A canonical metadata identity, suitable for exact binding keys.
/// Name and culture are ASCII-case-normalized; the original text remains in
/// Assembly/AssemblyReference. Computing a token is not signature verification.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AssemblyIdentity {
    pub name: String,
    pub version: [u16; 4],
    pub culture: String,
    pub public_key_token: Option<[u8; 8]>,
    /// AssemblyFlags content-type bits (0x0e00), including WindowsRuntime.
    pub content_type: u32,
}

impl fmt::Display for AssemblyIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}, Version={}.{}.{}.{}, Culture={}, PublicKeyToken=",
            self.name,
            self.version[0],
            self.version[1],
            self.version[2],
            self.version[3],
            if self.culture.is_empty() {
                "neutral"
            } else {
                &self.culture
            }
        )?;
        if let Some(token) = self.public_key_token {
            for byte in token {
                write!(f, "{byte:02x}")?;
            }
        } else {
            f.write_str("null")?;
        }
        if self.content_type == 0x0200 {
            f.write_str(", ContentType=WindowsRuntime")?;
        } else if self.content_type != 0 {
            write!(f, ", ContentType=0x{:04x}", self.content_type)?;
        }
        Ok(())
    }
}

fn identity(
    name: &str,
    version: [u16; 4],
    culture: &str,
    token: Option<[u8; 8]>,
    flags: u32,
) -> Result<AssemblyIdentity> {
    if name.is_empty() || name.chars().any(|c| c == '\0' || c == '/' || c == '\\') {
        return Err(bad("invalid assembly simple name"));
    }
    Ok(AssemblyIdentity {
        name: name.to_ascii_lowercase(),
        version,
        culture: if culture.eq_ignore_ascii_case("neutral") {
            String::new()
        } else {
            culture.to_ascii_lowercase()
        },
        public_key_token: token,
        content_type: flags & 0x0e00,
    })
}

fn checked_public_key(key: &[u8]) -> Result<[u8; 8]> {
    if key.len() < 12 {
        return Err(bad("strong-name public key header is truncated"));
    }
    let size = u32::from_le_bytes([key[8], key[9], key[10], key[11]]) as usize;
    if size == 0 || size.checked_add(12) != Some(key.len()) {
        return Err(bad(
            "strong-name public key length does not match its header",
        ));
    }
    Ok(public_key_token(key))
}

impl AssemblyReference {
    pub fn identity(&self) -> Result<AssemblyIdentity> {
        let token = if self.flags & 1 != 0 {
            Some(checked_public_key(&self.public_key_or_token)?)
        } else if self.public_key_or_token.is_empty() {
            None
        } else {
            Some(
                self.public_key_or_token
                    .as_slice()
                    .try_into()
                    .map_err(|_| {
                        bad("AssemblyRef public-key token must contain exactly eight bytes")
                    })?,
            )
        };
        identity(&self.name, self.version, &self.culture, token, self.flags)
    }
}

impl Assembly {
    pub fn identity(&self) -> Result<AssemblyIdentity> {
        if !self.has_assembly_manifest {
            return Err(bad("a standalone netmodule has no assembly identity"));
        }
        let token = if self.public_key.is_empty() {
            if self.flags & 1 != 0 {
                return Err(bad("Assembly PublicKey flag has no public key"));
            }
            None
        } else {
            if self.flags & 1 == 0 {
                return Err(bad("Assembly public key requires the PublicKey flag"));
            }
            Some(checked_public_key(&self.public_key)?)
        };
        identity(&self.name, self.version, &self.culture, token, self.flags)
    }
}

/// Compute the CLR strong-name token: the reversed final eight SHA-1 bytes.
/// This utility hashes the supplied public-key blob; it does not authenticate
/// an assembly, validate an RSA signature, or establish trust.
pub fn public_key_token(public_key: &[u8]) -> [u8; 8] {
    let digest = sha1(public_key);
    std::array::from_fn(|index| digest[19 - index])
}

impl Assembly {
    /// Identify the exact original shared compact desktop corlib (true),
    /// or the exact System / System.Xml images (false) of Unity 3.0/3.1.
    /// No name-based fallback or signing exception is established here.
    pub(crate) fn original_unity3_compact_role(&self) -> Option<bool> {
        if self.version != [2, 0, 5, 0]
            || self.flags != 1
            || !self.culture.is_empty()
            || self.pe_machine != 0x014c
            || self.pe_magic != 0x010b
            || self.metadata_version != "v2.0.50727"
        {
            return None;
        }
        let (core, expected) = match (self.name.as_str(), self.module_name.as_str(), self.image.len()) {
            ("mscorlib", "mscorlib.dll", 2_495_488) => (true, [
                0xf3, 0x55, 0x59, 0x79, 0xe7, 0xe2, 0x16, 0x51, 0x9d, 0xf3,
                0x48, 0xdf, 0xf9, 0x8f, 0x4d, 0x57, 0x2b, 0x5d, 0x6c, 0x94,
            ]),
            ("System", "System.dll", 1_068_544) => (false, [
                0xbe, 0x19, 0x57, 0x51, 0x43, 0x11, 0x3b, 0x95, 0xf2, 0x73,
                0x9f, 0x4d, 0xd9, 0xc3, 0xe3, 0x57, 0x1b, 0x00, 0x37, 0xd7,
            ]),
            ("System.Xml", "System.Xml.dll", 1_232_384) => (false, [
                0x26, 0x94, 0xb4, 0x4c, 0x4b, 0x3b, 0x56, 0x87, 0x4e, 0xd0,
                0xcc, 0xbe, 0x73, 0x6c, 0xd1, 0x52, 0x4f, 0x91, 0x31, 0x36,
            ]),
            _ => return None,
        };
        (sha1(&self.image) == expected).then_some(core)
    }
}

pub(super) fn sha1(input: &[u8]) -> [u8; 20] {
    fn block(state: &mut [u32; 5], bytes: &[u8]) {
        let mut words = [0u32; 80];
        for (index, chunk) in bytes.chunks_exact(4).enumerate() {
            words[index] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for index in 16..80 {
            words[index] =
                (words[index - 3] ^ words[index - 8] ^ words[index - 14] ^ words[index - 16])
                    .rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = *state;
        for (index, word) in words.into_iter().enumerate() {
            let (function, constant) = match index {
                0..=19 => ((b & c) | (!b & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(function)
                .wrapping_add(e)
                .wrapping_add(constant)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }
        for (target, value) in state.iter_mut().zip([a, b, c, d, e]) {
            *target = target.wrapping_add(value);
        }
    }
    let mut state = [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    let mut chunks = input.chunks_exact(64);
    for bytes in &mut chunks {
        block(&mut state, bytes);
    }
    let remainder = chunks.remainder();
    let mut padding = [0u8; 128];
    padding[..remainder.len()].copy_from_slice(remainder);
    padding[remainder.len()] = 0x80;
    let size = if remainder.len() < 56 { 64 } else { 128 };
    padding[size - 8..size].copy_from_slice(&(input.len() as u64).wrapping_mul(8).to_be_bytes());
    for bytes in padding[..size].chunks_exact(64) {
        block(&mut state, bytes);
    }
    let mut result = [0u8; 20];
    for (bytes, word) in result.chunks_exact_mut(4).zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    result
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameworkFamily {
    NetFramework,
    NetCoreApp,
    NetStandard,
    Silverlight,
    Portable,
    Unity,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FrameworkVersion {
    pub major: u32,
    pub minor: u32,
    pub build: Option<u32>,
    pub revision: Option<u32>,
}

impl FrameworkVersion {
    pub fn parse(text: &str) -> Result<Self> {
        let text = text
            .strip_prefix('v')
            .or_else(|| text.strip_prefix('V'))
            .unwrap_or(text);
        let components = text.split('.').collect::<Vec<_>>();
        if !(2..=4).contains(&components.len()) {
            return Err(bad("framework version requires two to four components"));
        }
        let numbers = components
            .iter()
            .map(|component| {
                if component.is_empty() || !component.bytes().all(|c| c.is_ascii_digit()) {
                    return Err(bad("invalid framework version component"));
                }
                let value = component
                    .parse::<u32>()
                    .map_err(|_| bad("framework version component overflow"))?;
                if value > i32::MAX as u32 {
                    return Err(bad(
                        "framework version component exceeds System.Version range",
                    ));
                }
                Ok(value)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            major: numbers[0],
            minor: numbers[1],
            build: numbers.get(2).copied(),
            revision: numbers.get(3).copied(),
        })
    }
}

impl fmt::Display for FrameworkVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)?;
        if let Some(build) = self.build {
            write!(f, ".{build}")?;
        }
        if let Some(revision) = self.revision {
            write!(f, ".{revision}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetFramework {
    pub raw: String,
    pub identifier: String,
    pub family: FrameworkFamily,
    pub version: FrameworkVersion,
    pub profile: Option<String>,
    pub display_name: Option<String>,
}

/// The actual TargetFrameworkAttribute constructor/property strings, without
/// interpreting a framework moniker. A null constructor argument remains a
/// structurally valid custom-attribute value; constructing the attribute throws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetFrameworkDeclaration {
    pub framework_name: Option<String>,
    pub display_name: Option<String>,
}

impl TargetFramework {
    pub fn parse(raw: &str) -> Result<Self> {
        let parts = raw.split(',').map(str::trim).collect::<Vec<_>>();
        if !(2..=3).contains(&parts.len()) || parts[0].is_empty() || raw.contains('\0') {
            return Err(bad("invalid target-framework moniker"));
        }
        let mut version = None;
        let mut profile = None;
        for part in &parts[1..] {
            let (key, value) = part
                .split_once('=')
                .ok_or_else(|| bad("target-framework component has no '='"))?;
            let key = key.trim();
            let value = value.trim();
            if key.eq_ignore_ascii_case("Version") {
                if version.is_some() {
                    return Err(bad("duplicate target-framework Version"));
                }
                version = Some(FrameworkVersion::parse(value)?);
            } else if key.eq_ignore_ascii_case("Profile") {
                if profile.is_some() {
                    return Err(bad("duplicate target-framework Profile"));
                }
                profile = Some(value.to_owned());
            } else {
                return Err(bad(format!("unknown target-framework component '{key}'")));
            }
        }
        let identifier = parts[0].to_owned();
        let family = match identifier.to_ascii_lowercase().as_str() {
            ".netframework" => FrameworkFamily::NetFramework,
            ".netcoreapp" => FrameworkFamily::NetCoreApp,
            ".netstandard" => FrameworkFamily::NetStandard,
            "silverlight" => FrameworkFamily::Silverlight,
            ".netportable" => FrameworkFamily::Portable,
            "unity" | "unityengine" => FrameworkFamily::Unity,
            _ => FrameworkFamily::Other,
        };
        Ok(Self {
            raw: raw.to_owned(),
            identifier,
            family,
            version: version.ok_or_else(|| bad("target-framework Version is missing"))?,
            profile: profile.filter(|value| !value.is_empty()),
            display_name: None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameworkInfo {
    pub target_framework: Option<TargetFramework>,
    pub metadata_version: String,
    pub cli_runtime_version: [u16; 2],
    pub pe_machine: u16,
    pub pe_magic: u16,
    /// References are evidence of an engine dependency, not an inferred TFM.
    pub unity_reference_names: Vec<String>,
}

fn ser_string(reader: &mut Reader<'_>) -> Result<Option<String>> {
    if reader.bytes.get(reader.pos) == Some(&0xff) {
        reader.pos += 1;
        return Ok(None);
    }
    let length = reader.compressed()? as usize;
    let bytes = reader.take(length)?;
    Ok(Some(
        std::str::from_utf8(bytes)
            .map_err(|_| bad("invalid custom-attribute SerString UTF-8"))?
            .to_owned(),
    ))
}

impl Assembly {
    /// Decode one selected TargetFrameworkAttribute's constructor/property data.
    /// The caller can resolve its actual declaring type before interpreting it.
    pub fn target_framework_attribute_declaration(&self, attribute: &CustomAttribute) -> Result<TargetFrameworkDeclaration> {
        let (name, signature) = match attribute.constructor >> 24 {
            6 => {
                let method = self.method(attribute.constructor)?;
                (&method.name, &method.signature)
            }
            10 => {
                let member = self.member_ref(attribute.constructor)?;
                match &member.signature {
                    MemberRefSig::Method(signature) => (&member.name, signature),
                    _ => return Err(bad("TargetFrameworkAttribute constructor is not a method")),
                }
            }
            _ => return Err(bad("invalid TargetFrameworkAttribute constructor token")),
        };
        if name != ".ctor"
            || !signature.has_this
            || signature.explicit_this
            || signature.generic_arity != 0
            || signature.calling_convention != 0
            || signature.params != [TypeSig::String]
            || signature.return_type != TypeSig::Void
            || signature.sentinel.is_some()
        {
            return Err(bad(
                "TargetFrameworkAttribute requires its instance .ctor(string) signature",
            ));
        }
        let mut reader = Reader::new(&attribute.value);
        if reader.u16()? != 1 {
            return Err(bad("invalid TargetFrameworkAttribute prolog"));
        }
        let mut target = TargetFrameworkDeclaration {
            framework_name: ser_string(&mut reader)?,
            display_name: None,
        };
        let named_count = reader.u16()?;
        let mut seen_display_name = false;
        for _ in 0..named_count {
            if reader.u8()? != 0x54 || reader.u8()? != 0x0e {
                return Err(bad(
                    "TargetFrameworkAttribute named argument must be a string property",
                ));
            }
            let name = ser_string(&mut reader)?.ok_or_else(|| bad("null named-argument name"))?;
            if name != "FrameworkDisplayName" || seen_display_name {
                return Err(bad(
                    "unknown or duplicate TargetFrameworkAttribute named argument",
                ));
            }
            seen_display_name = true;
            target.display_name = ser_string(&mut reader)?;
        }
        if reader.remaining() != 0 {
            return Err(bad("trailing bytes in TargetFrameworkAttribute"));
        }
        Ok(target)
    }

    fn read_target_framework(&self, attribute: &CustomAttribute) -> Result<TargetFramework> {
        let declaration = self.target_framework_attribute_declaration(attribute)?;
        let raw = declaration.framework_name
            .ok_or_else(|| bad("TargetFrameworkAttribute constructor argument is null"))?;
        let mut target = TargetFramework::parse(&raw)?;
        target.display_name = declaration.display_name;
        Ok(target)
    }

    /// Decode the real attribute declaration without requiring a Version= TFM.
    /// Empty, custom and Unicode strings are legal attribute values. Structural
    /// blob/signature validation and the existing duplicate-declaration policy
    /// remain in force; `target_framework` retains its stricter analysis contract.
    pub fn target_framework_declaration(&self) -> Result<Option<TargetFrameworkDeclaration>> {
        let mut target = None;
        for attribute in self.custom_attributes_for(0x2000_0001) {
            if self.custom_attribute_type_name(attribute)?
                != "System.Runtime.Versioning.TargetFrameworkAttribute" {
                continue;
            }
            let parsed = self.target_framework_attribute_declaration(attribute)?;
            if let Some(previous) = &target {
                return Err(bad(if previous == &parsed {
                    "duplicate TargetFrameworkAttribute"
                } else {
                    "conflicting TargetFrameworkAttribute declarations"
                }));
            }
            target = Some(parsed);
        }
        Ok(target)
    }

    pub fn target_framework(&self) -> Result<Option<TargetFramework>> {
        let mut target = None;
        for attribute in self.custom_attributes_for(0x2000_0001) {
            if self.custom_attribute_type_name(attribute)?
                != "System.Runtime.Versioning.TargetFrameworkAttribute"
            {
                continue;
            }
            let parsed = self.read_target_framework(attribute)?;
            if let Some(previous) = &target {
                return Err(bad(if previous == &parsed {
                    "duplicate TargetFrameworkAttribute"
                } else {
                    "conflicting TargetFrameworkAttribute declarations"
                }));
            }
            target = Some(parsed);
        }
        Ok(target)
    }

    pub fn framework_info(&self) -> Result<FrameworkInfo> {
        Ok(FrameworkInfo {
            target_framework: self.target_framework()?,
            metadata_version: self.metadata_version.clone(),
            cli_runtime_version: self.cli_runtime_version,
            pe_machine: self.pe_machine,
            pe_magic: self.pe_magic,
            unity_reference_names: self
                .references
                .iter()
                .filter(|reference| {
                    reference.name == "UnityEngine" || reference.name.starts_with("UnityEngine.")
                })
                .map(|reference| reference.name.clone())
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_vectors_cover_empty_single_and_multiple_blocks() {
        let to_hex = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        for (input, expected) in [
            (b"".as_slice(), "da39a3ee5e6b4b0d3255bfef95601890afd80709"),
            (
                b"abc".as_slice(),
                "a9993e364706816aba3e25717850c26c9cd0d89d",
            ),
            (
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".as_slice(),
                "84983e441c3bd26ebaae4aa1f95129e5e54670f1",
            ),
        ] {
            assert_eq!(to_hex(&sha1(input)), expected);
        }
        assert_eq!(
            to_hex(&sha1(&vec![b'a'; 1_000_000])),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
        );
        assert_eq!(to_hex(&public_key_token(b"abc")), "9dd8d09c6cc25078");
    }
}
