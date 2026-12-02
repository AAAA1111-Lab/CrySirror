// SPDX-License-Identifier: MPL-2.0
//! V1 ordinary character-say layout and hit-wait marker.
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    service::{FontLibrary, FontMetrics, InputFrame, buttons},
    state::ClientId,
};
use crysirror_resource::text_stream::decode_shift_jis;
use serde_json::{Value, json};

use crate::v1_printer_page::{BODY_SLOT, NAME_SLOT};
const BORDER_PX: i32 = 1;
const MAX_ROW_BYTES: usize = 1024;

fn cannot_start_line(c: char) -> bool {
    // Retouch's default CP932 line-start table (0x106410) includes a
    // subset of its engine-defined symbols in the user-defined area.
    "。」』】・）]｝－―ー‥！？、～　ょっゃゅぇェャュョッ^;:)♪-_ぁぃぅぇぉゎァィゥォヵ".contains(c)
        || matches!(c as u32,
            0xe000..=0xe006 | 0xe008..=0xe00b | 0xe00d..=0xe012 |
            0xe014..=0xe017 | 0xe019 | 0xe01b..=0xe027 | 0xe02d..=0xe030 |
            0xe032 | 0xe034 | 0xe043..=0xe047 | 0xe056 | 0xe05b..=0xe067)
}

#[derive(Debug, PartialEq)]
pub(super) struct OrdinarySay {
    speaker: Option<String>,
    body: String,
    /// Late printEx_jp block markup, by body character index.
    marks: Vec<crate::print_markup::Mark>,
}

/// The first ordinary opening form, not the range of native say variants.
#[cfg(test)]
pub(super) const FIRST_WORDS: [i32; 7] = [5, 1, 1, 1, 0, 0, 0];

#[derive(Debug, PartialEq)]
pub(super) struct Line {
    pub character: u8,
    pub ordinal: i32,
    pub wait: bool,
    pub say: OrdinarySay,
}

pub(super) const MARKER: &str = "res/g/gn/hit.gyu";
const MARKER_SLOT: u32 = 55;
/// The marker's own host id; it only takes slot 55's depth, since the late
/// portrait engine binds native slot 55 (host 256 + 55) to characters.
pub(super) const MARKER_LAYER: u32 = 0x4d41_524b;
const MARKER_FRAME_MS: u64 = 140;
const MARKER_CELL: [i32; 2] = [14, 28];

pub(super) fn marker(origin: [i32; 2], age_ms: u64) -> Value {
    // The resident sets ten columns. Its animation advances at 20 ms and
    // each of the nine specified pictures occupies seven sequence ticks.
    let frame = (age_ms / MARKER_FRAME_MS) % 9;
    let u0 = frame as f32 / 10.;
    let u1 = (frame + 1) as f32 / 10.;
    json!({"op":"put","layer":{
        "id": MARKER_LAYER, "order": [2, MARKER_SLOT],
        "rect": [origin[0],origin[1],MARKER_CELL[0],MARKER_CELL[1]],
        "uv": [u0,0.,u1,1.], "paint":{"kind":"image","asset":MARKER}
    }})
}

pub(super) fn advances(input: InputFrame, canvas: [u32; 2]) -> bool {
    let keys = buttons::ENTER | buttons::SPACE | buttons::CTRL | buttons::PAGE_DOWN;
    input.buttons_pressed & keys != 0
        || (input.buttons_pressed & buttons::MOUSE_LEFT != 0
            && (input.pointer_x as u32) < canvas[0]
            && (input.pointer_y as u32) < canvas[1])
}

pub(super) struct Wait {
    pub origin: [i32; 2],
    pub since: u64,
    pub frame: u8,
}

impl Wait {
    pub fn update(
        &mut self,
        host: &mut dyn crysirror_core::service::HostServices,
        client: ClientId,
    ) -> Result<()> {
        let age = host.now_ms().saturating_sub(self.since);
        let frame = (age / MARKER_FRAME_MS % 9) as u8;
        if frame != self.frame {
            host.submit_engine(
                client,
                1,
                &serde_json::to_vec(&json!({
                    "layers": [marker(self.origin, age)]
                }))?,
            )?;
            self.frame = frame;
        }
        Ok(())
    }
}

