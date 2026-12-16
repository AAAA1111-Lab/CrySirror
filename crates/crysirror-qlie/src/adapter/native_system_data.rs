//! Adapted from AAAA1111-Lab/CrySirror e3557c5b (MPL-2.0).
//! Read-only decoder for native IMOSYSDATA12 SystemData.dat files (legacy
//! ANSI V1 with 304-byte header and Unicode V2 with 124-byte header).
use super::*;
use crysirror_resource::{byte_pair, lane_feedback, word_run_length};

const ENVELOPE_TAG: [u8; 4] = 0xfd324d4eu32.to_le_bytes();
const SIGNATURE: &[u8] = b"IMOSYSDATA12";
const TAG_V1_ANSI: &[u8; 32] = b"we8wq8q9fdgv2dfg8tryt95hj5iukt5w";
const TAG_V2_UNICODE: &[u8; 32] = b"we8wq8q986sfaifg8try695hj5iukt5w";
const HASH_SEED: u32 = 0x428;
const LIMIT: usize = 32 * 1024 * 1024;

pub(super) struct NativeSystemData {
    pub values: BTreeMap<String, Value>,
    pub arrays: BTreeMap<String, usize>,
    pub array_types: BTreeMap<String, String>,
    pub array_shapes: BTreeMap<String, Vec<usize>>,
    pub flog: Vec<(String, i32)>,
    pub llog: Vec<(String, i32)>,
}

/// Fast envelope check; avoids reading CrySirror-tagged saves as native files.
pub(super) fn is_native_system_data(bytes: &[u8]) -> bool {
    bytes.len() >= 28
        && bytes[..4] == ENVELOPE_TAG
        && bytes[12..28].split(|b| *b == 0).next() == Some(SIGNATURE)
}

fn add_lanes(a: u64, b: u64, bits: u32) -> u64 {
    let mask = (1u64 << bits) - 1;
    (0..64 / bits).fold(0, |out, lane| {
        let shift = lane * bits;
        out | ((((a >> shift) & mask).wrapping_add((b >> shift) & mask) & mask) << shift)
    })
}

fn legacy_checksum(body: &[u8]) -> u32 {
    let (mut key, mut result) = (0u64, 0u64);
    for block in body.chunks_exact(8) {
        key = add_lanes(key, 0x0307030703070307, 16);
        result = add_lanes(result, u64::from_le_bytes(block.try_into().unwrap()) ^ key, 16);
    }
    (result ^ (result >> 32)) as u32
}

fn decode_ansi(bytes: &[u8]) -> Result<String> {
    if bytes.is_ascii() {
        return Ok(String::from_utf8(bytes.to_vec())?);
    }
    if let Some(s) = encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(bytes) {
        return Ok(s.into_owned());
    }
    if let Some(g) = encoding_rs::GB18030.decode_without_bom_handling_and_without_replacement(bytes) {
        return Ok(g.into_owned());
    }
    if let Ok(u) = std::str::from_utf8(bytes) {
        return Ok(u.to_owned());
    }
    bail!("invalid QLIE SystemData text")
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(len)
            .context("QLIE SystemData offset overflow")?;
        ensure!(
            end <= self.data.len(),
            "truncated QLIE SystemData payload at {:#x}",
            self.pos
        );
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }
    fn count(&mut self, max: usize) -> Result<usize> {
        let count = usize::try_from(self.i32()?).context("negative QLIE SystemData count")?;
        ensure!(count <= max, "QLIE SystemData count limit");
        Ok(count)
    }
    fn string(&mut self, is_unicode: bool) -> Result<String> {
        let len = usize::from(self.u16()?);
        if is_unicode {
            let units: Vec<u16> = self
                .bytes(len * 2)?
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect();
            Ok(String::from_utf16(&units)?)
        } else {
            decode_ansi(self.bytes(len)?)
        }
    }
}

fn decompress_block(encrypted: &[u8], seed: u32) -> Result<Vec<u8>> {
    let mut buf = encrypted.to_vec();
    lane_feedback::decrypt(&mut buf, seed);
    if buf.starts_with(b"runlengthpack") {
        word_run_length::decode(&buf, LIMIT)
    } else if buf.starts_with(&0xff435031u32.to_le_bytes()) {
        byte_pair::decode(&buf, LIMIT)
    } else {
        bail!("unsupported QLIE SystemData block compression")
    }
}

