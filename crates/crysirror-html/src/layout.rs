// SPDX-License-Identifier: MPL-2.0
//! Layout and painting of the element tree as retained layers.
//!
//! The CSS subset: block flow (vertical stacking, `auto` side margins
//! centring a sized block, adjacent vertical margins collapsing), floats
//! at the line's edge with `clear`, absolute/fixed boxes against the
//! nearest positioned ancestor's padding box (static position when
//! offsets are `auto`), relative offsets, inline formatting (white-space
//! collapsing, `pre`, `nowrap`, Japanese line-start/line-end rules, Latin
//! breaks at spaces, CJK between characters, half-leading around the
//! baseline, inline images and inline-blocks as atoms, ruby), simple
//! tables (rows of cells side by side), percentages, `box-sizing`,
//! `overflow` clipping. Painting follows CSS stacking: an element with
//! opacity below 1, a transform, a running animation, or a z-index on a
//! positioned element is a context (a group layer with that opacity and
//! transform); inside one, negative z-index contexts come first, then
//! the in-flow content, then positioned descendants and z-index ≥ 0
//! contexts in z then document order.
use crate::dom::{Align, BgSize, Display, Dom, Float, Id, Kind, Margin, Position};
use crate::style::{Cascade, Computed, Len, Styles, margin_px};
use serde_json::{Value as J, json};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct FontInfo {
    pub alias: String,
    /// Size passed to retained glyph runs (the face's raster size for the em).
    pub raster: f32,
    pub ascent: f32,
    pub descent: f32,
}

/// A CSS animation's values at this frame.
#[derive(Clone, Debug, Default)]
pub struct AnimSample {
    pub opacity: Option<f32>,
    pub translate: [f32; 2],
    pub scale: [f32; 2],
    pub rotate: f32,
    pub visible: Option<bool>,
}

pub trait Env {
    fn image_size(&self, src: &str) -> Option<[f32; 2]>;
    /// The asset path a paint names for a document-relative source.
    fn asset(&self, src: &str) -> Option<String>;
    fn font(&self, face: &str, size: f32, bold: bool) -> FontInfo;
    fn advance(&self, font: &FontInfo, c: char) -> f32;
    /// Running CSS animations of the element (None when there are none).
    fn animation(&self, node: Id, size: [f32; 2], opacity: f32) -> Option<AnimSample>;
    /// A paint the engine draws for a replaced element's source instead of
    /// an image (a 3D view in a `canvas`); `None` paints `asset(src)`.
    fn replaced(&self, _src: &str) -> Option<serde_json::Value> {
        None
    }
}

/// A laid-out character or inline picture (root coordinates).
#[derive(Clone, Debug)]
pub struct Piece {
    pub x: f32,
    /// Baseline for characters, top for pictures.
    pub y: f32,
    pub ch: Option<char>,
    pub image: Option<(String, f32, f32)>,
    pub font: String,
    pub size: f32,
    pub color: [u8; 4],
    pub shadow: Option<([u8; 4], [f32; 2])>,
    pub edge: Option<([u8; 4], f32)>,
    pub bold: bool,
    pub alpha: f32,
    pub owner: Id,
    pub advance: f32,
    pub em: f32,
}

#[derive(Clone, Debug)]
pub struct BoxInfo {
    /// Border box in root coordinates.
    pub rect: [f32; 4],
    pub comp: Computed,
    /// Inline content this box is the container of.
    pub pieces: Vec<Piece>,
    pub inline: bool,
}

pub struct Layout<'a, E: Env> {
    pub cx: Cascade<'a>,
    pub env: &'a E,
    pub boxes: HashMap<Id, BoxInfo>,
    pub viewport: [f32; 2],
}

const NO_START: &str = "、。，．・：；？！゛゜ヽヾゝゞ々ー）］｝」』】〕〉》〙〟’”»ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶ…‥,.)]}!?:;";
const NO_END: &str = "（［｛「『【〔〈《〘〝‘“«([{";

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FFFF)
}

fn inline_level(d: Display) -> bool {
    matches!(d, Display::Inline | Display::InlineBlock)
}

/// One unit of inline content before line breaking.
enum Atom {
    Char { ch: char, font: FontInfo, size: f32, lh: f32, comp: Computed, alpha: f32, owner: Id },
    Break { lh: f32 },
    Image { src: String, w: f32, h: f32, owner: Id, alpha: f32, margin_l: f32 },
    /// An inline-block laid out at the origin, moved into its line.
    Block { id: Id, w: f32, h: f32 },
}

struct Line {
    atoms: Vec<(f32, Atom)>,
    width: f32,
}

impl<'a, E: Env> Layout<'a, E> {
    pub fn new(dom: &'a Dom, styles: &'a Styles, hovered: Option<Id>, env: &'a E, viewport: [f32; 2]) -> Self {
        Layout { cx: Cascade { dom, styles, hovered }, env, boxes: HashMap::new(), viewport }
    }

