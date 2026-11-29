// SPDX-License-Identifier: MPL-2.0
//! RLD v1 Parax2 frame animations (opcodes 0x97–0x9b).
//!
//! cmdInitParax2 (0x6e960) creates a TmAsyncAnimation on a channel with an
//! animation entry whose cells are filled by cmdPrepareParax2 (0x6ec10):
//! each cell is a crop of the last drawn CG surface (UxAdvSystem+0x540),
//! stretched to the cell surface, interpolated between two rectangles with
//! 8-bit weights. TmAsyncAnimation::exec (0xf8e0) advances the entry's
//! letter sequence once per unit time and, for layer -1, draws the cell
//! straight into the viewport surface, so the last cell stays on screen
//! after the animation is gone.
//!
//! Only the installed shape is mapped: layer -1, cells the size of the view
//! at its origin, sequences of letters and holds (`.`).
use crate::branch::number;
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Sequence {
    /// Frame per step; -1 holds the previous frame.
    steps: Vec<i32>,
    once: bool,
    next: usize,
    last: i32,
}

impl Sequence {
    fn parse(raw: &[u8], once: bool) -> Result<Self> {
        let mut steps = Vec::with_capacity(raw.len());
        for &b in raw {
            steps.push(match b {
                b'.' => -1,
                b'A'..=b'Z' | b'a'..=b'z' => i32::from((b | 0x20) - b'a'),
                // Repeat groups, banks, offsets and sound events are not used.
                _ => bail!("unsupported ExHibit animation sequence token {:?}", b as char),
            });
        }
        Ok(Self { steps, once, next: 0, last: -1 })
    }

    /// One unit: the token's frame, holds repeating the previous one. A
    /// finished one-shot list keeps returning its last frame (0x9dde0).
    fn step(&mut self) -> i32 {
        if self.steps.is_empty() {
            return self.last;
        }
        if self.next >= self.steps.len() {
            if self.once {
                return self.last;
            }
            self.next = 0;
        }
        let token = self.steps[self.next];
        self.next += 1;
        if token >= 0 {
            self.last = token;
        }
        self.last
    }
}

#[derive(Debug)]
struct Entry {
    /// Source CG id and rectangle of each prepared cell.
    cells: Vec<Option<(i32, [i32; 4])>>,
    sequence: Sequence,
    paused: bool,
    hidden: bool,
    frame: i32,
    /// tmExitAnimation's stop frame: reaching it ends the animation.
    stop: Option<i32>,
    /// Frame a tmWaitAnimation/tmSetSeqAnimation caller blocks on.
    wait: Option<i32>,
    reached: bool,
}

#[derive(Debug)]
struct Channel {
    unit: u32,
    entries: BTreeMap<u8, Entry>,
    running: bool,
    base: Option<u64>,
    finished: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Init { channel: u8, id: u8, unit: u32, cell: [u32; 2], frames: usize, once: bool, sequence: Vec<u8> },
    /// `force` (flag 0x40000000) re-renders cells whose rectangle is cached.
    Prepare { channel: u8, id: u8, surface: [u32; 2], cells: Vec<(usize, [i32; 4])>, force: bool },
    Exec { channel: u8, keep: bool },
    Exit { channel: u8, wait: bool, stop: Option<(u8, i32)> },
    UnitTime { channel: u8, ms: u32 },
    Sequence { channel: u8, id: u8, sequence: Option<Vec<u8>>, once: bool, start: Option<i32> },
    Pause { channel: u8, id: u8, paused: bool },
    Visible { channel: u8, id: u8, visible: bool },
    Wait { channel: u8, id: u8, frame: i32 },
}

