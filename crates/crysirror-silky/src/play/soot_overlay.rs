//! The dense preset reveals a separate retained layer with rule 61. The
//! parent's sprites and the MES background keep their own lifetimes.
use super::*;
use crate::profile::CANVAS;
use crysirror_core::image_processing::{ImageInput, ImageJob, ImageProcessState, RgbaImage};
use std::sync::Arc;

pub(super) const ART: &str = "silky/layer/SOOT2.AKB";

#[derive(Default)]
pub(super) struct SootOverlay {
    source_job: Option<ImageJob>,
    rule_job: Option<Task<Arc<[u8]>>>,
    source: Option<Arc<[u8]>>,
    rule: Option<Arc<[u8]>>,
    frame: Option<(u16, Task<Arc<RgbaImage>>)>,
    phase: Option<u16>,
    pub(super) path: Option<String>,
    retired: Vec<String>,
}

impl SootOverlay {
    // Keep the previous immutable lease until its replacement drawing has
    // been submitted. Dropping an in-flight worker cancels its publication.
    pub(super) fn clear(&mut self) -> bool {
        let dirty = self.path.is_some();
        let mut retired = std::mem::take(&mut self.retired);
        retired.extend(self.path.take());
        *self = Self {
            retired,
            ..Self::default()
        };
        dirty
    }

    pub(super) fn retire(&mut self, host: &mut dyn HostServices, client: ClientId) -> Result<()> {
        for path in self.retired.drain(..) {
            host.release_image_resource(client, &path)?;
        }
        Ok(())
    }

    /// A phase advances together with its corresponding sprite positions.
    pub(super) fn prepare(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        pool: &TaskPool,
        [phase, next]: [u16; 2],
    ) -> Result<bool> {
        if self.source.is_none() {
            if self.source_job.is_none() {
                self.source_job = Some(host.image_metadata(client)?.begin_process(
                    ImageInput::Asset {
                        path: ART.into(),
                        size: CANVAS,
                        fingerprint: None,
                    },
                    Arc::from(&b"[]"[..]),
                )?);
            }
            match self.source_job.as_mut().unwrap().poll()? {
                ImageProcessState::Pending => {}
                ImageProcessState::Failed(reason) => anyhow::bail!("SOOT2 decode: {reason}"),
                ImageProcessState::Ready(image) => {
                    ensure!(
                        image.client() == client && image.size() == CANVAS,
                        "invalid SOOT2 canvas"
                    );
                    self.source = Some(image.rgba());
                    self.source_job = None;
                }
            }
        }
        if self.rule.is_none() {
            if self.rule_job.is_none() {
                let storage = host.storage(client)?;
                self.rule_job = Some(pool.spawn(move |cancel| {
                    cancel.check()?;
                    let size = u64::from(CANVAS[0]) * u64::from(CANVAS[1]);
                    let bytes = crate::profile::read(storage.as_ref(), "silky/data/61.BIN", size)?;
                    ensure!(bytes.len() as u64 == size, "invalid SOOT2 rule extent");
                    Ok(Arc::from(bytes))
                })?);
            }
            if let Some(rule) = self.rule_job.as_mut().unwrap().try_take()? {
                self.rule = Some(rule);
                self.rule_job = None;
            }
        }
        let (Some(source), Some(rule)) = (&self.source, &self.rule) else {
            return Ok(false);
        };
        if self.phase == Some(phase) {
            return Ok(true);
        }
        let render = |phase| {
            let (source, rule) = (source.clone(), rule.clone());
            pool.spawn(move |cancel| {
                cancel.check()?;
                let rgba = crysirror_vfx::rule_reveal::reveal_alpha(&source, &rule, phase)?;
                Ok(Arc::new(RgbaImage::new(client, CANVAS, rgba.into())?))
            })
        };
        if self.frame.as_ref().is_none_or(|(key, _)| *key != phase) {
            self.frame = Some((phase, render(phase)?));
        }
        let Some(image) = self.frame.as_mut().unwrap().1.try_take()? else {
            return Ok(false);
        };
        let published = host.publish_image_resource(client, 0x534b0002, image)?;
        self.retired
            .extend(self.path.replace(published.path.relative().to_owned()));
        self.phase = Some(phase);
        // Compute the next phase while the current scene is being presented.
        self.frame = if next == phase {
            None
        } else {
            Some((next, render(next)?))
        };
        Ok(true)
    }
}
