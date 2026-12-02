// SPDX-License-Identifier: MPL-2.0
//! RLD v1 character portraits: RetouchCharacterManager (4 entry slots, base
//! layer 12, created by RetouchSystem::create 0x54230) and the
//! RetouchAdvCharacter enter/leave/move engines.
//!
//! - `0x25` cmdEnterCharacter (0x68140) selects one of three operand counts.
//!   The 7- and 9-word forms drop their seventh word and fill the remaining
//!   manager arguments with -1/-12345, as RetouchAdvCharacter::enter
//!   (0x28af0) skips its own seventh parameter.
//! - RetouchCharacterManager::enter (0x2a000) keeps the last correction pair,
//!   defaults a new entry's position to 4, takes the first (-1) or last (-2)
//!   free slot and toggles the slot's layer pair on a body change
//!   (0x29140). With no block-id table (0x2a5d0 mode 0) every body uses
//!   block 2, so slot `i` owns layers 32+2i and 33+2i.
//! - enterEngine (0x27950) draws the body at the bottom of the view,
//!   positioned by getRealPos (0x27810), and applies the effect: 255 shows
//!   at once, 253/519 show at level zero, 1 swaps immediately, 9 fades over
//!   S17 on channel 2, 31/33/35 slide from the left, the bottom or the right
//!   over 300 ms. Native fades and moves on the engine's channels wait
//!   (tmExecFade/tmExecMove with `false`). The previous layer of a body
//!   change is released after the effect.
//! - leaveEngine (0x27ff0) fades over S18 (9) or slides over 400 ms
//!   (31/33/35), then releases the layer; 521 hides first (0x28b60).
//! - `0x27` cmdMoveCharacter (0x68770), `0x20`/`0x21` the four-entry
//!   enter/leave forms (0x682e0/0x68530) and `0x22`–`0x24` the channel-3
//!   group move (0x3d010/0x3d090).
//!
//! Faces without eye/mouth sequences compose as a static body and face cell
//! (all installed v1 bodies); animated tracks, hair/accessory parts, the
//! colour-transform mode and the translucent flag stay unsupported.
use crate::{
    branch::number,
    character::Catalog,
    midori_color_filter::ColorFilter,
    panel_animation::{Animations, Kind, Spec},
    select_items::Panels,
};
use anyhow::{Context, Result, bail, ensure};
use crysirror_core::{
    image_processing::{ImageInput, ImageJob, ImageProcessState},
    service::HostServices,
    state::ClientId,
};
use crysirror_tasks::{Task, TaskPool};
use std::{collections::BTreeMap, sync::Arc};

const KEEP: i32 = -12345;
const SLOTS: usize = 6;
const BLOCK: u8 = 2;

/// The resident's manager layout: RetouchSystem::create builds 4 entries
/// from layer 12 with a stride of 2·4+2 (v1 0x54230); the 2011 initScenario
/// (0x1438f3) builds 6 from layer 24 with a stride of 2·6+2. Both use block 2
/// when no block-id table is loaded (bid2blockId 0x3e050).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Profile {
    #[default]
    V1,
    Midori2011,
}

