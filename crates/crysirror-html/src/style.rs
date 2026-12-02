// SPDX-License-Identifier: MPL-2.0
//! The cascade: a user-agent sheet for the element kinds, the document's
//! style sheets by selector (compound selectors of tag, `#id`, classes and
//! `:hover`, joined by descendant/child combinators; later rules win, no
//! specificity ordering beyond the inline style), then the inline style.
//! Inherited properties (font, colour, line height, letter spacing,
//! text alignment, visibility, white space) pass down.
use crate::css::Sheet;
use crate::dom::{Align, BgSize, Display, Dom, Float, Id, Kind, Margin, Node, Position, Transform, parse_color, parse_display, parse_margin, parse_px};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Computed {
    pub display: Display,
    pub position: Position,
    pub float: Float,
    pub clear: bool,
    pub left: Option<Len>,
    pub top: Option<Len>,
    pub right: Option<Len>,
    pub bottom: Option<Len>,
    pub width: Option<Len>,
    pub height: Option<Len>,
    pub min_width: Option<Len>,
    pub max_width: Option<Len>,
    pub margin: [Margin; 4],
    pub padding: [Len; 4],
    pub border: [f32; 4],
    /// Top, right, bottom, left.
    pub border_colors: [[u8; 4]; 4],
    pub border_box: bool,
    pub overflow_hidden: bool,
    pub opacity: f32,
    pub visible: bool,
    pub z: Option<i64>,
    pub bg: Option<[u8; 4]>,
    pub gradient: Option<([u8; 4], [u8; 4])>,
    pub bg_image: Option<String>,
    pub bg_size: BgSize,
    pub bg_repeat: bool,
    pub bg_position: Option<String>,
    pub radius: f32,
    pub pointer: bool,
    pub transform: Transform,
    pub mirror: bool,
    /// CSS `filter` functions as written.
    pub filter: Option<String>,
    /// `mix-blend-mode`.
    pub blend: Option<String>,
    // Inherited.
    pub font_size: f32,
    pub color: [u8; 4],
    pub face: String,
    pub bold: bool,
    pub italic: bool,
    pub shadow: Option<([u8; 4], [f32; 2])>,
    pub edge: Option<([u8; 4], f32)>,
    pub line_height: Option<f32>,
    pub letter_spacing: f32,
    pub align: Align,
    /// `text-align: -webkit-center` (`align=center`): blocks centre too.
    pub center_blocks: bool,
    pub nowrap: bool,
    pub pre: bool,
}

/// A length: pixels or a percentage of the containing block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Len {
    Px(f32),
    Pct(f32),
}

impl Len {
    pub fn px(&self, base: f32) -> f32 {
        match *self {
            Len::Px(v) => v,
            Len::Pct(p) => p * base / 100.,
        }
    }
}

fn len(v: &str, font: f32) -> Option<Len> {
    let v = v.trim();
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse().ok().map(Len::Pct);
    }
    if let Some(e) = v.strip_suffix("rem") {
        return e.trim().parse::<f32>().ok().map(|x| Len::Px(x * 16.));
    }
    if let Some(e) = v.strip_suffix("em") {
        return e.trim().parse::<f32>().ok().map(|x| Len::Px(x * font));
    }
    if let Some(e) = v.strip_suffix("vw").or_else(|| v.strip_suffix("vh")) {
        return e.trim().parse::<f32>().ok().map(Len::Pct);
    }
    parse_px(v, 0.).map(Len::Px)
}

pub fn margin_px(m: Margin, base: f32) -> f32 {
    match m {
        Margin::Px(v) => v,
        Margin::Pct(p) => p * base / 100.,
        Margin::Auto => 0.,
    }
}

#[derive(Clone, Debug)]
struct Selector {
    parts: Vec<(Option<String>, Option<String>, Vec<String>, bool)>,
    /// `::before` / `::after` (also the one-colon CSS2 form).
    pseudo: Option<&'static str>,
}