    fn dom(&self) -> &'a Dom {
        self.cx.dom
    }

    pub fn run(&mut self) {
        let root = self.dom().root;
        let c = self.cx.compute(root, None);
        let vp = [0., 0., self.viewport[0], self.viewport[1]];
        self.element(root, c, 0., 0., self.viewport[0], self.viewport[1], vp, false);
    }

    fn natural(&self, id: Id) -> Option<[f32; 2]> {
        match &self.dom().node(id).kind {
            Kind::Img(src) => Some(self.env.image_size(src).unwrap_or([0., 0.])),
            _ => None,
        }
    }

    /// Lay out an element whose margin box starts at (x, y).
    #[allow(clippy::too_many_arguments)]
    fn element(&mut self, id: Id, c: Computed, x: f32, y: f32, avail_w: f32, avail_h: f32, cb: [f32; 4], shrink: bool) -> [f32; 4] {
        let m: Vec<f32> = c.margin.iter().map(|m| margin_px(*m, avail_w)).collect();
        let p: Vec<f32> = c.padding.iter().map(|l| l.px(avail_w)).collect();
        let b = c.border;
        let extra_w = p[1] + p[3] + b[1] + b[3];
        let extra_h = p[0] + p[2] + b[0] + b[2];
        let natural = self.natural(id);
        let mut content_w = match (c.width, natural) {
            (Some(w), _) => {
                let w = w.px(avail_w);
                if c.border_box { (w - extra_w).max(0.) } else { w }
            }
            (None, Some(nat)) => match c.height {
                Some(h) if nat[1] > 0. => h.px(avail_h) * nat[0] / nat[1],
                _ => nat[0],
            },
            (None, None) if shrink => self.max_content(id, &c).min((avail_w - m[1] - m[3] - extra_w).max(0.)),
            (None, None) => (avail_w - m[1] - m[3] - extra_w).max(0.),
        };
        if let Some(mw) = c.max_width {
            content_w = content_w.min((mw.px(avail_w) - if c.border_box { extra_w } else { 0. }).max(0.));
        }
        if let Some(mw) = c.min_width {
            content_w = content_w.max(mw.px(avail_w) - if c.border_box { extra_w } else { 0. });
        }
        let mut ml = m[3];
        if c.width.is_some() && !shrink && c.margin[1] == Margin::Auto && c.margin[3] == Margin::Auto {
            ml = ((avail_w - content_w - extra_w) / 2.).max(0.);
        }
        let bx = x + ml;
        let by = y + m[0];
        let cx0 = bx + b[3] + p[3];
        let cy0 = by + b[0] + p[0];
        let positioned = c.position != Position::Static || id == self.dom().root;
        // Children (in flow); absolute ones are placed once the size is known.
        let (flow_h, absolutes, mut pieces) = if natural.is_some() { (0., Vec::new(), Vec::new()) } else { self.flow(id, &c, cx0, cy0, content_w, cb) };
        let content_h = match (c.height, natural) {
            (Some(h), _) => {
                let h = h.px(avail_h);
                if c.border_box { (h - extra_h).max(0.) } else { h }
            }
            (None, Some(nat)) => match c.width {
                Some(_) if nat[0] > 0. => content_w * nat[1] / nat[0],
                _ => nat[1],
            },
            (None, None) => flow_h,
        };
        // Form controls centre their line vertically.
        if matches!(crate::style::tag_of(self.dom().node(id)), "input" | "button" | "select") && content_h > flow_h {
            let dy = (content_h - flow_h) / 2.;
            for p in &mut pieces {
                p.y += dy;
            }
        }
        let rect = [bx, by, content_w + extra_w, content_h + extra_h];
        let own_cb = if positioned { [bx + b[3], by + b[0], content_w + p[1] + p[3], content_h + p[0] + p[2]] } else { cb };
        let inline = inline_level(c.display);
        self.boxes.insert(id, BoxInfo { rect, comp: c, pieces, inline });
        for (a, ac, sx, sy) in absolutes {
            self.absolute(a, ac, own_cb, sx, sy);
        }
        rect
    }

    /// An absolutely positioned box in its containing block.
    fn absolute(&mut self, id: Id, c: Computed, cb: [f32; 4], static_x: f32, static_y: f32) {
        let cbw = if c.position == Position::Fixed { self.viewport[0] } else { cb[2] };
        let cbh = if c.position == Position::Fixed { self.viewport[1] } else { cb[3] };
        let origin = if c.position == Position::Fixed { [0., 0.] } else { [cb[0], cb[1]] };
        // Shrink-to-fit unless both horizontal offsets fix the width.
        let stretch_w = c.width.is_none() && c.left.is_some() && c.right.is_some();
        let mut cc = c.clone();
        if stretch_w {
            let w = cbw - c.left.map_or(0., |l| l.px(cbw)) - c.right.map_or(0., |r| r.px(cbw));
            cc.width = Some(Len::Px(w - if c.border_box { 0. } else { 0. }));
        }
        let r = self.element(id, cc.clone(), 0., 0., cbw, cbh, cb, cc.width.is_none());
        let m = |i: usize| margin_px(c.margin[i], cbw);
        let x = match (c.left, c.right) {
            (Some(l), _) => origin[0] + l.px(cbw),
            (None, Some(rr)) => origin[0] + cbw - rr.px(cbw) - r[2] - m(1) - m(3),
            (None, None) => static_x,
        };
        let y = match (c.top, c.bottom) {
            (Some(t), _) => origin[1] + t.px(cbh),
            (None, Some(bb)) => origin[1] + cbh - bb.px(cbh) - r[3] - m(0) - m(2),
            (None, None) => static_y,
        };
        self.shift(id, x, y);
    }

    /// Move a laid-out subtree by (dx, dy).
    fn shift(&mut self, id: Id, dx: f32, dy: f32) {
        if dx == 0. && dy == 0. {
            return;
        }
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if let Some(b) = self.boxes.get_mut(&n) {
                b.rect[0] += dx;
                b.rect[1] += dy;
                for p in &mut b.pieces {
                    p.x += dx;
                    p.y += dy;
                }
            }
            stack.extend(self.dom().node(n).children.iter().copied());
        }
    }

    /// Lay out the children of a block container; returns the content
    /// height, the absolute children with their static positions, and the
    /// container's inline pieces.
    #[allow(clippy::type_complexity)]
    fn flow(&mut self, id: Id, pc: &Computed, cx0: f32, cy0: f32, cw: f32, cb: [f32; 4]) -> (f32, Vec<(Id, Computed, f32, f32)>, Vec<Piece>) {
        let kids = self.dom().node(id).children.clone();
        let mut y = cy0;
        let mut prev_mb = 0f32;
        let mut floats_bottom = cy0;
        let mut float_left = 0f32;
        let mut float_right = 0f32;
        let mut inline: Vec<Id> = Vec::new();
        let mut abs = Vec::new();
        let mut pieces = Vec::new();
        let positioned = pc.position != Position::Static || id == self.dom().root;
        let child_cb = if positioned { cb } else { cb };
        let row = pc.display == Display::TableRow;
        let mut row_x = cx0;
        let mut row_h = 0f32;
        let cells: Vec<Id> = if row { kids.iter().copied().filter(|k| self.dom().node(*k).kind != Kind::Br).collect() } else { Vec::new() };
        let n_cells = cells.len().max(1) as f32;
        let flush = |this: &mut Self, inline: &mut Vec<Id>, y: &mut f32, pieces: &mut Vec<Piece>| {
            if inline.is_empty() {
                return;
            }
            let ids = std::mem::take(inline);
            let (h, mut p) = this.inline_layout(&ids, pc, cx0, *y, cw, child_cb);
            *y += h;
            pieces.append(&mut p);
        };
        for k in kids {
            let node = self.dom().node(k);
            if let Kind::Text { .. } | Kind::Br | Kind::Ruby { .. } = node.kind {
                inline.push(k);
                continue;
            }
            let c = self.cx.compute(k, Some(pc));
            if c.display == Display::None {
                continue;
            }
            if matches!(c.position, Position::Absolute | Position::Fixed) {
                abs.push((k, c, cx0, y));
                continue;
            }
            if row {
                let w = c.width.map_or((cw - 0.) / n_cells, |w| w.px(cw));
                let mut cc = c.clone();
                cc.width = Some(Len::Px(w));
                let r = self.element(k, cc, row_x, y, cw, 0., child_cb, false);
                row_x += r[2];
                row_h = row_h.max(r[3]);
                continue;
            }
            if c.float != Float::None {
                let r = self.element(k, c.clone(), 0., 0., cw, 0., child_cb, true);
                let mw = r[2] + margin_px(c.margin[1], cw) + margin_px(c.margin[3], cw);
                let fx = if c.float == Float::Right {
                    float_right += mw;
                    cx0 + cw - float_right
                } else {
                    float_left += mw;
                    cx0 + float_left - mw
                };
                self.shift(k, fx, y);
                floats_bottom = floats_bottom.max(y + r[3] + margin_px(c.margin[0], cw) + margin_px(c.margin[2], cw));
                continue;
            }
            if inline_level(c.display) {
                inline.push(k);
                continue;
            }
            flush(self, &mut inline, &mut y, &mut pieces);
            if c.clear {
                y = y.max(floats_bottom);
                float_left = 0.;
                float_right = 0.;
            }
            let mt = margin_px(c.margin[0], cw);
            let mb = margin_px(c.margin[2], cw);
            // Adjacent vertical margins collapse to the larger.
            let start = y - prev_mb.min(mt);
            let r = self.element(k, c.clone(), cx0, start, cw, cb[3], child_cb, false);
            if pc.center_blocks && c.width.is_some() {
                let dx = ((cw - r[2]) / 2.).max(0.) - (r[0] - cx0);
                self.shift(k, dx, 0.);
            }
            if c.position == Position::Relative {
                let dx = c.left.map_or(0., |l| l.px(cw)) - c.right.map_or(0., |r| r.px(cw));
                let dy = c.top.map_or(0., |t| t.px(0.)) - c.bottom.map_or(0., |b| b.px(0.));
                self.shift(k, dx, dy);
            }
            y = r[1] + r[3] + mb;
            prev_mb = mb;
        }
        flush(self, &mut inline, &mut y, &mut pieces);
        if row {
            // Cells stretch to the row's height.
            for c in cells {
                if let Some(b) = self.boxes.get_mut(&c) {
                    b.rect[3] = b.rect[3].max(row_h);
                }
            }
            y = cy0 + row_h;
        }
        (y - cy0, abs, pieces)
    }

    /// Atoms of inline content (text, breaks, pictures, inline-blocks).
    fn atoms(&mut self, id: Id, pc: &Computed, cw: f32, cb: [f32; 4], owner: Id, out: &mut Vec<Atom>, last_space: &mut bool) {
        let node = self.dom().node(id);
        match &node.kind {
            Kind::Text { text, shown } => {
                let f = self.env.font(&pc.face, pc.font_size, pc.bold);
                let lh = pc.line_height.unwrap_or(pc.font_size * 1.2);
                for (i, mut ch) in text.chars().enumerate() {
                    let alpha = if i < *shown { node.char_alpha.get(i).copied().unwrap_or(1.) } else { 0. };
                    if !pc.pre {
                        if ch == '\n' || ch == '\t' || ch == '\r' {
                            ch = ' ';
                        }
                        if ch == ' ' {
                            if *last_space {
                                continue;
                            }
                            *last_space = true;
                        } else {
                            *last_space = false;
                        }
                    } else if ch == '\n' {
                        out.push(Atom::Break { lh });
                        continue;
                    }
                    out.push(Atom::Char { ch, font: f.clone(), size: pc.font_size, lh, comp: pc.clone(), alpha, owner });
                }
            }
            Kind::Br => {
                out.push(Atom::Break { lh: pc.line_height.unwrap_or(pc.font_size * 1.2) });
                *last_space = false;
            }
            Kind::Ruby { base, rt } => {
                // The annotation rides on the base's first character.
                let f = self.env.font(&pc.face, pc.font_size, pc.bold);
                let lh = pc.line_height.unwrap_or(pc.font_size * 1.2);
                let mut rc = pc.clone();
                rc.font_size = (pc.font_size / 2.).max(8.);
                for (i, ch) in base.chars().enumerate() {
                    out.push(Atom::Char { ch, font: f.clone(), size: pc.font_size, lh, comp: pc.clone(), alpha: 1., owner });
                    if i == 0 && !rt.is_empty() {
                        out.push(Atom::Image { src: format!("ruby:{rt}"), w: 0., h: 0., owner, alpha: 1., margin_l: 0. });
                    }
                }
                *last_space = false;
            }
            Kind::Img(src) => {
                let c = self.cx.compute(id, Some(pc));
                if c.display == Display::None {
                    return;
                }
                let nat = self.env.image_size(src).unwrap_or([0., 0.]);
                let w = c.width.map_or(nat[0], |w| w.px(cw));
                let h = c.height.map_or(if c.width.is_some() && nat[0] > 0. { w * nat[1] / nat[0] } else { nat[1] }, |h| h.px(0.));
                let ml = c.padding[3].px(cw) + margin_px(c.margin[3], cw);
                self.boxes.insert(id, BoxInfo { rect: [0., 0., w, h], comp: c.clone(), pieces: Vec::new(), inline: true });
                out.push(Atom::Image { src: src.clone(), w, h, owner: id, alpha: c.opacity, margin_l: ml });
                *last_space = false;
            }
            Kind::Span | Kind::Div => {
                let c = self.cx.compute(id, Some(pc));
                if c.display == Display::None {
                    return;
                }
                if c.display == Display::InlineBlock || c.display == Display::Block {
                    let r = self.element(id, c.clone(), 0., 0., cw, 0., cb, c.width.is_none());
                    let mw = r[2] + margin_px(c.margin[1], cw) + margin_px(c.margin[3], cw);
                    out.push(Atom::Block { id, w: mw, h: r[3] + margin_px(c.margin[0], cw) + margin_px(c.margin[2], cw) });
                    *last_space = false;
                    return;
                }
                let own = if node.action.is_some() { id } else { owner };
                self.boxes.insert(id, BoxInfo { rect: [0., 0., 0., 0.], comp: c.clone(), pieces: Vec::new(), inline: true });
                for k in node.children.clone() {
                    self.atoms(k, &c, cw, cb, own, out, last_space);
                }
            }
        }
    }

    fn inline_layout(&mut self, ids: &[Id], pc: &Computed, x0: f32, y0: f32, cw: f32, cb: [f32; 4]) -> (f32, Vec<Piece>) {
        let mut atoms = Vec::new();
        let mut last_space = true;
        for id in ids {
            self.atoms(*id, pc, cw, cb, *id, &mut atoms, &mut last_space);
        }
        let limit = if pc.nowrap { f32::INFINITY } else { cw.max(1.) };
        let mut lines: Vec<Line> = vec![Line { atoms: Vec::new(), width: 0. }];
        let width_of = |this: &Self, a: &Atom| -> f32 {
            match a {
                Atom::Char { ch, font, comp, .. } => this.env.advance(font, *ch) + comp.letter_spacing,
                Atom::Image { w, margin_l, .. } => w + margin_l,
                Atom::Block { w, .. } => *w,
                Atom::Break { .. } => 0.,
            }
        };
        for a in atoms {
            if let Atom::Break { .. } = a {
                lines.last_mut().expect("line").atoms.push((0., a));
                lines.push(Line { atoms: Vec::new(), width: 0. });
                continue;
            }
            let w = width_of(self, &a);
            let ch = if let Atom::Char { ch, .. } = &a { Some(*ch) } else { None };
            let line = lines.last_mut().expect("line");
            if line.width + w > limit && !line.atoms.is_empty() && !ch.is_some_and(|c| NO_START.contains(c) || c == ' ') {
                // Find the break: CJK/atoms break here, Latin at the last space.
                let mut cut = line.atoms.len();
                if ch.is_some_and(|c| !is_cjk(c)) {
                    if let Some(sp) = line.atoms.iter().rposition(|(_, a)| matches!(a, Atom::Char { ch: ' ', .. })) {
                        cut = sp + 1;
                    }
                }
                while cut > 1 && matches!(&line.atoms[cut - 1].1, Atom::Char { ch, .. } if NO_END.contains(*ch)) {
                    cut -= 1;
                }
                let moved: Vec<(f32, Atom)> = line.atoms.drain(cut..).collect();
                line.width = line.atoms.last().map_or(0., |(x, a)| x + width_of(self, a));
                let mut nl = Line { atoms: Vec::new(), width: 0. };
                for (_, m) in moved {
                    let mw = width_of(self, &m);
                    nl.atoms.push((nl.width, m));
                    nl.width += mw;
                }
                lines.push(nl);
            }
            let line = lines.last_mut().expect("line");
            line.atoms.push((line.width, a));
            line.width += w;
        }
        let strut = pc.line_height.unwrap_or(pc.font_size * 1.2);
        let mut y = y0;
        let mut pieces = Vec::new();
        let mut owner_rects: HashMap<Id, [f32; 4]> = HashMap::new();
        for mut line in lines {
            // Trailing collapsible spaces do not count.
            if !pc.pre {
                while matches!(line.atoms.last(), Some((_, Atom::Char { ch: ' ', .. }))) {
                    let (x, _) = line.atoms.pop().expect("atom");
                    line.width = x;
                }
                while matches!(line.atoms.first(), Some((_, Atom::Char { ch: ' ', .. }))) && line.atoms.len() > 1 {
                    let (_, a) = line.atoms.remove(0);
                    let w = width_of(self, &a);
                    for (x, _) in line.atoms.iter_mut() {
                        *x -= w;
                    }
                    line.width -= w;
                }
            }
            let dx = match pc.align {
                Align::Left => 0.,
                Align::Center => ((cw - line.width) / 2.).max(0.),
                Align::Right => (cw - line.width).max(0.),
            };
            // Baseline: the tallest half-leading + ascent.
            let mut above = 0f32;
            let mut below = 0f32;
            let mut any = false;
            for (_, a) in &line.atoms {
                match a {
                    Atom::Char { font, lh, .. } => {
                        let half = (lh - (font.ascent + font.descent)) / 2.;
                        above = above.max(half + font.ascent);
                        below = below.max(lh - half - font.ascent);
                        any = true;
                    }
                    Atom::Break { lh } => {
                        above = above.max(lh * 0.8);
                        below = below.max(lh * 0.2);
                    }
                    Atom::Image { h, .. } => above = above.max(*h),
                    Atom::Block { h, .. } => above = above.max(*h),
                }
            }
            if !any || strut > above + below {
                let f = self.env.font(&pc.face, pc.font_size, pc.bold);
                let half = (strut - (f.ascent + f.descent)) / 2.;
                above = above.max(half + f.ascent);
                below = below.max(strut - half - f.ascent);
            }
            let base = y + above;
            for (x, a) in line.atoms {
                let px = x0 + dx + x;
                match a {
                    Atom::Char { ch, font, size, comp, alpha, owner, .. } => {
                        let adv = self.env.advance(&font, ch);
                        let r = owner_rects.entry(owner).or_insert([px, base - font.ascent, 0., 0.]);
                        let x1 = (r[0] + r[2]).max(px + adv);
                        let y1 = (r[1] + r[3]).max(base + font.descent);
                        r[0] = r[0].min(px);
                        r[1] = r[1].min(base - font.ascent);
                        r[2] = x1 - r[0];
                        r[3] = y1 - r[1];
                        pieces.push(Piece { x: px, y: base, ch: Some(ch), image: None, font: font.alias.clone(), size: font.raster, color: comp.color, shadow: comp.shadow, edge: comp.edge, bold: comp.bold, alpha, owner, advance: adv, em: size });
                    }
                    Atom::Image { src, w, h, owner, alpha, margin_l } => {
                        if let Some(rt) = src.strip_prefix("ruby:") {
                            // Centre the annotation over the preceding base character.
                            if let Some(prev) = pieces.last().cloned() {
                                let rs = (prev.em / 2.).max(8.);
                                let f = self.env.font(&pc.face, rs, false);
                                let rw: f32 = rt.chars().map(|c| self.env.advance(&f, c)).sum();
                                let mut rx = prev.x + (prev.advance - rw) / 2.;
                                for c in rt.chars() {
                                    let a = self.env.advance(&f, c);
                                    pieces.push(Piece { x: rx, y: prev.y - prev.em * 0.95, ch: Some(c), image: None, font: f.alias.clone(), size: f.raster, color: prev.color, shadow: None, edge: prev.edge, bold: false, alpha: prev.alpha, owner: prev.owner, advance: a, em: rs });
                                    rx += a;
                                }
                            }
                            continue;
                        }
                        let top = base - h;
                        if let Some(b) = self.boxes.get_mut(&owner) {
                            b.rect = [px + margin_l, top, w, h];
                        }
                        pieces.push(Piece { x: px + margin_l, y: top, ch: None, image: Some((src, w, h)), font: String::new(), size: 0., color: [255; 4], shadow: None, edge: None, bold: false, alpha, owner, advance: w, em: 0. });
                    }
                    Atom::Block { id, h, .. } => {
                        let r = self.boxes.get(&id).map_or([0.; 4], |b| b.rect);
                        let c = &self.boxes.get(&id).expect("box").comp;
                        let ml = margin_px(c.margin[3], cw);
                        let mt = margin_px(c.margin[0], cw);
                        self.shift(id, px + ml - r[0], base - h + mt - r[1]);
                    }
                    Atom::Break { .. } => {}
                }
            }
            y = base + below;
        }
        let dom = self.dom();
        for (o, r) in owner_rects {
            if dom.node(o).action.is_some()
                && let Some(b) = self.boxes.get_mut(&o)
                && b.inline
                && b.pieces.is_empty()
            {
                b.rect = r;
            }
        }
        (y - y0, pieces)
    }

    /// The max-content width (shrink-to-fit).
    fn max_content(&mut self, id: Id, c: &Computed) -> f32 {
        let kids = self.dom().node(id).children.clone();
        let mut best = 0f32;
        let mut line = 0f32;
        let mut last_space = true;
        for k in kids {
            let node = self.dom().node(k);
            let inline_atom = matches!(node.kind, Kind::Text { .. } | Kind::Br | Kind::Ruby { .. } | Kind::Img(_));
            let kc = if inline_atom { c.clone() } else { self.cx.compute(k, Some(c)) };
            if !inline_atom && (kc.display == Display::None || matches!(kc.position, Position::Absolute | Position::Fixed)) {
                continue;
            }
            if inline_atom || kc.display == Display::Inline {
                let mut atoms = Vec::new();
                self.atoms(k, &kc, f32::INFINITY, [0., 0., 0., 0.], k, &mut atoms, &mut last_space);
                for a in atoms {
                    match a {
                        Atom::Break { .. } => {
                            best = best.max(line);
                            line = 0.;
                        }
                        Atom::Char { ch, font, comp, .. } => line += self.env.advance(&font, ch) + comp.letter_spacing,
                        Atom::Image { w, margin_l, .. } => line += w + margin_l,
                        Atom::Block { w, .. } => line += w,
                    }
                }
            } else {
                best = best.max(line);
                line = 0.;
                let inner = match kc.width {
                    Some(w) => w.px(0.),
                    None => self.max_content(k, &kc),
                };
                let extra: f32 = kc.padding[1].px(0.) + kc.padding[3].px(0.) + kc.border[1] + kc.border[3] + margin_px(kc.margin[1], 0.) + margin_px(kc.margin[3], 0.);
                best = best.max(inner + if kc.border_box && kc.width.is_some() { extra - kc.padding[1].px(0.) - kc.padding[3].px(0.) - kc.border[1] - kc.border[3] } else { extra });
            }
        }
        best.max(line).ceil()
    }
}

