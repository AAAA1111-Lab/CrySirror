// SPDX-License-Identifier: MPL-2.0
//! Retail menu fonts. The metrics are loose BMFont descriptors while their
//! packed coverage textures live in misc1/debugrenderingf.pak (UC3:
//! debugrenderingc.pak).
use crate::{adapter::MAIN, package::Directory, texture::VramDesc};
use anyhow::{Context, Result, ensure};
use crysirror_core::{
    path::{Mount, VfsPath},
    service::{ClientStorage, HostServices},
    state::ClientId,
};
use crysirror_image::bmfont::{Glyph, PackedFont};
use crysirror_resource::read_all;
use serde_json::{Value, json};

struct Face {
    metrics: PackedFont,
    atlas: String,
    symbols: bool,
}

/// The two root-page styles are calibrated to the visible BCAS20097 title in
/// a 1280 × 720 viewport. Submenus retain their independent layout.
#[derive(Clone, Copy)]
pub(super) enum LabelStyle {
    Menu(u16),
    Tutorial(u16),
    Uc1Timed(u16),
    Uc1NativeTimed(u16),
    Uc1Caption(u16),
    Uc1NativeCaption(u16),
    Uc1Legal(u16),
    Uc1NativeLegal(u16),
    Uc1TitlePrompt(u16),
    Uc1NativeTitlePrompt(u16),
    Uc1PassiveAction(u16),
    Uc1AnimatedAction(u16, f32, u8),
    Uc1NativeMenuAction(u16, Option<(f32, u8)>),
    PressStart,
    Legal,
}

impl LabelStyle {
    pub fn height(self) -> u16 {
        match self {
            Self::Menu(size) | Self::Tutorial(size) | Self::Uc1Timed(size) | Self::Uc1NativeTimed(size)
                | Self::Uc1Caption(size) | Self::Uc1NativeCaption(size)
                | Self::Uc1Legal(size) | Self::Uc1NativeLegal(size)
                | Self::Uc1TitlePrompt(size) | Self::Uc1NativeTitlePrompt(size)
                | Self::Uc1PassiveAction(size) | Self::Uc1AnimatedAction(size, ..)
                | Self::Uc1NativeMenuAction(size, ..) => size,
            Self::PressStart => 34,
            Self::Legal => 22,
        }
    }

    fn width(self) -> f32 {
        match self {
            Self::PressStart => 36.,
            _ => f32::from(self.height()),
        }
    }

    fn tracking(self) -> f32 {
        match self {
            Self::Menu(_) | Self::Tutorial(_) | Self::Uc1Timed(_) | Self::Uc1NativeTimed(_)
                | Self::Uc1Caption(_) | Self::Uc1NativeCaption(_)
                | Self::Uc1Legal(_) | Self::Uc1NativeLegal(_)
                | Self::Uc1TitlePrompt(_) | Self::Uc1NativeTitlePrompt(_)
                | Self::Uc1PassiveAction(_) | Self::Uc1AnimatedAction(..)
                | Self::Uc1NativeMenuAction(..) => 0.,
            Self::PressStart | Self::Legal => 1.,
        }
    }

    fn uses_uc1_slot_one(self) -> bool {
        matches!(self, Self::Uc1NativeTimed(_) | Self::Uc1NativeCaption(_)
            | Self::Uc1NativeLegal(_) | Self::Uc1NativeTitlePrompt(_)
            | Self::Uc1NativeMenuAction(..))
    }

    fn glyph_scalar(self, scalar: char) -> char {
        // UC1's 6B6198..6B62A0 wraps at spaces/backslashes while leaving
        // underscore in the run. 6B4B34 -> 6B4EF4 then selects the space
        // glyph before measurement or drawing: an authored no-break space.
        if scalar == '_' && matches!(self, Self::Uc1Timed(_) | Self::Uc1NativeTimed(_)
            | Self::Uc1Caption(_) | Self::Uc1NativeCaption(_)
            | Self::Uc1Legal(_) | Self::Uc1NativeLegal(_) | Self::Uc1TitlePrompt(_)
            | Self::Uc1NativeTitlePrompt(_) | Self::Uc1PassiveAction(_) | Self::Uc1AnimatedAction(..)
            | Self::Uc1NativeMenuAction(..))
        {
            ' '
        } else { scalar }
    }

    fn shadow(self) -> Option<(f32, u8)> {
        match self {
            Self::Menu(_) | Self::Tutorial(_) | Self::Uc1Timed(_) | Self::Uc1NativeTimed(_)
                | Self::Uc1Caption(_) | Self::Uc1NativeCaption(_) | Self::Uc1PassiveAction(_) => None,
            Self::PressStart => Some((3.5, 105)),
            Self::Legal => Some((2.5, 48)),
            Self::Uc1Legal(_) | Self::Uc1NativeLegal(_) => Some((2., (0.75_f32 * 127.5) as u8)),
            Self::Uc1TitlePrompt(_) | Self::Uc1NativeTitlePrompt(_) => Some((3., 127)),
            Self::Uc1AnimatedAction(_, offset, alpha) => Some((offset, alpha)),
            Self::Uc1NativeMenuAction(_, shadow) => shadow,
        }
    }
}

/// Retail token parser 0x73dd3c. These are original symbol-face glyph
/// indices for the standard pad layout; no invented button artwork.
fn controller_token(text: &str) -> Option<(usize,u8,f32)> {
    let rest=text.strip_prefix('|')?; let end=rest.find('|')?;
    let (id,scale)=match &rest[..end] {
        "X"=>(5,1.), "C"=>(2,1.), "T"=>(4,1.), "S"=>(3,1.),
        "D-PAD"=>(1,0.8), "D-PAD-UD"=>(13,0.8), "D-PAD-LR"=>(12,0.8),
        "L1"|"L1-NOSWAP"=>(8,1.), "R1"|"R1-NOSWAP"=>(6,1.),
        "L2"=>(9,1.), "R2"=>(7,1.), "A"=>(10,1.), "LA"=>(15,1.),
        "RA"=>(16,1.), "START"=>(11,1.), "SELECT"=>(14,1.), _=>return None,
    };
    Some((end+2,id,scale))
}
/// Timed Message parser 0x6b4778..0x6b4ab8. A known token uses the
/// original pad face and its authored y bias; an unknown paired token
/// is consumed without drawing. Neither parser measures the marker.
fn uc1_message_symbol(text: &str) -> Option<(usize, Option<(u8, f32)>)> {
    let rest = text.strip_prefix('|')?;
    let end = rest.find('|')?;
    let symbol = match &rest[..end] {
        "X" => Some((5, -8.)), "C" => Some((2, -8.)),
        "T" => Some((4, -8.)), "S" => Some((3, -8.)),
        "D-PAD" => Some((1, -20.)), "L1" => Some((8, 8.)),
        "R1" => Some((6, 8.)), "L2" => Some((9, -4.)),
        "R2" => Some((7, -4.)), "A" => Some((10, -4.)),
        "START" => Some((11, -12.)), _ => None,
    };
    Some((end + 2, symbol))
}

fn wrapped_lines(
    text: &str,
    max_width: f32,
    mut width: impl FnMut(&str) -> Option<f32>,
) -> Option<Vec<String>> {
    let mut lines = Vec::new();
    for part in text.split(['\\', '\n']) {
        let mut current = String::new();
        for word in part.split_inclusive(|c: char| c == ' ' || u32::from(c) > 0x100) {
            let prefix = current.len();
            current.push_str(word);
            if prefix > 0 && width(current.trim_end())? > max_width {
                current.truncate(prefix);
                lines.push(current.trim_end().to_owned());
                current = word.to_owned();
            }
        }
        lines.push(current.trim_end().to_owned());
    }
    Some(lines)
}

#[derive(Default)]
pub(super) struct MenuFont(Vec<Face>);

impl MenuFont {
    fn uc1_game3_index(&self) -> Option<usize> {
        self.0.iter().position(|face| !face.symbols && face.metrics.page == "game3_00.tga")
    }

    fn uc1_localized_y_bias(face: &Face) -> Option<f32> {
        match face.metrics.page.as_str() {
            "japanese_00.tga" => Some(1.),
            "korean_00.tga" | "chinese_00.tga" => Some(6.),
            _ => None,
        }
    }

    fn uc1_slot_one_metrics(&self) -> Option<(&PackedFont, bool)> {
        let face = self.0.first()?;
        // Retail menu measurement and paint both select slot one
        // (640900 and 6412D4), including the stock Latin game3 face.
        // Preserve diagnostics/synthetic faces that do not mount it.
        let stock = face.metrics.page == "game3_00.tga" || Self::uc1_localized_y_bias(face).is_some();
        Some((if stock { &self.0[self.uc1_game3_index()?].metrics }
            else { &face.metrics }, stock))
    }

    fn uc1_native_advance(glyph: Glyph, scalar: char) -> f32 {
        // The original parser's two-unit pad is on xadvance (4762C8,
        // packed glyph +14), not on the dimensions used for layout.
        // 6B4BC8..6B4F04 additionally narrows just these two scalars.
        let advance = glyph.advance as f32 + 2.;
        if matches!(scalar, 'm' | '1') { advance * 0.95 } else { advance }
    }

