// SPDX-License-Identifier: MPL-2.0
use super::*;

fn probe(name: &str, method: &str) -> Result<Live> {
    let dir = PathBuf::from(std::env::var_os("UNITY_QA_PROBES").context("UNITY_QA_PROBES")?);
    let (live, _) = boot(&format!("managed-{method}"))?;
    let mut vm = live.domain.lock()?;
    let asm = vm.load_assembly(&std::fs::read(dir.join(name))?)?;
    let ty = name.split('.').next().unwrap();
    let result = vm.invoke_static(asm, ty, method, &[])?;
    ensure!(
        result == Some(Value::I32(0)),
        "{ty}.{method} stage {result:?}"
    );
    drop(vm);
    Ok(live)
}

#[test]
#[ignore = "installed Mono profile and StreamReadExactly built with MONO_PROFILE"]
fn installed_stream_buffer_visibility() -> Result<()> {
    probe("StreamReadExactly.exe", "Main")?;
    Ok(())
}

#[test]
#[ignore = "installed Mono profile and compiled FormatterSequence"]
fn installed_formatter_sequence() -> Result<()> {
    probe("FormatterSequence.exe", "Main")?;
    Ok(())
}

#[test]
#[ignore = "installed Mono profile and compiled Unity2D"]
fn installed_sorting_layer_properties() -> Result<()> {
    let live = probe("Unity2D.dll", "Layers")?;
    let e = &live.session.as_ref().context("Mono session")?.engine;
    ensure!(!e.sorting_layers.is_empty());
    eprintln!(
        "{}: {} sorting layers",
        e.unity_version,
        e.sorting_layers.len()
    );
    Ok(())
}

#[test]
#[ignore = "installed Mono profile and compiled Unity2D"]
fn installed_sprite_draw_order_and_camera_mask() -> Result<()> {
    let live = probe("Unity2D.dll", "Render")?;
    let e = &live.session.as_ref().context("Mono session")?.engine;
    let mut vm = live.domain.lock()?;
    let frame = crate::native::render::frame(e, &mut vm)?;
    let camera = frame
        .groups
        .iter()
        .rev()
        .find(|g| g.key.0 == -1)
        .context("sprite camera")?;
    let colors: Vec<_> = camera
        .parts
        .iter()
        .map(|p| p.part.vertices[0].color)
        .collect();
    assert_eq!(colors, [[0., 1., 0., 1.], [1., 0., 0., 1.]]);
    Ok(())
}

#[test]
#[ignore = "installed abdata manifest, Mono profile and compiled UnityResources"]
fn installed_resources_and_animation_references() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("UNITY_QA_PROBES").context("UNITY_QA_PROBES")?);
    let (live, _) = boot("managed-resources")?;
    let e = &live.session.as_ref().context("Mono session")?.engine;
    let mut vm = live.domain.lock()?;
    let asm = vm.load_assembly(&std::fs::read(dir.join("UnityResources.dll"))?)?;
    let clip = vm
        .invoke_static(asm, "UnityResources", "Clip", &[])?
        .context("clip")?;
    let id = e.world()?.id(&clip)?;
    let info = e.managed_type(&vm, "UnityEngine.AnimatorClipInfo")?;
    let name = if e.unity_version.starts_with("2017.") {
        "ClipInstanceToScriptingObject"
    } else {
        ensure!(vm.invoke_static(asm, "UnityResources", "TextBytes", &[])? == Some(Value::I32(0)));
        "InstanceIDToAnimationClipPPtr"
    };
    for (key, expected) in [(id, clip), (0, Value::Null)] {
        let resolved = vm.invoke_static(
            info.assembly,
            "UnityEngine.AnimatorClipInfo",
            name,
            &[Value::I32(key)],
        )?;
        ensure!(resolved == Some(expected), "animation clip lookup {key}");
    }

    // Cross-check every returned Hash128 against the raw class-290 body
    // independently of TypeTree field names, native hash packing or sorting.
    let path =
        crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, "abdata/abdata")?;
    let bundle = crate::bundle::Bundle::open(e.storage.open_asset(&path)?)?;
    let file =
        crate::SerializedFile::open(bundle.reader(bundle.nodes.first().context("manifest node")?))?;
    let raw = file.bytes(
        file.objects
            .iter()
            .find(|o| o.class_id == 290)
            .context("manifest")?,
    )?;
    let mut input = crate::Reader::new(&raw);
    input.string()?;
    let mut names = std::collections::BTreeMap::new();
    for _ in 0..input.count(8)? {
        names.insert(input.i32()?, input.string()?);
    }
    let variants = input.count(4)?;
    input.take(variants * 4)?;
    let mut expected = std::collections::BTreeMap::new();
    for _ in 0..input.count(24)? {
        let key = input.i32()?;
        let hash: String = input.take(16)?.iter().map(|b| format!("{b:02x}")).collect();
        expected.insert(key, hash);
        let n = input.count(4)?;
        input.take(n * 4)?;
    }
    ensure!(input.remaining() == 0 && !names.is_empty() && names.len() == expected.len());
    let result = vm
        .invoke_static(asm, "UnityResources", "Hashes", &[])?
        .context("hashes")?;
    let values = vm.array_values(&result)?;
    ensure!(values.len() == expected.len());
    for (v, key) in values.iter().zip(names.keys()) {
        ensure!(
            vm.get_string(v.as_object()?)? == expected[key],
            "manifest hash mismatch {key}"
        );
    }
    eprintln!("{} manifest hashes verified", expected.len());
    Ok(())
}
