//! Service 29/1001 style 7. A transformed copy of surface 2 remains
//! stationary while the second sprite repeats a ten-update rotation task.
use anyhow::Result;
use crysirror_puppet::PuppetFrame;
use crysirror_vfx::{
    screen::ScreenSpriteOptions,
    sprite_reveal::{self, RevealSprite},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(crate) struct Spin {
    pub(crate) source: String,
    // A stable save binds the source and recreates the two native tasks.
    #[serde(skip)]
    origin: Option<u64>,
    #[serde(skip)]
    tick: u64,
}

impl Spin {
    pub(super) fn start(source: &str) -> Self {
        Self {
            source: source.to_owned(),
            origin: None,
            tick: 0,
        }
    }

    pub(crate) fn deadline(&self) -> u64 {
        self.origin.map_or(0, |start| {
            start.saturating_add(
                self.tick
                    .saturating_add(1)
                    .saturating_mul(1000)
                    .div_ceil(60),
            )
        })
    }

    pub(crate) fn advance(&mut self, now: u64) -> bool {
        let start = *self.origin.get_or_insert(now);
        let next = now.saturating_sub(start).saturating_mul(60) / 1000;
        if next <= self.tick {
            return false;
        }
        self.tick = next;
        true
    }

    pub(crate) fn angle(&self) -> u32 {
        // 0x4ce02a joins at step 10. The repeat marker immediately requeues
        // the first step in that same update (0x4ce2b5, 0x4ce047). Rendering
        // truncates the interpolated degrees before conversion to radians.
        if self.tick == 0 {
            return 0;
        }
        let step = 1 + ((self.tick - 1) % 9) as u32;
        324 * step / 10
    }

    pub(crate) fn frame(&self) -> Result<PuppetFrame> {
        let quad = |asset: &str, anchor, position, degrees: f32| {
            let options = ScreenSpriteOptions {
                canvas: [1280, 720],
                anchor,
            };
            let sprite = RevealSprite {
                position,
                scale: [2.; 2],
                radians: degrees.to_radians(),
                start_tick: 0,
                fade_ticks: 0,
            };
            sprite_reveal::pack(asset, options.canvas, &options, &[sprite], 0)
        };
        // 0x460ae4 scales about (910,218), then rotates about (640,360),
        // then translates by (-180,240). For 2x scale the shared quad's
        // anchor is the midpoint of the two centers in source coordinates.
        let mut frame = quad(
            &self.source,
            [775. / 1280., 289. / 720.],
            [460., 600.],
            -35.,
        )?;
        frame.parts[0].id = "surface-copy".into();
        let overlay = quad(
            "silky/layer/EFF04.AKB",
            [0.5; 2],
            [640., 360.],
            self.angle() as f32,
        )?;
        for mut part in overlay.parts {
            part.id = "rotation".into();
            part.texture = frame.textures.len() as u32;
            frame.parts.push(part);
        }
        frame.textures.extend(overlay.textures);
        frame.validate()?;
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spin_requeues_on_the_terminal_update_at_sixty_hz() {
        let mut spin = Spin::start("scene");
        let cycle = [0, 32, 64, 97, 129, 162, 194, 226, 259, 291, 32, 64];
        for (tick, angle) in cycle.into_iter().enumerate() {
            let now = 723 + (tick as u64 * 1000).div_ceil(60);
            assert_eq!(spin.advance(now), tick > 0);
            assert_eq!(spin.angle(), angle);
            assert!(!spin.advance(now));
            assert!(now < spin.deadline());
        }
        spin.advance(723 + 150_000);
        assert_eq!(spin.angle(), 291);
    }

    #[test]
    fn spin_copy_uses_separate_scale_and_rotation_origins() -> Result<()> {
        let mut spin = Spin::start("scene");
        let frame = spin.frame()?;
        assert_eq!(frame.textures.len(), 2);
        assert!(frame.stored_rgb);
        assert_eq!(frame.parts[1].blend, crysirror_puppet::PartBlend::Normal);
        assert_eq!(frame.parts[1].texture, 1);
        assert_eq!(frame.parts[1].positions[0], [-640., -360.]);
        let (sin, cos) = (-35_f32).to_radians().sin_cos();
        for (position, uv) in frame.parts[0].positions.iter().zip(&frame.parts[0].uvs) {
            let x = (uv[0] * 1280. - 910.) * 2. + 910. - 640.;
            let y = (uv[1] * 720. - 218.) * 2. + 218. - 360.;
            assert!((position[0] - (640. + cos * x - sin * y - 180.)).abs() < 0.001);
            assert!((position[1] - (360. + sin * x + cos * y + 240.)).abs() < 0.001);
        }
        spin.advance(0);
        spin.advance(100);
        let later = spin.frame()?;
        assert_eq!(frame.parts[0], later.parts[0]);
        assert_ne!(frame.parts[1].positions, later.parts[1].positions);
        Ok(())
    }
}
