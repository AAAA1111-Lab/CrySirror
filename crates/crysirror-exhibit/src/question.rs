// SPDX-License-Identifier: MPL-2.0
//! RLD v1 question window: defSelect (0x639c0, opcode 0x2e) and the
//! question opcode 0x15 (initQuestion/prepareQuestion/execQuestion,
//! 0x55240–0x552b0).
//!
//! defSelect splits eleven fields: background image and origin, the
//! three-cell item image, the text rectangle relative to the background,
//! the text origin inside it and a font (family, then eight words whose
//! third is the row step, fourth the face height, sixth the outline style
//! and seventh/eighth the text and outline colours).
//!
//! execQuestion puts the background on layer 56 with one item cell per
//! choice at (left, top + i·step), a text surface on layer 57 over the text
//! rectangle with each choice at (tx, ty + i·step), fades both in over
//! 300 ms, and loops on input: a click on item i or key 1–9 selects that
//! choice's prepared id. Both layers fade out over S22 and are destroyed.
use crate::{native_numbers::integer, registers::Registers};
use anyhow::{Context, Result, ensure};
use crysirror_core::service::{FontLibrary, HostServices, InputFrame, buttons};
use crysirror_core::state::ClientId;
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Definition {
    background: String,
    origin: [i32; 2],
    item: String,
    text_rect: [i32; 4],
    text_origin: [i32; 2],
    family: Vec<u8>,
    words: [i32; 8],
    /// The 2011 select view's own row step (otherwise font word 2).
    step: Option<i32>,
}

fn asset(raw: &[u8]) -> Result<String> {
    let name = std::str::from_utf8(raw).context("ExHibit question image name")?.replace('\\', "/");
    ensure!(!name.is_empty() && !name.contains(".."), "unsupported ExHibit question image name");
    Ok(name)
}

