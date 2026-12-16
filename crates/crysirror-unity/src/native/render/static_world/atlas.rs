// SPDX-License-Identifier: MPL-2.0
//! Unity static renderers share the lightmap list, but carry independent
//! atlas transforms. Resolve serialized and script-set textures lazily.
use super::{Engine, Result, Runtime, props};
use crate::{
    PPtr,
    managed::{Fields, Value},
    native::{bind::auto, loader},
    world6::TexEnv,
};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Receiver {
    pub color: i32,
    pub direction: Option<i32>,
    pub st: [f32; 4],
}

impl Receiver {
    pub fn texture(id: i32) -> TexEnv {
        TexEnv {
            texture: PPtr {
                file_id: props::INSTANCE_FILE,
                path_id: i64::from(id),
            },
            scale: [1.; 2],
            offset: [0.; 2],
        }
    }
}

#[derive(Default)]
pub(super) struct List {
    entries: Option<(Fields, Option<usize>)>,
    resolved: HashMap<usize, Option<(i32, Option<i32>)>>,
}

impl List {
    pub fn receiver(
        &mut self,
        e: &Engine,
        vm: &mut Runtime,
        fields: &Fields,
    ) -> Result<Option<Receiver>> {
        let Some(index) = fields
            .int("m_LightmapIndex")
            .filter(|i| (0..0xfffe).contains(i))
        else {
            return Ok(None);
        };
        let index = index as usize;
        if self.entries.is_none() {
            self.entries = Some(auto::static_fields(e, "UnityEngine.LightmapSettings")?);
        }
        let (entries, file) = self.entries.as_ref().unwrap();
        let Some(Value::Struct(entry)) = entries.array("m_Lightmaps").and_then(|v| v.get(index))
        else {
            return Ok(None);
        };
        let ids = match self.resolved.get(&index) {
            Some(pair) => *pair,
            None => {
                let mut texture = |key: &str| -> Result<Option<i32>> {
                    let Some(Value::PPtr(p)) = entry.get(key) else {
                        return Ok(None);
                    };
                    if p.path_id == 0 {
                        return Ok(None);
                    }
                    if p.file_id == props::INSTANCE_FILE {
                        let id = i32::try_from(p.path_id)?;
                        return Ok(e.world()?.objects.contains_key(&id).then_some(id));
                    }
                    let Some(file) = *file else { return Ok(None) };
                    let v = loader::load_pptr(e, vm, file, *p)?;
                    Ok(e.world()?.try_id(&v))
                };
                let pair = match texture("m_Lightmap")? {
                    None => None,
                    Some(color) => Some((color, texture("m_DirLightmap")?)),
                };
                self.resolved.insert(index, pair);
                pair
            }
        };
        let st = fields
            .components("m_LightmapTilingOffset")
            .and_then(|v| <[f32; 4]>::try_from(v).ok())
            .unwrap_or([1., 1., 0., 0.]);
        Ok(ids.map(|(color, direction)| Receiver {
            color,
            direction,
            st,
        }))
    }
}