    fn run_glyph(&self, scalar: char, symbol: bool, first: Option<usize>) -> Option<(usize, char, Glyph)> {
        let lookup = |i, face: &Face| {
            // These are explicit substitutions before the stock slot-one
            // lookup (6B4B54, 6B50A4..6B50D4), not standard CP1252.
            // Keep the authored scalar for word breaks and retained glyphs.
            let key = if !symbol && first == Some(i) {
                match scalar {
                    '–' => char::from(0x97),
                    '‘' => char::from(0x92),
                    '’' => '\'',
                    '°' => char::from(0xba),
                    _ => Self::glyph_key(face, scalar),
                }
            } else {
                Self::glyph_key(face, scalar)
            };
            face.metrics.glyph(key).map(|glyph| (i, key, glyph))
        };
        if !symbol && let Some(i) = first
            && let Some(found) = lookup(i, &self.0[i])
        {
            return Some(found);
        }
        self.0.iter().enumerate()
            .filter(|(i, face)| face.symbols == symbol && (symbol || Some(*i) != first))
            .find_map(|(i, face)| lookup(i, face))
    }

    #[cfg(all(test, feature = "runtime"))]
    pub fn with_metrics_for_test(metrics: Vec<PackedFont>) -> Self {
        Self(metrics.into_iter().enumerate().map(|(i, metrics)| Face {
            metrics, atlas: format!("test/{i}"), symbols: false,
        }).collect())
    }

    pub fn load(
        host: &mut dyn HostServices,
        client: ClientId,
        storage: &dyn ClientStorage,
        language: u32,
    ) -> Result<Self> {
        // UC2 ships the font pages in debugrenderingf.pak, UC3 in
        // debugrenderingc.pak (the same names under /font/).
        // UC3's pages are stored top-down (main.fnt `Y` at 0,0 is the top
        // left of the red plane); UC2's are bottom-up.
        let (root, bottom_up) = [("f", true), ("c", false)].into_iter()
            .find_map(|(k, flip)| Some((storage.open_asset(&VfsPath::new(Mount::Asset, &format!("{MAIN}/misc1/debugrendering{k}.pak")).ok()?).ok()?, flip)))
            .context("misc1/debugrendering{f,c}.pak")?;
        let dir = Directory::read(root.as_ref())?;
        let textures = dir
            .items
            .iter()
            .filter(|i| i.kind == "VRAM_DESC")
            .map(|i| VramDesc::read(root.as_ref(), i.payload_offset))
            .collect::<Result<Vec<_>>>()?;
        let localized = match language {
            11 => Some("japanese"),
            12 => Some("korean"),
            16 => Some("chinese"),
            17 => Some("russian"),
            _ => None,
        };
        // The localized atlas contains only a subset of the Latin glyphs.
        // Prefer it when the chosen language supplies the requested scalar.
        let mut faces = Vec::new();
        for (i, name) in localized.into_iter().chain(["main"]).enumerate() {
            let descriptor = storage.open_asset(&VfsPath::new(
                Mount::Asset,
                &format!("PS3_GAME/USRDIR/data/fonts/{name}.fnt"),
            )?)?;
            let bytes = read_all(descriptor.as_ref(), 1 << 20)?;
            let metrics = PackedFont::parse(std::str::from_utf8(&bytes)?)?;
            let page = format!("/font/{}/", metrics.page);
            let texture = textures
                .iter()
                .find(|t| t.name.contains(&page))
                .with_context(|| format!("missing {name} font atlas"))?;
            let [w, h] = metrics.dimensions;
            ensure!(
                texture.width == w && texture.height == h,
                "font page dimensions differ"
            );
            let rgba = texture.decode_storage(root.as_ref(), dir.texture_base)?;
            // UC2 stores this RSX atlas bottom up; mask bits 1/2/4/8 select
            // A/R/G/B of VramDesc's RGBA output. The two-pixel blank border
            // in all 204 main.fnt glyph rectangles confirms the mapping.
            let planes = metrics.coverage_atlas(&rgba.rgba, [3, 0, 1, 2], bottom_up)?;
            let atlas = host
                .upload_rgba(client, 0x4e44_4600 + i as u32, w, h * 4, &planes)?
                .relative()
                .to_owned();
            faces.push(Face { metrics, atlas, symbols: false });
        }
        // 0x20ce8 loads symbol3.fnt as face 2. Its two installed DXT1
        // pages are colour and a separate grayscale mask, not packed glyph
        // planes. Only accept the identified BCAS20097 pair; never turn
        // failure to load this optional face into missing ordinary text.
        if let Some((colour, mask)) = textures.iter().find(|t|t.id==0x294a1d96)
            .zip(textures.iter().find(|t|t.id==0xd77fd2a0))
            .filter(|(a,b)| [a,b].iter().all(|d|d.name.contains("/font/symbol3_00.tga/"))) {
            let load = || -> Result<(PackedFont, Vec<u8>)> {
                let desc=storage.open_asset(&VfsPath::new(Mount::Asset,"PS3_GAME/USRDIR/data/fonts/symbol3.fnt")?)?;
                let bytes=read_all(desc.as_ref(),1<<20)?;
                let metrics=PackedFont::parse_rgba(std::str::from_utf8(&bytes)?)?;
                ensure!([colour.width,colour.height]==metrics.dimensions && [mask.width,mask.height]==metrics.dimensions, "symbol atlas dimensions");
                let mut page=colour.decode(root.as_ref(),dir.texture_base)?;
                let coverage=mask.decode(root.as_ref(),dir.texture_base)?;
                for (dst,src) in page.rgba.chunks_exact_mut(4).zip(coverage.rgba.chunks_exact(4)) { dst[3]=src[0]; }
                crate::hud::retail_quad_uv(&mut page);
                Ok((metrics,page.rgba))
            };
            if let Ok((metrics, rgba))=load() {
                let [w,h]=metrics.dimensions;
                let atlas=host.upload_rgba(client,0x4e444620,w,h,&rgba)?.relative().to_owned();
                faces.push(Face{metrics,atlas,symbols:true});
            }
        }
        Ok(Self(faces))
    }

    /// UC1's executable selects debugrendering6 and the original
    /// art/general/textures/font directory, not the sequel's loose main.fnt.
    /// The stripped atlas names aren't authoritative: the stock glyph
    /// rectangles identify the texture IDs, storage orientation and planes.
    pub(super) fn load_uc1(
        host: &mut dyn HostServices,
        client: ClientId,
        storage: &dyn ClientStorage,
        language: u32,
    ) -> Result<Self> {
        let root = storage.open_asset(&VfsPath::new(
            Mount::Asset, &format!("{MAIN}/misc1/debugrendering6.pak"),
        )?)?;
        let dir = Directory::read(root.as_ref())?;
        let textures = dir.items.iter().filter(|i| i.kind == "VRAM_DESC")
            .map(|i| VramDesc::read(root.as_ref(), i.payload_offset))
            .collect::<Result<Vec<_>>>()?;
        let localized = match language {
            11 => Some(("japanese", 0x94fe_0004)),
            12 => Some(("korean", 0x85f3_27a8)),
            16 => Some(("chinese", 0xa70f_b776)),
            _ => None,
        };
        let mut faces = Vec::new();
        for (name, id) in localized.into_iter().chain([("game3", 0x2758_76b4)]) {
            let descriptor = storage.open_asset(&VfsPath::new(
                Mount::Asset, &format!("PS3_GAME/USRDIR/art/general/textures/font/{name}.fnt"),
            )?)?;
            let bytes = read_all(descriptor.as_ref(), 1 << 20)?;
            let metrics = PackedFont::parse(std::str::from_utf8(&bytes)?)?;
            ensure!(metrics.page == format!("{name}_00.tga"), "UC1 font descriptor page");
            let mut atlases = textures.iter().filter(|texture| texture.id == id);
            let atlas = atlases.next().context("UC1 original font atlas")?;
            ensure!(
                atlases.next().is_none() && [atlas.width, atlas.height] == metrics.dimensions,
                "UC1 font atlas dimensions or identity"
            );
            let rgba = atlas.decode_storage(root.as_ref(), dir.texture_base)?;
            let [w, h] = metrics.dimensions;
            let planes = metrics.coverage_atlas(&rgba.rgba, [3, 0, 1, 2], true)?;
            // The Latin and localized faces can coexist on the same page
            // and must not overwrite identically numbered host uploads.
            let slot = if name == "game3" { 0 } else { language };
            let atlas = host.upload_rgba(client, 0x4e44_4600 + slot, w, h * 4, &planes)?
                .relative().to_owned();
            faces.push(Face { metrics, atlas, symbols: false });
        }
        // UC1 symbol3 is not the sequel's BC1 colour/mask pair. The
        // sole stock 256² page uses 0xaa1b RGBA remap; its 11 FNT glyph
        // rectangles are populated with transparent padding after row flip.
        if let Some(atlas) = textures.iter().find(|t| t.id == 0xdb7a_eec2) {
            let descriptor = storage.open_asset(&VfsPath::new(
                Mount::Asset, "PS3_GAME/USRDIR/art/general/textures/font/symbol3.fnt",
            )?)?;
            let bytes = read_all(descriptor.as_ref(), 1 << 20)?;
            let metrics = PackedFont::parse_rgba(std::str::from_utf8(&bytes)?)?;
            let [w, h] = metrics.dimensions;
            ensure!(metrics.page == "symbol3_00.tga" && [atlas.width, atlas.height] == [w, h]
                && atlas.remap == 0xaa1b && (1..=11).all(|c| metrics.glyph(char::from(c)).is_some()),
                "UC1 symbol atlas layout");
            let mut page = atlas.decode(root.as_ref(), dir.texture_base)?;
            crate::hud::retail_quad_uv(&mut page);
            let asset = host.upload_rgba(client, 0x4e44_4620, w, h, &page.rgba)?.relative().to_owned();
            faces.push(Face { metrics, atlas: asset, symbols: true });
        }
        Ok(Self(faces))
    }

