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
//! `openCompressedAVI` opens the system codec chooser dialog and
//! `openWAV` records from the audio input device; the player does neither,
//! so both fail visibly and are logged. `startWAV`/`stopWAV`/`closeWAV`
//! without an opened device do nothing, as natively.
//!
//! videoEncoder encodes WMV through the Windows Media Format SDK. CrySirror
//! has no WMV encoder, so `open` fails visibly (logged) instead of creating
//! a file; properties keep their native defaults and `encodeVideoSample`
//! without an open encoder raises the native `not opened`.
use crate::natives::{Rt, methods, object_arg, this_of, unsupported};
use crysirror_tjs2::{
    Result, TjsError,
    runtime::{ObjectHandle, Variant},
};
use crysirror_video::avi_writer::DibAviWriter;
use std::collections::BTreeMap;

/// Open AVI recordings by layer handle: (file name, writer, last frame).
#[derive(Default)]
pub(crate) struct State {
    avi: BTreeMap<usize, (String, DibAviWriter, i64)>,
}
impl State {
    /// The native destructor closes the file; write what was recorded.
    pub(crate) fn invalidate(&mut self, handle: usize, storage: Option<&crate::storage::Storage>, writes: &mut std::collections::VecDeque<Box<dyn crysirror_core::service::StorageWrite>>, log: &mut Vec<String>) {
        let Some((name, writer, _)) = self.avi.remove(&handle) else { return };
        let job = storage
            .filter(|_| writes.len() < 64)
            .ok_or_else(|| anyhow::anyhow!("no storage write capacity"))
            .and_then(|s| s.begin_write(&name, writer.finish().into()));
        match job {
            Ok(job) => writes.push_back(job),
            Err(e) => log.push(format!("layerExAVI: {name} was not written: {e:#}")),
        }
    }
}

fn err(e: impl std::fmt::Display) -> TjsError {
    TjsError::runtime(e.to_string())
}

fn close_avi(rt: &mut Rt, h: ObjectHandle) -> Result<()> {
    let Some((name, writer, _)) = rt.host().record.avi.get(&h.0) else { return Ok(()) };
    if !rt.host().can_suspend {
        return Err(unsupported("Layer.closeAVI in this callback", "a resumable atomic write"));
    }
    if rt.host().writes.len() >= 64 {
        return Err(TjsError::runtime("native write queue budget"));
    }
    let job = rt.host().storage()?.begin_write(name, writer.finish().into()).map_err(err)?;
    rt.host_mut().record.avi.remove(&h.0);
    rt.host_mut().writes.push_back(job);
    rt.request_suspend();
    Ok(())
}

fn open_avi(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant> {
    let h = this_of(rt, t, "Layer.openAVI")?;
    let name = a.first().ok_or_else(TjsError::bad_param_count)?.to_tjs_string()?;
    let fps = a.get(1).ok_or_else(TjsError::bad_param_count)?.to_integer()?;
    let fps = u32::try_from(fps).map_err(|_| TjsError::runtime("AVIFileCreateStream"))?;
    let layer = rt.host().layer(h)?.clone();
    if crate::storage::overlay_path(&name).map_err(err)?.is_none() {
        return Err(TjsError::runtime(format!("{name}:can't open")));
    }
    let writer = DibAviWriter::new(layer.image_width as u32, layer.image_height as u32, fps, Some("KIRIKIRI".into()))
        .map_err(|_| TjsError::runtime("AVIFileCreateStream"))?;
    close_avi(rt, h)?;
    rt.host_mut().record.avi.insert(h.0, (name, writer, -1));
    Ok(Variant::Void)
}

fn record_avi(rt: &mut Rt, t: Option<ObjectHandle>, a: Vec<Variant>) -> Result<Variant> {
    let h = this_of(rt, t, "Layer.recordAVI")?;
    let frame = a.first().ok_or_else(TjsError::bad_param_count)?.to_integer()?;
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
    writer.push(frame as u32, bgra).map_err(|e| TjsError::runtime(format!("AVIStreamWrite: {e}")))?;
    *last = frame;
    Ok(Variant::Void)
}

fn declined(rt: &mut Rt, member: &str, capability: &str) -> TjsError {
    rt.host_mut().log.push(format!("{member}: declined, the player does not provide {capability}"));
    unsupported(member, capability)
}

pub(crate) fn install_layer_ex_avi(rt: &mut Rt) {
    let Some(class) = rt.global_member("Layer").object_handle() else { return };
    methods(
        rt,
        class,
        &[
            ("openAVI", open_avi),
            ("openCompressedAVI", |rt, _, _| Err(declined(rt, "Layer.openCompressedAVI", "the system video compressor dialog"))),
            ("recordAVI", record_avi),
            ("closeAVI", |rt, t, _| {
                let h = this_of(rt, t, "Layer.closeAVI")?;
                close_avi(rt, h)?;
                Ok(Variant::Void)
            }),
            ("openWAV", |rt, _, _| Err(declined(rt, "Layer.openWAV", "audio input device recording"))),
            ("startWAV", |_, _, _| Ok(Variant::Void)),
            ("stopWAV", |_, _, _| Ok(Variant::Void)),
            ("closeWAV", |_, _, _| Ok(Variant::Void)),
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
            rt.set_object_member(h, &format!("__videoEncoder_{name}"), Variant::Integer(default));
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
                    rt.set_object_member(h, &format!("__videoEncoder_{name}"), Variant::Integer(i64::from(v)));
                    Ok(())
                },
            );
        }
        methods(
            rt,
            h,
            &[
                ("open", |rt, _, a| {
                    if a.is_empty() {
                        return Err(TjsError::bad_param_count());
                    }
                    Err(declined(rt, "videoEncoder.open", "a WMV encoder"))
                }),
                ("close", |_, _, _| Ok(Variant::Void)),
                ("encodeVideoSample", |rt, _, a| {
                    let Some(layer) = a.first() else { return Err(TjsError::bad_param_count()) };
                    let is_layer = object_arg(layer).is_some_and(|o| {
                        let o = rt.bound_this(o).unwrap_or(o);
                        rt.object_class_infos(o).iter().any(|c| c == "Layer")
                    });
                    if !is_layer {
                        return Err(TjsError::runtime("invalid type"));
                    }
                    Err(TjsError::runtime("not opened"))
                }),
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
