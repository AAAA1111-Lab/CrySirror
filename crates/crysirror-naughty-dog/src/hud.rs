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
}

pub fn parse(bytes: &[u8]) -> Result<HashMap<u32, HudButton>> {
    let mut dc = Dc::default();
    let module = dc.load(sid("hud-settings"), bytes)?.clone();
    let kind = sid("hud-button");
    let m = &dc.mem;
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
        for frame in 0..count {
            let path = m.u32(frames + 16 * frame)?;
            // Keep authored ordering and duplicates. Do not substitute
            // the next frame's material for a frame with no base layer.
            let path = if path == 0 { String::new() } else { m.cstr(path)? };
            images.push(path);
        }
        out.insert(name, HudButton { rect: [f(0)?, f(4)?, f(8)?, f(12)?], text, text_offset: [f(0x30)?, f(0x34)?], color: [f(0x38)?, f(0x3c)?, f(0x40)?, f(0x44)?], images });
    }
    ensure!(out.len() <= 4096, "HUD element count");
    Ok(out)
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

fn overlay_tick(game: f64) -> i64 {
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