    /// Ordinary UC1 registered HUD button text (c19ac..c1ad4).
    /// This is not the separate display-message-id tutorial box.
    pub(super) fn uc1_button_caption(&self, id: u32, center: [f32;2], line: &str, color:[f32;4]) -> Option<Value> {
        let face=self.0.first()?;
        if let Some(y_bias) = match (face.metrics.page.as_str(), line) {
            ("japanese_00.tga", "ホールド" | "ヒント") => Some(1.),
            ("korean_00.tga", "계속 누르기" | "힌트")
                | ("chinese_00.tga", "按住" | "提示") => Some(6.),
            _ => None,
        } {
            return self.uc1_localized_button_caption(id, center, line, color, face, y_bias);
        }
        if face.metrics.page!="game3_00.tga" || line.is_empty() || line.contains(['\n','\r'])
            || !center.into_iter().all(f32::is_finite)
        { return None; }
        // c1a10 subtracts 500, c1a38/3c pass 1000 x 999, and c1a04/08
        // use font 1 and centered flags 1. Both glyph scales are exactly .6.
        let [x,y]=[center[0]-500.,center[1]];
        let rect=[x.floor() as i32,y.floor() as i32,1000,999];
        let offset=[x-x.floor(),y-y.floor()];
        let style=LabelStyle::Uc1Timed(face.metrics.size.try_into().ok()?);
        let rgba=color.map(|v|(v.clamp(0.,1.)*255.) as u8);
        let (layer, width)=self.layer_with_advance(id,rect,line,rgba,style,true,0.6,offset)?;
        (width<=1000.).then_some(layer)
    }

    fn uc1_localized_button_caption(&self, id: u32, center: [f32; 2],
        line: &str, color: [f32; 4], face: &Face, y_bias: f32,
    ) -> Option<Value> {
        if !center.into_iter().all(f32::is_finite) { return None; }
        let game3 = self.0.iter().find(|f| f.metrics.page == "game3_00.tga")?;
        // C19BC sets both original glyph scales to .6, and C1A04
        // requests face 1 (game3, 4A72C). 6B4F7C/6B504C/6B5068
        // fall back to faces 3/4/5 (4E9C4/4E9E4/4EA04) on a missing
        // glyph. 6B4FB4 adds six vertical units, and only face 3
        // subtracts five at 6B4F08. All use raw .6-scale font pixels.
        const SCALE: f32 = 0.6;
        let mut width = 0.;
        let mut runs = Vec::new();
        for ch in line.chars() {
            if let Some(primary) = game3.metrics.glyph(Self::glyph_key(game3, ch)) {
                // 6B4BE0..6B4F3C measures the original face-1 space
                // without emitting a textured glyph.
                if ch != ' ' { return None; }
                width += Self::uc1_native_advance(primary, ch) * SCALE;
                continue;
            }
            let key = Self::glyph_key(face, ch);
            let g = face.metrics.glyph(key)?;
            let [sx, sy, w, h] = g.texel.map(|v| v as f32);
            let [tw, th] = face.metrics.dimensions.map(|v| v as f32);
            let v = sy + g.plane as f32 * th;
            runs.push((ch, width + g.offset[0] as f32 * SCALE,
                (y_bias + g.offset[1] as f32) * SCALE, w * SCALE, h * SCALE,
                [sx / tw, v / (th * 4.), (sx+w) / tw, (v+h) / (th * 4.)]));
            width += Self::uc1_native_advance(g, ch) * SCALE;
        }
        if width > 1000. { return None; }
        let [x, y] = [center[0] - 500., center[1]];
        let left = (1000. - width) * 0.5 + x - x.floor();
        let top = y - y.floor();
        let tint = color.map(|v| (v.clamp(0., 1.) * 255.) as u8);
        let glyphs = runs.into_iter().map(|(ch, gx, gy, w, h, uv)| {
            let x = left + gx;
            json!({"character":ch, "baseline":[x, top + (face.metrics.base as f32 + y_bias) * SCALE],
                "image":{"asset":face.atlas,"rect":[x, top+gy, w, h],"uv":uv,"tint":tint}})
        }).collect::<Vec<_>>();
        Some(json!({"op":"put","layer":{"id":id,"rect":[x.floor() as i32, y.floor() as i32, 1000, 999],
            "paint":{"kind":"glyph_run","font":"default","size":game3.metrics.size as f32*SCALE,
                "glyphs":glyphs}}}))
    }

