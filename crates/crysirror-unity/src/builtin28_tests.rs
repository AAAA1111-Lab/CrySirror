// SPDX-License-Identifier: MPL-2.0
use super::*;
use crate::native::assets::{Files, Source};
use crysirror_core::{service::MemoryAssetReader, state::ClientId};
use std::path::PathBuf;

const BUILTIN: &str = "library/unity default resources";

fn official_root() -> Result<PathBuf> {
    std::env::var_os("UNITY_7_CORECLR_SUPPORT_DATA")
        .map(PathBuf::from)
        .context("UNITY_7_CORECLR_SUPPORT_DATA")
}
fn read(bytes: Vec<u8>) -> Result<SerializedFile> {
    SerializedFile::open(Arc::new(MemoryAssetReader(bytes.into())))
}

#[test]
#[ignore = "requires exact official 7000.0.0b1 nondevelopment Linux CoreCLR built-in resources"]
fn unity7_coreclr_builtin28_reads_real_texture_assets_from_package() -> Result<()> {
    let root = official_root()?;
    let state = PathBuf::from(
        std::env::var_os("UNITY_7_CORECLR_SUPPORT_STATE")
            .context("UNITY_7_CORECLR_SUPPORT_STATE")?,
    );
    std::fs::create_dir(&state).context("fresh support test state")?;
    let mut vfs = crysirror_runtime::vfs::DiskVfs::new(&root, &state)?;
    let client = ClientId(1);
    vfs.register(client, "unity", "coreclr-28-builtins")?;
    let mut files = Files::new(vfs.storage(client)?, "Data", TreeRegistry::default());
    let container = files.player_file(BUILTIN)?;
    let file = &files.files[container].file;
    ensure!(
        file.format == 28
            && file.unity_version == "7000.0.0a21"
            && file.platform == 5
            && file.objects.len() == 123
            && file.types.len() == 8
            && file.externals.is_empty()
            && file.types.iter().all(|t| t.tree.is_none())
    );
    let mut decoded = 0;
    let mut empty = 0;
    let mut checksum = 0xcbf29ce484222325u64;
    let mut formats = std::collections::BTreeSet::new();
    let no_stream = |_: &str| -> Option<Arc<dyn AssetReader>> {
        panic!("an official inline built-in asked for external data")
    };
    for info in file
        .objects
        .iter()
        .filter(|o| o.class_id == class_id::TEXTURE_2D)
    {
        let fields = files.decode(Source {
            file: container,
            path_id: info.path_id,
        })?;
        if info.path_id == 10103 {
            ensure!(
                fields.string("m_Name") == Some("Font Texture")
                    && fields.int("m_Width") == Some(0)
                    && fields.int("m_Height") == Some(0)
            );
            ensure!(crate::unity6::texture_2d(&fields, &no_stream).is_err());
            empty += 1;
            continue;
        }
        formats.insert(fields.int("m_TextureFormat").context("actual format")?);
        let out = crate::unity6::texture_2d(&fields, &no_stream)?;
        for byte in info
            .path_id
            .to_le_bytes()
            .into_iter()
            .chain(out.width.to_le_bytes())
            .chain(out.height.to_le_bytes())
            .chain(out.rgba.iter().copied())
        {
            checksum = (checksum ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        decoded += 1;
        if info.path_id == 11001 {
            ensure!(fields.string("m_Name") == Some("box") && (out.width, out.height) == (12, 12));
        }
        if info.path_id == 10001 {
            let mip = crate::unity6::TextureLevel::select(&fields, 7)?.decode(&no_stream)?;
            ensure!((mip.width, mip.height) == (1, 1));
            ensure!(crate::unity6::TextureLevel::select(&fields, 8).is_err());
        }
    }
    ensure!(formats == [1, 2, 4].into_iter().collect());
    ensure!(decoded == 35 && empty == 1 && checksum == 0xa396641356173285);
    let font = file
        .object(10102)
        .context("original LegacyRuntime Font object")?;
    ensure!(
        font.class_id == 128 && file.decode(font).is_err(),
        "must not claim Font decoding"
    );
    println!(
        "builtin28: 123 official objects, 35 real textures decoded to RGBA, 1 empty placeholder, exact independent pixel checksum {checksum:016x}"
    );
    Ok(())
}

#[test]
#[ignore = "requires the same exact official Format 28 source for bounded mutation controls"]
fn unity7_coreclr_builtin28_rejects_unverified_metadata_and_payload_shapes() -> Result<()> {
    let root = official_root()?;
    let bytes = std::fs::read(root.join("Data/Resources/unity default resources"))?;
    let file = read(bytes.clone())?;
    let texture = *file.object(11001).context("actual box texture")?;
    let metadata_end = 48 + u32::from_be_bytes(bytes[20..24].try_into()?) as usize;
    let mut bad = bytes.clone();
    bad[32..40].copy_from_slice(&(metadata_end as u64 - 1).to_be_bytes());
    ensure!(read(bad).is_err(), "metadata/data overlap accepted");
    let mut bad = bytes.clone();
    bad[0x40] = 1; // type-tree flag of this exact original layout
    if let Ok(invalid) = read(bad) {
        ensure!(
            invalid
                .object(11001)
                .is_none_or(|info| !builtin28::matches(&invalid, info))
        );
    }
    let mut bad = bytes.clone();
    bad[48 + builtin28::WRITER_VERSION.len() + 1] = 6; // platform stamp
    let invalid = read(bad)?;
    ensure!(
        invalid
            .decode(invalid.object(11001).context("box texture")?)
            .is_err()
    );

    let mut bad = bytes.clone();
    bad[0x91] ^= 1; // Texture2D TypeHash in this specific file only
    let invalid = read(bad)?;
    ensure!(invalid.decode(invalid.object(11001).unwrap()).is_err());
    let mut bad = bytes.clone();
    let last = texture.offset as usize + texture.size as usize - 1;
    bad[last] = 1;
    let invalid = read(bad)?;
    ensure!(invalid.decode(invalid.object(11001).unwrap()).is_err());
    let mut bad = bytes;
    let w = texture.offset as usize + 12;
    bad[w..w + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    let invalid = read(bad)?;
    ensure!(invalid.decode(invalid.object(11001).unwrap()).is_err());
    println!(
        "builtin28: rejects overlap, unknown metadata/TypeHash, external payload, and oversized dimensions"
    );
    Ok(())
}
