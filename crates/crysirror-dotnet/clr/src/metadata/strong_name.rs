//! Explicit strong-name verification for ordinary ECMA-335 RSA/SHA-1 images.
//!
//! Identity tokens never imply verification. Authenticode, publisher trust,
//! enhanced strong-name key migration and multi-module file hashes are separate
//! policies, and this module does not claim to verify those mechanisms.
use super::{Assembly, Section};
use crate::{Error, Result};
use std::ops::Range;

pub const DEFAULT_MAX_WORK: u64 = 256_000_000;
pub const PROFILE: &str = "ecma335-rsa-pkcs1-v1_5-sha1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrongNamePolicy {
    #[default]
    Skip,
    VerifyIfPresent,
    RequireVerified,
}
impl StrongNamePolicy {
    pub fn as_str(self) -> &'static str {
        match self { Self::Skip => "skip", Self::VerifyIfPresent => "verify-if-present",
                     Self::RequireVerified => "require-verified" }
    }
}
impl std::str::FromStr for StrongNamePolicy {
    type Err = Error;
    fn from_str(value: &str) -> Result<Self> {
        match value {
            "skip" => Ok(Self::Skip), "verify-if-present" => Ok(Self::VerifyIfPresent),
            "require-verified" => Ok(Self::RequireVerified),
            _ => Err(Error::Host("strong-name policy must be skip, verify-if-present or require-verified".into())),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrongNameStatus {
    #[default]
    NotVerified,
    Unsigned,
    DelaySigned,
    PublicSigned,
    Verified,
    InvalidSignature,
    Malformed,
    Unsupported,
    BudgetExceeded,
}
impl StrongNameStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotVerified => "not_verified", Self::Unsigned => "unsigned",
            Self::DelaySigned => "delay_signed", Self::PublicSigned => "public_signed",
            Self::Verified => "verified", Self::InvalidSignature => "invalid_signature",
            Self::Malformed => "malformed", Self::Unsupported => "unsupported",
            Self::BudgetExceeded => "budget_exceeded",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrongNameReport {
    pub policy: StrongNamePolicy,
    pub status: StrongNameStatus,
    pub accepted_by_policy: bool,
    pub public_key_token: Option<[u8; 8]>,
    pub public_key_present: bool,
    pub strong_name_signed_flag: bool,
    pub signature_size: u32,
    pub signature_file_offset: Option<usize>,
    pub key_bits: Option<u32>,
    pub signature_hash: Option<[u8; 20]>,
    pub hashed_bytes: u64,
    pub unhashed_bytes: u64,
    pub zeroed_header_bytes: u64,
    pub work: u64,
    pub authenticode_present: bool,
    pub reason: String,
}
impl Default for StrongNameReport {
    fn default() -> Self {
        Self { policy: StrongNamePolicy::Skip, status: StrongNameStatus::NotVerified,
            accepted_by_policy: true, public_key_token: None, public_key_present: false,
            strong_name_signed_flag: false, signature_size: 0, signature_file_offset: None,
            key_bits: None, signature_hash: None, hashed_bytes: 0, unhashed_bytes: 0,
            zeroed_header_bytes: 0, work: 0, authenticode_present: false,
            reason: "strong-name verification was not requested".into() }
    }
}
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch { '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            ch if ch <= '\u{1f}' => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch) }
    }
    out.push('"'); out
}
fn hex(bytes: &[u8]) -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() }
impl StrongNameReport {
    pub fn to_json(&self) -> String {
        let token = self.public_key_token.map_or_else(|| "null".into(), |v| quote(&hex(&v)));
        let hash = self.signature_hash.map_or_else(|| "null".into(), |v| quote(&hex(&v)));
        let offset = self.signature_file_offset.map_or_else(|| "null".into(), |v| v.to_string());
        let bits = self.key_bits.map_or_else(|| "null".into(), |v| v.to_string());
        format!(concat!("{{\"policy\":{},\"status\":{},\"accepted_by_policy\":{},",
            "\"profile\":{},\"signature_algorithm\":\"rsa-pkcs1-v1_5\",\"hash_algorithm\":\"sha1\",",
            "\"public_key_token\":{},\"token_is_signature_verification\":false,",
            "\"public_key_present\":{},\"strong_name_signed_flag\":{},\"signature_size\":{},",
            "\"signature_file_offset\":{},\"key_bits\":{},\"signature_hash\":{},",
            "\"hashed_bytes\":{},\"unhashed_bytes\":{},\"zeroed_header_bytes\":{},\"work\":{},",
            "\"authenticode_present\":{},\"authenticode_status\":\"not_verified\",",
            "\"publisher_trust_established\":false,\"multi_module_file_hashes_verified\":false,\"reason\":{}}}"),
            quote(self.policy.as_str()), quote(self.status.as_str()), self.accepted_by_policy,
            quote(PROFILE), token, self.public_key_present, self.strong_name_signed_flag,
            self.signature_size, offset, bits, hash, self.hashed_bytes, self.unhashed_bytes,
            self.zeroed_header_bytes, self.work, self.authenticode_present, quote(&self.reason))
    }
}

fn malformed(message: impl Into<String>) -> Error { Error::BadImage(message.into()) }
fn part(bytes: &[u8], at: usize, size: usize) -> Result<&[u8]> {
    bytes.get(at..at.checked_add(size).ok_or_else(|| malformed("strong-name range overflow"))?)
        .ok_or_else(|| malformed("strong-name range outside PE file"))
}
fn u16_at(bytes: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_le_bytes(part(bytes, at, 2)?.try_into().unwrap()))
}
fn u32_at(bytes: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_le_bytes(part(bytes, at, 4)?.try_into().unwrap()))
}
fn overlaps(a: &Range<usize>, b: &Range<usize>) -> bool { a.start < b.end && b.start < a.end }
fn section_range(s: &Section) -> Result<Range<usize>> {
    let start = s.raw_offset as usize;
    Ok(start..start.checked_add(s.raw_size as usize).ok_or_else(|| malformed("section range overflow"))?)
}

