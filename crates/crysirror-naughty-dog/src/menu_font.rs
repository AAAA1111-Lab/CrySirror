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
use crysirror_image::bmfont::PackedFont;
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
    PressStart,
    Legal,
}

impl LabelStyle {
    pub fn height(self) -> u16 {
        match self {
            Self::Menu(size) | Self::Tutorial(size) => size,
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
            Self::Menu(_) | Self::Tutorial(_) => 0.,
            Self::PressStart | Self::Legal => 1.,
        }
    }

    fn shadow(self) -> Option<(f32, u8)> {
        match self {
            Self::Menu(_) | Self::Tutorial(_) => None,
            Self::PressStart => Some((3.5, 105)),
            Self::Legal => Some((2.5, 48)),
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
#[derive(Default)]
pub(super) struct MenuFont(Vec<Face>);

impl MenuFont {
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
        let [w, h] = face.metrics.dimensions.map(|v| v as f32);
        let [mut x, y] = style.origin;
        let k = style.scale;
        let mut glyphs = Vec::new();
        for ch in format!("{total:>3}").chars() {
            let g = face.metrics.glyph(ch)?;
            let [sx, sy, sw, sh] = g.texel.map(|v| v as f32);
            if ch != ' ' {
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

    /// 171688: measure, then centre in a width-minus-500 box about
    /// height-minus-100. 73E7C8 wraps by word (or wide character) and
    /// recognizes a literal backslash. This uses the installed packed face
    /// and default 0.8 scale, not an inferred per-language override.
    pub fn movie_caption(&self, id: u32, text: &str) -> Option<Value> {
        let primary = &self.0.first()?.metrics;
        let size = (primary.size as f32 * 0.8).round() as u16;
        let advance = |s: &str| -> Option<f32> {
            let mut prior = None;
            let mut width = 0.;
            for ch in s.chars() {
                let (i, face, glyph) = self.0.iter().enumerate().filter(|(_, f)| !f.symbols)
                    .find_map(|(i,f)| f.metrics.glyph(ch).map(|g| (i, &f.metrics, g)))?;
                let kern = prior.filter(|(idx, _)| *idx == i)
                    .map_or(0, |(_, c)| face.kerning(c, ch));
                width += (glyph.advance + kern) as f32 * size as f32 / face.size as f32;
                prior = Some((i, ch));
            }
            Some(width)
        };
        let mut lines = Vec::new();
        for part in text.split(['\\', '\n']) {
            let mut current = String::new();
            for word in part.split_inclusive(|c: char| c == ' ' || u32::from(c) > 0x100) {
                let prefix = current.len();
                current.push_str(word);
                if prefix > 0 && advance(current.trim_end())? > 780. {
                    current.truncate(prefix);
                    lines.push(current.trim_end().to_owned());
                    current = word.to_owned();
                }
            }
            lines.push(current.trim_end().to_owned());
        }
        let h = (lines.len() as f32 * primary.line_height as f32 * size as f32 / primary.size as f32).ceil() as i32;
        self.layer(id, [250, 620 - h / 2, 780, h], &lines.join("\n"), [0xe0,0xd8,0xc0,255],
            LabelStyle::Menu(size), true)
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
        let primary = self.0.first()?;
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
                let token=if matches!(style,LabelStyle::Tutorial(_)) { controller_token(remaining) } else { None };
                let (ch,symbol,stretch,n)=token.map_or((first,false,1.,first.len_utf8()), |(n,idx,stretch)| (char::from(idx), true, stretch, n));
                remaining=&remaining[n..];
                let (idx, glyph) = self
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_,f)| f.symbols == symbol)
                    .find_map(|(i, f)| f.metrics.glyph(ch).map(|g| (i, g)))?;
                let face = &self.0[idx];
                let scale = stretch * size / face.metrics.size as f32;
                let x_scale = stretch * style.width() * label_scale / face.metrics.size as f32;
                if previous.is_some() {
                    x += style.tracking();
                }
                if let Some((i, left)) = previous
                    && i == idx
                {
                    x += x_scale * face.metrics.kerning(left, ch) as f32;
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
                            if symbol { // Original 0x73dd3c: center the two glyph heights; baseline bias +2.
                                y + (primary.metrics.line_height as f32 * size / primary.metrics.size as f32 - sh*scale)*0.5 + (2.+glyph.offset[1] as f32)*scale
                            } else { y + baseline + (glyph.offset[1] - face.metrics.base) as f32 * scale },
                            sw * x_scale,
                            sh * scale,
                        ],
                        [sx / w, v / ah, (sx + sw) / w, (v + sh) / ah],
                    ));
                }
                x += glyph.advance as f32 * x_scale;
                previous = Some((idx, ch));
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
