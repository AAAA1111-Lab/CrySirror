//! Complete immutable PCM preparation on shared workers, without an SFX-only
//! clip-size limit or decoder work inside the mixer callback.
use crate::channel_async::Charge;
use crate::channels::{wrap_source, ChannelAudio};
use crate::decoder::{self, AudioSource, SourceRead, StereoFrame};
use anyhow::{ensure, Context, Result};
use crysirror_core::{
    service::{
        AssetReader, PcmAudio, ResidentAudioJob, ResidentAudioProcess, ResidentAudioState,
        MAX_PCM_FRAMES,
    },
    state::ClientId,
    Error,
};
use crysirror_tasks::{Cancellation, Task, TaskPool};
use std::sync::{Arc, atomic::AtomicUsize};
pub(crate) fn decode(
    input: Box<dyn AudioSource>,
    cancel: &Cancellation,
    budget: &Arc<AtomicUsize>,
) -> Result<Box<dyn AudioSource>> {
    let replay_gain = input.has_replay_gain();
    let channels = input.channel_count();
    let pcm = decode_pcm(input, cancel, budget)?;
    Ok(Box::new(Resident {
        inner: decoder::open_pcm(pcm),
        replay_gain,
        channels,
    }))
}

fn decode_pcm(
    mut input: Box<dyn AudioSource>,
    cancel: &Cancellation,
    budget: &Arc<AtomicUsize>,
) -> Result<PcmAudio> {
    let rate = input.sample_rate();
    let hint = input.frame_count();
    if let Some(frames) = hint {
        ensure!(frames <= MAX_PCM_FRAMES as u64, "resident PCM frame budget");
    }
    // A decoder may have no duration, or only an estimate. Reserve before
    // growing and keep the old lease until the allocation has succeeded.
    let mut staging = None;
    let mut samples = Vec::new();
    let mut block = [[0.; 2]; 4096];
    loop {
        cancel.check()?;
        let count = input.read(&mut block)?;
        ensure!(count <= block.len(), "resident decoder read extent");
        if count == 0 {
            break;
        }
        let needed = samples.len().checked_add(count)
            .filter(|n| *n <= MAX_PCM_FRAMES)
            .context("resident PCM frame budget")?;
        if needed > samples.capacity() {
            let first = hint.unwrap_or(block.len() as u64).min(65536) as usize;
            let capacity = needed.max(first).max(samples.capacity() * 2).min(MAX_PCM_FRAMES);
            let next = Charge::reserve(budget.clone(), capacity * size_of::<StereoFrame>())?;
            samples.try_reserve_exact(capacity - samples.len())?;
            staging = Some(next);
        }
        samples.extend_from_slice(&block[..count]);
    }
    cancel.check()?;
    // Vec -> Arc<[StereoFrame]> briefly owns both buffers. Only the
    // immutable payload remains charged after the last staging copy.
    let published = Charge::reserve(budget.clone(), samples.len() * size_of::<StereoFrame>())?;
    let mut pcm = PcmAudio::new(rate, samples)?;
    drop(staging);
    pcm.retain_storage(Arc::new(published));
    Ok(pcm)
}

struct Preparation {
    client: ClientId,
    task: Option<Task<PcmAudio>>,
    state: ResidentAudioState,
}

impl ResidentAudioProcess for Preparation {
    fn client(&self) -> ClientId {
        self.client
    }

    fn poll(&mut self) -> crysirror_core::Result<ResidentAudioState> {
        if let Some(task) = self.task.as_mut() {
            self.state = match task.poll_owner() {
                Ok(None) => return Ok(ResidentAudioState::Pending),
                Ok(Some(pcm)) => ResidentAudioState::Ready(pcm),
                Err(error) => ResidentAudioState::Failed(Error::Io(format!("{error:#}"))),
            };
            self.task = None;
        }
        Ok(self.state.clone())
    }
}