fn parse_selector(s: &str) -> Option<Selector> {
    let mut parts = Vec::new();
    let mut pseudo = None;
    let s = s.trim();
    let s = match ["::before", "::after", ":before", ":after"].iter().find(|p| s.ends_with(**p)) {
        Some(p) => {
            pseudo = Some(if p.ends_with("before") { "before" } else { "after" });
            &s[..s.len() - p.len()]
        }
        None => s,
    };
    for raw in s.replace('>', " ").split_whitespace() {
        let (mut tag, mut id, mut classes, mut hover) = (None, None, Vec::new(), false);
        let mut rest = raw;
        if rest.contains('[') || rest.contains('*') || rest.contains('+') || rest.contains('~') {
            return None;
        }
        if let Some(p) = rest.find(':') {
            match &rest[p + 1..] {
                "hover" => hover = true,
                _ => return None,
            }
            rest = &rest[..p];
        }
        let mut cur = String::new();
        let mut kind = 't';
        for c in rest.chars().chain(std::iter::once('\0')) {
            if c == '.' || c == '#' || c == '\0' {
                if !cur.is_empty() {
                    match kind {
                        't' => tag = Some(cur.to_ascii_lowercase()),
                        '#' => id = Some(cur.clone()),
                        _ => classes.push(cur.clone()),
                    }
                }
                cur.clear();
                kind = c;
            } else {
                cur.push(c);
            }
        }
        parts.push((tag, id, classes, hover));
    }
    if parts.is_empty() { None } else { Some(Selector { parts, pseudo }) }
}

type Rule = (Selector, Vec<(String, String)>, usize);

/// Rules indexed by the rightmost compound's first class, id or tag.
#[derive(Debug, Default)]
pub struct Styles {
    by_class: BTreeMap<String, Vec<Rule>>,
    by_id: BTreeMap<String, Vec<Rule>>,
    by_tag: BTreeMap<String, Vec<Rule>>,
    /// `::before`/`::after` rules, matched against the originating element.
    pseudo: Vec<Rule>,
}

impl Styles {
    pub fn new(sheet: &Sheet) -> Self {
        let mut s = Styles::default();
        for (i, (sel, decls)) in sheet.rules.iter().enumerate() {
            let Some(p) = parse_selector(sel) else { continue };
            let last = p.parts.last().expect("part");
            let r = (p.clone(), decls.clone(), i);
            if p.pseudo.is_some() {
                s.pseudo.push(r);
            } else if let Some(c) = last.2.first() {
                s.by_class.entry(c.clone()).or_default().push(r);
            } else if let Some(id) = &last.1 {
                s.by_id.entry(id.clone()).or_default().push(r);
            } else if let Some(t) = &last.0 {
                s.by_tag.entry(t.clone()).or_default().push(r);
            }
        }
        s
    }
}

pub fn tag_of(n: &Node) -> &str {
    if let Some(t) = n.attrs.get("tag") {
        return t;
    }
    match n.kind {
        Kind::Img(_) => "img",
        Kind::Span => "span",
        Kind::Br => "br",
        Kind::Text { .. } => "#text",
        Kind::Ruby { .. } => "ruby",
        Kind::Div => "div",
    }
}

fn compound(n: &Node, part: &(Option<String>, Option<String>, Vec<String>, bool), hovered: bool) -> bool {
    if part.3 && !hovered {
        return false;
    }
    if let Some(t) = &part.0
        && tag_of(n) != t
    {
        return false;
    }
    if let Some(id) = &part.1
        && n.attrs.get("id") != Some(id)
    {
        return false;
    }
    part.2.iter().all(|c| n.has_class(c))
}

/// The user-agent display of an element.
pub fn default_display(n: &Node) -> Display {
    match n.kind {
        Kind::Text { .. } | Kind::Br | Kind::Ruby { .. } => Display::Inline,
        Kind::Img(_) => Display::Inline,
        Kind::Span => match tag_of(n) {
            "p" => Display::Block,
            _ => Display::Inline,
        },
        Kind::Div => match tag_of(n) {
            "li" => Display::ListItem,
            "::before" | "::after" => Display::Inline,
            "table" => Display::Table,
            "tr" => Display::TableRow,
            "td" | "th" => Display::TableCell,
            "input" | "button" | "select" | "textarea" | "canvas" | "video" | "iframe" | "object" => Display::InlineBlock,
            _ => Display::Block,
        },
    }
}

