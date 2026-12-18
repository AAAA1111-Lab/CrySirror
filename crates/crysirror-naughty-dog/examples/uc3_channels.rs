// SPDX-License-Identifier: MPL-2.0
//! Survey the UC3 raw-channel blocks of a clip package: per channel the
//! frame count, flag word, data size and leading halves.
//! `uc3_channels CLIP_PAK [CHANNEL_SID_HEX]`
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
    let only = args.get(1).map(|s| u32::from_str_radix(s, 16)).transpose()?;
    let mut starts: Vec<usize> = Vec::new();
    for (_, payload) in anim::items(&clips) {
        let Ok(raw) = clips.ptr(payload + 0xc) else { continue };
        let (Ok(_), Ok(datas)) = (clips.ptr(raw + 4), clips.ptr(raw + 8)) else { continue };
        for i in 0..clips.u32(raw)? as usize {
            if let Ok(d) = clips.ptr(datas + 4 * i) { starts.push(d); }
        }
    }
    starts.sort_unstable();
    for (name, payload) in anim::items(&clips) {
        let Ok(raw) = clips.ptr(payload + 0xc) else { continue };
        let (Ok(names), Ok(datas)) = (clips.ptr(raw + 4), clips.ptr(raw + 8)) else { continue };
        for i in 0..clips.u32(raw)? as usize {
            let (Ok(id), Ok(d)) = (clips.u32(names + 4 * i), clips.ptr(datas + 4 * i)) else { continue };
            if only.is_some_and(|o| o != id) { continue }
            let head = clips.u32(d)?;
            let Ok(at) = clips.ptr(d + 4) else { continue };
            let end = starts.iter().copied().find(|s| *s > d).unwrap_or(at);
            let halves = (end.saturating_sub(at)) / 2;
            let lead: Vec<String> = (0..14).map(|k| format!("{:.3}", clips.u16(at + 2 * k).map(f16).unwrap_or(f32::NAN))).collect();
            let frames = (head >> 16) as usize;
            let fits = |prefix: usize, v: usize| { let n = prefix + v * frames.saturating_sub(1); halves == n || halves == n + 1 };
            let class = [(7, 0), (7, 2), (7, 3), (10, 0), (10, 7), (10, 3), (10, 4)].iter().find(|&&(p, v)| fits(p, v)).map_or("?".to_owned(), |(p, v)| format!("{p}+{v}"));
            if std::env::var_os("CLASS_ONLY").is_some() { println!("{:04x} {class}", head & 0xffff); continue }
            println!("{name} {id:08x} frames {} flags {:04x} halves {halves} {class} | {}", head >> 16, head & 0xffff, lead.join(" "));
        }
    }
    Ok(())
}