// -------------------------------------------------------------------
// Painting.

pub type M = [f32; 6];
pub const IDENTITY: M = [1., 0., 0., 1., 0., 0.];

pub fn mul(a: M, b: M) -> M {
    [a[0] * b[0] + a[2] * b[1], a[1] * b[0] + a[3] * b[1], a[0] * b[2] + a[2] * b[3], a[1] * b[2] + a[3] * b[3], a[0] * b[4] + a[2] * b[5] + a[4], a[1] * b[4] + a[3] * b[5] + a[5]]
}

pub fn col(a: M) -> [f32; 16] {
    [a[0], a[1], 0., 0., a[2], a[3], 0., 0., 0., 0., 1., 0., a[4], a[5], 0., 1.]
}

fn apply(m: M, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// A displayed element's screen box (hit testing), in paint order.
#[derive(Clone, Debug)]
pub struct HitBox {
    pub node: Id,
    pub rect: [f32; 4],
    pub pointer: bool,
}

pub struct Painter<'a, E: Env> {
    pub layout: Layout<'a, E>,
    next: u32,
    order: i32,
    pub out: Vec<J>,
    pub hits: Vec<HitBox>,
    pub root_matrix: M,
    /// The filter and blend of the enclosing contexts, applied to draws.
    effects: Vec<(Option<J>, Option<J>)>,
    /// CSS the renderer cannot express, reported to the engine.
    pub unsupported: std::collections::BTreeSet<String>,
}

