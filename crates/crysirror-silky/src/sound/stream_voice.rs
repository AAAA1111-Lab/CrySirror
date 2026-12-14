//! Silky's streamed one-shot ends at a DirectSound buffer-position notification.
use super::*;

#[derive(Default)]
pub(super) struct StreamVoice {
    start: u64,
    // Seek preparation may span multiple owner updates. The notification is in
    // mixer output frames on this retained voice, independent of UI redraws.
    seek: Option<(u64, u64)>,
}

impl StreamVoice {
    fn marker(&self, info: &AudioPlaybackInfo) -> u64 {
        let frames = info.source_frames.unwrap_or(info.position_frames);
        self.start
            .saturating_add(notify_frames(frames, info.source_rate, info.output_rate))
    }

    fn observe(&mut self, info: &AudioPlaybackInfo) {
        if self.seek.is_none()
            && info.transport_active
            && !info.paused
            && info.source_playing
            && info.position_frames > 0
            && info.source_rate > 0
        {
            // A decoder hold must not advance the source. Allow the one-frame
            // rounding interval of the integer source position at resampling.
            let elapsed = (u128::from(info.position_frames) + 1) * u128::from(info.output_rate);
            let upper = elapsed.div_ceil(u128::from(info.source_rate));
            self.start = self.start.max(
                info.age_frames
                    .saturating_sub(upper.min(u128::from(u64::MAX)) as u64),
            );
        }
    }
}

// The reference desktop DirectSound ring publishes its cursor in 10 ms
// quanta. Its write cursor leads play by three quanta. A notification at the
// decoded end belongs to the first transfer *past* the marked sample.
fn notify_frames(frames: u64, source_rate: u32, output_rate: u32) -> u64 {
    if source_rate == 0 {
        return 0;
    }
    let transfers = u128::from(frames) * 100 / u128::from(source_rate);
    ((transfers + 1 + 3) * u128::from(output_rate) / 100).min(u128::from(u64::MAX)) as u64
}

impl Sound {
    pub(crate) fn page_voice_busy(
        &self, host: &mut dyn HostServices, client: ClientId, page: &crate::story::Page,
    ) -> Result<Option<bool>> {
        page.voice.as_ref().map(|_| self.voice_busy(host, client)).transpose()
    }

    pub(crate) fn voice_busy(&self, host: &mut dyn HostServices, client: ClientId) -> Result<bool> {
        if self.pending[1].is_some() {
            return Ok(true);
        }
        let Some(info) = host.audio_info(client, 1)? else {
            return Ok(false);
        };
        Ok(info.source_playing
            || self.stream.as_ref().is_some_and(|stream| {
                stream.seek.is_some() || info.age_frames < stream.marker(&info)
            }))
    }

    pub(super) fn cancel_stream(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
    ) -> Result<()> {
        if let Some((ticket, _)) = self.stream.as_ref().and_then(|s| s.seek) {
            host.release_audio_seek(client, ticket)?;
        }
        self.stream = None;
        Ok(())
    }

