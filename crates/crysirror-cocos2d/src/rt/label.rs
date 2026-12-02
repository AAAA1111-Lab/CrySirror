// SPDX-License-Identifier: MPL-2.0
//! `Label` (3.x `2d/CCLabel.cpp`), `LabelTTF`, `LabelBMFont` and
//! `LabelAtlas` laid out over the shared font service and drawn as
//! retained glyph runs.
//!
//! TTF and system-font labels use the face's own metrics at the font size
//! (an em size, as FreeType `FT_Set_Char_Size`): the line height is the
//! face's line height, letters advance by their advance plus kerning, and
//! lines align inside the dimensions (or the widest line). With a width
//! set, lines break at spaces and, for CJK, between any two characters
//! (`LabelTextFormatter::multilineText`). BMFont (`.fnt`) and char-map
//! labels place each character's atlas cell as an image glyph.
use super::{ObjId, Runtime};
use crate::math::Size;
use anyhow::{Context, Result, bail};
use crysirror_core::service::{FontLibrary, FontLoadSource, FontLoadSpec, FontLoadState};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub enum Source {
    /// TTF file or system font name.
    #[default]
    System,
    Ttf(String),
    Bm(Arc<BmFont>),
    /// `LabelAtlas`/char map: texture, item size (points), first character.
    CharMap { texture: super::sprite::TexId, item: Size, first: u32 },
}

#[derive(Clone, Debug)]
pub struct Label {
    pub source: Source,
    pub font_name: String,
    pub text: String,
    pub size: f32,
    pub dimensions: Size,
    /// 0 left, 1 center, 2 right.
    pub h_align: i64,
    /// 0 top, 1 center, 2 bottom.
    pub v_align: i64,
    pub text_color: [u8; 4],
    pub line_height: Option<f32>,
    pub additional_kerning: f32,
    pub shadow: Option<([u8; 4], [f32; 2])>,
    pub outline: Option<([u8; 4], f32)>,
    pub max_line_width: f32,
    pub layout: Option<Layout>,
    /// `LabelTTF`: the node colour is the text colour.
    pub legacy: bool,
}

