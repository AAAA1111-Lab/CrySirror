// SPDX-License-Identifier: MPL-2.0
//! Face-major cubemap packages. Each face (+X,-X,+Y,-Y,+Z,-Z) contains
//! the authored mip chain in GPU row order, including the small block tail.
use super::*;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Compression {
    Bc1,
    Bc3,
    Bc7,
    Bc6hUnsigned,
    Rgba8,
    Rgba16Float,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cube {
    pub edge: u32,
    pub levels: u32,
    pub format: Compression,
}

impl Cube {
    pub fn byte_len(self) -> Result<usize> {
        ensure!((1..=8192).contains(&self.edge), "cubemap dimensions");
        ensure!(
            (1..=self.edge.ilog2() + 1).contains(&self.levels),
            "cubemap mip count"
        );
        let mut len = 0usize;
        for level in 0..self.levels {
            len = len.checked_add(6 * self.level_bytes(level)).context("cube length overflow")?;
        }
        Ok(len)
    }

    fn level_bytes(self, level: u32) -> usize {
        let n = (self.edge >> level) as usize;
        let blocks = n.div_ceil(4).pow(2);
        match self.format {
            Compression::Bc1 => blocks * 8,
            Compression::Bc3 | Compression::Bc7 | Compression::Bc6hUnsigned => blocks * 16,
            Compression::Rgba8 => n * n * 4,
            Compression::Rgba16Float => n * n * 8,
        }
    }

    /// Lossless face-level transport; the shader-visible format is unchanged.
    /// Request one authored face-level at a time, so the producer never has
    /// to allocate an entire decrypted/decompressed source cube at once.
    pub fn encode_lossless(
        self,
        mut read: impl FnMut(usize, usize) -> Result<Vec<u8>>,
    ) -> Result<Vec<u8>> {
        ensure!(self.byte_len()? as u64 <= crysirror_core::limits::LARGE_ASSET_BYTES, "program cube limit");
        let mut payload = Vec::new();
        let mut lengths = Vec::with_capacity(6 * self.levels as usize);
        let mut offset = 0;
        for _ in 0..6 {
            for mip in 0..self.levels {
                let len = self.level_bytes(mip);
                let raw = read(offset, len)?;
                ensure!(raw.len() == len, "truncated source cubemap face level");
                let packed = lz4_flex::block::compress(&raw);
                let chosen = if packed.len() < raw.len() { packed.as_slice() } else { raw.as_slice() };
                lengths.push(chosen.len());
                payload.extend_from_slice(chosen);
                offset += len;
            }
        }
        glb(
            serde_json::json!({
                "asset":{"version":"2.0","generator":"crysirror program cube"},
                "buffers":[{"byteLength":payload.len()}],
                "extras":{"crysirror_cube":self,"crysirror_cube_lz4_lengths":lengths}
            }),
            &payload,
        )
    }

    pub fn encode(self, bytes: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            bytes.len() == self.byte_len()?,
            "invalid cubemap byte count"
        );
        glb(
            serde_json::json!({
                "asset":{"version":"2.0","generator":"crysirror program cube"},
                "buffers":[{"byteLength":bytes.len()}],
                "extras":{"crysirror_cube":self}
            }),
            bytes,
        )
    }

    pub fn decode(bytes: &[u8]) -> Result<(Self, &[u8])> {
        let (mut value, bin) = read_glb(bytes)?;
        let cube: Self = serde_json::from_value(
            value
                .pointer_mut("/extras/crysirror_cube")
                .context("missing cubemap descriptor")?
                .take(),
        )?;
        ensure!(
            bin.len() == cube.byte_len()?
                && value
                    .pointer("/buffers/0/byteLength")
                    .and_then(|n| n.as_u64())
                    == Some(bin.len() as u64),
            "invalid program cube length"
        );
        Ok((cube, bin))
    }
}

/// Both legacy raw and per-face/mip losslessly encoded transport. Reading
/// one subresource uses at most one scratch face-level; it is reused.
pub struct CubePayload<'a> {
    pub cube: Cube,
    bytes: &'a [u8],
    lengths: Option<Vec<usize>>,
}

