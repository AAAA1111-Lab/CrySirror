// SPDX-License-Identifier: MPL-2.0
//! three.js scenes as GLB: materials, object trees, Wavefront OBJ/MTL as
//! `OBJLoader`/`MTLLoader` read them, and the `Object3D.toJSON` format
//! `ObjectLoader` parses (three.js r117–r132, MIT; semantics only).
//!
//! three.js materials map onto engine materials: `MeshBasicMaterial` and
//! `SpriteMaterial` are unlit; Lambert, Phong, Toon and Standard are lit by
//! the engine's lights (Phong's shininess becomes a roughness, Lambert
//! takes no specular). Colours keep their three.js values: they are the
//! renderer's working values whatever its output encoding. A texture three.js
//! samples with `LinearEncoding` has its bytes sRGB-encoded so that the
//! engine's sRGB sampling returns them unchanged.
use super::glb;
use crate::{pbr::PbrMaterial, shapes::Shape};
use anyhow::{Context, Result, bail, ensure};
use glam::{Mat4, Quat, Vec3};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Basic,
    Lambert,
    Phong,
    Toon,
    Standard,
    Physical,
    Normal,
    Depth,
    Sprite,
}

impl Kind {
    /// The kind of a three.js material class name.
    pub fn from_type(name: &str) -> Option<Kind> {
        Some(match name {
            "MeshBasicMaterial" => Kind::Basic,
            "MeshLambertMaterial" => Kind::Lambert,
            "MeshPhongMaterial" => Kind::Phong,
            "MeshToonMaterial" => Kind::Toon,
            "MeshStandardMaterial" => Kind::Standard,
            "MeshPhysicalMaterial" => Kind::Physical,
            "MeshNormalMaterial" => Kind::Normal,
            "MeshDepthMaterial" => Kind::Depth,
            "SpriteMaterial" => Kind::Sprite,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    #[default]
    Front,
    Back,
    Double,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    /// Index into the scene's images.
    pub image: usize,
    pub repeat: [f32; 2],
    pub offset: [f32; 2],
}

impl Texture {
    pub fn new(image: usize) -> Self {
        Texture { image, repeat: [1.; 2], offset: [0.; 2] }
    }
}

/// A three.js material's parameters (the constructors' defaults).
#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub name: String,
    pub kind: Kind,
    pub color: [f32; 3],
    pub opacity: f32,
    pub transparent: bool,
    pub alpha_test: f32,
    pub side: Side,
    pub depth_write: bool,
    pub map: Option<Texture>,
    pub emissive: [f32; 3],
    pub specular: [f32; 3],
    pub shininess: f32,
    pub roughness: f32,
    pub metalness: f32,
    pub vertex_colors: bool,
    pub flat_shading: bool,
}

impl Material {
    pub fn new(kind: Kind) -> Self {
        Material {
            name: String::new(),
            kind,
            color: [1.; 3],
            opacity: 1.,
            transparent: false,
            alpha_test: 0.,
            side: Side::Front,
            depth_write: true,
            map: None,
            emissive: [0.; 3],
            specular: [17. / 255.; 3],
            shininess: 30.,
            roughness: 1.,
            metalness: 0.,
            vertex_colors: false,
            flat_shading: false,
        }
    }

    /// Features of this material the engine draws differently; the caller
    /// reports them.
    pub fn unsupported(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.kind == Kind::Depth {
            out.push("MeshDepthMaterial is drawn as a Lambert material".into());
        }
        if self.vertex_colors && matches!(self.kind, Kind::Normal | Kind::Toon) {
            out.push(format!("material `{}`: vertex colours on a normal/toon material are not drawn", self.name));
        }
        out
    }

    /// The engine material (texture fields index the document's images).
    pub fn to_engine(&self) -> PbrMaterial {
        self.to_engine_for(false)
    }

    /// The engine material for a renderer whose output is sRGB-encoded
    /// (`srgb_output`): normal colours are display values there.
    pub fn to_engine_for(&self, srgb_output: bool) -> PbrMaterial {
        let mut m = PbrMaterial::default();
        m.base_color_factor = [self.color[0], self.color[1], self.color[2], self.opacity];
        m.emissive_factor = self.emissive;
        m.emissive_strength = 1.;
        m.metallic_factor = 0.;
        m.roughness_factor = 1.;
        match self.kind {
            Kind::Basic | Kind::Sprite => m.unlit = true,
            Kind::Normal => {
                m.unlit = true;
                m.effect = Some(crysirror_scene::effect::ShaderEffect::ViewNormal { display_referred: srgb_output });
            }
            Kind::Standard | Kind::Physical => {
                m.metallic_factor = self.metalness.clamp(0., 1.);
                m.roughness_factor = self.roughness.clamp(0., 1.);
            }
            Kind::Phong => {
                // Blinn-Phong exponent n ≈ GGX α = √(2 / (n + 2)).
                m.roughness_factor = (2. / (self.shininess.max(0.) + 2.)).sqrt().clamp(0.02, 1.);
                let l = 0.2126 * self.specular[0] + 0.7152 * self.specular[1] + 0.0722 * self.specular[2];
                m.specular_factor = (l / 0.04).clamp(0., 1.);
            }
            Kind::Toon => {
                m.specular_factor = 0.;
                m.effect = Some(crysirror_scene::effect::ShaderEffect::ToonStep);
            }
            Kind::Lambert | Kind::Depth => m.specular_factor = 0.,
        }
        if self.vertex_colors && m.effect.is_none() {
            m.effect = Some(crysirror_scene::effect::ShaderEffect::VertexColor);
        }
        let cull_front = self.side == Side::Back;
        m.double_sided = self.side == Side::Double;
        if self.transparent {
            m.alpha_mode = crysirror_scene::material::AlphaMode::Blend;
            m.blend_alpha_test = self.alpha_test.max(0.);
            m.raster_queue = Some(crysirror_scene::material::RasterQueue { order: 3000, depth_write: self.depth_write, cull_front });
        } else {
            if self.alpha_test > 0. {
                m.alpha_mode = crysirror_scene::material::AlphaMode::Mask;
                m.alpha_cutoff = self.alpha_test;
            }
            if cull_front {
                m.raster_queue = Some(crysirror_scene::material::RasterQueue { order: 2000, depth_write: true, cull_front });
            }
        }
        if let Some(t) = &self.map {
            m.base_color_texture = Some(t.image);
            // three.js transforms texture coordinates (v up) before the
            // flipped image is sampled; glTF coordinates run v down.
            m.uv_scale = t.repeat;
            m.uv_offset = [t.offset[0], 1. - t.offset[1] - t.repeat[1]];
        }
        m
    }
}

/// An encoded image and whether three.js samples it with `LinearEncoding`.
#[derive(Clone, Debug)]
pub struct Image {
    pub bytes: Vec<u8>,
    pub linear: bool,
}

#[derive(Clone, Debug)]
pub struct Mesh {
    pub shape: Shape,
    /// Scene material of each material index the shape's groups use.
    pub materials: Vec<Option<usize>>,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub name: String,
    pub uuid: String,
    pub user_data: Value,
    /// Local transform.
    pub matrix: Mat4,
    pub visible: bool,
    pub children: Vec<usize>,
    pub mesh: Option<Mesh>,
}

impl Node {
    pub fn new(name: impl Into<String>) -> Self {
        Node { name: name.into(), uuid: String::new(), user_data: Value::Null, matrix: Mat4::IDENTITY, visible: true, children: Vec::new(), mesh: None }
    }
}

/// A three.js object tree with its materials and images.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    /// What the conversion does not draw.
    pub dropped: Vec<String>,
    /// The renderer encodes its output as sRGB (three.js `outputEncoding`).
    pub srgb_output: bool,
}

/// sRGB encoding of a linear byte (`LinearEncoding` texels re-encoded so an
/// sRGB sampler returns them).
fn encode_byte(v: u8) -> u8 {
    let c = v as f32 / 255.;
    let e = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 };
    (e * 255.).round().clamp(0., 255.) as u8
}

