// SPDX-License-Identifier: MPL-2.0
// Written from the PKWARE APPNOTE.TXT .ZIP File Format Specification.
//! In-memory ZIP archives: the central directory (end record, optional
//! ZIP64 sizes) and stored or deflated members, in directory order.
//!
//! Used for engine script bundles (cocos2d `LuaLoadChunksFromZIP`) and
//! other whole-archive reads. Encrypted members and other compression
//! methods fail visibly; every declared size is bounded by `limit`.
use anyhow::{Context, Result, bail, ensure};
use std::io::Read;

const EOCD: u32 = 0x0605_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const LOCAL: u32 = 0x0403_4b50;

/// One member of the central directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Name as stored (UTF-8 when flagged, else bytes read as Latin-1).
    pub name: String,
    pub method: u16,
    pub flags: u16,
    pub compressed_size: u64,
    pub size: u64,
    pub crc32: u32,
    local_offset: u64,
}

impl Entry {
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

/// A ZIP archive held in memory.
pub struct Archive<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

fn u16_at(d: &[u8], o: usize) -> Option<u16> {
    d.get(o..)?.first_chunk().copied().map(u16::from_le_bytes)
}
fn u32_at(d: &[u8], o: usize) -> Option<u32> {
    d.get(o..)?.first_chunk().copied().map(u32::from_le_bytes)
}
fn u64_at(d: &[u8], o: usize) -> Option<u64> {
    d.get(o..)?.first_chunk().copied().map(u64::from_le_bytes)
}

/// Whether `bytes` starts like a ZIP archive (local header or empty archive).
pub fn is_zip(bytes: &[u8]) -> bool {
    matches!(u32_at(bytes, 0), Some(LOCAL | EOCD))
}

impl<'a> Archive<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self> {
        ensure!(data.len() >= 22, "zip: truncated end of central directory record");
        // The end record is the last signature within 22 + 65535 bytes.
        let min = data.len().saturating_sub(22 + 0xffff);
        let eocd = (min..=data.len().saturating_sub(22))
            .rev()
            .find(|&o| u32_at(data, o) == Some(EOCD))
            .context("zip: no end of central directory record")?;
        let mut count = u16_at(data, eocd + 10).unwrap() as u64;
        let mut cd_size = u32_at(data, eocd + 12).unwrap() as u64;
        let mut cd_off = u32_at(data, eocd + 16).unwrap() as u64;
        if (count == 0xffff || cd_off == 0xffff_ffff) && eocd >= 20 && u32_at(data, eocd - 20) == Some(0x0706_4b50) {
            let rec = u64_at(data, eocd - 12).unwrap() as usize;
            ensure!(u32_at(data, rec) == Some(0x0606_4b50), "zip: bad ZIP64 end record");
            count = u64_at(data, rec + 32).context("zip: truncated ZIP64 end record")?;
            cd_size = u64_at(data, rec + 40).context("zip: truncated ZIP64 end record")?;
            cd_off = u64_at(data, rec + 48).context("zip: truncated ZIP64 end record")?;
        }
        ensure!(cd_off.checked_add(cd_size).is_some_and(|e| e <= data.len() as u64), "zip: central directory outside the file");
        ensure!(count <= cd_size / 46 + 1, "zip: {count} entries cannot fit the central directory");
        let mut entries = Vec::with_capacity(count as usize);
        let mut o = cd_off as usize;
        for i in 0..count {
            ensure!(u32_at(data, o) == Some(CENTRAL), "zip: central entry {i} has a bad signature");
            let h = |k: usize| u16_at(data, o + k).context("zip: truncated central entry");
            let flags = h(8)?;
            let method = h(10)?;
            let crc32 = u32_at(data, o + 16).context("zip: truncated central entry")?;
            let mut compressed_size = u32_at(data, o + 20).context("zip: truncated central entry")? as u64;
            let mut size = u32_at(data, o + 24).context("zip: truncated central entry")? as u64;
            let (name_len, extra_len, comment_len) = (h(28)? as usize, h(30)? as usize, h(32)? as usize);
            let mut local_offset = u32_at(data, o + 42).context("zip: truncated central entry")? as u64;
            let raw = data.get(o + 46..o + 46 + name_len).context("zip: truncated entry name")?;
            let name = if flags & 0x800 != 0 {
                String::from_utf8_lossy(raw).into_owned()
            } else {
                raw.iter().map(|&b| b as char).collect()
            };
            // ZIP64 extended information replaces the saturated fields in order.
            let extra = data.get(o + 46 + name_len..o + 46 + name_len + extra_len).context("zip: truncated extra field")?;
            let mut e = 0;
            while e + 4 <= extra.len() {
                let (id, len) = (u16_at(extra, e).unwrap(), u16_at(extra, e + 2).unwrap() as usize);
                let body = extra.get(e + 4..e + 4 + len).context("zip: truncated extra field")?;
                if id == 1 {
                    let mut p = 0;
                    for field in [&mut size, &mut compressed_size, &mut local_offset] {
                        if *field == 0xffff_ffff {
                            *field = u64_at(body, p).context("zip: truncated ZIP64 field")?;
                            p += 8;
                        }
                    }
                }
                e += 4 + len;
            }
            entries.push(Entry { name, method, flags, compressed_size, size, crc32, local_offset });
            o += 46 + name_len + extra_len + comment_len;
        }
        Ok(Archive { data, entries })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The member's bytes; `limit` bounds the declared and decoded size.
    pub fn read(&self, entry: &Entry, limit: usize) -> Result<Vec<u8>> {
        ensure!(entry.flags & 1 == 0, "zip: {} is encrypted", entry.name);
        ensure!(entry.size <= limit as u64, "zip: {} is {} bytes (limit {limit})", entry.name, entry.size);
        let o = usize::try_from(entry.local_offset).context("zip: offset")?;
        ensure!(u32_at(self.data, o) == Some(LOCAL), "zip: {} has a bad local header", entry.name);
        let start = o + 30 + u16_at(self.data, o + 26).unwrap_or(0) as usize + u16_at(self.data, o + 28).unwrap_or(0) as usize;
        let end = start.checked_add(entry.compressed_size as usize).context("zip: size")?;
        let raw = self.data.get(start..end).with_context(|| format!("zip: {} extends past the archive", entry.name))?;
        let out = match entry.method {
            0 => {
                ensure!(entry.compressed_size == entry.size, "zip: inconsistent stored size for {}", entry.name);
                raw.to_vec()
            }
            8 => {
                let mut out = Vec::with_capacity(entry.size as usize);
                flate2::read::DeflateDecoder::new(raw).take(limit as u64 + 1).read_to_end(&mut out).with_context(|| format!("zip: inflating {}", entry.name))?;
                out
            }
            m => bail!("zip: {} uses unsupported compression method {m}", entry.name),
        };
        ensure!(out.len() as u64 == entry.size, "zip: {} decoded to {} bytes, directory says {}", entry.name, out.len(), entry.size);
        Ok(out)
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn build(members: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let (mut out, mut cd) = (Vec::new(), Vec::new());
        for (name, body, deflate) in members {
            let data = if *deflate {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(body).unwrap();
                e.finish().unwrap()
            } else {
                body.to_vec()
            };
            let method: u16 = if *deflate { 8 } else { 0 };
            let off = out.len() as u32;
            out.extend(LOCAL.to_le_bytes());
            out.extend([20, 0, 0, 0]);
            out.extend(method.to_le_bytes());
            out.extend([0; 8]);
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((body.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend([0, 0]);
            out.extend(name.as_bytes());
            out.extend(&data);
            cd.extend(CENTRAL.to_le_bytes());
            cd.extend([20, 0, 20, 0, 0, 0]);
            cd.extend(method.to_le_bytes());
            cd.extend([0; 8]);
            cd.extend((data.len() as u32).to_le_bytes());
            cd.extend((body.len() as u32).to_le_bytes());
            cd.extend((name.len() as u16).to_le_bytes());
            cd.extend([0; 12]);
            cd.extend(off.to_le_bytes());
            cd.extend(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        out.extend(&cd);
        out.extend(EOCD.to_le_bytes());
        out.extend([0; 4]);
        out.extend((members.len() as u16).to_le_bytes());
        out.extend((members.len() as u16).to_le_bytes());
        out.extend((cd.len() as u32).to_le_bytes());
        out.extend(cd_off.to_le_bytes());
        out.extend([0, 0]);
        out
    }

    #[test]
    fn reads_stored_and_deflated_members_in_order() {
        let text = b"local x = 1 return x".repeat(20);
        let zip = build(&[("a.lua", b"stored", false), ("dir/b.lua", &text, true)]);
        assert!(is_zip(&zip));
        let a = Archive::parse(&zip).unwrap();
        let names: Vec<_> = a.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a.lua", "dir/b.lua"]);
        assert_eq!(a.read(&a.entries()[0], 1 << 20).unwrap(), b"stored");
        assert_eq!(a.read(a.find("dir/b.lua").unwrap(), 1 << 20).unwrap(), text);
        assert!(a.read(a.find("dir/b.lua").unwrap(), 10).is_err());
    }

    #[test]
    fn rejects_truncated_archives() {
        let zip = build(&[("a", b"x", false)]);
        assert!(Archive::parse(&zip[..zip.len() - 4]).is_err());
        assert!(Archive::parse(&EOCD.to_le_bytes()).is_err());
        assert!(Archive::parse(b"not a zip").is_err());
    }
}