struct Layout {
    header_end: usize,
    checksum: usize,
    certificate_entry: usize,
    certificate: Range<usize>,
    cli: Range<usize>,
    metadata: Range<usize>,
    signature_rva: u32,
    signature_size: u32,
}
impl Layout {
    fn read(a: &Assembly) -> Result<Self> {
        let b = &a.image;
        let pe = u32_at(b, 0x3c)? as usize;
        let optional = pe.checked_add(24).ok_or_else(|| malformed("PE offset overflow"))?;
        let optional_size = u16_at(b, pe + 20)? as usize;
        let expected = if a.pe_magic == 0x10b { 224 } else { 240 };
        if optional_size != expected {
            return Err(Error::Unsupported("strong-name profile requires the ordinary 16-directory PE optional header".into()));
        }
        let header_end = optional.checked_add(optional_size)
            .and_then(|v| v.checked_add(a.sections.len().checked_mul(40)?))
            .ok_or_else(|| malformed("PE header size overflow"))?;
        part(b, 0, header_end)?;
        let directory = optional + if a.pe_magic == 0x10b { 96 } else { 112 };
        let cli_at = super::parser::map_rva(&a.sections, a.size_of_headers, b.len(),
                                          u32_at(b, directory + 14 * 8)?, 72)?;
        let metadata_size = u32_at(b, cli_at + 12)? as usize;
        let metadata_at = super::parser::map_rva(&a.sections, a.size_of_headers, b.len(),
                                               u32_at(b, cli_at + 8)?, metadata_size)?;
        let certificate_entry = directory + 4 * 8;
        let certificate_start = u32_at(b, certificate_entry)? as usize;
        let certificate_size = u32_at(b, certificate_entry + 4)? as usize;
        let certificate_end = certificate_start.checked_add(certificate_size)
            .ok_or_else(|| malformed("certificate table range overflow"))?;
        Ok(Self { header_end, checksum: optional + 64, certificate_entry,
            certificate: certificate_start..certificate_end, cli: cli_at..cli_at + 72,
            metadata: metadata_at..metadata_at + metadata_size,
            signature_rva: u32_at(b, cli_at + 32)?, signature_size: u32_at(b, cli_at + 36)? })
    }
    fn validate(&self, a: &Assembly) -> Result<()> {
        if a.sections.len() > 96 {
            return Err(Error::Unsupported("strong-name profile supports at most 96 PE sections".into()));
        }
        if self.header_end > a.size_of_headers as usize || a.size_of_headers as usize > a.image.len() {
            return Err(malformed("strong-name PE SizeOfHeaders is inconsistent"));
        }
        for (i, s) in a.sections.iter().enumerate() {
            if s.raw_size == 0 { continue; }
            let raw = section_range(s)?;
            if raw.start < a.size_of_headers as usize || raw.end > a.image.len() {
                return Err(malformed("strong-name section intersects headers or exceeds file"));
            }
            let virtual_end = u64::from(s.virtual_address) + u64::from(s.raw_size);
            if virtual_end > u64::from(u32::MAX) + 1 {
                return Err(malformed("strong-name section RVA overflow"));
            }
            for other in &a.sections[..i] {
                if other.raw_size == 0 { continue; }
                let other_end = u64::from(other.virtual_address) + u64::from(other.raw_size);
                if overlaps(&raw, &section_range(other)?) ||
                    (u64::from(s.virtual_address) < other_end && u64::from(other.virtual_address) < virtual_end) {
                    return Err(malformed("ambiguous overlapping PE sections are not verified"));
                }
            }
        }
        if (self.certificate.start == 0) != self.certificate.is_empty() {
            return Err(malformed("inconsistent Authenticode certificate directory"));
        }
        if !self.certificate.is_empty() {
            if self.certificate.start % 8 != 0 || self.certificate.len() < 8 ||
                self.certificate.start < a.size_of_headers as usize || self.certificate.end > a.image.len() {
                return Err(malformed("invalid Authenticode certificate directory range"));
            }
            for s in &a.sections {
                if s.raw_size != 0 && overlaps(&self.certificate, &section_range(s)?) {
                    return Err(malformed("certificate table overlaps a hashed PE section"));
                }
            }
        }
        Ok(())
    }
    fn signature(&self, a: &Assembly) -> Result<Range<usize>> {
        if self.signature_rva == 0 || self.signature_size == 0 {
            return Err(malformed("strong-name signature directory is missing or inconsistent"));
        }
        let offset = super::parser::map_rva(&a.sections, a.size_of_headers, a.image.len(),
                                          self.signature_rva, self.signature_size as usize)?;
        let range = offset..offset + self.signature_size as usize;
        if overlaps(&range, &self.cli) || overlaps(&range, &self.metadata) ||
            !a.sections.iter().any(|s| section_range(s).is_ok_and(|raw|
                s.raw_size != 0 && range.start >= raw.start && range.end <= raw.end)) {
            return Err(malformed("strong-name signature must occupy one section outside metadata and the CLI header"));
        }
        Ok(range)
    }
}

