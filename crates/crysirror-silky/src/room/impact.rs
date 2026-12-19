//! Group 993 captures surface 2 once. Its overlay moves independently of text.
//! Style 8 uses a random first image, then advances in archive number order.
use super::soot::draw;
use anyhow::{Result, ensure};
use crysirror_core::random::Mt19937;
use crysirror_core::service::{
    HostServices, SessionSeedQuery, SessionSeedSource, SessionSeedState,
};
use crysirror_core::state::ClientId;
use serde::{Deserialize, Serialize};

#[derive(Default)]
struct Clock {
    origin: Option<u64>,
    tick: u64,
}

impl Clock {
    fn update(&mut self, now: u64) -> bool {
        let first = self.origin.is_none();
        let elapsed = now.saturating_sub(*self.origin.get_or_insert(now));
        let next = elapsed.saturating_mul(60) / 1000;
        let changed = first || next > self.tick;
        self.tick = self.tick.max(next);
        changed
    }

    fn deadline(&self) -> Option<u64> {
        Some(
            self.origin?
                .saturating_add((self.tick + 1).saturating_mul(1000).div_ceil(60)),
        )
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Shake {
    pub(crate) background: Option<String>,
    pub(crate) active: bool,
    #[serde(skip)]
    clock: Clock,
}

impl Shake {
    pub(crate) fn update(&mut self, now: u64) -> bool {
        self.active && self.clock.update(now)
    }

    pub(crate) fn deadline(&self) -> Option<u64> {
        self.clock.deadline()
    }

    pub(crate) fn sample(&self) -> Option<(&str, i32)> {
        if !self.active {
            return None;
        }
        let offset = [4, -4, 0, 0, 0, 0, 0, 0][self.clock.tick as usize % 8];
        Some((self.background.as_deref()?, offset))
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Burst {
    #[serde(skip)]
    clock: Clock,
    #[serde(skip)]
    request: Option<Box<dyn SessionSeedQuery>>,
    #[serde(skip)]
    first: u8,
}

impl Burst {
    pub(crate) fn deadline(&self) -> Option<u64> {
        self.clock.deadline()
    }

    fn seed(&mut self, seed: u32) {
        let mut stream = Mt19937::new(seed);
        // 0x460d10 overwrites the same slot on each of three draws.
        for _ in 0..3 {
            self.first = (draw(&mut stream) % 8) as u8;
        }
    }

    pub(crate) fn update(
        &mut self,
        host: &mut dyn HostServices,
        client: ClientId,
        now: u64,
    ) -> Result<bool> {
        if self.clock.origin.is_none() {
            if self.request.is_none() {
                self.request =
                    Some(host.begin_session_seed(client, SessionSeedSource::Os { words: 1 })?);
            }
            match self.request.as_mut().unwrap().poll()? {
                SessionSeedState::Pending => return Ok(false),
                SessionSeedState::Ready(material) => {
                    ensure!(
                        material.client == client && material.words.len() == 1,
                        "invalid burst seed"
                    );
                    self.request = None;
                    self.seed(material.words[0]);
                }
                SessionSeedState::Failed(reason) => anyhow::bail!("burst seed: {reason}"),
                SessionSeedState::Cancelled => anyhow::bail!("burst seed cancelled"),
            }
        }
        Ok(self.clock.update(now))
    }

    pub(crate) fn sample(&self) -> Option<(u8, [f32; 4])> {
        self.clock.origin?;
        let phase = self.clock.tick % 12;
        if phase >= 6 {
            return None;
        }
        let index = (self.first + (self.clock.tick / 12 % 8) as u8) % 8;
        let margin = 0.5 - 0.5 / (1.0 + phase as f32 / 6.0);
        Some((index, [margin, margin, 1.0 - margin, 1.0 - margin]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shake_offsets_are_vertical_and_restart_after_eight_ticks() {
        let mut shake = Shake {
            active: true,
            background: Some("surface".into()),
            ..Default::default()
        };
        for (now, offset) in [(0, 4), (16, 4), (17, -4), (34, 0), (133, 0), (134, 4)] {
            shake.update(now);
            assert_eq!(shake.sample(), Some(("surface", offset)));
        }
    }

    #[test]
    fn bursts_cycle_in_order_across_skipped_host_frames() {
        let mut burst = Burst::default();
        burst.seed(99);
        assert!(burst.sample().is_none());
        burst.clock.update(100);
        let first = burst.sample().unwrap();
        assert_eq!(first.1, [0., 0., 1., 1.]);
        burst.clock.update(150);
        assert!(burst.sample().unwrap().1[0] > 0.0);
        burst.clock.update(200);
        assert!(burst.sample().is_none());
        burst.clock.update(300);
        assert_eq!(burst.sample().unwrap().0, (first.0 + 1) % 8);
        burst.clock.update(1700);
        assert_eq!(burst.sample(), Some(first));
    }
}