/// CSS filter functions as a retained `LayerFilter` (colour stages only)
/// and the opacity factor `opacity()` contributes.
fn layer_filter(css: &str, unsupported: &mut std::collections::BTreeSet<String>) -> (Option<J>, f32) {
    let mut mono = 0f32;
    let mut invert = 0f32;
    let mut mul = [1f32; 3];
    let mut opacity = 1f32;
    let mut any = false;
    let mut rest = css;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().to_string();
        let Some(close) = rest[open..].find(')') else { break };
        let arg = rest[open + 1..open + close].trim().to_string();
        rest = &rest[open + close + 1..];
        let amount = |a: &str| -> f32 {
            if let Some(p) = a.strip_suffix('%') {
                p.trim().parse::<f32>().unwrap_or(100.) / 100.
            } else {
                a.parse::<f32>().unwrap_or(1.)
            }
        };
        match name.as_str() {
            "grayscale" => {
                mono = mono.max(amount(&arg).clamp(0., 1.));
                any = true;
            }
            "invert" => {
                invert = amount(&arg).clamp(0., 1.);
                any = true;
            }
            "brightness" => {
                let b = amount(&arg).max(0.);
                mul = mul.map(|m| m * b);
                any = true;
            }
            "sepia" => {
                // The sepia tone as grey tinted toward (1.0, 0.82, 0.62).
                let s = amount(&arg).clamp(0., 1.);
                mono = mono.max(s);
                mul = [mul[0], mul[1] * (1. - 0.18 * s), mul[2] * (1. - 0.38 * s)];
                any = true;
            }
            "saturate" => {
                let x = amount(&arg);
                if x < 1. {
                    mono = mono.max(1. - x.max(0.));
                    any = true;
                } else if x > 1. {
                    unsupported.insert(format!("filter {name}({arg}) above 100%"));
                }
            }
            "opacity" => opacity *= amount(&arg).clamp(0., 1.),
            // Internet Explorer filters in old style sheets.
            n if n.starts_with("progid:") || n.starts_with("alpha") => {}
            _ => {
                unsupported.insert(format!("filter {name}()"));
            }
        }
    }
    let f = any.then(|| json!({"multiply": mul, "mono": mono, "invert": invert}));
    (f, opacity)
}