pub(super) fn unverified(a: &Assembly) -> StrongNameReport {
    let mut report = StrongNameReport {
        public_key_present: !a.public_key.is_empty(), strong_name_signed_flag: a.cli_flags & 8 != 0,
        public_key_token: (!a.public_key.is_empty()).then(|| super::public_key_token(&a.public_key)),
        ..StrongNameReport::default()
    };
    if let Ok(layout) = Layout::read(a) {
        report.signature_size = layout.signature_size;
        report.signature_file_offset = layout.signature(a).ok().map(|r| r.start);
        report.authenticode_present = !layout.certificate.is_empty();
    }
    report
}

fn charge(report: &mut StrongNameReport, maximum: u64, count: u64) -> Result<()> {
    let next = report.work.checked_add(count)
        .ok_or_else(|| Error::ResourceLimit("strong-name verification work overflow".into()))?;
    if next > maximum {
        return Err(Error::ResourceLimit("strong-name verification work budget exhausted".into()));
    }
    report.work = next; Ok(())
}

fn verify(a: &Assembly, report: &mut StrongNameReport, maximum: u64) -> Result<()> {
    let layout = Layout::read(a)?;
    report.signature_size = layout.signature_size;
    report.authenticode_present = !layout.certificate.is_empty();
    charge(report, maximum, (a.sections.len() as u64).saturating_mul(128) + 256)?;
    layout.validate(a)?;
    if a.public_key.is_empty() && a.cli_flags & 8 == 0 && layout.signature_rva == 0 && layout.signature_size == 0 {
        report.status = StrongNameStatus::Unsigned;
        report.reason = "assembly contains no public key or strong-name signature declaration".into();
        return Ok(());
    }
    if !a.has_assembly_manifest || a.public_key.is_empty() || a.flags & 1 == 0 {
        return Err(malformed("strong-name verification requires an Assembly public key"));
    }
    charge(report, maximum, a.custom_attributes.len() as u64 * 32)?;
    if a.has_custom_attribute(0x2000_0001, "System.Reflection.AssemblySignatureKeyAttribute")? {
        return Err(Error::Unsupported("enhanced strong-name signature-key migration is outside this verification profile".into()));
    }
    let key = &a.public_key;
    if key.as_slice() == [0,0,0,0,0,0,0,0,4,0,0,0,0,0,0,0] {
        return Err(Error::Unsupported("ECMA neutral-key substitution is not implemented; token identity is not verification".into()));
    }
    if key.len() < 32 || u32_at(key, 8)? as usize != key.len() - 12 {
        return Err(malformed("invalid strong-name public-key blob length"));
    }
    if !matches!(u32_at(key, 0)?, 0 | 0x2400) || !matches!(u32_at(key, 4)?, 0 | 0x8004) {
        return Err(Error::Unsupported("strong-name profile supports only RSA signatures and SHA-1".into()));
    }
    if key[12] != 6 || key[13] != 2 || u16_at(key, 14)? != 0 ||
        u32_at(key, 16)? != 0x2400 || part(key, 20, 4)? != b"RSA1" {
        return Err(malformed("invalid RSA PUBLICKEYBLOB header"));
    }
    let bits = u32_at(key, 24)?;
    report.key_bits = Some(bits);
    if !(512..=16384).contains(&bits) || bits % 8 != 0 {
        return Err(Error::Unsupported("strong-name RSA modulus must be 512..16384 bits in whole bytes".into()));
    }
    let key_bytes = (bits / 8) as usize;
    if key.len() != 32 + key_bytes || key[32] & 1 == 0 || key[key.len()-1] & 0x80 == 0 {
        return Err(malformed("RSA modulus size or representation is invalid"));
    }
    let exponent = u32_at(key, 28)?;
    if exponent < 3 || exponent & 1 == 0 {
        return Err(malformed("RSA public exponent is invalid"));
    }
    let signature = layout.signature(a)?;
    report.signature_file_offset = Some(signature.start);
    if signature.len() != key_bytes {
        return Err(malformed("strong-name signature size differs from RSA modulus size"));
    }
    charge(report, maximum, key_bytes as u64 * 4)?;
    if a.image[signature.clone()].iter().all(|v| *v == 0) {
        report.status = if a.cli_flags & 8 == 0 { StrongNameStatus::DelaySigned } else { StrongNameStatus::PublicSigned };
        report.reason = "reserved signature is all zero; public/delay signing is not RSA signature verification".into();
        return Ok(());
    }
    if a.cli_flags & 8 == 0 {
        report.status = StrongNameStatus::InvalidSignature;
        report.reason = "strong-name-signed CLI flag is absent".into();
        return Ok(());
    }
    let mut parts: Vec<&[u8]> = Vec::new();
    parts.try_reserve_exact(a.sections.len() + 7)
        .map_err(|_| Error::ResourceLimit("strong-name hash range allocation failed".into()))?;
    let b = &a.image;
    parts.extend_from_slice(&[&b[..layout.checksum], &[0; 4],
        &b[layout.checksum + 4..layout.certificate_entry], &[0; 8],
        &b[layout.certificate_entry + 8..layout.header_end]]);
    for s in &a.sections {
        if s.raw_size == 0 { continue; }
        let raw = section_range(s)?;
        if overlaps(&raw, &signature) {
            parts.push(&b[raw.start..signature.start]);
            parts.push(&b[signature.end..raw.end]);
        } else { parts.push(&b[raw]); }
    }
    let hashed = parts.iter().try_fold(0u64, |sum, p| sum.checked_add(p.len() as u64))
        .ok_or_else(|| malformed("strong-name hash length overflow"))?;
    charge(report, maximum, hashed.checked_add(64).and_then(|n| n.checked_mul(8))
        .ok_or_else(|| Error::ResourceLimit("strong-name hash work overflow".into()))?)?;
    report.hashed_bytes = hashed;
    report.unhashed_bytes = a.image.len() as u64 - hashed;
    report.zeroed_header_bytes = 12;
    let hash = crate::runtime::strong_name_sha1(&parts)?;
    report.signature_hash = Some(hash);
    let mut modulus = Vec::new();
    let mut signature_be = Vec::new();
    modulus.try_reserve_exact(key_bytes).and_then(|_| signature_be.try_reserve_exact(key_bytes))
        .map_err(|_| Error::ResourceLimit("strong-name RSA input allocation failed".into()))?;
    modulus.extend(key[32..].iter().rev().copied());
    signature_be.extend(b[signature].iter().rev().copied());
    match crate::runtime::strong_name_rsa_sha1(&modulus, exponent, &signature_be, &hash, maximum - report.work) {
        Ok((valid, work)) => {
            charge(report, maximum, work)?;
            report.status = if valid { StrongNameStatus::Verified } else { StrongNameStatus::InvalidSignature };
            report.reason = if valid { "RSA signature matches the ECMA strong-name PE hash; publisher trust and Authenticode were not evaluated" }
                else { "RSA PKCS#1 v1.5 signature does not match the computed SHA-1 PE hash" }.into();
        }
        Err(error @ Error::ResourceLimit(_)) => { report.work = maximum; return Err(error); }
        Err(error) => return Err(error),
    }
    Ok(())
}

