//! Service 29/1002 uses independent 60 Hz sprite queues. In particular the
//! paired reveal changes surface 0 *between* two waits, not when 12/0 loads
//! surface 2. The room remains non-checkpointable across the whole syscall.
use super::{Room, RuleMask, Wait};
use crate::motion::EffectClock;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum FlashKind {
    Expanding,        // 2, mode 2
    OffsetPulse,      // 2, mode 3
    PairedRules,      // 4, mode 0
    SplitPulse,       // 4, mode 2
    LeadPulse,        // 5, before the two concurrent reveals
    PairedAfterPulse, // 5, after 2 mode 3 returns
    DelayedRise,      // 6
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct DisplayFlash {
    kind: FlashKind,
    step: u32,
    speed: u8,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Sample {
    Expanding {
        scale: f32,
        opacity: u8,
    },
    Pulse {
        slot: usize,
        y: u32,
        threshold: u32,
        subtract: bool,
    },
    PairedRules {
        thresholds: [u32; 2],
    },
    Fade {
        asset: &'static str,
        opacity: u8,
    },
    Rise {
        first: u8,
        threshold: u32,
        surface: u8,
    },
    Clear,
}

pub(crate) const RISE: [&str; 2] = ["silky/layer/HG011400_01.AKB", "silky/layer/HG011400_02.AKB"];
const PAIR: [(u16, &str); 2] = [
    (305, "silky/layer/EFF02.AKB"),
    (35, "silky/layer/HG011100_02.AKB"),
];
const SECOND_PAIR: [(u16, &str); 2] = [
    (311, "silky/layer/EFF08.AKB"),
    (34, "silky/layer/EFF09.AKB"),
];

fn adjusted_duration(steps: u32, speed: u8) -> u32 {
    match speed {
        1 => steps / 2,
        2 => 1,
        _ => steps,
    }
    .max(1)
}

// 0x4ccf9c and 0x4cd7d2. The native per-pixel renderer visits only a
// rolling band of rule values. Once below its lower edge a byte retains
// its last opacity until the sprite completes. In the 4/6-step pair only
// three updates differ from the linear red-channel threshold. Pack their
// inverse coverage into the spare channels once, on the resource worker.
// No new textures, animation-frame uploads or pixel processing in draw.
pub(super) fn pair_mask_table() -> [[u8; 4]; 256] {
    fn retained(byte: u32, duration: u32, tick: u32) -> u8 {
        let stride = 512 / (duration - 1);
        let mut lower = 0;
        let mut opacity = 0;
        for step in 1..=tick {
            let upper = 512 * step / (duration - 1);
            while lower + 256 + stride < upper {
                lower += stride;
            }
            if (lower..upper).contains(&byte) {
                opacity = (upper - byte).min(255);
            }
        }
        255 - opacity as u8
    }
    std::array::from_fn(|byte| {
        let b = byte as u32;
        [
            byte as u8,
            retained(b, 4, 3),
            retained(b, 6, 4),
            retained(b, 6, 5),
        ]
    })
}

impl DisplayFlash {
    fn delayed(self, delay: u32) -> u32 {
        // Nonzero delays consume the first queued update on activation.
        let delay = self.delay(delay);
        let local = self.step.saturating_sub(delay);
        local + u32::from(delay > 0 && local > 0)
    }

    pub(crate) fn rule_channel(self, slot: usize, threshold: u32) -> (&'static str, u32) {
        use FlashKind::*;
        let (duration, local) = match self.kind {
            PairedRules | PairedAfterPulse => (self.duration([4, 6][slot]), self.step),
            SplitPulse if slot == 0 => (self.duration(4), self.step),
            SplitPulse => (self.duration(6), self.step.saturating_sub(self.duration(4))),
            OffsetPulse | LeadPulse => (self.duration(6), self.step),
            DelayedRise => (self.duration(12), self.delayed(160)),
            Expanding => return ("red", threshold),
        };
        match (duration, local) {
            (4, 3) => ("green", 255),
            (6, 4) => ("blue", 255),
            (6, 5) => ("alpha", 255),
            _ => ("red", threshold),
        }
    }

    /// Surface 2 has been committed in VM state, but that update presents
    /// the fully revealed pair on the previous canvas. The first fade tick
    /// uses the replacement. No extra tick is inserted at the boundary.
    pub(crate) fn full_pair(self) -> Option<[&'static str; 2]> {
        (matches!(
            self.kind,
            FlashKind::PairedRules | FlashKind::PairedAfterPulse
        ) && self.step == self.duration(6))
        .then(|| self.pair().map(|(_, asset)| asset))
    }

    fn duration(self, steps: u32) -> u32 {
        adjusted_duration(steps, self.speed)
    }

    fn delay(self, steps: u32) -> u32 {
        if self.speed == 2 {
            0
        } else {
            self.duration(steps)
        }
    }

    fn total(self) -> u32 {
        use FlashKind::*;
        match self.kind {
            Expanding => self.delay(2) + self.duration(8),
            OffsetPulse | LeadPulse => self.duration(6) + self.delay(6) + self.duration(24),
            SplitPulse => self.duration(4) + self.duration(6),
            PairedRules | PairedAfterPulse => self.duration(6) + self.duration(64),
            DelayedRise => self.delay(184) + self.duration(128),
        }
    }

    pub(crate) fn finished(self) -> bool {
        self.kind != FlashKind::LeadPulse && self.step == self.total()
    }

    pub(super) fn stages_replacement(self) -> bool {
        matches!(self.kind, FlashKind::Expanding | FlashKind::SplitPulse)
    }

    pub(super) fn arguments(self) -> usize {
        use FlashKind::*;
        match self.kind {
            LeadPulse | PairedAfterPulse | DelayedRise => 2,
            _ => 3,
        }
    }

    fn pair(self) -> [(u16, &'static str); 2] {
        if self.kind == FlashKind::PairedRules {
            PAIR
        } else {
            SECOND_PAIR
        }
    }

    pub(super) fn rule(self, slot: usize) -> Option<(RuleMask, &'static str)> {
        use FlashKind::*;
        let (index, texture) = match self.kind {
            OffsetPulse | LeadPulse if slot == 0 => (19, "silky/layer/EFF05.AKB"),
            SplitPulse => (SECOND_PAIR.get(slot)?.0, SECOND_PAIR[0].1),
            PairedRules | PairedAfterPulse if self.step < self.duration(6) => {
                *self.pair().get(slot)?
            }
            DelayedRise if slot == 0 && !self.finished() => (45, RISE[1]),
            _ => return None,
        };
        Some((RuleMask::full(index), texture))
    }

    pub(crate) fn sample(self) -> Sample {
        use FlashKind::*;
        let alpha = |step: u32, duration: u32| (255 * step.min(duration) / duration) as u8;
        let threshold = |step: u32, steps| {
            let last = self.duration(steps) - 1;
            if last == 0 {
                512
            } else {
                512 * step.min(last) / last
            }
        };
        match self.kind {
            Expanding => {
                let step = self.step.saturating_sub(self.delay(2));
                let duration = self.duration(8);
                Sample::Expanding {
                    scale: 1.0 + 3.0 * step as f32 / duration as f32,
                    opacity: 255 - alpha(step, duration),
                }
            }
            OffsetPulse | LeadPulse | SplitPulse => {
                let split = self.kind == SplitPulse;
                let (enter, hold, exit) = if split {
                    (4, 0, 6)
                } else {
                    (6, self.delay(6), 24)
                };
                let start = self.duration(enter) + hold;
                let subtract = self.step >= start;
                Sample::Pulse {
                    slot: usize::from(split && subtract),
                    y: if split { 0 } else { 60 },
                    threshold: if subtract {
                        threshold(self.step - start, exit)
                    } else {
                        threshold(self.step, enter)
                    },
                    subtract,
                }
            }
            PairedRules | PairedAfterPulse if self.step < self.duration(6) => Sample::PairedRules {
                thresholds: [4, 6].map(|steps| threshold(self.step, steps)),
            },
            PairedRules | PairedAfterPulse => Sample::Fade {
                asset: self.pair()[1].1,
                opacity: 255 - alpha(self.step - self.duration(6), self.duration(64)),
            },
            DelayedRise if self.finished() => Sample::Clear,
            DelayedRise => Sample::Rise {
                first: alpha(self.step, self.duration(128)),
                threshold: threshold(self.delayed(160), 12),
                surface: alpha(self.delayed(184), self.duration(128)),
            },
        }
    }
}

impl Room {
    // 0x4ce440 reads bit 14 at the start of each speed-sensitive task.
    // It can protect a sequence from display acceleration mid-scenario.
    pub(crate) fn effective_display_steps(&self, steps: u32) -> u32 {
        let speed = if self
            .vm
            .vars
            .global_int(55)
            .is_ok_and(|flags| flags & 0x4000 == 0)
        {
            self.display_speed
        } else {
            0
        };
        adjusted_duration(steps, speed)
    }

    pub(crate) fn effect_page(&self) -> Option<&crate::story::Page> {
        if self.effect_caption {
            self.last_page.as_ref()
        } else {
            None
        }
    }

    pub(super) fn begin_flash(&mut self, kind: FlashKind) -> Result<()> {
        use FlashKind::*;
        if matches!(kind, PairedRules | LeadPulse | DelayedRise) {
            ensure!(
                self.pending_background.is_some() && self.preloaded_background.is_none(),
                "flash requires a loaded surface 2"
            );
            if kind == DelayedRise {
                self.staged_background = self.pending_background.clone();
            }
        }
        self.wait = Wait::DisplayFlash(DisplayFlash {
            kind,
            step: 0,
            speed: 0,
        });
        Ok(())
    }

    pub(crate) fn flash_surface(&self) -> Result<&str> {
        self.staged_background
            .as_deref()
            .context("missing flash surface 6")
    }

    pub(crate) fn advance_flash(
        &mut self,
        clock: &mut EffectClock,
        now: u64,
        speed: u8,
        skip: bool,
    ) -> Result<bool> {
        use FlashKind::*;
        let Wait::DisplayFlash(mut flash) = self.wait else {
            bail!("no active display flash");
        };
        let previous = flash;
        if flash.step == 0 {
            flash.speed = if self.vm.vars.global_int(55)? & 0x4000 == 0 {
                speed
            } else {
                0
            };
        }
        flash.step = clock.advance(now, flash.step, flash.total(), skip);
        if flash.kind == LeadPulse && flash.step == flash.total() {
            // 0x49577f calls 2 mode 3 before dispatching the pair. Start a new
            // clock once the two new masks have replaced the leading mask.
            flash.kind = PairedAfterPulse;
            flash.step = if skip { flash.total() } else { 0 };
        }
        let commit = match flash.kind {
            PairedRules | PairedAfterPulse => {
                (previous.kind == LeadPulse || previous.step < flash.duration(6))
                    && flash.step >= flash.duration(6)
            }
            DelayedRise => flash.finished() && !previous.finished(),
            _ => false,
        };
        if commit {
            let replacement = self
                .pending_background
                .take()
                .context("missing surface 2 for flash")?;
            let old = std::mem::replace(&mut self.scene.background, replacement);
            self.staged_background = flash.full_pair().is_some().then_some(old);
            self.revealed_strips.clear();
        } else if previous.full_pair().is_some() && previous.step != flash.step {
            self.staged_background = None;
        }
        self.wait = Wait::DisplayFlash(flash);
        Ok(previous != flash)
    }
}
