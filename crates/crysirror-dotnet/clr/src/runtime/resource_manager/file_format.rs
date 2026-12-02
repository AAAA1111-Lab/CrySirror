//! Bounded reader for the documented ResourceReader v2 binary format.
//! It never deserializes objects or resolves a type named by untrusted bytes.
use super::*;

pub(super) struct Entry {
    pub name: Vec<u16>,
    pub code: u32,
    pub payload: Vec<u8>,
    pub custom_type: Option<String>,
}

pub(super) struct Cursor<'a> {
    bytes: &'a [u8],
    pub position: usize,
}
impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.position.checked_add(n).ok_or_else(corrupt)?;
        let value = self.bytes.get(self.position..end).ok_or_else(corrupt)?;
        self.position = end;
        Ok(value)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn length(&mut self) -> Result<usize> {
        let n = self.u32()?;
        if n > i32::MAX as u32 {
            return Err(corrupt());
        }
        Ok(n as usize)
    }
    pub fn seven(&mut self) -> Result<u32> {
        let mut value = 0u32;
        for i in 0..5 {
            let byte = self.u8()?;
            if i == 4 && byte > 15 {
                return Err(corrupt());
            }
            value |= u32::from(byte & 127) << (i * 7);
            if byte < 128 {
                return Ok(value);
            }
        }
        Err(corrupt())
    }
    pub fn string(&mut self) -> Result<String> {
        let length = self.seven()?;
        if length > i32::MAX as u32 {
            return Err(corrupt());
        }
        Ok(String::from_utf8_lossy(self.take(length as usize)?).into_owned())
    }
}

pub(super) fn corrupt() -> Error {
    managed(
        "System.BadImageFormatException",
        "invalid .resources image bounds or record",
    )
}

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Entry>> {
    let mut input = Cursor::new(bytes);
    if input.u32()? != 0xbeef_cace {
        return Err(managed(
            "System.ArgumentException",
            "stream is not a .resources file",
        ));
    }
    let header_version = input.length()?;
    let header_size = input.length()?;
    if header_version > 1 {
        input.take(header_size)?;
    } else {
        let reader = input.string()?;
        if reader.split(',').next().map(str::trim) != Some("System.Resources.ResourceReader") {
            return Err(Error::Unsupported("custom .resources reader types".into()));
        }
        input.string()?;
    }
    let version = input.u32()?;
    if version != 2 {
        return Err(Error::Unsupported(format!(
            ".resources file version {version}; selected reader supports v2"
        )));
    }
    let count = input.length()?;
    let type_count = input.length()?;
    // Each type needs at least a length byte; each resource needs two Int32s.
    // Bound allocations by the supplied image, before allocating anything.
    if type_count > bytes.len().saturating_sub(input.position) || count > bytes.len() / 8 {
        return Err(corrupt());
    }
    let mut types = Vec::with_capacity(type_count);
    for _ in 0..type_count {
        types.push(input.string()?);
    }
    input.take((8 - (input.position & 7)) & 7)?;
    let mut hashes = Vec::with_capacity(count);
    for _ in 0..count {
        hashes.push(input.u32()? as i32);
    }
    if hashes.windows(2).any(|p| p[0] > p[1]) {
        return Err(corrupt());
    }
    let mut positions = Vec::with_capacity(count);
    for _ in 0..count {
        positions.push(input.length()?);
    }
    let data_start = input.length()?;
    let name_start = input.position;
    if data_start < name_start || data_start > bytes.len() {
        return Err(corrupt());
    }
    let mut names = std::collections::HashSet::new();
    let mut records = Vec::with_capacity(count);
    for (position, hash) in positions.into_iter().zip(hashes) {
        let at = name_start.checked_add(position).ok_or_else(corrupt)?;
        if at >= data_start {
            return Err(corrupt());
        }
        let mut name = Cursor::new(&bytes[at..data_start]);
        let len = name.seven()? as usize;
        if len & 1 != 0 {
            return Err(corrupt());
        }
        let units: Vec<u16> = name
            .take(len)?
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect();
        let mut computed = 5381u32;
        for unit in &units {
            computed = computed.wrapping_mul(33) ^ u32::from(*unit);
        }
        if computed as i32 != hash || !names.insert(units.clone()) {
            return Err(corrupt());
        }
        let offset = name.length()?;
        let at = data_start.checked_add(offset).ok_or_else(corrupt)?;
        if at >= bytes.len() {
            return Err(corrupt());
        }
        records.push((units, at));
    }
    let mut ends: Vec<usize> = records.iter().map(|r| r.1).collect();
    ends.sort_unstable();
    ends.dedup();
    let mut entries = Vec::with_capacity(count);
    for (name, start) in records {
        let index = ends.binary_search(&start).map_err(|_| corrupt())?;
        let end = ends.get(index + 1).copied().unwrap_or(bytes.len());
        let mut data = Cursor::new(&bytes[start..end]);
        let code = data.seven()?;
        let custom_type = if code >= 64 {
            Some(types.get((code - 64) as usize).ok_or_else(corrupt)?.clone())
        } else {
            if !matches!(code, 0..=16 | 32 | 33) {
                return Err(corrupt());
            }
            None
        };
        entries.push(Entry {
            name,
            code,
            payload: data.take(end - start - data.position)?.to_vec(),
            custom_type,
        });
    }
    Ok(entries)
}

pub(super) fn type_name(code: u32) -> Option<&'static str> {
    Some(match code {
        0 => "Null",
        1 => "String",
        2 => "Boolean",
        3 => "Char",
        4 => "Byte",
        5 => "SByte",
        6 => "Int16",
        7 => "UInt16",
        8 => "Int32",
        9 => "UInt32",
        10 => "Int64",
        11 => "UInt64",
        12 => "Single",
        13 => "Double",
        14 => "Decimal",
        15 => "DateTime",
        16 => "TimeSpan",
        32 => "ByteArray",
        33 => "Stream",
        _ => return None,
    })
}
