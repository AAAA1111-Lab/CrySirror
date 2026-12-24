// Copyright (c) 2026 CrySirror contributors.
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. A copy is available at https://mozilla.org/MPL/2.0/.
//! Recording plug-ins of KiriKiri 2 (krkrz/krkr2 dec49af9,
//! plugins/win32/layerExAVI and videoEncoder).
//!
//! layerExAVI `openAVI`/`recordAVI`/`closeAVI` keep the native
//! uncompressed 32-bit DIB stream (`dwScale` 1, `dwRate` fps, bottom-up
//! BGRA frames at their frame positions) and write the finished file through
//! the savedata overlay with the shared `crysirror_video::avi_writer`; the
//! frames are held in memory until `closeAVI` under that writer's budget.
//! `openWAV` records one interval of raw PCM from a host-authorized input
//! (wamsoft/layerExAVI a56ffa67 Main.cpp, WIM_DATA writes dwBufferLength
//! bytes, without a RIFF header or requeue). The system codec chooser for
//! `openCompressedAVI` is unavailable.
//!
//! videoEncoder (217f6057 Main.cpp) uses the shared intra-only WMV2
//! encoder in place of the Windows WMV3 SDK. Every frame is a key frame.
//! Only immutable pixels and the writer move to the recording worker.
use crate::natives::{Rt, methods, object_arg, this_of, unsupported};
use crysirror_tasks::{Task, TaskPool};
use crysirror_tjs2::{
    Result, TjsError,
    runtime::{ObjectHandle, Variant},
};
use crysirror_video::avi_writer::DibAviWriter;
use crysirror_video::wmv_writer::WmvWriter;
use std::collections::BTreeMap;

/// Open AVI recordings by layer handle: (file name, writer, last frame).
#[derive(Default)]
pub(crate) struct State {
    pub(crate) capture_available: bool,
    wav: BTreeMap<usize, Capture>,
    wmv: BTreeMap<usize, (String, WmvWriter)>,
    pool: Option<TaskPool>,
    pending: Option<(ObjectHandle, String, Task<WmvWriter>)>,
    avi: BTreeMap<usize, (String, DibAviWriter, i64)>,
}
impl State {
    pub(crate) fn roots(&self, out: &mut Vec<ObjectHandle>) {
        if let Some((owner, _, _)) = &self.pending {
            out.push(*owner);
        }
    }
    /// The native destructor closes the file; write what was recorded.
    pub(crate) fn invalidate(
        &mut self,
        handle: usize,
        storage: Option<&crate::storage::Storage>,
        writes: &mut std::collections::VecDeque<Box<dyn crysirror_core::service::StorageWrite>>,
        log: &mut Vec<String>,
    ) {
        if let Some(wav) = self.wav.remove(&handle) {
            let job = storage
                .filter(|_| writes.len() < 64)
                .ok_or_else(|| anyhow::anyhow!("no storage write capacity"))
                .and_then(|s| s.begin_write(&wav.path, wav.bytes().into()));
            match job {
                Ok(job) => writes.push_back(job),
                Err(e) => log.push(format!("recording: {} was not written: {e:#}", wav.path)),
            }
        }
        let (name, bytes) = if let Some((name, writer, _)) = self.avi.remove(&handle) {
            (name, writer.finish())
        } else if let Some((name, writer)) = self.wmv.remove(&handle) {
            (name, writer.finish())
        } else {
            return;
        };
        let job = storage
            .filter(|_| writes.len() < 64)
            .ok_or_else(|| anyhow::anyhow!("no storage write capacity"))
            .and_then(|s| s.begin_write(&name, bytes.into()));
        match job {
            Ok(job) => writes.push_back(job),
            Err(e) => log.push(format!("recording: {name} was not written: {e:#}")),
        }
    }
}

fn err(e: impl std::fmt::Display) -> TjsError {
    TjsError::runtime(e.to_string())
}