impl Default for Label {
    fn default() -> Self {
        Label {
            source: Source::System,
            font_name: String::new(),
            text: String::new(),
            size: 12.,
            dimensions: Size::ZERO,
            h_align: 0,
            v_align: 0,
            text_color: [255; 4],
            line_height: None,
            additional_kerning: 0.,
            shadow: None,
            outline: None,
            max_line_width: 0.,
            layout: None,
            legacy: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Glyph {
    pub ch: char,
    /// Baseline origin, y-down from the label's top-left (points).
    pub x: f32,
    pub y: f32,
    /// Image glyphs: asset, rect relative to the baseline, uv.
    pub image: Option<(String, [f32; 4], [f32; 4])>,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub font: Option<String>,
    pub raster_size: f32,
    pub glyphs: Vec<Glyph>,
    pub size: Size,
}

#[derive(Clone, Debug, Default)]
pub struct BmChar {
    pub rect: [f32; 4],
    pub offset: [f32; 2],
    pub advance: f32,
    pub page: usize,
}

#[derive(Clone, Debug, Default)]
pub struct BmFont {
    pub line_height: f32,
    pub base: f32,
    pub pages: Vec<(String, [u32; 2])>,
    pub chars: BTreeMap<u32, BmChar>,
    pub kerning: BTreeMap<(u32, u32), f32>,
}

/// Faces loaded through the client's font library.
pub struct Fonts {
    lib: Option<Arc<dyn FontLibrary>>,
    faces: BTreeMap<String, std::result::Result<String, String>>,
    bm: BTreeMap<String, Arc<BmFont>>,
}

impl Fonts {
    pub fn new(lib: Option<Arc<dyn FontLibrary>>) -> Self {
        Fonts { lib, faces: BTreeMap::new(), bm: BTreeMap::new() }
    }
    pub fn library(&self) -> Option<&Arc<dyn FontLibrary>> {
        self.lib.as_ref()
    }
}

fn split_kv(line: &str) -> BTreeMap<&str, &str> {
    let mut out = BTreeMap::new();
    let mut rest = line;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].rsplit(' ').next().unwrap_or("").trim();
        let after = &rest[eq + 1..];
        let (value, next) = if let Some(stripped) = after.strip_prefix('"') {
            let end = stripped.find('"').unwrap_or(stripped.len());
            (&stripped[..end], &stripped[(end + 1).min(stripped.len())..])
        } else {
            let end = after.find(' ').unwrap_or(after.len());
            (&after[..end], &after[end..])
        };
        out.insert(key, value);
        rest = next;
    }
    out
}

/// A text `.fnt` (AngelCode) description.
pub fn parse_fnt(text: &str) -> Result<BmFont> {
    let mut font = BmFont::default();
    let mut pages: BTreeMap<usize, String> = BTreeMap::new();
    for line in text.lines() {
        let kind = line.split_whitespace().next().unwrap_or("");
        let kv = split_kv(line);
        let num = |k: &str| kv.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.);
        match kind {
            "common" => {
                font.line_height = num("lineHeight");
                font.base = num("base");
            }
            "page" => {
                pages.insert(num("id") as usize, kv.get("file").copied().unwrap_or("").to_owned());
            }
            "char" => {
                font.chars.insert(num("id") as u32, BmChar {
                    rect: [num("x"), num("y"), num("width"), num("height")],
                    offset: [num("xoffset"), num("yoffset")],
                    advance: num("xadvance"),
                    page: num("page") as usize,
                });
            }
            "kerning" => {
                font.kerning.insert((num("first") as u32, num("second") as u32), num("amount"));
            }
            _ => {}
        }
    }
    if font.chars.is_empty() {
        bail!("BMFont description has no characters");
    }
    font.pages = pages.into_values().map(|p| (p, [0, 0])).collect();
    Ok(font)
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3000..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xffef)
}

