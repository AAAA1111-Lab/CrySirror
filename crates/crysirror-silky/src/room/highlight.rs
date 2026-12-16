use super::{Maps, Room, Wait};
use anyhow::{Context, Result};
use crysirror_core::{image_processing::RgbaImage, service::HostServices, state::ClientId};
use std::sync::Arc;

pub(super) struct Highlight {
    rect: [u32; 4],
    rgba: Arc<[u8]>,
}

impl Highlight {
    // Native 0x44b78f assigns ARGB 0x40ffffe0 only where the CAREA byte matches.
    // Crop the transparent border before publishing through the shared image service.
    pub(super) fn from_map(map: &[u8], [width, height]: [u32; 2], id: u8) -> Option<Self> {
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        for (at, &v) in map.iter().enumerate() {
            if v == id {
                let x = at as u32 % width;
                let y = at as u32 / width;
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
        if left == width {
            return None;
        }
        let mut rgba = Vec::with_capacity(((right - left) * (bottom - top) * 4) as usize);
        for y in top..bottom {
            let row = (y * width) as usize;
            for &v in &map[row + left as usize..row + right as usize] {
                rgba.extend(if v == id { [255, 255, 224, 64] } else { [0; 4] });
            }
        }
        Some(Self {
            rect: [left, top, right - left, bottom - top],
            rgba: rgba.into(),
        })
    }
}

pub(crate) struct ActiveHighlight {
    map: String,
    id: u8,
    pub(crate) rect: [u32; 4],
    pub(crate) path: String,
}

impl Maps {
    pub(crate) fn sync_highlight(
        &self,
        live: &mut Option<ActiveHighlight>,
        room: Option<&Room>,
        host: &mut dyn HostServices,
        client: ClientId,
    ) -> Result<()> {
        let wanted = room.and_then(|r| match (&r.wait, r.hover) {
            (Wait::Hotspot { member, count }, Some(n)) if (1..=i32::from(*count)).contains(&n) => {
                Some((member, n as u8))
            }
            _ => None,
        });
        if wanted == live.as_ref().map(|h| (&h.map, h.id)) {
            return Ok(());
        }
        let next = if let Some((map, id)) = wanted {
            let region = self
                .highlights
                .get(&(map.clone(), id))
                .context("missing room highlight region")?;
            let [_, _, w, h] = region.rect;
            let image = RgbaImage::new(client, [w, h], Arc::clone(&region.rgba))?;
            let uploaded = host.publish_image_resource(client, 0x534b0000, Arc::new(image))?;
            Some(ActiveHighlight {
                map: map.clone(),
                id,
                rect: region.rect,
                path: uploaded.path.relative().to_owned(),
            })
        } else {
            None
        };
        if let Some(old) = std::mem::replace(live, next) {
            host.release_image_resource(client, &old.path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_region_tint_preserves_disconnected_pixels_and_holes() {
        let map = [0, 3, 0, 3, 0, 0, 255, 3, 0, 0];
        let region = Highlight::from_map(&map, [5, 2], 3).unwrap();
        assert_eq!(region.rect, [1, 0, 3, 2]);
        let lit = [255, 255, 224, 64];
        assert_eq!(
            &*region.rgba,
            [lit, [0; 4], lit, [0; 4], lit, [0; 4]].concat()
        );
        assert!(Highlight::from_map(&map, [5, 2], 1).is_none());
    }
}
