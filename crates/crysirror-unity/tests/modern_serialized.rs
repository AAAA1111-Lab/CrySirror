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
