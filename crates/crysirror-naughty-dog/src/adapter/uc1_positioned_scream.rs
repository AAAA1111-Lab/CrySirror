// SPDX-License-Identifier: MPL-2.0
//! UC1's exact five-tone Dive Boat under-deck cue. Live voices share one
//! host update, but retain independent source clocks and stereo direction.
use crate::sound::{
    Bank, Uc1ListenerFrame, Uc1MonoResampler, Uc1SinkingPrototype, Uc1ToneVoice,
    uc1_stereo_sector_gains,
};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::{
    AssetReader, AudioParameters, AudioRequest, HostServices, PcmAudio, PcmBus,
};
use crysirror_core::state::ClientId;
use glam::Vec3;
use std::sync::Arc;

pub(super) const FIRST_CHANNEL: u32 = 0x5331_1000;
const VOICES: usize = 5;

type CameraView = ([f32; 3], [f32; 3], [f32; 3], f32);

struct Prepared {
    prototype: Uc1SinkingPrototype,
    voice: [(Uc1ToneVoice, PcmAudio); VOICES],
    bank_volume: u8,
}

struct Instance {
    handle: u32,
    source: [f32; 3],
    volume: f32,
    last: [[f32; 2]; VOICES],
}

#[derive(Default)]
pub(super) struct Cue {
    preparing: Option<std::thread::JoinHandle<Result<Prepared>>>,
    prepared: Option<Prepared>,
    queued: Option<(u32, [f32; 3], f32)>,
    instance: Option<Instance>,
}

impl Cue {
    pub(super) fn prepare(
        &mut self,
        bank: Bank,
        prototype: Arc<dyn AssetReader>,
        elf: Arc<dyn AssetReader>,
    ) -> Result<()> {
        ensure!(
            self.prepared.is_none() && self.preparing.is_none(),
            "UC1 Scream already prepared"
        );
        self.preparing = Some(
            std::thread::Builder::new()
                .name("uc1-scream-dry-pcm".into())
                .spawn(move || {
                    let data = super::read_all(prototype.as_ref(), 1 << 20)?;
                    let prototype = Uc1SinkingPrototype::read(&data)?;
                    let resampler = Uc1MonoResampler::from_asset(elf.as_ref())?;
                    let bank_sound = bank
                        .sounds
                        .get(Uc1SinkingPrototype::NAME)
                        .context("UC1 sinking bank sound absent")?;
                    ensure!(bank_sound.volume <= 127, "unknown Scream handler gain");
                    let sources = bank.uc1_prepare_underdeck_sources(Uc1SinkingPrototype::NAME)?;
                    let voice = sources
                        .iter()
                        .map(|src| Ok((src.packet, src.render_tape(&resampler, [0; 3])?)))
                        .collect::<Result<Vec<_>>>()?
                        .try_into()
                        .map_err(|_| anyhow::anyhow!("invalid UC1 sinking channel count"))?;
                    Ok(Prepared {
                        prototype,
                        voice,
                        bank_volume: bank_sound.volume,
                    })
                })?,
        );
        Ok(())
    }

    pub(super) fn enqueue(
        &mut self,
        handle: u32,
        source: [f32; 3],
        volume: f32,
        pitch: f32,
    ) -> Result<()> {
        ensure!(
            source.into_iter().all(f32::is_finite)
                && volume.is_finite()
                && volume >= 0.
                && pitch == 0.,
            "unsupported UC1 sinking input"
        );
        ensure!(
            self.preparing.is_some() || self.prepared.is_some(),
            "original UC1 sinking PCM unavailable"
        );
        self.queued = Some((handle, source, volume));
        Ok(())
    }

    pub(super) fn stop(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        handle: Option<u32>,
    ) -> bool {
        let queued = self
            .queued
            .is_some_and(|(owner, ..)| handle.is_none_or(|h| h == owner));
        if queued {
            self.queued = None;
        }
        let playing = self
            .instance
            .as_ref()
            .is_some_and(|cue| handle.is_none_or(|h| h == cue.handle));
        if playing {
            self.instance = None;
            Self::stop_channels(host, client);
        }
        queued || playing
    }

    fn stop_channels(host: &mut dyn HostServices, client: ClientId) {
        for i in 0..VOICES as u32 {
            let _ = host.submit_audio(
                client,
                AudioRequest::Stop {
                    channel: FIRST_CHANNEL + i,
                    fade_ms: 0.,
                },
            );
        }
    }

