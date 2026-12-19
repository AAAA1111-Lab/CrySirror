// SPDX-License-Identifier: MPL-2.0
//! `VRAM_DESC` texture descriptors of PAK 0xa79. Pixel data lives after the
//! last RAM page: the descriptor's offset is relative to `file length −
//! header data size` (header word 8). Levels are stored largest first, each
//! face in turn for cube maps.
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::service::AssetReader;
use crysirror_resource::read_exact_at;

/// RSX texture formats used by the installed packages, as stored in the top
/// byte of descriptor word 5 (GCM format without the 0x80 bit and layout
/// flags).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `CELL_GCM_TEXTURE_A8R8G8B8`, swizzled.
    Argb8,
    /// `CELL_GCM_TEXTURE_COMPRESSED_DXT1`.
    Dxt1,
    /// `CELL_GCM_TEXTURE_COMPRESSED_DXT23`.
    Dxt3,
    /// `CELL_GCM_TEXTURE_COMPRESSED_DXT45`.
    Dxt5,
    /// `CELL_GCM_TEXTURE_G8B8` (UC3), swizzled, two bytes per texel.
    G8b8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VramDesc {
    pub name: String,
    /// Texture ID that material samplers refer to (descriptor word 3).
    pub id: u32,
    pub format: Format,
    /// RSX sampler component mapping in ARGB order, descriptor +0x16.
    pub remap: u16,
    pub width: u32,
    pub height: u32,
    pub levels: u32,
    /// 6 for cube maps, otherwise 1.
    pub faces: u32,
    /// Byte range relative to the texture base.
    pub offset: u64,
    pub size: u64,
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

impl VramDesc {
    /// Parse the 0x34-byte descriptor and its source name at `payload`.
    pub fn read(source: &dyn AssetReader, payload: u64) -> Result<Self> {
        let mut b = [0; 0x34 + 256];
        let avail = (source.len()?.saturating_sub(payload)).min(b.len() as u64) as usize;
        ensure!(avail >= 0x35, "short ND VRAM_DESC");
        read_exact_at(source, payload, &mut b[..avail])?;
        let format = match b[0x14] {
            5 => Format::Argb8,
            6 => Format::Dxt1,
            7 => Format::Dxt3,
            8 => Format::Dxt5,
            0xb => Format::G8b8,
            f => bail!("ND texture format {f:#x}"),
        };
        // +0x18 low byte is the face count; UC3 sets control bits above it
        // (0x7701, 0x17701, 0x7706).
        let (width, height, levels, faces) = (word(&b, 0x20), word(&b, 0x24), word(&b, 0x1c), word(&b, 0x18) & 0xff);
        ensure!(
            (1..=4096).contains(&width) && (1..=4096).contains(&height) && (1..=13).contains(&levels) && matches!(faces, 1 | 6) && word(&b, 0x28) == 1,
            "ND texture dimensions"
        );
        let end = b[0x34..avail].iter().position(|c| *c == 0).context("unterminated ND texture name")?;
        let name = std::str::from_utf8(&b[0x34..0x34 + end])?.to_owned();
        let d = Self { name, id: word(&b, 0xc), format, remap: u16::from_be_bytes([b[0x16], b[0x17]]), width, height, levels, faces, offset: word(&b, 4).into(), size: word(&b, 8).into() };
        ensure!(d.total_bytes() <= d.size, "ND texture size");
        Ok(d)
    }

    fn level_bytes(&self, level: u32) -> u64 {
        let (w, h) = ((self.width >> level).max(1) as u64, (self.height >> level).max(1) as u64);
        match self.format {
            Format::Argb8 => w * h * 4,
            Format::G8b8 => w * h * 2,
            Format::Dxt1 => w.div_ceil(4) * h.div_ceil(4) * 8,
            Format::Dxt3 | Format::Dxt5 => w.div_ceil(4) * h.div_ceil(4) * 16,
        }
    }

    /// Bytes of every level of every face.
    fn total_bytes(&self) -> u64 {
        (0..self.levels).map(|l| self.level_bytes(l)).sum::<u64>() * u64::from(self.faces)
    }

    /// Face order is +X, -X, +Y, -Y, +Z, -Z. Each face contains its
    /// complete mip chain; RSX aligns the start of the next face to 128 B.
    /// Preserve the texels of all six faces in a 3 by 2 atlas. The material
    /// shader selects the face and clamps samples to its texel centres.
    pub(crate) fn cube_atlas(&self, source: &dyn AssetReader, texture_base: u64) -> Result<crysirror_image::ImageSurface> {
        ensure!(self.faces == 6 && self.width == self.height, "expected square ND cubemap faces");
        let chain: u64 = (0..self.levels).map(|i|self.level_bytes(i)).sum();
        let stride = if self.size == chain * 6 { chain } else { chain.next_multiple_of(128) };
        ensure!(stride * 5 + chain <= self.size, "truncated ND cubemap mip chain");
        let mut atlas = crysirror_image::ImageSurface::filled(self.width*3, self.height*2, [0;4])?;
        let pitch = self.width as usize * 4;
        for face in 0..6 {
            let mut desc = self.clone();
            desc.offset = self.offset.checked_add(face * stride).context("ND cubemap offset")?;
            let surface = desc.decode(source, texture_base)?;
            for (row, src) in surface.rgba.chunks_exact(pitch).enumerate() {
                let dest = ((face as usize / 3 * self.height as usize + row) * 3 + face as usize % 3) * pitch;
                atlas.rgba[dest..dest + pitch].copy_from_slice(src);
            }
        }
        Ok(atlas)
    }

    /// Packed font masks select storage planes directly via their metrics.
    /// Deswizzle the bytes but do not apply the colour sampler's selectors.
    pub(crate) fn decode_storage(&self, source: &dyn AssetReader, texture_base: u64) -> Result<crysirror_image::ImageSurface> {
        self.decode_storage_level(source, texture_base, 0)
    }

    fn read_level(&self, source: &dyn AssetReader, texture_base: u64, level: u32) -> Result<Vec<u8>> {
        ensure!(level < self.levels, "ND texture mip outside descriptor");
        let preceding = (0..level).map(|i| self.level_bytes(i)).sum::<u64>();
        let len = self.level_bytes(level);
        ensure!(preceding + len <= self.size, "ND texture mip exceeds recorded range");
        let at = texture_base.checked_add(self.offset).and_then(|base| base.checked_add(preceding))
            .context("ND texture offset")?;
        let source_len = source.len()?;
        ensure!(at.checked_add(len).is_some_and(|end| end <= source_len), "ND texture outside package");
        let mut data = vec![0; len as usize];
        read_exact_at(source, at, &mut data)?;
        Ok(data)
    }

    fn decode_storage_level(&self, source: &dyn AssetReader, texture_base: u64, level: u32) -> Result<crysirror_image::ImageSurface> {
        let data = self.read_level(source, texture_base, level)?;
        decode_level(self.format, (self.width >> level).max(1), (self.height >> level).max(1), &data)
    }

    /// Preserve authored BC blocks and every authored level in storage order.
    /// This path excludes descriptors requiring a texture-lane remap.
    pub(crate) fn encode_native_2d_bc(&self, source: &dyn AssetReader, texture_base: u64) -> Result<Vec<u8>> {
        use crysirror_scene::program::{BcFormat, encode_bc_texture};
        ensure!(self.faces == 1 && self.remap == 0xaae4, "expected identity ND 2D BC texture");
        let format = match self.format {
            Format::Dxt1 => BcFormat::Bc1,
            Format::Dxt5 => BcFormat::Bc3,
            _ => bail!("ND texture cannot be sent as native BC1/BC3"),
        };
        let levels = (0..self.levels).map(|i| self.read_level(source, texture_base, i)).collect::<Result<Vec<_>>>()?;
        encode_bc_texture(self.width, self.height, format, levels)
    }

    /// The UC1 waterfall height mask stores explicit four-bit alpha
    /// endpoints in BC2. Carry its complete authored mip set unchanged.
    pub(crate) fn encode_uc1_bc2(&self,source:&dyn AssetReader,texture_base:u64)->Result<Vec<u8>> {
        use crysirror_scene::program::{BcFormat,encode_bc_texture};
        ensure!(self.faces==1 && self.remap==0xaae4 && self.format==Format::Dxt3,
            "expected identity ND BC2 texture");
        let levels=(0..self.levels).map(|i|self.read_level(source,texture_base,i)).collect::<Result<Vec<_>>>()?;
        encode_bc_texture(self.width,self.height,BcFormat::Bc2,levels)
    }

    pub(crate) fn encode_native_2d_bc_base(&self,source:&dyn AssetReader,texture_base:u64)->Result<Vec<u8>> {
        use crysirror_scene::program::{BcFormat,encode_authored_bc_prefix};
        ensure!(self.faces==1 && self.remap==0xaae4 && self.levels==1 && self.format==Format::Dxt1,
            "expected original one-level ND BC1 texture");
        encode_authored_bc_prefix(self.width,self.height,BcFormat::Bc1,vec![self.read_level(source,texture_base,0)?])
    }

    /// Decode an authored level of an ordinary two-dimensional texture.
    /// The first face and arbitrary descriptor remaps keep their original
    /// semantics; this API refuses cubes with their separate face pitch.
    #[cfg(test)]
    pub(crate) fn decode_2d_mip(&self, source: &dyn AssetReader, texture_base: u64, level: u32) -> Result<crysirror_image::ImageSurface> {
        ensure!(self.faces == 1, "expected an original ND 2D texture");
        let mut image = self.decode_storage_level(source, texture_base, level)?;
        if self.format == Format::Argb8 && self.remap != 0xaae4 {
            remap_argb(&mut image.rgba, self.remap)?;
        }
        Ok(image)
    }

    /// Decode the first level of the first face to RGBA8.
    pub fn decode(&self, source: &dyn AssetReader, texture_base: u64) -> Result<crysirror_image::ImageSurface> {
        let mut image = self.decode_storage(source, texture_base)?;
        // The unpacked format is ARGB, but UC3 also stores byte-reversed
        // color maps with 0xaa1b, e.g. the sky. BC normal maps have their
        // own channel selection in the material binding.
        if self.format == Format::Argb8 && self.remap != 0xaae4 {
            remap_argb(&mut image.rgba, self.remap)?;
        }
        Ok(image)
    }
}

/// Each output lane has two bits of source selection and two of control.
/// The decoded buffer uses RGBA, whereas both sets of selectors use ARGB.
fn remap_argb(rgba: &mut [u8], remap: u16) -> Result<()> {
    let mut indices = [0usize; 4];
    for (i, dst) in indices.iter_mut().enumerate() {
        let shift = ((i + 1) % 4) * 2;
        *dst = match (remap >> (8 + shift)) & 3 {
            0 => 4,
            1 => 5,
            2 => (((remap >> shift) as usize & 3) + 3) % 4,
            _ => bail!("reserved ND ARGB8 component control {remap:#06x}"),
        };
    }
    for p in rgba.chunks_exact_mut(4) {
        let src = [p[0], p[1], p[2], p[3], 0, 255];
        p.copy_from_slice(&indices.map(|i| src[i]));
    }
    Ok(())
}

/// RSX swizzled (Morton) texel index of (x, y) in a power-of-two surface.
fn swizzle(mut x: u32, mut y: u32, w: u32, h: u32) -> usize {
    let (mut out, mut bit, mut sw, mut sh) = (0usize, 0, w, h);
    while sw > 1 || sh > 1 {
        if sw > 1 {
            out |= ((x & 1) as usize) << bit;
            bit += 1;
            x >>= 1;
            sw >>= 1;
        }
        if sh > 1 {
            out |= ((y & 1) as usize) << bit;
            bit += 1;
            y >>= 1;
            sh >>= 1;
        }
    }
    out
}

pub fn decode_level(format: Format, width: u32, height: u32, data: &[u8]) -> Result<crysirror_image::ImageSurface> {
    use crysirror_image::block_compressed::{Block, decode};
    match format {
        Format::Dxt1 => decode(Block::Bc1, width, height, data),
        Format::Dxt3 => decode(Block::Bc2, width, height, data),
        Format::Dxt5 => decode(Block::Bc3, width, height, data),
        Format::Argb8 => {
            ensure!(width.is_power_of_two() && height.is_power_of_two(), "ND swizzled texture size");
            let n = (width * height) as usize;
            ensure!(data.len() >= n * 4, "short ND texture");
            let mut rgba = vec![0; n * 4];
            for y in 0..height {
                for x in 0..width {
                    let s = swizzle(x, y, width, height) * 4;
                    let d = ((y * width + x) * 4) as usize;
                    rgba[d..d + 4].copy_from_slice(&[data[s + 1], data[s + 2], data[s + 3], data[s]]);
                }
            }
            Ok(crysirror_image::ImageSurface { width, height, rgba })
        }
        // The two channels in memory order into red and green; blue 0,
        // alpha opaque. The installed uses (UC3 `col-square`, character
        // packages) have not been tied to a material role yet.
        Format::G8b8 => {
            ensure!(width.is_power_of_two() && height.is_power_of_two(), "ND swizzled texture size");
            let n = (width * height) as usize;
            ensure!(data.len() >= n * 2, "short ND texture");
            let mut rgba = vec![0; n * 4];
            for y in 0..height {
                for x in 0..width {
                    let s = swizzle(x, y, width, height) * 2;
                    let d = ((y * width + x) * 4) as usize;
                    rgba[d..d + 4].copy_from_slice(&[data[s], data[s + 1], 0, 255]);
                }
            }
            Ok(crysirror_image::ImageSurface { width, height, rgba })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::MemoryAssetReader;

    fn desc(format: u8, w: u32, levels: u32, size: u32) -> Vec<u8> {
        let mut b = vec![0; 0x40];
        for (at, v) in [(4, 0x10), (8, size), (0x18, 1), (0x1c, levels), (0x20, w), (0x24, w), (0x28, 1)] {
            b[at..at + 4].copy_from_slice(&v.to_be_bytes());
        }
        b[0x14] = format;
        b[0x34..0x38].copy_from_slice(b"t.n\0");
        b
    }

    #[test]
    fn cube_atlas_keeps_six_face_mip_offsets_and_orientation() -> Result<()> {
        let mut data = vec![0; 5 * 128 + 20];
        // Each 2x2 ARGB face has 16 bytes followed by a four-byte mip.
        for face in 0..6 {
            for i in 0..4 {
                let at = face * 128 + 4 * i;
                data[at..at + 4].copy_from_slice(&[255, (face * 20) as u8, i as u8, 0]);
            }
        }
        let d = VramDesc { name: "test".into(), id: 0, format: Format::Argb8, remap: 0xaae4,
            width: 2, height: 2, levels: 2, faces: 6, offset: 0, size: data.len() as u64 };
        let atlas = d.cube_atlas(&MemoryAssetReader(data.into()), 0)?;
        for face in 0..6 {
            for i in 0..4 {
                let at = (((face / 3 * 2 + i / 2) * 6) + face % 3 * 2 + i % 2) * 4;
                assert_eq!(&atlas.rgba[at..at+4], &[(face * 20) as u8, i as u8, 0, 255]);
            }
        }
        Ok(())
    }

    #[test]
    fn descriptor_bounds_and_formats() {
        let d = VramDesc::read(&MemoryAssetReader(desc(6, 8, 2, 40).into()), 0).unwrap();
        assert_eq!((d.format, d.width, d.levels, d.offset, d.name.as_str()), (Format::Dxt1, 8, 2, 0x10, "t.n"));
        // 8×8 DXT1 needs 32 + 8 bytes for two levels.
        assert!(VramDesc::read(&MemoryAssetReader(desc(6, 8, 2, 39).into()), 0).is_err());
        assert!(VramDesc::read(&MemoryAssetReader(desc(9, 8, 1, 64).into()), 0).is_err());
    }

    #[test]
    fn uc3_descriptor_selects_argb_lanes_after_morton_decode() -> Result<()> {
        for (map, expected) in [
            (0xaa1bu16, [20, 30, 40, 10]),
            (0xaae4, [30, 20, 10, 40]),
            (0xa9e4, [30, 20, 10, 255]),
        ] {
            let mut bytes = desc(5, 1, 1, 4);
            bytes[0x16..0x18].copy_from_slice(&map.to_be_bytes());
            bytes.extend([40, 30, 20, 10]);
            let file = MemoryAssetReader(bytes.into());
            let d = VramDesc::read(&file, 0)?;
            assert_eq!(d.decode_storage(&file, 0x30)?.rgba, [30, 20, 10, 40]);
            assert_eq!(d.decode(&file, 0x30)?.rgba, expected);
        }
        Ok(())
    }

    #[test]
    fn argb_is_morton_ordered() {
        assert_eq!([swizzle(1, 0, 4, 4), swizzle(0, 1, 4, 4), swizzle(2, 0, 4, 4), swizzle(1, 0, 4, 2)], [1, 2, 4, 1]);
        let mut data = vec![0; 16];
        data[4..8].copy_from_slice(&[255, 1, 2, 3]);
        let img = decode_level(Format::Argb8, 2, 2, &data).unwrap();
        assert_eq!(&img.rgba[4..8], &[1, 2, 3, 255]);
    }
}
