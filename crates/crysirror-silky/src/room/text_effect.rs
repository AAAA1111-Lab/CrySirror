//! Group 1002/1 uses one independent placement stream for its whole life.
use anyhow::{Result, ensure};
use crysirror_core::random::Mt19937;
use crysirror_core::service::{
    HostServices, SessionSeedQuery, SessionSeedSource, SessionSeedState,
};
use crysirror_core::state::ClientId;
use crysirror_puppet::PuppetFrame;
use crysirror_vfx::{
    screen::ScreenSpriteOptions,
    sprite_reveal::{self, RevealSprite},
};

const TICKS: u32 = 255;
const SIZE: [u32; 2] = [444, 41];
pub(crate) const WORDS: &str = "silky/layer/ST00.AKB";

#[derive(Default)]
pub(crate) struct TextEffect {
    seed_request: Option<Box<dyn SessionSeedQuery>>,
    seed: Option<u32>,
    origin: Option<u64>,
    pub(crate) tick: u32,
    sprites: Vec<RevealSprite>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_observed_placement_decisions_and_fade_steps() {
        // These residues and scale choices identify three original draws. Each
        // scale value represents its entire threshold class.
        let mut draws = [2, 494, 290, 10, 50, 152, 169, 23, 50, 204, 350, 25, 51].into_iter();
        let sprites: Vec<_> = placements(|| draws.next().unwrap()).take(3).collect();
        assert!(draws.next().is_none());
        for (s, (position, degrees, scale, tick, opacity)) in sprites.iter().zip([
            ([146., 70.], -12., 1., 6, 47),
            ([1128., 191.], 1., 1., 39, 111),
            ([436., 370.], 3., 1.2, 53, 127),
        ]) {
            assert_eq!(s.position, position);
            assert_eq!(s.scale, [scale; 2]);
            assert!((s.radians.to_degrees() - degrees).abs() < 1e-5);
            assert_eq!(s.opacity(tick), opacity);
        }
    }

    #[test]
    fn seeded_cards_use_one_stream_and_keep_completed_layers_until_release() -> Result<()> {
        let mut effect = TextEffect::default();
        effect.start(42, 10);
        let placements = [
            (448., 179., -4., 1.),
            (940., 235., -9., 1.2),
            (482., 407., -10., 1.2),
            (596., 74., -15., 1.),
        ];
        for (sprite, (x, y, degrees, scale)) in effect.sprites.iter().zip(placements) {
            assert_eq!((sprite.position, sprite.scale), ([x, y], [scale; 2]));
            assert!((sprite.radians.to_degrees() - degrees).abs() < 1e-5);
        }
        assert_eq!(effect.sprites.len(), 255);
        assert_eq!(effect.sprites[2].start_tick, 48);
        assert!(effect.frame()?.parts.is_empty());
        effect.advance(610);
        assert_eq!(effect.tick, 36);
        assert_eq!(effect.frame()?.parts[0].positions.len(), 8);
        assert_eq!(effect.black_alpha(), 0);
        assert!(!effect.advance(610));
        effect.advance(3210);
        assert_eq!(effect.black_alpha(), 127);
        effect.advance(9000);
        assert!(effect.finished());
        Ok(())
    }
}

fn placements(mut draw: impl FnMut() -> u32) -> impl Iterator<Item = RevealSprite> {
    let phase = draw() % 5;
    let mut start_tick = 0;
    (0..TICKS).map(move |index| {
        let quadrant = (phase + index) % 5;
        let right = matches!(quadrant, 1 | 3);
        let bottom = matches!(quadrant, 1 | 4);
        let x = (if right { 1280 } else { 640 }) - draw() % 640;
        let y = (if bottom { 720 } else { 360 }) - draw() % 360;
        let degrees = (draw() % 44) as i32 - 22;
        let scale = if draw() % 100 > 50 { 1.2 } else { 1. };
        let fade_ticks = (32 / (index + 1)).max(1);
        let sprite = RevealSprite {
            position: [x as f32, y as f32],
            scale: [scale; 2],
            radians: (degrees as f32).to_radians(),
            start_tick,
            fade_ticks,
        };
        start_tick += fade_ticks;
        sprite
    })
}

impl TextEffect {
    pub(crate) fn start(&mut self, seed: u32, now: u64) {
        let mut stream = Mt19937::new(seed);
        self.sprites = placements(|| super::soot::draw(&mut stream)).collect();
        self.seed = Some(seed);
        self.origin = Some(now);
        self.tick = 0;
    }

    pub(crate) fn advance(&mut self, now: u64) -> bool {
        let Some(start) = self.origin else {
            return false;
        };
        let tick =
            (now.saturating_sub(start).saturating_mul(60) / 1000).min(u64::from(TICKS)) as u32;
        if self.tick >= tick {
            return false;
        }
        self.tick = tick;
        true
    }

    pub(crate) fn state(&self) -> serde_json::Value {
        serde_json::json!({
            "seed": self.seed, "tick": self.tick, "black_alpha": self.black_alpha(),
            "visible": self.sprites.partition_point(|sprite| sprite.start_tick < self.tick),
        })
    }

    pub(crate) fn update(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        now: u64,
    ) -> Result<bool> {
        if self.origin.is_some() {
            return Ok(self.advance(now));
        }
        if self.seed_request.is_none() {
            self.seed_request =
                Some(host.begin_session_seed(client, SessionSeedSource::Os { words: 1 })?);
        }
        match self.seed_request.as_mut().unwrap().poll()? {
            SessionSeedState::Pending => Ok(false),
            SessionSeedState::Ready(material) => {
                ensure!(
                    material.client == client && material.words.len() == 1,
                    "invalid text-effect seed"
                );
                self.seed_request = None;
                self.start(material.words[0], now);
                Ok(true)
            }
            SessionSeedState::Failed(error) => anyhow::bail!("text-effect seed: {error}"),
            SessionSeedState::Cancelled => anyhow::bail!("text-effect seed cancelled"),
        }
    }

    pub(crate) fn deadline(&self) -> Option<u64> {
        self.origin
            .map(|s| s.saturating_add((1000 * (u64::from(self.tick) + 1)).div_ceil(60)))
    }

    pub(crate) fn finished(&self) -> bool {
        self.tick == TICKS
    }

    pub(crate) fn finish(&mut self) {
        self.tick = TICKS;
    }

    pub(crate) fn black_alpha(&self) -> u8 {
        (255 * self.tick.saturating_sub(128).min(128) / 128) as u8
    }

    pub(crate) fn frame(&self) -> Result<PuppetFrame> {
        let options = ScreenSpriteOptions {
            canvas: [1280, 720],
            anchor: [0.5, 20. / 41.],
        };
        sprite_reveal::pack(WORDS, SIZE, &options, &self.sprites, self.tick)
    }
}