impl Definition {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(11, |b| *b == b',').collect();
        let field = |i: usize| f.get(i).copied().unwrap_or_default();
        let n = |i: usize| integer(field(i));
        let mut tokens = field(10).split(|b| *b == b',').filter(|s| !s.is_empty());
        let family = tokens.next().unwrap_or_default().to_vec();
        // The scratch string keeps its last token once the list runs out.
        let mut last = 0;
        let words = std::array::from_fn(|_| {
            if let Some(t) = tokens.next() {
                last = integer(t);
            }
            last
        });
        Ok(Self {
            background: asset(field(0))?,
            origin: [n(1), n(2)],
            item: asset(field(3))?,
            text_rect: [n(4), n(5), n(6), n(7)],
            text_origin: [n(8), n(9)],
            family,
            words,
            step: None,
        })
    }
    fn step(&self) -> i32 {
        self.step.unwrap_or(self.words[2])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(background: &[u8], origin: [i32; 2], item: &[u8], text_rect: [i32; 4], text_origin: [i32; 2],
        family: Vec<u8>, words: [i32; 8], step: Option<i32>) -> Result<Self> {
        Ok(Self { background: asset(background)?, origin, item: asset(item)?, text_rect, text_origin, family, words, step })
    }
    /// A Win32 COLORREF word as RGBA.
    pub(super) fn color(word: i32) -> [u8; 4] {
        let [r, g, b, _] = word.to_le_bytes();
        [r, g, b, 255]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ask {
    pub register: i32,
    pub choices: Vec<(i32, Vec<u8>)>,
    /// 2011: background position override, timeout (result 0), whether
    /// the right button cancels (result -1) and a background image.
    pub origin: Option<[i32; 2]>,
    pub timeout: Option<u64>,
    pub cancel: bool,
    pub background: Option<String>,
}

impl Ask {
    /// Opcode 0x15: result register, two native flags, then nine choice ids
    /// whose strings come first; a positive id prepares that choice.
    pub fn parse(words: &[i32], strings: &[&[u8]]) -> Result<Self> {
        ensure!(words.len() == 12 && strings.len() == 10, "unsupported ExHibit question layout");
        let choices = (0..9)
            .filter(|&k| words[3 + k] > 0)
            .map(|k| (words[3 + k], strings[k].to_vec()))
            .collect();
        Ok(Self { register: words[0], choices, origin: None, timeout: None, cancel: false, background: None })
    }

    /// The 2011 cmdQuestion format 3 (0x13a4b0): 25 tab-separated fields:
    /// result register, flags, timeout, nine ids, x and y (-12345 keeps the
    /// definition), nine texts, the initQuestion image and the background
    /// image passed to execQuestion ("*" or absent for the definition's).
    /// The late format 6 (0x18a0a0): the 25 2011 fields, then a reserved
    /// number (-1), a layer (-2 none), a hex fade parameter, a string and
    /// (flag 0x100) a value. Only the defaults are admitted.
    pub fn parse_late(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(30, |b| *b == b'\t').collect();
        ensure!(f.len() >= 29, "unsupported ExHibit late question layout");
        let n = |i: usize| crate::native_numbers::integer2011(f[i].trim_ascii());
        ensure!(n(1) & 0x100 == 0 && n(25) == -1 && n(26) == -2 && matches!(f[28].trim_ascii(), b"-12345" | b"" | b"*"),
            "unsupported ExHibit late question extension");
        Self::parse_2011(&f[..25].join(&b"\t"[..]))
    }

    pub fn parse_2011(raw: &[u8]) -> Result<Self> {
        let f: Vec<&[u8]> = raw.splitn(25, |b| *b == b'\t').collect();
        ensure!(f.len() >= 23, "unsupported ExHibit 2011 question layout");
        let n = |i: usize| crate::native_numbers::integer2011(f[i]);
        let flags = n(1);
        // Bit 1 selects execSIQuestion (item images, not admitted).
        ensure!(flags & !1 == 0, "unsupported ExHibit 2011 question flags {flags:#x}");
        let [x, y] = [n(12), n(13)];
        ensure!(x != -99_999_999, "unsupported ExHibit 2011 question layout file");
        let choices = (0..9).filter(|&k| n(3 + k) > 0).map(|k| (n(3 + k), f[14 + k].to_vec())).collect();
        let init = f.get(23).copied().unwrap_or(b"*");
        ensure!(init == b"*", "unsupported ExHibit 2011 question init image");
        let background = f.get(24).copied().filter(|b| !b.is_empty() && *b != b"*").map(asset).transpose()?;
        Ok(Self {
            register: n(0),
            choices,
            origin: (x != -12345 || y != -12345).then_some([x, y]),
            timeout: (n(2) > 0).then(|| n(2) as u64),
            cancel: flags & 1 != 0,
            background,
        })
    }
}

const BACK: u32 = 256 + 56;
const TEXT: u32 = 256 + 57;
const ITEM: u32 = 0x5600;
const LINE: u32 = 0x5700;
const FADE_IN: u64 = 300;

#[derive(Debug, PartialEq, Eq)]
enum Phase {
    FadeIn(u64),
    Wait,
    FadeOut(u64, u64),
}

pub(super) struct Question {
    register: i32,
    ids: Vec<i32>,
    /// Absolute item rectangles.
    items: Vec<[i32; 4]>,
    item: String,
    hover: Option<usize>,
    pressed: Option<usize>,
    result: i32,
    phase: Phase,
    level: u8,
    timeout: Option<u64>,
    cancel: bool,
    waiting_since: u64,
}

fn cell_uv(cell: u32) -> [f32; 4] {
    let x = cell as f32 / 3.;
    [x, 0., x + 1. / 3., 1.]
}

/// Left-aligned glyphs of one row and their font alias.
fn glyphs(fonts: &dyn FontLibrary, family: &str, px: i32, text: &str) -> Result<(String, Vec<Value>)> {
    let alias = match fonts.resolve_alias(family)? {
        Some(alias) => alias,
        None => fonts.resolve_alias("default")?.context("no scoped ExHibit question font")?,
    };
    let mut x = 0;
    let mut out = Vec::new();
    for c in text.chars() {
        let m = fonts.metrics(&alias, px as f32, c)?;
        ensure!(m.advance.is_finite() && m.ascent.is_finite(), "invalid ExHibit question font metric");
        out.push(json!({"character": c, "baseline": [x, m.ascent.round() as i32]}));
        x += m.advance.round() as i32;
    }
    Ok((alias, out))
}

impl Question {
    pub fn begin(h: &mut dyn HostServices, c: ClientId, def: &Definition, ask: Ask, now: u64) -> Result<Self> {
        ensure!(!ask.choices.is_empty(), "ExHibit question without choices");
        let [bx, by] = ask.origin.map_or(def.origin, |[x, y]| [
            if x == -12345 { def.origin[0] } else { x },
            if y == -12345 { def.origin[1] } else { y },
        ]);
        let background = ask.background.clone().unwrap_or_else(|| def.background.clone());
        let back = h.image_size(c, &background)?;
        let atlas = h.image_size(c, &def.item)?;
        let cell = [atlas[0] / 3, atlas[1]];
        ensure!(cell[0] > 0 && cell[1] > 0, "empty ExHibit question item image");
        let [l, t, w, height] = def.text_rect;
        let [tx, ty] = def.text_origin;
        let step = def.step();
        let px = def.words[3];
        ensure!(px > 0, "unsupported ExHibit question font height");
        let family = crysirror_resource::text_stream::decode_shift_jis(&def.family, 128)?;
        let fonts = h.font_library(c)?;
        let mut layers = vec![json!({"op":"put","layer":{"id":BACK,"order":[2,56],"opacity":0,
            "rect":[bx,by,back[0],back[1]],"paint":{"kind":"image","asset":background}}})];
        let mut items = Vec::new();
        for (i, (_, text)) in ask.choices.iter().enumerate() {
            let row = i as i32 * step;
            let rect = [bx + l, by + t + row, cell[0] as i32, cell[1] as i32];
            items.push(rect);
            layers.push(json!({"op":"put","layer":{"id":ITEM + i as u32,"order":[2,56],"opacity":0,
                "rect":rect,"uv":cell_uv(0),"paint":{"kind":"image","asset":def.item}}}));
            let text = crysirror_resource::text_stream::decode_shift_jis(text, 1024)?;
            let (alias, glyphs) = glyphs(fonts.as_ref(), &family, px, &text)?;
            let mut paint = json!({"kind":"glyph_run","font":alias,"size":px,"glyphs":glyphs,
                "color":Definition::color(def.words[6])});
            if def.words[5] != 0 {
                paint["outline"] = json!({"radius":1,"kernel":"disk","color":Definition::color(def.words[7])});
            }
            // The text surface covers the text rectangle and clips to it.
            let clip = [bx + l, by + t, w.max(0), height.max(0)];
            layers.push(json!({"op":"put","layer":{"id":LINE + i as u32,"order":[2,57],"opacity":0,
                "rect":[bx + l + tx, by + t + ty + row, w.max(1), step.max(px)],"clip":clip,"paint":paint}}));
        }
        h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":layers}))?)?;
        Ok(Self {
            register: ask.register,
            ids: ask.choices.iter().map(|c| c.0).collect(),
            items,
            item: def.item.clone(),
            hover: None,
            pressed: None,
            result: -2,
            phase: Phase::FadeIn(now),
            level: 0,
            timeout: ask.timeout,
            cancel: ask.cancel,
            waiting_since: now,
        })
    }

    fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        [BACK].into_iter().chain((0..self.items.len() as u32).flat_map(|i| [ITEM + i, LINE + i]))
    }

    fn set_level(&mut self, h: &mut dyn HostServices, c: ClientId, level: u8) -> Result<()> {
        if level != self.level {
            self.level = level;
            let opacity = level.saturating_mul(16).min(255);
            let ops: Vec<Value> = self.ids().map(|id| json!({"op":"set_opacity","id":id,"opacity":opacity})).collect();
            h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
        }
        Ok(())
    }

    /// Item cells: 0 idle, 1 under the pointer.
    fn show_cell(&self, h: &mut dyn HostServices, c: ClientId, i: usize, cell: u32) -> Result<()> {
        h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":[{"op":"put","layer":{
            "id":ITEM + i as u32,"order":[2,56],"opacity":self.level.saturating_mul(16).min(255),
            "rect":self.items[i],"uv":cell_uv(cell),"paint":{"kind":"image","asset":self.item}}}]}))?)?;
        Ok(())
    }

    /// One pass; Some((register, id)) once the window has closed.
    #[allow(clippy::too_many_arguments)]
    pub fn poll(
        &mut self,
        h: &mut dyn HostServices,
        c: ClientId,
        registers: &Registers,
        input: InputFrame,
        pointer: Option<[i32; 2]>,
        now: u64,
        skip: bool,
    ) -> Result<Option<(i32, i32)>> {
        match self.phase {
            Phase::FadeIn(start) => {
                let age = if skip { FADE_IN } else { now.saturating_sub(start).min(FADE_IN) };
                self.set_level(h, c, (16 * age / FADE_IN) as u8)?;
                if age >= FADE_IN {
                    self.phase = Phase::Wait;
                    self.waiting_since = now;
                }
                Ok(None)
            }
            Phase::Wait => {
                let hit = pointer.and_then(|[x, y]| {
                    self.items.iter().position(|&[ix, iy, w, h]| x >= ix && x < ix + w && y >= iy && y < iy + h)
                });
                if hit != self.hover {
                    if let Some(i) = self.hover {
                        self.show_cell(h, c, i, 0)?;
                    }
                    if let Some(i) = hit {
                        self.show_cell(h, c, i, 1)?;
                    }
                    self.hover = hit;
                }
                let p = input.buttons_pressed;
                let mut chosen = None;
                if p & buttons::MOUSE_LEFT != 0 {
                    self.pressed = hit;
                } else if input.buttons_down & buttons::MOUSE_LEFT == 0 && self.pressed.is_some() {
                    chosen = self.pressed.take().filter(|i| Some(*i) == hit);
                }
                let digits = [buttons::KEY_1, buttons::KEY_2, buttons::KEY_3, buttons::KEY_4, buttons::KEY_5,
                    buttons::KEY_6, buttons::KEY_7, buttons::KEY_8, buttons::KEY_9];
                if let Some(k) = digits.iter().position(|&d| p & d != 0)
                    && k < self.ids.len()
                {
                    chosen = Some(k);
                }
                let mut result = chosen.map(|i| self.ids[i]);
                if result.is_none() && self.cancel && p & buttons::MOUSE_RIGHT != 0 {
                    result = Some(-1);
                }
                if result.is_none() && self.timeout.is_some_and(|t| now.saturating_sub(self.waiting_since) >= t) {
                    result = Some(0);
                }
                if let Some(value) = result {
                    self.result = value;
                    let ms = if skip { 0 } else { registers.read(crate::registers::Value::System(22))?.max(0) as u64 };
                    self.phase = Phase::FadeOut(now, ms);
                }
                Ok(None)
            }
            Phase::FadeOut(start, ms) => {
                let age = now.saturating_sub(start).min(ms);
                let level = if ms == 0 { 0 } else { 16 - (16 * age / ms) as u8 };
                self.set_level(h, c, level)?;
                if age < ms {
                    return Ok(None);
                }
                let ops: Vec<Value> = self.ids().map(|id| json!({"op":"remove","id":id})).collect();
                h.submit_engine(c, 1, &serde_json::to_vec(&json!({"layers":ops}))?)?;
                Ok(Some((self.register, self.result)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_definition_and_question_fields() -> Result<()> {
        let def = Definition::parse(b"res\\g\\sy\\01\\01_062.gyu,370,328,res\\g\\sy\\01\\01_063.gyu,7,20,408,100,8,1,\x82l\x82r \x82o\x83S\x83V\x83b\x83N,33024,400,20,18,128,0,42,16777215")?;
        assert_eq!(def.background, "res/g/sy/01/01_062.gyu");
        assert_eq!((def.origin, def.text_rect, def.text_origin), ([370, 328], [7, 20, 408, 100], [8, 1]));
        assert_eq!(def.words, [33024, 400, 20, 18, 128, 0, 42, 16777215]);
        assert_eq!(Definition::color(42), [42, 0, 0, 255]);
        let star: &[u8] = b"*";
        let strings = [b"a".as_slice(), b"b", star, star, star, star, star, star, star, star];
        let ask = Ask::parse(&[1001, 0, 0, 1, 2, -1, -1, -1, -1, -1, -1, -1], &strings)?;
        assert_eq!(ask.choices, vec![(1, b"a".to_vec()), (2, b"b".to_vec())]);
        Ok(())
    }
}
