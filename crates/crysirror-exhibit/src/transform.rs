// SPDX-License-Identifier: MPL-2.0
//! Late cmdEnterTransform (0xd8, late 0x1718f0 over
//! cmdPrepareTransformSub 0x1892e0) and cmdLeaveTransform (0xd9, 0x182590).
//!
//! Record: channel 0..2, layer, time, delay, curve, flags, then the source
//! rectangles from/to and the destination rectangles from/to (x, y, w, h;
//! -1 sizes take the layer image, -12345 the current rectangle). Flag 1
//! animates the source rectangle, 2 the destination; 0x100/0x200 start
//! from the current source/destination rectangle; 0x8000 runs
//! asynchronously, otherwise the command waits. While skipping the times
//! are zero. Only the destination form (the layer stretched between two
//! rectangles) with no delay is admitted; the curve is the late move
//! interpolation (sub_1022DC80).
use anyhow::{Result, bail, ensure};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Enter {
    pub channel: u8,
    pub slot: u8,
    pub ms: u32,
    pub curve: i32,
    pub asynchronous: bool,
    /// None starts from the layer's current rectangle (flag 0x200).
    pub from: Option<[i32; 4]>,
    pub to: [i32; 4],
}

impl Enter {
    pub fn parse(raw: &[u8], slot: impl Fn(i32) -> Result<u8>) -> Result<Self> {
        let f: Vec<i32> = raw.split(|b| *b == b',').map(|v| crate::native_numbers::integer2011(v.trim_ascii())).collect();
        ensure!(f.len() == 22, "unsupported ExHibit transform record");
        let flags = f[5] as u32;
        ensure!(flags & !0x8202 == 0 && flags & 2 != 0, "unsupported ExHibit transform flags {flags:#x}");
        ensure!((0..=2).contains(&f[0]) && f[2] >= 0 && f[3] == 0 && (0..=5).contains(&f[4]),
            "unsupported ExHibit transform channel, time, delay or curve");
        let rect = |i: usize| -> Result<[i32; 4]> {
            let r = [f[i], f[i + 1], f[i + 2], f[i + 3]];
            ensure!(r[2] > 0 && r[3] > 0, "unsupported ExHibit transform rectangle size");
            Ok(r)
        };
        Ok(Self {
            channel: f[0] as u8,
            slot: slot(f[1])?,
            ms: f[2] as u32,
            curve: f[4],
            asynchronous: flags & 0x8000 != 0,
            from: if flags & 0x200 != 0 { None } else { Some(rect(14)?) },
            to: rect(18)?,
        })
    }
}

/// cmdLeaveTransform: channel and whether it waits for the end.
pub(super) fn leave(raw: &[u8]) -> Result<(u8, bool)> {
    let f: Vec<i32> = raw.split(|b| *b == b',').map(|v| crate::native_numbers::integer2011(v.trim_ascii())).collect();
    let [channel, wait, timed, ms, _] = f[..] else { bail!("unsupported ExHibit transform leave record") };
    ensure!((0..=2).contains(&channel) && (timed == 0 || ms == -1), "unsupported ExHibit timed transform leave");
    Ok((channel as u8, wait != 0))
}

pub(super) struct Run {
    pub slot: u8,
    pub from: [i32; 4],
    pub to: [i32; 4],
    pub start: u64,
    pub ms: u32,
    pub curve: i32,
}

impl Run {
    /// The rectangle at `now` and whether the run has ended.
    pub fn at(&self, now: u64) -> ([i32; 4], bool) {
        let t = now.saturating_sub(self.start).min(u64::from(self.ms)) as u32;
        if t >= self.ms {
            return (self.to, true);
        }
        (std::array::from_fn(|i| crate::panel_animation::late_move(self.curve, self.from[i], self.to[i], t, self.ms)), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_form_and_leave_words() -> Result<()> {
        let e = Enter::parse(b"0,306,400,0,5,33282,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1920,1080", |_| Ok(10))?;
        assert_eq!((e.slot, e.ms, e.curve, e.asynchronous, e.from, e.to), (10, 400, 5, true, None, [0, 0, 1920, 1080]));
        assert_eq!(leave(b"0,1,0,0,0")?, (0, true));
        let run = Run { slot: 1, from: [100, 100, 200, 100], to: [0, 0, 1920, 1080], start: 0, ms: 400, curve: 0 };
        assert_eq!(run.at(200), ([50, 50, 1060, 590], false));
        assert_eq!(run.at(400).1, true);
        Ok(())
    }
}