fn fields(raw: &[u8]) -> Vec<&[u8]> {
    raw.split(|b| *b == b',').collect()
}
fn channel_value(c: i32) -> Result<u8> {
    ensure!((0..=9).contains(&c), "unsupported ExHibit animation channel {c}");
    Ok(c as u8)
}
fn entry_value(id: i32) -> Result<u8> {
    ensure!((0..8).contains(&id), "unsupported ExHibit animation entry {id}");
    Ok(id as u8)
}
fn channel(f: &[u8]) -> Result<u8> {
    channel_value(number(f)?)
}
fn entry(f: &[u8]) -> Result<u8> {
    entry_value(number(f)?)
}
/// cmdCtrlParax2's frame argument: a number or a letter.
fn frame(f: &[u8]) -> Result<i32> {
    match f.first() {
        Some(b'0'..=b'9' | b'-') => number(f),
        Some(&c) => Ok(i32::from((c | 0x20).wrapping_sub(b'a'))),
        None => bail!("missing ExHibit animation frame"),
    }
}

impl Command {
    /// cmdInitParax2: channel, entry, layer, unit time, x, y, cell width,
    /// cell height, cell count, loop, sequence, start value, stop value.
    pub fn init(raw: &[u8]) -> Result<Self> {
        let f = fields(raw);
        ensure!(f.len() == 13, "unsupported ExHibit animation definition");
        let n: Vec<i32> = [2, 3, 4, 5, 6, 7, 8, 9, 11, 12].iter().map(|&i| number(f[i])).collect::<Result<_>>()?;
        let [layer, unit, x, y, w, h, frames, looping, start, stop] = n[..] else { unreachable!() };
        ensure!(layer == -1 && [x, y] == [0, 0] && w > 0 && h > 0 && frames > 0 && start == -2 && stop == -1,
            "unsupported ExHibit animation layer, origin or cell source");
        ensure!(unit > 0, "unsupported ExHibit animation unit time");
        Ok(Self::Init {
            channel: channel(f[0])?,
            id: entry(f[1])?,
            unit: unit as u32,
            cell: [w as u32, h as u32],
            frames: frames as usize,
            once: looping == 0,
            sequence: f[10].to_vec(),
        })
    }

    /// cmdPrepareParax2's range form (fourth field -2): cells first..=last
    /// from a start rectangle through weighted rectangles to an end one;
    /// flag bit k keeps cell first+k as it was.
    pub fn prepare(raw: &[u8]) -> Result<Self> {
        let f = fields(raw);
        // splitParam(…, 26) ignores anything past the flags field.
        ensure!(f.len() >= 26 && number(f[3])? == -2, "unsupported ExHibit animation surface source");
        let n: Vec<i32> = f[4..26].iter().enumerate()
            // The native field reader turns an empty field into 0.
            .map(|(i, v)| if i == 2 || v.is_empty() { Ok(0) } else { number(v) })
            .collect::<Result<_>>()?;
        ensure!(f[6] == b"-1", "unsupported ExHibit animation file source");
        let (first, last) = (n[0], n[1]);
        ensure!(first >= 0 && last >= first && last - first < 10, "unsupported ExHibit animation cell range");
        ensure!(n[3] > 0 && n[4] > 0, "unsupported ExHibit animation surface size");
        let start = [n[5], n[6], n[7], n[8]];
        let end = [n[9], n[10], n[11], n[12]];
        let weights = &n[13..21];
        let flags = n[21];
        let count = (last - first + 1) as usize;
        let mut cells = Vec::new();
        for k in 0..count {
            if flags & (1 << k) != 0 {
                continue;
            }
            let rect = if k == 0 {
                start
            } else if k == count - 1 {
                end
            } else {
                let w = weights[k - 1];
                std::array::from_fn(|i| ((256 - w) * start[i] + w * end[i]) >> 8)
            };
            ensure!(rect[2] > 0 && rect[3] > 0, "empty ExHibit animation cell rectangle");
            cells.push((first as usize + k, rect));
        }
        Ok(Self::Prepare { channel: channel(f[0])?, id: entry(f[1])?, surface: [n[3] as u32, n[4] as u32], cells, force: flags & 0x4000_0000 != 0 })
    }

