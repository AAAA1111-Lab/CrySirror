// SPDX-License-Identifier: MPL-2.0
//! `TMXTiledMap` (3.x `2d/CCTMXXMLParser.cpp`, `CCTMXLayer.cpp`; MIT):
//! tilesets, tile layers (XML, CSV, base64 with zlib or gzip), object
//! groups and properties. Each layer is a node of the map with its tiles
//! as quads of the tileset texture; orthogonal, isometric and staggered
//! positions follow `TMXLayer::positionAt`.
use super::sprite::TexId;
use super::{Content, ObjId, Runtime};
use crate::math::{Size, Vec2};
use crate::xml::{self, Element};
use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::io::Read;

pub const FLIP_H: u32 = 0x8000_0000;
pub const FLIP_V: u32 = 0x4000_0000;
pub const FLIP_D: u32 = 0x2000_0000;

#[derive(Clone, Debug)]
pub struct Tileset {
    pub first_gid: u32,
    pub tile: Size,
    pub spacing: f32,
    pub margin: f32,
    pub offset: Vec2,
    pub texture: TexId,
    pub image_px: [u32; 2],
}

#[derive(Clone, Debug)]
pub struct TileLayer {
    pub name: String,
    pub cols: u32,
    pub rows: u32,
    pub gids: Vec<u32>,
    pub tileset: Option<Tileset>,
    pub map_tile: Size,
    pub orientation: i64,
    pub offset: Vec2,
    pub properties: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default)]
pub struct ObjectGroup {
    pub name: String,
    pub offset: Vec2,
    pub properties: BTreeMap<String, String>,
    pub objects: Vec<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, Default)]
pub struct Map {
    pub orientation: i64,
    pub size: [u32; 2],
    pub tile: Size,
    pub properties: BTreeMap<String, String>,
    pub groups: Vec<ObjectGroup>,
    pub tile_properties: BTreeMap<u32, BTreeMap<String, String>>,
}

fn properties(e: &Element) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(p) = e.child("properties") {
        for prop in p.all("property") {
            out.insert(prop.attr("name").unwrap_or("").to_owned(), prop.attr("value").map_or_else(|| prop.text.clone(), str::to_owned));
        }
    }
    out
}

fn decode_data(data: &Element, count: usize) -> Result<Vec<u32>> {
    let encoding = data.attr("encoding").unwrap_or("");
    let gids = match encoding {
        "base64" => {
            use base64::Engine;
            let clean: String = data.text.chars().filter(|c| !c.is_whitespace()).collect();
            let raw = base64::engine::general_purpose::STANDARD.decode(clean).context("TMX base64")?;
            let bytes = match data.attr("compression") {
                Some("zlib") => {
                    let mut out = Vec::new();
                    flate2::read::ZlibDecoder::new(&raw[..]).take(1 << 26).read_to_end(&mut out).context("TMX zlib")?;
                    out
                }
                Some("gzip") => {
                    let mut out = Vec::new();
                    flate2::read::GzDecoder::new(&raw[..]).take(1 << 26).read_to_end(&mut out).context("TMX gzip")?;
                    out
                }
                None | Some("") => raw,
                Some(other) => bail!("TMX compression {other} is not supported"),
            };
            bytes.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
        }
        "csv" => data.text.split(',').filter_map(|v| v.trim().parse::<u32>().ok()).collect(),
        _ => data.all("tile").map(|t| t.attr("gid").and_then(|g| g.parse().ok()).unwrap_or(0)).collect(),
    };
    let mut gids: Vec<u32> = gids;
    gids.resize(count, 0);
    Ok(gids)
}

impl Runtime {
    /// `TMXTiledMap::create(file)`: the map node with one child per layer.
    pub fn load_tmx(&mut self, name: &str, map_node: crate::node::NodeId) -> Result<Map> {
        let rel = self.files.resolve(name).with_context(|| format!("TMX map not found: {name}"))?;
        let dir = rel.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        let root = xml::parse(&self.files.read_rel(&rel)?).with_context(|| rel.clone())?;
        self.tmx_from_xml(&root, &dir, map_node)
    }

