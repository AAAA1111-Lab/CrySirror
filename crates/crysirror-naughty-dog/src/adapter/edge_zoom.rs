//! A supported edge or free overhead rail can temporarily take the view from a live fixed controller.
//! Do not change the script's selected camera or reuse the hidden follow orbit.
use super::{Grip, SCREEN, Stage, edge_frame};
use crate::camera_rail::{Lens, Transition, damp};
use crate::camera_settings::vertical_fov;
use crate::dc::{Dc, sid};
use anyhow::{Context, Result, ensure};
use glam::{Quat, Vec3};
use serde_json::json;

#[derive(Clone, Copy, Debug)]
pub(super) struct Profile {
    pub(super) enter: f32,
    pub(super) offset: f32,
    pub(super) hfov: f32,
    pub(super) hanging: bool,
}
impl Profile {
    pub(super) fn parse(data: &[u8], hanging: bool) -> Result<Self> {
        let mut dc = Dc::default();
        dc.load(sid("camera"), data)?;
        let m = dc.module(sid("camera")).context("camera")?;
        let row = |key, kind| -> Result<u32> {
            let p = m
                .entries
                .iter()
                .find(|(k, _)| *k == key)
                .context("edge zoom setting")?
                .1;
            ensure!(
                p >= 4 && dc.mem.u32(p - 4)? == kind,
                "edge zoom setting type"
            );
            Ok(p)
        };
        // D7ECC8+30, 36C2CC, 36DE78: the controller transition
        // and the braced (8) / hanging (9) profiles are separate.
        let blend = row(0xcf42_cf2b, 0x8dd7_56ee)?;
        let mode = row(if hanging { 0x06de_4014 } else { 0x71e2_76f5 }, 0xd075_9c7b)?;
        let enter = dc.mem.f32(blend + 8)?;
        let offset = dc.mem.f32(mode + 4)?;
        let hfov = dc.mem.f32(mode + 0x4c)?;
        // Both magnifications agree in this data. Don't silently impose
        // this reduction on differently-authored variants.
        ensure!(
            enter.is_finite()
                && enter >= 0.
                && offset.is_finite()
                && (1.0..179.0).contains(&hfov)
                && dc.mem.f32(mode + 0x50)? == hfov
                && dc.mem.f32(mode)? == 0.
                && dc.mem.f32(mode + 8)? == 0.,
            "unsupported edge zoom profile"
        );
        Ok(Self {
            enter,
            offset,
            hfov,
            hanging,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Zoom {
    owner: u32,
    side: f32,
    velocity: f32,
    yaw: f32,
    pitch: f32,
}

fn lateral(inward: Vec3, shown: Vec3, primary: bool, hanging: bool) -> f32 {
    // 65F9F8..65FC34. D80018+C8 is the live animation side (65DB58),
    // not the sign of the right analog stick.
    // 65FB28 leaves f31 at 0 for an unsupported hold.
    let threshold = if hanging { 0. } else { -0.34 };
    if primary ^ (inward.dot(shown) > threshold) {
        0.63
    } else {
        -0.63
    }
}
impl Zoom {
    fn start(owner: u32, side: f32, shown: Vec3) -> Self {
        Self {
            owner,
            side,
            velocity: 0.,
            yaw: shown.x.atan2(-shown.z),
            pitch: shown.y.clamp(-1., 1.).asin(),
        }
    }
    fn offset(&self, shown: Vec3) -> Vec3 {
        // 11BCF0 produces the previous view's unit lateral axis.
        self.side * Vec3::Y.cross(shown).normalize_or_zero()
            + Vec3::Y * ((0.63 - self.side.abs()) * 0.7936508)
    }
    fn lens(&self, profile: Profile, chest: Vec3, shift: Vec3, hit: Option<f32>) -> Lens {
        // 65FD48 -> 6C5258: an obstructed braced sweep loses the
        // lateral displacement and subtracts a further 20 cm. 36C3B8,
        // 36EC28 and 36FFE8 compose the common -/+1.3m and 2m arm.
        let f = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        );
        let up = Vec3::Y;
        let x = up.cross(f).normalize();
        // 65FD70: only a supported hold suppresses the shift.
        // 65FE5C scales the original shift (not the longer cast).
        let offset = match hit {
            Some(t) if t > 0. && profile.hanging => shift * t,
            Some(t) if t > 0. => -0.2 * up,
            _ => shift,
        };
        let pos = chest + offset - (2. + profile.offset) * f;
        Lens {
            pos,
            rot: Quat::from_mat3(&glam::Mat3::from_cols(x, f.cross(x), f)).normalize(),
            hfov: profile.hfov,
        }
    }
}
impl Stage {
    fn zoom_owner(&self) -> Option<u32> {
        self.camera.filter(|id| {
            self.spawners.contains_key(id)
                && self.camera_semi.is_none()
                && self.camera_pivot.is_none()
                && self.camera_rail.is_none()
                && self.named_follow.is_none()
                && self.directed_camera.is_none()
        })
    }
    pub(super) fn apply_edge_view(
        &mut self,
        view: &mut serde_json::Value,
        action: Option<(Grip, bool, bool)>,
        root: [f32; 3],
        model_yaw: f32,
        stick: [f32; 2],
        dt: f32,
    ) -> Result<()> {
        if action.is_none() && self.edge_zoom.is_none() {
            return Ok(());
        }
        let owner = self.zoom_owner();
        if self.edge_zoom.is_some_and(|z| Some(z.owner) != owner) {
            self.edge_zoom = None;
        }
        let aspect = SCREEN[0] as f32 / SCREEN[1] as f32;
        let last = self
            .camera_view
            .and_then(|(e, f, u, v)| Lens::from_axes(e, f, u, v, aspect));
        let inputs = (|| {
            let (grip, primary, hanging) = action?;
            let profile = if hanging {
                self.hang_profile?
            } else {
                self.edge_profile?
            };
            let owner = owner?;
            // This covers a settled fixed owner on a static AP. 5418F8
            // carrier delta is not zero for moving objects.
            if grip.body.is_some() || (self.edge_zoom.is_none() && self.camera_transition.is_some())
            {
                return None;
            }
            let edge = self.ground.edge(grip.body, grip.edge)?;
            let inward = edge_frame(&edge, grip.s).z_axis.truncate();
            let pose = self.foot_pose.as_ref().filter(|p| !p.layers.is_empty())?;
            // 529B3C registers targChest as attachment 3 on spined.
            let chest =
                Vec3::from_array(root) + Quat::from_rotation_y(model_yaw) * pose.snow_joints()[5]?;
            if !chest.is_finite() {
                return None;
            }
            Some((owner, profile, last?, inward, primary, chest))
        })();
        let Some((owner, profile, from, inward, primary, chest)) = inputs else {
            if self.edge_zoom.take().is_some() {
                // 59FB4C -> mode 17 reselects the surviving director,
                // using its own blend. This is NOT script camera-disable.
                self.camera_transition =
                    last.and_then(|l| Transition::new(l, None, self.now, self.fixed_blend));
            }
            return Ok(());
        };
        let shown = from.rot * Vec3::Z;
        let side = lateral(inward, shown, primary, profile.hanging);
        let mut zoom = match self.edge_zoom {
            Some(mut z) => {
                z.side = damp(&mut z.velocity, z.side, side, dt, 6.5);
                z
            }
            None => {
                self.camera_transition = Transition::new(from, None, self.now, profile.enter);
                Zoom::start(owner, side, shown)
            }
        };
        let shift = zoom.offset(shown);
        let hit = self
            .ground
            .sphere_cast(chest, shift * 1.5, 0.2)?
            .map(|h| h.t);
        // Keep the host's existing stick sensitivity / pitch clamp. 36F9B0
        // seeds this controller from the presented forward, not p.view_yaw.
        zoom.yaw += stick[0] * (1.8 * dt);
        zoom.pitch = (zoom.pitch - stick[1] * (1.8 * dt)).clamp(-1.2, 0.6);
        let l = zoom.lens(profile, chest, shift, hit);
        view["eye"] = json!(l.pos.to_array());
        view["target"] = json!((l.pos + l.rot * Vec3::Z).to_array());
        view["up"] = json!((l.rot * Vec3::Y).to_array());
        view["fov_y_degrees"] = json!(vertical_fov(l.hfov, aspect));
        self.edge_zoom = Some(zoom);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn braced_original_mode8_world_control() {
        let row = Profile {
            enter: 0.25,
            offset: -1.75,
            hfov: 90.,
            hanging: false,
        };
        let chest = Vec3::new(4., 11., 17.);
        for (shown, inward, primary, expected) in [
            (Vec3::Z, Vec3::Z, true, Vec3::new(3.37, 11., 16.75)),
            (Vec3::Z, Vec3::Z, false, Vec3::new(4.63, 11., 16.75)),
            (-Vec3::Z, Vec3::Z, false, Vec3::new(4.63, 11., 17.25)),
        ] {
            let zoom = Zoom::start(9, lateral(inward, shown, primary, false), shown);
            let shift = zoom.offset(shown);
            assert!(zoom.lens(row, chest, shift, None).pos.distance(expected) < 1e-5);
            assert!(
                zoom.lens(row, chest, shift, Some(0.63))
                    .pos
                    .distance(chest - 0.2 * Vec3::Y - 0.25 * shown)
                    < 1e-5
            );
        }
    }

    #[test]
    fn hanging_original_mode9_world_control() {
        let row = Profile {
            enter: 0.25,
            offset: -0.53,
            hfov: 90.,
            hanging: true,
        };
        let chest = Vec3::new(4., 11., 17.);
        let side = lateral(Vec3::Z, Vec3::Z, true, true);
        let zoom = Zoom::start(9, side, Vec3::Z);
        let shift = zoom.offset(Vec3::Z);
        for (t, x) in [(None, 3.37), (Some(0.), 3.37), (Some(0.63), 3.6031)] {
            let expected = Vec3::new(x, 11., 15.53);
            assert!(zoom.lens(row, chest, shift, t).pos.distance(expected) < 1e-5);
        }
        for dot in [-0.2_f32, 0.] {
            let shown = Vec3::new((1. - dot * dot).sqrt(), 0., dot);
            assert_eq!(lateral(Vec3::Z, shown, false, true), -0.63);
            assert_eq!(lateral(Vec3::Z, shown, false, false), 0.63);
        }
    }
}