    /// cmdCtrlParax2: channel, kind, field count, then the kind's fields.
    pub fn control(raw: &[u8]) -> Result<Self> {
        let f = fields(raw);
        ensure!(f.len() >= 4, "short ExHibit animation control");
        let ch = channel(f[0])?;
        let count = number(f[2])? as usize;
        let rest = &f[3..];
        Ok(match number(f[1])? {
            0 => Self::UnitTime { channel: ch, ms: u32::try_from(number(rest[0])?).context("negative ExHibit unit time")? },
            1 => {
                ensure!(count == 4 || count == 5, "unsupported ExHibit animation sequence control");
                ensure!(rest.len() == count, "short ExHibit animation sequence control");
                let keep = number(rest[1])? != 0;
                let once = number(rest[2])? == 0;
                let start = if count == 5 { Some(frame(rest[3])?).filter(|v| *v != -1) } else { None };
                Self::Sequence {
                    channel: ch,
                    id: entry(rest[0])?,
                    sequence: (!keep).then(|| rest[count - 1].to_vec()),
                    once,
                    start,
                }
            }
            kind @ (2 | 3) => Self::Pause { channel: ch, id: entry(rest[0])?, paused: kind == 2 },
            kind @ (4 | 5) => Self::Visible { channel: ch, id: entry(rest[0])?, visible: kind == 5 },
            6 => {
                ensure!(rest.len() >= 2, "short ExHibit animation wait");
                Self::Wait { channel: ch, id: entry(rest[0])?, frame: frame(rest[1])? }
            }
            other => bail!("unsupported ExHibit animation control {other}"),
        })
    }

    pub fn exec(words: &[i32]) -> Result<Self> {
        let [ch, keep] = words else { bail!("unsupported ExHibit animation execution") };
        Ok(Self::Exec { channel: channel_value(*ch)?, keep: *keep != 0 })
    }

    /// cmdExitParax2: (channel, wait) or (channel, wait, entry, stop frame).
    pub fn exit(words: &[i32]) -> Result<Self> {
        let (ch, wait, stop) = match words {
            [ch, wait] => (*ch, *wait != 0, None),
            [ch, wait, id, frame] => (*ch, *wait != 0, (*id >= 0 && *frame != -1).then_some((*id, *frame))),
            _ => bail!("unsupported ExHibit animation exit"),
        };
        let stop = stop.map(|(id, f)| entry_value(id).map(|id| (id, f))).transpose()?;
        Ok(Self::Exit { channel: channel_value(ch)?, wait, stop })
    }
}

/// What the VM must do after a command.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Done,
    /// Re-run the record on a later pass.
    Wait,
}

#[derive(Default)]
pub(super) struct Parax {
    channels: BTreeMap<u8, Channel>,
    /// Record offset of a command blocked on a frame.
    pending: Option<usize>,
}

impl Parax {
    fn entry(&mut self, channel: u8, id: u8) -> Option<&mut Entry> {
        self.channels.get_mut(&channel)?.entries.get_mut(&id)
    }

    /// Block until entry `id` shows `frame` (0x41ea0 resets the entry's
    /// event and waits on it); skipping releases at once.
    fn block(&mut self, pc: usize, channel: u8, id: u8, frame: i32, skip: bool) -> bool {
        let first = self.pending != Some(pc);
        let Some(e) = self.entry(channel, id) else {
            self.pending = None;
            return false;
        };
        if first {
            e.wait = Some(frame);
            e.reached = false;
        }
        if e.reached || skip {
            e.wait = None;
            self.pending = None;
            return false;
        }
        self.pending = Some(pc);
        true
    }

