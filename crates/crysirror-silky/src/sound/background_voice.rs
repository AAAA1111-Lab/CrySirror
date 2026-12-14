//! Native 29/961 submits a one-shot to either of two lanes. The mixer owns
//! playback. Neither the speaker repeat switch nor the auto-reader polls them.
use super::*;
use crate::settings::Settings;
use anyhow::{Context, ensure};

#[derive(Default)]
pub(super) struct Background {
    deferred: Option<String>,
    pub(super) actor: Option<usize>,
}

// 0x49e410 selects a premixed suffix in file order. Individual volume
// percentages do not scale the mix. Disabling a speaker selects a different
// recording, and disabling both leaves no member to submit.
fn selected_member(path: String, settings: &Settings) -> Result<Option<(usize, String)>> {
    if !settings.audible[3] {
        return Ok(None);
    }
    let key = voice_key(&path).context("missing Silky background voice actor")?;
    let actor = voice_actor(key);
    if key != b'X' {
        return Ok((actor == 6 || settings.audible[4 + actor]).then_some((actor, path)));
    }
    let (prefix, suffix) = path
        .strip_suffix(".OGG")
        .and_then(|stem| stem.rsplit_once('_'))
        .context("missing mixed voice suffix")?;
    ensure!(
        prefix.ends_with(|c: char| c.is_ascii_digit()) && !suffix.is_empty(),
        "invalid mixed voice member"
    );
    let mut enabled = String::new();
    for key in suffix.bytes() {
        let speaker = voice_actor(key);
        ensure!(speaker < 6, "unrecognized mixed voice actor");
        if settings.audible[4 + speaker] {
            enabled.push(char::from(key));
        }
    }
    Ok((!enabled.is_empty()).then(|| (actor, format!("{prefix}_{enabled}.OGG"))))
}

impl Sound {
    pub(crate) fn primary_voice_attached(&self) -> bool {
        self.primary_key.is_some() || self.pending[1].is_some() || self.stream.is_some()
    }

    // LIB 11 enumerates voice channels 0,1,2. 0x44f3c1 and 0x44f3fb assign
    // the two 29/961 workers to native channels 1 and 2 respectively.
    pub(crate) fn stop_room_voice(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        lane: u8,
        steps: u32,
    ) -> Result<()> {
        let channel = match lane {
            0 => {
                self.cancel_stream(host, client)?;
                self.primary_key = None;
                1
            }
            1 | 2 => {
                let index = usize::from(lane) - 1;
                self.background[index] = Default::default();
                FIRST_BACKGROUND + index
            }
            _ => bail!("unexpected native voice lane {lane}"),
        };
        self.fade_channel(host, client, channel, steps)
    }

    pub(crate) fn background_voices(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        commands: impl IntoIterator<Item = (u8, Option<String>)>,
        settings: &Settings,
    ) -> Result<()> {
        for (lane, path) in commands {
            let index = usize::from(lane);
            ensure!(
                index < self.background.len(),
                "unexpected background voice lane"
            );
            self.stop(host, client, FIRST_BACKGROUND + index)?;
            if let Some(path) = path {
                // 0x44f536 latches a collision on filename byte 3. Once
                // armed, 0x44f983 waits for channel zero to become idle.
                if self.primary_key.is_some()
                    && self.primary_key == voice_key(&path)
                    && self.voice_busy(host, client)?
                {
                    self.background[index].deferred = Some(path);
                } else {
                    self.start_background(host, client, index, path, settings)?;
                }
            }
        }
        for index in 0..self.background.len() {
            if self.background[index].deferred.is_some()
                && !self.voice_busy(host, client)?
                && let Some(path) = self.background[index].deferred.take()
            {
                self.start_background(host, client, index, path, settings)?;
            }
        }
        Ok(())
    }

    fn start_background(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        index: usize,
        path: String,
        settings: &Settings,
    ) -> Result<()> {
        let Some((actor, path)) = selected_member(path, settings)? else {
            return Ok(());
        };
        let channel = FIRST_BACKGROUND + index;
        let gain = settings.gain(1, actor);
        self.background[index].actor = Some(actor);
        self.gain[channel] = Some(gain);
        // 0x44f9d4..0x44fa26 uses the same integer envelope as music.
        let fade = (gain > 0.).then(|| music_envelope(-5000, db100(gain), 70));
        self.start(host, client, channel, &path, false, fade)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_recording_obeys_speaker_switches_and_voice_bus() -> Result<()> {
        let mut settings = Settings::default();
        let member = "silky/voice/KT_X0001_BC.OGG";
        for (b, c, expected) in [
            (true, true, Some(member)),
            (true, false, Some("silky/voice/KT_X0001_B.OGG")),
            (false, true, Some("silky/voice/KT_X0001_C.OGG")),
            (false, false, None),
        ] {
            settings.audible[5] = b;
            settings.audible[6] = c;
            assert_eq!(
                selected_member(member.into(), &settings)?,
                expected.map(|s| (6, s.into()))
            );
        }
        settings.audible[5] = true;
        settings.audible[3] = false;
        assert!(selected_member(member.into(), &settings)?.is_none());
        assert_eq!((*b"ABCEDFGX").map(voice_actor), [0, 1, 2, 3, 4, 5, 5, 6]);
        Ok(())
    }
}
