// SPDX-License-Identifier: MPL-2.0
//! 2011 and late layer clippers (cmdCreateClipper 0xa0, cmdDestroyClipper
//! 0xa2).
//!
//! cmdCreateClipper (2011, late 0x162be0) splits "id,type,from,to,mask"
//! and resolves both native layers through cmdLid2lid; createClipper
//! (2011 0x62610, late 0xc0e80) builds an 8-bit view-sized matte from the
//! mask image placed at the origin (zero outside it), or a solid 0x00/0xFF
//! matte without one (type bit 0x10). The scene (late 0x24f2d0) keeps up
//! to eight; type bits 0..1 assign the clipper to live layers of the range
//! and layer creation (0x24f830/0x24fa10 via 0x259470) assigns the first
//! clipper whose range covers a new layer. A clipped layer's alpha is
//! multiplied by the matte. cmdDestroyClipper (0xc33d0) removes one (or all
//! with -1); bit 0 also clears the layers' assignment.
//!
//! Here the matte is a canvas stencil on every host layer of the range
//! (native layer n is host layer 256 + n), reconciled after each step.
use anyhow::{Result, bail, ensure};
use crysirror_core::{
    image_processing::{ImageInput, ImageJob, ImageProcessState},
    path::{Mount, VfsPath},
    service::{EngineQuery, HostServices},
    state::ClientId,
};
use crysirror_tasks::{Task, TaskPool};
use serde_json::{Value, json};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Create {
    pub id: u8,
    pub kind: u32,
    /// Native (compact) layer range after cmdLid2lid.
    pub layers: [i32; 2],
    /// The mask image, or the solid matte level without one.
    pub mask: std::result::Result<String, u8>,
}

impl Create {
    pub fn parse(raw: &[u8], late: bool) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(5, |b| *b == b',').collect();
        ensure!(f.len() == 5, "short ExHibit clipper record");
        let n = |i: usize| crate::branch::number(f[i]);
        let id = n(0)?;
        let kind = n(1)? as u32;
        let (from, to) = (n(2)?, n(3)?);
        ensure!((0..=7).contains(&id), "unsupported ExHibit clipper id {id}");
        // Event clippers (0x40) follow the magnification; none are authored.
        ensure!(kind & !0x93 == 0, "unsupported ExHibit clipper type {kind:#x}");
        // Equal ids 1000..=1999 and 2000..=2007 select a character's or a
        // draw slot's used layers; none are authored.
        ensure!(from != to || !(1000..=2007).contains(&from), "unsupported ExHibit character clipper range");
        let lid = |v: i32| if late { crate::view_definitions::layer_late(v) } else { crate::view_definitions::layer2011(v) };
        let layers = [lid(from)?, lid(to)?];
        ensure!(layers[0] <= layers[1], "empty ExHibit clipper range");
        let name = std::str::from_utf8(f[4])?;
        // The late command passes NULL for "NULL" and "*".
        let mask = if late && matches!(name, "NULL" | "*") || name.is_empty() {
            Err(if kind & 0x10 != 0 { 255 } else { 0 })
        } else {
            Ok(VfsPath::new(Mount::Asset, &name.replace('\\', "/"))?.relative().to_owned())
        };
        Ok(Self { id: id as u8, kind, layers, mask })
    }
}

/// cmdDestroyClipper: id (-1 for all), bit 0 clears layer assignments,
/// bit 7 redraws.
pub(super) fn destroy(args: &[i32]) -> Result<Option<u8>> {
    let [id, flags] = args else { bail!("unsupported ExHibit clipper removal layout") };
    ensure!(flags & !0x81 == 0 && (-1..=7).contains(id), "unsupported ExHibit clipper removal");
    Ok(u8::try_from(*id).ok())
}

struct Clipper {
    layers: [i32; 2],
    asset: String,
}

enum Loading {
    Read(Create, Task<ImageInput>),
    Decode(Create, ImageJob),
}

#[derive(Default)]
pub(super) struct Clippers {
    slots: [Option<Clipper>; 8],
    loading: Option<Loading>,
    /// Host layers whose stencil this module installed, by clipper id.
    applied: std::collections::BTreeMap<u32, Option<String>>,
}

impl Clippers {
    pub fn active(&self) -> bool {
        self.slots.iter().any(Option::is_some) || !self.applied.is_empty()
    }