    /// `scene` is the CG id the viewport surface was last drawn from.
    pub fn command(&mut self, command: Command, scene: i32, view: [u32; 2], pc: usize, skip: bool) -> Result<Outcome> {
        match command {
            Command::Init { channel, id, unit, cell, frames, once, sequence } => {
                // The cell strip may exceed the view; prepared surfaces fill
                // a cell's top-left corner, so only that part is visible.
                ensure!(cell[0] >= view[0] && cell[1] >= view[1], "unsupported ExHibit animation cell size");
                // tmInitAnimation replaces the channel's animation.
                let mut entries = BTreeMap::new();
                entries.insert(id, Entry {
                    cells: vec![None; frames],
                    sequence: Sequence::parse(&sequence, once)?,
                    paused: false,
                    hidden: false,
                    frame: -1,
                    stop: None,
                    wait: None,
                    reached: false,
                });
                self.channels.insert(channel, Channel { unit, entries, running: false, base: None, finished: false });
            }
            Command::Prepare { channel, id, surface, cells, force } => {
                ensure!(surface == view, "unsupported ExHibit animation surface size");
                ensure!(scene >= 0, "unsupported ExHibit animation cells from a solid background");
                if let Some(e) = self.entry(channel, id) {
                    for (index, rect) in cells {
                        // Cells beyond the defined strip are dropped (0x42a70);
                        // checkParax2Area keeps a cell rendered from the same
                        // rectangle, even of an earlier CG, unless forced.
                        if let Some(cell) = e.cells.get_mut(index)
                            && (force || cell.is_none_or(|(_, r)| r != rect))
                        {
                            *cell = Some((scene, rect));
                        }
                    }
                }
            }
            Command::Exec { channel, keep } => {
                if let Some(c) = self.channels.get_mut(&channel) {
                    c.running = true;
                }
                if !keep {
                    // tmExecAnimation without keep exits with wait at once.
                    return self.command(Command::Exit { channel, wait: true, stop: None }, scene, view, pc, skip);
                }
            }
            Command::Exit { channel, wait, stop } => {
                let Some(c) = self.channels.get_mut(&channel) else { return Ok(Outcome::Done) };
                match stop {
                    None if !wait => {}
                    // Without a stop frame nothing ends a running list (a
                    // finished one-shot list keeps its last frame).
                    None => ensure!(c.finished || skip, "unsupported ExHibit wait for an animation without a stop frame"),
                    Some((id, frame)) => {
                        if let Some(e) = c.entries.get_mut(&id) {
                            e.stop = Some(frame);
                        }
                        if !c.finished && !skip {
                            self.pending = Some(pc);
                            return Ok(Outcome::Wait);
                        }
                    }
                }
                self.pending = None;
                self.channels.remove(&channel);
            }
            Command::UnitTime { channel, ms } => {
                ensure!(ms > 0, "unsupported ExHibit animation unit time");
                if let Some(c) = self.channels.get_mut(&channel) {
                    c.unit = ms;
                }
            }
            Command::Sequence { channel, id, sequence, once, start } => {
                if let Some(frame) = start
                    && self.block(pc, channel, id, frame, skip)
                {
                    return Ok(Outcome::Wait);
                }
                if let Some(e) = self.entry(channel, id) {
                    let raw: Vec<u8> = match sequence {
                        Some(raw) => raw,
                        None => e.sequence.steps.iter()
                            .map(|&s| if s < 0 { b'.' } else { b'A' + s as u8 })
                            .collect(),
                    };
                    e.sequence = Sequence::parse(&raw, once)?;
                }
            }
            Command::Pause { channel, id, paused } => {
                if let Some(e) = self.entry(channel, id) {
                    e.paused = paused;
                }
            }
            Command::Visible { channel, id, visible } => {
                if let Some(e) = self.entry(channel, id) {
                    e.hidden = !visible;
                }
            }
            Command::Wait { channel, id, frame } => {
                if self.block(pc, channel, id, frame, skip) {
                    return Ok(Outcome::Wait);
                }
            }
        }
        Ok(Outcome::Done)
    }

