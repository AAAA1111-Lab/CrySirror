// SPDX-License-Identifier: MPL-2.0
//! RLD v1 CG gallery viewer: native call 42 selector 1, liteDrawEvents
//! (0x5fcd0).
//!
//! The tail is a period-separated list of (CG, effect, ms, parameter)
//! quadruples. Each CG is drawn with UxAdvSystem::draw over a view-sized
//! rectangle at the CG origin (effect 0 means 9, flag 0x10000). A CG that
//! fits the view then waits in liteKeyWait (300 ms, then any input; cancel
//! ends the list). A larger CG dims layer 4 to level 12 over 400 ms and
//! enters a scroll loop: arrow keys move the clip to the matching edge,
//! the wheel scrolls along the longer axis, over twice the larger distance
//! in ms (enterClip blur 1, linear); any other input settles the clip,
//! restores layer 4 to level 0 and continues with the next CG.
//!
//! Selector 0, liteDrawCharacters (0x5fae0), reads (character, body, face,
//! background CG) quadruples: the background draws with effect 35/3 over
//! 400 ms, a different previous character leaves with effect 9, the new
//! one enters with effect 9 at its kept position, then liteKeyWait; the
//! list end or a cancel makes the shown character leave with 521.
use crate::native_numbers::integer;
use anyhow::Result;
use crysirror_core::service::{InputFrame, buttons};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Item {
    pub id: i32,
    pub effect: i32,
    pub ms: i32,
    pub param: i32,
}

fn quads(tail: &[u8]) -> Result<Vec<[i32; 4]>> {
    let tokens: Vec<i32> = tail.split(|b| *b == b'.').filter(|t| !t.is_empty()).map(integer).collect();
    // The native reader stops at the first incomplete quadruple.
    Ok(tokens.chunks_exact(4).map(|q| [q[0], q[1], q[2], q[3]]).collect())
}

pub(super) fn parse(tail: &[u8]) -> Result<Vec<Item>> {
    Ok(quads(tail)?
        .into_iter()
        .map(|q| Item { id: q[0], effect: if q[1] == 0 { 9 } else { q[1] }, ms: q[2], param: q[3] })
        .collect())
}

/// liteDrawCharacters quadruples as items: id = character, effect = body,
/// ms = face, param = background CG.
pub(super) fn parse_characters(tail: &[u8]) -> Result<Vec<Item>> {
    Ok(quads(tail)?
        .into_iter()
        .map(|q| Item { id: q[0], effect: q[1], ms: q[2], param: q[3] })
        .collect())
}

/// An inline record for the expansion mechanism.
pub(super) type Record = (u16, Vec<i32>, Vec<Vec<u8>>);
const KEEP: i32 = -12345;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Draw,
    /// The draw expansion has run; decide between waiting and scrolling.
    Drawn,
    KeyWait { since: u64 },
    Scroll,
}

/// What the viewer asks of the VM on a pass.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Run these records, then re-enter.
    Run(Vec<Record>),
    /// Fade layer 4 to `level` over 400 ms and wait.
    Dim(u8),
    /// Move the clip to `[x, y, w, h]` over `ms` without waiting.
    Clip([i32; 4], u32),
    /// Settle a moving clip where it is.
    Settle,
    Pending,
    Finished,
}

/// Input classes of the native event fetch (0x856b0) the viewer reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Cancel,
    Arrow(u8),
    Wheel(bool),
    Other,
}

fn event(input: InputFrame) -> Option<Event> {
    let p = input.buttons_pressed;
    if p & (buttons::MOUSE_RIGHT | buttons::ESCAPE) != 0 {
        return Some(Event::Cancel);
    }
    for (i, key) in [buttons::LEFT, buttons::UP, buttons::RIGHT, buttons::DOWN].into_iter().enumerate() {
        if p & key != 0 {
            return Some(Event::Arrow(i as u8));
        }
    }
    if p & (buttons::WHEEL_UP | buttons::WHEEL_DOWN) != 0 {
        return Some(Event::Wheel(p & buttons::WHEEL_UP != 0));
    }
    (p & (buttons::MOUSE_LEFT | buttons::ENTER | buttons::SPACE) != 0).then_some(Event::Other)
}

