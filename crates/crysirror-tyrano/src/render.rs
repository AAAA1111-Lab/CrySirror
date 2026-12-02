// SPDX-License-Identifier: MPL-2.0
//! Drawing the screen: the element tree through the shared HTML layout
//! (`crysirror-html`) with the game's pictures, fonts and running CSS
//! animations; hit testing against the drawn boxes.
use crate::dom::Id;
use crate::vm::Vm;
use crysirror_html::layout::{AnimSample, Env, FontInfo, Layout, Painter};
use serde_json::Value as J;

pub use crysirror_html::style::Styles;

struct GameEnv<'a> {
    vm: &'a Vm,
}

impl Env for GameEnv<'_> {
    fn image_size(&self, src: &str) -> Option<[f32; 2]> {
        if src.starts_with("media:") || src == crate::three::CANVAS_SRC {
            return Some(self.vm.size);
        }
        self.vm.images.size(src)
    }

    fn replaced(&self, src: &str) -> Option<J> {
        // The `three_canvas` of `[3d_init]`: the World at this place.
        (src == crate::three::CANVAS_SRC).then(|| serde_json::json!({"kind": "world_view"}))
    }

    fn asset(&self, src: &str) -> Option<String> {
        if src.starts_with("media:") {
            return self.vm.media_surface(src);
        }
        if src.is_empty() || crate::files::is_http(src) {
            return None;
        }
        self.vm.files.resolve(src)
    }

    fn font(&self, face: &str, size: f32, _bold: bool) -> FontInfo {
        let alias = self.vm.font_alias(face);
        match self.vm.fonts.as_deref() {
            Some(l) => {
                let raster = l.line_height_for_em(&alias, size).unwrap_or(size);
                let m = l.metrics(&alias, raster, 'x').ok();
                FontInfo { alias, raster, ascent: m.map_or(size * 0.88, |m| m.ascent), descent: m.map_or(size * 0.12, |m| m.descent.abs()) }
            }
            None => FontInfo { alias, raster: size, ascent: size * 0.88, descent: size * 0.12 },
        }
    }

    fn advance(&self, f: &FontInfo, c: char) -> f32 {
        match self.vm.fonts.as_deref() {
            Some(l) => l.metrics(&f.alias, f.raster, c).map_or(f.raster * 0.5, |m| m.advance),
            None => f.raster * if c.is_ascii() { 0.5 } else { 1. },
        }
    }

    fn animation(&self, node: Id, size: [f32; 2], opacity: f32) -> Option<AnimSample> {
        let vm = self.vm;
        let mut any = false;
        let mut out = AnimSample { scale: [1., 1.], ..AnimSample::default() };
        for a in vm.anim.css_on(node) {
            any = true;
            let elapsed = vm.now.saturating_sub(a.start + a.delay);
            let iters = a.iterations.unwrap_or(f32::INFINITY);
            let mut p = if vm.now < a.start + a.delay { 0. } else { elapsed as f32 / a.duration.max(1) as f32 };
            if p >= iters {
                p = if a.forwards { 1. } else { 0. };
            } else {
                let k = p.floor();
                p -= k;
                if a.alternate && (k as i64) % 2 == 1 {
                    p = 1. - p;
                }
            }
            let s = crate::css::sample(&a.frames, p, size, opacity, a.timing);
            if let Some(o) = s.opacity {
                out.opacity = Some(o);
            }
            if let Some(t) = s.translate {
                out.translate = [out.translate[0] + t.0, out.translate[1] + t.1];
            }
            if let Some(sc) = s.scale {
                out.scale = [out.scale[0] * sc.0, out.scale[1] * sc.1];
            }
            if let Some(r) = s.rotate {
                out.rotate += r;
            }
            if s.visible.is_some() {
                out.visible = s.visible;
            }
        }
        any.then_some(out)
    }
}

impl Vm {
    /// The engine font alias for a CSS font-family list.
    pub fn font_alias(&self, face: &str) -> String {
        if let Some(a) = self.font_cache.borrow().get(face) {
            return a.clone();
        }
        let mut out = "default".to_string();
        if let Some(lib) = &self.fonts {
            for f in face.split(',') {
                let f = f.trim().trim_matches(['"', '\'']);
                if f.is_empty() {
                    continue;
                }
                if let Some(a) = self.font_faces.get(f) {
                    out = a.clone();
                    break;
                }
                if let Ok(Some(a)) = lib.resolve_alias(f) {
                    out = a;
                    break;
                }
            }
        }
        self.font_cache.borrow_mut().insert(face.to_string(), out.clone());
        out
    }

    fn quake_matrix(&self) -> crysirror_html::layout::M {
        let q = self.anim.quake.as_ref().map_or([0., 0.], |q| q.offset);
        [1., 0., 0., 1., q[0], q[1]]
    }

    /// Build this frame's layers (and remember the hit boxes).
    pub fn draw(&self) -> Vec<J> {
        let styles = self.styles.borrow();
        let env = GameEnv { vm: self };
        // `::before`/`::after` boxes are laid out on a copy; they take no clicks.
        let generated = crysirror_html::style::Cascade { dom: &self.dom, styles: &styles, hovered: self.ui.hovered }.with_generated();
        let layout = Layout::new(generated.as_ref().unwrap_or(&self.dom), &styles, self.ui.hovered, &env, self.size);
        let (ops, mut hits, unsupported) = Painter::new(layout, self.quake_matrix()).paint_reporting();
        let slots = self.dom.slots();
        hits.retain(|h| h.node < slots);
        *self.hits.borrow_mut() = hits;
        let mut seen = self.css_reported.borrow_mut();
        for u in unsupported {
            if seen.insert(u.clone()) {
                eprintln!("tyrano: ERROR the renderer cannot express {u} (drawn without it)");
            }
        }
        ops
    }

    /// The laid-out border box size of an element (`$(el).css("height")`).
    pub fn measure(&self, id: Id) -> [f32; 2] {
        let styles = self.styles.borrow();
        let env = GameEnv { vm: self };
        let mut layout = Layout::new(&self.dom, &styles, None, &env, self.size);
        layout.run();
        layout.boxes.get(&id).map_or([0., 0.], |b| [b.rect[2], b.rect[3]])
    }

    /// Topmost displayed element under the point, resolved to the
    /// element with a click handler (or the click layer) it belongs to.
    pub fn hit_test(&self, x: f32, y: f32) -> Option<Id> {
        let hits = self.hits.borrow();
        let top = crysirror_html::layout::hit(&hits, x, y)?;
        let mut cur = Some(top);
        while let Some(c) = cur {
            if !self.dom.alive(c) {
                return None;
            }
            let n = self.dom.node(c);
            // Text boxes take clicks (focus) without a handler.
            if n.action.is_some() || c == self.stage.event || crysirror_html::style::tag_of(n) == "input" {
                return Some(c);
            }
            cur = n.parent;
        }
        None
    }

    /// Append an HTML fragment; scripts it carries run as page scripts.
    pub fn append_html(&mut self, parent: Id, html: &str) {
        let extras = crysirror_html::parse::append(&mut self.dom, parent, html);
        for s in extras.scripts {
            if let Err(e) = self.eval_global(&s, "fragment") {
                self.error(format!("script in HTML: {e}"));
            }
        }
        if !extras.styles.is_empty() {
            let mut sheet = std::mem::take(&mut self.anim.sheet);
            for s in extras.styles {
                sheet.merge(crate::css::Sheet::parse(&s));
            }
            self.anim.sheet = sheet;
            self.rebuild_styles();
        }
    }
}
