// SPDX-License-Identifier: MPL-2.0
//! HUD elements of `hud-settings.bin` (`hud-button` records), shown by
//! `display-button-hud` (`sub_8A26D0`). A record is `{x, y, w, h}`
//! (floats, 1280×720 screen), …, +0x28 text catalog key (string, may be
//! empty), +0x30/+0x34 text offset, +0x38 RGBA colour (floats). Retail
//! 0x8a18d8 loads materials from +0x20 (count at +0x18, stride 16).
//! +0x48 is a separate optional string consumed by 0x8a21b0.
use crate::dc::{Dc, sid};
use anyhow::{Result, ensure};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct HudButton {
    pub rect: [f32; 4],
    pub text: Option<String>,
    pub text_offset: [f32; 2],
    pub color: [f32; 4],
    pub images: Vec<String>,
    pub(crate) uc1_first_back: Option<(String, [f32; 2])>,
    pub(crate) uc1_cycle: Option<Uc1ButtonCycle>,
    pub(crate) uc1_pop: Option<Uc1ButtonPop>,
    uc1_priority: Option<i32>,
    pub(crate) uc1_rank: Option<u8>,
    pub(crate) uc1_label: Option<u32>,
}

pub fn parse(bytes: &[u8]) -> Result<HashMap<u32, HudButton>> {
    let mut dc = Dc::default();
    let module = dc.load(sid("hud-settings"), bytes)?.clone();
    let kind = sid("hud-button");
    let m = &dc.mem;
    let mut native_order = HashMap::new();
    if dc.uc1 && let Some(settings) = dc.symbols.get(&sid("*hud-settings*")) {
        // bcf98–bd010 creates these button owners in the order of the
        // C-terminated +0x40 list in the retail HudSettings object.
        let list = m.u32(*settings+0x40)?;
        if list != 0 {
            for slot in 0..32 {
                let id = m.u32(list+4*slot)?;
                if id == 0 { break; }
                ensure!(native_order.insert(id,slot as u8).is_none(), "duplicate UC1 HUD owner");
            }
        }
    }
    let mut out = HashMap::new();
    for (name, p) in module.entries {
        if m.type_of(p).ok() != Some(kind) {
            continue;
        }
        let f = |o: u32| m.f32(p + o);
        let text = m.u32(p + 0x28).ok().filter(|t| *t != 0).and_then(|t| m.cstr(t).ok()).filter(|t| !t.is_empty());
        // 0x8a18d8 prepares each authored frame, reading the diffuse
        // material at +0 and an optional second layer at +4. +0x48 is
        // not a frame array. Reading beyond that empty string was enough
        // to pick up an unrelated neighboring button's resource.
        let count = m.u32(p + 0x18)?;
        ensure!(count <= 4096, "HUD button frame count");
        let frames = m.u32(p + 0x20)?;
        let mut images = Vec::new();
        let mut cycle_offsets = Vec::new();
        for frame in 0..count {
            let path = m.u32(frames + 16 * frame)?;
            // Keep authored ordering and duplicates. Do not substitute
            // the next frame's material for a frame with no base layer.
            let path = if path == 0 { String::new() } else { m.cstr(path)? };
            images.push(path);
            if dc.uc1 {
                cycle_offsets.push([m.f32(frames+16*frame+8)?,m.f32(frames+16*frame+12)?]);
            }
        }
        // BCUS98103 HudButton constructor bcb38..bcba8 registers the
        // second draw material and both per-frame offsets from this row.
        // Ordinary single-frame prompts use that row throughout.
        let uc1_first_back = if dc.uc1 && count == 1 {
            let path = m.u32(frames + 4)?;
            if path == 0 { None } else {
                let material = m.cstr(path)?;
                (!material.is_empty()).then_some((material, [m.f32(frames+8)?, m.f32(frames+12)?]))
            }
        } else { None };
        // Unscaled, soundless foreground cycles. c1778..c17b4 reverses
        // the two horizontal UV endpoints when the +1c byte is set.
        // The +4c and +48 pop/sound paths are independent.
        let uc1_cycle=if dc.uc1 && count>1
            && m.u32(p+0x4c)?==0 && (m.u32(p+0x48)?==0 || m.cstr(m.u32(p+0x48)?)?.is_empty())
            && m.u32(p+0x24)?==0 && images.iter().all(|path|!path.is_empty())
            && cycle_offsets.iter().flatten().all(|v|v.is_finite())
        {
            let fps=f(0x14)?;
            (fps.is_finite() && fps>0.).then_some(Uc1ButtonCycle{
                seconds_per_frame:1./fps,offsets:cycle_offsets,mirror_u:m.u32(p+0x1c)?>>24!=0,
            })
        }else{None};
        // This is the separate native single-frame pop route. Do not
        // apply ordinary standalone-button scale to arbitrary records.
        let uc1_pop = if dc.uc1 && uc1_first_back.is_some() && m.u32(p+0x4c)? >> 24 != 0 {
            let duration = f(0x50)?;
            let peak_scale = f(0x54)?;
            let sound = m.u32(p+0x48)?;
            let quick_button = sound != 0 && m.cstr(sound)? == "quick-button";
            (duration.is_finite() && duration > 0. && peak_scale.is_finite() && peak_scale > 0.)
                .then_some(Uc1ButtonPop { duration, peak_scale, quick_button })
        } else { None };
        let uc1_rank = native_order.get(&name).copied();
        let uc1_priority = if uc1_rank.is_some() { Some(m.u32(p+0x10)? as i32) } else { None };
        // c19ac opens the native catalog using the +0x2c SID, not the
        // adjacent debug/export key string at +0x28.
        let uc1_label=if uc1_rank.is_some() { Some(m.u32(p+0x2c)?).filter(|id|*id!=0) } else { None };
        out.insert(name, HudButton { rect: [f(0)?, f(4)?, f(8)?, f(12)?], text, text_offset: [f(0x30)?, f(0x34)?], color: [f(0x38)?, f(0x3c)?, f(0x40)?, f(0x44)?], images, uc1_first_back, uc1_cycle, uc1_pop, uc1_priority, uc1_rank, uc1_label });
    }
    ensure!(out.len() <= 4096, "HUD element count");
    Ok(out)
}

