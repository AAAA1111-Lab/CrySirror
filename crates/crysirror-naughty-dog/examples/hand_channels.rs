// SPDX-License-Identifier: MPL-2.0
//! Inspect native per-finger tracks: absolute keys relative to the ICE default,
//! additive keys relative to the identity delta. These are not final skin angles.
use anyhow::{Context, Result};
use crysirror_core::service::MemoryAssetReader;
use crysirror_naughty_dog::{anim, mesh::Loaded, skeleton};
fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let load = |p: &str| {
        Loaded::read(
            &MemoryAssetReader(std::fs::read(p).unwrap().into()),
            1 << 30,
        )
        .unwrap()
    };
    anyhow::ensure!(
        args.len() >= 4,
        "usage: hand_channels RIG.pak CLIPS.pak CLIP..."
    );
    let s = skeleton::of_package(&load(&args[1]))?.context("missing JOINT_HIERARCHY")?;
    let a = load(&args[2]);
    for n in &args[3..] {
        let (_, p) = anim::items(&a)
            .find(|(k, _)| k == n)
            .with_context(|| format!("missing {n}"))?;
        let c = anim::decode(&a, p, n, s.animated)?;
        let finger = |k: &str| {
            ["_index", "_middle", "_thumb", "_pinky", "_ring"]
                .iter()
                .any(|p| k.contains(p))
        };
        let mut hits = 0;
        for (i, _k) in s.names.iter().enumerate().filter(|(_, k)| finger(k)) {
            if c.joints.get(i).and_then(|t| t.rotation.as_ref()).is_some() {
                hits += 1
            }
        }
        println!(
            "{n} frames={} fps={} additive={} finger_rot_tracks={hits} unsupported={:?}",
            c.frames, c.fps, c.additive, c.unsupported
        );
        for k in [
            "r_wrist",
            "r_indexa",
            "r_indexb",
            "l_indexb",
            "l_middleb",
            "l_thumbb",
        ] {
            let i = s.names.iter().position(|z| z == k).unwrap();
            let reference = if c.additive {
                glam::Quat::IDENTITY
            } else {
                s.rest[i].1
            };
            println!(
                "{k} {:?}",
                c.joints.get(i).and_then(|t| t.rotation.as_ref()).map(|z| z
                    .iter()
                    .step_by((z.len() / 5).max(1))
                    .map(|q| (reference.angle_between(*q).to_degrees() * 10.).round() / 10.)
                    .collect::<Vec<_>>())
            );
        }
    }
    Ok(())
}
