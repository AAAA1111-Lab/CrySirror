// SPDX-License-Identifier: MPL-2.0
//! 2019.4 AudioClip sample providers and AudioSource provider playback
//! (A81A60, A82F10, A83060).
//!
//! - A clip provider decodes frames `[start, end)` of a loaded persistent
//!   clip (end 0: the clip end) into its provider queue, wrapping with
//!   `loop`. Without `allowDrop` the decoder waits for free space (fills
//!   what is free each frame); with it, it keeps real time and frames that
//!   do not fit are dropped (the overflow event fires).
//! - Mono clips feed one channel; other clips feed the decoder's stereo.
//! - A provider registered with an AudioSource plays through that source
//!   (its volume, pan and mute) as one streamed voice consuming the queue
//!   in real time; see `output::Output::sync`.
use super::{output, provider};
use crate::native::{Engine, R, Shared, host};
use crysirror_dotnet::clr::{Runtime, Value};

pub(crate) struct Feeder {
    decoder: Box<dyn crysirror_audio::decoder::AudioSource>,
    start: u64,
    end: u64,
    looping: bool,
    drop: bool,
    position: u64,
    mono: bool,
    last: Option<f64>,
    done: bool,
}

fn argument(message: String) -> crysirror_dotnet::clr::Error {
    crysirror_dotnet::clr::Error::Managed { type_name: "System.ArgumentException".into(), message, stack_trace: Vec::new() }
}
fn invalid_operation(message: &str) -> crysirror_dotnet::clr::Error {
    crysirror_dotnet::clr::Error::Managed { type_name: "System.InvalidOperationException".into(), message: message.into(), stack_trace: Vec::new() }
}

/// Decode due frames into every clip provider's queue.
pub(crate) fn feed_all(e: &Engine, vm: &mut Runtime) -> R<()> {
    let ids: Vec<i32> = e.audio()?.clip_feeders.keys().copied().collect();
    let now = e.clock()?.realtime;
    for id in ids {
        let Some(free) = provider::free_frames(e, id)? else {
            e.audio()?.clip_feeders.remove(&id);
            continue;
        };
        let samples = {
            let mut audio = e.audio()?;
            let Some(f) = audio.clip_feeders.get_mut(&id) else { continue };
            if f.done {
                continue;
            }
            let rate = f.decoder.sample_rate() as f64;
            let want = if f.drop {
                let elapsed = f.last.map_or(free as f64 / rate, |t| (now - t).max(0.));
                (elapsed * rate) as usize
            } else {
                free
            };
            f.last = Some(now);
            let mut frames = vec![[0.0f32; 2]; want];
            let mut got = 0;
            while got < want {
                let room = ((f.end - f.position) as usize).min(want - got);
                let n = if room == 0 { 0 } else { f.decoder.read(&mut frames[got..got + room]).map_err(|err| host(err.to_string()))? };
                got += n;
                f.position += n as u64;
                if n == 0 || f.position >= f.end {
                    if !f.looping {
                        f.done = true;
                        break;
                    }
                    f.decoder.seek(f.start).map_err(|err| host(err.to_string()))?;
                    f.position = f.start;
                }
            }
            frames.truncate(got);
            if f.mono { frames.iter().map(|x| x[0]).collect::<Vec<_>>() } else { frames.into_iter().flatten().collect() }
        };
        if !samples.is_empty() {
            provider::feed(e, vm, id, &samples)?;
        }
    }
    Ok(())
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if e.unity_version != "2019.4.9f1" {
        return;
    }
    const CLIP: &str = "UnityEngine.Experimental.Audio.AudioClipExtensionsInternal";
    super::on(vm, e, CLIP, &["Internal_CreateAudioClipSampleProvider"], 5, true, |e, _, a| {
        let clip = e.world()?.id(&a[0])?;
        let (start, end, looping, drop) = (a[1].as_i64()? as u64, a[2].as_i64()?, a[3].as_i32()? != 0, a[4].as_i32()? != 0);
        if e.audio()?.runtime_clips.contains_key(&clip) {
            return Err(argument("AudioClip.GetAudioSampleProviderId can only be used with AudioClips that represent persistent assets.".into()));
        }
        let state = super::loading::state(e, clip)?;
        if state != 2 {
            let name = e.world()?.objects.get(&clip).map(|o| o.name.clone()).unwrap_or_default();
            return Err(argument(format!("AudioClip.GetAudioSampleProviderId needs a loaded AudioClip. Clip: {name}, Current state: {state}")));
        }
        let mut decoder = output::clip_decoder(e, clip).map_err(|err| host(err.to_string()))?;
        let total = decoder.frame_count().unwrap_or(u64::MAX);
        let end = if end <= 0 { total } else { (end as u64).min(total) };
        let start = start.min(end);
        decoder.seek(start).map_err(|err| host(err.to_string()))?;
        let channels = super::super::props::get_num(e, clip, "m_Channels", 2.0)? as usize;
        let mono = channels == 1;
        let id = provider::create(e, if mono { 1 } else { 2 }, decoder.sample_rate())?;
        e.audio()?.clip_feeders.insert(id, Feeder { decoder, start, end, looping, drop, position: start, mono, last: None, done: false });
        Ok(Some(Value::I32(id)))
    });
    const SOURCE: &str = "UnityEngine.Experimental.Audio.AudioSourceExtensionsInternal";
    super::on(vm, e, SOURCE, &["Internal_RegisterSampleProviderWithAudioSource"], 2, true, |e, _, a| {
        let source = e.world()?.id(&a[0])?;
        let id = a[1].as_i32()?;
        if provider::format(e, id)?.is_none() {
            return Err(argument("Invalid provider.".into()));
        }
        let mut audio = e.audio()?;
        if audio.provider_sources.contains_key(&id) {
            return Err(argument("Provider already registered with another source.".into()));
        }
        audio.provider_sources.insert(id, source);
        Ok(None)
    });
    super::on(vm, e, SOURCE, &["Internal_UnregisterSampleProviderFromAudioSource"], 2, true, |e, _, a| {
        e.world()?.id(&a[0])?;
        let id = a[1].as_i32()?;
        if provider::format(e, id)?.is_none() {
            return Err(argument("Invalid provider.".into()));
        }
        if e.audio()?.provider_sources.remove(&id).is_none() {
            return Err(invalid_operation("Provider not registered with source."));
        }
        Ok(None)
    });
}
