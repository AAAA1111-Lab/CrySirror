// SPDX-License-Identifier: MPL-2.0
//! Cache and DoNothingAndCache use client-scoped disk storage. Only the
//! authored state is cacheable. Live edits must never poison the next load.
use super::*;
use crysirror_core::path::{Mount, VfsPath};
use crysirror_resource::checksum::sha256;

const MAX: usize = 64 << 20;

#[derive(Default, Clone)]
pub(super) struct Disk {
    pub path: Option<VfsPath>,
    pub available: bool,
    pub changed: bool,
}
impl Disk {
    pub fn key(f: &Fields, inputs: &[Property], outputs: &[Output]) -> Self {
        if !matches!(f.int("m_LoadingBehavior"), Some(4 | 5))
            || inputs
                .iter()
                .any(|p| p.texture.is_some() || p.name == "$time")
        {
            return Self::default();
        }
        let Some(hash) = f.fields("m_Hash") else {
            return Self::default();
        };
        let mut data = vec![];
        for i in 0..16 {
            let Some(byte) = hash
                .int(&format!("bytes[{i}]"))
                .and_then(|v| u8::try_from(v).ok())
            else {
                return Self::default();
            };
            data.push(byte)
        }
        if data.iter().all(|&b| b == 0) {
            return Self::default();
        }
        for name in ["m_Width", "m_Height"] {
            data.extend(f.int(name).unwrap_or(0).to_le_bytes());
        }
        for o in outputs {
            data.extend(o.uid.to_le_bytes());
            data.extend(o.format.to_le_bytes());
            let (uid, gray, invert) = o.alpha.unwrap_or_default();
            data.extend(uid.to_le_bytes());
            data.extend([gray as u8, invert as u8]);
        }
        data.extend(properties::preset(inputs).as_bytes());
        let digest = sha256(&data)
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect::<String>();
        Self {
            path: VfsPath::new(Mount::Cache, &format!("unity-substance/v1-{digest}")).ok(),
            ..Self::default()
        }
    }
    pub fn read(&self, e: &Engine, outputs: &[Output]) -> Option<Vec<(i32, Pixels)>> {
        let path = self.path.as_ref()?;
        let reader = e.storage.open_read(path).ok()?;
        let bytes = crysirror_resource::io::read_all(reader.as_ref(), MAX as u64).ok()?;
        decode(&bytes, outputs)
    }
}
pub(super) fn encode(images: &[(i32, Pixels)]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for (_, p) in images {
        if p.rgba.len() > MAX.saturating_sub(bytes.len() + 40) {
            return None;
        }
        bytes.extend(p.width.to_le_bytes());
        bytes.extend(p.height.to_le_bytes());
        bytes.extend(&*p.rgba);
    }
    bytes.extend(sha256(&bytes));
    Some(bytes)
}
fn decode(bytes: &[u8], outputs: &[Output]) -> Option<Vec<(i32, Pixels)>> {
    let (mut data, sum) = bytes.split_at_checked(bytes.len().checked_sub(32)?)?;
    if sha256(data) != sum {
        return None;
    }
    let mut images = Vec::new();
    for o in outputs {
        let width = u32::from_le_bytes(data.get(..4)?.try_into().ok()?);
        let height = u32::from_le_bytes(data.get(4..8)?.try_into().ok()?);
        let n = width.checked_mul(height)?.checked_mul(4)? as usize;
        if n == 0 {
            return None;
        }
        let (rgba, rest) = data.get(8..)?.split_at_checked(n)?;
        data = rest;
        images.push((
            o.id,
            Pixels {
                width,
                height,
                rgba: rgba.into(),
                revision: 0,
            },
        ));
    }
    data.is_empty().then_some(images)
}

#[test]
fn cache_validates_pixels_and_rebinds_current_texture_id() {
    let image = Pixels {
        width: 1,
        height: 1,
        revision: 7,
        rgba: Arc::from([1, 2, 3, 4]),
    };
    let outputs = [Output {
        id: 77,
        uid: 91,
        name: "albedo".into(),
        kind: 1,
        format: 4,
        alpha: None,
    }];
    let mut bytes = encode(&[(1, image)]).unwrap();
    let images = decode(&bytes, &outputs).unwrap();
    assert_eq!(images[0].0, 77);
    assert_eq!(&*images[0].1.rgba, [1, 2, 3, 4]);
    assert!(decode(&bytes, &[]).is_none());
    bytes[8] ^= 1;
    assert!(decode(&bytes, &outputs).is_none());
    assert!(decode(&bytes[..12], &outputs).is_none());
}
