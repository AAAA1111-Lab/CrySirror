// SPDX-License-Identifier: MPL-2.0
use crysirror_core::service::MemoryAssetReader;
use crysirror_unity::{SerializedFile, bundle::Bundle, class_id};
use std::sync::Arc;

#[test]
#[ignore = "requires the original UnityDataTools v23, v26 and v29 build samples"]
fn official_unity_6_and_7_archives() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::var_os("UNITY_DATA_TOOLS_ASSETS").unwrap());
    let open_bundle = |name: &str| {
        let bytes = std::fs::read(root.join(name))?;
        Bundle::open(Arc::new(MemoryAssetReader(bytes.into())))
    };

    let bundle = open_bundle("unity66-serializationdemo")?;
    assert_eq!(bundle.engine_version, "6000.6.0b3");
    let file = SerializedFile::open(bundle.reader(&bundle.nodes[0]))?;
    assert_eq!(file.format, 23);
    assert_eq!(file.objects.len(), 3);
    let archive = file
        .objects
        .iter()
        .find(|o| o.class_id == class_id::ASSET_BUNDLE)
        .unwrap();
    assert!(file.decode(archive)?.array("m_Container").is_some());

    for (bundle_path, version, file_format) in [
        ("unity66-scenes-lz4", "6000.7.0b2", 26),
        (
            "UnityDataTools/TestCommon/Data/LeadingEdgeBuilds/AssetBundlesLz4/scenes",
            "7000.0.0b2",
            29,
        ),
    ] {
        let bundle = open_bundle(bundle_path)?;
        assert_eq!(bundle.engine_version, version);
        for name in ["BuildPlayer-Scene1", "BuildPlayer-Scene2"] {
            let file = SerializedFile::open(bundle.reader(bundle.node(name).unwrap()))?;
            assert_eq!(file.format, file_format);
            assert_eq!(file.unity_version, version);
            assert_eq!(file.objects.len(), 6);
            let transform = file
                .objects
                .iter()
                .find(|o| o.class_id == class_id::TRANSFORM)
                .unwrap();
            let fields = file.decode(transform)?;
            assert!(fields.fields("m_LocalPosition").is_some());
            let owner = fields.pptr("m_GameObject").unwrap();
            let game_object = file.object(owner.path_id).unwrap();
            assert_eq!(game_object.class_id, class_id::GAME_OBJECT);
            assert!(
                file.decode(game_object)?
                    .string("m_Name")
                    .is_some_and(|name| !name.is_empty())
            );
        }
    }
    let content = root.join("UnityDataTools/TestCommon/Data/LeadingEdgeBuilds/ContentDirectory");
    let mut checked = 0;
    for entry in std::fs::read_dir(content)? {
        let path = entry?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("cf") {
            continue;
        }
        let bytes = std::fs::read(path)?;
        let file = SerializedFile::open(Arc::new(MemoryAssetReader(bytes.into())))?;
        assert_eq!(file.format, 29);
        assert!(!file.objects.is_empty());
        checked += 1;
    }
    assert_eq!(checked, 15);
    Ok(())
}

#[test]
#[ignore = "set UNITY_2019_STOCK_ASSETS to the extracted original Win64 support resources"]
fn original_unity_2019_resource_envelopes() -> anyhow::Result<()> {
    let root = std::path::PathBuf::from(std::env::var("UNITY_2019_STOCK_ASSETS")?);
    for (release, writer, format) in [
        ("2019.1.15f1", "2019.1.0b1", 19),
        ("2019.2.23f1", "2019.2.0a7", 20),
        ("2019.3.17f1", "2019.3.3f1", 21),
    ] {
        let bytes = std::fs::read(root.join(release).join("unity default resources"))?;
        let file = SerializedFile::open(Arc::new(MemoryAssetReader(bytes.into())))?;
        assert_eq!(
            (file.unity_version.as_str(), file.platform, file.format),
            (writer, 5, format)
        );
        assert_eq!(file.types.len(), 9);
        assert!(file.objects.len() >= 60);
        let cube = file.object(10202).expect("original built-in Cube path ID");
        assert_eq!(cube.class_id, class_id::MESH);
        let member = file.bytes(cube)?;
        assert_eq!(
            crysirror_unity::reader::Reader::new(&member).string()?,
            "Cube"
        );
        assert!(file.tree(cube).is_none());
        eprintln!(
            "{release} Win64: format {format}, writer {writer}, {} objects",
            file.objects.len()
        );
    }
    Ok(())
}

/// Format 20 stores reference rows with trees and leaves their identity
/// strings to the later format. Two rows exercise the record boundary.
#[test]
fn format20_reference_rows_without_identity_strings() -> anyhow::Result<()> {
    let mut meta = b"2019.2.0a7\0".to_vec();
    let i32s = |out: &mut Vec<u8>, words: &[i32]| {
        for word in words {
            out.extend_from_slice(&word.to_le_bytes());
        }
    };
    i32s(&mut meta, &[5]);
    meta.push(1); // type trees
    i32s(&mut meta, &[0, 0, 0, 0, 2]); // types, objects, scripts, externals, references
    for class in [1, 4] {
        i32s(&mut meta, &[class]);
        meta.push(0);
        meta.extend_from_slice(&(-1_i16).to_le_bytes());
        meta.extend_from_slice(&[0; 16]);
        let names = b"int\0Base\0";
        i32s(&mut meta, &[1, names.len() as i32]);
        meta.extend_from_slice(&[1, 0, 0, 0]);
        i32s(&mut meta, &[0, 4, 4, 0, 0]);
        meta.extend_from_slice(&[0; 8]);
        meta.extend_from_slice(names);
    }
    meta.push(0); // user information
    let end = 20 + meta.len() as u32;
    let mut file = Vec::new();
    for word in [meta.len() as u32, end, 20, end] {
        file.extend_from_slice(&word.to_be_bytes());
    }
    file.extend_from_slice(&[0; 4]);
    file.extend(meta);
    let opened = SerializedFile::open(Arc::new(MemoryAssetReader(file.into())))?;
    assert_eq!(opened.format, 20);
    assert!(opened.ref_types.is_empty());
    Ok(())
}
