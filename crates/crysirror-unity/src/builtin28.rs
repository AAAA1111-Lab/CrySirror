// SPDX-License-Identifier: MPL-2.0
//! The stripped format-28 built-in Texture2D layout verified from the
//! official 7000.0.0b1 non-development Linux CoreCLR Player support package.
//! The bundled data keeps its original writer revision and target stamp.
use crate::{
    ObjectInfo, Reader, SerializedFile, class_id,
    managed::{Fields, Value},
};
use anyhow::{Result, ensure};

pub(crate) const WRITER_VERSION: &str = "7000.0.0a21";
pub(crate) const WRITER_TARGET: i32 = 5;
const TEXTURE2D_HASH: [u8; 16] = [
    0x53, 0x1d, 0xc9, 0x67, 0x41, 0x90, 0x69, 0xc9, 0x46, 0x79, 0x3c, 0x64, 0x68, 0x76, 0x5d, 0xbe,
];

pub(crate) fn matches(file: &SerializedFile, info: &ObjectInfo) -> bool {
    file.format == 28
        && file.unity_version == WRITER_VERSION
        && file.platform == WRITER_TARGET
        && file.object(info.path_id) == Some(info)
        && info.class_id == class_id::TEXTURE_2D
        && file.externals.is_empty()
        && file.ref_types.is_empty()
        && info
            .type_index
            .and_then(|i| file.types.get(i))
            .is_some_and(|t| t.type_hash == TEXTURE2D_HASH && t.tree.is_none())
}

pub(crate) fn decode(file: &SerializedFile, info: &ObjectInfo) -> Result<Fields> {
    texture(&file.bytes(info)?)
}

fn texture(bytes: &[u8]) -> Result<Fields> {
    let mut r = Reader::new(bytes);
    let name = r.string()?;
    ensure!(
        !name.is_empty() && name.len() <= 4096,
        "invalid built-in texture name"
    );
    ensure!(r.u32()? == 0, "unverified built-in texture prefix");
    let (w, h, total) = (r.u32()?, r.u32()?, r.u32()?);
    ensure!(
        r.u32()? == 0,
        "stripped built-in texture mips are not supported"
    );
    let (format, mip_count) = (r.i32()?, r.u32()?);
    ensure!(
        matches!(format, 1 | 2 | 4),
        "unverified built-in texture format {format}"
    );
    // Do not infer labels for bit flags not needed to decode these resources.
    let metadata_flags = r.u32()?;
    ensure!(
        metadata_flags <= 1 && r.take(12)?.iter().all(|&b| b == 0),
        "unverified built-in texture flags"
    );
    ensure!(
        r.u32()? == 1 && r.u32()? == 2,
        "expected one built-in 2D texture image"
    );
    let (filter, aniso, mip_bias) = (r.i32()?, r.i32()?, r.f32()?);
    let (wrap_u, wrap_v, wrap_w) = (r.i32()?, r.i32()?, r.i32()?);
    let (lightmap, color) = (r.i32()?, r.i32()?);
    ensure!(
        r.u32()? == 0 && mip_bias.is_finite() && matches!(color, 0 | 1),
        "unverified built-in texture platform payload"
    );
    let data = r.bytes()?;
    ensure!(
        r.remaining() == 16 && r.take(16)?.iter().all(|&b| b == 0),
        "unverified external built-in texture payload"
    );
    ensure!(
        usize::try_from(total)? == data.len(),
        "built-in texture byte count mismatch"
    );
    let expected = if w == 0 && h == 0 {
        ensure!(
            mip_count == 1,
            "empty built-in texture has invalid mip count"
        );
        0
    } else {
        ensure!(
            (1..=16_384).contains(&w)
                && (1..=16_384).contains(&h)
                && u64::from(w) * u64::from(h) * 4 <= crysirror_image::MAX_DECODED_BYTES as u64
                && (1..=w.max(h).ilog2() + 1).contains(&mip_count),
            "invalid built-in texture size or mips"
        );
        (0..mip_count).try_fold(0usize, |acc, mip| {
            let len = crate::unity6::encoded_size(format, (w >> mip).max(1), (h >> mip).max(1))?;
            acc.checked_add(len)
                .ok_or_else(|| anyhow::anyhow!("built-in mip size overflow"))
        })?
    };
    ensure!(
        expected == data.len(),
        "built-in texture mip bytes mismatch"
    );

    let integer = |key: &str, value: i64| (key.to_owned(), Value::Int(value));
    Ok(Fields(vec![
        ("m_Name".into(), Value::String(name)),
        integer("m_Width", w.into()),
        integer("m_Height", h.into()),
        integer("m_TextureFormat", format.into()),
        integer("m_MipCount", mip_count.into()),
        integer("m_ImageCount", 1),
        integer("m_TextureDimension", 2),
        integer("m_LightmapFormat", lightmap.into()),
        integer("m_ColorSpace", color.into()),
        (
            "m_TextureSettings".into(),
            Value::Struct(Fields(vec![
                integer("m_FilterMode", filter.into()),
                integer("m_Aniso", aniso.into()),
                ("m_MipBias".into(), Value::Float(mip_bias.into())),
                integer("m_WrapU", wrap_u.into()),
                integer("m_WrapV", wrap_v.into()),
                integer("m_WrapW", wrap_w.into()),
            ])),
        ),
        ("image data".into(), Value::Bytes(data.to_vec())),
    ]))
}