    pub fn tmx_from_xml(&mut self, root: &Element, dir: &str, map_node: crate::node::NodeId) -> Result<Map> {
        let s = self.content_scale();
        let orientation = match root.attr("orientation").unwrap_or("orthogonal") {
            "orthogonal" => 0,
            "hexagonal" => 1,
            "isometric" => 2,
            "staggered" => 3,
            other => bail!("TMX orientation {other} is not supported"),
        };
        let cols = root.attr_f32("width").unwrap_or(0.) as u32;
        let rows = root.attr_f32("height").unwrap_or(0.) as u32;
        let tile = Size::new(root.attr_f32("tilewidth").unwrap_or(0.) / s, root.attr_f32("tileheight").unwrap_or(0.) / s);
        let mut map = Map { orientation, size: [cols, rows], tile, properties: properties(root), ..Default::default() };
        let mut tilesets = Vec::new();
        for ts in root.all("tileset") {
            let first = ts.attr_f32("firstgid").unwrap_or(1.) as u32;
            let (ts_el, ts_dir) = match ts.attr("source") {
                Some(src) => {
                    let path = crate::files::normalize(&format!("{dir}/{src}"));
                    let el = xml::parse(&self.files.read_rel(&path)?).with_context(|| path.clone())?;
                    (el, path.rsplit_once('/').map_or(String::new(), |(d, _)| d.to_owned()))
                }
                None => (ts.clone(), dir.to_owned()),
            };
            for t in ts_el.all("tile") {
                let id = t.attr_f32("id").unwrap_or(0.) as u32;
                map.tile_properties.insert(first + id, properties(t));
            }
            let Some(image) = ts_el.child("image") else { continue };
            let src = image.attr("source").unwrap_or("");
            let path = crate::files::normalize(&format!("{ts_dir}/{src}"));
            let texture = self.add_image(&format!("/{path}"))?;
            let image_px = self.texture(texture)?.pixels;
            let offset = ts_el.child("tileoffset").map_or(Vec2::ZERO, |o| Vec2::new(o.attr_f32("x").unwrap_or(0.) / s, o.attr_f32("y").unwrap_or(0.) / s));
            tilesets.push(Tileset {
                first_gid: first,
                tile: Size::new(ts_el.attr_f32("tilewidth").unwrap_or(tile.width * s) / s, ts_el.attr_f32("tileheight").unwrap_or(tile.height * s) / s),
                spacing: ts_el.attr_f32("spacing").unwrap_or(0.),
                margin: ts_el.attr_f32("margin").unwrap_or(0.),
                offset,
                texture,
                image_px,
            });
        }
        let mut z = 0;
        for el in &root.children {
            match el.name.as_str() {
                "layer" => {
                    let lc = el.attr_f32("width").unwrap_or(cols as f32) as u32;
                    let lr = el.attr_f32("height").unwrap_or(rows as f32) as u32;
                    let count = (lc as usize) * (lr as usize);
                    anyhow::ensure!(count <= 1 << 24, "TMX layer too large");
                    let gids = match el.child("data") {
                        Some(d) => decode_data(d, count)?,
                        None => vec![0; count],
                    };
                    let used = gids.iter().map(|g| g & !(FLIP_H | FLIP_V | FLIP_D)).filter(|g| *g != 0).min();
                    let tileset = used.and_then(|g| tilesets.iter().rev().find(|t| t.first_gid <= g).cloned());
                    let visible = el.attr("visible") != Some("0");
                    let opacity = el.attr_f32("opacity").unwrap_or(1.);
                    let offset = Vec2::new(el.attr_f32("offsetx").or(el.attr_f32("x")).unwrap_or(0.) / s, -el.attr_f32("offsety").or(el.attr_f32("y")).unwrap_or(0.) / s);
                    let layer = TileLayer { name: el.attr("name").unwrap_or("").to_owned(), cols: lc, rows: lr, gids, tileset, map_tile: tile, orientation, offset, properties: properties(el) };
                    let content_size = Size::new(lc as f32 * tile.width, lr as f32 * tile.height);
                    let name = layer.name.clone();
                    let (_, node) = self.new_node("TMXLayer", Content::Tiles(Box::new(layer)));
                    self.graph.set_content_size(node, content_size)?;
                    self.graph.set_position(node, offset)?;
                    self.graph.get_mut(node)?.visible = visible;
                    self.graph.set_opacity(node, (opacity * 255.) as u8)?;
                    self.graph.attach(map_node, node, z, Some(z), Some(&name))?;
                    z += 1;
                }
                "objectgroup" => {
                    let mut g = ObjectGroup {
                        name: el.attr("name").unwrap_or("").to_owned(),
                        offset: Vec2::new(el.attr_f32("offsetx").unwrap_or(0.) / s, el.attr_f32("offsety").unwrap_or(0.) / s),
                        properties: properties(el),
                        objects: Vec::new(),
                    };
                    for o in el.all("object") {
                        let mut d = properties(o);
                        for (k, v) in &o.attrs {
                            d.insert(k.clone(), v.clone());
                        }
                        // Upstream flips y into GL coordinates (map height - y - height).
                        let y = o.attr_f32("y").unwrap_or(0.) / s;
                        let h = o.attr_f32("height").unwrap_or(0.) / s;
                        let map_h = rows as f32 * tile.height;
                        d.insert("y".into(), format!("{}", map_h - y - h));
                        if let Some(x) = o.attr_f32("x") {
                            d.insert("x".into(), format!("{}", x / s));
                        }
                        g.objects.push(d);
                    }
                    map.groups.push(g);
                    z += 1;
                }
                _ => {}
            }
        }
        self.graph.set_content_size(map_node, Size::new(cols as f32 * tile.width, rows as f32 * tile.height))?;
        Ok(map)
    }
}

