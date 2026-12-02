//! Bounded ZIP/ZIP64 directory records. All offsets are checked before slicing.
use super::*;

pub(super) const LOCAL: u32 = 0x04034b50;
pub(super) const CENTRAL: u32 = 0x02014b50;
pub(super) const END: u32 = 0x06054b50;
pub(super) const ZIP64_END: u32 = 0x06064b50;
pub(super) const ZIP64_LOCATOR: u32 = 0x07064b50;
pub(super) const DESCRIPTOR: u32 = 0x08074b50;

#[derive(Clone, Debug)]
pub(super) struct Record {
    pub name: Vec<u8>,
    pub comment: Vec<u8>,
    pub flags: u16,
    pub method: u16,
    pub crc: u32,
    pub compressed: u64,
    pub size: u64,
    pub offset: u64,
    pub time: u16,
    pub date: u16,
    pub attributes: u32,
    pub made_by: u16,
}

pub(super) fn u16_at(data: &[u8], at: usize) -> Result<u16> {
    let end = at
        .checked_add(2)
        .ok_or_else(|| bad("ZIP offset overflow"))?;
    let bytes = data
        .get(at..end)
        .ok_or_else(|| bad("Truncated ZIP record"))?;
    Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
}
pub(super) fn u32_at(data: &[u8], at: usize) -> Result<u32> {
    let end = at
        .checked_add(4)
        .ok_or_else(|| bad("ZIP offset overflow"))?;
    let bytes = data
        .get(at..end)
        .ok_or_else(|| bad("Truncated ZIP record"))?;
    Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
}
pub(super) fn u64_at(data: &[u8], at: usize) -> Result<u64> {
    let end = at
        .checked_add(8)
        .ok_or_else(|| bad("ZIP offset overflow"))?;
    let bytes = data
        .get(at..end)
        .ok_or_else(|| bad("Truncated ZIP64 record"))?;
    Ok(u64::from_le_bytes(bytes.try_into().unwrap()))
}
pub(super) fn put16(bytes: &mut Vec<u8>, n: u16) {
    bytes.extend_from_slice(&n.to_le_bytes());
}
pub(super) fn put32(bytes: &mut Vec<u8>, n: u32) {
    bytes.extend_from_slice(&n.to_le_bytes());
}
pub(super) fn put64(bytes: &mut Vec<u8>, n: u64) {
    bytes.extend_from_slice(&n.to_le_bytes());
}

pub(super) fn end_record(tail: &[u8]) -> Result<usize> {
    if tail.len() < 22 {
        return Err(bad("End of Central Directory record could not be found."));
    }
    for at in (0..=tail.len() - 22).rev() {
        if u32_at(tail, at)? == END {
            let length = usize::from(u16_at(tail, at + 20)?);
            if at
                .checked_add(22)
                .and_then(|n| n.checked_add(length))
                .is_some_and(|n| n <= tail.len())
            {
                return Ok(at);
            }
        }
    }
    Err(bad("End of Central Directory record could not be found."))
}