impl Runtime {
    /// The engine alias of a TTF file or system font, loading it once.
    pub fn font_alias(&mut self, name: &str) -> Result<Option<String>> {
        if let Some(hit) = self.fonts.faces.get(name) {
            return hit.clone().map(Some).map_err(anyhow::Error::msg);
        }
        let Some(lib) = self.fonts.lib.clone() else { return Ok(None) };
        let file = self.files.resolve(name).filter(|f| {
            let l = f.to_ascii_lowercase();
            l.ends_with(".ttf") || l.ends_with(".otf") || l.ends_with(".ttc")
        });
        let result = match file {
            Some(rel) => {
                let path = crysirror_core::path::VfsPath::new(crysirror_core::path::Mount::Asset, &rel).map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
                let job = lib.begin(FontLoadSpec { name: format!("cocos2d:{rel}"), source: FontLoadSource::Storage(path), face_index: 0 }).map_err(|e| anyhow::anyhow!("{rel}: {e}"))?;
                let start = std::time::Instant::now();
                loop {
                    match lib.status(job).map_err(|e| anyhow::anyhow!("{rel}: {e}"))? {
                        FontLoadState::Ready(info) => break Ok(info.alias),
                        FontLoadState::Failed(e) => break Err(format!("{rel}: {e}")),
                        FontLoadState::Pending => {
                            if start.elapsed().as_secs() > 20 {
                                break Err(format!("{rel}: font load timed out"));
                            }
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                    }
                }
            }
            None => {
                // A system font: the platform's own face by name, else the
                // engine default face.
                let alias = lib.resolve_alias(name).ok().flatten().or_else(|| lib.resolve_alias("default").ok().flatten());
                Ok(alias.unwrap_or_else(|| "default".into()))
            }
        };
        if let Err(e) = &result {
            self.note(format!("cocos2d font: {e}"));
        }
        self.fonts.faces.insert(name.to_owned(), result.clone());
        // A failed TTF falls back to the default face, as the platform
        // label renderer would.
        Ok(Some(result.unwrap_or_else(|_| "default".into())))
    }

    pub fn bm_font(&mut self, name: &str) -> Result<Arc<BmFont>> {
        let rel = self.files.resolve(name).with_context(|| format!("BMFont not found: {name}"))?;
        if let Some(f) = self.fonts.bm.get(&rel) {
            return Ok(f.clone());
        }
        let bytes = self.files.read_rel(&rel)?;
        if bytes.starts_with(b"BMF") {
            bail!("{rel}: binary BMFont descriptions are not supported yet");
        }
        let mut font = parse_fnt(&String::from_utf8_lossy(&bytes)).with_context(|| rel.clone())?;
        let dir = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        for page in &mut font.pages {
            let file = crate::files::normalize(&format!("{dir}/{}", page.0));
            let size = self.images.size(&file).map_err(|e| anyhow::anyhow!("{file}: {e}"))?;
            *page = (file, size);
        }
        let font = Arc::new(font);
        self.fonts.bm.insert(rel, font.clone());
        Ok(font)
    }

    /// Lays the label out (`Label::updateContent`) and sets its content size.
    pub fn layout_label(&mut self, node: crate::node::NodeId) -> Result<()> {
        let label = match &self.ext(node)?.content {
            super::Content::Label(l) => (**l).clone(),
            _ => bail!("the node is not a label"),
        };
        let layout = match &label.source {
            Source::Bm(font) => layout_bm(&label, font, self.content_scale()),
            Source::CharMap { texture, item, first } => {
                let t = self.texture(*texture)?.clone();
                layout_charmap(&label, &t.asset, t.pixels, *item, *first, self.content_scale())
            }
            Source::System | Source::Ttf(_) => {
                let name = match &label.source {
                    Source::Ttf(f) => f.clone(),
                    _ => label.font_name.clone(),
                };
                let alias = self.font_alias(&name)?;
                self.layout_ttf(&label, alias)?
            }
        };
        let size = layout.size;
        if let super::Content::Label(l) = &mut self.ext_mut(node)?.content {
            l.layout = Some(layout);
        }
        self.graph.set_content_size(node, size)
    }

    fn layout_ttf(&self, label: &Label, alias: Option<String>) -> Result<Layout> {
        let lib = self.fonts.lib.clone();
        let em = label.size.max(1.);
        let (raster, ascent, line_h) = match (&lib, &alias) {
            (Some(lib), Some(a)) => {
                let raster = lib.line_height_for_em(a, em).unwrap_or(em);
                let m = lib.metrics(a, raster, 'x').ok();
                let ascent = m.map_or(em * 0.8, |m| m.ascent);
                let descent = m.map_or(em * 0.2, |m| m.descent.abs());
                (raster, ascent, ascent + descent)
            }
            _ => (em, em * 0.8, em),
        };
        let line_h = label.line_height.unwrap_or(line_h);
        let advance = |c: char| -> f32 {
            match (&lib, &alias) {
                (Some(lib), Some(a)) => lib.metrics(a, raster, c).map_or(em * 0.5, |m| m.advance),
                _ => em * if c.is_ascii() { 0.5 } else { 1. },
            }
        };
        let kern = |l: char, r: char| -> f32 {
            match (&lib, &alias) {
                (Some(lib), Some(a)) => lib.kerning(a, raster, l, r).unwrap_or(0.),
                _ => 0.,
            }
        };
        let width = if label.dimensions.width > 0. { label.dimensions.width } else { label.max_line_width };
        let lines = break_lines(&label.text, width, |c| advance(c) + label.additional_kerning);
        let mut glyphs = Vec::new();
        let widths: Vec<f32> = lines.iter().map(|l| line_width(l, &advance, &kern, label.additional_kerning)).collect();
        let max_w = widths.iter().copied().fold(0., f32::max);
        let content_w = if label.dimensions.width > 0. { label.dimensions.width } else { max_w };
        let text_h = line_h * lines.len().max(1) as f32;
        let content_h = if label.dimensions.height > 0. { label.dimensions.height } else { text_h };
        let top = match label.v_align {
            1 => (content_h - text_h) / 2.,
            2 => content_h - text_h,
            _ => 0.,
        };
        for (i, line) in lines.iter().enumerate() {
            let mut x = match label.h_align {
                1 => (content_w - widths[i]) / 2.,
                2 => content_w - widths[i],
                _ => 0.,
            };
            let y = top + i as f32 * line_h + ascent;
            let mut prev: Option<char> = None;
            for c in line.chars() {
                if let Some(p) = prev {
                    x += kern(p, c);
                }
                glyphs.push(Glyph { ch: c, x, y, image: None });
                x += advance(c) + label.additional_kerning;
                prev = Some(c);
            }
        }
        Ok(Layout { font: alias, raster_size: raster, glyphs, size: Size::new(content_w, content_h) })
    }
}

fn line_width(line: &str, advance: &impl Fn(char) -> f32, kern: &impl Fn(char, char) -> f32, extra: f32) -> f32 {
    let mut w = 0.;
    let mut prev = None;
    for c in line.chars() {
        if let Some(p) = prev {
            w += kern(p, c);
        }
        w += advance(c) + extra;
        prev = Some(c);
    }
    if w > 0. { w - extra } else { w }
}

/// Splits at newlines and, with a positive width, wraps at spaces (or
/// anywhere inside CJK text).
pub fn break_lines(text: &str, width: f32, advance: impl Fn(char) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        if width <= 0. {
            out.push(para.to_owned());
            continue;
        }
        let mut line = String::new();
        let mut line_w = 0.;
        let mut word = String::new();
        let mut word_w = 0.;
        let flush_word = |line: &mut String, line_w: &mut f32, word: &mut String, word_w: &mut f32, out: &mut Vec<String>| {
            if *line_w + *word_w > width && !line.is_empty() {
                out.push(std::mem::take(line).trim_end().to_owned());
                *line_w = 0.;
                let trimmed = word.trim_start().to_owned();
                *word_w -= word.len().saturating_sub(trimmed.len()) as f32 * 0.;
                *word = trimmed;
            }
            line.push_str(word);
            *line_w += *word_w;
            word.clear();
            *word_w = 0.;
        };
        for c in para.chars() {
            let a = advance(c);
            if c == ' ' || is_cjk(c) {
                if is_cjk(c) {
                    flush_word(&mut line, &mut line_w, &mut word, &mut word_w, &mut out);
                    word.push(c);
                    word_w += a;
                    flush_word(&mut line, &mut line_w, &mut word, &mut word_w, &mut out);
                } else {
                    flush_word(&mut line, &mut line_w, &mut word, &mut word_w, &mut out);
                    word.push(c);
                    word_w += a;
                }
            } else {
                word.push(c);
                word_w += a;
            }
        }
        flush_word(&mut line, &mut line_w, &mut word, &mut word_w, &mut out);
        out.push(line);
    }
    out
}