impl<'a> CubePayload<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        let (value, bin) = read_glb(bytes)?;
        let cube: Cube = Cube::deserialize(value.pointer("/extras/crysirror_cube").context("missing cubemap descriptor")?)?;
        let Some(encoded) = value.pointer("/extras/crysirror_cube_lz4_lengths") else {
            ensure!(value.pointer("/buffers/0/byteLength").and_then(|n| n.as_u64())
                == Some(bin.len() as u64), "invalid program cube length");
            return Self::from_raw(cube, bin);
        };
        ensure!(cube.byte_len()? as u64 <= crysirror_core::limits::LARGE_ASSET_BYTES, "program cube limit");
        let chunks = encoded.as_array().context("program cube chunk table")?;
        ensure!(chunks.len() == 6 * cube.levels as usize, "program cube chunk count");
        let mut total = 0usize;
        let mut lengths = Vec::with_capacity(chunks.len());
        for (i, chunk) in chunks.iter().enumerate() {
            let len = chunk.as_u64().and_then(|len| usize::try_from(len).ok()).context("invalid program cube chunk length")?;
            ensure!(len > 0 && len <= cube.level_bytes(i as u32 % cube.levels), "invalid program cube chunk length");
            total = total.checked_add(len).context("program cube chunk length overflow")?;
            lengths.push(len);
        }
        ensure!(bin.len() == total.next_multiple_of(4)
            && value.pointer("/buffers/0/byteLength").and_then(|n| n.as_u64()) == Some(total as u64),
            "invalid program cube payload length");
        Ok(Self { cube, bytes: &bin[..total], lengths: Some(lengths) })
    }

    pub fn from_raw(cube: Cube, bytes: &'a [u8]) -> Result<Self> {
        ensure!(bytes.len() == cube.byte_len()?, "invalid cubemap upload length");
        Ok(Self { cube, bytes, lengths: None })
    }

    pub fn raw(&self) -> Option<&'a [u8]> {
        self.lengths.is_none().then_some(self.bytes)
    }

    pub fn for_each_level(&self, mut visit: impl FnMut(u32, u32, &[u8]) -> Result<()>) -> Result<()> {
        let mut offset = 0;
        let mut scratch = Vec::new();
        for face in 0..6 {
            for mip in 0..self.cube.levels {
                let expected = self.cube.level_bytes(mip);
                let len = self.lengths.as_ref().map_or(expected, |sizes| sizes[(face * self.cube.levels + mip) as usize]);
                let stored = &self.bytes[offset..offset + len];
                if len == expected {
                    visit(face, mip, stored)?;
                } else {
                    scratch.resize(expected, 0);
                    let decoded = lz4_flex::block::decompress_into(stored, &mut scratch)?;
                    ensure!(decoded == expected, "program cube face/mip size");
                    visit(face, mip, &scratch)?;
                }
                offset += len;
            }
        }
        Ok(())
    }
}

#[test]
fn packed_cube_preserves_arbitrary_half_float_bits_and_face_order() -> Result<()> {
    let cube = Cube { edge: 16, levels: 5, format: Compression::Rgba16Float };
    let bytes: Vec<u8> = (0..cube.byte_len()?).map(|i| ((i % 85) * (i / 8192 + 1)) as u8).collect();
    let packed = cube.encode_lossless(|at, len| Ok(bytes[at..at + len].to_vec()))?;
    assert!(packed.len() < bytes.len() / 2);
    let data = CubePayload::parse(&packed)?;
    assert_eq!(data.cube, cube);
    assert!(data.raw().is_none());
    let mut rebuilt = Vec::new();
    let mut levels = Vec::new();
    data.for_each_level(|face, mip, b| {
        levels.push((face, mip));
        rebuilt.extend_from_slice(b);
        Ok(())
    })?;
    assert_eq!(levels, (0..6).flat_map(|f| (0..5).map(move |m| (f,m))).collect::<Vec<_>>());
    assert_eq!(rebuilt, bytes);
    assert!(CubePayload::parse(&packed[..packed.len()-1]).is_err());
    let legacy = cube.encode(&bytes)?;
    assert_eq!(CubePayload::parse(&legacy)?.raw(), Some(bytes.as_slice()));
    assert!(cube.encode_lossless(|_, n| Ok(vec![0;n-1])).is_err());
    Ok(())
}

#[test]
fn six_faces_include_complete_block_tails() -> Result<()> {
    let cube = Cube {
        edge: 8,
        levels: 4,
        format: Compression::Bc1,
    };
    let mut data = Vec::new();
    for face in 0..6 {
        data.extend([face; 56]);
    }
    let package = cube.encode(&data)?;
    let (header, raw) = Cube::decode(&package)?;
    assert_eq!(header, cube);
    assert_eq!(raw, data);
    assert!(cube.encode(&data[8..]).is_err());
    let wrong = glb(serde_json::json!({"extras":"unrelated"}), &data)?;
    assert!(Cube::decode(&wrong).is_err());
    assert!(Cube::decode(&package[..package.len() - 1]).is_err());
    assert!(Cube { levels: 5, ..cube }.byte_len().is_err());
    Ok(())
}

#[test]
fn cube_sizes_distinguish_raw_pixels_and_bc_tail_blocks() -> Result<()> {
    for (format, bytes) in [
        (Compression::Rgba8, 504),
        (Compression::Rgba16Float, 1008),
        (Compression::Bc6hUnsigned, 288),
    ] {
        let cube = Cube {
            edge: 4,
            levels: 3,
            format,
        };
        assert_eq!(cube.byte_len()?, bytes);
        let raw = vec![42; bytes];
        assert_eq!(Cube::decode(&cube.encode(&raw)?)?, (cube, raw.as_slice()));
        assert!(cube.encode(&raw[1..]).is_err());
    }
    Ok(())
}
