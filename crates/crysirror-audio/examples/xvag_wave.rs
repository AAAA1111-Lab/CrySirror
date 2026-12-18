// SPDX-License-Identifier: MPL-2.0
//! Convert XVAG streams to PCM16 WAVE (the stereo projection for MPEG).
//!
//! `xvag_wave IN.xvag OUT.wav [...]`
use anyhow::{Context, Result};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    for pair in args.chunks(2) {
        let [input, output] = pair else { anyhow::bail!("usage: xvag_wave IN.xvag OUT.wav [...]") };
        let bytes = std::fs::read(input).with_context(|| input.clone())?;
        let header = crysirror_audio::xvag::Header::parse(&bytes)?;
        let wave = crysirror_audio::xvag::to_wave(&bytes)?;
        println!("{input}: codec {} channels {} rate {} frames {} factor {} subsongs {}", header.codec, header.channels, header.rate, header.frames, header.factor, header.subsongs);
        std::fs::write(output, wave)?;
    }
    Ok(())
}
