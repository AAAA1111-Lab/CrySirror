// SPDX-License-Identifier: MPL-2.0
//! Historical audio interop that is not shared with modern AudioSource.
use super::{Engine, Runtime, Value, props};
use crate::{
    native::world::Kind,
    player::legacy3::{UNITY_35, audio, exact_release, matches_main_data},
};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::{AssetReader, EncodedAudio};
use crysirror_dotnet::clr::metadata::TypeSig;
use std::sync::Arc;

/// Require the exact original module and ABI, not string names alone.
pub(super) fn source_icall(
    vm: &Runtime,
    e: &Engine,
    name: &str,
    expected_static: bool,
    parameters: impl FnOnce(&crysirror_dotnet::clr::metadata::Assembly) -> Option<Vec<TypeSig>>,
    arity: usize,
) -> bool {
    (|| {
        let module = crate::player_objects::original_unity3_engine(vm, &e.unity_version)?;
        let a = vm.assembly(module).ok()?;
        let t = vm
            .find_method(module, "UnityEngine.AudioSource", name, arity)
            .ok()?;
        let m = a.method(t.token).ok()?;
        Some(
            m.signature.has_this != expected_static
                && m.signature.params == parameters(a)?
                && m.signature.return_type == TypeSig::Void
                && m.signature.generic_arity == 0
                && m.impl_flags & 0x1003 == 0x1000
                && m.body.is_none(),
        )
    })() == Some(true)
}

pub(super) struct Inline {
    pub reader: Arc<dyn AssetReader>,
    rate: u32,
    channels: u16,
    frames: u64,
}
impl Inline {
    pub fn prepare(self, cancel: &crysirror_tasks::Cancellation) -> Result<super::loading::Data> {
        let raw = crysirror_resource::io::read_all_checked(
            self.reader.as_ref(),
            audio::CLIP_BYTES,
            &|| cancel.check(),
        )?;
        let bytes: Arc<[u8]> = raw.into();
        let decoder = crysirror_audio::decoder::open_memory(bytes.clone(), None)?;
        ensure!(
            decoder.sample_rate() == self.rate && decoder.channel_count() == Some(self.channels),
            "Unity 3.x parsed and decoder audio layouts differ"
        );
        cancel.check()?;
        Ok(super::loading::Data::Source(
            super::output::Source::Encoded(EncodedAudio {
                bytes,
                frame_limit: Some(self.frames),
            }),
        ))
    }
}

pub(super) fn inline(e: &Engine, id: i32) -> Result<Option<Inline>> {
    if !exact_release(&e.unity_version) && e.unity_version != UNITY_35 {
        return Ok(None);
    }
    let source = {
        let w = e.world()?;
        match &w.obj(id)?.kind {
            Kind::Asset(a) => a.source,
            _ => None,
        }
    };
    let Some(source) = source else {
        return Ok(None);
    };
    let (file, object) = {
        let lock = e.files()?;
        let file = lock
            .files
            .get(source.file)
            .context("Unity 3.x clip file")?
            .file
            .clone();
        let supported = if e.unity_version == UNITY_35 {
            matches_main_data(&file, UNITY_35)
        } else {
            file.format == 8
        };
        if !supported {
            return Ok(None);
        }
        let object = file
            .object(source.path_id)
            .context("Unity 3.x AudioClip object")?
            .clone();
        (file, object)
    };
    ensure!(object.class_id == 83, "Unity 3.x audio data must be a clip");
    let (offset, size, rate, channels, frames) = props::with_fields(e, id, |f, _| {
        (
            f.int(audio::OFFSET),
            f.int(audio::SIZE),
            f.int("m_Frequency"),
            f.int("m_Channels"),
            f.int(audio::FRAMES),
        )
    })?;
    let offset = u64::try_from(offset.context("Unity 3.x AudioClip offset")?)?;
    let size = u64::try_from(size.context("Unity 3.x AudioClip size")?)?;
    ensure!(
        size <= audio::CLIP_BYTES
            && offset
                .checked_add(size)
                .is_some_and(|end| end <= u64::from(object.size)),
        "Unity 3.x inline clip leaves serialized object range"
    );
    let start = object
        .offset
        .checked_add(offset)
        .context("Unity 3.x audio offset overflow")?;
    Ok(Some(Inline {
        reader: crysirror_resource::subrange(file.source.clone(), start, size)?,
        frames: u64::try_from(frames.context("Unity 3.x AudioClip frames")?)?,
        rate: u32::try_from(rate.context("Unity 3.x AudioClip rate")?)?,
        channels: u16::try_from(channels.context("Unity 3.x AudioClip channels")?)?,
    }))
}

// Reuse the decoded exact integer when the old native header supplies it.
// Newer source templates continue to follow their existing length/frequency
// or resident PCM paths.
pub(super) fn samples(e: &Engine, id: i32) -> super::R<Option<i32>> {
    if !exact_release(&e.unity_version) && e.unity_version != UNITY_35 {
        return Ok(None);
    }
    props::with_fields(e, id, |f, _| {
        f.int(audio::FRAMES).and_then(|n| i32::try_from(n).ok())
    })
}

pub(super) fn stop(e: &Engine, value: &Value) -> super::R<Option<Value>> {
    let id = e.world()?.id(value)?;
    if let Some(voice) = e.audio()?.voices.get_mut(&id) {
        voice.playing = false;
        voice.paused_at = None;
        voice.cursor = 0.;
        // The early Win32 and Win64 players stop the one-shot channels too.
        voice.stop_one_shots();
    }
    Ok(None)
}
