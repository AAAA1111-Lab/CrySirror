// SPDX-License-Identifier: MPL-2.0
//! The late demo time keeper ("oasys manager"): cmdTKStart (0xc0, late
//! 0x18e360) and cmdTKCheck (0xc1, 0x18e2d0) over sub_10292360.
//!
//! TKStart records the start time, whether input may abort (field 1 bit
//! 0) and the scenario an abort leaves to (field 2, "NULL" for none).
//! TKCheck(wait, deadline, register) returns 1 at once after an abort;
//! otherwise, before the deadline, it sleeps until `wait` ms after the
//! start — interruptibly when aborting is allowed, any input then aborts —
//! and at or after the deadline a held click, Escape, Enter or Space aborts.
//! An abort with a scenario leaves to it (AbortDemoException); without one
//! it marks the keeper aborted (flag 0x8000) and returns 0.
use anyhow::{Result, ensure};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Start {
    pub abortable: bool,
    pub target: Option<Vec<u8>>,
}

impl Start {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(3, |b| *b == b',').map(<[u8]>::trim_ascii).collect();
        ensure!(f.len() == 3, "unsupported ExHibit time keeper start");
        let abortable = crate::branch::number(f[1])? & 1 != 0;
        let target = (f[2] != b"NULL").then(|| f[2].to_vec());
        Ok(Self { abortable, target })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Check {
    pub wait: u32,
    pub deadline: u32,
    pub register: i32,
}

impl Check {
    pub fn parse(words: &[i32]) -> Result<Self> {
        let [_, wait, deadline, register, flags] = words[..] else {
            anyhow::bail!("unsupported ExHibit time keeper check")
        };
        // Flag 0x80 consults a skip state the corpus never sets.
        ensure!(wait >= 0 && flags & 0x80 == 0, "unsupported ExHibit time keeper check operands");
        let deadline = if deadline < 0 { wait } else { deadline };
        Ok(Self { wait: wait as u32, deadline: deadline as u32, register })
    }
}

#[derive(Default)]
pub(super) struct Keeper {
    start: u64,
    abortable: bool,
    target: Option<Vec<u8>>,
    aborted: bool,
}

/// What a check decided.
#[derive(Debug, PartialEq)]
pub(super) enum Outcome {
    /// Continue with this result value.
    Done(i32),
    /// Check again no later than this time.
    Wait(u64),
    /// Leave to this scenario.
    Leave(Vec<u8>),
}

impl Keeper {
    pub fn start(&mut self, start: Start, now: u64) {
        *self = Self { start: now, abortable: start.abortable, target: start.target, aborted: false };
    }

    /// `input` is whether an abort input is held or was pressed.
    pub fn check(&mut self, check: Check, now: u64, input: bool) -> Outcome {
        if self.aborted {
            return Outcome::Done(1);
        }
        let elapsed = now.saturating_sub(self.start);
        let abort = if elapsed >= u64::from(check.deadline) {
            self.abortable && input
        } else if elapsed >= u64::from(check.wait) {
            false
        } else if self.abortable && input {
            true
        } else {
            return Outcome::Wait(if self.abortable { now + 1 } else { self.start + u64::from(check.wait) });
        };
        if !abort {
            return Outcome::Done(0);
        }
        match self.target.clone() {
            Some(target) => Outcome::Leave(target),
            None => {
                self.aborted = true;
                Outcome::Done(0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_aborts_and_leaves_like_the_native_keeper() -> Result<()> {
        let mut k = Keeper::default();
        k.start(Start::parse(b"0,1,NULL")?, 1000);
        let c = Check::parse(&[0, 500, -1, -1, 0])?;
        assert_eq!(k.check(c, 1100, false), Outcome::Wait(1101));
        assert_eq!(k.check(c, 1200, true), Outcome::Done(0));
        assert_eq!(k.check(c, 1300, false), Outcome::Done(1));
        k.start(Start::parse(b"0,0,title")?, 0);
        assert_eq!(k.check(c, 100, true), Outcome::Wait(500));
        assert_eq!(k.check(c, 600, true), Outcome::Done(0));
        k.start(Start::parse(b"0,1,title")?, 0);
        assert_eq!(k.check(c, 100, true), Outcome::Leave(b"title".to_vec()));
        Ok(())
    }
}