/// `mix-blend-mode` as a retained blend: the fixed-function modes, and
/// the destination-reading stored-byte kernels (gamma-encoded RGB, as
/// browsers blend) for the separable modes they implement.
fn blend_mode(css: &str, unsupported: &mut std::collections::BTreeSet<String>) -> Option<J> {
    let stored = |m: &str| Some(json!({"stored_byte": {"mode": m}}));
    match css {
        "normal" => None,
        "multiply" => Some(json!("multiply")),
        "screen" => Some(json!("screen")),
        "plus-lighter" | "lighter" => Some(json!("add")),
        "overlay" => stored("overlay"),
        "darken" => stored("darken"),
        "lighten" => stored("lighten"),
        "difference" => stored("difference"),
        "exclusion" => stored("exclusion"),
        "hard-light" => stored("hard_light"),
        other => {
            unsupported.insert(format!("mix-blend-mode {other}"));
            None
        }
    }
}

enum Item {
    Context(Id),
    Positioned(Id),
}

impl<'a, E: Env> Painter<'a, E> {
    pub fn new(layout: Layout<'a, E>, root_matrix: M) -> Self {
        Painter { layout, next: 1, order: 0, out: Vec::new(), hits: Vec::new(), root_matrix, effects: Vec::new(), unsupported: Default::default() }
    }

    fn put(&mut self, mut layer: J) -> u32 {
        if layer["paint"]["kind"] != "group" {
            if let Some(f) = self.effects.iter().rev().find_map(|e| e.0.clone()) {
                layer["filter"] = f;
            }
            if let Some(b) = self.effects.iter().rev().find_map(|e| e.1.clone()) {
                layer["blend"] = b;
            }
        }
        let id = self.next;
        self.next += 1;
        self.order += 1;
        layer["id"] = json!(id);
        layer["order"] = json!([0, self.order]);
        self.out.push(json!({"op": "put", "layer": layer}));
        id
    }

