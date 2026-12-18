// SPDX-License-Identifier: MPL-2.0
//! Print a camera clip's joint and `apReference` samples.
//! `camera_clip CLIP_PAK CLIP [ANIMATED_JOINTS] [STEP]`
use anyhow::{Context, Result};
use crysirror_core::service::MemoryAssetReader;
use crysirror_naughty_dog::{anim, mesh::Loaded};

fn f16(h: u16) -> f32 {
    let (sign, exp, man) = (if h >> 15 != 0 { -1. } else { 1. }, i32::from(h >> 10) & 0x1f, f32::from(h & 0x3ff));
    sign * if exp == 0 { man * 2f32.powi(-24) } else { (1. + man / 1024.) * 2f32.powi(exp - 15) }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let clips = Loaded::read(&MemoryAssetReader(std::fs::read(args.first().context("CLIP_PAK")?)?.into()), 1 << 30)?;
    let name = args.get(1).context("CLIP")?;
    let animated = args.get(2).map_or(Ok(2), |s| s.parse())?;
    let step = args.get(3).map_or(Ok(10), |s| s.parse())?;
    let (_, payload) = anim::items(&clips).find(|(n, _)| n == name).context("clip not found")?;
    println!("hierarchy {:08x}", anim::hierarchy(&clips, payload)?);
    // `CLIP_WORDS=1`: the payload and raw-channel block words (`*` marks a pointer).
    if std::env::var_os("CLIP_WORDS").is_some() {
        let pointers: std::collections::HashSet<usize> = clips.pointers().collect();
        let dump = |label: &str, at: usize, n: usize| {
            let words: Vec<String> = (0..n).map(|i| at + 4 * i).map(|a| format!("{:08x}{}", clips.u32(a).unwrap_or(0), if pointers.contains(&a) { "*" } else { "" })).collect();
            println!("{label} @{at:#x}: {}", words.join(" "));
        };
        dump("payload", payload, 12);
        if let Ok(raw) = clips.ptr(payload + 0xc) {
            dump("raw", raw, 12);
            // UC3: `{count, names, data}`; print each channel's halves.
            if let (Ok(names), Ok(datas)) = (clips.ptr(raw + 4), clips.ptr(raw + 8)) {
                let n = clips.u32(raw).unwrap_or(0) as usize;
                for i in 0..n.min(16) {
                    let (Ok(name), Ok(d)) = (clips.u32(names + 4 * i), clips.ptr(datas + 4 * i)) else { continue };
                    dump(&format!("  ch {name:08x}"), d, 6);
                    let Ok(at) = clips.ptr(d + 4) else { continue };
                    let half = |k: usize| clips.u16(at + 8 + 2 * k).map(f16).unwrap_or(f32::NAN);
                    let first: Vec<String> = (0..24).map(|k| format!("{:.4}", half(k))).collect();
                    println!("    halves {}", first.join(" "));
                }
            }
            for i in 0..4 {
                if let Ok(e) = clips.ptr(raw + 8 + 4 * i) { dump("  entry", e, 8); }
                if let Ok(e) = clips.ptr(raw + 4 * i) { dump("  at", e, 8); }
            }
        }
    }
    for (name, stride, components, frames) in anim::raw_channels(&clips, payload) {
        println!("raw channel {name:08x} stride {stride} components {components} frames {frames}");
        for (f, v) in anim::raw_samples(&clips, payload, name).iter().enumerate().step_by(step.max(1)) {
            println!("    {f}: {v:?}");
        }
    }
    let clip = anim::decode(&clips, payload, name, animated)?;
    println!("{} frames at {} fps, {} joints, unsupported {:?}", clip.frames, clip.fps, clip.joints.len(), clip.unsupported);
    for (j, t) in clip.joints.iter().enumerate() {
        for f in (0..clip.frames).step_by(step.max(1)) {
            let tr = t.translation.as_ref().and_then(|v| v.get(f));
            let r = t.rotation.as_ref().and_then(|v| v.get(f));
            println!("  joint {j} frame {f}: t {tr:?} r {r:?}");
        }
    }
    for (f, (p, q)) in clip.align.iter().enumerate().step_by(step.max(1)) {
        println!("  align {f}: {p:?} {q:?}");
    }
    for (f, (p, q)) in clip.ap_reference.iter().enumerate().step_by(step.max(1)) {
        println!("  apReference {f}: {p:?} {q:?}");
    }
    Ok(())
}
