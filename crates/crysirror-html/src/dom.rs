// SPDX-License-Identifier: MPL-2.0
//! An element tree with inline CSS, for engines that keep their screen
//! as HTML elements (TyranoScript, browser-hosted engines).
//!
//! Elements carry their tag name (`attrs["tag"]`), classes, attributes
//! and the inline style properties the layout ([`crate::layout`])
//! interprets; anything else set through [`Dom::set_css`] is kept in
//! `extra`. Click handlers are opaque [`Action`]s the embedding engine
//! interprets.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Id = usize;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Kind {
    Div,
    /// `img` with its `src` (project-relative path; "" draws nothing).
    Img(String),
    /// Inline container (`span`, `p`, `b`, …): its children flow as text.
    Span,
    /// A run of text characters; `shown` of them are visible (message
    /// characters appear one by one), each with its own opacity while a
    /// per-character fade runs.
    Text { text: String, shown: usize },
    Br,
    /// `ruby` base text with its annotation.
    Ruby { base: String, rt: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    #[default]
    Static,
    Relative,
    Absolute,
    Fixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Display {
    Block,
    Inline,
    InlineBlock,
    Table,
    TableRow,
    TableCell,
    ListItem,
    Flex,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Float {
    #[default]
    None,
    Left,
    Right,
}

/// A margin side: a length, or `auto`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Margin {
    Px(f32),
    Pct(f32),
    Auto,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum BgSize {
    #[default]
    Auto,
    /// `100% 100%`.
    Stretch,
    Cover,
    Contain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Font {
    pub size: Option<f32>,
    pub color: Option<[u8; 4]>,
    pub face: Option<String>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    /// `text-shadow` drop shadow colour (offset 2px 3px blur 2px, the
    /// engine's `shadow` style).
    pub shadow: Option<[u8; 4]>,
    /// Edge colour and width (text-shadow ring or -webkit-text-stroke).
    pub edge: Option<([u8; 4], f32)>,
}

impl Default for Font {
    fn default() -> Self {
        Font { size: None, color: None, face: None, bold: None, italic: None, shadow: None, edge: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub translate: [f32; 2],
    pub scale: [f32; 2],
    pub rotate: f32,
    /// `transform-origin` as fractions of the box (CSS default centre).
    pub origin: [f32; 2],
}

impl Default for Transform {
    fn default() -> Self {
        Transform { translate: [0., 0.], scale: [1., 1.], rotate: 0., origin: [0.5, 0.5] }
    }
}

impl Transform {
    pub fn is_identity(&self) -> bool {
        self.translate == [0., 0.] && self.scale == [1., 1.] && self.rotate == 0.
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub position: Option<Position>,
    /// `display`; `display: none` is `display == false` below.
    pub display_kind: Option<Display>,
    pub float: Option<Float>,
    pub clear: Option<bool>,
    pub margin: [Option<Margin>; 4],
    pub overflow_hidden: Option<bool>,
    pub left: Option<f32>,
    pub top: Option<f32>,
    pub right: Option<f32>,
    pub bottom: Option<f32>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub opacity: f32,
    pub display: bool,
    pub visible: bool,
    pub z_index: Option<i64>,
    pub bg_color: Option<[u8; 4]>,
    pub bg_image: Option<String>,
    pub bg_size: BgSize,
    pub bg_repeat: bool,
    pub font: Font,
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    /// top, right, bottom, left.
    pub padding: [f32; 4],
    pub text_align: Option<Align>,
    pub transform: Transform,
    pub pointer_events: bool,
    pub border_radius: f32,
    pub border: Option<(f32, [u8; 4])>,
    /// CSS `filter` functions as given (`blur(3px) grayscale(100%)`).
    pub filter: Option<String>,
    /// `mix-blend-mode`.
    pub blend: Option<String>,
    /// Anything else set through `.css()`.
    pub extra: BTreeMap<String, String>,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            position: None,
            display_kind: None,
            float: None,
            clear: None,
            margin: [None; 4],
            overflow_hidden: None,
            left: None,
            top: None,
            right: None,
            bottom: None,
            width: None,
            height: None,
            opacity: 1.,
            display: true,
            visible: true,
            z_index: None,
            bg_color: None,
            bg_image: None,
            bg_size: BgSize::Auto,
            bg_repeat: true,
            font: Font::default(),
            line_height: None,
            letter_spacing: None,
            padding: [0.; 4],
            text_align: None,
            transform: Transform::default(),
            pointer_events: true,
            border_radius: 0.,
            border: None,
            filter: None,
            blend: None,
            extra: BTreeMap::new(),
        }
    }
}

/// What a click on an element does; the VM interprets it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// `[button]`, `[glink]`, `[clickable]`, `[link]`: the tag's parameters.
    Tag { tag: String, pm: BTreeMap<String, String> },
    /// The menu button and system screen controls.
    System(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<Id>,
    pub children: Vec<Id>,
    pub classes: Vec<String>,
    pub attrs: BTreeMap<String, String>,
    pub style: Style,
    pub action: Option<Action>,
    /// `enterimg`/hover image of a button; `src` is swapped while hovered.
    pub hover: Option<String>,
    /// Per-character opacity of a `Text` run while its characters fade in.
    pub char_alpha: Vec<f32>,
}

impl Node {
    pub fn new(kind: Kind) -> Self {
        Node { kind, parent: None, children: Vec::new(), classes: Vec::new(), attrs: BTreeMap::new(), style: Style::default(), action: None, hover: None, char_alpha: Vec::new() }
    }

    pub fn has_class(&self, c: &str) -> bool {
        self.classes.iter().any(|x| x == c)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dom {
    nodes: Vec<Option<Node>>,
    free: Vec<Id>,
    pub root: Id,
}

impl Default for Dom {
    fn default() -> Self {
        Self::new()
    }
}

impl Dom {
    pub fn new() -> Self {
        let mut root = Node::new(Kind::Div);
        root.classes.push("tyrano_base".into());
        Dom { nodes: vec![Some(root)], free: Vec::new(), root: 0 }
    }

    pub fn create(&mut self, kind: Kind) -> Id {
        let n = Node::new(kind);
        match self.free.pop() {
            Some(i) => {
                self.nodes[i] = Some(n);
                i
            }
            None => {
                self.nodes.push(Some(n));
                self.nodes.len() - 1
            }
        }
    }

    /// A new element at a slot never used before (not a freed one).
    pub fn create_fresh(&mut self, kind: Kind) -> Id {
        self.nodes.push(Some(Node::new(kind)));
        self.nodes.len() - 1
    }

    /// Ids below this were allocated in this document (live or freed).
    pub fn slots(&self) -> usize {
        self.nodes.len()
    }

    pub fn get(&self, id: Id) -> Option<&Node> {
        self.nodes.get(id).and_then(|n| n.as_ref())
    }

    pub fn get_mut(&mut self, id: Id) -> Option<&mut Node> {
        self.nodes.get_mut(id).and_then(|n| n.as_mut())
    }

    pub fn node(&self, id: Id) -> &Node {
        self.get(id).expect("live element")
    }

    pub fn node_mut(&mut self, id: Id) -> &mut Node {
        self.get_mut(id).expect("live element")
    }

    pub fn alive(&self, id: Id) -> bool {
        self.get(id).is_some()
    }

    pub fn style(&mut self, id: Id) -> &mut Style {
        &mut self.node_mut(id).style
    }

    pub fn append(&mut self, parent: Id, child: Id) {
        self.detach(child);
        self.node_mut(child).parent = Some(parent);
        self.node_mut(parent).children.push(child);
    }

    pub fn prepend(&mut self, parent: Id, child: Id) {
        self.detach(child);
        self.node_mut(child).parent = Some(parent);
        self.node_mut(parent).children.insert(0, child);
    }

    pub fn detach(&mut self, child: Id) {
        if let Some(p) = self.get(child).and_then(|n| n.parent) {
            if let Some(pn) = self.get_mut(p) {
                pn.children.retain(|c| *c != child);
            }
            self.node_mut(child).parent = None;
        }
    }

    /// `.remove()`: the element and its subtree.
    pub fn remove(&mut self, id: Id) {
        if !self.alive(id) || id == self.root {
            return;
        }
        self.detach(id);
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            if let Some(node) = self.nodes[n].take() {
                stack.extend(node.children);
                self.free.push(n);
            }
        }
    }

    /// A form control's `value`: the attribute, shown as its only text
    /// (the placeholder while empty).
    pub fn set_value(&mut self, id: Id, value: &str) {
        self.node_mut(id).attrs.insert("value".into(), value.to_string());
        self.clear_children(id);
        let shown = if value.is_empty() { self.node(id).attrs.get("placeholder").cloned().unwrap_or_default() } else { value.to_string() };
        if !shown.is_empty() {
            let len = shown.chars().count();
            let t = self.create(Kind::Text { text: shown, shown: len });
            self.append(id, t);
        }
    }

    /// `.empty()`.
    pub fn clear_children(&mut self, id: Id) {
        for c in self.node(id).children.clone() {
            self.remove(c);
        }
    }

    /// `.clone()` of a subtree (detached).
    pub fn clone_tree(&mut self, id: Id) -> Id {
        let mut n = self.node(id).clone();
        let children = std::mem::take(&mut n.children);
        n.parent = None;
        let new = self.create(Kind::Div);
        *self.node_mut(new) = n;
        for c in children {
            let cc = self.clone_tree(c);
            self.append(new, cc);
        }
        new
    }

    pub fn add_class(&mut self, id: Id, classes: &str) {
        for c in classes.split_whitespace() {
            if !self.node(id).has_class(c) {
                self.node_mut(id).classes.push(c.to_string());
            }
        }
    }

    pub fn remove_class(&mut self, id: Id, classes: &str) {
        for c in classes.split_whitespace() {
            self.node_mut(id).classes.retain(|x| x != c);
        }
    }

    /// Descendants (pre-order, not `id` itself).
    pub fn descendants(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        let mut stack: Vec<Id> = self.node(id).children.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            out.push(n);
            stack.extend(self.node(n).children.iter().rev());
        }
        out
    }

    /// `.find("." + class)`.
    pub fn find_class(&self, id: Id, class: &str) -> Vec<Id> {
        self.descendants(id).into_iter().filter(|n| self.node(*n).has_class(class)).collect()
    }

    /// The first descendant with every class in `classes`.
    pub fn find_first(&self, id: Id, class: &str) -> Option<Id> {
        self.descendants(id).into_iter().find(|n| self.node(*n).has_class(class))
    }

    /// `$("." + class)` over the whole document.
    pub fn select(&self, class: &str) -> Vec<Id> {
        let mut v = self.find_class(self.root, class);
        if self.node(self.root).has_class(class) {
            v.insert(0, self.root);
        }
        v
    }

    /// Text content of a subtree (`.text()`).
    pub fn text(&self, id: Id) -> String {
        let mut s = String::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            let node = self.node(n);
            match &node.kind {
                Kind::Text { text, .. } => s.push_str(text),
                Kind::Ruby { base, .. } => s.push_str(base),
                _ => {}
            }
            stack.extend(node.children.iter().rev());
        }
        s
    }

    /// Whether the element and every ancestor are displayed.
    pub fn shown(&self, id: Id) -> bool {
        let mut cur = Some(id);
        while let Some(c) = cur {
            let n = self.node(c);
            if !n.style.display {
                return false;
            }
            cur = n.parent;
        }
        true
    }

    pub fn ancestors(&self, id: Id) -> Vec<Id> {
        let mut v = Vec::new();
        let mut cur = self.node(id).parent;
        while let Some(c) = cur {
            v.push(c);
            cur = self.node(c).parent;
        }
        v
    }
}

/// `$.convertColor`: `0xRRGGBB`, `#RRGGBB`, `#RGB`, CSS names, `rgb()`
/// and `rgba()`.
pub fn parse_color(s: &str) -> Option<[u8; 4]> {
    let s = s.trim();
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")).or_else(|| s.strip_prefix('#'));
    if let Some(h) = hex {
        let v = u32::from_str_radix(h, 16).ok()?;
        return Some(match h.len() {
            3 => [((v >> 8) & 15) as u8 * 17, ((v >> 4) & 15) as u8 * 17, (v & 15) as u8 * 17, 255],
            8 => [(v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8, v as u8],
            _ => [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255],
        });
    }
    let l = s.to_ascii_lowercase();
    if let Some(body) = l.strip_prefix("rgba(").or_else(|| l.strip_prefix("rgb(")) {
        let parts: Vec<f32> = body.trim_end_matches(')').split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if parts.len() >= 3 {
            let a = parts.get(3).map_or(255., |a| a * 255.);
            return Some([parts[0] as u8, parts[1] as u8, parts[2] as u8, a.round().clamp(0., 255.) as u8]);
        }
        return None;
    }
    Some(match l.as_str() {
        "black" => [0, 0, 0, 255],
        "white" => [255, 255, 255, 255],
        "red" => [255, 0, 0, 255],
        "green" => [0, 128, 0, 255],
        "blue" => [0, 0, 255, 255],
        "yellow" => [255, 255, 0, 255],
        "gray" | "grey" => [128, 128, 128, 255],
        "silver" => [192, 192, 192, 255],
        "orange" => [255, 165, 0, 255],
        "pink" => [255, 192, 203, 255],
        "purple" => [128, 0, 128, 255],
        "aqua" | "cyan" => [0, 255, 255, 255],
        "navy" => [0, 0, 128, 255],
        "lime" => [0, 255, 0, 255],
        "maroon" => [128, 0, 0, 255],
        "olive" => [128, 128, 0, 255],
        "teal" => [0, 128, 128, 255],
        "fuchsia" | "magenta" => [255, 0, 255, 255],
        "brown" => [165, 42, 42, 255],
        "transparent" => [0, 0, 0, 0],
        "lightblue" => [173, 216, 230, 255],
        "skyblue" => [135, 206, 235, 255],
        "lightskyblue" => [135, 206, 250, 255],
        "darkblue" => [0, 0, 139, 255],
        "darkgray" | "darkgrey" => [169, 169, 169, 255],
        "lightgray" | "lightgrey" => [211, 211, 211, 255],
        "gold" => [255, 215, 0, 255],
        "crimson" => [220, 20, 60, 255],
        "violet" => [238, 130, 238, 255],
        _ => return None,
    })
}

/// A CSS length in px (`12`, `12px`; percentages of `base`).
pub fn parse_px(s: &str, base: f32) -> Option<f32> {
    let s = s.trim();
    if let Some(p) = s.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|v| v * base / 100.);
    }
    let s = s.strip_suffix("px").unwrap_or(s).trim();
    s.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// JS `parseInt` of a decimal string: leading digits, else None (NaN).
pub fn parse_int(s: &str) -> Option<i64> {
    let s = s.trim_start();
    let (neg, body) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let digits: String = body.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let v: i64 = digits.parse().ok()?;
    Some(if neg { -v } else { v })
}

/// JS `parseFloat`.
pub fn parse_float(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let mut end = 0;
    let b = s.as_bytes();
    let mut seen_dot = false;
    let mut seen_e = false;
    while end < b.len() {
        let c = b[end];
        if c.is_ascii_digit() || (end == 0 && (c == b'-' || c == b'+')) {
        } else if c == b'.' && !seen_dot && !seen_e {
            seen_dot = true;
        } else if (c == b'e' || c == b'E') && !seen_e && end > 0 {
            seen_e = true;
            if end + 1 < b.len() && (b[end + 1] == b'-' || b[end + 1] == b'+') {
                end += 1;
            }
        } else {
            break;
        }
        end += 1;
    }
    let mut t = &s[..end];
    while !t.is_empty() && t.parse::<f64>().is_err() {
        t = &t[..t.len() - 1];
    }
    t.parse().ok()
}

impl Dom {
    /// `.css(name, value)` for the properties the engine sets.
    pub fn set_css(&mut self, id: Id, name: &str, value: &str) {
        let st = self.style(id);
        let v = value.trim();
        let px = |v: &str| parse_px(v, 0.);
        match name {
            "left" => st.left = px(v),
            "top" => st.top = px(v),
            "right" => st.right = px(v),
            "bottom" => st.bottom = px(v),
            "width" => st.width = if v == "auto" || v.is_empty() { None } else { px(v) },
            "height" => st.height = if v == "auto" || v.is_empty() { None } else { px(v) },
            "opacity" => st.opacity = v.parse::<f32>().unwrap_or(1.).clamp(0., 1.),
            "display" => {
                st.display = v != "none";
                st.display_kind = parse_display(v);
            }
            "position" => {
                st.position = Some(match v {
                    "absolute" => Position::Absolute,
                    "relative" => Position::Relative,
                    "fixed" => Position::Fixed,
                    _ => Position::Static,
                })
            }
            "float" => {
                st.float = Some(match v {
                    "left" => Float::Left,
                    "right" => Float::Right,
                    _ => Float::None,
                })
            }
            "clear" => st.clear = Some(v != "none"),
            "overflow" | "overflow-y" | "overflow-x" => st.overflow_hidden = Some(v != "visible"),
            "margin" => {
                let m: Vec<Margin> = v.split_whitespace().map(parse_margin).collect();
                st.margin = match m.len() {
                    1 => [Some(m[0]); 4],
                    2 => [Some(m[0]), Some(m[1]), Some(m[0]), Some(m[1])],
                    3 => [Some(m[0]), Some(m[1]), Some(m[2]), Some(m[1])],
                    4 => [Some(m[0]), Some(m[1]), Some(m[2]), Some(m[3])],
                    _ => st.margin,
                };
            }
            "margin-top" => st.margin[0] = Some(parse_margin(v)),
            "margin-right" => st.margin[1] = Some(parse_margin(v)),
            "margin-bottom" => st.margin[2] = Some(parse_margin(v)),
            "margin-left" => st.margin[3] = Some(parse_margin(v)),
            "padding" => {
                let p: Vec<f32> = v.split_whitespace().map(|x| px(x).unwrap_or(0.)).collect();
                st.padding = match p.len() {
                    1 => [p[0]; 4],
                    2 => [p[0], p[1], p[0], p[1]],
                    3 => [p[0], p[1], p[2], p[1]],
                    4 => [p[0], p[1], p[2], p[3]],
                    _ => st.padding,
                };
            }
            "visibility" => st.visible = v != "hidden",
            "z-index" => st.z_index = v.parse::<f64>().ok().map(|z| z as i64),
            "background-color" => st.bg_color = if v.is_empty() || v == "none" { None } else { parse_color(v) },
            "background-image" => {
                st.bg_image = v.strip_prefix("url(").and_then(|s| s.strip_suffix(')')).map(|s| s.trim_matches(['"', '\'']).trim_start_matches("./").to_string())
            }
            "background-size" => {
                st.bg_size = match v {
                    "100% 100%" => BgSize::Stretch,
                    "cover" => BgSize::Cover,
                    "contain" => BgSize::Contain,
                    _ => BgSize::Auto,
                }
            }
            "background-repeat" => st.bg_repeat = v != "no-repeat",
            "font-size" => st.font.size = px(v),
            "color" => st.font.color = parse_color(v),
            "font-family" => st.font.face = Some(v.to_string()),
            "font-weight" => st.font.bold = Some(v == "bold" || v.parse::<u32>().is_ok_and(|w| w >= 600)),
            "font-style" => st.font.italic = Some(v == "italic"),
            "line-height" => st.line_height = px(v),
            "letter-spacing" => st.letter_spacing = px(v),
            "padding-top" => st.padding[0] = px(v).unwrap_or(0.),
            "padding-right" => st.padding[1] = px(v).unwrap_or(0.),
            "padding-bottom" => st.padding[2] = px(v).unwrap_or(0.),
            "padding-left" => st.padding[3] = px(v).unwrap_or(0.),
            "text-align" => {
                st.text_align = Some(match v {
                    "center" => Align::Center,
                    "right" => Align::Right,
                    _ => Align::Left,
                })
            }
            "pointer-events" => st.pointer_events = v != "none",
            "border-radius" => st.border_radius = px(v).unwrap_or(0.),
            "filter" | "-webkit-filter" => st.filter = if v.is_empty() || v == "none" { None } else { Some(v.to_string()) },
            "mix-blend-mode" => st.blend = if v.is_empty() || v == "normal" { None } else { Some(v.to_string()) },
            "transform" => st.transform = parse_transform(v, st.transform.origin),
            "transform-origin" => st.transform.origin = parse_origin(v),
            _ => {
                if v.is_empty() {
                    st.extra.remove(name);
                } else {
                    st.extra.insert(name.to_string(), v.to_string());
                }
            }
        }
    }
}

pub fn parse_display(v: &str) -> Option<Display> {
    Some(match v.trim() {
        "block" => Display::Block,
        "inline" => Display::Inline,
        "inline-block" => Display::InlineBlock,
        "table" => Display::Table,
        "table-row" => Display::TableRow,
        "table-cell" => Display::TableCell,
        "list-item" => Display::ListItem,
        "flex" | "inline-flex" => Display::Flex,
        "none" => Display::None,
        "" => return None,
        _ => Display::Block,
    })
}

pub fn parse_margin(v: &str) -> Margin {
    let v = v.trim();
    if v == "auto" {
        Margin::Auto
    } else if let Some(p) = v.strip_suffix('%') {
        Margin::Pct(p.trim().parse().unwrap_or(0.))
    } else {
        Margin::Px(parse_px(v, 0.).unwrap_or(0.))
    }
}

fn parse_origin(v: &str) -> [f32; 2] {
    let mut o = [0.5, 0.5];
    for (i, p) in v.split_whitespace().take(2).enumerate() {
        o[i] = match p {
            "left" | "top" => 0.,
            "right" | "bottom" => 1.,
            "center" => 0.5,
            p => p.strip_suffix('%').and_then(|n| n.parse::<f32>().ok()).map_or(0.5, |n| n / 100.),
        };
    }
    o
}

/// `translate(x, y) scale(s) rotate(deg)` and their axis forms.
pub fn parse_transform(v: &str, origin: [f32; 2]) -> Transform {
    let mut t = Transform { origin, ..Transform::default() };
    let mut rest = v;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim();
        let Some(close) = rest[open..].find(')') else { break };
        let args: Vec<f32> = rest[open + 1..open + close]
            .split(',')
            .map(|a| {
                let a = a.trim();
                let a = a.trim_end_matches("deg").trim_end_matches("px");
                a.parse().unwrap_or(0.)
            })
            .collect();
        let a0 = args.first().copied().unwrap_or(0.);
        match name {
            "translate" => t.translate = [a0, args.get(1).copied().unwrap_or(0.)],
            "translateX" => t.translate[0] = a0,
            "translateY" => t.translate[1] = a0,
            "scale" => t.scale = [a0, args.get(1).copied().unwrap_or(a0)],
            "scaleX" => t.scale[0] = a0,
            "scaleY" => t.scale[1] = a0,
            "rotate" | "rotateZ" => t.rotate = a0,
            _ => {}
        }
        rest = &rest[open + close + 1..];
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_numbers() {
        assert_eq!(parse_color("0xff8000"), Some([255, 128, 0, 255]));
        assert_eq!(parse_color("#fff"), Some([255, 255, 255, 255]));
        assert_eq!(parse_color("rgba(0, 0, 0, 0.5)"), Some([0, 0, 0, 128]));
        assert_eq!(parse_int("12px"), Some(12));
        assert_eq!(parse_int("abc"), None);
        assert_eq!(parse_float("1.5s"), Some(1.5));
    }

    #[test]
    fn tree_classes_and_clone() {
        let mut d = Dom::new();
        let a = d.create(Kind::Div);
        d.add_class(a, "layer base_fore");
        d.append(d.root, a);
        let b = d.create(Kind::Img("x.png".into()));
        d.add_class(b, "pic");
        d.append(a, b);
        assert_eq!(d.select("pic"), [b]);
        let c = d.clone_tree(a);
        assert_eq!(d.find_class(c, "pic").len(), 1);
        d.remove(a);
        assert_eq!(d.select("pic").len(), 0);
    }
}