impl HudButton {
    /// be5e0–be678 compares every other live latch before submitting the
    /// card. This is inclusive overlap of authored (not animated) boxes
    /// and a strict signed priority comparison; equal priorities coexist.
    pub(crate) fn uc1_occluded_by(&self, other: &Self) -> bool {
        let (Some(priority), Some(other_priority)) = (self.uc1_priority, other.uc1_priority)
            else { return false; };
        if priority >= other_priority { return false; }
        let [x,y,w,h] = self.rect;
        let [ox,oy,ow,oh] = other.rect;
        x+w >= ox && y+h >= oy && ox+ow >= x && oy+oh >= y
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Uc1ButtonPop {
    duration: f32,
    peak_scale: f32,
    pub(crate) quick_button: bool,
}

/// The most recent sound survives a card's missing draw, unlike its pop
/// animation origin. bc7e8–bc7f8 compares native f32 seconds strictly > 5.
pub(crate) fn uc1_button_sound_ready(tick:i64, last:i64) -> bool {
    let seconds = |t| t as f32 * f32::from_bits(0x3b5a_740e);
    seconds(tick) - seconds(last) > 5.
}

#[test]
fn uc1_quick_button_prefers_strict_five_second_cooldown() {
    assert!(!uc1_button_sound_ready(1500,0));
    assert!(uc1_button_sound_ready(1501,0));
    assert!(!uc1_button_sound_ready(3600,2100));
    assert!(uc1_button_sound_ready(3601,2100));
}
impl Uc1ButtonPop {
    pub(crate) fn sample(self, began: i64, tick: i64) -> Uc1ButtonPopSample {
        let seconds = |ticks| ticks as f32 * f32::from_bits(0x3b5a_740e);
        let clock = seconds(tick);
        let elapsed = (clock - seconds(began)).max(0.);
        // bc810..bc884 / bc93c..bc988. This is an in→out sine
        // pulse around the documented stock box, not a persistent resize.
        let wave = if elapsed < self.duration {
            ((elapsed * std::f32::consts::PI) / self.duration).sin().clamp(0., 1.)
        } else { 0. };
        let scale = self.peak_scale.mul_add(wave, 1. - wave);
        let opacity = (elapsed / self.duration).min(1.);
        let back = ((clock * 4.).sin() as f64).mul_add(0.5, 0.5) as f32;
        Uc1ButtonPopSample { scale, foreground: opacity, background: opacity * back }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Uc1ButtonPopSample {
    scale: f32,
    pub(crate) foreground: f32,
    pub(crate) background: f32,
}
impl Uc1ButtonPopSample {
    pub(crate) fn centered_rect(self, authored: [f32; 4], offset: [f32; 2]) -> [f32; 4] {
        // c17dc..c1830 keeps the authored center, including frame offset.
        let [x,y,w,h] = authored;
        let position = |p: f32, size: f32, offset: f32| {
            (self.scale * size).mul_add(-0.5, size.mul_add(0.5, p + offset))
        };
        [position(x,w,offset[0]),position(y,h,offset[1]),w*self.scale,h*self.scale]
    }
}

#[derive(Clone,Debug,PartialEq)]
pub(crate) struct Uc1ButtonCycle {
    seconds_per_frame:f32,
    offsets:Vec<[f32;2]>,
    pub(crate) mirror_u:bool,
}
impl Uc1ButtonCycle {
    pub(crate) fn offset(&self,frame:usize)->[f32;2] { self.offsets[frame] }
}
#[derive(Clone,Copy,Default)]
pub(crate) struct Uc1ButtonClock {
    latest:Option<i64>,
    changed:f32,
    index:usize,
}
impl Uc1ButtonClock {
    pub(crate) fn frame(&mut self,cycle:&Uc1ButtonCycle,tick:i64)->usize {
        if self.latest==Some(tick) { return self.index; }
        let seconds=tick as f32*f32::from_bits(0x3b5a_740e);
        match self.latest {
            None => { self.changed=seconds;self.index=0; }
            Some(last) if last>tick => { self.changed=seconds;self.index=0; }
            Some(_) if seconds-self.changed>=cycle.seconds_per_frame=>{
                // BCUS98103 bc78c..bc7b4 advances at most one frame and
                // stores the current time, discarding any overshoot.
                self.index=(self.index+1)%cycle.offsets.len();self.changed=seconds;
            }
            Some(_) => (),
        }
        self.latest=Some(tick);
        self.index
    }
}

#[test]
fn uc1_button_clock_replays_one_authored_frame_per_render_sample() {
    let cycle=Uc1ButtonCycle{seconds_per_frame:1./30.,offsets:vec![[0.;2];4],mirror_u:false};
    let mut clock=Uc1ButtonClock::default();
    assert_eq!([0,6,10,10,150,161,172,179,180].map(|tick|clock.frame(&cycle,tick)),
        [0,0,1,1,2,3,0,0,0]);
    assert_eq!(clock.frame(&cycle,20),0,"new scene clock may go back");
}
pub(crate) const UC1_GATE_BUTTON: u32 = sid("*hud-triangle*");

/// UC1 bc6c0 converts the integer game clock at 300 ticks/second;
/// bc74c..bc784 runs the absolute four-radian/s sine. The ordinary
/// Triangle has +0x4c=0: its main tint opacity is always one, and
/// c1800→c18e4 applies that sine only to the back material.
pub(crate) fn uc1_triangle_back_alpha(now: f64) -> u8 {
    let t = overlay_tick(now) as f32 * (1. / 300.);
    let alpha = (t * 4.).sin().mul_add(0.5, 0.5);
    (alpha * 255.).round() as u8
}

/// Catalogue behind CF824/D45C4. The per-id records are not HUD buttons.
/// Timers are in seconds; lambda pointers are already relocated by Dc.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MessageDef {
    pub text: u32, flags: u32, duration: f32, delay: f32, period: f32,
    repetitions: i32, style: u32, min_display: f32, unconditional: bool, literal_triple: bool,
}
impl MessageDef {
    fn modal_button(self) -> Option<u32> {
        // Original D1AF0 pauses clocks for flags&1. D0E08 independently
        // maps +0x18's dismissal bits to the *rising* raw input word.
        // Only these two unconditional profiles have been verified. Timed
        // overlays, arbitrary callbacks and multi-lane arbitration differ.
        if !self.unconditional || self.duration != -1. || self.delay != 0.
            || self.period != 0. || self.repetitions != -1 || self.style != 0x22 {
            return None;
        }
        match self.flags {
            0x00800201 if self.min_display.is_finite() && self.min_display >= 0. => Some(crate::pad::SQUARE),
            0x00000101 if self.min_display == -1. => Some(crate::pad::CIRCLE),
            _ => None,
        }
    }
    /// Source-free single-player overlays. For the timed hint family,
    /// require all three literal-true callbacks and no extra +28 callback
    /// (22/100 installed records); do not run unknown script predicates.
    fn gameplay_overlay(self, id: u32) -> bool {
        let (expected, flags) = match id {
            0x107e80c9 => (4., 0),
            0x9625748a => (-1., 0),
            0x2a5ad5fc => (10000., 4),
            _ if self.literal_triple => (4., 4),
            _ => return false,
        };
        self.unconditional && self.duration == expected && self.flags == flags
            && self.delay == 0. && self.period == 0. && self.repetitions == -1
            && self.style == 0x22 && self.min_display == -1.
    }
}
pub(crate) fn message_defs(bytes: &[u8]) -> Result<HashMap<u32, MessageDef>> {
    let mut dc = Dc::default();
    dc.load(sid("message"),bytes)?;
    ensure!(!dc.uc1, "UC1 messages use their own Map and record layout");
    let p = *dc.symbols.get(&0xa8ffda9e).ok_or_else(||anyhow::anyhow!("message catalogue absent"))?;
    let m = &dc.mem;
    // UC3 (`messages.bin`) inserts a zero word at +0x18 and pads the
    // record to 0x40; the later fields keep their UC2 order.
    let (size, k) = if dc.uc3 { (0x40, 4) } else { (0x34, 0) };
    let (n,base)=(m.u32(p)?,m.u32(p+4)?);
    ensure!(n <= 4096, "too many message records");
    m.bytes(base,(n*size) as usize)?;
    let mut defs=HashMap::new();
    for i in 0..n {
        let r=base+i*size;
        let mut unconditional=true;
        let mut literal_triple=m.u32(r+k+0x28)?==0;
        for o in [0x1c,0x20,0x24] {
            let cb=m.u32(r+k+o)?;
            literal_triple &= cb!=0;
            if cb!=0 {
                let code=m.u32(cb)?;
                unconditional &= m.type_of(cb)? == crate::dc::TYPE_SCRIPT_LAMBDA
                    && m.bytes(code,8)? == [0x0c,0,0xff,0xff,0,0,0,0];
            }
        }
        defs.insert(m.u32(r)?,MessageDef{text:m.u32(r+4)?,duration:m.f32(r+8)?,
            delay:m.f32(r+12)?,period:m.f32(r+16)?,repetitions:m.u32(r+20)? as i32,
            flags:m.u32(r+k+24)?,style:m.u32(r+k+44)?,min_display:m.f32(r+k+48)?,unconditional,
            literal_triple:literal_triple && unconditional});
    }
    Ok(defs)
}
/// D0448@D07A8 suppresses an authored zero / SID("none") unless
/// the live +24 override is nonzero. An explicit "none" override is
/// itself still a catalog query, and a missing nonzero override never
/// falls back to the definition's key. Zero here means no text lane;
/// it does not retire or unblock the modal owner.
fn message_text_key(authored: u32, override_key: u32) -> u32 {
    if override_key != 0 {
        override_key
    } else if authored == 0xf114_b39d {
        0
    } else {
        authored
    }
}

#[derive(Clone, Copy)]
struct Overlay {
    id: u32,
    text: u32,
    overridden: bool,
    alpha: f32,
}

pub(crate) fn overlay_tick(game: f64) -> i64 {
    (game * 300.).round() as i64
}

#[derive(Default)]
pub(crate) struct RegisteredMessages {
    pub defs: HashMap<u32,MessageDef>,
    overlays: [Option<Overlay>; 8],
    overlay_starts: [i64; 8],
    last_overlay_tick: Option<i64>,
    active: Option<(u32,u32,f64,bool)>, // id, resolved text, real clock, latched press
}
impl RegisteredMessages {
    pub fn show(&mut self,id:u32,text:u32,now:f64)->bool {
        let Some(&def)=self.defs.get(&id).filter(|d|d.modal_button().is_some()) else{return false};
        self.active=Some((id,message_text_key(def.text,text),now,false));
        true
    }
    pub fn show_overlay(&mut self, id: u32, text: u32, game: f64) -> bool {
        let Some(&def) = self.defs.get(&id).filter(|d| d.gameplay_overlay(id)) else {
            return false;
        };
        let now = overlay_tick(game);
        self.last_overlay_tick.get_or_insert(now);
        // D45C4 only keeps +2c (opacity) if the same non-overridden row
        // was at the front. D2E18 compacts the pointers, NOT the clocks;
        // then nulls duplicates and shifts both eight-slot arrays right.
        let alpha = self.overlays[0].filter(|o| o.id == id && !o.overridden)
            .map_or(0., |o| o.alpha);
        let mut to = 0;
        for from in 0..self.overlays.len() {
            if let Some(row) = self.overlays[from].take() {
                self.overlays[to] = (row.id != id).then_some(row);
                to += 1;
            }
        }
        self.overlays.rotate_right(1);
        self.overlay_starts.rotate_right(1);
        self.overlays[0] = Some(Overlay {
            id, alpha, overridden: text != 0, text: message_text_key(def.text,text),
        });
        self.overlay_starts[0] = now;
        true
    }
    /// Single-player, source-free messages only. D1AF0 expires the whole
    /// queue in game time. D0448's +125 gate advances the first eligible
    /// card's alpha only. A suppressed frame still consumes elapsed time.
    pub fn update_overlays(&mut self, game: f64, profile: Option<(bool, u32)>) -> Option<(u32,u8)> {
        let now = overlay_tick(game);
        let delta = now.saturating_sub(self.last_overlay_tick.replace(now).unwrap_or(now)).max(0);
        let mut result = None;
        for (slot, &start) in self.overlays.iter_mut().zip(&self.overlay_starts) {
            let Some(row) = slot.as_mut() else { continue };
            let Some(def) = self.defs.get(&row.id) else { continue };
            let age = now.saturating_sub(start);
            if def.duration > 0. && age >= overlay_tick(f64::from(def.duration)) {
                *slot = None;
                continue;
            }
            let Some((hints, difficulty)) = profile else { continue };
            if result.is_some() || age < 0 || (def.flags & 4 != 0 && (!hints || difficulty == 4)) {
                continue;
            }
            row.alpha = (row.alpha + delta as f32 * (1. / 75.)).min(1.);
            result = Some((row.text, (row.alpha * 255.) as u8));
        }
        result
    }
    #[cfg(test)]
    pub fn visible_overlay(&mut self, game: f64, hints: bool, difficulty: u32) -> Option<(u32,u8)> {
        self.update_overlays(game, Some((hints, difficulty)))
    }
    pub fn hide(&mut self,id:u32) {
        for slot in &mut self.overlays {
            if slot.is_some_and(|row| row.id == id) { *slot = None; }
        }
        if self.active.is_some_and(|c|c.0==id){self.active=None;}
    }
    pub fn clear(&mut self) {
        self.active = None;
        self.overlays.fill(None);
        self.overlay_starts.fill(0);
        self.last_overlay_tick = None;
    }
    pub fn visible(&self,real:f64)->Option<(u32,u8)> {
        let (_,text,at,_)=self.active?;
        // D0448 adds frame_delta_300Hz * 1/75 to alpha. RGB is E0E0E0.
        Some((text,((real-at)*4.*255.).clamp(0.,255.) as u8))
    }
    pub fn step(&mut self,real:f64,pressed:u32)->bool {
        let Some((id,_,at,latched))=self.active.as_mut() else{return false;};
        // D0E08: flag 0x100 → raw 0x80 (Circle); 0x200 → raw 0x40 (Square). Pad[0]+94
        // at manager+0x780+0x94 is the rising edge, NOT the held word +9C.
        // D1AF0 latches early presses; removes at/after the row's +30 limit.
        let Some(button)=self.defs[id].modal_button() else{return false};
        *latched |= pressed & button != 0;
        if *latched && real-*at>=f64::from(self.defs[id].min_display){self.active=None;}
        true
    }
}

#[cfg(test)]
mod overlay_tests {
    use super::*;

    fn hint() -> MessageDef {
        MessageDef {
            text: 1, flags: 4, duration: 4., delay: 0., period: 0., repetitions: -1,
            style: 0x22, min_display: -1., unconditional: true, literal_triple: true,
        }
    }

    #[test]
    fn authored_no_text_not_the_same_as_an_explicit_override() {
        for base in [0, crate::dc::sid("none")] {
            assert_eq!(message_text_key(base, 0), 0);
            assert_eq!(message_text_key(base, 123), 123);
            assert_eq!(message_text_key(base, crate::dc::sid("none")), 0xf114_b39d);
        }
        assert_eq!(message_text_key(543, 0), 543);
        // The text lane being absent must not dismiss a modal prompt.
        let mut rows = RegisteredMessages::default();
        rows.defs.insert(1, MessageDef { text: crate::dc::sid("none"),
            flags: 0x800201, duration: -1., min_display: 0., ..hint() });
        assert!(rows.show(1, 0, 8.));
        assert_eq!(rows.visible(8.5), Some((0,255)));
        assert!(rows.step(8.5, 0) && rows.visible(8.5).is_some());
        assert!(rows.step(8.5, crate::pad::SQUARE));
        assert!(rows.visible(8.5).is_none());
    }

    #[test]
    fn bounded_pointer_order_and_slot_clocks_match_registration_probe() {
        let mut rows = RegisteredMessages::default();
        for id in 1..=9 {
            rows.defs.insert(id, hint());
        }
        for (tick, n) in [0,1,2,1,3,4,5,6,7,8].into_iter().enumerate() {
            let now = (4000 + tick) as f64 / 300.;
            assert!(rows.show_overlay(n+1, 0, now));
            let order = rows.overlays.map(|row| row.map_or(-1, |r| r.id as i32 - 1));
            match tick {
                3 => assert_eq!(order, [1,2,-1,0,-1,-1,-1,-1]),
                4 => {
                    assert_eq!(order, [3,1,2,0,-1,-1,-1,-1]);
                    assert_eq!(rows.overlay_starts, [4004,4003,4002,4001,4000,0,0,0]);
                }
                9 => assert_eq!(order, [8,7,6,5,4,3,1,2]),
                _ => {}
            }
        }
        rows.clear();
        assert_eq!(rows.update_overlays(100., Some((true, 2))), None);
    }

    #[test]
    fn restricted_profile_rejects_near_matches_and_keeps_hidden_time_separate() {
        let mut rows = RegisteredMessages::default();
        for bad in [
            MessageDef { literal_triple: false, ..hint() },
            MessageDef { unconditional: false, ..hint() },
            MessageDef { flags: 0, ..hint() },
            MessageDef { duration: 0., ..hint() },
            MessageDef { period: 1., ..hint() },
            MessageDef { style: 0x24, ..hint() },
        ] {
            rows.defs.insert(1, bad);
            assert!(!rows.show_overlay(1, 0, 0.));
        }
        rows.defs.insert(1, hint());
        assert!(rows.show_overlay(1, 0, 0.));
        assert_eq!(rows.update_overlays(1., None), None);
        assert_eq!(rows.visible_overlay(1. + 1./300., true, 2), Some((1, 3)));
        assert_eq!(rows.visible_overlay(1.25, true, 2), Some((1, 255)));
        assert!(rows.show_overlay(1, 123, 1.25));
        assert_eq!(rows.visible_overlay(1.25, true, 2), Some((123, 255)));
        assert!(rows.show_overlay(1, 0, 1.25));
        assert_eq!(rows.visible_overlay(1.25, true, 2), Some((1, 0)));
        assert_eq!(rows.update_overlays(5.25, None), None);
        assert!(rows.overlays.iter().all(Option::is_none));
    }
}

/// HUD material names (lowercase, `…/default`) → pass-0 colour and mask
/// texture IDs of a package's `MATERIAL_TABLE_1` (+0xc count, +0x20
/// record pointers).
pub fn materials(p: &crate::mesh::Loaded, directory: &crate::package::Directory) -> Result<HashMap<String, (u32, Option<u32>)>> {
    let mut out = HashMap::new();
    for item in directory.items.iter().filter(|i| i.kind == "MATERIAL_TABLE_1") {
        let payload = item.payload_offset as usize;
        let count = p.u32(payload + 0xc)? as usize;
        ensure!(count <= 4096, "HUD material count");
        let array = p.ptr(payload + 0x20)?;
        for i in 0..count {
            let Ok(m) = p.ptr(array + 4 * i) else { continue };
            let Ok(material) = crate::mesh::material(p, m) else { continue };
            if let Some(&color) = material.samplers.first() {
                out.insert(material.name.to_lowercase(), (color, material.samplers.get(1).copied()));
            }
        }
    }
    Ok(out)
}

/// Per-frame producer for HudManager bit 0x10 (PPU 0x51a4d0). Ordinary ammo
/// has no independent fade: the weapon controller (0x6c0210) requests it
/// while a firearm is actually drawn. Grenade action is the separate timed
/// path. Menu/script requests are masks, not emptying the inventory.
#[derive(Debug, Default)]
pub(crate) struct AmmoRequest {
    grenade_until: Option<f64>,
}
impl AmmoRequest {
    pub(crate) fn grenade_active(&mut self, now: f64) { self.grenade_until = Some(now + 2.0); }
    pub(crate) fn visible(&self, now: f64, drawn: bool, suppressed: bool) -> bool {
        !suppressed && (drawn || self.grenade_until.is_some_and(|t| now < t))
    }
}

/// Native 0x8b2b78 writes (u, 1-v) for every submitted quad, including
/// button images (8a1c20 -> 8a2ce8 -> 8b3328/8b32d0) and ammunition.
/// Apply this only to callers known to use that path; the 2D canvas itself
/// displays top-first RGBA and screen rectangles stay unchanged.
pub(crate) fn retail_quad_uv(image: &mut crysirror_image::ImageSurface) {
    let stride = image.width as usize * 4;
    if stride == 0 { return; }
    for y in 0..image.height as usize / 2 {
        let hi = (image.height as usize - 1 - y) * stride;
        let (top, bottom) = image.rgba.split_at_mut(hi);
        top[y*stride..(y+1)*stride].swap_with_slice(&mut bottom[..stride]);
    }
}

/// The host layer requires increasing image UV intervals. For stock U1→U0
/// draws, mirror the cached RGBA composite after its color/mask merge. This
/// leaves screen geometry, source channel layout and blend order unchanged.
pub(crate) fn uc1_mirror_button_u(image: &mut crysirror_image::ImageSurface) {
    let width = image.width as usize;
    if width == 0 { return; }
    for row in image.rgba.chunks_exact_mut(width * 4) {
        row.as_chunks_mut::<4>().0.reverse();
    }
}

#[test]
fn uc1_mirrored_button_reverses_u_and_preserves_rgba_and_row_boundaries() {
    let pixels = [
        [1,2,3,4],[5,6,7,8],[9,10,11,12],
        [13,14,15,16],[17,18,19,20],[21,22,23,24],
    ];
    let mut image = crysirror_image::ImageSurface {
        width:3,height:2,rgba:pixels.into_iter().flatten().collect(),
    };
    retail_quad_uv(&mut image);
    uc1_mirror_button_u(&mut image);
    assert_eq!(image.rgba, pixels.into_iter().rev().flatten().collect::<Vec<_>>());
}

/// Normal (HUD mask 4) stationary base draw of 0x8b4b18. Other HUD
/// elements (scope overlays, animated accuracy bars) have distinct draws.
#[derive(Clone,Debug)]
pub(crate) struct Reticle {
    pub(crate) layers:[String;2], // authored shadow, then authored color
    size:[f32;2],
    y:f32,
}
impl Reticle {
    pub(crate) fn command(&self,id:u32,asset:String,screen:[u32;2])->serde_json::Value {
        let units=[screen[0] as f32/1280.,screen[1] as f32/720.];
        let [w,h]=std::array::from_fn(|i|(units[i]*self.size[i]).round() as i32);
        let rect=[(screen[0] as i32-w)/2,((screen[1] as f32-h as f32)*0.5+self.y*units[1]).round() as i32,w,h];
        serde_json::json!({"op":"put","layer":{"id":id,"rect":rect,"paint":{"kind":"image","asset":asset}}})
    }
}
pub(crate) fn reticles(bytes:&[u8])->Result<HashMap<u32,Reticle>> {
    let mut dc=Dc::default(); dc.load(sid("hud-settings"),bytes)?;
    let mut out=HashMap::new();
    let Some(&s)=dc.symbols.get(&sid("*hud-settings*")) else {return Ok(out)};
    let r=dc.mem.u32(s+36)?;
    ensure!(dc.mem.type_of(r)?==sid("hud-reticle"),"hud-reticle settings type");
    let y=dc.mem.f32(r+32)?;
    let mut p=dc.mem.u32(r+36)?;
    let mut seen=std::collections::HashSet::new();
    while p!=0 {
        ensure!(seen.len()<256 && seen.insert(p),"circular reticle profiles");
        let weapon=dc.mem.u32(p+4)?;
        // The script wrapper sets input f1/f2/f3 to one. This gives
        // scale=(profile.scale-1)*1+1 for the non-scope branch.
        let scale=dc.mem.f32(p+92)?;
        let size=[dc.mem.f32(p+64)?*scale,dc.mem.f32(p+68)?*scale];
        let shadow=dc.mem.cstr(dc.mem.u32(p+12)?)?;let main=dc.mem.cstr(dc.mem.u32(p+8)?)?;
        if !shadow.is_empty()&&!main.is_empty()&&size.iter().all(|x|x.is_finite()&&*x>0.) {
            out.insert(weapon,Reticle {layers:[shadow,main],size,y});
        }
        p=dc.mem.u32(p+144)?;
    }
    Ok(out)
}

/// Retail hud-ammo (settings + 0x20). 0x8b48f0 reads the three materials
/// per weapon, walking the +0xc0 link. 0x8b6d88 places them in HUD units.
#[derive(Clone, Debug)]
pub(crate) struct AmmoPanel {
    background: String,
    gun: String,
    bullet: String,
    bg_rect: [f32; 4],
    bg_color: [f32; 4],
    gun_rect: [f32; 4],
    gun_color: [f32; 4],
    bullet_origin: [f32; 2],
    normal: [f32; 3],
    chamber: [f32; 4],
    bullet_color: [f32; 4],
    number: AmmoNumberStyle,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct AmmoNumberStyle {
    pub origin: [f32; 2],
    pub scale: f32,
    normal: [u8; 4],
}
impl AmmoNumberStyle {
    /// 51A4D0 publishes one total and one eligibility bit for the same
    /// weapon. 8A27B4 keeps that total separate from loaded and slot count.
    pub(super) fn state(
        self,
        loaded: u32,
        capacity: u32,
        total: i32,
        limit: i32,
    ) -> Option<(u32, [u8; 4])> {
        let total = u32::try_from(total).ok()?;
        // Only the ordinary, unscaled branch; larger-count and special
        // dual/secondary branches use a different native slot policy.
        if !(1..=50).contains(&capacity)
            || total < loaded || loaded > capacity
            || loaded > i16::MAX as u32 || total - loaded > i16::MAX as u32
        {
            return None;
        }
        let threshold = u32::try_from(limit).ok().filter(|&n| n != 0).unwrap_or(capacity);
        // 8B83F8 -> 8B82AC@8B83AC initializes this red vector; it is zero
        // in a cold PPU probe that omits the initializer.
        Some((total, if total < threshold { [255, 0, 0, 255] } else { self.normal }))
    }
}

pub(crate) struct AmmoQuad<'a> {
    pub(crate) material: &'a str,
    pub(crate) rect: [i32;4],
    pub(crate) color: [u8;4],
}
impl AmmoPanel {
    pub(super) fn number_style(&self) -> AmmoNumberStyle {
        self.number
    }

    pub(crate) fn quads(&self, loaded:u32, capacity:u32)->Vec<AmmoQuad<'_>> {
        let quad=|material,rect:[f32;4],color:[f32;4],f:f32| AmmoQuad {material,
            rect:rect.map(|n|n.round() as i32),color:color.map(|k|(255. * k.clamp(0.,1.) * f).round() as u8)};
        let mut q=vec![quad(&self.background,self.bg_rect,self.bg_color,1.),quad(&self.gun,self.gun_rect,self.gun_color,1.)];
        let [mut x,y]=self.bullet_origin;
        // The last loaded round, not the last slot, uses a separate enlarged
        // size, advance, and vertical offset. Unloaded slots use half intensity.
        for i in 0..capacity.min(256) {
            let (w,h,step,dy)=if i+1==loaded {(self.chamber[0],self.chamber[1],self.chamber[2],self.chamber[3])}
                else {(self.normal[0],self.normal[1],self.normal[2],0.)};
            q.push(quad(&self.bullet,[x,y+dy,w,h],self.bullet_color,if i<loaded {1.}else{0.5}));
            x+=step;
        }
        q
    }
}
pub(crate) fn ammo_panels(bytes:&[u8])->Result<HashMap<u32,AmmoPanel>> {
    let mut dc=Dc::default();dc.load(sid("hud-settings"),bytes)?;let m=&dc.mem;let mut out=HashMap::new();
    let Some(&root)=dc.symbols.get(&sid("*hud-settings*")) else{return Ok(out)};
    let s=m.u32(root+32)?;ensure!(m.type_of(s)?==sid("hud-ammo"),"hud-ammo type");
    let x=m.f32(s)?;let y=m.f32(s+4)?+m.f32(s+8)?;
    let color=|p:u32|->Result<[f32;4]>{Ok([m.f32(p)?,m.f32(p+4)?,m.f32(p+8)?,m.f32(p+12)?])};
    let path=|p:u32|->Result<String>{let a=m.u32(p)?;Ok(if a!=0{m.cstr(a)?.to_ascii_lowercase()}else{String::new()})};
    // 8B6D88@8B7990: panel-wide number placement and full tint are
    // independent of the individual weapon icon's position or colours.
    let number = AmmoNumberStyle {
        origin: [x + m.f32(s + 44)?, y + (m.f32(s + 20)? + m.f32(s + 48)?)],
        scale: m.f32(s + 24)?,
        normal: color(s + 28)?.map(|v| (v.clamp(0., 1.) * 255.) as u8),
    };
    ensure!(number.scale.is_finite() && number.scale > 0. && number.origin.iter().all(|v| v.is_finite()),
        "invalid HUD number placement");
    let mut seen=std::collections::HashSet::new();let mut p=m.u32(s+68)?;
    while p!=0{
        ensure!(seen.len()<256 && seen.insert(p),"cyclic hud-ammo weapon list");
        let f=|o|m.f32(p+o);let bg_color=color(p+28)?;let gun_color=color(p+60)?;
        out.insert(m.u32(p+4)?,AmmoPanel {
            background:path(p+8)?,gun:path(p+140)?,bullet:path(p+144)?,
            bg_rect:[x+f(20)?,y+f(24)?,f(12)?,f(16)?],bg_color,
            gun_rect:[x+m.f32(s+52)?+f(156)?,y+f(160)?,f(148)?,f(152)?],gun_color,
            bullet_origin:[x+m.f32(s+56)?,m.f32(s+4)?+m.f32(s+12)?+m.f32(s+60)?],
            normal:[f(164)?,f(168)?,f(172)?],chamber:[f(176)?,f(180)?,f(184)?,f(188)?],bullet_color:color(p+76)?,number,
        });
        p=m.u32(p+192)?;
    }
    Ok(out)
}

/// The PS3 UC1 catalog is not the UC2 inline MessageDef array.
/// The symbol holds the Map pointer; 0xf5a20 dereferences it and 0x52410
/// binary-searches 12-byte (name, id, value) entries. Preserve unfamiliar
/// serialized fields rather than assigning them UC2 meanings.
#[derive(Clone, Debug, PartialEq)]
pub struct Uc1MessageDef {
    pub name: String,
    pub text: u32,
    pub duration: f32,
    pub style: u32,
    pub flags: u32,
    pub remaining: i32,
    pub callback: [u32; 2],
    pub original: [u32; 15],
    unconditional: bool,
    jungle_cover_gate: bool,
    temple_climb_gate: bool,
}

pub(crate) const UC1_MOVIE_SUBTITLE_PROMPT: u32 = sid("subtitles-toggle");
pub(crate) const UC1_MOVIE_FEEDBACK_ON: u32 = sid("subtitles-on");
pub(crate) const UC1_MOVIE_FEEDBACK_OFF: u32 = sid("subtitles-off");

pub(crate) fn uc1_movie_feedback(id: u32) -> bool {
    matches!(id, UC1_MOVIE_FEEDBACK_ON | UC1_MOVIE_FEEDBACK_OFF | UC1_MOVIE_SUBTITLE_PROMPT)
}

pub(crate) const UC1_JUNGLE_COVER_HINT: u32 = sid("hint-circle-cover-jungle-a-1");
pub(crate) const UC1_TEMPLE_CLIMB_HINT: u32 = sid("hint-x-climb-temp");

pub(crate) fn uc1_message_defs(
    module: &crate::dc::Module, m: &crate::dc::Memory,
) -> Result<HashMap<u32, Uc1MessageDef>> {
    let within = |address: u32, size: u32| -> Result<()> {
        ensure!(address.checked_sub(module.base).and_then(|o| o.checked_add(size))
            .is_some_and(|end| end <= module.len), "UC1 message outside module");
        Ok(())
    };
    let mut defs = HashMap::new();
    let &(_, symbol) = module.entries.iter().find(|(id, _)| *id == sid("*messages*"))
        .ok_or_else(|| anyhow::anyhow!("UC1 message catalogue absent"))?;
    within(symbol, 4)?;
    let map = m.u32(symbol)?;
    within(map.checked_sub(4).ok_or_else(|| anyhow::anyhow!("UC1 message Map tag"))?, 12)?;
    ensure!(m.u32(map - 4)? == sid("Map"), "UC1 message Map type");
    let (count, table) = (m.u32(map)?, m.u32(map+4)?);
    ensure!(count <= 4096, "UC1 message count");
    within(table, count * 12)?;
    let mut previous = None;
    for i in 0..count {
        let p = table + 12 * i;
        let (name, id, address) = (m.u32(p)?, m.u32(p+4)?, m.u32(p+8)?);
        within(name, 1)?;
        let name = m.cstr(name)?;
        ensure!(sid(&name) == id && previous.is_none_or(|prev| id > prev),
            "unsorted or mismatched UC1 message key");
        previous = Some(id);
        let class = address.checked_sub(4).ok_or_else(|| anyhow::anyhow!("UC1 message class"))?;
        within(class, 64)?;
        ensure!(m.u32(class)? == sid("Message"), "UC1 message record class");
        let mut original = [0; 15];
        for (j, word) in original.iter_mut().enumerate() {
            *word = m.u32(address + j as u32 * 4)?;
        }
        // 0xf5aa4 passes +0x24 to the ScriptLambda evaluator; +0x28
        // is a separate typed lambda; do not treat either as unconditional.
        let callback = [original[9], original[10]];
        let mut unconditional = true;
        for lambda in callback.into_iter().filter(|a| *a != 0) {
            within(lambda, 4)?;
            ensure!(m.type_of(lambda)? == crate::dc::TYPE_SCRIPT_LAMBDA,
                "UC1 message callback type");
            let code = m.u32(lambda)?;
            within(code, 8)?;
            unconditional &= m.bytes(code, 8)? == [0x0c, 0, 0xff, 0xff, 0, 0, 0, 0];
        }
        let task_gate = if matches!(id, UC1_JUNGLE_COVER_HINT | UC1_TEMPLE_CLIMB_HINT)
            && callback.into_iter().all(|p| p != 0)
        {
            // 0xf5aa4 evaluates +0x24 before spending a use. The same
            // predicate is evaluated every draw at 0xf6918. Attest
            // the full original callback, not just its exported name.
            let code = m.u32(callback[0])?;
            let statics = m.u32(callback[0] + 4)?;
            within(code, 48)?;
            within(statics, 12)?;
            const CODE: [u32; 12] = [
                0x16004000, 0x0c010000, 0x09010100, 0x15010100, 0x0c020100, 0x09020200,
                0x0c030200, 0x09030300, 0x16400200, 0x16410300, 0x1b010102, 0x00010100,
            ];
            let code_matches = CODE.into_iter().enumerate().all(|(i, word)|
                m.u32(code + 4 * i as u32).ok() == Some(word));
            let (chapter, task) = if id == UC1_JUNGLE_COVER_HINT { ("jungle-a-1", "encounter-1") }
                else { ("temple-0", "temple-found") };
            code_matches && m.u32(statics)? == sid("task-active?")
                && m.u32(statics + 4)? == sid(chapter)
                && m.u32(statics + 8)? == sid(task)
                && m.bytes(m.u32(callback[1])?, 8)? == [0x0c, 0, 0xff, 0xff, 0, 0, 0, 0]
        } else { false };
        defs.insert(id, Uc1MessageDef {
            name,
            text: original[0],
            duration: f32::from_bits(original[1]),
            style: original[3],
            flags: original[4],
            remaining: original[6] as i32,
            callback,
            original,
            unconditional,
            jungle_cover_gate: task_gate && id == UC1_JUNGLE_COVER_HINT,
            temple_climb_gate: task_gate && id == UC1_TEMPLE_CLIMB_HINT,
        });
    }
    Ok(defs)
}

#[cfg(test)]
#[test]
#[ignore = "uses the owner-installed UC1 retail DC folder"]
fn uc1_stock_message_records_resolve_without_using_uc2_layout() -> Result<()> {
    let root = std::env::var_os("ND_UC1_MAIN").ok_or_else(|| anyhow::anyhow!("set ND_UC1_MAIN"))?;
    let bytes = std::fs::read(std::path::Path::new(&root).join("dc1/message.bin"))?;
    let mut dc = Dc::default();
    let module = dc.load(sid("message"), &bytes)?.clone();
    assert!(dc.uc1);
    let messages = uc1_message_defs(&module, &dc.mem)?;
    assert_eq!(messages.len(), 135);
    let mut feedback = Uc1Messages { defs: messages.clone(), ..Default::default() };
    for (id, text) in [(UC1_MOVIE_FEEDBACK_ON, 0x040b_89ec), (UC1_MOVIE_FEEDBACK_OFF, 0xbcc5_e44b)] {
        let row = &messages[&id];
        assert_eq!((row.text, row.duration, row.flags, row.remaining), (text, 2., 0x0090_0000, -1));
        assert!(feedback.submit(id, 0., false));
        assert_eq!(feedback.eligible(1.99, false, false, true).first(), Some(&(id, text)));
        assert!(feedback.eligible(2., false, false, true).is_empty());
    }
    assert_eq!(messages[&UC1_MOVIE_SUBTITLE_PROMPT].original[7], 29f32.to_bits());
    assert!(feedback.submit(UC1_MOVIE_SUBTITLE_PROMPT, 0., false));
    assert!(feedback.eligible(28.99, false, false, true).is_empty());
    assert_eq!(feedback.eligible(29., false, false, true), [(UC1_MOVIE_SUBTITLE_PROMPT, 0x35ab_04f9)]);
    feedback.clear_movie_subtitle_rows();
    assert!(feedback.eligible(29.5, false, false, true).is_empty(), "no prompt can outlive movie ownership");
    assert!(feedback.submit(UC1_MOVIE_SUBTITLE_PROMPT, 100., false));
    assert!(feedback.eligible(131., false, false, true).is_empty(), "fixed duration after authored delay");
    let (cover, tree) = (&messages[&sid("hint-circle-cover-jungle-a-1")], &messages[&sid("jungle-a-1-climb")]);
    assert_eq!((cover.text, cover.duration, cover.flags, cover.remaining), (0x9e52a078, 5., 0x4008, 1));
    assert_eq!((tree.text, tree.duration, tree.flags, tree.original[11]), (sid("none"), 10000., 0x800018, 0x277d8241));
    assert!(cover.callback.iter().all(|&lambda| lambda != 0));
    assert!(cover.jungle_cover_gate);
    assert!(!messages.contains_key(&sid("absent")));
    let mut queue = Uc1Messages { defs: messages, ..Default::default() };
    assert!(!queue.submit(UC1_JUNGLE_COVER_HINT, 1., false));
    assert!(queue.submit(UC1_JUNGLE_COVER_HINT, 1., true));
    assert_eq!(queue.eligible(5.996, true, false, true), [(UC1_JUNGLE_COVER_HINT, 0x9e52_a078)]);
    assert!(queue.eligible(6., true, false, true).is_empty());
    assert!(!queue.submit(UC1_JUNGLE_COVER_HINT, 6.1, true));

    let mut admitted = [0; 4];
    let mut variants = [None; 4];
    for (&id, def) in &queue.defs {
        // The four positive-duration buckets exclude movie and one-draw
        // records; their distinct dispatch rules are checked separately.
        if !uc1_movie_feedback(id) && !def.stock_one_draw_text() && !def.temple_jump_text()
            && def.timed_text(false)
        {
            let index = [1.5, 4., 5., 10.].into_iter().position(|v| v == def.duration).unwrap();
            admitted[index] += 1;
            if variants[index].is_none() || variants[index].is_some_and(|old: (u32, u32)| id < old.0) {
                variants[index] = Some((id, def.text));
            }
        }
    }
    assert_eq!(admitted, [3, 21, 2, 3]);
    for (i, (variant, duration)) in variants.into_iter().zip([1.5, 4., 5., 10.]).enumerate() {
        let (id, text) = variant.ok_or_else(|| anyhow::anyhow!("stock timed variant"))?;
        let start = 10. + 20. * i as f64;
        assert!(queue.submit(id, start, false));
        assert_eq!(queue.eligible(start + duration - 0.004, false, false, true), [(id, text)]);
        assert!(queue.eligible(start + duration, false, false, true).is_empty());
    }
    let mut counts = [0; 2];
    for def in queue.defs.values() {
        match (def.original[5] as i32, def.remaining) {
            (-1, 1) => counts[0] += 1,
            (5, 1) => counts[1] += 1,
            (authored, serialized) => assert_eq!(authored, serialized),
        }
    }
    assert_eq!(counts, [86, 1], "original boot copies the authored quota, not the archived live slot");
    queue.restore_native_use_limits();
    let jump = sid("hint-x-climb");
    let roll = sid("hint-roll");
    assert_eq!(queue.remaining[&sid("hint-rehint-big-brutal")], 5);
    assert_eq!(queue.remaining[&jump], -1);
    assert_eq!(queue.remaining[&roll], 1);
    assert!(queue.submit(jump, 100., false));
    assert!(queue.submit(roll, 100., false));
    assert!(queue.eligible(104., false, false, true).is_empty());
    assert!(queue.submit(jump, 105., false), "the native boot made this ordinary hint reusable");
    assert!(!queue.submit(roll, 105., false), "a truly one-use cue stays one-use");
    queue.kill(jump);
    assert!(!queue.submit(jump, 106., false));
    queue.restore_native_use_limits();
    assert!(queue.submit(jump, 107., false), "native boot also clears the retired bit");
    assert!(queue.submit(roll, 107., false), "a new campaign restores the one authored use");
    queue.complete_stock_message_draw(roll);
    assert_eq!(queue.eligible(108., false, false, true).len(), 2,
        "ordinary timed messages survive draw dispatches");
    assert!(queue.eligible(112., false, false, true).is_empty());
    for (offset, (name, key)) in [
        ("hint-edge-dyno-jumping", 0xae5e_36a1),
        ("hint-180-jump", 0x7457_ecdf),
        ("hint-circle-grab-edge", 0xdb51_eaab),
    ].into_iter().enumerate() {
        let id = sid(name);
        let start = 120. + 20. * offset as f64;
        assert!(queue.submit(id, start, false));
        assert_eq!(queue.eligible(start + 12., false, false, true), [(id, key)]);
        assert_eq!(queue.eligible(start + 13., false, false, true), [(id, key)],
            "an eligible but blocked stock zero-duration record remains queued");
        queue.complete_stock_message_draw(id);
        assert!(queue.eligible(start + 14., false, false, true).is_empty(),
            "the original removes this record after the owner dispatches its draw");
    }

    Ok(())
}

/// A conservative lane of the retail message manager. UC1 stores mutable
/// use counts in its records and a separate eight-entry request array
/// (0xf5ad4-0xf5b70). Since 0x1884b0 always returns void, queue admission
/// and actual display cannot be inferred from a successful native call.
#[derive(Default)]
pub(crate) struct Uc1Messages {
    pub(crate) defs: HashMap<u32, Uc1MessageDef>,
    remaining: HashMap<u32, i32>,
    hidden: std::collections::HashSet<u32>,
    retired: std::collections::HashSet<u32>,
    queued: Vec<Uc1QueuedMessage>,
}
#[derive(Clone, Copy)]
struct Uc1QueuedMessage {
    id: u32,
    tick: i64,
}
impl Uc1MessageDef {
    fn movie_subtitle_prompt(&self) -> bool {
        self.name == "subtitles-toggle" && self.text == 0x35ab_04f9
            && self.original[7] == 29f32.to_bits() && self.duration == 2.
            && self.flags == 0x0090_0000 && self.unconditional && self.remaining == -1
    }

    fn stock_one_draw_text(&self) -> bool {
        self.duration == 0. && self.flags == 0 && self.style == 0x22
            && ((self.unconditional && matches!((self.name.as_str(), self.text),
                ("hint-edge-dyno-jumping", 0xae5e_36a1)
                | ("hint-180-jump", 0x7457_ecdf)
                | ("hint-circle-grab-edge", 0xdb51_eaab)))
                || (self.temple_climb_gate && self.name == "hint-x-climb-temp"
                    && self.text == 0x5939_6e27 && self.original[5] == u32::MAX))
    }

    fn temple_jump_text(&self) -> bool {
        // The two retail Temple 0A contact rows carry an additional
        // 1.5 at +0x8. The plain queue/display path still uses +0x4
        // (F6A70) for the 3.5-second deadline, not +0x8 for a delay.
        self.unconditional && self.flags == 0 && self.duration == 3.5 && self.remaining == 1
            && self.original[2] == 1.5f32.to_bits() && self.text == 0x7c61_b466
            && matches!(self.name.as_str(), "hint-x-jump-temple-1" | "hint-x-jump-temple")
    }

    fn timed_text(&self, conditional_active: bool) -> bool {
        // The plain line at 0xf6a70 reads the authored duration
        // field, not a four-second constant. Zero is a separate
        // one-draw branch; admit only the concrete records below.
        let plain = self.unconditional && self.flags == 0
            && matches!(self.duration, 1.5 | 4. | 5. | 10.);
        let cover = self.jungle_cover_gate && self.flags == 0x4008 && self.duration == 5.
            && self.text == 0x9e52_a078 && self.remaining == 1 && conditional_active;
        // BCUS98103 FC104..FC134 chooses these two Message defs by ID.
        // Other 2-second or flagged rows do not inherit this admission.
        let feedback = self.unconditional && self.flags == 0x0090_0000
            && self.duration == 2. && self.remaining == -1
            && matches!((self.name.as_str(), self.text),
                ("subtitles-on", 0x040b_89ec) | ("subtitles-off", 0xbcc5_e44b));
        let prompt = self.movie_subtitle_prompt();
        let temple = self.temple_jump_text();
        let one_draw = self.stock_one_draw_text() && (!self.temple_climb_gate || conditional_active);
        (plain || cover || feedback || prompt || temple || one_draw)
            && self.style == 0x22 && self.text != 0 && self.text != sid("none")
            && (prompt || self.original[7] == 0)
            && (temple || self.original[2] == 0)
            && [8, 11, 12, 13, 14].into_iter().all(|i| self.original[i] == 0)
    }
}

impl Uc1Messages {
    /// Retail startup 0x4f7b4 and confirmed New Game via 0x64a5e4 /
    /// 0x521b50 call 0xf4a88(true). It restores every
    /// definition's authored quota at +0x14 into the live count at +0x18
    /// and clears the retired/shown flags without clearing the hidden bit.
    /// The initialized state is not the mutable count serialized on disc.
    pub(crate) fn restore_native_use_limits(&mut self) {
        self.remaining = self.defs.iter().map(|(&id, def)| (id, def.original[5] as i32)).collect();
        self.retired.clear();
    }

    pub(crate) fn jungle_cover_pending(&self) -> bool {
        self.queued.iter().any(|row| row.id == UC1_JUNGLE_COVER_HINT)
    }

    pub(crate) fn temple_climb_pending(&self) -> bool {
        self.queued.iter().any(|row| row.id == UC1_TEMPLE_CLIMB_HINT)
    }

    pub(crate) fn clear_temple_climb(&mut self) {
        self.queued.retain(|row| row.id != UC1_TEMPLE_CLIMB_HINT);
    }

    /// 0xf5918 hides the definition without reclaiming the use or the
    /// queue row. 0xf5f80 clears only hide; 0xf59a0 sets the retired bit
    /// which 0xf5a94 checks before a future request spends its quota.
    pub(crate) fn hide(&mut self, id: u32, hidden: bool) {
        if hidden {
            if self.defs.contains_key(&id) { self.hidden.insert(id); }
        } else {
            self.hidden.remove(&id);
        }
    }

    pub(crate) fn kill(&mut self, id: u32) {
        if self.defs.contains_key(&id) { self.retired.insert(id); }
        self.queued.retain(|row| row.id != id);
    }

    pub(crate) fn clear_movie_subtitle_rows(&mut self) {
        self.queued.retain(|row| !uc1_movie_feedback(row.id));
    }

    pub(crate) fn submit(&mut self, id: u32, now: f64, conditional_active: bool) -> bool {
        if self.retired.contains(&id) { return false; }
        let Some(def) = self.defs.get(&id).filter(|def| def.timed_text(conditional_active)) else {
            return false;
        };
        if !now.is_finite() { return false; }
        let uses = self.remaining.entry(id).or_insert(def.remaining);
        if *uses != -1 {
            if *uses <= 0 { return false; }
            *uses -= 1;
        }
        // 0xf5b00 clears the hidden bit only after admission.
        self.hidden.remove(&id);
        // A still-queued duplicate is moved to the front, not copied,
        // and 0xf5cec..0xf5e04 restore the just-consumed finite use.
        if let Some(index) = self.queued.iter().position(|row| row.id == id) {
            self.queued.remove(index);
            if *uses != -1 { *uses += 1; }
        }
        self.queued.truncate(7);
        // F6A28 reads the authored start delay before testing duration.
        let delay = if def.movie_subtitle_prompt() { f64::from(f32::from_bits(def.original[7])) } else { 0. };
        self.queued.insert(0, Uc1QueuedMessage { id, tick: overlay_tick(now).saturating_add(overlay_tick(delay)) });
        true
    }

    /// F6A80 admits a zero-duration record without a time limit; F72C4
    /// calls DrawMessage and then F72D8..F6880 retire that slot. Native
    /// does not wait for GPU completion. In this host the selected HUD
    /// message owns that dispatch; an eligibility scan is not a dispatch.
    pub(crate) fn complete_stock_message_draw(&mut self, id: u32) {
        if self.defs.get(&id).is_some_and(Uc1MessageDef::stock_one_draw_text) {
            self.queued.retain(|row| row.id != id);
        }
    }

    /// Collect the eligible timed text identities (0xf6a20..0xf6a84)
    /// without claiming that the original draw and fade were reproduced.
    pub(crate) fn eligible(&mut self, now: f64, jungle_active: bool, player_in_cover: bool, hints_on: bool) -> Vec<(u32, u32)> {
        if !now.is_finite() { return Vec::new(); }
        let now = overlay_tick(now);
        self.queued.retain(|row| {
            let def = &self.defs[&row.id];
            // 0xf74d0 checks the live OldPlayer mode id ("Cover"),
            // not the Circle button. 0xf6958 retires a false gate.
            (!def.jungle_cover_gate || (jungle_active && !player_in_cover))
                && (def.stock_one_draw_text() || now.saturating_sub(row.tick) < overlay_tick(f64::from(def.duration)))
        });
        // F6E94..F6EA8 gates exactly the marked 0x8 messages. The
        // blocked branch goes to F6884, not F6880's queue deletion.
        self.queued.iter().filter(|row| now >= row.tick && !self.hidden.contains(&row.id)
            && (hints_on || self.defs[&row.id].flags & 8 == 0))
            .map(|row| (row.id, self.defs[&row.id].text)).collect()
    }
}

#[cfg(test)]
#[test]
fn uc1_message_queue_keeps_eight_distinct_requests_and_native_use_counts() {
    let mut msgs = Uc1Messages::default();
    for id in 1..=10 {
        msgs.defs.insert(id, Uc1MessageDef {
            name: format!("fixture-{id}"),
            text: id + 100,
            duration: 4.,
            style: 0x22,
            flags: 0,
            remaining: if id == 1 { 2 } else { -1 },
            callback: [0, 0],
            original: [0; 15],
            unconditional: true,
            jungle_cover_gate: false, temple_climb_gate: false,
        });
    }
    assert!(msgs.submit(1, 1., false));
    assert!(msgs.submit(1, 2., false));
    assert_eq!(msgs.remaining[&1], 1);
    assert_eq!(msgs.eligible(5., false, false, true), [(1, 101)]);
    assert!(msgs.eligible(6., false, false, true).is_empty());
    assert!(msgs.submit(1, 7., false));
    assert!(!msgs.submit(1, 8., false));
    for id in 2..=10 { assert!(msgs.submit(id, 8., false)); }
    assert_eq!(msgs.eligible(8., false, false, true).iter().map(|&(id, _)| id).collect::<Vec<_>>(), [10, 9, 8, 7, 6, 5, 4, 3]);
    assert!(msgs.submit(6, 9., false));
    assert_eq!(msgs.eligible(9., false, false, true).iter().map(|&(id, _)| id).collect::<Vec<_>>(), [6, 10, 9, 8, 7, 5, 4, 3]);
    assert_eq!(msgs.eligible(12., false, false, true), [(6, 106)]);
    assert!(msgs.eligible(13., false, false, true).is_empty());

    assert!(msgs.submit(2, 14., false));
    msgs.hide(2, true);
    assert!(msgs.eligible(15., false, false, true).is_empty());
    msgs.hide(2, false);
    assert_eq!(msgs.eligible(17., false, false, true), [(2, 102)]);
    assert!(msgs.eligible(18., false, false, true).is_empty(), "hiding does not pause the authored clock");
    msgs.hide(2, true);
    assert!(msgs.submit(2, 18., false));
    assert_eq!(msgs.eligible(18., false, false, true), [(2, 102)], "display clears a hidden flag");
    assert!(msgs.submit(3, 18., false));
    msgs.kill(2);
    msgs.hide(2, false);
    assert!(!msgs.submit(2, 18., false), "unhide does not undo kill");
    assert_eq!(msgs.eligible(18., false, false, false), [(3, 103)], "ordinary Message is not a marked hint");
}