    fn dom(&self) -> &'a Dom {
        self.layout.cx.dom
    }

    fn info(&self, id: Id) -> Option<&BoxInfo> {
        self.layout.boxes.get(&id)
    }

    fn is_context(&self, id: Id) -> bool {
        let Some(b) = self.info(id) else { return false };
        let c = &b.comp;
        c.opacity < 0.999 || !c.transform.is_identity() || c.mirror || c.filter.is_some() || c.blend.is_some() || (c.z.is_some() && c.position != Position::Static) || self.layout.env.animation(id, [b.rect[2], b.rect[3]], c.opacity).is_some()
    }

    fn positioned(&self, id: Id) -> bool {
        self.info(id).is_some_and(|b| b.comp.position != Position::Static)
    }

    /// Paint the whole tree; also returns the CSS that was not expressible.
    pub fn paint_reporting(mut self) -> (Vec<J>, Vec<HitBox>, std::collections::BTreeSet<String>) {
        self.layout.run();
        let root = self.dom().root;
        let g = self.put(json!({"rect": [0., 0., 1.0e-3, 1.0e-3], "paint": {"kind": "group"}, "opacity": 255, "transform": {"local_matrix": col(self.root_matrix)}}));
        let m = self.root_matrix;
        self.context(root, g, m);
        (self.out, self.hits, self.unsupported)
    }

    /// Paint the whole tree.
    pub fn paint(mut self) -> (Vec<J>, Vec<HitBox>) {
        self.layout.run();
        let root = self.dom().root;
        let g = self.put(json!({"rect": [0., 0., 1.0e-3, 1.0e-3], "paint": {"kind": "group"}, "opacity": 255, "transform": {"local_matrix": col(self.root_matrix)}}));
        let m = self.root_matrix;
        self.context(root, g, m);
        (self.out, self.hits)
    }

    fn collect(&self, id: Id, out: &mut Vec<(i64, usize, Item)>, order: &mut usize) {
        for k in self.dom().node(id).children.clone() {
            if self.info(k).is_none() {
                continue;
            }
            *order += 1;
            if self.is_context(k) {
                let z = self.info(k).map_or(0, |b| if b.comp.position != Position::Static { b.comp.z.unwrap_or(0) } else { 0 });
                out.push((z, *order, Item::Context(k)));
                continue;
            }
            if self.positioned(k) {
                out.push((0, *order, Item::Positioned(k)));
            }
            self.collect(k, out, order);
        }
    }

    fn context(&mut self, id: Id, layer: u32, world: M) {
        let mut items = Vec::new();
        let mut order = 0;
        self.collect(id, &mut items, &mut order);
        items.sort_by_key(|(z, o, _)| (*z, *o));
        self.decoration(id, layer, world);
        for (z, _, it) in &items {
            if *z < 0 {
                self.item(it, layer, world);
            }
        }
        self.flow_pass(id, layer, world, false);
        for (z, _, it) in &items {
            if *z >= 0 {
                self.item(it, layer, world);
            }
        }
    }

    fn item(&mut self, it: &Item, layer: u32, world: M) {
        match it {
            Item::Context(k) => self.sub_context(*k, layer, world),
            Item::Positioned(k) => {
                self.decoration(*k, layer, world);
                self.flow_pass(*k, layer, world, false);
            }
        }
    }

    /// The element's in-flow descendants (not positioned, not contexts).
    fn flow_pass(&mut self, id: Id, layer: u32, world: M, with_self: bool) {
        if with_self {
            self.decoration(id, layer, world);
        }
        let clip = self.info(id).filter(|b| b.comp.overflow_hidden).map(|b| b.rect);
        let target = match clip {
            Some(r) => {
                let (x0, y0) = apply(world, r[0], r[1]);
                let (x1, y1) = apply(world, r[0] + r[2], r[1] + r[3]);
                self.put(json!({"parent": layer, "rect": [0., 0., 1.0e-3, 1.0e-3], "paint": {"kind": "group"}, "opacity": 255, "viewport_clip": [x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()]}))
            }
            None => layer,
        };
        self.text(id, target, world);
        for k in self.dom().node(id).children.clone() {
            if self.info(k).is_none() || self.is_context(k) || self.positioned(k) {
                continue;
            }
            self.flow_pass(k, target, world, true);
        }
    }

    fn sub_context(&mut self, id: Id, parent: u32, world: M) {
        let Some(b) = self.info(id).cloned() else { return };
        let c = &b.comp;
        let mut opacity = c.opacity;
        let mut t = c.transform.clone();
        let mut visible = c.visible;
        if let Some(s) = self.layout.env.animation(id, [b.rect[2], b.rect[3]], c.opacity) {
            if let Some(o) = s.opacity {
                opacity = o;
            }
            t.translate = [t.translate[0] + s.translate[0], t.translate[1] + s.translate[1]];
            t.scale = [t.scale[0] * s.scale[0], t.scale[1] * s.scale[1]];
            t.rotate += s.rotate;
            if let Some(v) = s.visible {
                visible = v;
            }
        }
        let (filter, f_opacity) = match &c.filter {
            Some(f) => layer_filter(f, &mut self.unsupported),
            None => (None, 1.),
        };
        let blend = c.blend.as_deref().and_then(|b| blend_mode(b, &mut self.unsupported));
        let a = ((opacity * f_opacity).clamp(0., 1.) * 255.).round() as u8;
        if a == 0 || !visible && opacity <= 0. {
            return;
        }
        let (ox, oy) = (b.rect[0] + b.rect[2] * t.origin[0], b.rect[1] + b.rect[3] * t.origin[1]);
        let (s, k) = t.rotate.to_radians().sin_cos();
        let sx = if c.mirror { -t.scale[0] } else { t.scale[0] };
        let rs: M = [k * sx, s * sx, -s * t.scale[1], k * t.scale[1], 0., 0.];
        let local = mul(mul([1., 0., 0., 1., ox + t.translate[0], oy + t.translate[1]], rs), [1., 0., 0., 1., -ox, -oy]);
        let g = self.put(json!({"parent": parent, "rect": [0., 0., 1.0e-3, 1.0e-3], "paint": {"kind": "group"}, "opacity": a, "transform": {"local_matrix": col(local)}}));
        let pushed = filter.is_some() || blend.is_some();
        if pushed {
            self.effects.push((filter, blend));
        }
        self.context(id, g, mul(world, local));
        if pushed {
            self.effects.pop();
        }
    }

    fn rect(&mut self, parent: u32, r: [f32; 4], paint: J, opacity: u8) {
        self.put(json!({"parent": parent, "rect": [0., 0., r[2].max(1.0e-3), r[3].max(1.0e-3)], "paint": paint, "opacity": opacity, "transform": {"local_matrix": col([1., 0., 0., 1., r[0], r[1]])}}));
    }

    /// Borders of different colours: each side is the trapezoid between the
    /// outer and the padding edge, meeting its neighbours on the corner
    /// diagonals (so a zero-size box with one coloured side is a triangle).
    fn border_sides(&mut self, parent: u32, r: [f32; 4], bw: [f32; 4], cols: [[u8; 4]; 4]) {
        let (w, h) = (r[2].max(1.0e-3), r[3].max(1.0e-3));
        let (t, rt, b, l) = (bw[0], bw[1], bw[2], bw[3]);
        let o = [(0., 0.), (w, 0.), (w, h), (0., h)];
        let i = [(l, t), (w - rt, t), (w - rt, h - b), (l, h - b)];
        let quads = [[o[0], o[1], i[1], i[0]], [o[1], o[2], i[2], i[1]], [o[2], o[3], i[3], i[2]], [o[3], o[0], i[0], i[3]]];
        let mut vertices = Vec::new();
        for (side, q) in quads.iter().enumerate() {
            let col = cols[side];
            if bw[side] <= 0. || col[3] == 0 {
                continue;
            }
            let c = col.map(|v| v as f32 / 255.);
            for p in [q[0], q[1], q[2], q[0], q[2], q[3]] {
                vertices.push(json!({"position": [p.0, p.1, 0., 1.], "uv": [0., 0.], "color": c}));
            }
        }
        if vertices.is_empty() {
            return;
        }
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        self.rect(parent, [r[0], r[1], w, h], json!({"kind": "projected_mesh", "frame": {"size": [w, h], "parts": [{"vertices": vertices, "indices": indices}]}}), 255);
    }

    /// The outline of a rounded box: `width` inside its edge, as a mesh.
    fn rounded_ring(&mut self, parent: u32, r: [f32; 4], width: f32, radius: f32, col: [u8; 4]) {
        let (w, h) = (r[2].max(1.), r[3].max(1.));
        let outline = |inset: f32| -> Vec<(f32, f32)> {
            let rad = (radius - inset).min((w - 2. * inset) / 2.).min((h - 2. * inset) / 2.).max(0.);
            let mut pts = Vec::new();
            for (cx, cy, a0) in [(w - inset - rad, inset + rad, -90f32), (w - inset - rad, h - inset - rad, 0.), (inset + rad, h - inset - rad, 90.), (inset + rad, inset + rad, 180.)] {
                for i in 0..=6 {
                    let a = (a0 + 15. * i as f32).to_radians();
                    pts.push((cx + rad * a.cos(), cy + rad * a.sin()));
                }
            }
            pts
        };
        let (outer, inner) = (outline(0.), outline(width.min(w / 2.).min(h / 2.)));
        let c = col.map(|v| v as f32 / 255.);
        let mut vertices = Vec::new();
        for i in 0..outer.len() {
            let j = (i + 1) % outer.len();
            for p in [outer[i], outer[j], inner[j], outer[i], inner[j], inner[i]] {
                vertices.push(json!({"position": [p.0, p.1, 0., 1.], "uv": [0., 0.], "color": c}));
            }
        }
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        self.rect(parent, [r[0], r[1], w, h], json!({"kind": "projected_mesh", "frame": {"size": [w, h], "parts": [{"vertices": vertices, "indices": indices}]}}), 255);
    }

    /// A vertical two-colour fill with rounded corners, as a mesh.
    fn rounded(&mut self, parent: u32, r: [f32; 4], top: [u8; 4], bottom: [u8; 4], radius: f32) {
        let (w, h) = (r[2].max(1.), r[3].max(1.));
        let rad = radius.min(w / 2.).min(h / 2.).max(0.);
        let lerp = |t: f32| -> [f32; 4] { [0, 1, 2, 3].map(|i| (top[i] as f32 + (bottom[i] as f32 - top[i] as f32) * t) / 255.) };
        let mut pts: Vec<(f32, f32)> = Vec::new();
        if rad <= 0. {
            pts = vec![(0., 0.), (w, 0.), (w, h), (0., h)];
        } else {
            for (cx, cy, a0) in [(w - rad, rad, -90f32), (w - rad, h - rad, 0.), (rad, h - rad, 90.), (rad, rad, 180.)] {
                for i in 0..=6 {
                    let a = (a0 + 15. * i as f32).to_radians();
                    pts.push((cx + rad * a.cos(), cy + rad * a.sin()));
                }
            }
        }
        let c = (w / 2., h / 2.);
        let mut vertices = Vec::new();
        for i in 0..pts.len() {
            for p in [c, pts[i], pts[(i + 1) % pts.len()]] {
                vertices.push(json!({"position": [p.0, p.1, 0., 1.], "uv": [0., 0.], "color": lerp(p.1 / h)}));
            }
        }
        let indices: Vec<u32> = (0..vertices.len() as u32).collect();
        self.rect(parent, [r[0], r[1], w, h], json!({"kind": "projected_mesh", "frame": {"size": [w, h], "parts": [{"vertices": vertices, "indices": indices}]}}), 255);
    }

    /// Background, border and picture of an element.
    fn decoration(&mut self, id: Id, layer: u32, world: M) {
        let Some(b) = self.info(id).cloned() else { return };
        let c = &b.comp;
        let r = b.rect;
        let (x0, y0) = apply(world, r[0], r[1]);
        let (x1, y1) = apply(world, r[0] + r[2], r[1] + r[3]);
        if c.visible && (!b.inline || c.display == Display::InlineBlock) || self.dom().node(id).action.is_some() {
            self.hits.push(HitBox { node: id, rect: [x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs()], pointer: c.pointer });
        }
        if !c.visible || b.inline && c.display != Display::InlineBlock && !matches!(self.dom().node(id).kind, Kind::Img(_)) {
            return;
        }
        if let Some((t, bt)) = c.gradient {
            self.rounded(layer, r, t, bt, c.radius);
        } else if let Some(bg) = c.bg.filter(|bg| bg[3] > 0) {
            if c.radius > 0. {
                self.rounded(layer, r, bg, bg, c.radius);
            } else {
                self.rect(layer, r, json!({"kind": "solid", "color": [bg[0], bg[1], bg[2], 255]}), bg[3]);
            }
        }
        let bw = c.border;
        if bw.iter().any(|w| *w > 0.) {
            let cols = c.border_colors;
            if c.radius > 0. && cols.iter().all(|k| *k == cols[0]) && bw.iter().all(|w| *w == bw[0]) {
                self.rounded_ring(layer, r, bw[0], c.radius, cols[0]);
            } else if cols.iter().all(|k| *k == cols[0]) {
                let col = cols[0];
                for (rr, w) in [([r[0], r[1], r[2], bw[0]], bw[0]), ([r[0], r[1] + r[3] - bw[2], r[2], bw[2]], bw[2]), ([r[0], r[1], bw[3], r[3]], bw[3]), ([r[0] + r[2] - bw[1], r[1], bw[1], r[3]], bw[1])] {
                    if w > 0. && col[3] > 0 {
                        self.rect(layer, rr, json!({"kind": "solid", "color": [col[0], col[1], col[2], 255]}), col[3]);
                    }
                }
            } else {
                self.border_sides(layer, r, bw, cols);
            }
        }
        if let Some(src) = &c.bg_image
            && let Some(asset) = self.layout.env.asset(src)
        {
            let nat = self.layout.env.image_size(src).unwrap_or([r[2], r[3]]);
            let pos = c.bg_position.clone().unwrap_or_default();
            let ir = match c.bg_size {
                BgSize::Stretch => r,
                BgSize::Cover | BgSize::Contain => {
                    let s = if c.bg_size == BgSize::Cover { (r[2] / nat[0]).max(r[3] / nat[1]) } else { (r[2] / nat[0]).min(r[3] / nat[1]) };
                    let (w, h) = (nat[0] * s, nat[1] * s);
                    [r[0] + (r[2] - w) / 2., r[1] + (r[3] - h) / 2., w, h]
                }
                BgSize::Auto => {
                    let x = if pos.contains("right") { r[0] + r[2] - nat[0] } else if pos.contains("center") { r[0] + (r[2] - nat[0]) / 2. } else { r[0] };
                    let y = if pos.contains("bottom") { r[1] + r[3] - nat[1] } else if pos.ends_with("center") || pos == "center" { r[1] + (r[3] - nat[1]) / 2. } else { r[1] };
                    [x, y, nat[0], nat[1]]
                }
            };
            self.rect(layer, ir, json!({"kind": "image", "asset": asset, "tint": [255, 255, 255, 255]}), 255);
        }
        if let Kind::Img(src) = &self.dom().node(id).kind {
            let a = (c.opacity.clamp(0., 1.) * 255.) as u8;
            let a = if self.is_context(id) { 255 } else { a };
            if let Some(paint) = self.layout.env.replaced(src) {
                self.rect(layer, r, paint, a);
            } else if let Some(asset) = self.layout.env.asset(src) {
                self.rect(layer, r, json!({"kind": "image", "asset": asset, "tint": [255, 255, 255, 255]}), a);
            }
        }
    }

    fn text(&mut self, id: Id, layer: u32, world: M) {
        let Some(b) = self.info(id) else { return };
        if b.pieces.is_empty() {
            return;
        }
        let pieces = b.pieces.clone();
        let mut runs: Vec<(String, f32, [u8; 4], bool, Option<([u8; 4], [f32; 2])>, Option<([u8; 4], f32)>, Vec<J>)> = Vec::new();
        for p in &pieces {
            // Link spans are clickable where their characters are.
            if p.owner != id && self.dom().get(p.owner).is_some_and(|o| o.action.is_some()) && p.ch.is_some() {
                let (sx, sy) = apply(world, p.x, p.y - p.em * 0.9);
                self.hits.push(HitBox { node: p.owner, rect: [sx, sy, p.advance, p.em * 1.2], pointer: true });
            }
            if p.alpha <= 0. {
                continue;
            }
            // Inline pictures draw as their own boxes.
            if p.image.is_some() {
                continue;
            }
            let Some(ch) = p.ch else { continue };
            if ch.is_whitespace() || ch.is_control() {
                continue;
            }
            let g = json!({"character": ch.to_string(), "baseline": [p.x, p.y]});
            match runs.last_mut() {
                Some(r) if r.0 == p.font && r.1 == p.size && r.2 == p.color && r.3 == p.bold && r.4 == p.shadow && r.5 == p.edge => r.6.push(g),
                _ => runs.push((p.font.clone(), p.size, p.color, p.bold, p.shadow, p.edge, vec![g])),
            }
        }
        let vp = self.layout.viewport;
        let area = [0., 0., vp[0], vp[1]];
        for (font, size, color, bold, shadow, edge, glyphs) in runs {
            if let Some((sc, off)) = shadow {
                let shifted: Vec<J> = glyphs.iter().map(|g| json!({"character": g["character"], "baseline": [g["baseline"][0].as_f64().unwrap_or(0.) + off[0] as f64, g["baseline"][1].as_f64().unwrap_or(0.) + off[1] as f64]})).collect();
                self.rect(layer, area, json!({"kind": "glyph_run", "font": font, "size": size, "color": [sc[0], sc[1], sc[2], 255], "bold": bold, "glyphs": shifted}), sc[3]);
            }
            let mut run = json!({"kind": "glyph_run", "font": font, "size": size, "color": [color[0], color[1], color[2], 255], "bold": bold, "glyphs": glyphs});
            if let Some((ec, ew)) = edge {
                run["outline"] = json!({"color": ec, "radius": ew.round().clamp(1., 16.) as u8, "kernel": "disk"});
            }
            self.rect(layer, area, run, color[3]);
        }
    }
}