pub struct Cascade<'a> {
    pub dom: &'a Dom,
    pub styles: &'a Styles,
    pub hovered: Option<Id>,
}

impl Cascade<'_> {
    fn selects(&self, id: Id, parts: &[(Option<String>, Option<String>, Vec<String>, bool)], hovered: bool) -> bool {
        if !compound(self.dom.node(id), parts.last().expect("part"), hovered) {
            return false;
        }
        let mut anc = self.dom.ancestors(id).into_iter();
        parts[..parts.len() - 1].iter().rev().all(|p| anc.by_ref().any(|a| compound(self.dom.node(a), p, false)))
    }

    fn pseudo_rules(&self, origin: Id, kind: &str) -> Vec<&Rule> {
        let hovered = self.hovered.is_some_and(|h| self.dom.alive(h) && (h == origin || self.dom.ancestors(h).contains(&origin)));
        self.styles.pseudo.iter().filter(|r| r.0.pseudo == Some(kind) && self.selects(origin, &r.0.parts, hovered)).collect()
    }

    /// The generated `::before`/`::after` boxes of the document, as a copy
    /// to lay out: each is a child (first or last) of its element whose
    /// rules give `content` other than `none`/`normal`; a quoted string
    /// is its text. `None` when there are none. New ids follow
    /// `dom.slots()` so they never alias the document's elements.
    pub fn with_generated(&self) -> Option<Dom> {
        if self.styles.pseudo.is_empty() {
            return None;
        }
        let mut out: Option<Dom> = None;
        for id in self.dom.descendants(self.dom.root) {
            if matches!(self.dom.node(id).kind, Kind::Text { .. } | Kind::Br | Kind::Img(_) | Kind::Ruby { .. }) || self.dom.node(id).attrs.contains_key("pseudo") {
                continue;
            }
            for kind in ["before", "after"] {
                let rules = self.pseudo_rules(id, kind);
                let content = rules.iter().flat_map(|r| r.1.iter()).filter(|(k, _)| k == "content").map(|(_, v)| v.trim()).last();
                let Some(content) = content.filter(|c| !matches!(*c, "none" | "normal")) else { continue };
                let d = out.get_or_insert_with(|| self.dom.clone());
                let g = d.create_fresh(Kind::Div);
                d.node_mut(g).attrs.insert("tag".into(), format!("::{kind}"));
                d.node_mut(g).attrs.insert("pseudo".into(), kind.into());
                let text = content.trim_matches(['"', '\'']);
                if !text.is_empty() {
                    let len = text.chars().count();
                    let t = d.create_fresh(Kind::Text { text: text.to_string(), shown: len });
                    d.append(g, t);
                }
                if kind == "before" { d.prepend(id, g) } else { d.append(id, g) }
            }
        }
        out
    }

    fn matching(&self, id: Id) -> Vec<&Rule> {
        let n = self.dom.node(id);
        if let Some(kind) = n.attrs.get("pseudo") {
            let Some(origin) = n.parent else { return Vec::new() };
            let mut out = self.pseudo_rules(origin, kind);
            out.sort_by_key(|r| r.2);
            return out;
        }
        let hovered = self.hovered.is_some_and(|h| self.dom.alive(h) && (h == id || self.dom.ancestors(h).contains(&id)));
        let mut lists: Vec<&Vec<Rule>> = Vec::new();
        for c in &n.classes {
            if let Some(l) = self.styles.by_class.get(c) {
                lists.push(l);
            }
        }
        if let Some(l) = n.attrs.get("id").and_then(|i| self.styles.by_id.get(i)) {
            lists.push(l);
        }
        if let Some(l) = self.styles.by_tag.get(tag_of(n)) {
            lists.push(l);
        }
        let mut out: Vec<&Rule> = Vec::new();
        for l in lists {
            for r in l {
                let parts = &r.0.parts;
                if !compound(n, parts.last().expect("part"), hovered) {
                    continue;
                }
                let mut anc = self.dom.ancestors(id).into_iter();
                if parts[..parts.len() - 1].iter().rev().all(|p| anc.by_ref().any(|a| compound(self.dom.node(a), p, false))) {
                    out.push(r);
                }
            }
        }
        out.sort_by_key(|r| r.2);
        out.dedup_by_key(|r| r.2);
        out
    }

    /// Computed style of `id` under the parent's computed style.
    pub fn compute(&self, id: Id, parent: Option<&Computed>) -> Computed {
        let n = self.dom.node(id);
        let s = &n.style;
        let p = parent;
        let mut c = Computed {
            display: default_display(n),
            position: Position::Static,
            float: Float::None,
            clear: false,
            left: None,
            top: None,
            right: None,
            bottom: None,
            width: None,
            height: None,
            min_width: None,
            max_width: None,
            margin: [Margin::Px(0.); 4],
            padding: [Len::Px(0.); 4],
            border: [0.; 4],
            border_colors: [[0, 0, 0, 255]; 4],
            border_box: false,
            overflow_hidden: false,
            opacity: 1.,
            visible: p.is_none_or(|p| p.visible),
            z: None,
            bg: None,
            gradient: None,
            bg_image: None,
            bg_size: BgSize::Auto,
            bg_repeat: true,
            bg_position: None,
            radius: 0.,
            pointer: p.is_none_or(|p| p.pointer),
            transform: Transform::default(),
            mirror: false,
            filter: None,
            blend: None,
            font_size: p.map_or(16., |p| p.font_size),
            color: p.map_or([0, 0, 0, 255], |p| p.color),
            face: p.map_or(String::new(), |p| p.face.clone()),
            bold: p.is_some_and(|p| p.bold),
            italic: p.is_some_and(|p| p.italic),
            shadow: p.and_then(|p| p.shadow),
            edge: p.and_then(|p| p.edge),
            line_height: p.and_then(|p| p.line_height),
            letter_spacing: p.map_or(0., |p| p.letter_spacing),
            align: p.map_or(Align::Left, |p| p.align),
            center_blocks: p.is_some_and(|p| p.center_blocks),
            nowrap: p.is_some_and(|p| p.nowrap),
            pre: p.is_some_and(|p| p.pre),
        };
        // UA sheet.
        match tag_of(n) {
            "b" | "strong" | "th" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => c.bold = true,
            "i" | "em" => c.italic = true,
            "ul" | "ol" => {
                c.margin[0] = Margin::Px(16.);
                c.margin[2] = Margin::Px(16.);
                c.padding[3] = Len::Px(40.);
            }
            "p" if !n.classes.is_empty() || n.style.position.is_none() => {}
            "center" => c.align = Align::Center,
            "input" | "textarea" | "select" => {
                c.border = [2.; 4];
                c.border_colors = [[118, 118, 118, 255]; 4];
                c.padding = [Len::Px(1.), Len::Px(2.), Len::Px(1.), Len::Px(2.)];
                c.bg = Some([255, 255, 255, 255]);
                c.color = [0, 0, 0, 255];
                c.font_size = 13.333;
                c.nowrap = n.attrs.get("tag").is_some_and(|t| t != "textarea");
                c.overflow_hidden = true;
            }
            _ => {}
        }
        if n.attrs.get("align").is_some_and(|a| a == "center") {
            c.align = Align::Center;
            c.center_blocks = true;
        }
        if let Kind::Text { .. } = n.kind {
            return c;
        }
        let rules = self.matching(id);
        // Font size first: `em` lengths use the element's own size.
        for r in &rules {
            for (k, v) in &r.1 {
                if k == "font-size" || k == "font" {
                    self.decl(&mut c, k, v, p);
                }
            }
        }
        if let Some(v) = s.font.size {
            c.font_size = v;
        }
        let fs = c.font_size;
        for r in &rules {
            for (k, v) in &r.1 {
                if k != "font-size" {
                    self.decl(&mut c, k, v, p);
                }
            }
        }
        c.font_size = fs;
        self.inline(&mut c, n);
        // An absolutely positioned inline box is a block (CSS 2.1 §9.7).
        if matches!(c.position, Position::Absolute | Position::Fixed) && c.display == Display::Inline {
            c.display = Display::Block;
        }
        c
    }

    fn inline(&self, c: &mut Computed, n: &Node) {
        let s = &n.style;
        if let Some(v) = s.font.color {
            c.color = v;
        }
        if let Some(v) = &s.font.face {
            c.face = v.clone();
        }
        if let Some(v) = s.font.bold {
            c.bold = v;
        }
        if let Some(v) = s.font.italic {
            c.italic = v;
        }
        if let Some(v) = s.font.shadow {
            c.shadow = Some((v, [2., 2.]));
            c.edge = None;
        }
        if let Some(v) = s.font.edge {
            c.edge = Some(v);
            c.shadow = None;
        }
        if let Some(d) = s.display_kind {
            c.display = d;
        }
        if !s.display {
            c.display = Display::None;
        }
        if let Some(p) = s.position {
            c.position = p;
        }
        if let Some(f) = s.float {
            c.float = f;
        }
        if let Some(cl) = s.clear {
            c.clear = cl;
        }
        if let Some(o) = s.overflow_hidden {
            c.overflow_hidden = o;
        }
        for i in 0..4 {
            if let Some(m) = s.margin[i] {
                c.margin[i] = m;
            }
            if s.padding[i] != 0. {
                c.padding[i] = Len::Px(s.padding[i]);
            }
        }
        if let Some(v) = s.left {
            c.left = Some(Len::Px(v));
        }
        if let Some(v) = s.top {
            c.top = Some(Len::Px(v));
        }
        if let Some(v) = s.right {
            c.right = Some(Len::Px(v));
        }
        if let Some(v) = s.bottom {
            c.bottom = Some(Len::Px(v));
        }
        if let Some(v) = s.width {
            c.width = Some(Len::Px(v));
        }
        if let Some(v) = s.height {
            c.height = Some(Len::Px(v));
        }
        if s.opacity != 1. {
            c.opacity = s.opacity;
        }
        if !s.visible {
            c.visible = false;
        }
        if s.z_index.is_some() {
            c.z = s.z_index;
        }
        if s.bg_color.is_some() {
            c.bg = s.bg_color;
            c.gradient = None;
        }
        if s.bg_image.is_some() {
            c.bg_image = s.bg_image.clone();
            c.bg_size = s.bg_size;
        }
        if !s.bg_repeat {
            c.bg_repeat = false;
        }
        if let Some(v) = s.line_height {
            c.line_height = Some(v);
        }
        if let Some(v) = s.letter_spacing {
            c.letter_spacing = v;
        }
        if let Some(a) = s.text_align {
            c.align = a;
            c.center_blocks = false;
        }
        if s.border_radius > 0. {
            c.radius = s.border_radius;
        }
        if let Some((w, col)) = s.border {
            c.border = [w; 4];
            c.border_colors = [col; 4];
        }
        if !s.pointer_events {
            c.pointer = false;
        }
        if !s.transform.is_identity() || s.transform.origin != [0.5, 0.5] {
            c.transform = s.transform.clone();
        }
        if s.filter.is_some() {
            c.filter = s.filter.clone();
        }
        if s.blend.is_some() {
            c.blend = s.blend.clone();
        }
        for (k, v) in &s.extra {
            self.decl(c, k, v, None);
        }
        if n.has_class("reflect") {
            c.mirror = true;
        }
    }

    fn decl(&self, c: &mut Computed, k: &str, v: &str, parent: Option<&Computed>) {
        let fs = c.font_size;
        let l = |v: &str| len(v, fs);
        match k {
            "display" => {
                if let Some(d) = parse_display(v) {
                    c.display = d;
                }
            }
            "position" => {
                c.position = match v {
                    "absolute" => Position::Absolute,
                    "relative" => Position::Relative,
                    "fixed" => Position::Fixed,
                    _ => Position::Static,
                }
            }
            "float" => {
                c.float = match v {
                    "left" => Float::Left,
                    "right" => Float::Right,
                    _ => Float::None,
                }
            }
            "clear" => c.clear = v != "none",
            "overflow" | "overflow-y" | "overflow-x" => c.overflow_hidden = v != "visible",
            "left" => c.left = l(v),
            "top" => c.top = l(v),
            "right" => c.right = l(v),
            "bottom" => c.bottom = l(v),
            "width" => c.width = if v == "auto" { None } else { l(v) },
            "height" => c.height = if v == "auto" { None } else { l(v) },
            "min-width" => c.min_width = l(v),
            "max-width" => c.max_width = if v.trim() == "none" { None } else { l(v) },
            "margin" => {
                let m: Vec<Margin> = v.split_whitespace().map(|x| em_margin(x, fs)).collect();
                if let Some(mm) = four(&m) {
                    c.margin = mm;
                }
            }
            "margin-top" => c.margin[0] = em_margin(v, fs),
            "margin-right" => c.margin[1] = em_margin(v, fs),
            "margin-bottom" => c.margin[2] = em_margin(v, fs),
            "margin-left" => c.margin[3] = em_margin(v, fs),
            "padding" => {
                let p: Vec<Len> = v.split_whitespace().map(|x| l(x).unwrap_or(Len::Px(0.))).collect();
                if let Some(pp) = four(&p) {
                    c.padding = pp;
                }
            }
            "padding-top" => c.padding[0] = l(v).unwrap_or(Len::Px(0.)),
            "padding-right" => c.padding[1] = l(v).unwrap_or(Len::Px(0.)),
            "padding-bottom" => c.padding[2] = l(v).unwrap_or(Len::Px(0.)),
            "padding-left" => c.padding[3] = l(v).unwrap_or(Len::Px(0.)),
            "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
                let sides: &[usize] = match k {
                    "border" => &[0, 1, 2, 3],
                    "border-top" => &[0],
                    "border-right" => &[1],
                    "border-bottom" => &[2],
                    _ => &[3],
                };
                let none = v == "none" || v == "0";
                // `medium` (3px) when only a style or colour is given.
                let w = if none { 0. } else { v.split_whitespace().find_map(|t| len(t, fs).map(|x| x.px(0.))).unwrap_or(3.) };
                // The colour defaults to `currentColor`.
                let col = if none { None } else { Some(first_color(v).unwrap_or(c.color)) };
                for &i in sides {
                    c.border[i] = w;
                    if let Some(col) = col {
                        c.border_colors[i] = col;
                    }
                }
            }
            "border-width" => {
                let ws: Vec<f32> = v.split_whitespace().filter_map(|t| len(t, fs).map(|x| x.px(0.))).collect();
                if let Some(four) = four_sides(&ws) {
                    c.border = four;
                }
            }
            "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
                if let Some(w) = len(v, fs) {
                    c.border[side_index(k)] = w.px(0.);
                }
            }
            "border-color" => {
                let cols: Vec<[u8; 4]> = color_list(v);
                if let Some(four) = four_sides(&cols) {
                    c.border_colors = four;
                }
            }
            "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
                if let Some(col) = first_color(v) {
                    c.border_colors[side_index(k)] = col;
                }
            }
            "border-style" if v.split_whitespace().all(|t| t == "none" || t == "hidden") => c.border = [0.; 4],
            "border-radius" => c.radius = l(v.split_whitespace().next().unwrap_or("0")).map_or(0., |x| x.px(0.)),
            "box-sizing" => c.border_box = v == "border-box",
            "opacity" => c.opacity = v.parse().unwrap_or(1.),
            "visibility" => c.visible = v != "hidden",
            "z-index" => c.z = v.parse().ok(),
            "color" => {
                if let Some(x) = first_color(v) {
                    c.color = x;
                }
            }
            "background-color" => {
                c.bg = first_color(v);
            }
            "background" | "background-image" => {
                if let Some(g) = gradient(v) {
                    c.gradient = Some(g);
                } else if let Some(u) = v.find("url(") {
                    let rest = &v[u + 4..];
                    let url = rest[..rest.find(')').unwrap_or(rest.len())].trim_matches(['"', '\'', ' ']);
                    c.bg_image = Some(url.trim_start_matches("./").to_string());
                    if k == "background" {
                        c.bg = first_color(&v[..u]);
                    }
                } else if v == "none" {
                    c.bg_image = None;
                    c.gradient = None;
                    if k == "background" {
                        c.bg = None;
                    }
                } else if k == "background" {
                    c.bg = first_color(v);
                    c.gradient = None;
                }
                if k == "background" && v.contains("no-repeat") {
                    c.bg_repeat = false;
                }
            }
            "background-size" => {
                c.bg_size = match v {
                    "100% 100%" | "100%" => BgSize::Stretch,
                    "cover" => BgSize::Cover,
                    "contain" => BgSize::Contain,
                    _ => BgSize::Auto,
                }
            }
            "background-repeat" => c.bg_repeat = v != "no-repeat",
            "background-position" => c.bg_position = Some(v.to_string()),
            "font-size" => {
                let base = parent.map_or(16., |p| p.font_size);
                if let Some(x) = len(v, base) {
                    c.font_size = x.px(base);
                } else {
                    c.font_size = match v {
                        "xx-small" => 9.,
                        "x-small" => 10.,
                        "small" => 13.,
                        "medium" => 16.,
                        "large" => 18.,
                        "x-large" => 24.,
                        "xx-large" => 32.,
                        _ => c.font_size,
                    };
                }
            }
            "font" => {
                let base = parent.map_or(16., |p| p.font_size);
                for tok in v.split_whitespace() {
                    let size = tok.split('/').next().unwrap_or("");
                    if (size.ends_with("px") || size.ends_with("em") || size.ends_with('%'))
                        && let Some(x) = len(size, base)
                    {
                        c.font_size = x.px(base);
                        if let Some((_, rest)) = v.split_once(tok) {
                            c.face = rest.trim().to_string();
                        }
                        if let Some(lh) = tok.split('/').nth(1) {
                            c.line_height = line_height(lh, c.font_size);
                        }
                        break;
                    }
                }
                if v.contains("bold") {
                    c.bold = true;
                }
            }
            "font-family" => c.face = v.to_string(),
            "font-weight" => c.bold = v == "bold" || v == "bolder" || v.parse::<u32>().is_ok_and(|w| w >= 600),
            "font-style" => c.italic = v == "italic",
            "line-height" => c.line_height = line_height(v, fs),
            "letter-spacing" => c.letter_spacing = l(v).map_or(0., |x| x.px(0.)),
            "text-align" => {
                c.center_blocks = false;
                c.align = match v {
                    "center" | "-webkit-center" => Align::Center,
                    "right" | "-webkit-right" => Align::Right,
                    _ => Align::Left,
                };
                c.center_blocks = v == "-webkit-center";
            }
            "text-shadow" => {
                if v == "none" {
                    c.shadow = None;
                } else {
                    let nums: Vec<f32> = v.split_whitespace().filter_map(|t| len(t, fs).map(|x| x.px(0.))).collect();
                    if let Some(col) = first_color(v) {
                        c.shadow = Some((col, [nums.first().copied().unwrap_or(0.), nums.get(1).copied().unwrap_or(0.)]));
                    }
                }
            }
            "white-space" => {
                c.nowrap = v == "nowrap" || v == "pre";
                c.pre = v.starts_with("pre");
            }
            "pointer-events" => c.pointer = v != "none",
            "transform" | "-webkit-transform" => c.transform = crate::dom::parse_transform(v, c.transform.origin),
            "transform-origin" => {}
            "filter" | "-webkit-filter" => c.filter = if v == "none" || v.is_empty() || v.starts_with("progid:") { None } else { Some(v.to_string()) },
            "mix-blend-mode" => c.blend = if v == "normal" || v.is_empty() { None } else { Some(v.to_string()) },
            _ => {}
        }
    }
}

