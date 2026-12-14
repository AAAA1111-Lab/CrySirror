// SPDX-License-Identifier: MPL-2.0
//! The two anonymous camera requests used by BCAS20097 at the boxcar.
//! They can share a clip, not a phase, gain or identity. This is not the
//! named camera-animation-enable path or a procedural screen displacement.
use super::*;
use crate::ss::object_natives::GRENADE_SHAKE_CLIP as IMPACT_CLIP;
use glam::{Quat, Vec3};

#[derive(Clone, Copy)]
pub(super) struct Event {
    pub(super) group: Option<u32>,
    near: (f32, f32),
    far: (f32, f32),
}

impl Event {
    // 14A348 -> EE608 -> 1581BC. A settings symbol is NOT the group.
    // EE098 uses +56 separately from the camera descriptor at +104.
    pub(super) fn catalog(bytes: &[u8]) -> Result<HashMap<u32, Self>> {
        let mut dc = crate::dc::Dc::default();
        dc.load(sid("explosions"), bytes)?;
        let m = &dc.mem;
        let mut events = HashMap::new();
        for (&id, &row) in &dc.symbols {
            if m.type_of(row)? != 0x4768_03d5 {
                continue;
            }
            let ptr = m.u32(row + 104)?;
            if ptr == 0 || m.type_of(ptr)? != 0x6b0d_ccf7 || m.u32(ptr)? != IMPACT_CLIP {
                continue;
            }
            let screen = m.u32(row + 56)?;
            let group = if screen != 0 {
                let name = m.cstr(screen)?;
                (!name.is_empty()).then(|| sid(&name))
            } else {
                None
            };
            let near = (m.f32(ptr + 16)?, m.f32(ptr + 12)?);
            let far = (m.f32(ptr + 8)?, m.f32(ptr + 4)?);
            ensure!(
                [near.0, near.1, far.0, far.1]
                    .into_iter()
                    .all(f32::is_finite)
                    && near.0 < far.0,
                "invalid camera distance curve {id:08x}"
            );
            events.insert(id, Self { group, near, far });
        }
        Ok(events)
    }

    // 366880: endpoint gains are separate from the endpoint distances.
    pub(super) fn gain(self, distance: f32) -> f32 {
        let t = ((distance - self.near.0) / (self.far.0 - self.near.0)).clamp(0., 1.);
        self.near.1 * (1. - t) + self.far.1 * t
    }
}

pub(super) struct Pulse {
    target: f32,
    value: f32,
    velocity: f32,
    last: f64,
}

impl Pulse {
    fn new(target: f32, now: f64) -> Self {
        Self {
            target,
            value: 0.,
            velocity: 0.,
            last: now,
        }
    }

    // D6C0B8 +0 (3657D0) smooths +48 toward +52, while +4 (365ACC)
    // uses +52 directly. The second scale component suppresses the lens
    // change, and does not attenuate the translation. No clip wraps here.
    pub(super) fn sample(
        &mut self,
        now: f64,
        clip: &CameraClip,
        frame: f32,
        envelope: f32,
        vfov: f32,
    ) -> (Vec3, Quat, f32) {
        let dt = (now - self.last).max(0.) as f32;
        if dt > 0. {
            self.value =
                crate::camera_rail::damp(&mut self.velocity, self.value, self.target, dt, 20.);
            self.last = now;
        }
        let i = (frame.floor() as usize).min(clip.samples.len() - 1);
        let j = (i + 1).min(clip.samples.len() - 1);
        let f = frame.fract();
        let (la, qa, pa) = clip.samples[i];
        let (lb, qb, pb) = clip.samples[j];
        let (_, base, origin) = clip.samples[0];
        // 364A34/364BC8 read channel 306C3455 at phase and zero,
        // 364B2C/364CB0 negate translation before 1D928.
        let weight = self.value * envelope;
        let translation = base.inverse() * (origin - pa.lerp(pb, f)) * weight;
        let rotation = Quat::IDENTITY
            .slerp(base.inverse() * qa.slerp(qb, f), weight)
            .normalize();
        let lens = la.zip(lb).map(|(a, b)| a + (b - a) * f);
        let vfov = if let Some(mm) = lens.filter(|mm| *mm > 0.) {
            let sy = clip.lens_mask[i] + (clip.lens_mask[j] - clip.lens_mask[i]) * f;
            let aspect = SCREEN[0] as f32 / SCREEN[1] as f32;
            let horizontal = (2. * ((vfov.to_radians() * 0.5).tan() * aspect).atan()).to_degrees();
            let delta = (2. * ((18. / mm).atan() - (18.0f32 / 35.).atan())).to_degrees();
            let angle = horizontal + delta * self.target * (1. - sy.clamp(0., 1.));
            if angle > 0. && angle < 180. {
                crate::camera_settings::vertical_fov(angle, aspect)
            } else {
                vfov
            }
        } else {
            vfov
        };
        (translation, rotation, vfov)
    }
}

impl Stage {
    // s0=0 in 366880 and 3669C8: 366730 only looks up an existing
    // entry if name != 0. The same-frame scripted request must stack.
    pub(super) fn camera_impact(&mut self, amount: f32) {
        if !amount.is_finite() || self.camera_animations.len() >= 10 {
            return;
        }
        self.camera_animations.push(CameraAnimation {
            name: 0,
            clip: IMPACT_CLIP,
            start: self.now,
            refreshed: self.now,
            blend_in: 0,
            blend_out: 0,
            hold: Some(3000),
            stop: None,
            impact: Some(Pulse::new(amount, self.now)),
        });
        if trace() {
            eprintln!(
                "nd-impact birth t={:.3} target={amount:.7} entries={}",
                self.now,
                self.camera_animations.len()
            );
        }
    }
}

pub(super) fn trace() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("ND_TRACE_CAMERA_IMPACT").is_some())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_impacts_do_not_deduplicate_and_respect_native_capacity() {
        let mut stage = Stage::default();
        for _ in 0..12 {
            stage.camera_impact(3.);
        }
        assert_eq!(stage.camera_animations.len(), 10);
        assert!(
            stage
                .camera_animations
                .iter()
                .all(|a| a.name == 0 && a.impact.is_some())
        );
    }
}