fn layout_bm(label: &Label, font: &BmFont, scale: f32) -> Layout {
    let s = 1. / scale;
    let advance = |c: char| font.chars.get(&(c as u32)).map_or(0., |g| g.advance * s);
    let width = if label.dimensions.width > 0. { label.dimensions.width } else { label.max_line_width };
    let lines = break_lines(&label.text, width, advance);
    let line_h = label.line_height.unwrap_or(font.line_height * s);
    let kern = |a: char, b: char| font.kerning.get(&(a as u32, b as u32)).map_or(0., |k| k * s);
    let widths: Vec<f32> = lines.iter().map(|l| line_width(l, &advance, &kern, label.additional_kerning)).collect();
    let max_w = widths.iter().copied().fold(0., f32::max);
    let content_w = if label.dimensions.width > 0. { label.dimensions.width } else { max_w };
    let text_h = line_h * lines.len().max(1) as f32;
    let content_h = if label.dimensions.height > 0. { label.dimensions.height } else { text_h };
    let top = match label.v_align {
        1 => (content_h - text_h) / 2.,
        2 => content_h - text_h,
        _ => 0.,
    };
    let mut glyphs = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let mut x = match label.h_align {
            1 => (content_w - widths[i]) / 2.,
            2 => content_w - widths[i],
            _ => 0.,
        };
        let line_top = top + i as f32 * line_h;
        let baseline = line_top + font.base * s;
        let mut prev = None;
        for c in line.chars() {
            if let Some(p) = prev {
                x += kern(p, c);
            }
            if let Some(g) = font.chars.get(&(c as u32))
                && let Some((asset, px)) = font.pages.get(g.page)
            {
                let (pw, ph) = (px[0].max(1) as f32, px[1].max(1) as f32);
                let rect = [x + g.offset[0] * s - x, line_top + g.offset[1] * s - baseline, g.rect[2] * s, g.rect[3] * s];
                let uv = [g.rect[0] / pw, g.rect[1] / ph, (g.rect[0] + g.rect[2]) / pw, (g.rect[1] + g.rect[3]) / ph];
                glyphs.push(Glyph { ch: c, x, y: baseline, image: Some((asset.clone(), rect, uv)) });
            }
            x += advance(c) + label.additional_kerning;
            prev = Some(c);
        }
    }
    Layout { font: None, raster_size: line_h, glyphs, size: Size::new(content_w, content_h) }
}