impl Assembly {
    /// Apply an explicit loader policy before publishing an assembly identity.
    /// Failure always leaves a diagnostic report on this parsed, unadmitted image.
    pub fn enforce_strong_name_policy(&mut self, policy: StrongNamePolicy, max_work: u64) -> Result<()> {
        let mut report = unverified(self);
        report.policy = policy;
        if policy != StrongNamePolicy::Skip {
            if let Err(error) = verify(self, &mut report, max_work) {
                report.status = match error {
                    Error::ResourceLimit(_) => StrongNameStatus::BudgetExceeded,
                    Error::Unsupported(_) => StrongNameStatus::Unsupported,
                    _ => StrongNameStatus::Malformed,
                };
                report.reason = error.to_string();
            }
        }
        report.accepted_by_policy = policy == StrongNamePolicy::Skip || report.status == StrongNameStatus::Verified ||
            (policy == StrongNamePolicy::VerifyIfPresent && report.status == StrongNameStatus::Unsigned);
        let failure = if report.accepted_by_policy { None } else {
            let message = format!("strong-name policy {} rejected {}: {}", policy.as_str(), report.status.as_str(), report.reason);
            Some(match report.status {
                StrongNameStatus::BudgetExceeded => Error::ResourceLimit(message),
                StrongNameStatus::Unsupported => Error::Unsupported(message),
                _ => Error::BadImage(message),
            })
        };
        self.strong_name_verification = report;
        failure.map_or(Ok(()), Err)
    }
}