fn try_tag(tag: &[u8], seed: u32, v1_ok: bool, v2_ok: bool) -> Option<bool> {
    let mut buf: [u8; 32] = tag.try_into().ok()?;
    lane_feedback::decrypt(&mut buf, seed);
    if v2_ok && &buf == TAG_V2_UNICODE {
        Some(true)
    } else if v1_ok && &buf == TAG_V1_ANSI {
        Some(false)
    } else {
        None
    }
}

fn resolve_seed_and_variant(
    tag: &[u8],
    expected_key: u32,
    v1_ok: bool,
    v2_ok: bool,
) -> Result<(u32, bool)> {
    if let Some(is_unicode) = try_tag(tag, expected_key, v1_ok, v2_ok) {
        return Ok((expected_key, is_unicode));
    }
    ensure!(tag.len() == 32, "QLIE SystemData key tag length");
    let k0 = add_lanes(0xa73c5f9da73c5f9d, 0xce24f523ce24f523, 32);
    let ct0 = u64::from_le_bytes(tag[..8].try_into().unwrap());
    let pt0 = u64::from_le_bytes(*b"we8wq8q9");
    let prev = ct0 ^ pt0 ^ k0;
    ensure!(
        (prev as u32) == ((prev >> 32) as u32),
        "QLIE SystemData key verification"
    );
    let seed = ((prev as u32) ^ 0xfec9753e).wrapping_sub(32);
    let is_unicode =
        try_tag(tag, seed, v1_ok, v2_ok).context("QLIE SystemData tag verification")?;
    Ok((seed, is_unicode))
}

fn parse_svar_block(
    block: &[u8],
    seed: u32,
    is_unicode: bool,
) -> Result<(
    BTreeMap<String, Value>,
    BTreeMap<String, usize>,
    BTreeMap<String, String>,
    BTreeMap<String, Vec<usize>>,
)> {
    let dec = decompress_block(block, seed)?;
    let mut r = Cursor::new(&dec);
    let count = r.count(131072)?;
    let mut values = BTreeMap::new();
    let mut arrays = BTreeMap::new();
    let mut array_types = BTreeMap::new();
    let mut array_shapes = BTreeMap::new();
    let mut names_left = LIMIT;

    for _ in 0..count {
        let _meta = r.bytes(if is_unicode { 12 } else { 8 })?;
        let kind = r.u8()?;
        let _ref_only = r.u8()?;
        let _flags = r.i32()?;
        let name = r.string(is_unicode)?;
        let _source_kind = r.string(is_unicode)?;
        if kind == 3 {
            continue;
        }
        ensure!(kind <= 1, "unsupported QLIE SystemData svar kind {kind}");
        let dims = [r.i32()?, r.i32()?, r.i32()?, r.i32()?];
        let vcnt = r.count(131072)?;
        ensure!(values.len() + vcnt <= 131072, "QLIE SystemData total value budget");
        ensure!(name.len() <= 1024, "QLIE SystemData variable name length");
        names_left = names_left.checked_sub((name.len() + 10).saturating_mul(vcnt))
            .context("QLIE SystemData variable name budget")?;
        let mut items = Vec::with_capacity(vcnt);
        if kind == 0 {
            for _ in 0..vcnt {
                items.push(Value::Int(r.i32()?));
            }
        } else {
            for _ in 0..vcnt {
                items.push(Value::Text(r.string(is_unicode)?));
            }
        }

        let lower = name.to_ascii_lowercase();
        let ty = if kind == 0 { "int" } else { "str" };
        if dims == [1, 1, 1, 1] && vcnt == 1 {
            let val = items.into_iter().next().unwrap();
            if matches!(&val, Value::Text(s) if s.starts_with("object/")) {
                continue;
            }
            values.insert(lower.clone(), val);
            array_types.insert(lower, ty.into());
        } else {
            let mut shape: Vec<usize> = dims
                .iter()
                .map(|&d| usize::try_from(d).context("negative QLIE svar array dimension"))
                .collect::<Result<_>>()?;
            ensure!(shape.iter().all(|&d| d >= 1), "zero QLIE svar array dimension");
            while shape.len() > 1 && shape.last() == Some(&1) {
                shape.pop();
            }
            let product = shape
                .iter()
                .try_fold(1usize, |acc, &d| acc.checked_mul(d))
                .context("QLIE svar array size overflow")?;
            ensure!(
                product == vcnt && (1..=4).contains(&shape.len()),
                "QLIE svar array shape mismatch"
            );
            arrays.insert(lower.clone(), vcnt);
            array_types.insert(lower.clone(), ty.into());
            array_shapes.insert(lower.clone(), shape);
            for (i, val) in items.into_iter().enumerate() {
                if matches!(&val, Value::Text(s) if s.starts_with("object/")) {
                    continue;
                }
                values.insert(format!("{lower}[{i}]"), val);
            }
        }
    }
    ensure!(r.pos == dec.len(), "QLIE SystemData svar trailing bytes");
    Ok((values, arrays, array_types, array_shapes))
}