    /// Load the matte; Ok(false) while it is still preparing.
    pub fn create(
        &mut self,
        create: Create,
        h: &mut dyn HostServices,
        client: ClientId,
        worker: &TaskPool,
        canvas: [u32; 2],
    ) -> Result<bool> {
        let loading = match self.loading.take() {
            Some(l) => l,
            None => match &create.mask {
                Ok(name) => {
                    let storage = h.storage(client)?;
                    let path = VfsPath::new(Mount::Asset, name)?;
                    let task = worker.spawn(move |cancel| {
                        cancel.check()?;
                        let reader = storage.open_read(&path)?;
                        let mut bytes = crysirror_resource::read_all(reader.as_ref(), 16 << 20)?;
                        let word = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().expect("GYU header"));
                        ensure!(bytes.len() >= 36 && bytes.starts_with(b"GYU\x1a"), "unsupported ExHibit clipper mask");
                        // An 8-bit matte stores coverage indices; publish
                        // them through an identity palette.
                        if word(&bytes, 12) == 8 && word(&bytes, 32) == 256 && bytes.len() >= 36 + 1024 {
                            for (i, entry) in bytes[36..36 + 1024].chunks_exact_mut(4).enumerate() {
                                entry.copy_from_slice(&[i as u8, i as u8, i as u8, 0]);
                            }
                        }
                        let size = [word(&bytes, 16), word(&bytes, 20)];
                        Ok(ImageInput::Encoded { name: path.relative().to_owned(), bytes: bytes.into(), size })
                    })?;
                    Loading::Read(create, task)
                }
                Err(level) => {
                    let input = ImageInput::Solid { size: canvas, color: [*level, *level, *level, 255] };
                    let job = h.image_metadata(client)?.begin_process(input, Arc::from(&b"[]"[..]))?;
                    Loading::Decode(create, job)
                }
            },
        };
        match loading {
            Loading::Read(create, mut task) => {
                match task.try_take()? {
                    Some(input) => {
                        let job = h.image_metadata(client)?.begin_process(input, Arc::from(&b"[]"[..]))?;
                        self.loading = Some(Loading::Decode(create, job));
                    }
                    None => self.loading = Some(Loading::Read(create, task)),
                }
                Ok(false)
            }
            Loading::Decode(create, mut job) => match job.poll()? {
                ImageProcessState::Pending => {
                    self.loading = Some(Loading::Decode(create, job));
                    Ok(false)
                }
                ImageProcessState::Failed(e) => bail!("ExHibit clipper mask: {e}"),
                ImageProcessState::Ready(image) => {
                    let upload = h.publish_image_resource(client, 0x4300_0000 | u32::from(create.id), image)?;
                    let asset = upload.path.relative().to_owned();
                    if let Some(old) = self.slots[usize::from(create.id)].replace(Clipper { layers: create.layers, asset }) {
                        self.release(h, client, old, canvas)?;
                    }
                    Ok(true)
                }
            },
        }
    }

    pub fn destroy(&mut self, id: Option<u8>, h: &mut dyn HostServices, client: ClientId, canvas: [u32; 2]) -> Result<()> {
        let ids: Vec<usize> = match id {
            Some(id) => vec![usize::from(id)],
            None => (0..8).collect(),
        };
        for i in ids {
            if let Some(old) = self.slots[i].take() {
                self.release(h, client, old, canvas)?;
            }
        }
        Ok(())
    }

    fn release(&mut self, h: &mut dyn HostServices, client: ClientId, old: Clipper, canvas: [u32; 2]) -> Result<()> {
        // Remove the stencil before its image goes away.
        self.reconcile(h, client, canvas)?;
        let _ = old.layers;
        h.release_image_resource(client, &old.asset)?;
        Ok(())
    }

    /// The stencil asset of native layer `n`: the first covering clipper.
    fn stencil(&self, n: i32) -> Option<&str> {
        self.slots.iter().flatten().find(|c| (c.layers[0]..=c.layers[1]).contains(&n)).map(|c| c.asset.as_str())
    }

    /// Install or remove the canvas stencil on the covered host layers.
    pub fn reconcile(&mut self, h: &mut dyn HostServices, client: ClientId, canvas: [u32; 2]) -> Result<()> {
        if !self.active() {
            return Ok(());
        }
        let mut ids: std::collections::BTreeSet<u32> = self.applied.keys().copied().collect();
        for c in self.slots.iter().flatten() {
            ids.extend((c.layers[0].max(0)..=c.layers[1].min(0xe9)).map(|n| 256 + n as u32));
        }
        let mut ops = Vec::new();
        for id in ids {
            let want = self.stencil(id as i32 - 256).map(str::to_owned);
            let layer: Value = serde_json::from_slice(&h.query_engine(client, EngineQuery::Layer(id))?)?;
            if layer.is_null() {
                self.applied.remove(&id);
                continue;
            }
            let have = layer["filter"]["stencil"]["asset"].as_str().map(str::to_owned);
            if have == want {
                match &want {
                    Some(_) => { self.applied.insert(id, want); }
                    None => { self.applied.remove(&id); }
                }
                continue;
            }
            let mut filter = if layer["filter"].is_null() { json!({}) } else { layer["filter"].clone() };
            match &want {
                Some(asset) => {
                    filter["stencil"] = json!({"asset":asset,"canvas":canvas,"origin":[0,0],"nearest":true,"outside_zero":true});
                    self.applied.insert(id, want.clone());
                }
                None => {
                    if let Some(map) = filter.as_object_mut() {
                        map.remove("stencil");
                    }
                    self.applied.remove(&id);
                }
            }
            let empty = filter.as_object().is_some_and(|m| m.is_empty());
            ops.push(json!({"op":"set_filter","id":id,"filter": if empty { Value::Null } else { filter }}));
        }
        if !ops.is_empty() {
            h.submit_engine(client, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipper_records_resolve_native_layers() -> Result<()> {
        let c = Create::parse(b"5,3,800,805,res\\g\\ev\\sonota\\window-tatie-mask.gyu", true)?;
        assert_eq!((c.id, c.kind, c.layers), (5, 3, [144, 149]));
        assert_eq!(c.mask, Ok("res/g/ev/sonota/window-tatie-mask.gyu".into()));
        let c = Create::parse(b"0,3,650,650,res\\g\\ev\\sonota\\white.gyu", true)?;
        assert_eq!(c.layers, [104, 104]);
        let c = Create::parse(b"0,0,305,605,res\\g\\ev\\12\\1205.gyu", false)?;
        assert_eq!(c.layers, [9, 97]);
        assert_eq!(Create::parse(b"1,16,650,650,NULL", true)?.mask, Err(255));
        assert!(Create::parse(b"1,64,650,650,x.gyu", true).is_err());
        assert_eq!(destroy(&[-1, 0])?, None);
        assert_eq!(destroy(&[5, 0x81])?, Some(5));
        assert!(destroy(&[8, 0]).is_err());
        Ok(())
    }
}