impl TileLayer {
    /// `TMXLayer::positionAt` (points, bottom-left of the tile).
    pub fn position_at(&self, x: u32, y: u32) -> Vec2 {
        let (tw, th) = (self.map_tile.width, self.map_tile.height);
        match self.orientation {
            2 => Vec2::new(tw / 2. * (self.cols as f32 + x as f32 - y as f32 - 1.), th / 2. * ((self.rows as f32 * 2. - x as f32 - y as f32) - 2.)),
            3 => {
                let dx = if y % 2 == 1 { tw / 2. } else { 0. };
                Vec2::new(x as f32 * tw + dx, (self.rows as f32 - y as f32 - 1.) * (th / 2.))
            }
            1 => {
                let dy = if x % 2 == 1 { -th / 2. } else { 0. };
                Vec2::new(x as f32 * tw * 3. / 4., (self.rows as f32 - y as f32 - 1.) * th + dy)
            }
            _ => Vec2::new(x as f32 * tw, (self.rows as f32 - y as f32 - 1.) * th),
        }
    }

    pub fn gid(&self, x: u32, y: u32) -> u32 {
        if x >= self.cols || y >= self.rows {
            return 0;
        }
        self.gids[(y * self.cols + x) as usize]
    }

    /// The tile's source rectangle in tileset pixels
    /// (`TMXTilesetInfo::getRectForGID`).
    pub fn tile_rect(&self, gid: u32, scale: f32) -> Option<[f32; 4]> {
        let ts = self.tileset.as_ref()?;
        let gid = gid & !(FLIP_H | FLIP_V | FLIP_D);
        if gid < ts.first_gid {
            return None;
        }
        let idx = gid - ts.first_gid;
        let (tw, th) = (ts.tile.width * scale, ts.tile.height * scale);
        let max_x = ((ts.image_px[0] as f32 - ts.margin * 2. + ts.spacing) / (tw + ts.spacing)).floor().max(1.) as u32;
        let x = (idx % max_x) as f32 * (tw + ts.spacing) + ts.margin;
        let y = (idx / max_x) as f32 * (th + ts.spacing) + ts.margin;
        Some([x, y, tw, th])
    }
}

pub fn tile_layer(rt: &Runtime, obj: ObjId) -> Result<&TileLayer> {
    match &rt.ext(rt.node_of(obj)?)?.content {
        Content::Tiles(t) => Ok(t),
        _ => bail!("{} is not a TMXLayer", rt.class_of(obj)),
    }
}
