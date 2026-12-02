// SPDX-License-Identifier: MPL-2.0
//! RLD v1 move programs: the period-separated lane form of cmdEnterMove
//! (0x63fe0) compiled into an AsyncSeq (0x24740–0x24aa0) and sampled by
//! TmAsyncMove.
//!
//! Tokens: `0` restarts the list, `1` re-reads the layer position, `2 x y`
//! sets the build cursor (-12345 keeps the layer's coordinate), `3 ms dx
//! dy mode` moves from the cursor by an offset, `4 ms dx dy mode` moves by
//! an offset from wherever the layer is when the step starts, `5` marks a
//! loop start, `6 n` returns to it n more times (negative: forever), `7
//! bank id` plays a sound, `8 n` repeats the whole list, `255` closes it.
//! A finished step leaves its target; elapsed time keeps accumulating
//! across loops, so a program's position depends only on its start.
use anyhow::{Context, Result, bail, ensure};

const KEEP: i32 = -12345;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Item {
    Move { ms: u32, from: [i32; 2], to: [i32; 2], mode: i32 },
    Offset { ms: u32, delta: [i32; 2], mode: i32, span: Option<([i32; 2], [i32; 2])> },
    Label,
    Loop { times: i32, count: i32 },
    Repeat { times: i32, count: i32 },
    /// Plays effect `id` on bank 0 or 1 whenever the program passes it.
    Sound { bank: i32, id: i32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Program {
    items: Vec<Item>,
    index: usize,
    label: Option<usize>,
    elapsed: u64,
    events: Vec<(i32, i32)>,
}

fn token(t: &mut std::slice::Iter<&[u8]>) -> Result<i32> {
    crate::branch::number(t.next().context("short ExHibit move program")?)
}

impl Program {
    /// Compile `raw` for a layer currently at `origin`.
    pub fn compile(raw: &[u8], origin: [i32; 2]) -> Result<Self> {
        Self::compile_profile(raw, origin, false)
    }

    /// Late residents step items through sub_1022DC80 (sub_10094340), whose
    /// modes 0..=5 are kept as 100..=105.
    pub fn compile_profile(raw: &[u8], origin: [i32; 2], late: bool) -> Result<Self> {
        let parts: Vec<&[u8]> = raw.split(|b| *b == b'.').collect();
        let mut t = parts.iter();
        let mut cursor = origin;
        let mut items = Vec::new();
        while let Some(op) = t.next() {
            match crate::branch::number(op)? {
                0 => items.clear(),
                1 => cursor = origin,
                2 => {
                    let (x, y) = (token(&mut t)?, token(&mut t)?);
                    cursor = [if x == KEEP { origin[0] } else { x }, if y == KEEP { origin[1] } else { y }];
                }
                code @ (3 | 4) => {
                    let ms = u32::try_from(token(&mut t)?).context("negative ExHibit move step")?;
                    let delta = [token(&mut t)?, token(&mut t)?];
                    let mode = token(&mut t)?;
                    ensure!((0..=if late { 5 } else { 3 }).contains(&mode), "unsupported ExHibit move program interpolation");
                    let mode = if late { mode + 100 } else { mode };
                    if code == 3 {
                        let to = [cursor[0] + delta[0], cursor[1] + delta[1]];
                        items.push(Item::Move { ms, from: cursor, to, mode });
                        cursor = to;
                    } else {
                        items.push(Item::Offset { ms, delta, mode, span: None });
                    }
                }
                5 => items.push(Item::Label),
                6 => items.push(Item::Loop { times: token(&mut t)?, count: 0 }),
                8 => items.push(Item::Repeat { times: token(&mut t)?, count: 0 }),
                7 => {
                    let bank = token(&mut t)?;
                    ensure!((0..=1).contains(&bank), "unsupported ExHibit move program sound bank");
                    items.push(Item::Sound { bank, id: token(&mut t)? });
                }
                255 => break,
                other => bail!("unsupported ExHibit move program token {other}"),
            }
        }
        Ok(Self { items, index: 0, label: None, elapsed: 0, events: Vec::new() })
    }

    /// Position at `age` ms after the start, given the position last
    /// applied; None once the list has run out.
    pub fn sample(&mut self, age: u64, current: [i32; 2]) -> Option<[i32; 2]> {
        let mut position = current;
        // Every pass consumes time or advances; bound zero-time loops.
        for _ in 0..4096 {
            let Some(item) = self.items.get_mut(self.index) else {
                return None;
            };
            match item {
                Item::Move { ms, from, to, mode } => {
                    let start = self.elapsed;
                    if *ms != 0 && age.saturating_sub(start) <= u64::from(*ms) && age >= start {
                        return Some(step(*from, *to, (age - start) as u32, *ms, *mode));
                    }
                    position = *to;
                    self.elapsed += u64::from(*ms);
                    self.index += 1;
                }
                Item::Offset { ms, delta, mode, span } => {
                    let (from, to) = *span.get_or_insert((position, [position[0] + delta[0], position[1] + delta[1]]));
                    let start = self.elapsed;
                    if *ms != 0 && age.saturating_sub(start) <= u64::from(*ms) && age >= start {
                        return Some(step(from, to, (age - start) as u32, *ms, *mode));
                    }
                    position = to;
                    *span = None;
                    self.elapsed += u64::from(*ms);
                    self.index += 1;
                }
                Item::Label => {
                    self.label = Some(self.index);
                    self.index += 1;
                }
                Item::Sound { bank, id } => {
                    self.events.push((*bank, *id));
                    self.index += 1;
                }
                Item::Loop { times, count } => {
                    if *times < 0 || *count < *times {
                        *count += 1;
                        self.index = self.label.map_or(0, |l| l + 1);
                    } else {
                        *count = 0;
                        self.index += 1;
                    }
                }
                Item::Repeat { times, count } => {
                    if *times < 0 || *count < *times {
                        *count += 1;
                        self.index = 0;
                    } else {
                        *count = 0;
                        self.index += 1;
                    }
                }
            }
        }
        Some(position)
    }
}

impl Program {
    /// (bank, id) effects the program passed since the last call.
    pub fn take_events(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.events)
    }
}

/// AsyncSeq item interpolation (0x24260): linear and square scale both
/// axes, mode 2 takes the square root of each axis and then falls through
/// into the logarithmic mode 3, as the original's x86 switch does.
fn step(from: [i32; 2], to: [i32; 2], t: u32, ms: u32, mode: i32) -> [i32; 2] {
    // TmAsyncMove's first pass only records the start; no sample at t = 0.
    if t == 0 {
        return from;
    }
    if mode >= 100 {
        return std::array::from_fn(|i| crate::panel_animation::late_move(mode - 100, from[i], to[i], t, ms));
    }
    let d = [i64::from(to[0] - from[0]), i64::from(to[1] - from[1])];
    let (t, ms) = (i64::from(t), i64::from(ms));
    match mode {
        0 => [from[0] + (d[0] * t / ms) as i32, from[1] + (d[1] * t / ms) as i32],
        1 => [from[0] + (d[0] * t * t / (ms * ms)) as i32, from[1] + (d[1] * t * t / (ms * ms)) as i32],
        _ => {
            let ratio = (t as f64).ln() / (ms as f64).ln();
            [from[0] + (d[0] as f64 * ratio) as i32, from[1] + (d[1] as f64 * ratio) as i32]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_hop_and_endless_sway() -> Result<()> {
        let mut hop = Program::compile(b"2.-12345.-12345.3.300.0.16.3.3.200.0.-16.3", [100, 50])?;
        assert_eq!(hop.sample(0, [100, 50]), Some([100, 50]));
        assert_eq!(hop.sample(300, [100, 50]), Some([100, 66]));
        assert_eq!(hop.sample(400, [100, 66]).map(|p| p[1] < 66), Some(true));
        assert_eq!(hop.sample(501, [100, 55]), None);

        let mut sway = Program::compile(b"2.-12345.-12345.5.4.1600.0.16.0.4.1600.0.-16.0.6.-1", [0, 0])?;
        assert_eq!(sway.sample(800, [0, 0]), Some([0, 8]));
        let p = sway.sample(1600, [0, 8]).unwrap();
        assert_eq!(p, [0, 16]);
        assert_eq!(sway.sample(2400, p), Some([0, 8]));
        // The loop keeps returning to its label.
        assert_eq!(sway.sample(4000, [0, 0]), Some([0, 8]));
        Ok(())
    }
}