pub(super) struct Viewer {
    pub pc: usize,
    items: Vec<Item>,
    next: usize,
    pub phase: Phase,
    /// The clip rectangle the scroll loop shows or heads for.
    view: [i32; 4],
    image: [i32; 2],
    moving: bool,
    /// Character mode, with the character currently shown.
    characters: Option<Option<i32>>,
}

impl Viewer {
    pub fn new(pc: usize, items: Vec<Item>) -> Self {
        Self { pc, items, next: 0, phase: Phase::Draw, view: [0; 4], image: [0; 2], moving: false, characters: None }
    }
    pub fn characters(pc: usize, items: Vec<Item>) -> Self {
        Self { characters: Some(None), ..Self::new(pc, items) }
    }

    /// The closing leave of character mode, then the end.
    fn finish(&mut self) -> Step {
        match self.characters.as_mut().and_then(Option::take) {
            Some(cid) => {
                self.next = self.items.len();
                self.phase = Phase::Draw;
                Step::Run(vec![(0x26, vec![cid, 521], vec![])])
            }
            None => Step::Finished,
        }
    }

    fn character_records(&mut self, item: Item) -> Vec<Record> {
        let mut records = Vec::new();
        if item.param >= 0 {
            records.push((0x4a, vec![item.param, 35, 3, 400, 0, 0, 0, 0, 0, 0, 0, -1, -1, 0, 0], vec![]));
        }
        let shown = self.characters.as_mut().expect("character mode");
        if let Some(prev) = *shown
            && prev != item.id
        {
            records.push((0x26, vec![prev, 9], vec![]));
        }
        if item.id >= 0 {
            records.push((0x25, vec![item.id, item.effect, item.ms, KEEP, 9, -1, 8, -1, KEEP, KEEP, KEEP], vec![]));
            *shown = Some(item.id);
        }
        records
    }

    fn current(&self) -> Option<Item> {
        self.items.get(self.next).copied()
    }

    /// One pass. `image` is the current CG size (needed after a draw),
    /// `view` the view size, `settled` whether the last clip has finished.
    pub fn step(&mut self, now: u64, input: InputFrame, view: [u32; 2], image: Option<[u32; 2]>, settled: bool) -> Step {
        let [vw, vh] = [view[0] as i32, view[1] as i32];
        loop {
            match self.phase {
                Phase::Draw => {
                    let Some(item) = self.current() else { return self.finish() };
                    if self.characters.is_some() {
                        self.phase = Phase::KeyWait { since: now };
                        return Step::Run(self.character_records(item));
                    }
                    if item.id < 0 {
                        self.phase = Phase::KeyWait { since: now };
                        continue;
                    }
                    self.phase = Phase::Drawn;
                    return Step::Run(vec![(0x4a, vec![item.id, item.effect, item.param, item.ms, 0, 0, 0, 0, 0, vw, vh, -1, -1, 0x10000, 0], vec![])]);
                }
                Phase::Drawn => {
                    let Some([w, h]) = image else { return Step::Pending };
                    let (w, h) = (w as i32, h as i32);
                    if w > vw || h > vh {
                        self.image = [w, h];
                        self.view = [0, 0, vw, vh];
                        self.moving = false;
                        self.phase = Phase::Scroll;
                        return Step::Dim(12);
                    }
                    self.phase = Phase::KeyWait { since: now };
                }
                Phase::KeyWait { since } => {
                    if now < since + 300 {
                        return Step::Pending;
                    }
                    return match event(input) {
                        None => Step::Pending,
                        Some(Event::Cancel) => self.finish(),
                        Some(_) => {
                            self.next += 1;
                            self.phase = Phase::Draw;
                            continue;
                        }
                    };
                }
                Phase::Scroll => {
                    if self.moving && settled {
                        self.moving = false;
                    }
                    let Some(e) = event(input) else { return Step::Pending };
                    let [x, y, w, h] = self.view;
                    let [iw, ih] = self.image;
                    let horizontal = ih <= vh;
                    let target = match e {
                        Event::Arrow(0) => [0, y],
                        Event::Arrow(1) => [x, 0],
                        Event::Arrow(2) => [iw - w, y],
                        Event::Arrow(_) => [x, ih - h],
                        Event::Wheel(up) => match (up, horizontal) {
                            (true, true) => [0, y],
                            (true, false) => [x, 0],
                            (false, true) => [iw - w, y],
                            (false, false) => [x, ih - h],
                        },
                        Event::Cancel | Event::Other => {
                            // Cancel stops the list after this CG.
                            self.next = if e == Event::Cancel { self.items.len() } else { self.next + 1 };
                            self.phase = Phase::Draw;
                            // Settle, then fade layer 4 back; the VM runs both
                            // before re-entering at the next CG.
                            return Step::Dim(0);
                        }
                    };
                    if self.moving {
                        // A new input first settles the moving clip (leaveClip).
                        self.moving = false;
                        return Step::Settle;
                    }
                    if target == [x, y] {
                        return Step::Pending;
                    }
                    let distance = (target[0] - x).abs().max((target[1] - y).abs());
                    self.view = [target[0], target[1], w, h];
                    self.moving = true;
                    return Step::Clip(self.view, 2 * distance as u32);
                }
            }
        }
    }

