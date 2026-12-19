// SPDX-License-Identifier: MPL-2.0
//! Independent original one-shots for accepted UC1 title input.
//! This is UI-only; never use the positional/gameplay cue scheduler.
use anyhow::{Context, Result, ensure};
use crate::sound::{Bank, Uc1MonoResampler, Uc1TitleCue};
use crysirror_core::service::{AudioParameters, AudioRequest, HostServices, PcmAudio, PcmBus};
use crysirror_core::state::ClientId;

pub(super) const FIRST_CHANNEL: u32 = 0x5531_1000;
const SLOTS: u32 = 255;
pub(super) const PROTOTYPE: &str = "sound1/config/prototypes.txt";

pub(super) struct Cue {
    clip: PcmAudio,
    gain: f32,
}

impl Cue {
    pub(super) fn prepare(bank: &Bank, resampler: &Uc1MonoResampler,
        text: &[u8], kind: Uc1TitleCue,
    ) -> Result<Self> {
        // This specialized front-end cue admits only the installed
        // nonpositional/unity-gain prototype, not similarly named
        // ambient or sequel sounds. The original duck-group routing
        // is an independent Scream bus policy; no global mix change.
        let text = std::str::from_utf8(text)?;
        let header = format!("(sound-proto \"{}\"", kind.label());
        let rows = text.lines().map(|line| line.split(';').next().unwrap_or("").trim())
            .skip_while(|&line| line != header)
            .skip(1).filter(|line| !line.is_empty()).take_while(|&line| line != ")")
            .collect::<Vec<_>>();
        ensure!(rows == [":volume 1.0", ":contract-type #x0001", ":duck-group 1"],
            "stock UC1 title cue prototype");
        let (clip, q15) = bank.uc1_title_cue_tape(kind, resampler)?;
        Ok(Self { clip, gain: f32::from(q15) / 32768. })
    }

    pub(super) fn fire(&self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        // 699C1C..699C8C chooses the first vacant instance bit,
        // excludes 255, and never cancels a still-playing prior cue.
        for channel in FIRST_CHANNEL..FIRST_CHANNEL + SLOTS {
            if host.audio_info(client, channel)?.is_some_and(|voice| voice.source_playing) {
                continue;
            }
            host.submit_audio(client, AudioRequest::PlayPcm { channel, source: self.clip.clone(),
                parameters: AudioParameters { bus: PcmBus::Ui, gain: self.gain,
                    ..Default::default() },
            }).context("publish stock UC1 title cue")?;
            break;
        }
        Ok(())
    }
}