impl ChannelAudio {
    /// Open/decode on the worker and share the resulting allocation with
    /// every PCM voice that plays it.
    pub fn prepare_resident_audio(
        &self,
        client: ClientId,
        reader: Arc<dyn AssetReader>,
        extension: Option<String>,
        unknown_pcm16_bytes: Option<u64>,
        pool: &TaskPool,
    ) -> Result<ResidentAudioJob> {
        let budget = self.jobs.budget.clone();
        let task = pool.spawn(move |cancel| {
            cancel.check()?;
            ensure!(
                (1..=64 * 1024 * 1024).contains(&reader.len()?),
                "resident encoded audio size"
            );
            let mut source = decoder::open_asset(reader, extension.as_deref())?;
            if let (None, Some(bytes)) = (source.frame_count(), unknown_pcm16_bytes) {
                let channels = source
                    .channel_count()
                    .context("unknown PCM16 channel count")?;
                ensure!(
                    (1..=2).contains(&channels),
                    "PCM16 layout must be mono or stereo"
                );
                source = wrap_source(source, Some(bytes / (u64::from(channels) * 2)), 1.)?;
            }
            let frames = source.frame_count().unwrap_or(MAX_PCM_FRAMES as u64);
            ensure!(
                frames > 0 && frames <= MAX_PCM_FRAMES as u64,
                "resident PCM frame budget"
            );
            let _workspace = Charge::reserve(budget.clone(), 4 * 1024 * 1024)?;
            decode_pcm(wrap_source(source, Some(frames), 1.)?, &cancel, &budget)
        })?;
        Ok(Box::new(Preparation {
            client,
            task: Some(task),
            state: ResidentAudioState::Pending,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::service::{AudioParameters, AudioRequest, MemoryAssetReader};
    use std::sync::atomic::Ordering;
    use std::time::{Duration, Instant};

    struct UnknownLength(usize);
    impl AudioSource for UnknownLength {
        fn sample_rate(&self) -> u32 { 48000 }
        fn frame_count(&self) -> Option<u64> { None }
        fn seek(&mut self, _: u64) -> Result<()> { anyhow::bail!("forward only") }
        fn read(&mut self, out: &mut [StereoFrame]) -> Result<usize> {
            let n = out.len().min(self.0);
            self.0 -= n;
            out[..n].fill([0.25, -0.25]);
            Ok(n)
        }
    }

    #[test]
    fn unknown_length_reserves_growth_and_publication_before_allocation() {
        use crate::channel_async::CHANNEL_BUDGET;
        let budget = Arc::new(AtomicUsize::new(0));
        let decode = |n| decode_pcm(Box::new(UnknownLength(n)), &Cancellation::default(), &budget);
        let guard = Charge::reserve(budget.clone(), CHANNEL_BUDGET - 4096 * 8 * 3).unwrap();
        // 4096 old + 8192 new fits. Publishing 8192 staging + 4097
        // immutable frames exceeds the remaining space by a single frame.
        assert!(decode(4097).err().unwrap().to_string().contains("reservation exceeded"));
        assert_eq!(budget.load(Ordering::Acquire), CHANNEL_BUDGET - 4096 * 8 * 3);
        drop(guard);
        let pcm = decode(4097).unwrap();
        assert_eq!(pcm.frames()[4096], [0.25, -0.25]);
        assert_eq!(budget.load(Ordering::Acquire), 4097 * 8);
        drop(pcm);
        assert_eq!(budget.load(Ordering::Acquire), 0);
    }

    #[test]
    fn resident_audio_preparation_shares_pcm_and_retains_its_charge_during_playback() {
        let mut audio = ChannelAudio::default();
        let wave = crysirror_resource::WaveSpec {
            sample_rate: 48_000,
            channels: 1,
            ..Default::default()
        }
        .encode(&[0, 32].repeat(128))
        .unwrap();
        let reader = Arc::new(MemoryAssetReader(wave.into()));
        let pool = TaskPool::new("resident-test", 1, 4).unwrap();
        let mut job = audio
            .prepare_resident_audio(ClientId(7), reader, Some("wav".into()), None, &pool)
            .unwrap();
        assert_eq!(job.client(), ClientId(7));
        let deadline = Instant::now() + Duration::from_secs(5);
        let pcm = loop {
            match job.poll().unwrap() {
                ResidentAudioState::Ready(pcm) => break pcm,
                ResidentAudioState::Failed(error) => panic!("{error}"),
                ResidentAudioState::Pending => {
                    assert!(Instant::now() < deadline);
                    std::thread::yield_now();
                }
            }
        };
        assert_eq!(pcm.frames()[0], [0.25; 2]);
        for channel in [0, 1] {
            audio
                .submit(
                    7,
                    AudioRequest::PlayPcm {
                        channel,
                        source: pcm.clone(),
                        parameters: AudioParameters::default(),
                    },
                )
                .unwrap();
        }
        let bytes = pcm.byte_len();
        drop(pcm);
        drop(job);
        assert_eq!(audio.jobs.budget.load(Ordering::Acquire), bytes);
        audio.render(1).unwrap();
        assert!(audio.take_output().iter().all(|frame| *frame == [0.5; 2]));
        for channel in [0, 1] {
            audio
                .submit(
                    7,
                    AudioRequest::Stop {
                        channel,
                        fade_ms: 0.,
                    },
                )
                .unwrap();
        }
        assert_eq!(audio.jobs.budget.load(Ordering::Acquire), 0);
    }
}
struct Resident {
    inner: Box<dyn AudioSource>,
    replay_gain: bool,
    channels: Option<u16>,
}
impl AudioSource for Resident {
    fn has_replay_gain(&self) -> bool {
        self.replay_gain
    }
    fn channel_count(&self) -> Option<u16> {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn frame_count(&self) -> Option<u64> {
        self.inner.frame_count()
    }
    fn read_position(&self) -> Option<u64> {
        self.inner.read_position()
    }
    fn is_nonblocking(&self) -> bool {
        true
    }
    fn read(&mut self, out: &mut [StereoFrame]) -> Result<usize> {
        self.inner.read(out)
    }
    fn poll_read(&mut self, out: &mut [StereoFrame]) -> Result<SourceRead> {
        self.inner.poll_read(out)
    }
    fn seek(&mut self, frame: u64) -> Result<()> {
        self.inner.seek(frame)
    }
}