    /// Advance running channels; returns the (CG id, rectangle) of the cell
    /// the viewport now shows, if it changed.
    pub fn tick(&mut self, now: u64) -> Option<(i32, [i32; 4])> {
        let mut drawn = None;
        for c in self.channels.values_mut() {
            if !c.running || c.finished {
                continue;
            }
            let base = *c.base.get_or_insert(now);
            let steps = (now - base) / u64::from(c.unit);
            if steps == 0 {
                continue;
            }
            let mut ended = false;
            for e in c.entries.values_mut() {
                if e.paused {
                    continue;
                }
                let mut frame = e.frame;
                for _ in 0..steps.min(4096) {
                    frame = e.sequence.step();
                    if e.wait == Some(frame) {
                        e.reached = true;
                    }
                }
                if e.stop.is_some_and(|s| s == frame) {
                    ended = true;
                }
                if frame >= 0 && frame != e.frame {
                    e.frame = frame;
                    if !e.hidden {
                        drawn = e.cells.get(frame as usize).copied().flatten().or(drawn);
                    }
                }
            }
            if ended {
                c.finished = true;
            } else {
                c.base = Some(now - (now - base) % u64::from(c.unit));
            }
        }
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_parax_breathes_and_stops_on_its_frame() -> Result<()> {
        let view = [800, 600];
        let init = Command::init(b"0,0,-1,140,0,0,1600,1200,5,1,ABCDEDCB,-2,-1")?;
        let trailing = Command::prepare(
            b"0,0,-1,-2,0,6,-1,800,600,608,88,640,480,584,152,640,480,16,48,127,201,241,0,0,0,")?;
        let Command::Prepare { cells, force: false, .. } = trailing else { panic!() };
        assert_eq!(cells.len(), 7);
        let prepare = Command::prepare(
            b"0,0,-1,-2,0,4,-1,800,600,0,0,800,600,400,300,400,300,64,128,192,0,0,0,0,0,0")?;
        let Command::Prepare { cells, .. } = &prepare else { panic!() };
        assert_eq!(cells[0], (0, [0, 0, 800, 600]));
        assert_eq!(cells[2], (2, [200, 150, 600, 450]));
        assert_eq!(cells[4], (4, [400, 300, 400, 300]));

        let mut p = Parax::default();
        p.command(init, 7, view, 0, false)?;
        p.command(prepare, 7, view, 1, false)?;
        p.command(Command::exec(&[0, 1])?, 7, view, 2, false)?;
        assert_eq!(p.tick(1000), None);
        assert_eq!(p.tick(1139), None);
        assert_eq!(p.tick(1140), Some((7, [0, 0, 800, 600])));
        assert_eq!(p.tick(1420), Some((7, [200, 150, 600, 450])));
        // Stop on frame D (3): the exit waits until the list reaches it.
        assert_eq!(p.command(Command::exit(&[0, 0, 0, 3])?, 7, view, 3, false)?, Outcome::Wait);
        assert_eq!(p.tick(1560).map(|c| c.1[0]), Some(300));
        assert_eq!(p.command(Command::exit(&[0, 0, 0, 3])?, 7, view, 3, false)?, Outcome::Done);
        assert!(p.channels.is_empty());
        Ok(())
    }

    #[test]
    fn controls_parse_letters_and_holds() -> Result<()> {
        assert_eq!(Command::control(b"0,0,1,80")?, Command::UnitTime { channel: 0, ms: 80 });
        assert_eq!(
            Command::control(b"0,1,5,0,0,1,N,ABCDEFGFEDCB")?,
            Command::Sequence { channel: 0, id: 0, sequence: Some(b"ABCDEFGFEDCB".to_vec()), once: false, start: Some(13) }
        );
        let mut s = Sequence::parse(b"HI.J", true)?;
        assert_eq!([s.step(), s.step(), s.step(), s.step(), s.step()], [7, 8, 8, 9, 9]);
        Ok(())
    }
}
