//! The notebook's recorded conversation uses the normal one-shot voice lane.
//! 0x47fcfc polls completion, then 0x4836b0 starts the next of five clips.
use super::*;
use crate::room::notebook::RECORDING_ROW;

const CLIPS: [&str; 5] = [
    "silky/voice/KT_B0155.OGG",
    "silky/voice/KT_C0201.OGG",
    "silky/voice/KT_B0156.OGG",
    "silky/voice/KT_C0202.OGG",
    "silky/voice/KT_C0203.OGG",
];

impl Play {
    pub(super) fn notebook_audio(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        hit: Option<u32>,
        pressed: u64,
    ) -> Result<()> {
        let click = pressed & buttons::MOUSE_LEFT != 0;
        let leaving = pressed & (buttons::ESCAPE | buttons::MOUSE_RIGHT) != 0
            || click
                && (hit == Some(0x200)
                    || matches!(hit, Some(id @ 0xf00..=0xf04) if self.room_panel(id).is_some()));
        let toggle = click && hit == Some(0x400) && self.notebook.selected == Some(RECORDING_ROW);
        let next = match self.notebook.recording {
            Some(_) if toggle || leaving => None,
            Some(_) if self.sound.voice_busy(host, client)? => return Ok(()),
            Some(index) => (index + 1 < CLIPS.len()).then_some(index + 1),
            None if toggle && !leaving => Some(0),
            None => return Ok(()),
        };
        self.sound
            .voice(host, client, next.map(|i| CLIPS[i]), &self.settings)?;
        self.notebook.recording = next;
        self.dirty = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::{
        Result as HostResult,
        service::{
            AudioPlaybackInfo, AudioPreparation, AudioPreparePhase, AudioRequest, FileSystem,
        },
        state::Command,
    };

    #[derive(Default)]
    struct Recorder {
        voices: Vec<String>,
        released: Vec<u64>,
    }

    impl FileSystem for Recorder {
        fn read(&mut self, _: ClientId, _: &VfsPath) -> HostResult<Vec<u8>> {
            unreachable!()
        }
        fn write_atomic(&mut self, _: ClientId, _: &VfsPath, _: &[u8]) -> HostResult<()> {
            unreachable!()
        }
    }

    impl HostServices for Recorder {
        fn now_ms(&self) -> u64 {
            0
        }
        fn submit(&mut self, _: ClientId, _: &[Command]) -> HostResult<()> {
            unreachable!()
        }
        fn submit_audio(&mut self, _: ClientId, request: AudioRequest) -> HostResult<()> {
            assert!(matches!(request, AudioRequest::Stop { channel: 1, .. }));
            Ok(())
        }
        fn begin_audio(&mut self, _: ClientId, request: AudioRequest) -> HostResult<u64> {
            let AudioRequest::PlayAsset {
                channel: 1, source, ..
            } = request
            else {
                panic!("expected a streamed voice");
            };
            self.voices.push(source.path.relative().to_owned());
            Ok(self.voices.len() as u64)
        }
        fn audio_preparation(&mut self, _: ClientId, _: u64) -> HostResult<AudioPreparation> {
            Ok(AudioPreparation {
                channel: 1,
                phase: AudioPreparePhase::Ready,
                error: None,
            })
        }
        fn release_audio(&mut self, _: ClientId, ticket: u64) -> HostResult<()> {
            self.released.push(ticket);
            Ok(())
        }
        fn audio_info(&self, _: ClientId, channel: u32) -> HostResult<Option<AudioPlaybackInfo>> {
            assert_eq!(channel, 1);
            Ok(None)
        }
    }

    #[test]
    fn recording_polls_completion_and_releases_all_five_one_shots() -> Result<()> {
        let mut play = Play::default();
        let mut host = Recorder::default();
        let client = ClientId(1);
        let click = buttons::MOUSE_LEFT;
        play.notebook_audio(&mut host, client, Some(0x400), click)?;
        assert!(host.voices.is_empty());
        play.notebook.selected = Some(RECORDING_ROW);
        play.notebook_audio(&mut host, client, Some(0x400), click)?;
        for index in 0..5 {
            // No time advance or input can skip a pending preparation.
            play.notebook_audio(&mut host, client, None, 0)?;
            assert_eq!(play.notebook.recording, Some(index));
            assert_eq!(host.voices.len(), index + 1);
            play.sound.poll(&mut host, client)?;
            play.notebook_audio(&mut host, client, None, 0)?;
        }
        assert_eq!(host.voices, CLIPS);
        assert_eq!(host.released, [1, 2, 3, 4, 5]);
        assert!(play.notebook.recording.is_none());
        Ok(())
    }

    #[test]
    fn stopping_or_leaving_cancels_pending_voice_and_restart_begins_at_zero() -> Result<()> {
        let mut play = Play::default();
        let mut host = Recorder::default();
        let client = ClientId(1);
        play.notebook.selected = Some(RECORDING_ROW);
        for hit in [Some(0x400), Some(0x200), Some(0xf00), None] {
            play.notebook_audio(&mut host, client, Some(0x400), buttons::MOUSE_LEFT)?;
            assert_eq!(play.notebook.recording, Some(0));
            let stop = if hit.is_some() {
                buttons::MOUSE_LEFT
            } else {
                buttons::ESCAPE
            };
            play.notebook_audio(&mut host, client, hit, stop)?;
            assert!(play.notebook.recording.is_none());
        }
        assert_eq!(host.voices, [CLIPS[0]; 4]);
        assert_eq!(host.released, [1, 2, 3, 4]);
        Ok(())
    }
}