fn four<T: Copy>(v: &[T]) -> Option<[T; 4]> {
    Some(match v.len() {
        1 => [v[0]; 4],
        2 => [v[0], v[1], v[0], v[1]],
        3 => [v[0], v[1], v[2], v[1]],
        4 => [v[0], v[1], v[2], v[3]],
        _ => return None,
    })
}

fn em_margin(v: &str, fs: f32) -> Margin {
    let v = v.trim();
    if let Some(e) = v.strip_suffix("em")
        && !v.ends_with("rem")
    {
        return Margin::Px(e.parse::<f32>().unwrap_or(0.) * fs);
    }
    parse_margin(v)
}

fn line_height(v: &str, fs: f32) -> Option<f32> {
    let v = v.trim();
    if v == "normal" {
        return None;
    }
    if let Some(p) = v.strip_suffix('%') {
        return p.parse::<f32>().ok().map(|x| x * fs / 100.);
    }
    if let Ok(x) = v.parse::<f32>() {
        return Some(x * fs);
    }
    len(v, fs).map(|x| x.px(fs))
}

/// CSS 1–4 value side shorthand → top, right, bottom, left.
fn four_sides<T: Copy>(v: &[T]) -> Option<[T; 4]> {
    Some(match v {
        [a] => [*a; 4],
        [a, b] => [*a, *b, *a, *b],
        [a, b, c] => [*a, *b, *c, *b],
        [a, b, c, d, ..] => [*a, *b, *c, *d],
        [] => return None,
    })
}