fn parse_hash_block(block: &[u8], is_unicode: bool) -> Result<Vec<(String, i32)>> {
    ensure!(block.len() >= 16, "truncated QLIE SystemData hash header");
    let sig = block[..16].split(|b| *b == 0).next();
    let hdr = match sig {
        Some(b"HashVer1.3") => 32usize,
        Some(b"HashVer1.4") => 68usize,
        _ => bail!("unsupported QLIE SystemData hash version"),
    };
    ensure!(block.len() >= hdr, "truncated QLIE SystemData hash section");
    let word = |off: usize| u32::from_le_bytes(block[off..off + 4].try_into().unwrap());
    let buckets = word(16) as usize;
    let count = word(20) as usize;
    let data_size = word(24) as usize;
    let payload_len = word(28) as usize;
    ensure!(
        buckets <= 65536
            && count <= 1_000_000
            && data_size == count.saturating_mul(4)
            && hdr.checked_add(payload_len) == Some(block.len()),
        "QLIE SystemData hash table budget/layout"
    );

    let dec = decompress_block(&block[hdr..], HASH_SEED)?;
    ensure!(dec.len() >= data_size, "QLIE SystemData hash data overrun");
    let tail_start = dec.len() - data_size;
    let tail = &dec[tail_start..];
    let mut r = Cursor::new(&dec[..tail_start]);
    let mut entries = Vec::with_capacity(count);
    for _ in 0..buckets {
        let bcnt = if is_unicode {
            usize::try_from(r.u32()?).context("QLIE hash bucket count overflow")?
        } else {
            usize::from(r.u16()?)
        };
        ensure!(bcnt <= count - entries.len(), "QLIE hash bucket overflow");
        for _ in 0..bcnt {
            let key = r.string(is_unicode)?;
            let offset = r.u64()?;
            let _hash = r.u32()?;
            let offset = usize::try_from(offset).context("QLIE hash value offset")?;
            ensure!(
                offset % 4 == 0 && offset.checked_add(4).is_some_and(|end| end <= data_size),
                "QLIE SystemData hash value out of bounds"
            );
            let value = i32::from_le_bytes(tail[offset..offset + 4].try_into().unwrap());
            entries.push((key, value));
        }
    }
    ensure!(
        r.pos == tail_start && entries.len() == count,
        "QLIE SystemData hash entry count mismatch"
    );
    Ok(entries)
}

/// Decode a native IMOSYSDATA12 envelope (ANSI V1 or Unicode V2) in memory.
pub(super) fn decode(bytes: &[u8], expected_key: u32) -> Result<NativeSystemData> {
    ensure!(
        bytes.len() <= LIMIT && is_native_system_data(bytes),
        "not a valid QLIE IMOSYSDATA12 file"
    );
    let checksum = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    let size = usize::try_from(u32::from_le_bytes(bytes[8..12].try_into().unwrap()))
        .context("QLIE SystemData body size")?;
    let body = &bytes[12..];
    ensure!(body.len() == size && body.len() >= 48, "QLIE SystemData size mismatch");

    let v2_ok = lane_feedback::checksum(body) == checksum;
    let v1_ok = legacy_checksum(body) == checksum;
    ensure!(v1_ok || v2_ok, "QLIE SystemData checksum mismatch");

    let (seed, is_unicode) = resolve_seed_and_variant(&body[16..48], expected_key, v1_ok, v2_ok)?;
    let header_len = if is_unicode { 124 } else { 304 };
    ensure!(body.len() >= header_len, "QLIE SystemData truncated header");

    let mut r = Cursor::new(&body[header_len..]);
    let mut blocks = Vec::with_capacity(3);
    for _ in 0..3 {
        let len = r.count(LIMIT)?;
        blocks.push(r.bytes(len)?);
    }
    ensure!(
        header_len + r.pos == body.len(),
        "QLIE SystemData trailing body bytes"
    );

    let (values, arrays, array_types, array_shapes) = parse_svar_block(blocks[0], seed, is_unicode)?;
    let flog = parse_hash_block(blocks[1], is_unicode)?;
    let llog = parse_hash_block(blocks[2], is_unicode)?;
    Ok(NativeSystemData {
        values,
        arrays,
        array_types,
        array_shapes,
        flog,
        llog,
    })
}