    pub(crate) fn update_voice(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        repeat: Option<&str>,
        settings: &crate::settings::Settings,
    ) -> Result<()> {
        if self.pending[1].is_some() {
            return Ok(());
        }
        let Some(stream) = &mut self.stream else {
            if let Some(path) = repeat
                && !self.voice_busy(host, client)?
            {
                self.voice(host, client, Some(path), settings)?;
            }
            return Ok(());
        };
        let Some(info) = host.audio_info(client, 1)? else {
            self.cancel_stream(host, client)?;
            return Ok(());
        };
        stream.observe(&info);
        if repeat.is_none() && (stream.seek.is_some() || info.age_frames < stream.start) {
            return self.stop(host, client, 1);
        }
        if stream.seek.is_none() {
            if info.source_playing {
                return Ok(());
            }
            let due = stream.marker(&info);
            if repeat.is_none() {
                if info.age_frames >= due {
                    self.stop(host, client, 1)?;
                }
                return Ok(());
            }
            // Input stays parked at EOF until the new one-shot is ready.
            let ticket = host.begin_audio_seek(client, 1, 0)?;
            stream.seek = Some((ticket, due));
        }
        let (ticket, due) = stream.seek.expect("rewind admitted");
        let receipt = host.audio_seek_preparation(client, ticket)?;
        if receipt.phase == AudioPreparePhase::Pending {
            return Ok(());
        }
        host.release_audio_seek(client, ticket)?;
        stream.seek = None;
        if receipt.phase == AudioPreparePhase::Failed {
            self.stop(host, client, 1)?;
            bail!("Silky voice rewind: {}", receipt.error.unwrap_or_default());
        }
        // Controls are admitted in the same owner tick, before the next mix.
        // A late seek starts once ready and never plays catch-up repetitions.
        stream.start = due.max(info.age_frames);
        let remaining = stream.start - info.age_frames;
        host.submit_audio(
            client,
            AudioRequest::SetTransportActive {
                channel: 1,
                active: true,
            },
        )?;
        host.submit_audio(
            client,
            AudioRequest::Resume {
                channel: 1,
                delay_ms: (remaining as f64 * 1000.0 / f64::from(info.output_rate)) as f32,
                fade_ms: 0.0,
            },
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::notify_frames;
    #[test]
    fn markers_follow_the_play_cursor_across_rates_and_exact_transfer_boundaries() {
        for (length, rate, ms) in [
            (32_189, 44_100, 760),
            (164_021, 44_100, 3750),
            (10_143, 44_100, 270),
            (10_319, 44_100, 270),
            (12_288, 48_000, 290),
            (6241, 22_050, 320),
            (12_160, 32_000, 420),
        ] {
            assert_eq!(notify_frames(length, rate, 48_000), ms * 48);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn rendered_one_shots_observe_the_marker_and_cancel_before_the_next_attack()
    -> anyhow::Result<()> {
        use super::*;
        use crysirror_core::service::PcmAudio;
        use crysirror_runtime::{AdapterRegistry, Runtime};

        let dir = std::env::temp_dir().join(format!(
            "silky-notify-{}-{}",
            std::process::id(),
            fastrand::u64(..)
        ));
        std::fs::create_dir(&dir)?;
        let exercise = || -> anyhow::Result<()> {
            let project = serde_json::from_value(serde_json::json!({
                "schema":2, "name":"stream notification", "content_revision":"synthetic",
                "assets":"assets", "canvas":[32,32],
                "clients":[{"name":"voice","game":"synthetic","adapter":"crysirror-script-v1","program":[{"op":"halt"}]}]
            }))?;
            let mut rt = Runtime::with_asset_root(
                project,
                &dir,
                &dir.join("state"),
                AdapterRegistry::default(),
            )?;
            let id = ClientId(1);
            let settings = crate::settings::Settings::default();
            let mut sound = Sound {
                stream: Some(StreamVoice::default()),
                ..Default::default()
            };
            rt.host.submit_audio(
                id,
                AudioRequest::PlayPcm {
                    channel: 1,
                    source: PcmAudio::new(48_000, vec![[0.5; 2]; 11_040])?,
                    parameters: AudioParameters {
                        retain_on_finish: true,
                        ..Default::default()
                    },
                },
            )?;
            let mut pcm = Vec::new();
            for dt in [7, 13, 9, 11].into_iter().cycle().take(100) {
                // The fourth natural start would be at 810 ms. Disable repeat
                // after the third source ends, during the prepared silent gap.
                let repeat = (pcm.len() < 48 * 788).then_some("silky/voice/test.ogg");
                sound.update_voice(&mut rt.host, id, repeat, &settings)?;
                rt.host.channel_audio.render(dt)?;
                pcm.extend(rt.host.channel_audio.take_output());
            }
            let mut sounding = false;
            let mut starts = Vec::new();
            for (i, sample) in pcm.iter().enumerate() {
                let on = sample[0].abs() > 0.01;
                if on && !sounding {
                    starts.push(i);
                }
                sounding = on;
            }
            assert_eq!(starts, [0, 12_960, 25_920]);
            assert!(!sound.voice_busy(&mut rt.host, id)?);
            assert!(rt.host.audio_info(id, 1)?.is_none());
            Ok(())
        };
        let result = exercise();
        std::fs::remove_dir_all(dir)?;
        result
    }
}