impl OrdinarySay {
    pub fn decode(speaker: &[u8], body: &[u8]) -> Result<Self> {
        let speaker = decode_shift_jis(speaker, 128).context("ExHibit printer speaker encoding")?;
        let body =
            decode_shift_jis(body, MAX_ROW_BYTES).context("ExHibit printer text encoding")?;
        ensure!(
            !body.is_empty()
                && !speaker.contains('\n')
                && [&speaker, &body].into_iter().all(|t| {
                    t.chars()
                        .all(|c| (!c.is_control() || c == '\n') && c != '《' && c != '》')
                }),
            "unsupported ExHibit opening printer control or empty body"
        );
        // liteExec checks the raw narration sentinel at 0x107a04 and
        // substitutes an empty FCString. messageEngine consumes no name row.
        let speaker = (!speaker.is_empty() && speaker != "記述").then_some(speaker);
        Ok(Self { speaker, body, marks: Vec::new() })
    }

    /// The 2011/late say body with printEx_jp block markup (《…》).
    pub fn with_markup(speaker: Option<String>, body: &[u8]) -> Result<Self> {
        let raw = decode_shift_jis(body, MAX_ROW_BYTES).context("ExHibit printer text encoding")?;
        let (body, marks) = crate::print_markup::parse(&raw)?;
        ensure!(!body.is_empty(), "unsupported ExHibit opening printer control or empty body");
        Ok(Self { speaker: speaker.filter(|s| !s.is_empty()), body, marks })
    }

    /// System flag 4 (sreg 23 bit 4) turns ruby annotations off.
    pub fn without_ruby(mut self) -> Self {
        self.marks.retain(|m| !matches!(m, crate::print_markup::Mark::Ruby { .. }));
        self
    }

    pub fn speaker_replaced(mut self, speaker: Option<String>) -> Self {
        self.speaker = speaker.filter(|s| !s.is_empty());
        self
    }

    fn rows(&self, inline_name: bool) -> impl Iterator<Item = &str> {
        self.speaker
            .as_deref()
            .filter(move |_| inline_name)
            .into_iter()
            .chain(self.body.split('\n'))
    }

    /// Body character index of the first body row in `rows`.
    fn body_row(&self, inline_name: bool) -> usize {
        usize::from(inline_name && self.speaker.is_some())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Plane {
    Inline,
    FramedBody,
    FramedName,
}

pub(super) struct PageStyle {
    pub body: Style,
    pub name: Option<Style>,
}

impl PageStyle {
    pub fn layout(&self, say: &OrdinarySay, fonts: &dyn FontLibrary) -> Result<(Value, [i32; 2])> {
        let inline = self.name.is_none();
        let (body, cursor) = self.body.layout_marked(say.rows(inline), say.body_row(inline), &say.marks, fonts)?;
        let mut layers = Vec::new();
        // A shadowed plane yields its shadow and text puts together.
        let mut push = |op: Value| match op.get("op").and_then(Value::as_str) {
            Some("batch") => layers.extend(op["layers"].as_array().cloned().unwrap_or_default()),
            _ => layers.push(op),
        };
        push(body);
        if let Some(style) = &self.name {
            push(style.layout(say.speaker.as_deref().into_iter(), fonts)?.0);
        }
        Ok((json!({"layers": layers}), cursor))
    }
}

/// Client-local binding of the installation's EUDC face.
pub(super) const EUDC_ALIAS: &str = "exhibit-eudc";

fn is_private_use(c: char) -> bool {
    ('\u{e000}'..='\u{f8ff}').contains(&c)
}

#[derive(Clone, Debug)]
pub(super) struct Style {
    /// Ruby plane parameters (printer area fields 19..21); None prints
    /// annotations nowhere because the area has no ruby font.
    pub ruby: Option<Ruby>,
    pub rect: [i32; 4],
    pub family: String,
    pub font_px: i32,
    pub line_px: i32,
    pub plane: Plane,
    /// A printer plane with its own layer slot and colours (the 2011
    /// printer's palette entries and drop shadow) instead of the v1 page's.
    pub ink: Option<Ink>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ink {
    pub slot: u32,
    pub color: [u8; 4],
    /// Shadow colour and offset, drawn on `shadow_slot` beneath the text.
    pub shadow: Option<([u8; 4], [i32; 2], u32)>,
}

/// Ruby glyph height, gap above the base row top and optional colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ruby {
    pub px: i32,
    pub gap: i32,
    pub color: Option<[u8; 4]>,
}

impl Style {
    fn layout<'a>(
        &self,
        rows: impl Iterator<Item = &'a str>,
        fonts: &dyn FontLibrary,
    ) -> Result<(Value, [i32; 2])> {
        self.layout_marked(rows, usize::MAX, &[], fonts)
    }

    /// `marked_row` is the first row that belongs to the marked body.
    fn layout_marked<'a>(
        &self,
        rows: impl Iterator<Item = &'a str>,
        marked_row: usize,
        marks: &[crate::print_markup::Mark],
        fonts: &dyn FontLibrary,
    ) -> Result<(Value, [i32; 2])> {
        let alias = match fonts.resolve_alias(&self.family)? {
            Some(alias) => alias,
            None => fonts
                .resolve_alias("default")?
                .context("no scoped ExHibit printer font")?,
        };
        // Private-use characters come from the installation's EUDC face,
        // as GDI links it for the printer's font.
        let eudc = fonts.resolve_alias(EUDC_ALIAS).ok().flatten();
        self.build_marked(rows, marked_row, marks, &alias, eudc.as_deref(), |character, px| {
            let face = match &eudc {
                Some(e) if is_private_use(character) => e.as_str(),
                _ => alias.as_str(),
            };
            if !character.is_whitespace() {
                ensure!(
                    fonts.glyph_id(face, character)? != 0,
                    "missing ExHibit printer glyph U+{:04X}", character as u32
                );
            }
            Ok(fonts.metrics(face, px as f32, character)?)
        })
    }