/// Image bytes for a GLB: PNG and JPEG pass through, other formats and
/// linear textures are decoded and written as PNG.
pub fn glb_image(image: &Image) -> Result<(Vec<u8>, &'static str)> {
    let b = &image.bytes;
    if !image.linear {
        if b.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Ok((b.clone(), "image/png"));
        }
        if b.starts_with(&[0xff, 0xd8]) {
            return Ok((b.clone(), "image/jpeg"));
        }
    }
    let mut s = crysirror_image::decode_standard(b).context("texture image")?;
    if image.linear {
        let table: Vec<u8> = (0..=255u8).map(encode_byte).collect();
        for px in s.rgba.chunks_exact_mut(4) {
            for c in &mut px[..3] {
                *c = table[*c as usize];
            }
        }
    }
    Ok((crysirror_image::encode_png(&s)?, "image/png"))
}

impl Scene {
    /// Add a root node with one mesh.
    pub fn add_mesh(&mut self, name: &str, shape: Shape, materials: Vec<Option<usize>>) -> usize {
        let mut n = Node::new(name);
        n.mesh = Some(Mesh { shape, materials });
        self.nodes.push(n);
        self.roots.push(self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    pub fn to_document(&self, generator: &str) -> Result<glb::Document> {
        let mut doc = glb::Document { generator: generator.into(), dropped: self.dropped.clone(), ..Default::default() };
        for i in &self.images {
            doc.images.push(glb_image(i)?);
        }
        for m in &self.materials {
            let engine = m.to_engine_for(self.srgb_output);
            doc.materials.push(glb::Material {
                name: m.name.clone(),
                base_color: engine.base_color_factor,
                base_color_texture: engine.base_color_texture,
                double_sided: engine.double_sided,
                engine: Some(engine),
                ..Default::default()
            });
            doc.dropped.extend(m.unsupported());
        }
        // Invisible subtrees are not drawn.
        let mut stack: Vec<(usize, Option<usize>)> = self.roots.iter().map(|r| (*r, None)).collect();
        let mut out_roots = Vec::new();
        let mut out: Vec<glb::Node> = Vec::new();
        let mut links: Vec<(usize, usize)> = Vec::new();
        while let Some((i, parent)) = stack.pop() {
            let n = &self.nodes[i];
            if !n.visible {
                continue;
            }
            let (scale, rotation, translation) = n.matrix.to_scale_rotation_translation();
            let mut g = glb::Node::named(n.name.clone());
            g.translation = translation.to_array();
            g.rotation = rotation.to_array();
            g.scale = scale.to_array();
            if let Some(mesh) = &n.mesh {
                let flat = mesh.materials.iter().flatten().any(|m| self.materials[*m].flat_shading);
                let shape = if flat { flat_normals(&mesh.shape) } else { mesh.shape.clone() };
                let prims = shape.to_primitives(&mesh.materials);
                if !prims.is_empty() {
                    doc.meshes.push((n.name.clone(), prims));
                    g.mesh = Some(doc.meshes.len() - 1);
                }
            }
            out.push(g);
            let me = out.len() - 1;
            match parent {
                Some(p) => links.push((p, me)),
                None => out_roots.push(me),
            }
            for c in n.children.iter().rev() {
                stack.push((*c, Some(me)));
            }
        }
        for (p, c) in links {
            out[p].children.push(c);
        }
        doc.nodes = out;
        doc.roots = out_roots;
        Ok(doc)
    }
}

/// Face normals on unshared vertices (`flatShading`).
fn flat_normals(s: &Shape) -> Shape {
    let mut o = Shape { groups: s.groups.clone(), ..Default::default() };
    for tri in s.indices.chunks_exact(3) {
        let p: [Vec3; 3] = std::array::from_fn(|k| Vec3::from_array(s.positions[tri[k] as usize]));
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero().to_array();
        for &i in tri {
            o.indices.push(o.positions.len() as u32);
            o.positions.push(s.positions[i as usize]);
            o.normals.push(n);
            o.uvs.push(s.uvs.get(i as usize).copied().unwrap_or([0.; 2]));
            if let Some(c) = s.colors.get(i as usize) {
                o.colors.push(*c);
            }
        }
    }
    o
}

fn color_of(v: &Value) -> Option<[f32; 3]> {
    let c = v.as_u64()? as u32;
    Some([((c >> 16) & 255) as f32 / 255., ((c >> 8) & 255) as f32 / 255., (c & 255) as f32 / 255.])
}

fn f32_of(v: &Value) -> Option<f32> {
    v.as_f64().map(|f| f as f32)
}

/// Bytes of a `data:` URI (base64 or percent-free text).
pub fn data_uri(uri: &str) -> Result<Vec<u8>> {
    let rest = uri.strip_prefix("data:").context("not a data URI")?;
    let (meta, payload) = rest.split_once(',').context("data URI without payload")?;
    if meta.ends_with(";base64") {
        base64(payload)
    } else {
        Ok(payload.as_bytes().to_vec())
    }
}

fn base64(s: &str) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => bail!("invalid base64"),
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------
// Object3D.toJSON (ObjectLoader).

/// Parse an `Object3D.toJSON` document. `read` returns the bytes of an
/// image URL that is not a `data:` URI (relative to the page).
pub fn parse_object_json(json: &Value, read: &mut dyn FnMut(&str) -> Result<Vec<u8>>) -> Result<Scene> {
    let mut scene = Scene::default();
    let mut images: HashMap<String, usize> = HashMap::new();
    for i in json["images"].as_array().into_iter().flatten() {
        let uuid = i["uuid"].as_str().unwrap_or_default().to_string();
        let Some(url) = i["url"].as_str() else {
            scene.dropped.push(format!("image {uuid}: not a single URL"));
            continue;
        };
        let bytes = if url.starts_with("data:") { data_uri(url)? } else { read(url).with_context(|| format!("image {url}"))? };
        images.insert(uuid, scene.images.len());
        scene.images.push(Image { bytes, linear: true });
    }
    let mut textures: HashMap<String, Texture> = HashMap::new();
    for t in json["textures"].as_array().into_iter().flatten() {
        let Some(&image) = t["image"].as_str().and_then(|u| images.get(u)) else { continue };
        // `encoding` 3001 is sRGBEncoding; the default is linear.
        if t["encoding"].as_u64() == Some(3001) {
            scene.images[image].linear = false;
        }
        let pair = |v: &Value, d: f32| [v[0].as_f64().map_or(d, |f| f as f32), v[1].as_f64().map_or(d, |f| f as f32)];
        let mut tex = Texture::new(image);
        tex.repeat = pair(&t["repeat"], 1.);
        tex.offset = pair(&t["offset"], 0.);
        textures.insert(t["uuid"].as_str().unwrap_or_default().to_string(), tex);
    }
    let mut materials: HashMap<String, usize> = HashMap::new();
    for m in json["materials"].as_array().into_iter().flatten() {
        let ty = m["type"].as_str().unwrap_or_default();
        let Some(kind) = Kind::from_type(ty) else {
            bail!("material type {ty} is not converted");
        };
        let mut mat = Material::new(kind);
        mat.name = m["name"].as_str().unwrap_or_default().to_string();
        if let Some(c) = color_of(&m["color"]) {
            mat.color = c;
        }
        if let Some(c) = color_of(&m["emissive"]) {
            mat.emissive = c;
        }
        if let Some(c) = color_of(&m["specular"]) {
            mat.specular = c;
        }
        mat.opacity = f32_of(&m["opacity"]).unwrap_or(1.);
        mat.transparent = m["transparent"].as_bool().unwrap_or(false);
        mat.alpha_test = f32_of(&m["alphaTest"]).unwrap_or(0.);
        mat.depth_write = m["depthWrite"].as_bool().unwrap_or(true);
        mat.side = match m["side"].as_u64() {
            Some(1) => Side::Back,
            Some(2) => Side::Double,
            _ => Side::Front,
        };
        mat.shininess = f32_of(&m["shininess"]).unwrap_or(30.);
        mat.roughness = f32_of(&m["roughness"]).unwrap_or(1.);
        mat.metalness = f32_of(&m["metalness"]).unwrap_or(0.);
        mat.vertex_colors = m["vertexColors"].as_bool().unwrap_or(false);
        mat.flat_shading = m["flatShading"].as_bool().unwrap_or(false);
        mat.map = m["map"].as_str().and_then(|u| textures.get(u)).cloned();
        materials.insert(m["uuid"].as_str().unwrap_or_default().to_string(), scene.materials.len());
        scene.materials.push(mat);
    }
    let mut geometries: HashMap<String, Shape> = HashMap::new();
    for g in json["geometries"].as_array().into_iter().flatten() {
        let uuid = g["uuid"].as_str().unwrap_or_default().to_string();
        geometries.insert(uuid, json_geometry(g)?);
    }
    let root = &json["object"];
    ensure!(root.is_object(), "no object");
    let r = json_object(root, &mut scene, &geometries, &materials)?;
    if let Some(r) = r {
        scene.roots.push(r);
    }
    Ok(scene)
}

fn json_geometry(g: &Value) -> Result<Shape> {
    let n = |k: &str, d: f64| g[k].as_f64().unwrap_or(d);
    use std::f64::consts::PI;
    Ok(match g["type"].as_str().unwrap_or_default() {
        "BoxGeometry" | "BoxBufferGeometry" => crate::shapes::box_geometry(n("width", 1.), n("height", 1.), n("depth", 1.), [n("widthSegments", 1.), n("heightSegments", 1.), n("depthSegments", 1.)]),
        "PlaneGeometry" | "PlaneBufferGeometry" => crate::shapes::plane_geometry(n("width", 1.), n("height", 1.), [n("widthSegments", 1.), n("heightSegments", 1.)]),
        "SphereGeometry" | "SphereBufferGeometry" => crate::shapes::sphere_geometry(n("radius", 1.), [n("widthSegments", 32.), n("heightSegments", 16.)], [n("phiStart", 0.), n("phiLength", 2. * PI)], [n("thetaStart", 0.), n("thetaLength", PI)], false),
        "CylinderGeometry" | "CylinderBufferGeometry" => crate::shapes::cylinder_geometry(
            [n("radiusTop", 1.), n("radiusBottom", 1.)],
            n("height", 1.),
            [n("radialSegments", 8.), n("heightSegments", 1.)],
            g["openEnded"].as_bool().unwrap_or(false),
            [n("thetaStart", 0.), n("thetaLength", 2. * PI)],
            false,
        ),
        "BufferGeometry" => buffer_geometry(&g["data"])?,
        t => bail!("geometry type {t} is not converted"),
    })
}

fn buffer_geometry(d: &Value) -> Result<Shape> {
    let floats = |name: &str| -> Result<(Vec<f32>, usize)> {
        let a = &d["attributes"][name];
        if a.is_null() {
            return Ok((Vec::new(), 0));
        }
        ensure!(!a["normalized"].as_bool().unwrap_or(false), "normalized {name} attribute");
        let size = a["itemSize"].as_u64().context("itemSize")? as usize;
        let v = a["array"].as_array().context("attribute array")?.iter().map(|x| x.as_f64().unwrap_or(0.) as f32).collect();
        Ok((v, size))
    };
    let (p, ps) = floats("position")?;
    ensure!(ps == 3, "position item size");
    let (nrm, ns) = floats("normal")?;
    let (uv, us) = floats("uv")?;
    let (col, cs) = floats("color")?;
    let mut s = Shape { positions: p.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(), ..Default::default() };
    if ns == 3 {
        s.normals = nrm.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    }
    if us == 2 {
        s.uvs = uv.chunks_exact(2).map(|c| [c[0], c[1]]).collect();
    }
    if cs == 3 || cs == 4 {
        s.colors = col.chunks_exact(cs).map(|c| [c[0], c[1], c[2], if cs == 4 { c[3] } else { 1. }]).collect();
    }
    s.indices = match d["index"]["array"].as_array() {
        Some(a) => a.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect(),
        None => (0..s.positions.len() as u32).collect(),
    };
    if s.normals.is_empty() {
        s = flat_normals(&s);
        s.groups.clear();
    }
    for gr in d["groups"].as_array().into_iter().flatten() {
        s.groups.push((gr["start"].as_u64().unwrap_or(0) as usize, gr["count"].as_u64().unwrap_or(0) as usize, gr["materialIndex"].as_u64().unwrap_or(0) as usize));
    }
    Ok(s)
}

fn json_object(o: &Value, scene: &mut Scene, geometries: &HashMap<String, Shape>, materials: &HashMap<String, usize>) -> Result<Option<usize>> {
    let ty = o["type"].as_str().unwrap_or_default();
    let mut n = Node::new(o["name"].as_str().unwrap_or_default());
    n.uuid = o["uuid"].as_str().unwrap_or_default().to_string();
    n.user_data = o["userData"].clone();
    n.visible = o["visible"].as_bool().unwrap_or(true);
    if let Some(m) = o["matrix"].as_array().filter(|m| m.len() == 16) {
        let a: Vec<f32> = m.iter().map(|x| x.as_f64().unwrap_or(0.) as f32).collect();
        n.matrix = Mat4::from_cols_slice(&a);
    } else {
        let v3 = |v: &Value, d: f32| Vec3::new(v[0].as_f64().map_or(d, |f| f as f32), v[1].as_f64().map_or(d, |f| f as f32), v[2].as_f64().map_or(d, |f| f as f32));
        let q = &o["quaternion"];
        let rot = if q.is_array() { Quat::from_xyzw(q[0].as_f64().unwrap_or(0.) as f32, q[1].as_f64().unwrap_or(0.) as f32, q[2].as_f64().unwrap_or(0.) as f32, q[3].as_f64().unwrap_or(1.) as f32) } else { Quat::IDENTITY };
        n.matrix = Mat4::from_scale_rotation_translation(v3(&o["scale"], 1.), rot, v3(&o["position"], 0.));
    }
    match ty {
        "Scene" | "Group" | "Object3D" | "Bone" => {}
        "Mesh" => {
            let gid = o["geometry"].as_str().unwrap_or_default();
            let mut shape = geometries.get(gid).with_context(|| format!("mesh {}: geometry {gid}", n.name))?.clone();
            let mats: Vec<Option<usize>> = match &o["material"] {
                // One material draws the whole geometry; groups apply to
                // material arrays only.
                Value::String(u) => {
                    shape.groups.clear();
                    vec![materials.get(u).copied()]
                }
                Value::Array(a) => a.iter().map(|u| u.as_str().and_then(|u| materials.get(u)).copied()).collect(),
                _ => vec![None],
            };
            n.mesh = Some(Mesh { shape, materials: mats });
        }
        t => {
            scene.dropped.push(format!("object {} of type {t} is not drawn", n.name));
            return Ok(None);
        }
    }
    let me = scene.nodes.len();
    scene.nodes.push(n);
    for c in o["children"].as_array().into_iter().flatten() {
        if let Some(ci) = json_object(c, scene, geometries, materials)? {
            scene.nodes[me].children.push(ci);
        }
    }
    Ok(Some(me))
}

// ---------------------------------------------------------------------
// Wavefront OBJ / MTL.

/// MTL materials by name as `MTLLoader` creates them (all Phong).
pub fn parse_mtl(text: &str) -> HashMap<String, HashMap<String, String>> {
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once(char::is_whitespace).map_or((line, ""), |(k, v)| (k, v.trim()));
        let key = key.to_lowercase();
        if key == "newmtl" {
            cur = Some(value.to_string());
            out.entry(value.to_string()).or_default();
        } else if let Some(c) = &cur {
            out.get_mut(c).unwrap().insert(key, value.to_string());
        }
    }
    out
}

fn rgb(v: &str) -> [f32; 3] {
    let mut it = v.split_whitespace().map(|x| x.parse::<f32>().unwrap_or(0.));
    [it.next().unwrap_or(0.), it.next().unwrap_or(0.), it.next().unwrap_or(0.)]
}

/// A material from MTL properties (`MaterialCreator.createMaterial_`).
fn mtl_material(name: &str, props: Option<&HashMap<String, String>>, scene: &mut Scene, read: &mut dyn FnMut(&str) -> Result<Vec<u8>>) -> Material {
    let mut m = Material::new(Kind::Phong);
    m.name = name.to_string();
    let Some(props) = props else { return m };
    let mut tex = |value: &str, scene: &mut Scene| -> Option<Texture> {
        let items: Vec<&str> = value.split_whitespace().collect();
        let mut t = Texture::new(0);
        let mut rest = Vec::new();
        let mut i = 0;
        while i < items.len() {
            match items[i] {
                "-s" if i + 3 < items.len() => {
                    t.repeat = [items[i + 1].parse().unwrap_or(1.), items[i + 2].parse().unwrap_or(1.)];
                    i += 4;
                }
                "-o" if i + 3 < items.len() => {
                    t.offset = [items[i + 1].parse().unwrap_or(0.), items[i + 2].parse().unwrap_or(0.)];
                    i += 4;
                }
                "-bm" if i + 1 < items.len() => i += 2,
                s => {
                    rest.push(s);
                    i += 1;
                }
            }
        }
        let url = rest.join(" ");
        match read(&url) {
            Ok(bytes) => {
                t.image = scene.images.len();
                scene.images.push(Image { bytes, linear: true });
                Some(t)
            }
            Err(e) => {
                scene.dropped.push(format!("texture {url}: {e:#}"));
                None
            }
        }
    };
    for (k, v) in props {
        match k.as_str() {
            "kd" => m.color = rgb(v),
            "ks" => m.specular = rgb(v),
            "ke" => m.emissive = rgb(v),
            "map_kd" if m.map.is_none() => m.map = tex(v, scene),
            "ns" => m.shininess = v.parse().unwrap_or(30.),
            "d" => {
                let n: f32 = v.parse().unwrap_or(1.);
                if n < 1. {
                    m.opacity = n;
                    m.transparent = true;
                }
            }
            "tr" => {
                let n: f32 = v.parse().unwrap_or(0.);
                if n > 0. {
                    m.opacity = 1. - n;
                    m.transparent = true;
                }
            }
            "map_ks" | "map_ke" | "norm" | "map_bump" | "bump" | "map_d" => scene.dropped.push(format!("material {name}: {k} map is not drawn")),
            _ => {}
        }
    }
    m
}

/// Parse an OBJ file with its MTL (`None` when it has none). `read` returns
/// texture bytes by the MTL's relative path.
pub fn parse_obj(text: &str, mtl: Option<&str>, read: &mut dyn FnMut(&str) -> Result<Vec<u8>>) -> Result<Scene> {
    let library = mtl.map(parse_mtl);
    let mut scene = Scene::default();
    let (mut v, mut vn, mut vt) = (Vec::<[f32; 3]>::new(), Vec::<[f32; 3]>::new(), Vec::<[f32; 2]>::new());
    let mut vc: Vec<Option<[f32; 4]>> = Vec::new();
    struct Object {
        name: String,
        shape: Shape,
        /// (material name, smooth, first index).
        materials: Vec<(String, bool, usize)>,
        smooth: bool,
    }
    let mut objects = vec![Object { name: String::new(), shape: Shape::default(), materials: Vec::new(), smooth: true }];
    let index = |s: &str, len: usize| -> Option<usize> {
        let i: i64 = s.parse().ok()?;
        let i = if i >= 0 { i - 1 } else { i + len as i64 };
        (i >= 0 && (i as usize) < len).then_some(i as usize)
    };
    let mut colors = false;
    for raw in text.replace("\r\n", "\n").replace("\\\n", "").lines() {
        let line = raw.trim_start();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let data: Vec<&str> = line.split_whitespace().collect();
        let f = |i: usize| data.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(f32::NAN);
        match data[0] {
            "v" => {
                v.push([f(1), f(2), f(3)]);
                vc.push((data.len() >= 7).then(|| [f(4), f(5), f(6), 1.]));
                colors |= data.len() >= 7;
            }
            "vn" => vn.push([f(1), f(2), f(3)]),
            "vt" => vt.push([f(1), f(2)]),
            "f" => {
                let corners: Vec<Vec<&str>> = data[1..].iter().map(|c| c.split('/').collect()).collect();
                let o = objects.last_mut().unwrap();
                if o.materials.is_empty() {
                    o.materials.push((String::new(), o.smooth, 0));
                }
                for j in 1..corners.len().saturating_sub(1) {
                    let tri = [&corners[0], &corners[j], &corners[j + 1]];
                    let p: Vec<[f32; 3]> = tri.iter().map(|c| index(c[0], v.len()).map_or([0.; 3], |i| v[i])).collect();
                    let face = Vec3::from_array(p[0]).sub_cross(p[1], p[2]);
                    for (k, c) in tri.iter().enumerate() {
                        o.shape.indices.push(o.shape.positions.len() as u32);
                        o.shape.positions.push(p[k]);
                        o.shape.uvs.push(c.get(1).and_then(|s| index(s, vt.len())).map_or([0.; 2], |i| vt[i]));
                        if colors {
                            o.shape.colors.push(index(c[0], v.len()).and_then(|i| vc[i]).unwrap_or([1.; 4]));
                        }
                        o.shape.normals.push(c.get(2).and_then(|s| index(s, vn.len())).map_or(face, |i| vn[i]));
                    }
                }
            }
            "l" | "p" => scene.dropped.push(format!("OBJ {} elements are not drawn", if data[0] == "l" { "line" } else { "point" })),
            "o" | "g" => objects.push(Object { name: line[1..].trim().to_string(), shape: Shape::default(), materials: Vec::new(), smooth: true }),
            "usemtl" => {
                let o = objects.last_mut().unwrap();
                let start = o.shape.indices.len();
                // A material with no faces yet is replaced.
                if o.materials.last().is_some_and(|m| m.2 == start) {
                    o.materials.pop();
                }
                o.materials.push((line[6..].trim().to_string(), o.smooth, start));
            }
            "s" => {
                let o = objects.last_mut().unwrap();
                o.smooth = data.get(1).is_some_and(|s| *s != "0" && *s != "off");
                if let Some(m) = o.materials.last_mut() {
                    m.1 = o.smooth;
                }
            }
            "mtllib" => {}
            _ => {}
        }
    }
    let mut by_key: HashMap<(String, bool, bool), usize> = HashMap::new();
    let container = scene.nodes.len();
    scene.nodes.push(Node::new(""));
    scene.roots.push(container);
    for o in objects {
        if o.shape.positions.is_empty() {
            continue;
        }
        let mut shape = o.shape;
        let mut mats = Vec::new();
        for (k, (name, smooth, start)) in o.materials.iter().enumerate() {
            let end = o.materials.get(k + 1).map_or(shape.indices.len(), |m| m.2);
            let m = match &library {
                // With a library every material is the creator's (smooth
                // groups do not apply).
                Some(lib) => *by_key.entry((name.clone(), true, false)).or_insert_with(|| {
                    let mat = mtl_material(name, lib.get(name), &mut scene, read);
                    scene.materials.push(mat);
                    scene.materials.len() - 1
                }),
                None => *by_key.entry((name.clone(), *smooth, !shape.colors.is_empty())).or_insert_with(|| {
                    let mut mat = Material::new(Kind::Phong);
                    mat.name = name.clone();
                    mat.flat_shading = !smooth;
                    mat.vertex_colors = !shape.colors.is_empty();
                    scene.materials.push(mat);
                    scene.materials.len() - 1
                }),
            };
            mats.push(Some(m));
            shape.groups.push((*start, end - start, k));
        }
        let mut n = Node::new(o.name);
        n.mesh = Some(Mesh { shape, materials: mats });
        scene.nodes.push(n);
        let me = scene.nodes.len() - 1;
        scene.nodes[container].children.push(me);
    }
    Ok(scene)
}

trait SubCross {
    fn sub_cross(self, b: [f32; 3], c: [f32; 3]) -> [f32; 3];
}

impl SubCross for Vec3 {
    /// Unit normal of the triangle (self, b, c).
    fn sub_cross(self, b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
        (Vec3::from_array(b) - self).cross(Vec3::from_array(c) - self).normalize_or_zero().to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_faces_fan_into_triangles_with_mtl_materials() {
        let obj = "mtllib a.mtl\no quad\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl red\nf 1/1 2/2 3/3 4/4\n";
        let mtl = "newmtl red\nKd 1 0 0\nd 0.5\nmap_Kd tex.png\n";
        let mut asked = Vec::new();
        let s = parse_obj(obj, Some(mtl), &mut |p| {
            asked.push(p.to_string());
            Ok(vec![0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'])
        })
        .unwrap();
        assert_eq!(asked, ["tex.png"]);
        let mesh = s.nodes[1].mesh.as_ref().unwrap();
        assert_eq!(mesh.shape.indices.len(), 6);
        assert_eq!(mesh.shape.normals[0], [0., 0., 1.]);
        let m = &s.materials[0];
        assert_eq!((m.kind, m.color, m.opacity, m.transparent), (Kind::Phong, [1., 0., 0.], 0.5, true));
        let e = m.to_engine();
        assert_eq!(e.alpha_mode, crysirror_scene::material::AlphaMode::Blend);
        assert_eq!(e.uv_offset, [0., 0.]);
    }

    #[test]
    fn object_json_meshes_keep_names_matrices_and_group_materials() {
        let json: Value = serde_json::from_str(r#"{
            "geometries": [{"uuid": "g", "type": "BoxGeometry", "width": 100, "height": 100, "depth": 100}],
            "materials": [{"uuid": "m", "type": "MeshBasicMaterial", "color": 16711680, "transparent": true, "alphaTest": 0.5}],
            "object": {"uuid": "r", "type": "Group", "name": "root", "matrix": [1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],
                "children": [{"uuid": "a", "type": "Mesh", "name": "block", "userData": {"name": "block"},
                    "matrix": [1,0,0,0,0,1,0,0,0,0,1,0,5,6,7,1], "geometry": "g", "material": ["m", "m"]}]}
        }"#).unwrap();
        let s = parse_object_json(&json, &mut |_| bail!("no files")).unwrap();
        assert_eq!(s.nodes.len(), 2);
        assert_eq!(s.nodes[1].matrix.w_axis.truncate(), Vec3::new(5., 6., 7.));
        let doc = s.to_document("test").unwrap();
        // Groups 2..5 have no material and are not drawn.
        assert_eq!(doc.meshes[0].1.len(), 2);
        let e = s.materials[0].to_engine();
        assert!(e.unlit && e.blend_alpha_test == 0.5);
        doc.to_glb().unwrap();
    }

    #[test]
    fn linear_textures_are_encoded_for_srgb_sampling() {
        assert_eq!(encode_byte(0), 0);
        assert_eq!(encode_byte(255), 255);
        assert_eq!(encode_byte(128), 188);
        assert_eq!(data_uri("data:text/plain;base64,aGk=").unwrap(), b"hi");
    }
}

#[cfg(test)]
mod vertex_colour_tests {
    use super::*;

    #[test]
    fn obj_vertex_colours_become_the_aux_stream_without_a_library() {
        let obj = "v 0 0 0 1 0 0\nv 1 0 0 0 1 0\nv 0 1 0 0 0 1\nf 1 2 3\n";
        let s = parse_obj(obj, None, &mut |_| bail!("none")).unwrap();
        let m = &s.materials[0];
        assert!(m.vertex_colors);
        assert_eq!(m.to_engine().effect, Some(crysirror_scene::effect::ShaderEffect::VertexColor));
        let doc = s.to_document("t").unwrap();
        assert_eq!(doc.meshes[0].1[0].aux[1], [0., 1., 0., 1.]);
        // An MTL library's materials ignore them (r132 `OBJLoader`).
        let s = parse_obj(&format!("mtllib a.mtl\nusemtl m\n{obj}"), Some("newmtl m\nKd 1 1 1\n"), &mut |_| bail!("none")).unwrap();
        assert!(!s.materials[0].vertex_colors);
    }
}