pub(super) fn directory(bytes: &[u8], count: usize, file_length: u64) -> Result<Vec<Record>> {
    if count > bytes.len() / 46 {
        return Err(bad("ZIP entry count exceeds central directory size."));
    }
    let mut out = Vec::new();
    out.try_reserve_exact(count)
        .map_err(|_| Error::ResourceLimit("ZIP directory allocation".into()))?;
    let mut at = 0usize;
    for _ in 0..count {
        if u32_at(bytes, at)? != CENTRAL {
            return Err(bad("Central directory is corrupt."));
        }
        let n = usize::from(u16_at(bytes, at + 28)?);
        let x = usize::from(u16_at(bytes, at + 30)?);
        let c = usize::from(u16_at(bytes, at + 32)?);
        let total = 46usize
            .checked_add(n)
            .and_then(|v| v.checked_add(x))
            .and_then(|v| v.checked_add(c))
            .ok_or_else(|| bad("ZIP directory length overflow"))?;
        let row = bytes
            .get(
                at..at
                    .checked_add(total)
                    .ok_or_else(|| bad("ZIP directory length overflow"))?,
            )
            .ok_or_else(|| bad("Truncated central directory"))?;
        let mut size = u64::from(u32_at(row, 24)?);
        let mut compressed = u64::from(u32_at(row, 20)?);
        let mut offset = u64::from(u32_at(row, 42)?);
        let mut disk = u32::from(u16_at(row, 34)?);
        let needed = size == u32::MAX as u64
            || compressed == u32::MAX as u64
            || offset == u32::MAX as u64
            || disk == u16::MAX as u32;
        let extra = &row[46 + n..46 + n + x];
        let mut cursor = 0usize;
        let mut found = false;
        while cursor < extra.len() {
            let tag = u16_at(extra, cursor)?;
            let length = usize::from(u16_at(extra, cursor + 2)?);
            let body = extra
                .get(
                    cursor + 4
                        ..cursor
                            .checked_add(4 + length)
                            .ok_or_else(|| bad("ZIP extra length overflow"))?,
                )
                .ok_or_else(|| bad("Truncated ZIP extra field"))?;
            if tag == 1 && needed && !found {
                found = true;
                let mut pos = 0;
                if size == u32::MAX as u64 {
                    size = u64_at(body, pos)?;
                    pos += 8;
                }
                if compressed == u32::MAX as u64 {
                    compressed = u64_at(body, pos)?;
                    pos += 8;
                }
                if offset == u32::MAX as u64 {
                    offset = u64_at(body, pos)?;
                    pos += 8;
                }
                if disk == u16::MAX as u32 {
                    disk = u32_at(body, pos)?;
                }
            }
            cursor += 4 + length;
        }
        if needed && !found {
            return Err(bad("ZIP64 values are missing."));
        }
        if disk != 0 {
            return Err(bad("Split ZIP archives are not supported."));
        }
        if offset.checked_add(30).is_none_or(|end| end > file_length) || compressed > file_length {
            return Err(bad("ZIP entry offset or size is outside the archive."));
        }
        out.push(Record {
            name: row[46..46 + n].to_vec(),
            comment: row[46 + n + x..].to_vec(),
            flags: u16_at(row, 8)?,
            method: u16_at(row, 10)?,
            crc: u32_at(row, 16)?,
            compressed,
            size,
            offset,
            time: u16_at(row, 12)?,
            date: u16_at(row, 14)?,
            attributes: u32_at(row, 38)?,
            made_by: u16_at(row, 4)?,
        });
        at += total;
    }
    if at < bytes.len() {
        // APPNOTE central-directory digital-signature record; this parser
        // preserves its structural boundary and does not claim authentication.
        if u32_at(bytes, at)? != 0x05054b50
            || at.checked_add(6 + usize::from(u16_at(bytes, at + 4)?)) != Some(bytes.len())
        {
            return Err(bad("Unexpected central directory trailing data."));
        }
    }
    Ok(out)
}

