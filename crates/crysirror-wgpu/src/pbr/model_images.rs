// SPDX-License-Identifier: MPL-2.0
//! Ordinary models share decoded images. Generated GLBs can drop their CPU
//! mip chains and still share GPU uploads via the immutable source allocation.
use super::{Gpu, PbrRenderer, cpu};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
};

// A weak source keeps the allocation identity from being recycled. A weak
// texture keeps an inactive model from pinning a GPU image through this cache.
enum Source {
    Generated(Weak<[u8]>),
    Decoded(Weak<cpu::MipImage>),
}
impl Source {
    fn key(&self, srgb: bool) -> (bool, usize, bool) {
        match self {
            Self::Generated(image) => (true, image.as_ptr().cast::<u8>() as usize, srgb),
            Self::Decoded(image) => (false, image.as_ptr() as usize, srgb),
        }
    }
}
struct Entry {
    _source: Source,
    texture: Weak<wgpu::Texture>,
    view: wgpu::TextureView,
}

#[derive(Default)]
pub(super) struct Images(HashMap<(bool, usize, bool), Entry>);

impl Images {
    pub(super) fn upload(
        &mut self,
        gpu: &Gpu,
        image: &Arc<cpu::MipImage>,
        original: Option<&Weak<[u8]>>,
    ) -> (Arc<wgpu::Texture>, wgpu::TextureView) {
        let source = match original {
            Some(bytes) => Source::Generated(bytes.clone()),
            None => Source::Decoded(Arc::downgrade(image)),
        };
        let key = source.key(image.srgb);
        if let Some(entry) = self.0.get(&key)
            && let Some(texture) = entry.texture.upgrade()
        {
            return (texture, entry.view.clone());
        }
        let mut w = image.width;
        let mut h = image.height;
        let mut base = 0;
        if crate::low_memory_3d() {
            // Use the existing format-aware filtered mip chain. Applies only
            // to conventional normalized-coordinate model material maps, not
            // guest shader textures, runtime targets or exact texel reads.
            const MAX_EDGE: u32 = 1024;
            while w.max(h) > MAX_EDGE && base + 1 < image.levels.len() {
                (w, h) = ((w / 2).max(1), (h / 2).max(1));
                base += 1;
            }
        }
        let (texture, view) = PbrRenderer::upload_rgba(gpu, w, h, &image.levels[base..], image.srgb);
        let texture = Arc::new(texture);
        self.0.insert(
            key,
            Entry {
                _source: source,
                texture: Arc::downgrade(&texture),
                view: view.clone(),
            },
        );
        (texture, view)
    }

    pub(super) fn prune(&mut self) {
        self.0.retain(|_, entry| entry.texture.strong_count() > 0);
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}