    fn coefficients(
        prep: &Prepared,
        view: CameraView,
        source: [f32; 3],
        volume: f32,
    ) -> Option<[[f32; 2]; VOICES]> {
        let (eye, forward, up, _) = view;
        // 4f06a0..4f07d8 writes q's model-oriented X/Y/Z axes.
        // CrySirror stores the +Z viewing basis of that same guest pose.
        let z = Vec3::from_array(forward).try_normalize()?;
        let x = Vec3::from_array(up).cross(z).try_normalize()?;
        let y = z.cross(x);
        let frame = Uc1ListenerFrame {
            origin: eye,
            axis_400: x.to_array(),
            axis_416: y.to_array(),
            axis_432: z.to_array(),
        };
        let (distance, _, azimuth) = frame.project(source, true)?;
        let radius = prep.prototype.gain_at_distance(distance)?;
        // The named prototype base gain and explicit script gain are
        // independent (69a118..69a128 and 699fd0's active request).
        let gain = (volume * 10f32.powf(prep.prototype.volume_db / 20.) * radius).clamp(0., 1.);
        let mut out = [[0.; 2]; VOICES];
        for (at, (packet, _)) in out.iter_mut().zip(prep.voice.iter()) {
            let angle = (azimuth.unwrap_or(0.) + f32::from(packet.pan_degrees)).rem_euclid(360.);
            let [sector_90, sector_270] = uc1_stereo_sector_gains(
                (angle * f32::from_bits(0x3c8e_fa35)).min(f32::from_bits(0x40c9_0fda)),
                0.,
            )?;
            let tone = f32::from(packet.initial_q15_gain(prep.bank_volume, false)?) / 32768.;
            // For the +Z guest camera, +X is image left; 69b38c's
            // listener-minus-source produces 270° there, not 90°.
            *at = [sector_270 * gain * tone, sector_90 * gain * tone];
        }
        Some(out)
    }

    /// The host runs its audio render after this adapter update. No
    /// callback consumes these paused sources between stage operations.
    /// Roll back all five channels if any admission or control fails.
    pub(super) fn tick(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        view: Option<CameraView>,
    ) -> Result<()> {
        if self.preparing.as_ref().is_some_and(|j| j.is_finished()) {
            let job = self.preparing.take().unwrap();
            match job
                .join()
                .map_err(|_| anyhow::anyhow!("UC1 Scream PCM worker panicked"))
                .and_then(|result| result)
            {
                Ok(prepared) => self.prepared = Some(prepared),
                Err(error) => {
                    self.queued = None;
                    return Err(error);
                }
            }
        }
        let (Some(prep), Some(view)) = (self.prepared.as_ref(), view) else {
            return Ok(());
        };
        if let Some((handle, source, volume)) = self.queued.take() {
            let gains = Self::coefficients(prep, view, source, volume)
                .context("invalid UC1 Scream listener")?;
            if self.instance.take().is_some() {
                Self::stop_channels(host, client);
            }
            let submit = (|| -> Result<()> {
                for (i, (_, source)) in prep.voice.iter().enumerate() {
                    let channel = FIRST_CHANNEL + i as u32;
                    let parameters = AudioParameters {
                        paused: true,
                        bus: PcmBus::Sfx,
                        ..Default::default()
                    };
                    host.submit_audio(
                        client,
                        AudioRequest::PlayPcm {
                            channel,
                            source: source.clone(),
                            parameters,
                        },
                    )?;
                    host.submit_audio(
                        client,
                        AudioRequest::SetStereoGain {
                            channel,
                            gains: gains[i],
                            fade_ms: 0.,
                        },
                    )?;
                }
                for i in 0..VOICES as u32 {
                    host.submit_audio(
                        client,
                        AudioRequest::Pause {
                            channel: FIRST_CHANNEL + i,
                            paused: false,
                            fade_ms: 0.,
                        },
                    )?;
                }
                Ok(())
            })();
            if submit.is_err() {
                Self::stop_channels(host, client);
            }
            submit?;
            self.instance = Some(Instance {
                handle,
                source,
                volume,
                last: gains,
            });
            return Ok(());
        }
        if let Some(cue) = self.instance.as_mut() {
            let mut playing = false;
            let gains = Self::coefficients(prep, view, cue.source, cue.volume)
                .context("invalid UC1 Scream listener update")?;
            for i in 0..VOICES {
                let channel = FIRST_CHANNEL + i as u32;
                if host.audio_playing(client, channel)? {
                    playing = true;
                    if cue.last[i] != gains[i] {
                        host.submit_audio(
                            client,
                            AudioRequest::SetStereoGain {
                                channel,
                                gains: gains[i],
                                fade_ms: 0.,
                            },
                        )?;
                    }
                }
            }
            if !playing {
                self.instance = None;
            } else {
                cue.last = gains;
            }
        }
        Ok(())
    }
}