fn close_avi(rt: &mut Rt, h: ObjectHandle) -> Result<()> {
    let Some((name, writer, _)) = rt.host().record.avi.get(&h.0) else {
        return Ok(());
    };
    if !rt.host().can_suspend {
        return Err(unsupported(
            "Layer.closeAVI in this callback",
            "a resumable atomic write",
        ));
    }
    if rt.host().writes.len() >= 64 {
        return Err(TjsError::runtime("native write queue budget"));
    }
    let job = rt
        .host()
        .storage()?
        .begin_write(name, writer.finish().into())
        .map_err(err)?;
    rt.host_mut().record.avi.remove(&h.0);
    rt.host_mut().writes.push_back(job);
    rt.request_suspend();
    Ok(())
}

fn open_avi(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant> {
    let h = this_of(rt, t, "Layer.openAVI")?;
    let name = a
        .first()
        .ok_or_else(TjsError::bad_param_count)?
        .to_tjs_string()?;
    let fps = a
        .get(1)
        .ok_or_else(TjsError::bad_param_count)?
        .to_integer()?;
    let fps = u32::try_from(fps).map_err(|_| TjsError::runtime("AVIFileCreateStream"))?;
    let layer = rt.host().layer(h)?.clone();
    if crate::storage::overlay_path(&name).map_err(err)?.is_none() {
        return Err(TjsError::runtime(format!("{name}:can't open")));
    }
    let writer = DibAviWriter::new(
        layer.image_width as u32,
        layer.image_height as u32,
        fps,
        Some("KIRIKIRI".into()),
    )
    .map_err(|_| TjsError::runtime("AVIFileCreateStream"))?;
    close_avi(rt, h)?;
    rt.host_mut().record.avi.insert(h.0, (name, writer, -1));
    Ok(Variant::Void)
}

fn record_avi(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant> {
    let h = this_of(rt, t, "Layer.recordAVI")?;
    let frame = a
        .first()
        .ok_or_else(TjsError::bad_param_count)?
        .to_integer()?;
    let Some((_, writer, last)) = rt.host().record.avi.get(&h.0) else {
        return Err(TjsError::runtime("AVI file not opened"));
    };
    if frame <= *last {
        return Ok(Variant::Void);
    }
    let size = writer.size();
    let layer = rt.host().layer(h)?;
    if [layer.image_width, layer.image_height] != [i64::from(size[0]), i64::from(size[1])] {
        return Err(TjsError::runtime("layer size has changed"));
    }
    if frame < 0 || frame > i64::from(u32::MAX) {
        return Err(TjsError::runtime("AVIStreamWrite"));
    }
    let (_, rgba) = crate::province_ex::pixels(rt, h, "Layer.recordAVI")?;
    let row = size[0] as usize * 4;
    let mut bgra = Vec::with_capacity(rgba.len());
    for line in rgba.chunks_exact(row).rev() {
        for p in line.chunks_exact(4) {
            bgra.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    let (_, writer, last) = rt.host_mut().record.avi.get_mut(&h.0).unwrap();
    writer
        .push(frame as u32, bgra)
        .map_err(|e| TjsError::runtime(format!("AVIStreamWrite: {e}")))?;
    *last = frame;
    Ok(Variant::Void)
}

fn declined(rt: &mut Rt, member: &str, capability: &str) -> TjsError {
    rt.host_mut().log.push(format!(
        "{member}: declined, the player does not provide {capability}"
    ));
    unsupported(member, capability)
}

pub(crate) fn install_layer_ex_avi(rt: &mut Rt) {
    let Some(class) = rt.global_member("Layer").object_handle() else {
        return;
    };
    methods(
        rt,
        class,
        &[
            ("openAVI", open_avi),
            ("openCompressedAVI", |rt, _, _| {
                Err(declined(
                    rt,
                    "Layer.openCompressedAVI",
                    "the system video compressor dialog",
                ))
            }),
            ("recordAVI", record_avi),
            ("closeAVI", |rt, t, _| {
                let h = this_of(rt, t, "Layer.closeAVI")?;
                close_avi(rt, h)?;
                Ok(Variant::Void)
            }),
            ("openWAV", open_wav),
            ("startWAV", |rt, t, _| {
                let h = this_of(rt, t, "Layer.startWAV")?;
                if let Some(c) = rt.host_mut().record.wav.get_mut(&h.0) {
                    if !c.started {
                        c.started = true;
                        c.running = true;
                        if rt.host().can_suspend {
                            rt.request_suspend();
                        }
                    }
                }
                Ok(Variant::Void)
            }),
            ("stopWAV", |rt, t, _| {
                let h = this_of(rt, t, "Layer.stopWAV")?;
                let now = rt.host().now;
                if let Some(c) = rt.host_mut().record.wav.get_mut(&h.0) {
                    c.stop(now).map_err(err)?;
                }
                Ok(Variant::Void)
            }),
            ("closeWAV", |rt, t, _| {
                let h = this_of(rt, t, "Layer.closeWAV")?;
                close_wav(rt, h)?;
                Ok(Variant::Void)
            }),
        ],
    );
}

const ENCODER_PROPERTIES: [(&str, i64); 6] = [
    ("videoQuality", 50),
    ("secondPerKey", 5),
    ("videoTimeScale", 1),
    ("videoTimeRate", 30),
    ("videoWidth", 640),
    ("videoHeight", 480),
];

pub(crate) fn install_video_encoder(rt: &mut Rt) {
    if rt.global_member("videoEncoder").object_handle().is_some() {
        return;
    }
    fn members(rt: &mut Rt, h: ObjectHandle) {
        for (name, default) in ENCODER_PROPERTIES {
            rt.set_object_member(
                h,
                &format!("__videoEncoder_{name}"),
                Variant::Integer(default),
            );
            rt.register_object_native_property(
                h,
                name,
                move |rt, t| {
                    let h = this_of(rt, t, name)?;
                    Ok(rt.object_member(h, &format!("__videoEncoder_{name}")))
                },
                move |rt, t, v| {
                    let h = this_of(rt, t, name)?;
                    // NCB long properties: integer conversion of the value.
                    let v = v.to_integer()? as i32;
                    rt.set_object_member(
                        h,
                        &format!("__videoEncoder_{name}"),
                        Variant::Integer(i64::from(v)),
                    );
                    Ok(())
                },
            );
        }
        methods(
            rt,
            h,
            &[
                ("open", open_wmv),
                ("close", |rt, t, _| {
                    let h = this_of(rt, t, "videoEncoder.close")?;
                    close_wmv(rt, h)?;
                    Ok(Variant::Void)
                }),
                ("encodeVideoSample", encode_sample),
            ],
        );
    }
    let class = rt.alloc_native_constructor(|rt: &mut Rt, this: Option<ObjectHandle>, _| {
        let instance = this
            .map(|h| rt.bound_this(h).unwrap_or(h))
            .filter(|h| *h != rt.global_handle())
            .unwrap_or_else(|| rt.alloc_ordinary_object());
        rt.add_object_class_info(instance, "videoEncoder");
        members(rt, instance);
        Ok(Variant::Object(instance))
    });
    rt.add_object_class_info(class, "videoEncoder");
    rt.set_global_member("videoEncoder", Variant::Object(class));
}

fn close_wmv(rt: &mut Rt, h: ObjectHandle) -> Result<()> {
    if !rt.host().record.wmv.contains_key(&h.0) {
        return Ok(());
    }
    if !rt.host().can_suspend || rt.host().writes.len() >= 64 {
        return Err(unsupported(
            "videoEncoder.close",
            "a resumable storage write",
        ));
    }
    let storage = rt.host().storage()?;
    let (name, writer) = rt.host().record.wmv.get(&h.0).unwrap();
    let job = storage
        .begin_write(name, writer.finish().into())
        .map_err(err)?;
    rt.host_mut().record.wmv.remove(&h.0);
    rt.host_mut().writes.push_back(job);
    rt.request_suspend();
    Ok(())
}
fn open_wmv(rt: &mut Rt, t: Option<ObjectHandle>, args: Vec<Variant>) -> Result<Variant> {
    let h = this_of(rt, t, "videoEncoder.open")?;
    let name = args
        .first()
        .ok_or_else(TjsError::bad_param_count)?
        .to_tjs_string()?;
    close_wmv(rt, h)?;
    let get = |key: &str| -> Result<u32> {
        let n = rt
            .object_member(h, &format!("__videoEncoder_{key}"))
            .to_integer()?;
        Ok(n.try_into().unwrap_or(0))
    };
    let writer = WmvWriter::new(
        [get("videoWidth")?, get("videoHeight")?],
        get("videoTimeRate")?,
        get("videoTimeScale")?,
        get("videoQuality")?,
    );
    let Ok(writer) = writer else {
        return Ok(Variant::Integer(0));
    };
    if crate::storage::overlay_path(&name).map_err(err)?.is_none()
        || rt.host().storage()?.asset_collision(&name)
        || rt.host().record.wmv.len() >= 4
    {
        return Ok(Variant::Integer(0));
    }
    rt.host_mut().record.wmv.insert(h.0, (name, writer));
    Ok(Variant::Integer(1))
}
fn encode_sample(rt: &mut Rt, t: Option<ObjectHandle>, args: Vec<Variant>) -> Result<Variant> {
    let h = this_of(rt, t, "videoEncoder.encodeVideoSample")?;
    let value = args.first().ok_or_else(TjsError::bad_param_count)?;
    let layer = object_arg(value)
        .filter(|&v| rt.host().layer(v).is_ok())
        .ok_or_else(|| TjsError::runtime("invalid type"))?;
    let size = rt
        .host()
        .record
        .wmv
        .get(&h.0)
        .ok_or_else(|| TjsError::runtime("not opened"))?
        .1
        .size();
    let l = rt.host().layer(layer)?;
    if [l.image_width, l.image_height] != size.map(i64::from) {
        return Err(TjsError::runtime("invalid layer size"));
    }
    if !rt.host().can_suspend || rt.host().record.pending.is_some() {
        return Err(unsupported(
            "encodeVideoSample",
            "a resumable encoder worker",
        ));
    }
    let (_, rgba) = crate::province_ex::pixels(rt, layer, "videoEncoder.encodeVideoSample")?;
    let state = &mut rt.host_mut().record;
    if state.pool.is_none() {
        state.pool = Some(TaskPool::new("krkr.videoEncoder", 1, 1).map_err(err)?);
    }
    let permit = state.pool.as_ref().unwrap().reserve().map_err(err)?;
    let (name, mut writer) = state.wmv.remove(&h.0).unwrap();
    let task = permit
        .spawn(move |cancel| {
            cancel.check()?;
            writer.push(&rgba)?;
            Ok(writer)
        })
        .map_err(err)?;
    state.pending = Some((h, name, task));
    rt.request_suspend();
    Ok(Variant::Void)
}
pub(crate) fn poll(
    rt: &mut Rt,
    host: &mut dyn crysirror_core::service::HostServices,
    client: crysirror_core::state::ClientId,
) -> anyhow::Result<bool> {
    for wav in rt.host_mut().record.wav.values_mut().filter(|w| w.running) {
        if wav.stream.is_none() {
            let input = host.open_audio_capture(client, wav.rate)?;
            anyhow::ensure!(input.sample_rate() == wav.rate, "capture rate mismatch");
            wav.stream = Some(input);
        }
        wav.read(host.now_ms())?;
    }
    let state = &mut rt.host_mut().record;
    if let Some((_, _, task)) = &mut state.pending {
        let Some(writer) = task.try_take()? else {
            return Ok(false);
        };
        let (h, name, _) = state.pending.take().unwrap();
        state.wmv.insert(h.0, (name, writer));
    }
    Ok(true)
}

struct Capture {
    path: String,
    rate: u32,
    started: bool,
    running: bool,
    stream: Option<Box<dyn crysirror_core::service::AudioCaptureStream>>,
    pcm: crysirror_audio::capture::PcmCaptureBuffer,
}
impl Capture {
    fn read(&mut self, now: u64) -> anyhow::Result<()> {
        if let Some(stream) = &mut self.stream {
            let mut frames = vec![];
            stream.read(now, &mut frames)?;
            if self.pcm.append(&frames) {
                self.stream = None;
                self.running = false;
            }
        }
        Ok(())
    }
    fn stop(&mut self, now: u64) -> anyhow::Result<()> {
        self.read(now)?;
        self.stream = None;
        self.running = false;
        Ok(())
    }
    fn bytes(&self) -> &[u8] {
        if self.started { self.pcm.bytes() } else { &[] }
    }
}
fn open_wav(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant> {
    let h = this_of(rt, t, "Layer.openWAV")?;
    rt.host().layer(h)?;
    let [name, channels, rate, bits, interval, ..] = a.as_slice() else {
        return Err(TjsError::bad_param_count());
    };
    if !rt.host().record.capture_available {
        return Err(declined(
            rt,
            "Layer.openWAV",
            "a granted audio capture source",
        ));
    }
    let path = name.to_tjs_string()?;
    if crate::storage::overlay_path(&path).map_err(err)?.is_none()
        || rt.host().storage()?.asset_collision(&path)
    {
        return Err(err("cannot create WAV file"));
    }
    let rate = u32::try_from(rate.to_integer()?).map_err(err)?;
    let interval = u32::try_from(interval.to_integer()?).map_err(err)?;
    if !(8000..=192000).contains(&rate) || !(1..=60000).contains(&interval) {
        return Err(err("waveInOpen"));
    }
    let frames = u64::from(rate) * u64::from(interval) / 1000;
    let channels = u8::try_from(channels.to_integer()?).map_err(err)?;
    let bits = u8::try_from(bits.to_integer()?).map_err(err)?;
    let other: usize = rt
        .host()
        .record
        .wav
        .iter()
        .filter(|(id, _)| **id != h.0)
        .map(|(_, c)| c.pcm.bytes().len())
        .sum();
    if other as u64 + frames * u64::from(channels) * u64::from(bits) / 8 > 32 << 20
        || (rt.host().record.wav.len() >= 4 && !rt.host().record.wav.contains_key(&h.0))
    {
        return Err(err("capture budget"));
    }
    let pcm = crysirror_audio::capture::PcmCaptureBuffer::new(channels, bits, frames as usize)
        .map_err(err)?;
    close_wav(rt, h)?;
    rt.host_mut().record.wav.insert(
        h.0,
        Capture {
            path,
            rate,
            started: false,
            running: false,
            stream: None,
            pcm,
        },
    );
    Ok(Variant::Void)
}
fn close_wav(rt: &mut Rt, h: ObjectHandle) -> Result<()> {
    let now = rt.host().now;
    let Some(c) = rt.host_mut().record.wav.get_mut(&h.0) else {
        return Ok(());
    };
    c.stop(now).map_err(err)?;
    if rt.host().writes.len() >= 64 {
        return Err(err("capture write budget"));
    }
    let c = &rt.host().record.wav[&h.0];
    let job = rt
        .host()
        .storage()?
        .begin_write(&c.path, c.bytes().into())
        .map_err(err)?;
    rt.host_mut().record.wav.remove(&h.0);
    rt.host_mut().writes.push_back(job);
    if rt.host().can_suspend {
        rt.request_suspend();
    }
    Ok(())
}
