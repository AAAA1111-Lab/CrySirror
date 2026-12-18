// SPDX-License-Identifier: MPL-2.0
//! Per-joint channel summary of a decoded clip: which joints carry
//! translation/rotation/scale and the scale range, to spot collapsed
//! joints. `clip_scales SKELETON_PAK CLIP_PAK CLIP`
use anyhow::{Context, Result};
use crysirror_core::service::MemoryAssetReader;
use crysirror_naughty_dog::{anim, mesh::Loaded, skeleton};

fn load(path: &str) -> Result<Loaded> {
    Loaded::read(&MemoryAssetReader(std::fs::read(path)?.into()), 1 << 30)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let skel = skeleton::of_package(&load(args.first().context("SKELETON_PAK")?)?)?.context("no skeleton")?;
    let clips = load(args.get(1).context("CLIP_PAK")?)?;
    let name = args.get(2).context("CLIP")?;
    let (_, payload) = anim::items(&clips).find(|(n, _)| n == name).context("clip not found")?;
    let clip = anim::decode(&clips, payload, name, skel.animated)?;
    println!("{} joints ({} animated), clip {} frames, unsupported {:?}", skel.names.len(), skel.animated, clip.frames, clip.unsupported);
    for (j, t) in clip.joints.iter().enumerate() {
        let s = t.scale.as_ref().map(|v| v.iter().fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s.min_element()), hi.max(s.max_element()))));
        let tr = t.translation.as_ref().and_then(|v| v.first()).map(|v| v.to_array());
        println!("{j:3} {:24} t {:?} r {} s {:?}", skel.names.get(j).map_or("?", |s| s.as_str()), tr, t.rotation.is_some(), s);
    }
    Ok(())
}