    /// The scroll loop's settled rectangle after a Settle step.
    pub fn settled_at(&mut self, crop: [i32; 4]) {
        self.view = crop;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(b: u64) -> InputFrame {
        InputFrame { buttons_down: b, buttons_pressed: b, pointer_x: 10, pointer_y: 10 }
    }

    #[test]
    fn small_cg_waits_and_large_cg_scrolls() -> Result<()> {
        let items = parse(b"300.9.300.0.302.0.300.0")?;
        assert_eq!(items[1].effect, 9);
        let mut v = Viewer::new(5, items);
        let none = press(0);
        let view = [800, 600];
        assert_eq!(v.step(0, none, view, None, true), Step::Run(vec![(0x4a, vec![300, 9, 0, 300, 0, 0, 0, 0, 0, 800, 600, -1, -1, 0x10000, 0], vec![])]));
        assert_eq!(v.step(10, none, view, Some([800, 600]), true), Step::Pending);
        assert_eq!(v.step(200, press(buttons::MOUSE_LEFT), view, Some([800, 600]), true), Step::Pending);
        assert!(matches!(v.step(400, press(buttons::MOUSE_LEFT), view, Some([800, 600]), true), Step::Run(_)));
        assert_eq!(v.step(500, none, view, Some([1600, 600]), true), Step::Dim(12));
        assert_eq!(v.step(900, press(buttons::RIGHT), view, None, true), Step::Clip([800, 0, 800, 600], 1600));
        assert_eq!(v.step(950, press(buttons::WHEEL_UP), view, None, false), Step::Settle);
        v.settled_at([100, 0, 800, 600]);
        assert_eq!(v.step(950, press(buttons::WHEEL_UP), view, None, true), Step::Clip([0, 0, 800, 600], 200));
        assert_eq!(v.step(990, press(buttons::MOUSE_LEFT), view, None, false), Step::Dim(0));
        assert_eq!(v.step(1000, none, view, None, true), Step::Finished);
        Ok(())
    }

    #[test]
    fn character_gallery_swaps_and_closes_with_521() -> Result<()> {
        let mut v = Viewer::characters(1, parse_characters(b"4.0.0.302.4.0.1.-1.5.1.0.-1")?);
        let none = press(0);
        let click = press(buttons::MOUSE_LEFT);
        let view = [800, 600];
        let Step::Run(r) = v.step(0, none, view, None, true) else { panic!() };
        assert_eq!(r.iter().map(|r| r.0).collect::<Vec<_>>(), [0x4a, 0x25]);
        let Step::Run(r) = v.step(400, click, view, None, true) else { panic!() };
        assert_eq!(r.iter().map(|r| r.0).collect::<Vec<_>>(), [0x25]);
        let Step::Run(r) = v.step(800, click, view, None, true) else { panic!() };
        assert_eq!(r, vec![(0x26, vec![4, 9], vec![]), (0x25, vec![5, 1, 0, KEEP, 9, -1, 8, -1, KEEP, KEEP, KEEP], vec![])]);
        assert_eq!(v.step(1200, press(buttons::MOUSE_RIGHT), view, None, true), Step::Run(vec![(0x26, vec![5, 521], vec![])]));
        assert_eq!(v.step(1300, none, view, None, true), Step::Finished);
        Ok(())
    }
}