#[cfg(test)]
pub(super) fn build_test_unicode_envelope(
    svar_entries: &[(&str, Value)],
    flog: &[(&str, i32)],
    llog: &[(&str, i32)],
    seed: u32,
) -> Vec<u8> {
    let mut svar = Vec::new();
    svar.extend_from_slice(&(svar_entries.len() as u32).to_le_bytes());
    for (name, val) in svar_entries {
        svar.extend_from_slice(&[0u8; 12]);
        let kind = match val {
            Value::Int(_) => 0u8,
            Value::Text(_) => 1u8,
        };
        svar.extend_from_slice(&[kind, 0u8]);
        svar.extend_from_slice(&0i32.to_le_bytes());
        tests::push_str(&mut svar, name, true);
        tests::push_str(&mut svar, "", true);
        svar.extend_from_slice(&[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        svar.extend_from_slice(&1u32.to_le_bytes());
        match val {
            Value::Int(v) => svar.extend_from_slice(&v.to_le_bytes()),
            Value::Text(s) => tests::push_str(&mut svar, s, true),
        }
    }
    tests::build_envelope(&svar, flog, llog, seed, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn push_str(out: &mut Vec<u8>, s: &str, unicode: bool) {
        if unicode {
            let units: Vec<u16> = s.encode_utf16().collect();
            out.extend_from_slice(&(units.len() as u16).to_le_bytes());
            for u in units {
                out.extend_from_slice(&u.to_le_bytes());
            }
        } else {
            let (bytes, _, _) = encoding_rs::SHIFT_JIS.encode(s);
            out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&bytes);
        }
    }

    fn build_hash_block(
        entries: &[(&str, i32)],
        unicode: bool,
        hash14: bool,
        use_wrl: bool,
    ) -> Vec<u8> {
        let buckets = 256usize;
        let mut table = Vec::new();
        let mut tail = Vec::new();
        for b in 0..buckets {
            let bucket_entries: Vec<_> = (b == 0).then_some(entries).into_iter().flatten().collect();
            if unicode {
                table.extend_from_slice(&(bucket_entries.len() as u32).to_le_bytes());
            } else {
                table.extend_from_slice(&(bucket_entries.len() as u16).to_le_bytes());
            }
            for (k, v) in bucket_entries {
                push_str(&mut table, k, unicode);
                let offset = tail.len() as u64;
                table.extend_from_slice(&offset.to_le_bytes());
                table.extend_from_slice(&0u32.to_le_bytes());
                tail.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut raw = table;
        raw.extend_from_slice(&tail);
        let mut payload = if use_wrl {
            word_run_length::encode_literals(&raw, LIMIT).unwrap()
        } else {
            byte_pair::encode_literals(&raw, LIMIT).unwrap()
        };
        lane_feedback::encrypt(&mut payload, HASH_SEED);
        let hdr_len = if hash14 { 68 } else { 32 };
        let mut block = vec![0u8; hdr_len];
        let sig = if hash14 { b"HashVer1.4" } else { b"HashVer1.3" };
        block[..sig.len()].copy_from_slice(sig);
        block[16..20].copy_from_slice(&(buckets as u32).to_le_bytes());
        block[20..24].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        block[24..28].copy_from_slice(&(tail.len() as u32).to_le_bytes());
        block[28..32].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        block.extend_from_slice(&payload);
        block
    }

    pub(super) fn build_envelope(
        svar_raw: &[u8],
        flog: &[(&str, i32)],
        llog: &[(&str, i32)],
        seed: u32,
        unicode: bool,
    ) -> Vec<u8> {
        let mut svar_enc = if unicode {
            word_run_length::encode_literals(svar_raw, LIMIT).unwrap()
        } else {
            byte_pair::encode_literals(svar_raw, LIMIT).unwrap()
        };
        lane_feedback::encrypt(&mut svar_enc, seed);
        let b1 = build_hash_block(flog, unicode, unicode, unicode);
        let b2 = build_hash_block(llog, unicode, unicode, unicode);

        let hdr_len = if unicode { 124 } else { 304 };
        let mut body = vec![0u8; hdr_len];
        body[..SIGNATURE.len()].copy_from_slice(SIGNATURE);
        let mut tag = *(if unicode { TAG_V2_UNICODE } else { TAG_V1_ANSI });
        lane_feedback::encrypt(&mut tag, seed);
        body[16..48].copy_from_slice(&tag);
        for blk in [&svar_enc, &b1, &b2] {
            body.extend_from_slice(&(blk.len() as u32).to_le_bytes());
            body.extend_from_slice(blk);
        }
        let checksum = if unicode {
            lane_feedback::checksum(&body)
        } else {
            legacy_checksum(&body)
        };
        let mut out = ENVELOPE_TAG.to_vec();
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn decodes_unicode_imosysdata12_svar_flog_llog() {
        let mut svar = Vec::new();
        svar.extend_from_slice(&3u32.to_le_bytes());
        // Record 0: scalar int ClearFlag = 1
        svar.extend_from_slice(&[0u8; 12]);
        svar.extend_from_slice(&[0u8, 0]);
        svar.extend_from_slice(&0i32.to_le_bytes());
        push_str(&mut svar, "ClearFlag", true);
        push_str(&mut svar, "", true);
        svar.extend_from_slice(&[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        svar.extend_from_slice(&1u32.to_le_bytes());
        svar.extend_from_slice(&1i32.to_le_bytes());
        // Record 1: 2D array Grid[2][2] = [10, 20, 30, 40]
        svar.extend_from_slice(&[0u8; 12]);
        svar.extend_from_slice(&[0u8, 0]);
        svar.extend_from_slice(&0i32.to_le_bytes());
        push_str(&mut svar, "Grid", true);
        push_str(&mut svar, "", true);
        svar.extend_from_slice(&[2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        svar.extend_from_slice(&4u32.to_le_bytes());
        for v in [10i32, 20, 30, 40] {
            svar.extend_from_slice(&v.to_le_bytes());
        }
        // Record 2: scalar string
        svar.extend_from_slice(&[0u8; 12]);
        svar.extend_from_slice(&[1u8, 0]);
        svar.extend_from_slice(&0i32.to_le_bytes());
        push_str(&mut svar, "PlayerName", true);
        push_str(&mut svar, "", true);
        svar.extend_from_slice(&[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        svar.extend_from_slice(&1u32.to_le_bytes());
        push_str(&mut svar, "Alice", true);

        let file = build_envelope(
            &svar,
            &[("cg\\ev01.png", 3)],
            &[("scenario/ch1.s@@start", 12)],
            3571677,
            true,
        );
        // Pass mismatched expected_key (81789) to verify automatic key recovery from tag.
        let parsed = decode(&file, 81789).unwrap();
        assert_eq!(parsed.values["clearflag"].integer().unwrap(), 1);
        assert_eq!(parsed.values["grid[3]"].integer().unwrap(), 40);
        assert_eq!(parsed.array_shapes["grid"], vec![2, 2]);
        assert_eq!(parsed.values["playername"].text(), "Alice");
        assert_eq!(parsed.flog, vec![("cg\\ev01.png".into(), 3)]);
        assert_eq!(parsed.llog, vec![("scenario/ch1.s@@start".into(), 12)]);
    }

    #[test]
    fn decodes_ansi_imosysdata12_with_byte_pair_and_hash13() {
        let mut svar = Vec::new();
        svar.extend_from_slice(&1u32.to_le_bytes());
        svar.extend_from_slice(&[0u8; 8]);
        svar.extend_from_slice(&[0u8, 0]);
        svar.extend_from_slice(&0i32.to_le_bytes());
        push_str(&mut svar, "#RunCount", false);
        push_str(&mut svar, "", false);
        svar.extend_from_slice(&[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);
        svar.extend_from_slice(&1u32.to_le_bytes());
        svar.extend_from_slice(&5i32.to_le_bytes());

        let file = build_envelope(&svar, &[("cg\\bg01.png", 1)], &[("startup.s@@reset", 10)], 8383788, false);
        let parsed = decode(&file, 81789).unwrap();
        assert_eq!(parsed.values["#runcount"].integer().unwrap(), 5);
        assert_eq!(parsed.flog, vec![("cg\\bg01.png".into(), 1)]);
        assert_eq!(parsed.llog, vec![("startup.s@@reset".into(), 10)]);
    }

    #[test]
    fn rejects_corrupted_checksum_or_tag() {
        let mut svar = Vec::new();
        svar.extend_from_slice(&0u32.to_le_bytes());
        let mut file = build_envelope(&svar, &[], &[], 81789, true);
        file[4] ^= 0xff;
        assert!(decode(&file, 81789).is_err());

        let mut bad_tag = build_envelope(&svar, &[], &[], 81789, true);
        bad_tag[12 + 20] ^= 0x55;
        let csum = lane_feedback::checksum(&bad_tag[12..]);
        bad_tag[4..8].copy_from_slice(&csum.to_le_bytes());
        assert!(decode(&bad_tag, 81789).is_err());
    }
}
