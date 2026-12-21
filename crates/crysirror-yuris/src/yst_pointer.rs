// SPDX-License-Identifier: MPL-2.0
//! Standalone YST pointer state and shared pixel coverage preparation.
use anyhow::{Result, bail, ensure};
use crysirror_core::{
    image_processing::{ImageInput, ImageJob, ImageProcessState, ImageResource},
    service::{HostServices, InputFrame, buttons},
    state::ClientId,
};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Pointer {
    pub point: [i32; 2],
    previous: u64,
    pub left: i32,
    pub right: i32,
}

impl Pointer {
    pub fn sample(&mut self, input: InputFrame, enabled: bool) {
        self.point = [input.pointer_x, input.pointer_y];
        let current = if enabled {
            (input.buttons_down | input.buttons_pressed)
                & (buttons::MOUSE_LEFT | buttons::MOUSE_RIGHT)
        } else {
            0
        };
        let next = |mask, count: i32| match (current & mask != 0, self.previous & mask != 0) {
            (true, false) => 1,
            (true, true) => count.max(1).saturating_add(1),
            (false, true) => -1,
            (false, false) => 0,
        };
        self.left = next(buttons::MOUSE_LEFT, self.left);
        self.right = next(buttons::MOUSE_RIGHT, self.right);
        self.previous = current;
    }
}

pub(super) struct PendingHit {
    key: String,
    dest: String,
    point: [u32; 2],
    job: ImageJob,
}

#[derive(Default)]
pub(super) struct Coverage {
    recent: Option<(String, Arc<dyn ImageResource>)>,
    pending: Option<PendingHit>,
}
impl Coverage {
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// YST wants the original texel alpha. Decode through the owning host's
    /// shared source capability and wait before consuming the result, without
    /// reading back the GPU frame or redrawing a private VM surface.
    pub fn query(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        key: &str,
        destination: String,
        point: [u32; 2],
    ) -> Result<Option<(String, u8)>> {
        if let Some((last, pixels)) = &self.recent
            && last == key
        {
            let alpha = pixels.pixel_at(point)?.map_or(0, |rgba| rgba[3]);
            return Ok(Some((destination, alpha)));
        }
        ensure!(
            self.pending.is_none(),
            "a YST coverage request is already active"
        );
        let images = host.image_metadata(client)?;
        let size = images.size(key)?;
        ensure!(
            u64::from(size[0]) * u64::from(size[1]) <= 2_097_152,
            "YST coverage pixel budget"
        );
        let fingerprint = images.fingerprint(key)?;
        let job = images.begin_process(
            ImageInput::Asset {
                path: key.into(),
                size,
                fingerprint: Some(fingerprint),
            },
            Arc::from(&b"[]"[..]),
        )?;
        self.pending = Some(PendingHit {
            key: key.into(),
            dest: destination,
            point,
            job,
        });
        Ok(None)
    }
    pub fn poll(&mut self) -> Result<Option<(String, u8)>> {
        let Some(pending) = &mut self.pending else {
            return Ok(None);
        };
        match pending.job.poll()? {
            ImageProcessState::Pending => Ok(None),
            ImageProcessState::Failed(error) => bail!("YST coverage: {error}"),
            ImageProcessState::Ready(image) => {
                let finished = self.pending.take().unwrap();
                let alpha = image.pixel_at(finished.point)?.map_or(0, |rgba| rgba[3]);
                self.recent = Some((finished.key, image));
                Ok(Some((finished.dest, alpha)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn left_button_edges_and_held_counter() {
        let mut state = Pointer::default();
        let held = InputFrame {
            buttons_down: buttons::MOUSE_LEFT,
            ..Default::default()
        };
        state.sample(held, true);
        assert_eq!(state.left, 1);
        state.sample(held, true);
        assert_eq!(state.left, 2);
        state.sample(InputFrame::default(), true);
        assert_eq!(state.left, -1);
        state.sample(InputFrame::default(), true);
        assert_eq!(state.left, 0);
        state.sample(held, false);
        assert_eq!(state.left, 0);
    }
}
