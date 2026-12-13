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
    repetitions: i32, style: u32, min_display: f32, unconditional: bool,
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
    /// D1AF0: both zero and four use gameplay time with no dismissal/pause
    /// bits. The latter has a separately evaluated per-frame profile gate.
    /// All three listed calls are source-free. Other callbacks are unverified.
    fn cover_overlay(self,id:u32)->bool {
        let (expected,flags)=match id {
            0x107e80c9=>(4.,0), 0x9625748a=>(-1.,0), 0x2a5ad5fc=>(10000.,4),
            _=>return false,
        };
        self.unconditional && self.duration==expected && self.flags==flags
            && self.delay==0. && self.period==0. && self.repetitions== -1
            && self.style==0x22 && self.min_display== -1.
    }
}
pub(crate) fn message_defs(bytes: &[u8]) -> Result<HashMap<u32, MessageDef>> {
    let mut dc = Dc::default();
    dc.load(sid("message"),bytes)?;
    let p = *dc.symbols.get(&0xa8ffda9e).ok_or_else(||anyhow::anyhow!("message catalogue absent"))?;
    let m = &dc.mem;
    let (n,base)=(m.u32(p)?,m.u32(p+4)?);
    ensure!(n <= 4096, "too many message records");
    m.bytes(base,n as usize*0x34)?;
    let mut defs=HashMap::new();
    for i in 0..n {
        let r=base+i*0x34;
        let mut unconditional=true;
        for o in [0x1c,0x20,0x24] {
            let cb=m.u32(r+o)?;
            if cb!=0 {
                let code=m.u32(cb)?;
                unconditional &= m.type_of(cb)? == crate::dc::TYPE_SCRIPT_LAMBDA
                    && m.bytes(code,8)? == [0x0c,0,0xff,0xff,0,0,0,0];
            }
        }
        defs.insert(m.u32(r)?,MessageDef{text:m.u32(r+4)?,duration:m.f32(r+8)?,
            delay:m.f32(r+12)?,period:m.f32(r+16)?,repetitions:m.u32(r+20)? as i32,
            flags:m.u32(r+24)?,style:m.u32(r+44)?,min_display:m.f32(r+48)?,unconditional});
    }
    Ok(defs)
}
#[derive(Default)]
pub(crate) struct RegisteredMessages {
    pub defs: HashMap<u32,MessageDef>,
    overlay: Option<(u32,u32,f64)>, // id, resolved text, gameplay clock
    active: Option<(u32,u32,f64,bool)>, // id, resolved text, real clock, latched press
}
impl RegisteredMessages {
    pub fn show(&mut self,id:u32,text:u32,now:f64)->bool {
        let Some(&def)=self.defs.get(&id).filter(|d|d.modal_button().is_some()) else{return false};
        self.active=Some((id,if text!=0{text}else{def.text},now,false));
        true
    }
    pub fn show_overlay(&mut self,id:u32,text:u32,game:f64)->bool {
        let Some(&def)=self.defs.get(&id).filter(|d|d.cover_overlay(id)) else{return false;};
        self.overlay=Some((id,if text==0{def.text}else{text},game));
        true
    }
    pub fn visible_overlay(&self,game:f64,hints:bool,difficulty:u32)->Option<(u32,u8)> {
        let (id,text,at)=self.overlay?;
        let def=self.defs.get(&id)?;
        // D1AF0, single-player: flags&4 requires profile+1DEC !=0 and
        // sub_57040()!=4. A settings change hides a live row, not its timer.
        if def.flags&4!=0 && (!hints || difficulty==4){return None;}
        let age=game-at;
        let duration=f64::from(def.duration);
        if age<0. || (duration>0. && age>=duration){return None;}
        Some((text,(age*4.*255.).clamp(0.,255.) as u8))
    }
    pub fn hide(&mut self,id:u32) {
        if self.overlay.is_some_and(|row|row.0==id){self.overlay=None;}
        if self.active.is_some_and(|c|c.0==id){self.active=None;}
    }
    pub fn clear(&mut self){self.active=None;self.overlay=None;}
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
}
pub(crate) struct AmmoQuad<'a> {
    pub(crate) material: &'a str,
    pub(crate) rect: [i32;4],
    pub(crate) color: [u8;4],
}
impl AmmoPanel {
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
    let mut seen=std::collections::HashSet::new();let mut p=m.u32(s+68)?;
    while p!=0{
        ensure!(seen.len()<256 && seen.insert(p),"cyclic hud-ammo weapon list");
        let f=|o|m.f32(p+o);let bg_color=color(p+28)?;let gun_color=color(p+60)?;
        out.insert(m.u32(p+4)?,AmmoPanel {
            background:path(p+8)?,gun:path(p+140)?,bullet:path(p+144)?,
            bg_rect:[x+f(20)?,y+f(24)?,f(12)?,f(16)?],bg_color,
            gun_rect:[x+m.f32(s+52)?+f(156)?,y+f(160)?,f(148)?,f(152)?],gun_color,
            bullet_origin:[x+m.f32(s+56)?,m.f32(s+4)?+m.f32(s+12)?+m.f32(s+60)?],
            normal:[f(164)?,f(168)?,f(172)?],chamber:[f(176)?,f(180)?,f(184)?,f(188)?],bullet_color:color(p+76)?,
        });
        p=m.u32(p+192)?;
    }
    Ok(out)
}
