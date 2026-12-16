//! MES library 13 and audio syscalls 15 / 16 / 18 use separate native channels.
use anyhow::{Result, bail};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::{AudioAsset, AudioParameters, AudioPreparePhase, AudioRequest, HostServices},
    state::ClientId,
};

#[derive(Default)]
pub struct Sound {
    pending: [Option<(u64, String)>; 7],
    pub music: Option<u8>,
    gain: [Option<f32>; 7],
    actor: usize,
    pub prepared: [u64; 3],
}

fn voice_actor(path: &str) -> usize {
    match path.rsplit('/').next().and_then(|n| n.as_bytes().get(3)) {
        Some(b'A') => 0,
        Some(b'B') => 1,
        Some(b'C') => 2,
        Some(b'D') => 3,
        Some(b'E') => 4,
        _ => 5,
    }
}
impl Sound {
    fn retire(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        channel: usize,
    ) -> Result<()> {
        if let Some((ticket, _)) = self.pending[channel].take() {
            host.release_audio(client, ticket)?;
        }
        Ok(())
    }
    fn stop(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        channel: usize,
    ) -> Result<()> {
        self.retire(host, client, channel)?;
        host.submit_audio(
            client,
            AudioRequest::Stop {
                channel: channel as u32,
                fade_ms: 0.,
            },
        )?;
        Ok(())
    }
    fn start(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        channel: usize,
        path: &str,
        looping: bool,
    ) -> Result<()> {
        self.retire(host, client, channel)?;
        let ticket = host.begin_audio(
            client,
            AudioRequest::PlayAsset {
                channel: channel as u32,
                source: AudioAsset {
                    path: VfsPath::new(Mount::Asset, path)?,
                    frame_limit: None,
                },
                intro: None,
                parameters: AudioParameters {
                    looping,
                    gain: self.gain[channel].unwrap_or(1.),
                    ..Default::default()
                },
            },
        )?;
        self.pending[channel] = Some((ticket, path.into()));
        Ok(())
    }
    pub fn bgm(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        track: Option<u8>,
    ) -> Result<()> {
        if self.music != track {
            match track {
                Some(n) => self.start(
                    host,
                    client,
                    0,
                    &format!("silky/music/KIMA_{n:02}.WAV"),
                    true,
                )?,
                None => self.stop(host, client, 0)?,
            }
            self.music = track;
        }
        Ok(())
    }
    pub fn speech(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        page: &super::story::Page,
        restored: bool,
        settings: &super::settings::Settings,
    ) -> Result<()> {
        self.bgm(host, client, page.scene.music)?;
        if settings.stop_voice || restored || page.voice.is_some() {
            self.stop(host, client, 1)?;
        }
        if let Some(path) = &page.voice {
            self.actor = voice_actor(path);
            self.update_gains(host, client, settings)?;
            self.start(host, client, 1, path, false)?;
        }
        if restored || page.stop_effect {
            self.stop(host, client, 2)?;
        }
        if !restored && let Some(path) = &page.effect {
            self.start(host, client, 2, path, false)?;
        }
        Ok(())
    }
    pub fn silence_speech(&mut self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        self.stop(host, client, 1)?;
        for channel in 2..self.pending.len() {
            self.stop(host, client, channel)?;
        }
        Ok(())
    }
    pub(super) fn room_effect(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        lane: u8,
        path: &str,
    ) -> Result<()> {
        self.start(host, client, 2 + usize::from(lane), path, false)
    }
    pub(super) fn stop_room_effect(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        lane: u8,
        steps: u32,
    ) -> Result<()> {
        let channel = 2 + usize::from(lane);
        self.retire(host, client, channel)?;
        // The original effect channel's DirectSound fade worker divides its
        // gain delta by the script count and polls it every 15 milliseconds.
        host.submit_audio(
            client,
            AudioRequest::Stop {
                channel: channel as u32,
                fade_ms: steps as f32 * 15.,
            },
        )?;
        Ok(())
    }
    pub fn voice(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        path: Option<&str>,
        repeat: bool,
    ) -> Result<()> {
        self.stop(host, client, 1)?;
        if let Some(path) = path {
            self.actor = voice_actor(path);
            self.start(host, client, 1, path, repeat)?;
        }
        Ok(())
    }
    pub fn voice_busy(&self, host: &mut dyn HostServices, client: ClientId) -> Result<bool> {
        Ok(self.pending[1].is_some()
            || host
                .audio_info(client, 1)?
                .is_some_and(|s| s.source_playing))
    }
    pub fn update_gains(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        settings: &super::settings::Settings,
    ) -> Result<()> {
        for channel in 0..self.gain.len() {
            let gain = settings.gain(channel, self.actor);
            if self.gain[channel] != Some(gain) && self.pending[channel].is_none() {
                host.submit_audio(
                    client,
                    AudioRequest::SetGain {
                        channel: channel as u32,
                        gain,
                        fade_ms: 0.,
                    },
                )?;
                self.gain[channel] = Some(gain);
            }
        }
        Ok(())
    }
    pub fn poll(&mut self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        for channel in 0..self.pending.len() {
            let Some((id, path)) = &self.pending[channel] else {
                continue;
            };
            let receipt = host.audio_preparation(client, *id)?;
            match receipt.phase {
                AudioPreparePhase::Pending => continue,
                AudioPreparePhase::Failed => {
                    let path = path.clone();
                    self.retire(host, client, channel)?;
                    bail!("Silky audio {path}: {}", receipt.error.unwrap_or_default())
                }
                AudioPreparePhase::Ready => {
                    self.prepared[channel.min(2)] += 1;
                    self.retire(host, client, channel)?;
                }
            }
        }
        Ok(())
    }
}