fn side_index(k: &str) -> usize {
    if k.contains("top") {
        0
    } else if k.contains("right") {
        1
    } else if k.contains("bottom") {
        2
    } else {
        3
    }
}

/// The colours of a space-separated list (`rgb(...)` kept whole).
fn color_list(v: &str) -> Vec<[u8; 4]> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for ch in v.chars().chain(std::iter::once(' ')) {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if ch.is_whitespace() && depth == 0 {
            if let Some(c) = first_color(&cur) {
                out.push(c);
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    out
}

pub fn first_color(v: &str) -> Option<[u8; 4]> {
    let lower = v.to_ascii_lowercase();
    if let Some(p) = lower.find("rgb") {
        let end = lower[p..].find(')').map_or(lower.len(), |e| p + e + 1);
        return parse_color(&lower[p..end]);
    }
    for tok in v.split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')') {
        if tok.starts_with('#')
            && let Some(c) = parse_color(tok)
        {
            return Some(c);
        }
    }
    v.split_whitespace().find_map(parse_color)
}

pub fn gradient(v: &str) -> Option<([u8; 4], [u8; 4])> {
    let l = v.to_ascii_lowercase();
    if !l.contains("gradient") {
        return None;
    }
    if let (Some(f), Some(t)) = (l.find("from("), l.find("to(")) {
        let a = parse_color(l[f + 5..].split(')').next()?)?;
        let b = parse_color(l[t + 3..].split(')').next()?)?;
        return Some((a, b));
    }
    let inner = &l[l.find('(')? + 1..l.rfind(')')?];
    let mut colors = Vec::new();
    let (mut depth, mut cur) = (0, String::new());
    for ch in inner.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch)
            }
            ')' => {
                depth -= 1;
                cur.push(ch)
            }
            ',' if depth == 0 => {
                if let Some(c) = first_color(&cur) {
                    colors.push(c);
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if let Some(c) = first_color(&cur) {
        colors.push(c);
    }
    if colors.len() >= 2 { Some((colors[0], *colors.last()?)) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascade_order_and_inheritance() {
        let sheet = Sheet::parse(".a { color: #f00; padding: 1em 2em; } .a.b { color: #0f0 } div .c { font-size: 20px } .h:hover { color: #00f }");
        let styles = Styles::new(&sheet);
        let mut d = Dom::new();
        let a = d.create(Kind::Div);
        d.add_class(a, "a b");
        d.append(d.root, a);
        let c = d.create(Kind::Span);
        d.add_class(c, "c");
        d.append(a, c);
        let cx = Cascade { dom: &d, styles: &styles, hovered: None };
        let root = cx.compute(d.root, None);
        let ca = cx.compute(a, Some(&root));
        assert_eq!(ca.color, [0, 255, 0, 255]);
        assert_eq!(ca.padding[1], Len::Px(32.));
        let cc = cx.compute(c, Some(&ca));
        assert_eq!(cc.font_size, 20.);
        assert_eq!(cc.color, [0, 255, 0, 255]);
        assert_eq!(gradient("-webkit-gradient(linear, left top, left bottom, from(#00adee), to(#0078a5))"), Some(([0, 0xad, 0xee, 255], [0, 0x78, 0xa5, 255])));
    }
}