/// The topmost hit box under a point (paint order is drawing order).
pub fn hit(hits: &[HitBox], x: f32, y: f32) -> Option<Id> {
    hits.iter().rev().find(|h| h.pointer && x >= h.rect[0] && y >= h.rect[1] && x < h.rect[0] + h.rect[2] && y < h.rect[1] + h.rect[3]).map(|h| h.node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dom::{Dom, Kind, Position};

    struct E;
    impl Env for E {
        fn image_size(&self, _: &str) -> Option<[f32; 2]> {
            Some([64., 64.])
        }
        fn asset(&self, s: &str) -> Option<String> {
            Some(s.to_string())
        }
        fn font(&self, _: &str, size: f32, _: bool) -> FontInfo {
            FontInfo { alias: "default".into(), raster: size, ascent: size * 0.8, descent: size * 0.2 }
        }
        fn advance(&self, f: &FontInfo, _: char) -> f32 {
            f.raster
        }
        fn animation(&self, _: Id, _: [f32; 2], _: f32) -> Option<AnimSample> {
            None
        }
    }

    #[test]
    fn absolute_shrinks_to_its_picture_and_text_wraps() {
        let mut d = Dom::new();
        let root = d.root;
        d.style(root).width = Some(1280.);
        d.style(root).height = Some(720.);
        let b = d.create(Kind::Div);
        d.style(b).position = Some(Position::Absolute);
        d.style(b).left = Some(1210.);
        d.style(b).top = Some(650.);
        d.append(root, b);
        let img = d.create(Kind::Img("x.png".into()));
        d.append(b, img);
        let p = d.create(Kind::Div);
        d.style(p).position = Some(Position::Absolute);
        d.style(p).width = Some(100.);
        d.append(root, p);
        let t = d.create(Kind::Text { text: "あいうえおかきくけこ".into(), shown: 10 });
        d.append(p, t);
        let styles = Styles::default();
        let mut l = Layout::new(&d, &styles, None, &E, [1280., 720.]);
        l.run();
        assert_eq!(l.boxes[&b].rect[2], 64.);
        assert_eq!(l.boxes[&img].rect[0], 1210.);
        // 16px characters in 100px: six per line.
        let ys: Vec<f32> = l.boxes[&p].pieces.iter().map(|p| p.y).collect();
        assert_eq!(ys.iter().filter(|y| **y == ys[0]).count(), 6);
    }

    #[test]
    fn after_boxes_draw_border_triangles() {
        let mut d = Dom::new();
        let root = d.root;
        d.style(root).width = Some(400.);
        d.style(root).height = Some(300.);
        let b = d.create(Kind::Div);
        d.add_class(b, "fuki_box");
        for (k, v) in [("position", "absolute"), ("left", "100px"), ("top", "100px"), ("width", "100px"), ("height", "50px")] {
            d.set_css(b, k, v);
        }
        d.append(root, b);
        let sheet = crate::css::Sheet::parse(".fuki_box:after,.fuki_box:before{border: solid transparent; content:''; height:0; width:0; position:absolute; left:20px; bottom:100%} .fuki_box:after{border-color: rgba(0,0,0,0); border-top-width:20px; border-bottom-width:20px; border-left-width:12px; border-right-width:12px; margin-left:-12px; border-bottom-color:#ff0000}");
        let styles = Styles::new(&sheet);
        let generated = crate::style::Cascade { dom: &d, styles: &styles, hovered: None }.with_generated().expect("generated boxes");
        let mut l = Layout::new(&generated, &styles, None, &E, [400., 300.]);
        l.run();
        let after = *generated.node(b).children.last().unwrap();
        assert_eq!(generated.node(after).attrs.get("pseudo").map(String::as_str), Some("after"));
        // bottom:100% puts its 40px box above the bubble; the margin centres it on left:20.
        assert_eq!(l.boxes[&after].rect, [108., 60., 24., 40.]);
        let (ops, _) = Painter::new(Layout::new(&generated, &styles, None, &E, [400., 300.]), IDENTITY).paint();
        let meshes: Vec<&J> = ops.iter().map(|o| &o["layer"]).filter(|o| o["paint"]["kind"] == "projected_mesh").collect();
        assert_eq!(meshes.len(), 1, "only the after box has a visible side");
        let v = &meshes[0]["paint"]["frame"]["parts"][0]["vertices"];
        assert_eq!(v.as_array().unwrap().len(), 6, "one side (two triangles)");
        assert_eq!(v[0]["color"], json!([1.0, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn a_text_box_shows_its_value_and_takes_clicks() {
        let mut d = Dom::new();
        let root = d.root;
        d.style(root).width = Some(960.);
        d.style(root).height = Some(640.);
        crate::parse::append(&mut d, root, "<input class='text_box form' name='f.x' type='text' value='' />");
        let input = *d.node(root).children.last().unwrap();
        for (k, v) in [("left", "380px"), ("top", "350px"), ("width", "260px"), ("height", "40px"), ("position", "absolute")] {
            d.set_css(input, k, v);
        }
        d.set_value(input, "山田");
        let styles = Styles::default();
        let (_, hits) = Painter::new(Layout::new(&d, &styles, None, &E, [960., 640.]), IDENTITY).paint();
        assert_eq!(hit(&hits, 510., 370.), Some(input), "{hits:?}");
    }
}
