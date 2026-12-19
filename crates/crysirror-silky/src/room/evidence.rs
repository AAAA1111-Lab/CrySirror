//! Group 46 selects a clue. Group 47 presents one or two cards from the same atlas.
use super::{Room, Wait};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

const FADE: u8 = 12;
const HOLD: u8 = 128;
const END: u8 = 2 * FADE + HOLD;

// ItemSelect at 0x46eb09 checks the flags at 0x541310, then a fifth immediate.
// It packs only the visible items, but 0x46e237 returns the original index + 1.
const ITEMS: [(usize, &str); 5] = [
    (224, "スケッチブック"),
    (231, "録音データ"),
    (212, "取引現場の証拠写真"),
    (213, "パープルメス"),
    (816, "注射器"),
];

impl Room {
    pub(super) fn evidence_wait(&self) -> Result<Wait> {
        let enabled = ITEMS.map(|(flag, _)| self.vm.vars.byte(flag) != 0);
        ensure!(enabled.contains(&true), "empty evidence selection");
        Ok(Wait::Evidence(enabled))
    }
}

impl Wait {
    pub(crate) fn evidence_items(&self) -> impl Iterator<Item = (usize, &'static str)> {
        let active = match self {
            Wait::Evidence(active) => *active,
            _ => [false; 5],
        };
        ITEMS
            .into_iter()
            .enumerate()
            .filter_map(move |(index, (_, name))| active[index].then_some((index, name)))
    }
}

// The original schedules the header, menu and all visible icons together.
// The two 12-step transitions are presentation state, not saved inventory.
#[derive(Default)]
pub(crate) struct EvidenceFade {
    step: u32,
    answer: Option<i32>,
}

impl EvidenceFade {
    pub(crate) fn active(&self) -> bool {
        self.step < u32::from(FADE)
    }

    pub(crate) fn exiting(&self) -> bool {
        self.answer.is_some()
    }

    pub(crate) fn dismiss(&mut self, answer: i32) {
        self.step = 0;
        self.answer = Some(answer);
    }

    pub(crate) fn advance(
        &mut self,
        clock: &mut crate::motion::EffectClock,
        now: u64,
        skip: bool,
    ) -> Option<i32> {
        self.step = clock.advance(now, self.step, u32::from(FADE), skip);
        if self.active() { None } else { self.answer }
    }

    pub(crate) fn opacity(&self) -> u8 {
        let ticks = if self.exiting() {
            u32::from(FADE) - self.step
        } else {
            self.step
        };
        (255 * ticks / u32::from(FADE)) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evidence_menu_skips_empty_slots_but_bound_ids_do_not_move() {
        for bits in 0_u8..32 {
            let enabled = std::array::from_fn(|i| bits & (1 << i) != 0);
            let wait = Wait::Evidence(enabled);
            let items: Vec<_> = wait.evidence_items().collect();
            assert_eq!(items.len() as u32, bits.count_ones());
            for (index, caption) in items {
                assert!(enabled[index]);
                assert_eq!(caption, ITEMS[index].1);
            }
        }
    }

    #[test]
    fn evidence_fades_are_timed_and_the_answer_waits_for_exit() {
        let mut fade = EvidenceFade::default();
        let mut clock = crate::motion::EffectClock::default();
        assert_eq!(fade.opacity(), 0);
        assert_eq!(fade.advance(&mut clock, 500, false), None);
        assert_eq!(fade.advance(&mut clock, 500, false), None);
        assert_eq!(fade.opacity(), 21);
        assert_eq!(fade.advance(&mut clock, 700, false), None);
        assert!(!fade.active());
        assert_eq!(fade.opacity(), 255);
        fade.dismiss(5);
        assert_eq!(fade.advance(&mut clock, 5000, false), None);
        assert_eq!(fade.advance(&mut clock, 5170, false), None);
        assert_eq!(fade.advance(&mut clock, 5200, false), Some(5));
        assert_eq!(fade.opacity(), 0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EvidenceCards {
    first: u8,
    second: Option<u8>,
    step: u8,
}

impl EvidenceCards {
    pub(super) fn new(first: u8, second: Option<u8>) -> Self {
        Self {
            first,
            second,
            step: 0,
        }
    }

    pub(crate) fn advance(&mut self, skip: bool) {
        self.step = if skip {
            END
        } else {
            self.step.saturating_add(1).min(END)
        };
    }

    pub(crate) fn finished(self) -> bool {
        self.step == END
    }

    pub(crate) fn opacity(self) -> u8 {
        let ticks = self.step.min(END.saturating_sub(self.step)).min(FADE);
        (u16::from(ticks) * 255 / u16::from(FADE)) as u8
    }

    pub(crate) fn tiles(self) -> impl Iterator<Item = (u32, [u32; 2])> {
        let left = if self.second.is_some() { 210 } else { 435 };
        std::iter::once((left, self.first))
            .chain(self.second.map(|index| (640, index)))
            .map(|(x, index)| {
                let i = u32::from(index);
                (x, [410 * (i % 3), 624 + 410 * (i / 3)])
            })
    }
}