fn layout_charmap(label: &Label, asset: &str, pixels: [u32; 2], item: Size, first: u32, scale: f32) -> Layout {
    let (pw, ph) = (pixels[0].max(1) as f32, pixels[1].max(1) as f32);
    let (iw, ih) = (item.width * scale, item.height * scale);
    let cols = (pw / iw.max(1.)).floor().max(1.) as u32;
    let mut glyphs = Vec::new();
    let mut x = 0.;
    for c in label.text.chars() {
        let idx = (c as u32).wrapping_sub(first);
        let (col, row) = (idx % cols, idx / cols);
        let (u, v) = (col as f32 * iw, row as f32 * ih);
        if v + ih <= ph + 0.5 {
            let uv = [u / pw, v / ph, (u + iw) / pw, (v + ih) / ph];
            glyphs.push(Glyph { ch: c, x, y: item.height, image: Some((asset.to_owned(), [0., -item.height, item.width, item.height], uv)) });
        }
        x += item.width;
    }
    Layout { font: None, raster_size: item.height, glyphs, size: Size::new(x, item.height) }
}

/// A label's glyph-run paint and the run's colour (`textColor` times the
/// displayed node colour).
pub fn glyph_run(layout: &Layout, color: [u8; 4], outline: Option<([u8; 4], f32)>) -> serde_json::Value {
    use serde_json::json;
    let glyphs: Vec<serde_json::Value> = layout
        .glyphs
        .iter()
        .filter(|g| !g.ch.is_control() && g.ch != ' ' || g.image.is_some())
        .map(|g| match &g.image {
            Some((asset, rect, uv)) => json!({
                "character": g.ch.to_string(),
                "baseline": [g.x, g.y],
                "image": {"asset": asset, "rect": [g.x + rect[0], g.y + rect[1], rect[2], rect[3]], "uv": uv, "tint": color},
            }),
            None => json!({"character": g.ch.to_string(), "baseline": [g.x, g.y]}),
        })
        .collect();
    let mut run = json!({
        "kind": "glyph_run",
        "font": layout.font.clone().unwrap_or_else(|| "default".into()),
        "size": layout.raster_size,
        "color": color,
        "glyphs": glyphs,
    });
    if let Some((c, w)) = outline {
        run["outline"] = json!({"color": c, "radius": w.round().clamp(1., 16.) as u8, "kernel": "disk"});
    }
    run
}

pub fn obj_label(rt: &Runtime, obj: ObjId) -> Result<&Label> {
    match &rt.ext(rt.node_of(obj)?)?.content {
        super::Content::Label(l) => Ok(l),
        _ => bail!("{} is not a label", rt.class_of(obj)),
    }
}