pub(super) fn local_header(record: &Record, descriptor: bool) -> Result<Vec<u8>> {
    let length =
        u16::try_from(record.name.len()).map_err(|_| bad("ZIP entry name is too long."))?;
    let large = record.size >= u32::MAX as u64 || record.compressed >= u32::MAX as u64;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(30 + record.name.len() + if large { 20 } else { 0 })
        .map_err(|_| Error::ResourceLimit("ZIP header allocation".into()))?;
    put32(&mut bytes, LOCAL);
    put16(&mut bytes, if large { 45 } else { 20 });
    put16(&mut bytes, record.flags | if descriptor { 8 } else { 0 });
    put16(&mut bytes, record.method);
    put16(&mut bytes, record.time);
    put16(&mut bytes, record.date);
    put32(&mut bytes, if descriptor { 0 } else { record.crc });
    put32(
        &mut bytes,
        if large {
            u32::MAX
        } else if descriptor {
            0
        } else {
            record.compressed as u32
        },
    );
    put32(
        &mut bytes,
        if large {
            u32::MAX
        } else if descriptor {
            0
        } else {
            record.size as u32
        },
    );
    put16(&mut bytes, length);
    put16(&mut bytes, if large { 20 } else { 0 });
    bytes.extend_from_slice(&record.name);
    if large {
        put16(&mut bytes, 1);
        put16(&mut bytes, 16);
        put64(&mut bytes, record.size);
        put64(&mut bytes, record.compressed);
    }
    Ok(bytes)
}
pub(super) fn central_header(record: &Record) -> Result<Vec<u8>> {
    let n = u16::try_from(record.name.len()).map_err(|_| bad("ZIP entry name is too long."))?;
    let c =
        u16::try_from(record.comment.len()).map_err(|_| bad("ZIP entry comment is too long."))?;
    let large_size = record.size >= u32::MAX as u64;
    let large_compressed = record.compressed >= u32::MAX as u64;
    let large_offset = record.offset >= u32::MAX as u64;
    let extra_length = 8 * (large_size as u16 + large_compressed as u16 + large_offset as u16);
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(
            46 + record.name.len() + record.comment.len() + usize::from(extra_length) + 4,
        )
        .map_err(|_| Error::ResourceLimit("ZIP directory allocation".into()))?;
    put32(&mut bytes, CENTRAL);
    put16(&mut bytes, record.made_by);
    put16(&mut bytes, if extra_length > 0 { 45 } else { 20 });
    put16(&mut bytes, record.flags);
    put16(&mut bytes, record.method);
    put16(&mut bytes, record.time);
    put16(&mut bytes, record.date);
    put32(&mut bytes, record.crc);
    put32(
        &mut bytes,
        if large_compressed {
            u32::MAX
        } else {
            record.compressed as u32
        },
    );
    put32(
        &mut bytes,
        if large_size {
            u32::MAX
        } else {
            record.size as u32
        },
    );
    put16(&mut bytes, n);
    put16(
        &mut bytes,
        if extra_length > 0 {
            extra_length + 4
        } else {
            0
        },
    );
    put16(&mut bytes, c);
    put16(&mut bytes, 0);
    put16(&mut bytes, 0);
    put32(&mut bytes, record.attributes);
    put32(
        &mut bytes,
        if large_offset {
            u32::MAX
        } else {
            record.offset as u32
        },
    );
    bytes.extend_from_slice(&record.name);
    if extra_length > 0 {
        put16(&mut bytes, 1);
        put16(&mut bytes, extra_length);
        if large_size {
            put64(&mut bytes, record.size);
        }
        if large_compressed {
            put64(&mut bytes, record.compressed);
        }
        if large_offset {
            put64(&mut bytes, record.offset);
        }
    }
    bytes.extend_from_slice(&record.comment);
    Ok(bytes)
}
pub(super) fn end_headers(
    count: u64,
    offset: u64,
    size: u64,
    position: u64,
    comment: &[u8],
) -> Result<Vec<u8>> {
    let c = u16::try_from(comment.len()).map_err(|_| bad("ZIP archive comment is too long."))?;
    let large = count >= u16::MAX as u64 || offset >= u32::MAX as u64 || size >= u32::MAX as u64;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(98 + comment.len())
        .map_err(|_| Error::ResourceLimit("ZIP end record allocation".into()))?;
    if large {
        put32(&mut bytes, ZIP64_END);
        put64(&mut bytes, 44);
        put16(&mut bytes, 45);
        put16(&mut bytes, 45);
        put32(&mut bytes, 0);
        put32(&mut bytes, 0);
        put64(&mut bytes, count);
        put64(&mut bytes, count);
        put64(&mut bytes, size);
        put64(&mut bytes, offset);
        put32(&mut bytes, ZIP64_LOCATOR);
        put32(&mut bytes, 0);
        put64(&mut bytes, position);
        put32(&mut bytes, 1);
    }
    put32(&mut bytes, END);
    put16(&mut bytes, 0);
    put16(&mut bytes, 0);
    put16(&mut bytes, if large { u16::MAX } else { count as u16 });
    put16(&mut bytes, if large { u16::MAX } else { count as u16 });
    put32(&mut bytes, if large { u32::MAX } else { size as u32 });
    put32(&mut bytes, if large { u32::MAX } else { offset as u32 });
    put16(&mut bytes, c);
    bytes.extend_from_slice(comment);
    Ok(bytes)
}