    /// For an inline printer 0x54da0 emits a centered
    /// name on its own line only when present and inline naming is enabled.
    /// It then submits the body with zero reveal delay.
    /// 0xaba50 wraps to a complete character boundary, moves prohibited
    /// initial characters to the next row with their predecessor, and
    /// centers only the final piece of an explicit line.
    #[cfg(test)]
    fn build<'a>(
        &self,
        rows: impl Iterator<Item = &'a str>,
        alias: &str,
        eudc: Option<&str>,
        mut measure: impl FnMut(char) -> Result<FontMetrics>,
    ) -> Result<(Value, [i32; 2])> {
        self.build_marked(rows, usize::MAX, &[], alias, eudc, |c, _| measure(c))
    }

    fn build_marked<'a>(
        &self,
        rows: impl Iterator<Item = &'a str>,
        marked_row: usize,
        marks: &[crate::print_markup::Mark],
        alias: &str,
        eudc: Option<&str>,
        mut measure: impl FnMut(char, i32) -> Result<FontMetrics>,
    ) -> Result<(Value, [i32; 2])> {
        use crate::print_markup::Mark;
        let [_, _, width, height] = self.rect;
        let outlined = self.plane == Plane::Inline;
        let margin = if outlined { 4 } else { 0 };
        ensure!(
            !alias.is_empty() && width > margin && height > 0,
            "invalid ExHibit printer destination or font binding"
        );
        let mut glyphs = Vec::new();
        let mut overflow = false;
        let mut cursor = [self.rect[0], self.rect[1]];
        let mut top = 0;
        // S:n changes the face height until the next S; 0 restores the
        // area's own height. Placed body glyphs: (x, row top, advance, ascent).
        let mut px = self.font_px;
        let mut index = 0usize;
        let mut placed: Vec<Option<(i32, i32, i32)>> = Vec::new();
        for (row_number, text) in rows.enumerate() {
            let marked = row_number >= marked_row;
            if marked && row_number > marked_row {
                // The '\n' separating two body rows is a body character.
                index += 1;
                placed.push(None);
            }
            let mut chars = Vec::new();
            for character in text.chars() {
                if marked {
                    for mark in marks {
                        if let Mark::Size { at, px: size } = *mark && at == index {
                            px = if size == 0 { self.font_px } else { size };
                        }
                    }
                }
                let body_index = marked.then_some(index);
                if marked {
                    index += 1;
                }
                let metric = measure(character, px)?;
                ensure!(
                    metric.ascent.is_finite()
                        && metric.descent.is_finite()
                        && metric.ascent > 0.0
                        && metric.descent <= 0.0
                        && metric.advance.is_finite()
                        && (0.0..=128.0).contains(&metric.advance),
                    "invalid ExHibit printer font metric"
                );
                chars.push((
                    character,
                    metric.advance.round() as i32,
                    metric.ascent.round() as i32,
                    (-metric.descent).round() as i32,
                    px,
                    body_index,
                ));
            }
            let mut remaining = chars.as_slice();
            loop {
                // Rows past the pane are drawn into the native surface and
                // clipped by it; the layer clip below reproduces that.
                overflow |= top + self.line_px > height;
                let mut advance = 0;
                let fitted = remaining
                    .iter()
                    .take_while(|glyph| {
                        advance += glyph.1;
                        advance + margin <= width
                    })
                    .count();
                ensure!(
                    fitted > 0 || remaining.is_empty(),
                    "ExHibit printer glyph is wider than its destination"
                );
                let complete = fitted == remaining.len() || self.plane == Plane::FramedName;
                let end = if complete {
                    fitted
                } else {
                    (1..=fitted)
                        .rev()
                        .find(|&i| !cannot_start_line(remaining[i].0))
                        .unwrap_or(fitted)
                };
                let row = &remaining[..end];
                let width_used: i32 = row.iter().map(|glyph| glyph.1).sum();
                let mut x = if complete && self.plane != Plane::FramedBody {
                    (width - width_used) / 2
                } else {
                    0
                };
                for &(character, advance, ascent, descent, size, body_index) in row {
                    overflow |= top + ascent + descent + i32::from(outlined) * BORDER_PX > height;
                    if let Some(i) = body_index {
                        if placed.len() <= i {
                            placed.resize(i + 1, None);
                        }
                        placed[i] = Some((x, top, advance));
                    }
                    let mut glyph = json!({"character": character, "baseline": [x, top + ascent]});
                    if size != self.font_px {
                        glyph["size"] = json!(size);
                    }
                    if let Some(e) = eudc.filter(|_| is_private_use(character)) {
                        glyph["font"] = json!(e);
                    }
                    glyphs.push(glyph);
                    x += advance;
                }
                cursor = [self.rect[0] + x, self.rect[1] + top];
                top += self.line_px;
                if complete {
                    break;
                }
                remaining = &remaining[end..];
            }
        }
        // printEx_jp block type 1: the ruby run is printed with the ruby
        // font after its base, centred over the base when it is narrower
        // and the base stayed on one row, at the base row top minus the
        // ruby height and gap.
        if let Some(ruby) = self.ruby {
            for mark in marks {
                let Mark::Ruby { start, end, ref text } = *mark else { continue };
                let first = placed.get(start).copied().flatten();
                let last = end.checked_sub(1).and_then(|i| placed.get(i).copied().flatten());
                let (Some((x0, row, _)), Some((x1, last_row, advance))) = (first, last) else { continue };
                let mut glyph_metrics = Vec::new();
                for character in text.chars() {
                    let metric = measure(character, ruby.px)?;
                    glyph_metrics.push((character, metric.advance.round() as i32, metric.ascent.round() as i32));
                }
                let width: i32 = glyph_metrics.iter().map(|g| g.1).sum();
                let base = x1 + advance - x0;
                let mut x = if last_row == row && width < base { (base - width) / 2 + x0 } else { x0 };
                let y = row - ruby.px - ruby.gap;
                for (character, advance, ascent) in glyph_metrics {
                    let mut glyph = json!({"character": character, "baseline": [x, y + ascent], "size": ruby.px});
                    if let Some(color) = ruby.color {
                        glyph["color"] = json!(color);
                    }
                    if let Some(e) = eudc.filter(|_| is_private_use(character)) {
                        glyph["font"] = json!(e);
                    }
                    glyphs.push(glyph);
                    x += advance;
                }
            }
        }
        let slot = if let Some(ink) = self.ink {
            ink.slot
        } else if self.plane == Plane::FramedName {
            NAME_SLOT
        } else {
            BODY_SLOT
        };
        let color = self.ink.map_or_else(|| {
            let intensity = if outlined { 255 } else { 0 };
            [intensity, intensity, intensity, 255]
        }, |ink| ink.color);
        let mut paint = if glyphs.is_empty() {
            json!({"kind":"solid","color":[0,0,0,0]})
        } else {
            json!({"kind":"glyph_run","font":alias,"size":self.font_px,"glyphs":glyphs,"color":color})
        };
        if let Some(Ink { shadow: Some((shadow, [dx, dy], shadow_slot)), .. }) = self.ink
            && paint["kind"] == "glyph_run"
        {
            let mut under = paint.clone();
            under["color"] = json!(shadow);
            // Ruby glyphs carry their own face colour; the shadow plane
            // draws every glyph in the shadow colour.
            if let Some(glyphs) = under["glyphs"].as_array_mut() {
                for glyph in glyphs {
                    if let Some(g) = glyph.as_object_mut() {
                        g.remove("color");
                    }
                }
            }
            let [x, y, w, h] = self.rect;
            let mut layer = json!({"id":256+shadow_slot,"order":[2,slot as i32 - 1],"rect":[x + dx, y + dy, w, h],"paint":under});
            if overflow {
                layer["clip"] = json!([x + dx, y + dy, w, h]);
            }
            let mut top = json!({"id":256+slot,"order":[2,slot],"rect":self.rect,"paint":paint});
            if overflow {
                top["clip"] = json!(self.rect);
            }
            return Ok((json!({"op":"batch","layers":[{"op":"put","layer":layer},{"op":"put","layer":top}]}), cursor));
        }
        if outlined && paint["kind"] == "glyph_run" {
            paint["outline"] = json!({"radius":BORDER_PX,"kernel":"disk","color":[0,0,0,255]});
        }
        let mut layer = json!({"id":256+slot,"order":[2,slot],"rect":self.rect,"paint":paint});
        if overflow {
            layer["clip"] = json!(self.rect);
        }
        Ok((json!({"op":"put","layer":layer}), cursor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crysirror_core::{
        Error, Result as CoreResult,
        service::{FontHandle, FontInfo, FontJob, FontLoadSpec, FontLoadState},
    };

    #[test]
    fn marker_animation_uses_native_cells_and_requires_a_fresh_advance_edge() {
        assert_eq!(
            marker([10, 20], 0)["layer"]["rect"],
            json!([10, 20, 14, 28])
        );
        assert_eq!(marker([10, 20], 139), marker([10, 20], 0));
        assert_ne!(marker([10, 20], 140), marker([10, 20], 0));
        assert_eq!(marker([10, 20], 1260), marker([10, 20], 0));
        let mut frame = InputFrame {
            buttons_down: buttons::ENTER,
            ..InputFrame::default()
        };
        assert!(!advances(frame, [800, 600]));
        frame.buttons_pressed = buttons::ENTER;
        assert!(advances(frame, [800, 600]));
        frame.buttons_pressed = buttons::MOUSE_LEFT;
        frame.pointer_x = -1;
        assert!(!advances(frame, [800, 600]));
        frame.pointer_x = 4;
        assert!(advances(frame, [800, 600]));
    }

    struct Fonts(bool);
    impl FontLibrary for Fonts {
        fn begin(&self, _: FontLoadSpec) -> CoreResult<FontJob> {
            Err(Error::Unsupported("font registration"))
        }
        fn status(&self, _: FontJob) -> CoreResult<FontLoadState> {
            Err(Error::NotFound)
        }
        fn resolve(&self, _: &str) -> CoreResult<Option<FontInfo>> {
            Ok(None)
        }
        fn resolve_alias(&self, name: &str) -> CoreResult<Option<String>> {
            if name == EUDC_ALIAS {
                return Ok(None);
            }
            assert!(matches!(name, "Synthetic Gothic" | "default"));
            Ok(self.0.then(|| "scoped_gothic".into()))
        }
        fn glyph_id(&self, alias: &str, character: char) -> CoreResult<u32> {
            assert_eq!(alias, "scoped_gothic");
            Ok(character as u32)
        }
        fn metrics(&self, alias: &str, px: f32, character: char) -> CoreResult<FontMetrics> {
            assert_eq!(alias, "scoped_gothic");
            assert_eq!(px, 26.0);
            Ok(FontMetrics {
                ascent: 21.0,
                descent: -5.0,
                advance: if character == '語' { 14.0 } else { 26.0 },
            })
        }
        fn is_loaded(&self, alias: &str) -> CoreResult<bool> {
            Ok(self.0 && alias == "scoped_gothic")
        }
        fn release_job(&self, _: FontJob) -> CoreResult<()> {
            Err(Error::NotFound)
        }
        fn release_font(&self, _: FontHandle) -> CoreResult<()> {
            Err(Error::NotFound)
        }
    }

    #[test]
    fn synthetic_cp932_centered_speaker_and_two_lines_use_a_single_native_text_layer() -> Result<()>
    {
        let say = OrdinarySay::decode(
            &[0x93, 0xfa], // 日
            &[
                0x96, 0x7b, 0x8c, 0xea, b'\n', 0x83, 0x65, 0x83, 0x58, 0x83, 0x67,
            ],
        )?;
        let style = Style {
            rect: [32, 288, 728, 404],
            family: "Synthetic Gothic".into(),
            font_px: 26,
            line_px: 30,
            plane: Plane::Inline,
            ink: None,
            ruby: None,
        };
        assert!(style.layout(say.rows(true), &Fonts(false)).is_err());
        let (cmd, cursor) = style.layout(say.rows(true), &Fonts(true))?;
        let layer = &cmd["layer"];
        let glyphs = &layer["paint"]["glyphs"];
        assert_eq!(layer["paint"]["font"], "scoped_gothic");
        assert_eq!(layer["id"], 308);
        assert_eq!(layer["order"], json!([2, 52]));
        assert_eq!(layer["rect"], json!([32, 288, 728, 404]));
        assert_eq!(glyphs[0], json!({"character":"日","baseline":[351,21]}));
        assert_eq!(glyphs[1], json!({"character":"本","baseline":[344,51]}));
        assert_eq!(glyphs[2], json!({"character":"語","baseline":[370,51]}));
        assert_eq!(glyphs[3], json!({"character":"テ","baseline":[325,81]}));
        assert_eq!(glyphs.as_array().unwrap().len(), 6);
        assert_eq!(cursor, [435, 348]);
        assert_eq!(layer["paint"]["outline"]["kernel"], "disk");
        assert!(layer["paint"].get("reveal").is_none());
        Ok(())
    }

    #[test]
    fn narration_sentinel_puts_body_on_first_row_without_hidden_name_gap() -> Result<()> {
        let style = Style {
            rect: [32, 288, 728, 404],
            family: "Synthetic Gothic".into(),
            font_px: 26,
            line_px: 30,
            plane: Plane::Inline,
            ink: None,
            ruby: None,
        };
        let say = OrdinarySay::decode(&[0x8b, 0x4c, 0x8f, 0x71], &[0x93, 0xfa, 0x96, 0x7b])?;
        assert!(say.speaker.is_none());
        let (cmd, _) = style.layout(say.rows(true), &Fonts(true))?;
        let glyphs = cmd["layer"]["paint"]["glyphs"].as_array().unwrap();
        assert_eq!(glyphs.len(), 2);
        assert_eq!(glyphs[0], json!({"character":"日","baseline":[338,21]}));
        assert_eq!(glyphs[1], json!({"character":"本","baseline":[364,21]}));
        Ok(())
    }

    #[test]
    fn invalid_cp932_markup_and_layout_overflow_do_not_silently_render() -> Result<()> {
        assert!(OrdinarySay::decode(b"x", b"").is_err());
        assert!(OrdinarySay::decode(b"x", &[0x82]).is_err());
        assert!(OrdinarySay::decode(b"x", &[0x81, 0x73, b'A']).is_err());
        let say = OrdinarySay::decode(b"X", b"unwrapped fixture")?;
        let style = Style {
            rect: [0, 0, 64, 30],
            family: "fixture".into(),
            font_px: 26,
            line_px: 30,
            plane: Plane::Inline,
            ink: None,
            ruby: None,
        };
        // Overflowing rows stay in the run; the pane clips them.
        let (cmd, _) = style.build(say.rows(true), "fixture", None, |_| Ok(FontMetrics {
            ascent: 15.0,
            descent: -3.0,
            advance: 12.0,
        }))?;
        assert_eq!(cmd["layer"]["clip"], json!([0, 0, 64, 30]));
        Ok(())
    }

    #[test]
    fn authored_large_glyphs_keep_the_independent_row_pitch() -> Result<()> {
        let say = OrdinarySay::decode(b"", b"A\nB")?;
        let style = Style {
            rect: [32, 288, 728, 404],
            family: "fixture".into(),
            font_px: 75,
            line_px: 30,
            plane: Plane::Inline,
            ink: None,
            ruby: None,
        };
        let (commands, cursor) = style.build(say.rows(true), "fixture", None, |_| {
            Ok(FontMetrics {
                ascent: 63.0,
                descent: -12.0,
                advance: 75.0,
            })
        })?;
        let paint = &commands["layer"]["paint"];
        assert_eq!(paint["size"], 75);
        assert_eq!(paint["glyphs"][0]["baseline"], json!([326, 63]));
        assert_eq!(paint["glyphs"][1]["baseline"], json!([326, 93]));
        assert_eq!(cursor, [433, 318]);
        Ok(())
    }

    #[test]
    fn long_lines_wrap_before_a_forbidden_start_and_center_the_last_piece() -> Result<()> {
        let say = OrdinarySay::decode(b"", b"ABCD)E")?;
        let style = Style {
            rect: [16, 4, 52, 72],
            family: "fixture".into(),
            font_px: 14,
            line_px: 24,
            plane: Plane::Inline,
            ink: None,
            ruby: None,
        };
        let (commands, cursor) = style.build(say.rows(true), "fixture", None, |_| {
            Ok(FontMetrics {
                ascent: 10.0,
                descent: -3.0,
                advance: 12.0,
            })
        })?;
        let glyphs = &commands["layer"]["paint"]["glyphs"];
        assert_eq!(glyphs[2], json!({"character":"C","baseline":[24,10]}));
        assert_eq!(glyphs[3], json!({"character":"D","baseline":[8,34]}));
        assert_eq!(glyphs[4], json!({"character":")","baseline":[20,34]}));
        assert_eq!(cursor, [60, 28]);
        Ok(())
    }

    #[test]
    fn framed_body_and_name_use_independent_origins_and_clear_the_previous_label() -> Result<()> {
        let style = PageStyle {
            body: Style {
                rect: [32, 472, 728, 100],
                family: "Synthetic Gothic".into(),
                font_px: 26,
                line_px: 30,
                plane: Plane::FramedBody,
                ink: None,
                ruby: None,
            },
            name: Some(Style {
                rect: [16, 446, 52, 30],
                family: "Synthetic Gothic".into(),
                font_px: 26,
                line_px: 30,
                plane: Plane::FramedName,
                ink: None,
                ruby: None,
            }),
        };
        let dialogue = OrdinarySay::decode(b"ABC", b"Line")?;
        let (commands, cursor) = style.layout(&dialogue, &Fonts(true))?;
        let body = &commands["layers"][0]["layer"];
        let name = &commands["layers"][1]["layer"];
        assert_eq!(body["id"], 308);
        assert_eq!(body["paint"]["color"], json!([0, 0, 0, 255]));
        assert_eq!(
            body["paint"]["glyphs"][0],
            json!({"character":"L","baseline":[0,21]})
        );
        assert_eq!(name["id"], 310);
        assert_eq!(name["paint"]["glyphs"].as_array().unwrap().len(), 2);
        assert_eq!(
            name["paint"]["glyphs"][0],
            json!({"character":"A","baseline":[0,21]})
        );
        assert_eq!(cursor, [136, 472]);

        let narration = OrdinarySay::decode(b"", b"Next")?;
        let (commands, _) = style.layout(&narration, &Fonts(true))?;
        assert_eq!(
            commands["layers"][1]["layer"]["paint"],
            json!({"kind":"solid","color":[0,0,0,0]})
        );
        Ok(())
    }
}