impl Profile {
    fn slots(self) -> usize {
        match self {
            Self::V1 => 4,
            Self::Midori2011 => 6,
        }
    }
    fn base(self) -> u8 {
        match self {
            Self::V1 => 12,
            Self::Midori2011 => 24,
        }
    }
}
const CHANNEL: i32 = 2;
const GROUP_CHANNEL: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Enter {
    pub cid: i32,
    pub body: i32,
    pub face: i32,
    pub pos: i32,
    pub effect: i32,
    pub slot: i32,
    pub mode: i32,
    pub param: i32,
    pub correction: [i32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Move {
    cid: i32,
    ms: u32,
    mode: i32,
    relative: bool,
    virtual_only: bool,
    absolute: bool,
    x: i32,
    y: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Enter(Enter),
    EnterMany(Vec<Enter>),
    /// Character, effect and the 2011 leave flags (bit 0 fades while
    /// sliding, bit 1 slides 64 px instead of off the view).
    /// 2011/late: slide and fade times (-1: the defaults) and the slide's
    /// interpolation mode.
    Leave { cid: i32, effect: i32, flags: i32, times: [i32; 2], mode: i32 },
    /// Ids (unused entries -1), flags; flag 0x1000000 (2011) selects every
    /// entered character.
    LeaveMany { ids: [i32; 5], flags: i32 },
    Move(Move),
    /// prepareMoveCharacters(ms, cid, pos, mode) on channel 3.
    PrepareGroup { ms: u32, cid: i32, pos: i32, mode: i32 },
    ExecGroup { asynchronous: bool, entries: Vec<(i32, i32, i32, u32)> },
    ExitGroup(bool),
}

fn interpolation(mode: i32) -> Result<i32> {
    ensure!((0..=3).contains(&mode) || (100..=105).contains(&mode), "unsupported ExHibit character move interpolation {mode}");
    Ok(mode)
}

impl Command {
    pub fn enter(words: &[i32]) -> Result<Self> {
        let w = |i: usize| words[i];
        let (mode, param, correction) = match words.len() {
            7 => (-1, KEEP, [KEEP; 2]),
            9 => (w(7), w(8), [KEEP; 2]),
            11 => (w(7), w(8), [w(9), w(10)]),
            n => bail!("unsupported ExHibit cmdEnterCharacter arity {n}"),
        };
        Ok(Self::Enter(Enter {
            cid: w(0),
            body: w(1),
            face: w(2),
            pos: w(3),
            effect: w(4),
            slot: w(5),
            mode,
            param,
            correction,
        }))
    }

    pub fn enter_many(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(32, |b| *b == b',').collect();
        // FCString atoi: absent or empty fields read as zero.
        let n = |i: usize| -> Result<i32> {
            match f.get(i) {
                Some(v) if !v.is_empty() => number(v),
                _ => Ok(0),
            }
        };
        let mut entries = Vec::new();
        for g in 0..4 {
            let b = g * 8;
            let cid = n(b)?;
            if cid == -1 {
                continue;
            }
            entries.push(Enter {
                cid,
                body: n(b + 1)?,
                face: n(b + 2)?,
                pos: n(b + 3)?,
                effect: 253,
                slot: -1,
                mode: n(b + 4)?,
                param: n(b + 5)?,
                correction: [n(b + 6)?, n(b + 7)?],
            });
        }
        Ok(Self::EnterMany(entries))
    }

    /// cmdEnterCharacters 2011 (0x102760), format 3: flags, six groups of
    /// eight fields from the second, and a layer reference at 49–51 used
    /// with flag 2. Only the together fade (no flag 1/0x40, no reference
    /// layer) is mapped.
    pub fn enter_many_2011(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(52, |b| *b == b',').collect();
        let n = |i: usize| -> Result<i32> {
            match f.get(i) {
                Some(v) if !v.is_empty() => number(v),
                _ => Ok(0),
            }
        };
        let flags = n(0)?;
        // Flag 1 (cmdEnterCharacters 0xd8f90.. ) enters each entry at once
        // with effect 1 instead of the grouped 253 fade.
        ensure!(flags & !3 == 0, "unsupported ExHibit 2011 enter-characters flags {flags:#x}");
        ensure!(flags & 2 == 0 || n(49)? < 0, "unsupported ExHibit 2011 enter-characters layer reference");
        let mut entries = Vec::new();
        for g in 0..6 {
            let b = 1 + g * 8;
            let cid = n(b)?;
            if cid == -1 {
                continue;
            }
            entries.push(Enter {
                cid,
                body: n(b + 1)?,
                face: n(b + 2)?,
                pos: n(b + 3)?,
                effect: if flags & 1 != 0 { 1 } else { 253 },
                slot: -1,
                mode: n(b + 4)?,
                param: n(b + 5)?,
                correction: [n(b + 6)?, n(b + 7)?],
            });
        }
        Ok(Self::EnterMany(entries))
    }

    /// cmdLeaveCharacter 2011 (0xc98d0), CSV form: character, effect, time,
    /// two positions, mode and a name ("*" none). Only the plain leave.
    pub fn leave_2011(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(7, |b| *b == b',').collect();
        ensure!(f.len() == 7, "short ExHibit 2011 leave-character record");
        let n = |i: usize| number(f[i]);
        let flags = n(2)?;
        // leaveEngine (0x3cb40): field 3 times the slide (else the fade
        // time), field 4 the fade (else sreg 18), field 5 the slide mode.
        ensure!(flags & !3 == 0 && n(3)? >= -1 && n(4)? >= -1 && f[6] == b"*",
            "unsupported ExHibit 2011 leave-character time, move or name");
        Ok(Self::Leave { cid: n(0)?, effect: n(1)?, flags, times: [n(3)?, n(4)?], mode: interpolation(n(5)?)? })
    }

    pub fn moving(words: &[i32]) -> Result<Self> {
        let [cid, ms, mode, relative, virtual_only, absolute, x, y] = words else {
            bail!("unsupported ExHibit cmdMoveCharacter arity {}", words.len());
        };
        ensure!(*ms >= 0, "unsupported ExHibit negative character move time");
        Ok(Self::Move(Move {
            cid: *cid,
            ms: *ms as u32,
            mode: interpolation(*mode)?,
            relative: *relative != 0,
            virtual_only: *virtual_only != 0,
            absolute: *absolute != 0,
            x: *x,
            y: *y,
        }))
    }

    /// `late` moves interpolate with the late curves (modes 0..=5 as 100..).
    pub fn exec_group(words: &[i32], packed: bool, late: bool) -> Result<Self> {
        ensure!(!words.is_empty(), "short ExHibit cmdExecMoveCharacters");
        let mut entries = Vec::new();
        if packed {
            ensure!(words.len() == 17, "unsupported ExHibit cmdExecMoveCharacters list");
            for e in words[1..].chunks_exact(4) {
                if e[0] >= 0 {
                    ensure!(e[3] >= 0, "unsupported ExHibit negative group move time");
                    let mode = if late && (0..=5).contains(&e[2]) { e[2] + 100 } else { e[2] };
                    entries.push((e[0], e[1], interpolation(mode)?, e[3] as u32));
                }
            }
        }
        Ok(Self::ExecGroup { asynchronous: words[0] != 0, entries })
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    cid: Option<i32>,
    current: Option<u8>,
}

impl Slot {
    fn layers(index: usize, profile: Profile) -> [u8; 2] {
        let a = profile.base() + 2 * index as u8 + BLOCK * (2 * profile.slots() as u8 + 2);
        [a, a + 1]
    }
}

#[derive(Clone, Copy, Debug)]
struct Actor {
    body: i32,
    face: i32,
    layer: Option<u8>,
    slot: Option<usize>,
    pos: i32,
    correction: [i32; 2],
}

impl Default for Actor {
    fn default() -> Self {
        Self { body: -1, face: -1, layer: None, slot: None, pos: -1, correction: [0; 2] }
    }
}

/// What remains of one command after its image is ready.
struct Plan {
    cid: i32,
    previous: Option<u8>,
    layer: u8,
    new_layer: bool,
    body_change: bool,
    move_after: bool,
    pos: i32,
    effect: i32,
    level: u8,
}

enum Phase {
    Compose(Vec<Plan>, Task<Vec<(ImageInput, [u32; 2])>>),
    Process(Vec<Plan>, Vec<(ImageJob, [u32; 2])>, Vec<Option<(Arc<dyn crysirror_core::image_processing::ImageResource>, [u32; 2])>>),
    /// Waiting for a synchronous animation; then release layers and maybe
    /// run a trailing move.
    Settle { release: Vec<u8>, then: Option<(i32, i32, u32)>, leave: Vec<i32> },
}

#[derive(Default)]
pub(super) struct Portraits {
    slots: [Slot; SLOTS],
    actors: BTreeMap<i32, Actor>,
    phase: Option<(usize, Phase)>,
    /// Channel-3 moves prepared by `0x22` until `0x23` executes them.
    group: Option<Spec>,
    /// The `0x20` form shows every body at level 0 and fades them together.
    together: bool,
    profile: Profile,
    /// A 2011 enter waiting for the character whose place it takes.
    queued: Option<(usize, Enter)>,
    /// cmdCorrectCharacter's stored offsets by (character, body); body
    /// -12345 matches any body. A new entry without its own correction
    /// pair takes the matching offset.
    stored_corrections: BTreeMap<(i32, i32), [i32; 2]>,
}

pub(super) struct Cx<'a> {
    pub h: &'a mut dyn HostServices,
    pub c: ClientId,
    pub panels: &'a mut Panels,
    pub animations: &'a mut Animations,
    pub catalog: &'a Catalog,
    pub pool: &'a TaskPool,
    pub now: u64,
    pub skip: bool,
    pub view: [u32; 2],
    pub enter_ms: u32,
    pub leave_ms: u32,
}

/// getRealPos (0x27810) for a `w`×`h` body. `correction` is the body's
/// setBodyCorrectPos pair, added for positions 0–19 (y only for 20–39).
fn real_pos(profile: Profile, pos: i32, size: [u32; 2], view: [u32; 2], correction: [i32; 2]) -> Option<[i32; 2]> {
    let hi = (pos as u32 >> 16) as u16;
    if profile == Profile::Midori2011 && hi != 0 && hi != 0xffff {
        return Some(encoded_pos(pos, size, view, correction));
    }
    old_pos(pos, size, view, correction)
}

/// The 2011 getRealPos (0x392e0) high-word position modes without a camera.
/// x: bit 0x20000 with low word 0xffff/0xfffe places the body just off the
/// left/right edge (another low word keeps the centred default); otherwise
/// bits 0xc0000 select centre (0), left (8), right (4) or a fraction of
/// the view (0xc, denominator 4·2^n from the top nibble) plus the signed
/// low word. y: bits 0x600000 select bottom (0), the view top (0x60), below
/// the view (0x20) or above it (0x40). Corrections join computed axes only.
fn encoded_pos(pos: i32, [w, h]: [u32; 2], [vw, vh]: [u32; 2], correction: [i32; 2]) -> [i32; 2] {
    let (w, h, vw, vh) = (w as i32, h as i32, vw as i32, vh as i32);
    let p = pos as u32;
    let low = pos as i16 as i32;
    let (mut x, mut y) = (vw / 2 - w / 2, vh - h);
    let mut xc = false;
    let mut yc = false;
    match p & 0x60_0000 {
        0 => {
            y = vh - h;
            yc = true;
        }
        0x60_0000 => y = 0,
        0x20_0000 => y = vh,
        _ => y = -h,
    }
    if p & 0x2_0000 != 0 {
        match low as u16 {
            0xffff => x = -w,
            0xfffe => x = vw,
            _ => {}
        }
    } else {
        x = match p & 0xc_0000 {
            0 => vw / 2 - w / 2 + low,
            0x8_0000 => low - w / 2,
            0x4_0000 => vw + low - w / 2,
            _ => {
                let den = [4, 8, 16, 32, 64][((p >> 24) & 15).min(4) as usize];
                vw * low / den - w / 2 + vw / 2
            }
        };
        xc = true;
    }
    [x + if xc { correction[0] } else { 0 }, y + if yc { correction[1] } else { 0 }]
}

fn old_pos(pos: i32, [w, h]: [u32; 2], [vw, vh]: [u32; 2], correction: [i32; 2]) -> Option<[i32; 2]> {
    let (w, h, vw, vh) = (w as i32, h as i32, vw as i32, vh as i32);
    match pos {
        -1 => Some([-w, vh - h]),
        -2 => Some([vw, vh - h]),
        0..=19 => Some([100 * pos - w / 2 + correction[0], vh - h + correction[1]]),
        20..=39 => Some([100 * (pos - 20) - w / 2, vh + correction[1]]),
        _ => None,
    }
}

impl Portraits {
    /// Entered characters: id, body and native layer.
    pub fn entered(&self) -> Vec<(i32, i32, u8)> {
        self.actors.iter().filter_map(|(cid, a)| Some((*cid, a.body, a.layer?))).collect()
    }
    pub fn active(&self, pc: usize) -> bool {
        self.phase.as_ref().is_some_and(|(p, _)| *p == pc) || self.queued.is_some_and(|(p, _)| p == pc)
    }
    pub fn for_2011() -> Self {
        Self { profile: Profile::Midori2011, ..Self::default() }
    }

    /// cmdCorrectCharacter (late 0x162620): `store` keeps the offset for
    /// later entries (None removes it), `entered` sets an entered
    /// character's enterCorrect pair (KEEP fields stay). Positions take it
    /// at their next placement, as natively.
    pub fn correct(&mut self, cid: i32, body: i32, offset: Option<[i32; 2]>, store: bool, entered: bool) {
        if store {
            match offset {
                Some(o) => {
                    self.stored_corrections.insert((cid, body), o);
                }
                None => {
                    self.stored_corrections.remove(&(cid, body));
                }
            }
        }
        if entered && let Some(actor) = self.actors.get_mut(&cid).filter(|a| a.layer.is_some()) {
            let [x, y] = offset.unwrap_or([0, 0]);
            if x != KEEP {
                actor.correction[0] = x;
            }
            if y != KEEP {
                actor.correction[1] = y;
            }
        }
    }

    /// LocalPosCorrector::clear (flag 0x40000).
    pub fn clear_corrections(&mut self) {
        self.stored_corrections.clear();
    }

    fn body_correction(&self, catalog: &Catalog, cid: i32, body: i32) -> [i32; 2] {
        let Some((a, b)) = u8::try_from(cid).ok().zip(u8::try_from(body).ok()) else { return [0; 2] };
        match self.profile {
            Profile::V1 => catalog.body(a, b).map_or([0; 2], |d| d.correction()),
            Profile::Midori2011 => catalog.body_2011(a, b).map_or([0; 2], |d| d.correction()),
        }
    }

    fn valid(&self, catalog: &Catalog, cid: i32, body: i32, face: i32) -> bool {
        let (Ok(a), Ok(b), Ok(f)) = (u8::try_from(cid), u8::try_from(body), usize::try_from(face)) else {
            return false;
        };
        match self.profile {
            Profile::V1 => catalog.body(a, b).is_some_and(|d| f < d.face_count()),
            Profile::Midori2011 => catalog.body_2011(a, b).is_some_and(|d| f < d.face_count()),
        }
    }

    fn face_plan(&self, catalog: &Catalog, a: u8, b: u8, f: u8) -> Result<crate::midori_actor_image::FacePlan> {
        match self.profile {
            Profile::V1 => catalog.body(a, b).context("missing ExHibit body")?.face_plan(f),
            Profile::Midori2011 => catalog.body_2011(a, b).context("missing ExHibit body")?.immediate_face(f),
        }
    }

    fn free_slot(&self, wanted: i32) -> Option<usize> {
        match wanted {
            -1 => (0..self.profile.slots()).find(|&i| self.slots[i].cid.is_none()),
            -2 => (0..self.profile.slots()).rev().find(|&i| self.slots[i].cid.is_none()),
            i if (0..self.profile.slots() as i32).contains(&i) && self.slots[i as usize].cid.is_none() => Some(i as usize),
            _ => None,
        }
    }

    /// Manager enter up to the point where the body image is needed.
    /// cmdEnterCharacter 2011 (0xdfdf0): effect 528 is a level-8 fade (9,
    /// mode 2, param 8); a position with bit 0x20000 and a low word in 1..255
    /// takes that character's place (which leaves with 9), keeping the
    /// position when it names this character or nobody on stage.
    fn resolve_2011(&self, mut e: Enter) -> Result<(Enter, Option<i32>)> {
        if e.effect & 0xffff == 528 {
            (e.effect, e.mode, e.param) = (9, 2, 8);
        }
        ensure!(e.effect != 252, "unsupported ExHibit 2011 character move-in effect 252");
        let hi = (e.pos as u32 >> 16) as u16;
        let low = e.pos as i16 as i32;
        if hi != 0 && hi != 0xffff && e.pos & 0x2_0000 != 0 && (1..=255).contains(&low) {
            if low == e.cid {
                e.pos = KEEP;
            } else if let Some(other) = self.actors.get(&low).filter(|a| a.layer.is_some()) {
                e.pos = other.pos;
                return Ok((e, Some(low)));
            } else {
                e.pos = KEEP;
            }
        }
        Ok((e, None))
    }

    fn plan_enter(&mut self, e: Enter, catalog: &Catalog) -> Result<Option<(Plan, Option<(u8, u8, u8)>)>> {
        if !self.valid(catalog, e.cid, e.body, e.face) {
            return Ok(None);
        }
        ensure!(e.mode != 1 || self.profile == Profile::Midori2011, "unsupported ExHibit character colour-transform mode");
        let level = if e.mode == 2 {
            u8::try_from(e.param).ok().filter(|l| *l <= 16).context("unsupported ExHibit character level")?
        } else {
            16
        };
        let stored = self.stored_corrections.get(&(e.cid, e.body))
            .or_else(|| self.stored_corrections.get(&(e.cid, KEEP))).copied();
        let actor = self.actors.entry(e.cid).or_default();
        if let Some(offset) = stored.filter(|_| actor.layer.is_none() && e.correction == [KEEP; 2]) {
            actor.correction = offset;
        }
        if e.correction[0] != KEEP {
            actor.correction[0] = e.correction[0];
        }
        if e.correction[1] != KEEP {
            actor.correction[1] = e.correction[1];
        }
        let actor = *actor;
        let (pos, slot) = if actor.layer.is_some() {
            (if e.pos == KEEP { actor.pos } else { e.pos }, actor.slot.context("lost ExHibit character slot")?)
        } else {
            let Some(slot) = self.free_slot(e.slot) else { return Ok(None) };
            // A new 2011 entry defaults to the centred encoded position.
            let default = if self.profile == Profile::Midori2011 { 0x0101_0000 } else { 4 };
            (if e.pos == KEEP { default } else { e.pos }, slot)
        };
        // checkUpdate (0x26840).
        let body_change = actor.body != e.body;
        let face_change = !body_change && actor.face != e.face;
        let pos_change = pos >= 0 && actor.pos != pos;
        if !body_change && !face_change && !pos_change {
            return Ok(None);
        }
        let s = &mut self.slots[slot];
        let layers = Slot::layers(slot, self.profile);
        let (previous, layer) = if body_change {
            let previous = s.current;
            let layer = match previous {
                None => layers[0],
                Some(c) if c == layers[0] => layers[1],
                Some(_) => layers[0],
            };
            s.cid = Some(e.cid);
            s.current = Some(layer);
            (previous, layer)
        } else {
            (None, actor.layer.context("lost ExHibit character layer")?)
        };
        let actor = self.actors.get_mut(&e.cid).expect("actor");
        actor.slot = Some(slot);
        let compose = (body_change || face_change).then(|| (e.cid as u8, e.body as u8, e.face as u8));
        if body_change || face_change {
            actor.body = e.body;
            actor.face = e.face;
        }
        // A body change places the new layer at its position directly.
        if body_change {
            actor.pos = pos;
        }
        Ok(Some((
            Plan {
                cid: e.cid,
                previous,
                layer,
                new_layer: body_change,
                body_change,
                move_after: !body_change && pos_change,
                pos,
                effect: if body_change { e.effect } else { 0 },
                level,
            },
            compose,
        )))
    }

    /// Begin a command; returns whether it finished at once.
    pub fn begin(&mut self, pc: usize, command: Command, cx: &mut Cx) -> Result<bool> {
        ensure!(self.phase.is_none(), "overlapping ExHibit character commands");
        let command = match command {
            Command::Enter(e) if self.profile == Profile::Midori2011 => match self.resolve_2011(e)? {
                (e, Some(other)) => {
                    // The referenced character leaves with effect 9 first.
                    if !self.begin_leave(pc, other, 9, cx)? {
                        self.queued = Some((pc, e));
                        return Ok(false);
                    }
                    Command::Enter(e)
                }
                (e, None) => Command::Enter(e),
            },
            c => c,
        };
        match command {
            Command::Enter(e) => self.begin_enter(pc, vec![e], false, cx),
            Command::EnterMany(entries) => self.begin_enter(pc, entries, true, cx),
            Command::Leave { cid, effect, flags, times, mode } => self.begin_leave_flags(pc, cid, effect, flags, times, mode, cx),
            Command::LeaveMany { ids, flags } => self.begin_leave_many(pc, ids, flags, cx),
            Command::Move(m) => self.begin_move(pc, m, cx),
            Command::PrepareGroup { ms, cid, pos, mode } => {
                self.prepare_group(cid, pos, interpolation(mode)?, ms, cx)?;
                Ok(true)
            }
            Command::ExecGroup { asynchronous, entries } => {
                for (cid, pos, mode, ms) in entries {
                    self.prepare_group(cid, pos, mode, ms, cx)?;
                }
                self.group.take().map(|spec| -> Result<()> {
                    cx.animations.leave(Kind::Move, GROUP_CHANNEL, false);
                    let mut spec = spec;
                    spec.set_asynchronous(asynchronous);
                    cx.animations.begin(spec, cx.panels, cx.now, cx.skip)
                }).transpose()?;
                Ok(true)
            }
            Command::ExitGroup(wait) => {
                cx.animations.leave(Kind::Move, GROUP_CHANNEL, wait);
                Ok(true)
            }
        }
    }

    fn begin_enter(&mut self, pc: usize, entries: Vec<Enter>, together: bool, cx: &mut Cx) -> Result<bool> {
        let mut plans = Vec::new();
        let mut jobs = Vec::new();
        for e in entries {
            if let Some((plan, compose)) = self.plan_enter(e, cx.catalog)? {
                if let Some((a, b, f)) = compose {
                    let face = self.face_plan(cx.catalog, a, b, f)?;
                    // 2011 enterEngine mode 1 replaces the body palette with
                    // the parameter colour (a silhouette, 0x1016d750 at 256).
                    let filter = if e.mode == 1 && self.profile == Profile::Midori2011 {
                        ColorFilter::solid(e.param as u32 & 0xff_ffff)
                    } else {
                        ColorFilter::default()
                    };
                    jobs.push(Some((face, filter)));
                } else {
                    jobs.push(None);
                }
                plans.push(plan);
            }
        }
        if plans.is_empty() {
            return Ok(true);
        }
        if together {
            for p in &mut plans {
                p.effect = if p.body_change { 253 } else { 0 };
            }
            self.together = true;
        }
        let storage = cx.h.storage(cx.c)?;
        let task = cx.pool.spawn(move |cancel| {
            let mut out = Vec::new();
            for face in jobs {
                cancel.check()?;
                out.push(match face {
                    Some((face, filter)) => {
                        let input = face.read(storage.as_ref(), filter)?;
                        let size = input_size(&input)?;
                        (input, size)
                    }
                    None => (ImageInput::Solid { size: [1, 1], color: [0; 4] }, [0, 0]),
                });
            }
            Ok(out)
        })?;
        self.phase = Some((pc, Phase::Compose(plans, task)));
        self.poll(cx)
    }

    fn begin_leave(&mut self, pc: usize, cid: i32, effect: i32, cx: &mut Cx) -> Result<bool> {
        self.begin_leave_flags(pc, cid, effect, 0, [-1; 2], 0, cx)
    }

    /// leaveEngine; the 2011 engine (0x3cb40) slides over S18 by default.
    #[allow(clippy::too_many_arguments)]
    fn begin_leave_flags(&mut self, pc: usize, cid: i32, effect: i32, flags: i32, times: [i32; 2], mode: i32, cx: &mut Cx) -> Result<bool> {
        let Some(actor) = self.actors.get(&cid).copied() else { return Ok(true) };
        let Some(layer) = actor.layer else { return Ok(true) };
        let mut effect = effect;
        if effect == 521 {
            // 0x28b60 hides the layer, then leaves with 255.
            cx.panels.set_values(cx.h, cx.c, layer, Kind::Fade, [0, 0])?;
            effect = 255;
        }
        let [vw, vh] = cx.view.map(|v| v as i32);
        let fade_ms = if times[1] >= 0 { times[1] as u32 } else { cx.leave_ms };
        let ms = if cx.skip {
            0
        } else if times[0] >= 0 {
            times[0] as u32
        } else if self.profile == Profile::Midori2011 || times[1] >= 0 {
            fade_ms
        } else {
            400
        };
        if flags & 1 != 0 && matches!(effect, 31 | 33 | 35) {
            cx.animations.leave(Kind::Fade, CHANNEL, false);
            cx.animations.begin(Spec::single(Kind::Fade, CHANNEL, layer, [0, 0], fade_ms, 0), cx.panels, cx.now, cx.skip)?;
        }
        if flags & 2 != 0 && matches!(effect, 31 | 33 | 35) {
            let (origin, _) = cx.panels.rect(layer).context("unbound ExHibit character layer")?;
            let [dx, dy] = match effect { 31 => [-64, 0], 33 => [0, 64], _ => [64, 0] };
            self.start_move(layer, [origin[0] + dx, origin[1] + dy], ms, mode, cx)?;
            self.phase = Some((pc, Phase::Settle { release: vec![layer], then: None, leave: vec![cid] }));
            return self.poll(cx);
        }
        let size = cx.panels.rect(layer).map(|r| r.1).context("unbound ExHibit character layer")?;
        let body = self.body_correction(cx.catalog, cid, actor.body);
        let target = |pos| real_pos(self.profile, pos, size, cx.view, body).map(|[x, y]| [x + actor.correction[0], y + actor.correction[1]]);
        match effect {
            9 => {
                cx.animations.leave(Kind::Fade, CHANNEL, false);
                cx.animations.begin(Spec::single(Kind::Fade, CHANNEL, layer, [0, 0], fade_ms, 0), cx.panels, cx.now, cx.skip)?;
            }
            31 | 35 => {
                let to = target(if effect == 31 { -1 } else { -2 }).context("ExHibit character leave position")?;
                self.start_move(layer, to, ms, mode, cx)?;
            }
            33 => {
                let (origin, _) = cx.panels.rect(layer).context("unbound ExHibit character layer")?;
                let _ = vw;
                self.start_move(layer, [origin[0], vh], ms, mode, cx)?;
            }
            _ => {}
        }
        self.phase = Some((pc, Phase::Settle { release: vec![layer], then: None, leave: vec![cid] }));
        self.poll(cx)
    }

    /// The characters cmdLeaveCharacters lists: every entered one with
    /// 0x1000000, else the five ids.
    pub fn leave_list(&self, ids: [i32; 5], flags: i32) -> Vec<i32> {
        if flags & 0x100_0000 != 0 {
            self.slots.iter().filter_map(|s| s.cid).collect()
        } else {
            ids.into_iter().filter(|c| *c >= 0).collect()
        }
    }

    fn begin_leave_many(&mut self, pc: usize, ids: [i32; 5], flags: i32, cx: &mut Cx) -> Result<bool> {
        // Bit 0x2000000 (draw slots) is resolved by the caller, which clears
        // the draw characters of the listed ids (cmdLeaveCharacters 0x181150).
        let listed: Vec<i32> = if flags & 0x100_0000 != 0 {
            self.slots.iter().filter_map(|s| s.cid).collect()
        } else {
            ids.to_vec()
        };
        let flags = flags & 0xff_ffff;
        if flags & 2 != 0 && flags & 1 == 0 {
            // Every entered character leaves with 521, nothing else.
            let all: Vec<i32> = self.slots.iter().filter_map(|s| s.cid).collect();
            let mut release = Vec::new();
            for cid in &all {
                if let Some(layer) = self.actors.get(cid).and_then(|a| a.layer) {
                    release.push(layer);
                }
            }
            self.phase = Some((pc, Phase::Settle { release, then: None, leave: all }));
            return self.poll(cx);
        }
        let mut layers = Vec::new();
        let mut leave = Vec::new();
        for cid in listed {
            if cid < 0 {
                continue;
            }
            if let Some(layer) = self.actors.get(&cid).and_then(|a| a.layer) {
                layers.push(layer);
                leave.push(cid);
            }
        }
        if flags & 1 == 0 && !layers.is_empty() {
            let ms = if flags & 0x80 != 0 { ((flags >> 8) & 0xffff) as u32 } else { cx.leave_ms };
            cx.animations.leave(Kind::Fade, CHANNEL, false);
            let targets = layers.iter().map(|l| (*l, [0, 0])).collect();
            cx.animations.begin(Spec::many(Kind::Fade, CHANNEL, targets, ms, 0), cx.panels, cx.now, cx.skip)?;
        }
        self.phase = Some((pc, Phase::Settle { release: layers, then: None, leave }));
        self.poll(cx)
    }

    fn begin_move(&mut self, pc: usize, m: Move, cx: &mut Cx) -> Result<bool> {
        let Some(actor) = self.actors.get(&m.cid).copied() else { return Ok(true) };
        let Some(layer) = actor.layer else {
            return Ok(true);
        };
        let (origin, size) = cx.panels.rect(layer).context("unbound ExHibit character layer")?;
        if m.absolute {
            let (mut x, mut y) = (m.x, m.y);
            if m.relative {
                x = x.wrapping_add(origin[0]);
                y = y.wrapping_add(origin[1]);
            }
            let to = engine_target([x, y], origin);
            self.start_move(layer, to, m.ms, m.mode, cx)?;
        } else {
            let mut pos = m.x;
            if m.relative {
                let in_range = |p: i32| if (-2..40).contains(&p) { p } else { 4 };
                pos = match actor.pos {
                    KEEP => 4,
                    -2 => if pos >= 0 { -2 } else { 7 },
                    -1 if pos > 0 => in_range(pos - 1),
                    -1 => -1,
                    current => in_range(pos.wrapping_add(current)),
                };
            }
            let body = self.body_correction(cx.catalog, m.cid, actor.body);
            let a = self.actors.get_mut(&m.cid).expect("actor");
            a.pos = pos;
            if !m.virtual_only {
                if let Some([x, y]) = real_pos(self.profile, pos, size, cx.view, body) {
                    let to = [x + actor.correction[0], y + actor.correction[1]];
                    self.start_move(layer, to, m.ms, m.mode, cx)?;
                }
            }
        }
        self.phase = Some((pc, Phase::Settle { release: vec![], then: None, leave: vec![] }));
        self.poll(cx)
    }

    fn prepare_group(&mut self, cid: i32, pos: i32, mode: i32, ms: u32, cx: &mut Cx) -> Result<()> {
        let Some(actor) = self.actors.get(&cid).copied() else { return Ok(()) };
        let Some(layer) = actor.layer else { return Ok(()) };
        let (origin, size) = cx.panels.rect(layer).context("unbound ExHibit character layer")?;
        let body = self.body_correction(cx.catalog, cid, actor.body);
        self.actors.get_mut(&cid).expect("actor").pos = pos;
        let Some([x, y]) = real_pos(self.profile, pos, size, cx.view, body) else { return Ok(()) };
        let to = [x + actor.correction[0], y + actor.correction[1]];
        if to != origin {
            let group = self.group.get_or_insert_with(|| Spec::many(Kind::Move, GROUP_CHANNEL, vec![], ms, mode));
            group.push(layer, to, ms, mode);
        }
        Ok(())
    }

    fn start_move(&mut self, layer: u8, to: [i32; 2], ms: u32, mode: i32, cx: &mut Cx) -> Result<()> {
        cx.animations.leave(Kind::Move, CHANNEL, false);
        cx.animations.begin(Spec::single(Kind::Move, CHANNEL, layer, to, ms, mode), cx.panels, cx.now, cx.skip)
    }

    /// Advance the active command; true when the record may complete.
    pub fn poll(&mut self, cx: &mut Cx) -> Result<bool> {
        loop {
            let Some((pc, phase)) = self.phase.take() else {
                if let Some((pc, e)) = self.queued.take() {
                    return self.begin_enter(pc, vec![e], false, cx);
                }
                return Ok(true);
            };
            match phase {
                Phase::Compose(plans, mut task) => {
                    let Some(images) = task.try_take()? else {
                        self.phase = Some((pc, Phase::Compose(plans, task)));
                        return Ok(false);
                    };
                    let meta = cx.h.image_metadata(cx.c)?;
                    let mut jobs = Vec::new();
                    let mut ready = Vec::new();
                    for (input, size) in images {
                        if size == [0, 0] {
                            jobs.push((Box::new(Done) as ImageJob, size));
                        } else {
                            jobs.push((meta.begin_process(input, Arc::from(&b"[]"[..]))?, size));
                        }
                        ready.push(None);
                    }
                    self.phase = Some((pc, Phase::Process(plans, jobs, ready)));
                }
                Phase::Process(plans, mut jobs, mut ready) => {
                    let mut pending = false;
                    for (i, (job, size)) in jobs.iter_mut().enumerate() {
                        if ready[i].is_some() || *size == [0, 0] {
                            continue;
                        }
                        match job.poll()? {
                            ImageProcessState::Pending => pending = true,
                            ImageProcessState::Failed(e) => bail!("ExHibit character image: {e}"),
                            ImageProcessState::Ready(image) => ready[i] = Some((image, *size)),
                        }
                    }
                    if pending {
                        self.phase = Some((pc, Phase::Process(plans, jobs, ready)));
                        return Ok(false);
                    }
                    let settle = self.apply(plans, ready, cx)?;
                    self.phase = Some((pc, settle));
                }
                Phase::Settle { release, then, leave } => {
                    if cx.animations.waiting() {
                        self.phase = Some((pc, Phase::Settle { release, then, leave }));
                        return Ok(false);
                    }
                    for layer in release {
                        cx.panels.remove(cx.h, cx.c, layer)?;
                    }
                    for cid in leave {
                        self.release_actor(cid, cx.panels);
                    }
                    if let Some((cid, pos, ms)) = then {
                        let actor = self.actors.get(&cid).copied().context("lost ExHibit character")?;
                        let layer = actor.layer.context("lost ExHibit character layer")?;
                        let (_, size) = cx.panels.rect(layer).context("unbound ExHibit character layer")?;
                        let body = self.body_correction(cx.catalog, cid, actor.body);
                        self.actors.get_mut(&cid).expect("actor").pos = pos;
                        if let Some([x, y]) = real_pos(self.profile, pos, size, cx.view, body) {
                            let to = [x + actor.correction[0], y + actor.correction[1]];
                            self.start_move(layer, to, ms, 0, cx)?;
                        }
                        self.phase = Some((pc, Phase::Settle { release: vec![], then: None, leave: vec![] }));
                        continue;
                    }
                    return Ok(true);
                }
            }
        }
    }

    /// RetouchCharacterManager::clearAll (0x2a340) with a zero-time fade.
    pub fn clear_all(&mut self, h: &mut dyn HostServices, c: ClientId, panels: &mut Panels) -> Result<()> {
        ensure!(self.phase.is_none(), "ExHibit character clear during a character command");
        let entered: Vec<i32> = self.slots.iter().filter_map(|s| s.cid).collect();
        for cid in entered {
            if let Some(layer) = self.actors.get(&cid).and_then(|a| a.layer) {
                panels.remove(h, c, layer)?;
            }
            self.release_actor(cid, panels);
        }
        Ok(())
    }

    fn release_actor(&mut self, cid: i32, panels: &mut Panels) {
        if let Some(a) = self.actors.get_mut(&cid) {
            if let Some(slot) = a.slot.take() {
                self.slots[slot] = Slot::default();
            }
            a.layer = None;
            a.body = -1;
            a.face = -1;
            a.correction = [0; 2];
            if let Ok(id) = usize::try_from(cid) {
                panels.set_character_layer(id, None);
            }
        }
    }

    fn apply(
        &mut self,
        plans: Vec<Plan>,
        images: Vec<Option<(Arc<dyn crysirror_core::image_processing::ImageResource>, [u32; 2])>>,
        cx: &mut Cx,
    ) -> Result<Phase> {
        let together = std::mem::take(&mut self.together);
        let mut release = Vec::new();
        let mut then = None;
        let mut fades = Vec::new();
        let enter_move = if cx.skip { 0 } else { 300 };
        for (plan, image) in plans.into_iter().zip(images) {
            let actor = *self.actors.get(&plan.cid).context("lost ExHibit character")?;
            let body = self.body_correction(cx.catalog, plan.cid, actor.body);
            if let Some((image, size)) = image {
                if plan.new_layer {
                    let at = real_pos(self.profile, actor.pos, size, cx.view, body)
                        .map(|[x, y]| [x + actor.correction[0], y + actor.correction[1]])
                        .context("unsupported ExHibit character position")?;
                    cx.panels.define_image(cx.h, cx.c, plan.layer, at, 0, size, image)?;
                } else {
                    let (origin, _) = cx.panels.rect(plan.layer).context("unbound ExHibit character layer")?;
                    let level = cx.panels.values(plan.layer, Kind::Fade)?[0] as u8;
                    cx.panels.define_image(cx.h, cx.c, plan.layer, origin, level, size, image)?;
                }
            }
            let a = self.actors.get_mut(&plan.cid).expect("actor");
            a.layer = Some(plan.layer);
            if let Ok(id) = usize::try_from(plan.cid) {
                cx.panels.set_character_layer(id, Some(plan.layer));
            }
            if plan.move_after {
                then = Some((plan.cid, plan.pos, enter_move));
            }
            if !plan.body_change {
                continue;
            }
            // enterEngine effect resolution for a body change.
            let size = cx.panels.rect(plan.layer).map(|r| r.1).unwrap_or_default();
            let pos = actor.pos;
            let offsets = actor.correction != [0, 0];
            let mut effect = plan.effect;
            if !matches!(effect, 253 | 255 | 519) {
                if (pos as u32) >= 20 && !offsets {
                    effect = 255;
                } else if (26..=37).contains(&effect) {
                    if plan.previous.is_some() && (pos as u32) < 20 {
                        effect = 9;
                    } else if effect == 33 && (pos as u32) >= 20 {
                        effect = 9;
                    }
                }
            }
            let place = |pos: i32| real_pos(self.profile, pos, size, cx.view, body).map(|[x, y]| [x + actor.correction[0], y + actor.correction[1]]);
            match effect {
                253 | 519 => {
                    if let Some(p) = plan.previous {
                        cx.panels.set_values(cx.h, cx.c, p, Kind::Fade, [0, 0])?;
                    }
                    if together {
                        fades.push((plan.layer, [i32::from(plan.level), 0]));
                    }
                }
                255 | 1 => {
                    cx.panels.set_values(cx.h, cx.c, plan.layer, Kind::Fade, [i32::from(plan.level), 0])?;
                }
                9 => fades.push((plan.layer, [i32::from(plan.level), 0])),
                31 | 33 | 35 => {
                    let from = match (effect, plan.previous) {
                        (_, Some(_)) => pos,
                        (31, None) => -1,
                        (35, None) => -2,
                        (_, None) => pos + 20,
                    };
                    if let Some(at) = place(from) {
                        cx.panels.set_values(cx.h, cx.c, plan.layer, Kind::Move, at)?;
                    }
                    cx.panels.set_values(cx.h, cx.c, plan.layer, Kind::Fade, [i32::from(plan.level), 0])?;
                    then = Some((plan.cid, pos, enter_move));
                }
                _ => {}
            }
            if let Some(p) = plan.previous {
                if effect == 9 {
                    fades.push((p, [0, 0]));
                }
                release.push(p);
            }
        }
        if !fades.is_empty() {
            cx.animations.leave(Kind::Fade, CHANNEL, false);
            cx.animations.begin(Spec::many(Kind::Fade, CHANNEL, fades, cx.enter_ms, 0), cx.panels, cx.now, cx.skip)?;
        }
        Ok(Phase::Settle { release, then, leave: vec![] })
    }
}

/// tmMoveEngine (0x46210): -12345 keeps a coordinate; -22000..=-18000 are
/// offsets from the current one.
fn engine_target(to: [i32; 2], origin: [i32; 2]) -> [i32; 2] {
    std::array::from_fn(|i| match to[i] {
        KEEP => origin[i],
        v @ -22000..=-18000 => v + origin[i] + 20000,
        v => v,
    })
}

fn input_size(input: &ImageInput) -> Result<[u32; 2]> {
    match input {
        ImageInput::Encoded { size, .. } => Ok(*size),
        ImageInput::Composite { base, .. } => input_size(base),
        _ => bail!("unexpected ExHibit character image input"),
    }
}

struct Done;
impl crysirror_core::image_processing::ImageProcess for Done {
    fn poll(&mut self) -> crysirror_core::Result<ImageProcessState> {
        Ok(ImageProcessState::Failed("unused".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_positions_and_slot_layers() {
        let view = [800, 600];
        assert_eq!(real_pos(Profile::V1, 4, [764, 579], view, [0, 0]), Some([400 - 382, 21]));
        assert_eq!(real_pos(Profile::V1, -1, [764, 579], view, [0, 0]), Some([-764, 21]));
        assert_eq!(real_pos(Profile::V1, -2, [764, 579], view, [5, 5]), Some([800, 21]));
        assert_eq!(real_pos(Profile::V1, 24, [764, 579], view, [5, 7]), Some([400 - 382, 607]));
        assert_eq!(real_pos(Profile::V1, 2, [100, 100], view, [3, -4]), Some([153, 496]));
        assert_eq!(Slot::layers(0, Profile::V1), [32, 33]);
        assert_eq!(Slot::layers(3, Profile::V1), [38, 39]);
        assert_eq!(Slot::layers(0, Profile::Midori2011), [52, 53]);
        assert_eq!(Slot::layers(5, Profile::Midori2011), [62, 63]);
        let view = [1024, 576];
        // Centred, then a 12/64 fraction right of centre, both bottom-aligned.
        assert_eq!(real_pos(Profile::Midori2011, 0x0101_0000, [400, 500], view, [0, 0]), Some([312, 76]));
        assert_eq!(real_pos(Profile::Midori2011, 0x040d_000c, [400, 500], view, [0, 0]), Some([1024 * 12 / 64 - 200 + 512, 76]));
        assert_eq!(engine_target([KEEP, -20016], [10, 20]), [10, 4]);
    }

    #[test]
    fn enter_forms_drop_the_seventh_word() -> Result<()> {
        let Command::Enter(e) = Command::enter(&[9, 10, 0, KEEP, 9, -1, 0])? else { panic!() };
        assert_eq!((e.mode, e.param, e.correction), (-1, KEEP, [KEEP; 2]));
        let Command::Enter(e) = Command::enter(&[9, 10, 0, KEEP, 33, -1, 0, 2, 8, 0, 80])? else { panic!() };
        assert_eq!((e.mode, e.param, e.correction), (2, 8, [0, 80]));
        let Command::EnterMany(v) = Command::enter_many(b"10,0,0,2,-1,-12345,-12345,-12345,11,0,0,6,-1,-12345,-12345,-12345,-1,0")? else { panic!() };
        // The fourth group is absent and reads as character 0, body 0.
        assert_eq!(v.iter().map(|e| (e.cid, e.pos, e.effect)).collect::<Vec<_>>(), [(10, 2, 253), (11, 6, 253), (0, 0, 253)]);
        Ok(())
    }
}
