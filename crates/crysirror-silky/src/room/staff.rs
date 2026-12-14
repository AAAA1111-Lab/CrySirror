//! Staff presentation (29/990). Its native clock is elapsed milliseconds,
//! independent of the configurable 60 Hz effects and the VSD movie clock.
use super::{MusicCommand, Room, Wait};
use anyhow::{Result, ensure};

const REVEAL_START: u32 = 1033;
const REVEAL_END: u32 = 3033;
const HIDE_START: u32 = 8033;
const ROLL_START: u32 = 13033;
pub(crate) const END_MS: u32 = 107000;
pub(crate) const LOGO: &str = "silky/layer/STAFF00.AKB";

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub(crate) enum StaffFrame {
    Logo { cover: [u8; 4] },
    Roll { asset: &'static str, y: i32 },
}

#[derive(Debug, Copy, Clone)]
pub(crate) struct Staff {
    alternate: bool,
    elapsed: u32,
    result: Option<i32>,
}

impl Staff {
    pub(crate) fn frame(self) -> StaffFrame {
        // 0x490b30 moves the 1280-wide staff strip over the black display.
        // The native scratch surface has extra padding below the AKB.
        if self.elapsed >= ROLL_START {
            let distance = 3040 * (self.elapsed - ROLL_START) / (END_MS - ROLL_START);
            return StaffFrame::Roll {
                asset: if self.alternate {
                    "silky/layer/STAFF01A.AKB"
                } else {
                    "silky/layer/STAFF01B.AKB"
                },
                y: 680 - distance as i32,
            };
        }
        let alpha = if self.elapsed < REVEAL_START {
            255
        } else if self.elapsed < REVEAL_END {
            255 - 255 * (self.elapsed - REVEAL_START) / (REVEAL_END - REVEAL_START)
        } else if self.elapsed < HIDE_START {
            0
        } else {
            255 * (self.elapsed - HIDE_START) / (ROLL_START - HIDE_START)
        };
        let rgb = if self.alternate { 255 } else { 0 };
        StaffFrame::Logo {
            cover: [rgb, rgb, rgb, alpha as u8],
        }
    }

    pub(super) fn result(self) -> Option<i32> {
        self.result
    }
}

impl Room {
    pub(super) fn start_staff(&mut self, alternate: bool) {
        let track = if alternate { 24 } else { 22 };
        self.scene.music = Some(track);
        self.music_commands.push(MusicCommand::Play(track));
        self.staff = Some(Staff {
            alternate,
            elapsed: 0,
            result: None,
        });
        self.wait = Wait::Staff;
    }

    pub(crate) fn advance_staff(
        &mut self,
        elapsed: u64,
        cancel: bool,
    ) -> Result<(bool, Option<i32>)> {
        ensure!(
            self.wait == Wait::Staff,
            "staff clock outside the presentation"
        );
        let staff = self
            .staff
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("missing staff presentation"))?;
        ensure!(staff.result.is_none(), "staff presentation already joined");
        let previous = staff.frame();
        staff.elapsed = staff.elapsed.max(elapsed.min(u64::from(END_MS)) as u32);
        if staff.elapsed == END_MS {
            staff.result = Some(0);
        } else if cancel && self.vm.vars.global_int(55)? & 0x800 != 0 {
            // 0x4909fd reads bit 11 of global value 55 before invoking the
            // cancel handler. The script decides whether to show another card.
            staff.result = Some(1);
        }
        Ok((staff.frame() != previous, staff.result))
    }

    // Both interrupted credits and a mode-2 flash can be followed by
    // a prepared surface 6 replacement (12/3 at 0x484ad0). Keep surface 0
    // intact until the script-timed fade has joined and copied its source.
    pub(super) fn replacement_fade(&mut self, duration: i32, after_flash: bool) -> bool {
        let interrupted = self.movie_interrupted || self.staff.and_then(Staff::result) == Some(1);
        if (after_flash || interrupted)
            && duration > 0
            && self.cover.is_none()
            && self.staged_background.is_some()
            && self.staged_background == self.pending_background
        {
            self.wait = Wait::PresentationFade {
                step: 0,
                steps: if after_flash {
                    self.effective_display_steps(duration as u32)
                } else {
                    duration as u32
                },
            };
            return true;
        }
        false
    }

    pub(crate) fn presentation_fade(&self) -> Option<(&str, u8)> {
        let Wait::PresentationFade { step, steps } = self.wait else {
            return None;
        };
        let opacity = (255 * u64::from(step) / u64::from(steps)) as u8;
        Some((self.staged_background.as_deref()?, opacity))
    }
}