    /// UC1 DrawMessage 0xf4e6c..0xf4ff4 uses 100-unit window margins,
    /// starts 150 units above the bottom, and renders style low bits 2
    /// centred with 1x glyph scale and RGBA e0e0e0ff.
    pub(super) fn uc1_timed_hint(&self, id: u32, screen: [u32; 2], line: &str) -> Option<Value> {
        if line.is_empty() { return None; }
        let (metrics, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(metrics.size).ok()?;
        let style = if stock {
            // F4E78 chooses slot 1 even for Latin. 6B6064 takes the
            // same slot's line height; 6B4F7C only falls to the locale
            // if its primary has no glyph. Native button tokens remain
            // slot 2 and retain their authored bias and advance.
            LabelStyle::Uc1NativeTimed(size)
        } else {
            LabelStyle::Uc1Timed(size)
        };
        let bounds = [100, screen[1] as i32 - 150, screen[0] as i32 - 200, 150];
        // 0xf4ee4 passes width - 200 to the 0x6b5aa8 text routine.
        // Measure the original returned glyph and pad advances, not
        // UTF-8 bytes or the number of characters in a button marker.
        let lines = wrapped_lines(line, bounds[2] as f32, |line| self.uc1_message_width(style, line))?;
        self.layer(id, bounds, &lines.join("\n"), [224, 224, 224, 255], style, true)
    }

    fn uc1_message_width(&self, style: LabelStyle, mut text: &str) -> Option<f32> {
        let first_face = if style.uses_uc1_slot_one() {
            Some(self.uc1_game3_index()?)
        } else { None };
        let mut advance = 0.;
        let mut prior = None;
        while let Some(first) = text.chars().next() {
            let (symbol, scalar, len) = match uc1_message_symbol(text) {
                Some((len, None)) => {
                    text = &text[len..];
                    continue;
                }
                Some((len, Some((index, _)))) => (true, char::from(index), len),
                None => (false, style.glyph_scalar(first), first.len_utf8()),
            };
            text = &text[len..];
            let (i, key, glyph) = self.run_glyph(scalar, symbol, first_face)?;
            let font = &self.0[i].metrics;
            let kern = prior.filter(|&(idx, _)| idx == i).map_or(0, |(_, before)| font.kerning(before, key));
            advance += if first_face.is_some() {
                // 6B46AC and the slot-2 path at 6B4820 sum the
                // returned native advances without applying FNT kerning.
                Self::uc1_native_advance(glyph, scalar)
            } else {
                let width_scale = if symbol { 1. } else { style.width() / font.size as f32 };
                width_scale * (glyph.advance + kern) as f32
            };
            prior = Some((i, key));
        }
        Some(advance)
    }

    /// Ordinary retail HUD number (8A2CA8→73EE28→73CB88). Face 1 is
    /// reloaded from main.fnt in the normal boot at 25590; 20CE8 alone
    /// loads game3.fnt, which has no page in this retail package. Keep
    /// menu centering, kerning and symbol fallback out of this primitive.
    pub(super) fn ammo_number(
        &self,
        id: u32,
        screen: [u32; 2],
        total: u32,
        style: crate::hud::AmmoNumberStyle,
        tint: [u8; 4],
    ) -> Option<Value> {
        let face = self.0.iter().find(|f| !f.symbols && f.metrics.page == "main_00.tga")?;
        Self::magazine_total(face, id, screen, total, style.origin, style.scale, tint, 0.)
    }

    /// BCUS98103 c2478 -> bc578 selects font slot 1, loaded with
    /// game3.fnt at boot (4a72c..4a744). The native parser at 4762ac
    /// stores x and y plus two; 6b4be8 reads those adjusted texels.
    pub(super) fn uc1_ammo_number(
        &self,
        id: u32,
        screen: [u32; 2],
        total: u32,
        style: crate::uc1_ammo_hud::NumberStyle,
    ) -> Option<Value> {
        let face = self.0.iter().find(|f| !f.symbols && f.metrics.page == "game3_00.tga")?;
        Self::magazine_total(face, id, screen, total, style.origin, style.scale, style.tint, 2.)
    }

    fn magazine_total(
        face: &Face,
        id: u32,
        screen: [u32; 2],
        total: u32,
        [mut x,y]: [f32; 2],
        k: f32,
        tint: [u8; 4],
        padding: f32,
    ) -> Option<Value> {
        let [w, h] = face.metrics.dimensions.map(|v| v as f32);
        let mut glyphs = Vec::new();
        for ch in format!("{total:>3}").chars() {
            let g = face.metrics.glyph(ch)?;
            let [sx, sy, sw, sh] = g.texel.map(|v| v as f32);
            if ch != ' ' {
                let sx = sx + padding;
                let sy = sy + padding;
                if padding != 0. && (sx + sw > w || sy + sh > h) { return None; }
                let v = sy + g.plane as f32 * h;
                let rect = [x + k * g.offset[0] as f32, y + k * g.offset[1] as f32, k * sw, k * sh];
                let uv = [sx / w, v / (4. * h), (sx + sw) / w, (v + sh) / (4. * h)];
                glyphs.push(json!({"character":ch,"baseline":[rect[0],y+k*face.metrics.base as f32],
                    "image":{"asset":face.atlas,"rect":rect,"uv":uv,"tint":tint}}));
            }
            // The retail FNT parser adds two to xadvance for this raw
            // renderer (7326C8); 73CB88 narrows digit '1' by 0.95.
            let advance = k * (g.advance + 2) as f32;
            x += if ch == '1' { advance * 0.95 } else { advance };
        }
        Some(json!({"op":"put","layer":{"id":id,"rect":[0,0,screen[0],screen[1]],
            "paint":{"kind":"glyph_run","font":"default","size":face.metrics.size as f32*k,"glyphs":glyphs}}}))
    }

    /// UC1 game3.fnt is explicitly ANSI (`unicode=0`). Localized
    /// strings use Unicode, but this atlas indexes the CP1252 slots.
    /// Keep CJK faces, other games' Latin faces and symbol atlases exact.
    fn glyph_key(face: &Face, ch: char) -> char {
        if face.symbols || face.metrics.page != "game3_00.tga" {
            return ch;
        }
        const CP1252: [(char, u8); 27] = [
            ('€', 0x80), ('‚', 0x82), ('ƒ', 0x83), ('„', 0x84), ('…', 0x85),
            ('†', 0x86), ('‡', 0x87), ('ˆ', 0x88), ('‰', 0x89), ('Š', 0x8a),
            ('‹', 0x8b), ('Œ', 0x8c), ('Ž', 0x8e), ('‘', 0x91), ('’', 0x92),
            ('“', 0x93), ('”', 0x94), ('•', 0x95), ('–', 0x96), ('—', 0x97),
            ('˜', 0x98), ('™', 0x99), ('š', 0x9a), ('›', 0x9b), ('œ', 0x9c),
            ('ž', 0x9e), ('Ÿ', 0x9f),
        ];
        CP1252.iter().find_map(|&(c, byte)| (ch == c).then_some(char::from(byte))).unwrap_or(ch)
    }

    /// 171688: measure, then centre in a width-minus-500 box about
    /// height-minus-100. 73E7C8 wraps by word (or wide character) and
    /// recognizes a literal backslash. This uses the installed packed face
    /// and default 0.8 scale, not an inferred per-language override.
    pub fn movie_caption(&self, id: u32, text: &str) -> Option<Value> {
        let size = (self.0.first()?.metrics.size as f32 * 0.8).round() as u16;
        self.movie_caption_style(id, text, 620, LabelStyle::Menu(size), 1.0)
    }

    pub(super) fn movie_caption_at(&self, id: u32, text: &str, center_y: i32, scale: f32) -> Option<Value> {
        let (metrics, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(metrics.size).ok()?;
        let style = if stock {
            // 1C7E5C writes slot 1 to text params +28 before both
            // the measuring and drawing calls at 1C7F10/1C7F4C.
            // This includes Latin: 1C7F94 changes the Japanese scale,
            // not the measuring or drawing face for other locales.
            LabelStyle::Uc1NativeCaption(size)
        } else {
            LabelStyle::Uc1Caption(size)
        };
        self.movie_caption_style(id, text, center_y, style, scale)
    }

    fn movie_caption_style(&self, id: u32, text: &str, center_y: i32, style: LabelStyle, scale: f32) -> Option<Value> {
        let first_face = if style.uses_uc1_slot_one() { Some(self.uc1_game3_index()?) } else { None };
        let primary = &self.0.get(first_face.unwrap_or(0))?.metrics;
        let measured_size = f32::from(style.height()) * scale;
        let advance = |s: &str| -> Option<f32> {
            let mut prior = None;
            let mut width = 0.;
            for ch in s.chars().map(|ch| style.glyph_scalar(ch)) {
                let (i, key, glyph) = self.run_glyph(ch, false, first_face)?;
                let face = &self.0[i].metrics;
                let kern = prior.filter(|(idx, _)| *idx == i)
                    .map_or(0, |(_, c)| face.kerning(c, key));
                width += if first_face.is_some() { Self::uc1_native_advance(glyph, ch) * scale }
                    else { (glyph.advance + kern) as f32 * measured_size / face.size as f32 };
                prior = Some((i, key));
            }
            Some(width)
        };
        let lines = wrapped_lines(text, 780., advance)?;
        let h = (lines.len() as f32 * primary.line_height as f32 * measured_size / primary.size as f32).ceil() as i32;
        self.layer_with_advance(id, [250, center_y - h / 2, 780, h], &lines.join("\n"),
            [0xe0,0xd8,0xc0,255], style, true, scale, [0.; 2])
            .map(|(layer, _)| layer)
    }

    /// The title-page footer uses the entire display width, unlike UC2's
    /// calibrated legal text. UC1 DrawPage 0x636af0..0x636ba0 puts the
    /// white run in a box ending at height - 80.
    /// 0x63e264 bottom-aligns the measured extent. The source attributes
    /// are scale 0.75 (on top of 0x640828's retail base 0.8), white alpha
    /// 0.75 and a two-unit black shadow (0x63e000..0x63e060).
    pub(super) fn uc1_title_legal_layer(
        &self,
        id: u32,
        [width, height]: [u32; 2],
        text: &str,
    ) -> Option<Value> {
        let first = self.0.first()?;
        let original_layout = first.metrics.page == "game3_00.tga" || Self::uc1_localized_y_bias(first).is_some();
        // Native title format branch 640900 measures font 1 and 6412D4
        // chooses font 1 again to draw the title text. Applying this to
        // these two known title runs must not move the background logo.
        let metrics = if original_layout { &self.0[self.uc1_game3_index()?].metrics }
            else { &first.metrics };
        let scale = 0.8_f32 * 0.75;
        // The native parser ends a nonempty line on either backslash or
        // NUL (0x6b6174..0x6b619c). A terminal delimiter is not a third line.
        let extent = text.lines().count() as f32 * (metrics.line_height as f32 * scale);
        let bounds = [0, 0, width as i32, (height as i32 - 80).max(0)];
        let y = bounds[3] as f32 - extent;
        let size = u16::try_from(metrics.size).ok()?;
        let style = if original_layout { LabelStyle::Uc1NativeLegal(size) }
            else { LabelStyle::Uc1Legal(size) };
        self.layer_with_advance(id, bounds, text, [255, 255, 255, (0.75_f32 * 255.) as u8],
            style, true, scale, [0., y])
            .map(|(layer, _)| layer)
    }

    /// The one title action's steady selected state. Native DrawPage
    /// centers its 520-unit cell horizontally and anchors this row at
    /// 485 - 5 at 720p (0x636294..0x6363e0), not the sequel's text origin.
    /// Its selected run uses 0x62da58's white 1.1 scale and 3-unit
    /// shadow, on top of the global 0.8 at 0x640828. Keep the 300 Hz
    /// opacity animation in the retained layer, outside glyph layout.
    pub(super) fn uc1_title_prompt_layer(
        &self,
        id: u32,
        [width, height]: [u32; 2],
        text: &str,
    ) -> Option<Value> {
        let first = self.0.first()?;
        let original_layout = first.metrics.page == "game3_00.tga" || Self::uc1_localized_y_bias(first).is_some();
        let metrics = if original_layout { &self.0[self.uc1_game3_index()?].metrics }
            else { &first.metrics };
        let scale = 0.8_f32 * 1.1;
        let extent = text.lines().count() as f32 * (metrics.line_height as f32 * scale);
        let bounds = [0, 0, width as i32, height as i32];
        let y = 480. - extent * 0.5;
        let size = u16::try_from(metrics.size).ok()?;
        let style = if original_layout { LabelStyle::Uc1NativeTitlePrompt(size) }
            else { LabelStyle::Uc1TitlePrompt(size) };
        self.layer_with_advance(id, bounds, text, [255; 4], style, true, scale, [0., y])
            .map(|(layer, _)| layer)
    }

    /// Stable native text-focus endpoints shared by the ordinary
    /// action and selector classes (100B1DF8, 100B1D78, 100B1CB8).
    /// 62DA58 supplies the focused white 1.1 scale and 3px shadow;
    /// 62DB40 reads 0x70FFE090 through the source ARGB converter.
    /// The 640828 font base is .8 and nonfocused text has no shadow.
    /// Keep row anchoring and transition ownership in the front end.
    pub(super) fn uc1_text_focus_layer(
        &self,
        id: u32,
        rect: [i32; 4],
        text: &str,
        selected: bool,
    ) -> Option<Value> {
        let (metrics, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(metrics.size).ok()?;
        let (color, style, scale) = if selected {
            let style = if stock { LabelStyle::Uc1NativeMenuAction(size, Some((3.,127))) }
                else { LabelStyle::Uc1TitlePrompt(size) };
            ([255; 4], style, 0.8_f32 * 1.1)
        } else {
            let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
                else { LabelStyle::Uc1PassiveAction(size) };
            ([255, 224, 144, 112], style, 0.8)
        };
        let extent = metrics.line_height as f32 * scale;
        let dy = (rect[3] as f32 - extent) * 0.5;
        self.layer_with_advance(id, rect, text, color, style, false, scale, [0., dy])
            .map(|(layer, _)| layer)
    }

    /// Sample just the primary authored 62EC68 track. The retarget and
    /// clock remain in the menu, not in the renderer.
    pub(super) fn uc1_plain_focus_layer(
        &self, id: u32, rect: [i32; 4], text: &str, shape: f32, alpha: f32,
    ) -> Option<Value> {
        let (metrics, stock) = self.uc1_slot_one_metrics()?;
        if !stock {
            if shape == 0. && alpha == 0. { return self.uc1_text_focus_layer(id, rect, text, false); }
            if shape == 1. && alpha == 1. { return self.uc1_text_focus_layer(id, rect, text, true); }
        }
        let size = u16::try_from(metrics.size).ok()?;
        let a = alpha.mul_add(1. - 112. / 255., 112. / 255.);
        let color = [255, shape.mul_add(31., 224.).min(255.) as u8,
            shape.mul_add(111., 144.).min(255.) as u8, (a * 255.) as u8];
        let shadow = 3. * shape;
        // 63DFE8 tests the native radius separately from the sampled
        // alpha. 63E000 rounds the vertical offset; 63E018 packs alpha.
        let shadow = (shadow > 0.).then(|| ((shadow + 0.5).trunc(), (a * 127.5) as u8));
        let style = if stock {
            LabelStyle::Uc1NativeMenuAction(size, shadow)
        } else if let Some((offset, opacity)) = shadow {
            LabelStyle::Uc1AnimatedAction(size, offset, opacity)
        } else { LabelStyle::Uc1PassiveAction(size) };
        let scale = 0.8 * shape.mul_add(0.1, 1.);
        let dy = (rect[3] as f32 - metrics.line_height as f32 * scale) * 0.5;
        self.layer_with_advance(id, rect, text, color, style, false, scale, [0., dy])
            .map(|(layer, _)| layer)
    }

    /// Layout of the normal-height original movie pause page:
    /// shared 636140 measures the typed widgets, centres their 520-wide
    /// binary selector and anchors short pages at y=485 (636468).
    /// The invisible 62E370 spacer contributes .35 of the face height.
    /// The PS3 edge/filter animation is separate from this steady
    /// content layout.
    pub(super) fn uc1_movie_pause_layout(
        &self, screen: [u32; 2], heading: &str,
    ) -> Option<[[i32; 4]; 4]> {
        self.uc1_selector_page_layout(screen, heading, [0., 1., 2.35], 3.35)
            .or_else(|| self.uc1_selector_page_layout(screen, "", [0., 1., 2.35], 3.35))
    }

    /// Game and Language both have three 6359D8 selector rows,
    /// no spacer widgets (645E2C/645EF4/645FBC and 647320/6473C4/647468).
    pub(super) fn uc1_three_selector_layout(
        &self, screen: [u32; 2], heading: &str,
    ) -> Option<[[i32; 4]; 4]> {
        self.uc1_selector_page_layout(screen, heading, [0., 1., 2.], 3.)
    }

    /// 6460F0/646494 group headings (62E5E8), five 6359D8
    /// selector rows and two non-focusable 62E370 .35 spacers.
    /// Reset (64677C) remains the one plain, measured action.
    pub(super) fn uc1_controls_layout(
        &self, screen: [u32; 2], heading: &str, labels: &[String],
    ) -> Option<([i32; 4], [[i32; 4]; 8])> {
        if labels.len() != 8 { return None; }
        let (metrics, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(metrics.size).ok()?;
        let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
            else { LabelStyle::Uc1PassiveAction(size) };
        let advances = labels.iter().map(|s| {
            if s.is_empty() || s.contains(['\n', '\\', '|']) { return None; }
            self.uc1_message_width(style, s)
        }).collect::<Option<Vec<_>>>()?;
        let reset_w = advances[7] * 0.8_f32;
        // This specialist handles the proven single-line form only.
        if advances[..7].iter().any(|&w| w * 0.8 > 520.) { return None; }
        let width = reset_w.max(520.);
        let h = metrics.line_height as f32 * 0.8;
        let (title, x, y) = self.uc1_menu_frame_style(screen, heading, width, 8.7 * h, 0., style)?;
        let offsets = [0., 1., 2., 3., 4.35, 5.35, 6.35, 7.70];
        Some((title, std::array::from_fn(|i| {
            let w = if i == 7 { reset_w.ceil() as i32 } else { 520 };
            [x.round() as i32, (y + h * offsets[i]).round() as i32, w, h.round() as i32]
        })))
    }

    /// Group headings are not the right-aligned 1.25x page heading.
    /// 634518..6345CC draws E01E1400 at normal scale, align (1,1).
    pub(super) fn uc1_control_group_layer(
        &self, id: u32, rect: [i32; 4], text: &str,
    ) -> Option<Value> {
        let (m, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(m.size).ok()?;
        let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
            else { LabelStyle::Uc1PassiveAction(size) };
        let dy = 0.5 * (rect[3] as f32 - m.line_height as f32 * 0.8);
        self.layer_with_advance(id, rect, text, [30, 20, 0, 224], style,
            true, 0.8, [0., dy]).map(|(layer, _)| layer)
    }

    fn uc1_selector_page_layout(
        &self, screen: [u32; 2], heading: &str, offsets: [f32; 3], rows: f32,
    ) -> Option<[[i32; 4]; 4]> {
        let (m, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(m.size).ok()?;
        let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
            else { LabelStyle::Uc1PassiveAction(size) };
        let h = m.line_height as f32 * 0.8;
        let (title, x, y) = self.uc1_menu_frame_style(screen, heading, 520., rows * h, 0., style)?;
        let row = |i: f32| [x.round() as i32, (y + i * h).round() as i32, 520, h.round() as i32];
        Some([title, row(offsets[0]), row(offsets[1]), row(offsets[2])])
    }

    /// Retail 636140 steady measurement for pages with only 62E3E8
    /// text buttons (Options, fresh New Game and fresh Main). Main has
    /// the two 62E370 spacers (64984C, 649A60); between them, the two
    /// conditionally hidden providers measure zero while locked.
    /// This endpoint only applies to the verified single-line labels.
    pub(super) fn uc1_plain_page_layout(
        &self, screen: [u32; 2], heading: &str, labels: &[String], grouped: bool,
    ) -> Option<([i32; 4], Vec<[i32; 4]>)> {
        if grouped && labels.len() != 4 { return None; }
        self.uc1_plain_rows(screen, heading, labels,
            [if grouped { 0.7 } else { 0. }; 2], if grouped { 5. } else { 0. })
    }

    /// Two distinct 62E370 rows in retail Pause: between Bonuses
    /// and Save, and between Load and Restart (649D70 / 6454A4).
    pub(super) fn uc1_gameplay_pause_layout(
        &self, screen: [u32; 2], heading: &str, labels: &[String],
    ) -> Option<([i32; 4], Vec<[i32; 4]>)> {
        if labels.len() != 6 { return None; }
        self.uc1_plain_rows(screen, heading, labels, [0.35, 0.70], 0.)
    }

    fn uc1_plain_rows(
        &self, screen: [u32; 2], heading: &str, labels: &[String], gaps: [f32; 2], raise: f32,
    ) -> Option<([i32; 4], Vec<[i32; 4]>)> {
        if labels.is_empty() { return None; }
        let (m, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(m.size).ok()?;
        let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
            else { LabelStyle::Uc1PassiveAction(size) };
        let measure = |line: &str, scale: f32| {
            if line.is_empty() || line.contains(['\n', '\\', '|']) { return None; }
            Some(self.uc1_message_width(style, line)? * scale)
        };
        let widths = labels.iter().map(|label| measure(label, 0.8)).collect::<Option<Vec<_>>>()?;
        let width = widths.iter().copied().fold(0_f32, f32::max);
        let h = m.line_height as f32 * 0.8;
        let total = (labels.len() as f32 + if labels.len() <= 4 { gaps[0] } else { gaps[1] }) * h;
        let (heading, x, y) = self.uc1_menu_frame_style(screen, heading, width, total, raise, style)?;
        let rows = widths.into_iter().enumerate().map(|(i, w)| {
            let offset = i as f32 + if i < 2 { 0. } else if i < 4 { gaps[0] } else { gaps[1] };
            [x.round() as i32, (y + h * offset).round() as i32, w.ceil() as i32, h.round() as i32]
        }).collect();
        Some((heading, rows))
    }

    fn uc1_menu_frame_style(
        &self, screen: [u32; 2], heading: &str, width: f32, total: f32, raise: f32, style: LabelStyle,
    ) -> Option<([i32; 4], f32, f32)> {
        if heading.contains(['\n', '\\', '|']) { return None; }
        let title_width = self.uc1_message_width(style, heading)? * (0.8_f32 * 1.25);
        // 63629C..636320 centers body and applies capped half heading
        // width. 63663C..636670 places the heading left of the body.
        let x = 0.5 * (screen[0] as f32 - width + title_width.min(width));
        let y = if total <= 270. {
            (485. - total * 0.5).min(620. - total)
        } else {
            0.5 * (screen[1] as f32 - total)
        } - raise;
        Some(([0, y.round() as i32, (x - 60.).round().max(0.) as i32, total.ceil() as i32], x, y))
    }

    /// The 636a44 single-line heading, including 62dac8's fixed 1.25
    /// scale and E01E1400 ARGB. The 640828 font base is .8,
    /// and 63e280 receives alignment (2,0): right and top.
    pub(super) fn uc1_page_heading_layer(
        &self, id: u32, rect: [i32; 4], text: &str,
    ) -> Option<Value> {
        let (m, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(m.size).ok()?;
        let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
            else { LabelStyle::Uc1PassiveAction(size) };
        self.uc1_heading_run(id, rect, text, style)
    }

    fn uc1_heading_run(&self, id: u32, rect: [i32; 4], text: &str, style: LabelStyle) -> Option<Value> {
        if rect[2] <= 0 || text.lines().count() != 1 { return None; }
        let (mut layer, advance) = self.layer_with_advance(
            id, rect, text, [30, 20, 0, 224], style,
            false, 0.8_f32 * 1.25, [0.; 2],
        )?;
        // Do not pretend to implement the native multi-line extent here.
        // Only render this specialist endpoint if the complete run fits.
        if advance > rect[2] as f32 { return None; }
        Self::shift_uc1_text_x(&mut layer, rect[2] as f32 - advance)?;
        Some(layer)
    }

    pub fn layer(
        &self,
        id: u32,
        rect: [i32; 4],
        text: &str,
        color: [u8; 4],
        style: LabelStyle,
        center: bool,
    ) -> Option<Value> {
        self.layer_with_advance(id, rect, text, color, style, center, 1., [0.; 2])
            .map(|(layer, _)| layer)
    }

    /// The secondary provider uses the measure of the same primary label
    /// already placed in this row (original 40082C), not a fixed column.
    /// Both labels remain one layer, so leaving the page clears the suffix.
    pub(super) fn menu_label(
        &self,
        id: u32,
        rect: [i32; 4],
        text: &str,
        color: [u8; 4],
        style: LabelStyle,
        center: bool,
        secondary: Option<&str>,
    ) -> Option<Value> {
        let (mut primary, advance) =
            self.layer_with_advance(id, rect, text, color, style, center, 1., [0.; 2])?;
        if let Some(help) = secondary.filter(|s| !s.is_empty())
            && let LabelStyle::Menu(size) = style
        {
            // 40082C places the suffix 25 units after the measured run.
            // 400564 applies 0.70 text scale, 0xff785a28 tint, and
            // vertical centering relative to the primary's line.
            let scale = 0.7f32;
            let metrics = &self.0.first()?.metrics;
            let left = if center { (rect[2] as f32 - advance) * 0.5 } else { 0. };
            let dx = left + advance + 25.;
            let dy = ((1. - scale) * f32::from(size) * metrics.line_height as f32
                / metrics.size as f32) * 0.5;
            if let Some((mut label, _)) = self.layer_with_advance(
                id, rect, help, [120, 90, 40, color[3]], style, false, scale, [dx, dy],
            )
                && let Some(glyphs) = label["layer"]["paint"]["glyphs"].as_array_mut()
                && let Some(run) = primary["layer"]["paint"]["glyphs"].as_array_mut()
            {
                run.append(glyphs);
            }
        }
        Some(primary)
    }

    /// One original right-aligned 633428 value run. During the native
    /// transition a second run is composed in its caller.
    pub(super) fn uc1_selector_value_layer(
        &self,
        id: u32,
        rect: [i32; 4],
        text: &str,
        color: [u8; 4],
        dx: f32,
    ) -> Option<Value> {
        let (metrics, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(metrics.size).ok()?;
        let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
            else { LabelStyle::Menu(size) };
        // 63364C/633658 applies the value's .75 transform before
        // 6420F8 composes the text state. 64082C multiplies it by the
        // shared stock font base .8 at 0x1006E930.
        let scale = 0.75 * 0.8;
        let dy = (rect[3] as f32 - metrics.line_height as f32 * scale) * 0.5;
        let (mut label, advance) = self.layer_with_advance(
            id, rect, text, color, style, false, scale, [0., dy],
        )?;
        Self::shift_uc1_text_x(&mut label, rect[2] as f32 - advance + dx)?;
        Some(label)
    }

    fn shift_uc1_text_x(value: &mut Value, dx: f32) -> Option<()> {
        for glyph in value["layer"]["paint"]["glyphs"].as_array_mut()? {
            for pixel_x in ["/baseline/0", "/image/rect/0"] {
                let v = glyph.pointer_mut(pixel_x)?;
                *v = json!(v.as_f64()? + f64::from(dx));
            }
        }
        Some(())
    }

    /// UC1 two-position widget 0x633b18: draw both extrema, not a new
    /// string in a fixed column on each input event. The max label is
    /// right-aligned to the full edge; the min label is right-aligned
    /// 20 units before the measured max box (633cfc..633d54).
    /// The outer page/row placement is still host-owned.
    pub(super) fn uc1_binary_selector_layer(
        &self,
        id: u32,
        rect: [i32; 4],
        choices: [&str; 2],
        selected_max: bool,
        tint: [u8; 4],
    ) -> Option<Value> {
        self.uc1_binary_selector_sample(id, rect, choices,
            crate::adapter::uc1_binary_extrema(selected_max), tint)
    }

    pub(super) fn uc1_binary_selector_sample(
        &self, id: u32, rect: [i32; 4], choices: [&str; 2],
        appearance: [(f32, f32); 2], tint: [u8; 4],
    ) -> Option<Value> {
        let (metrics, stock) = self.uc1_slot_one_metrics()?;
        let size = u16::try_from(metrics.size).ok()?;
        let style = if stock { LabelStyle::Uc1NativeMenuAction(size, None) }
            else { LabelStyle::Menu(size) };
        let build = |index: usize| {
            let (magnification, alpha) = appearance[index];
            let mut color = tint;
            color[3] = (f32::from(color[3]) * alpha) as u8;
            // 640828 applies the base scale to the sampled original
            // widget appearance before its measured right alignment.
            let scale = 0.8 * magnification;
            let line_height = metrics.line_height as f32;
            let dy = ((rect[3] as f32) - line_height * scale) * 0.5;
            self.layer_with_advance(id, rect, choices[index], color, style, false, scale, [0., dy])
        };
        let (mut max, max_advance) = build(1)?;
        let (mut min, min_advance) = build(0)?;
        let right = rect[2] as f32;
        Self::shift_uc1_text_x(&mut min, right - max_advance - min_advance - 20.)?;
        Self::shift_uc1_text_x(&mut max, right - max_advance)?;
        let max_glyphs = max["layer"]["paint"]["glyphs"].as_array_mut()?;
        min["layer"]["paint"]["glyphs"].as_array_mut()?.append(max_glyphs);
        Some(min)
    }

    fn layer_with_advance(
        &self,
        id: u32,
        rect: [i32; 4],
        text: &str,
        color: [u8; 4],
        style: LabelStyle,
        center: bool,
        label_scale: f32,
        origin: [f32; 2],
    ) -> Option<(Value, f32)> {
        let first_face = if style.uses_uc1_slot_one() {
            Some(self.uc1_game3_index()?)
        } else { None };
        let primary = self.0.get(first_face.unwrap_or(0))?;
        let size = f32::from(style.height()) * label_scale;
        let baseline = size * primary.metrics.base as f32 / primary.metrics.size as f32;
        let line_height = size * primary.metrics.line_height as f32 / primary.metrics.size as f32;
        let mut glyphs = Vec::new();
        let mut shadows = Vec::new();
        let mut advance = 0f32;
        for (line, text) in text.lines().enumerate() {
            let mut x = 0.;
            let y = line as f32 * line_height;
            let mut previous = None;
            let mut placed = Vec::new();
            let mut remaining=text;
            while let Some(first)=remaining.chars().next() {
                let native_symbol = if matches!(style, LabelStyle::Uc1Timed(_) | LabelStyle::Uc1NativeTimed(_)) {
                    match uc1_message_symbol(remaining) {
                        Some((n, Some((id, bias)))) => Some((n, id, bias)),
                        Some((n, None)) => {
                            remaining = &remaining[n..];
                            continue;
                        }
                        None => None,
                    }
                } else { None };
                let token = if matches!(style, LabelStyle::Tutorial(_)) {
                    controller_token(remaining)
                } else {
                    native_symbol.map(|(n, id, _)| (n, id, 1.))
                };
                let (ch,symbol,stretch,n)=token.map_or((style.glyph_scalar(first),false,1.,first.len_utf8()), |(n,idx,stretch)| (char::from(idx), true, stretch, n));
                remaining=&remaining[n..];
                let (idx, key, glyph) = self.run_glyph(ch, symbol, first_face)?;
                let face = &self.0[idx];
                let (scale, x_scale) = if native_symbol.is_some() || first_face.is_some() {
                    (label_scale, label_scale)
                } else {
                    (stretch * size / face.metrics.size as f32,
                     stretch * style.width() * label_scale / face.metrics.size as f32)
                };
                if previous.is_some() {
                    x += style.tracking();
                }
                if first_face.is_none() && let Some((i, left)) = previous
                    && i == idx
                {
                    x += x_scale * face.metrics.kerning(left, key) as f32;
                }
                let [sx, sy, sw, sh] = glyph.texel.map(|v| v as f32);
                let [w, h] = face.metrics.dimensions.map(|v| v as f32);
                let v = sy + glyph.plane as f32 * h;
                if (symbol || !ch.is_whitespace()) && sw > 0. && sh > 0. {
                    let ah = if symbol {h} else {4.*h};
                    placed.push((
                        if symbol { char::from_u32(0xe000+u32::from(ch)).unwrap() } else { ch },
                        face,
                        [
                            x + glyph.offset[0] as f32 * x_scale,
                            if let Some((_, _, bias)) = native_symbol {
                                y + (bias + glyph.offset[1] as f32) * scale
                            } else if symbol { // Sequel 0x73dd3c: centre heights; baseline bias +2.
                                y + (primary.metrics.line_height as f32 * size / primary.metrics.size as f32 - sh*scale)*0.5 + (2.+glyph.offset[1] as f32)*scale
                            } else if first_face.is_some() {
                                // 6B4FB4 adds +6 for a fallback face, while
                                // 6B4F08 changes that to +1 for Japanese.
                                y + (glyph.offset[1] as f32 + Self::uc1_localized_y_bias(face).unwrap_or(0.)) * scale
                            } else { y + baseline + (glyph.offset[1] - face.metrics.base) as f32 * scale },
                            sw * x_scale,
                            sh * scale,
                        ],
                        [sx / w, v / ah, (sx + sw) / w, (v + sh) / ah],
                    ));
                }
                x += if first_face.is_some() { Self::uc1_native_advance(glyph, ch) }
                    else { glyph.advance as f32 } * x_scale;
                previous = Some((idx, key));
            }
            advance = advance.max(x);
            let left = if center {
                (rect[2] as f32 - x) * 0.5
            } else {
                0.
            };
            for (ch, face, mut dst, uv) in placed {
                dst[0] += left + origin[0];
                dst[1] += origin[1];
                let positioned = |rect: [f32; 4], tint: [u8; 4]| json!({"character":ch,"baseline":[rect[0],y+baseline+origin[1]],"image":{"asset":face.atlas,"rect":rect,"uv":uv,"tint":tint}});
                if let Some((offset, alpha)) = style.shadow() {
                    let mut shadow_rect = dst;
                    shadow_rect[1] += offset;
                    shadows.push(positioned(shadow_rect, [0, 0, 0, alpha]));
                }
                glyphs.push(positioned(dst, color));
            }
        }
        if !shadows.is_empty() {
            shadows.append(&mut glyphs);
            glyphs = shadows;
        }
        Some((
            json!({"op":"put","layer":{"id":id,"rect":rect,"paint":{"kind":"glyph_run","font":"default","size":size,"glyphs":glyphs}}}),
            advance,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tutorial_tokens_select_the_original_symbol_face() -> Result<()> {
        assert_eq!(controller_token("|LA| to move"),Some((4,15,1.)));
        assert_eq!(controller_token("|X| to jump"),Some((3,5,1.)));
        assert_eq!(controller_token("|R1-NOSWAP|"),Some((11,6,1.)));
        assert_eq!(controller_token("|missing|"),None);
        let ordinary="info size=20\ncommon lineHeight=20 base=15 scaleW=4 scaleH=4 pages=1 packed=1\npage id=0 file=\"a.tga\"\nchars count=1\nchar id=65 x=0 y=0 width=2 height=2 xoffset=0 yoffset=0 xadvance=3 page=0 chnl=1";
        let symbols="info size=20\ncommon lineHeight=20 base=15 scaleW=8 scaleH=8 pages=1 packed=0\npage id=0 file=\"symbols.tga\"\nchars count=1\nchar id=15 x=2 y=3 width=4 height=4 xoffset=0 yoffset=0 xadvance=4 page=0 chnl=15";
        let f=MenuFont(vec![Face{metrics:PackedFont::parse(ordinary)?,atlas:"regular".into(),symbols:false},
            Face{metrics:PackedFont::parse_rgba(symbols)?,atlas:"pad".into(),symbols:true}]);
        let draw=f.layer(1,[0,0,1280,64],"A|LA|A",[255;4],LabelStyle::Tutorial(20),false).unwrap();
        let glyphs=draw["layer"]["paint"]["glyphs"].as_array().unwrap();
        assert_eq!(glyphs.len(),3);
        assert_eq!(glyphs[1]["image"]["asset"],"pad");
        assert_eq!(glyphs[1]["image"]["uv"],json!([0.25,0.375,0.75,0.875]));
        assert_eq!(glyphs[2]["image"]["rect"][0],7.0);
        Ok(())
    }
    #[test]
    fn kerned_glyphs_use_the_native_plane_bearing_and_center() -> Result<()> {
        let data = "info size=20\ncommon lineHeight=20 base=15 scaleW=4 scaleH=4 pages=1 packed=1\npage id=0 file=\"test.tga\"\nchars count=2\nchar id=65 x=0 y=0 width=2 height=3 xoffset=-1 yoffset=1 xadvance=10 page=0 chnl=4\nchar id=86 x=2 y=1 width=2 height=3 xoffset=1 yoffset=2 xadvance=10 page=0 chnl=1\nkernings count=1\nkerning first=65 second=86 amount=-2";
        let font = MenuFont(vec![Face {
            metrics: PackedFont::parse(data)?,
            atlas: "character_atlas".into(), symbols: false,
        }]);
        let command = font
            .layer(
                1,
                [10, 20, 60, 40],
                "AV",
                [4, 5, 6, 255],
                LabelStyle::Menu(20),
                true,
            )
            .unwrap();
        let paint: crysirror_scene::layer::Paint =
            serde_json::from_value(command["layer"]["paint"].clone())?;
        let crysirror_scene::layer::Paint::GlyphRun { glyphs, .. } = paint else {
            panic!("expected retained glyphs")
        };
        let first = glyphs[0].image.as_ref().unwrap();
        let second = glyphs[1].image.as_ref().unwrap();
        assert_eq!(first.rect, [20., 1., 2., 3.]);
        assert_eq!(first.uv, [0., 0.5, 0.5, 11. / 16.]);
        assert_eq!(first.tint, [4, 5, 6, 255]);
        assert_eq!(second.rect, [30., 2., 2., 3.]);
        assert_eq!(second.uv, [0.5, 1. / 16., 1., 4. / 16.]);
        assert!(
            font.layer(1, [0, 0, 1, 1], "X", [255; 4], LabelStyle::Menu(20), false)
                .is_none()
        );
        Ok(())
    }

    #[cfg(feature = "runtime")]
    #[test]
    #[ignore = "requires BCAS20097 01.00 via UNCHARTED2_ROOT"]
    fn installed_hud_ammo_total_matches_retail_font_commands() -> Result<()> {
        use crysirror_core::service::MemoryAssetReader;
        use crate::{adapter::tests::installed_archive, combat::CombatData};
        use crysirror_core::vfs::VfsProvider;
        let root = std::path::PathBuf::from(
            std::env::var_os("UNCHARTED2_ROOT").context("UNCHARTED2_ROOT")?,
        );
        let assets = root.join(MAIN);
        let data = std::fs::read_to_string(root.join("PS3_GAME/USRDIR/data/fonts/main.fnt"))?;
        let metrics = PackedFont::parse(&data)?;
        let reader = MemoryAssetReader(std::fs::read(assets.join("misc1/debugrenderingf.pak"))?.into());
        let dir = Directory::read(&reader)?;
        let desc = dir.items.iter().filter(|i| i.kind == "VRAM_DESC")
            .map(|i| VramDesc::read(&reader, i.payload_offset))
            .collect::<Result<Vec<_>>>()?.into_iter()
            .find(|t| t.id == 0x3142_27d8).context("native main.fnt atlas")?;
        assert!(desc.name.contains("/font/main_00.tga/"));
        let rgba = desc.decode_storage(&reader, dir.texture_base)?;
        let planes = metrics.coverage_atlas(&rgba.rgba, [3, 0, 1, 2], true)?;
        let [w, h] = metrics.dimensions;
        for ch in '0'..='9' {
            let g = metrics.glyph(ch).unwrap();
            let [x,y,gw,gh] = g.texel;
            let alpha = |x,y| planes[((g.plane as u32 * h + y)*w+x) as usize*4+3];
            assert!((0..gh).any(|r| (0..gw).any(|c| alpha(x+c,y+r) != 0)), "{ch}");
            assert!((0..gw).all(|c| alpha(x+c,y) == 0), "{ch}: atlas V orientation");
        }
        let font = MenuFont(vec![Face { metrics, atlas: "disc_main_00".into(), symbols: false }]);
        let dc = installed_archive("hud-ammo-total", "dc1.psarc")?;
        let settings = read_all(dc.open("hud-settings.bin")?.as_ref(),1<<20)?;
        let definitions = read_all(dc.open("weapons.bin")?.as_ref(),1<<20)?;
        let combat = CombatData::parse(&[("weapons",&definitions)])?;
        let panels = crate::hud::ammo_panels(&settings)?;
        let rgba = [221,211,181,255];
        let red = [255,0,0,255];
        // Actual PPU captures from 8A27B4→8B6D88→73CB88. First
        // column is before final viewport transform; V is remapped to
        // the physically reversed row in our packed coverage atlas.
        for (key, clip, total, returned, color, x0, x1, uv0, uv1) in [
            (0xfa98_d21c,8,8,"8",rgba,120.0,None,[0.,0.],None),
            (0xfa98_d21c,8,0,"0",red,119.25,None,[49.,96.],None),
            (0xf7db_f4c5,15,24,"24",rgba,111.0,Some(127.5),[142.,93.],Some([186.,93.])),
            (0xf7db_f4c5,15,14,"14",red,114.0,Some(126.63749694824219),[162.,31.],Some([186.,93.])),
        ] {
            let style = panels[&key].number_style();
            assert_eq!(style.origin,[102.,74.]);
            assert_eq!(style.scale,0.75);
            assert_eq!(combat.weapons[&key].clip,clip);
            let limit = combat.hud_ammo_limits[&key];
            assert_eq!(limit,-1);
            let (value,tint) = style.state(4.min(total as u32),clip,total,limit).unwrap();
            assert_eq!((value,tint),(total as u32,color));
            let command = font.ammo_number(1,[1280,720],value,style,tint).unwrap();
            let paint: crysirror_scene::layer::Paint = serde_json::from_value(command["layer"]["paint"].clone())?;
            let crysirror_scene::layer::Paint::GlyphRun { glyphs, .. } = paint else {
                panic!("not a retained original asset glyph run")
            };
            assert_eq!(glyphs.len(),returned.len());
            for ((glyph, ch), (x, min)) in glyphs.iter().zip(returned.chars()).zip(
                std::iter::once((x0,uv0)).chain(x1.zip(uv1))
            ) {
                let image = glyph.image.as_ref().unwrap();
                let f = font.0[0].metrics.glyph(ch).unwrap();
                assert_eq!(image.asset,"disc_main_00");
                assert_eq!(image.rect,[x,77.75,f.texel[2] as f32*0.75,23.25]);
                assert_eq!(image.tint,color);
                assert_eq!(image.uv,[min[0]/256.,(min[1]+f.plane as f32*128.)/512.,
                    (min[0]+f.texel[2] as f32)/256.,(min[1]+f.plane as f32*128.+31.)/512.]);
            }
            assert_eq!(style.state(0,0,0,limit),None);
            assert_eq!(style.state(0,clip,-1,limit),None);
            assert_eq!(style.state(4,clip,3,limit),None);
            assert_eq!(style.state(0,51,24,limit),None);
        }
        assert!(MenuFont::default().ammo_number(1,[1280,720],8,panels[&0xfa98_d21c].number_style(),rgba).is_none());
        Ok(())
    }

    #[test]
    #[ignore = "requires BCAS20097 01.00 via UNCHARTED2_ROOT"]
    fn installed_title_prompt_uses_disc_metrics_and_ink() -> Result<()> {
        use crysirror_core::service::MemoryAssetReader;
        let root = std::path::PathBuf::from(
            std::env::var_os("UNCHARTED2_ROOT").context("UNCHARTED2_ROOT")?,
        );
        let data = std::fs::read_to_string(root.join("PS3_GAME/USRDIR/data/fonts/main.fnt"))?;
        let font = PackedFont::parse(&data)?;
        let reader = MemoryAssetReader(
            std::fs::read(root.join(MAIN).join("misc1/debugrenderingf.pak"))?.into(),
        );
        let dir = Directory::read(&reader)?;
        let page = format!("/font/{}/", font.page);
        let desc = dir
            .items
            .iter()
            .filter(|i| i.kind == "VRAM_DESC")
            .map(|i| VramDesc::read(&reader, i.payload_offset))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .find(|d| d.name.contains(&page))
            .context("retail atlas")?;
        let surface = desc.decode_storage(&reader, dir.texture_base)?;
        let image = font.coverage_atlas(&surface.rgba, [3, 0, 1, 2], true)?;
        let [w, h] = font.dimensions;
        assert_eq!((font.size, font.base, w, h), (42, 34, 256, 128));
        let mut ink = 0usize;
        let mut count = 0;
        for ch in (0..=0xffff).filter_map(char::from_u32) {
            let Some(g) = font.glyph(ch) else { continue };
            count += 1;
            let [x, y, gw, gh] = g.texel;
            for r in 0..gh {
                for c in 0..gw {
                    let idx = (g.plane as u32 * h + y + r) * w + x + c;
                    let alpha = image[idx as usize * 4 + 3];
                    if c == 0 || r == 0 || c + 1 == gw || r + 1 == gh {
                        assert_eq!(alpha, 0, "nonempty border for {ch:?}");
                    }
                    ink += usize::from(alpha > 0);
                }
            }
        }
        assert_eq!(count, 204);
        assert_eq!(ink, 41968);
        for (text, expected) in [
            ("Press the START button", 324),
            ("New Game", 160),
            ("AV", 42),
        ] {
            let chars = text.chars().collect::<Vec<_>>();
            let advance = chars
                .iter()
                .map(|c| font.glyph(*c).unwrap().advance)
                .sum::<i32>()
                + chars
                    .windows(2)
                    .map(|a| font.kerning(a[0], a[1]))
                    .sum::<i32>();
            assert_eq!(advance, expected);
        }
        let menu = MenuFont(vec![Face {
            metrics: font,
            atlas: "disc_font".into(), symbols: false,
        }]);
        let command = menu
            .layer(
                1,
                [0, 470, 1280, 50],
                "Press the START button",
                [200, 200, 195, 255],
                LabelStyle::PressStart,
                true,
            )
            .unwrap();
        let cmd: crysirror_scene::layer::Paint =
            serde_json::from_value(command["layer"]["paint"].clone())?;
        let crysirror_scene::layer::Paint::GlyphRun { glyphs, .. } = cmd else {
            panic!("expected retained glyphs")
        };
        let (shadows, ink) = glyphs.split_at(glyphs.len() / 2);
        assert_eq!(ink.len(), 19);
        assert_eq!(ink[0].character, 'P');
        assert_eq!(ink.last().unwrap().character, 'n');
        let first = ink[0].image.as_ref().unwrap();
        let last = ink.last().unwrap().image.as_ref().unwrap();
        assert!((first.rect[0] - 490.).abs() < 3.);
        assert!((last.rect[0] + last.rect[2] - 790.).abs() < 3.);
        for (sh, face) in shadows.iter().zip(ink) {
            let sh = sh.image.as_ref().unwrap();
            let face = face.image.as_ref().unwrap();
            assert_eq!(sh.uv, face.uv);
            assert_eq!(sh.rect[1], face.rect[1] + 3.5);
            assert_eq!(sh.tint, [0, 0, 0, 105]);
            assert_eq!(face.tint, [200, 200, 195, 255]);
        }
        Ok(())
    }
}
