// SPDX-License-Identifier: MPL-2.0
//! Speech bubbles (5.00+): `[fuki_start]`, `[fuki_stop]`, `[fuki_chara]`
//! (`kag.tag.js` `adjustFukiSize`/`setFukiStyle`, `kag.js` `updateFuki`).
//!
//! While active the message window (`.message_outer.fuki_box`) is sized to
//! its text (inner `max-width`, or `fix_width`) plus the inner padding,
//! `[position]`'s right/bottom margins and a 20 px icon allowance, and
//! placed at the speaker's `[fuki_chara]` `left`/`top` (scaled from the
//! character image's natural size), on the side its tail (`sippo`) points
//! from, kept 10 px inside the game. The tail is the page's
//! `.fuki_box:after`/`:before` border triangles, written into the
//! `#tmp_style` sheet as upstream does. Without a speaker on the fore
//! layers (or `enable` false) the `others` settings apply, with no tail.
//! A click hides the bubble until the next text.
use crate::dom::{Id, parse_float, parse_int};
use crate::vm::{Pm, Vm, g};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Fuki {
    pub active: bool,
    pub marginr: f32,
    pub marginb: f32,
    pub others: Pm,
    /// The window's styles when `[fuki_start]` ran (restored by `[fuki_stop]`).
    pub def_outer: Option<crate::dom::Style>,
    pub def_inner: Option<crate::dom::Style>,
}

fn int(v: &str) -> f32 {
    parse_int(v).unwrap_or(0) as f32
}

impl Vm {
    pub fn exec_fuki(&mut self, name: &str, pm: Pm) -> bool {
        match name {
            "fuki_start" => {
                self.fuki.active = true;
                let layer = g(&pm, "layer").to_string();
                let l = self.layer(&layer, g(&pm, "page"));
                if let Some(l) = l {
                    if let Some(o) = self.dom.find_first(l, "message_outer") {
                        self.fuki.def_outer = Some(self.dom.node(o).style.clone());
                        self.dom.add_class(o, "fuki_box");
                    }
                    if let Some(i) = self.dom.find_first(l, "message_inner") {
                        self.fuki.def_inner = Some(self.dom.node(i).style.clone());
                        self.dom.style(i).width = None;
                        self.dom.style(i).height = None;
                        self.dom.set_css(i, "box-sizing", "content-box");
                    }
                }
                self.next();
            }
            "fuki_stop" => {
                self.fuki.active = false;
                if let Some(o) = self.message_outer(None) {
                    self.dom.node_mut(o).classes.retain(|c| c != "fuki_box");
                    if let Some(s) = self.fuki.def_outer.take() {
                        self.dom.node_mut(o).style = s;
                    }
                }
                if let Some(i) = self.message_inner(None) {
                    if let Some(s) = self.fuki.def_inner.take() {
                        self.dom.node_mut(i).style = s;
                    }
                    self.dom.set_css(i, "max-width", "");
                    self.dom.set_css(i, "box-sizing", "border-box");
                }
                self.set_tmp_style("");
                for a in self.dom.select("chara_name_area") {
                    self.dom.style(a).display = true;
                }
                self.next();
            }
            "fuki_chara" => {
                let mut p = pm.clone();
                // Appearance keys are not inherited when empty.
                for k in ["color", "opacity", "border_size", "border_color", "radius", "font_size", "font_color"] {
                    if g(&p, k).is_empty() {
                        p.remove(k);
                    }
                }
                p.retain(|k, _| !k.starts_with('_'));
                let name = g(&pm, "name").to_string();
                if name == "others" {
                    self.fuki.others.extend(p);
                } else {
                    match self.charas.defs.get_mut(&name) {
                        Some(c) => c.fuki.extend(p),
                        None => {
                            self.error(format!("[fuki_chara]: character {name} is not defined"));
                            return true;
                        }
                    }
                }
                self.next();
            }
            _ => return false,
        }
        true
    }

    /// `adjustFukiSize`, after the text was added (hidden) to the window.
    pub fn adjust_fuki(&mut self, speaker: &str) {
        self.show_message_layers();
        for a in self.dom.select("chara_name_area") {
            self.dom.style(a).display = false;
        }
        let (Some(inner), Some(outer)) = (self.message_inner(None), self.message_outer(None)) else { return };
        let name = self.charas.jnames.get(speaker).cloned().unwrap_or_else(|| speaker.to_string());
        let chara = (!name.is_empty())
            .then(|| self.stage.fore.values().flat_map(|l| self.dom.find_class(*l, &name)).next())
            .flatten()
            .filter(|_| self.charas.defs.get(&name).is_some_and(|c| g(&c.fuki, "enable") == "true"));
        match chara {
            Some(obj) => self.chara_fuki(inner, outer, &name, obj),
            None => self.others_fuki(inner, outer),
        }
    }

    /// The window's size from the text: returns the outer width/height.
    fn fit_fuki(&mut self, inner: Id, outer: Id, fix_width: Option<f32>, max_width: f32) -> [f32; 2] {
        self.dom.style(inner).height = None;
        self.dom.set_css(inner, "max-height", "");
        match fix_width {
            Some(w) => {
                self.dom.set_css(inner, "max-width", "");
                self.dom.style(inner).width = Some(w);
            }
            None => {
                self.dom.style(inner).width = None;
                self.dom.set_css(inner, "max-width", &format!("{max_width}px"));
            }
        }
        let st = self.dom.node(inner).style.clone();
        let [w, h] = self.measure(inner);
        // `css("width")` is the content box: strip the padding again.
        let pad = |i: usize| st.padding[i];
        let (cw, ch) = (w - pad(1) - pad(3), h - pad(0) - pad(2));
        const ICON: f32 = 20.;
        let width = cw.floor() + pad(3).floor() + self.fuki.marginr + ICON;
        let height = ch.floor() + pad(0).floor() + self.fuki.marginb + ICON;
        self.dom.style(outer).width = Some(width);
        self.dom.style(outer).height = Some(height);
        if fix_width.is_none() {
            self.dom.style(inner).width = Some(width);
            self.dom.style(inner).height = Some(height);
        }
        [width, height]
    }

    fn chara_fuki(&mut self, inner: Id, outer: Id, name: &str, obj: Id) {
        let f = self.charas.defs[name].fuki.clone();
        let fix = parse_float(g(&f, "fix_width")).map(|v| v as f32);
        let [width, height] = self.fit_fuki(inner, outer, fix, int(g(&f, "max_width")));
        let chara_left = self.dom.node(obj).style.left.unwrap_or(0.);
        let chara_top = self.dom.node(obj).style.top.unwrap_or(0.);
        let img = self.dom.descendants(obj).into_iter().find(|n| matches!(self.dom.node(*n).kind, crate::dom::Kind::Img(_)));
        let shown = img.map_or([0., 0.], |i| self.natural_size(i));
        let origin = self.charas.defs[name].origin.unwrap_or(shown);
        let per = [if origin[0] > 0. { shown[0] / origin[0] } else { 1. }, if origin[1] > 0. { shown[1] / origin[1] } else { 1. }];
        let mut left = chara_left + int(g(&f, "left")) * per[0];
        let mut top = chara_top + int(g(&f, "top")) * per[1];
        let (sw, sh) = (int(g(&f, "sippo_width")), int(g(&f, "sippo_height")));
        let (ow, oh) = (width + sw, height + sh);
        match g(&f, "sippo") {
            "bottom" => top -= oh,
            "right" => left -= ow,
            _ => {}
        }
        const PAD: f32 = 10.;
        let (scw, sch) = (self.size[0] - PAD, self.size[1] - PAD);
        let mut tail_offset = 0.;
        if left + ow >= scw {
            let over = left + ow - scw;
            left -= over;
            tail_offset = over;
        }
        if left <= PAD {
            tail_offset = -(PAD - left);
            left = PAD;
        }
        if top + oh >= sch {
            top -= top + oh - sch;
        }
        if top <= PAD {
            top = PAD;
        }
        self.place_fuki(inner, outer, left.trunc(), top.trunc());
        self.fuki_style(outer, inner, &f);
        self.update_fuki_tail(outer, &f, tail_offset);
    }

    fn others_fuki(&mut self, inner: Id, outer: Id) {
        let o = self.fuki.others.clone();
        let def = self.fuki.def_outer.clone().unwrap_or_default();
        let max = if g(&o, "max_width").is_empty() { def.width.unwrap_or(self.size[0]) } else { int(g(&o, "max_width")) };
        let left = if g(&o, "left").is_empty() { def.left.unwrap_or(0.) } else { int(g(&o, "left")) };
        let top = if g(&o, "top").is_empty() { def.top.unwrap_or(0.) } else { int(g(&o, "top")) };
        let fix = parse_float(g(&o, "fix_width")).map(|v| v as f32);
        self.fit_fuki(inner, outer, fix, max);
        self.place_fuki(inner, outer, left, top);
        self.fuki_style(outer, inner, &o);
        self.set_tmp_style("");
    }

    fn place_fuki(&mut self, inner: Id, outer: Id, left: f32, top: f32) {
        self.dom.style(outer).left = Some(left);
        self.dom.style(outer).top = Some(top);
        self.dom.style(inner).left = Some(left + 10.);
        self.dom.style(inner).top = Some(top + 10.);
    }

    /// `setFukiStyle`.
    fn fuki_style(&mut self, outer: Id, inner: Id, f: &Pm) {
        if f.contains_key("color") {
            self.dom.set_css(outer, "background-color", &crate::text::css_color(g(f, "color")));
        }
        if f.contains_key("opacity") {
            let o = parse_float(g(f, "opacity")).unwrap_or(255.) / 255.;
            self.dom.set_css(outer, "opacity", &o.to_string());
        }
        if f.contains_key("border_size") {
            self.dom.set_css(outer, "border-width", &format!("{}px", int(g(f, "border_size"))));
            self.dom.set_css(outer, "border-style", "solid");
        }
        if f.contains_key("border_color") {
            self.dom.set_css(outer, "border-color", &crate::text::css_color(g(f, "border_color")));
        }
        if f.contains_key("radius") {
            self.dom.set_css(outer, "border-radius", &format!("{}px", int(g(f, "radius"))));
        }
        let span = self.dom.find_first(inner, "current_span");
        if let Some(s) = span {
            if f.contains_key("font_color") {
                self.dom.set_css(s, "color", &crate::text::css_color(g(f, "font_color")));
            }
            if f.contains_key("font_size") {
                self.dom.set_css(s, "font-size", &format!("{}px", int(g(f, "font_size"))));
            }
        }
    }

    /// `updateFuki`: the tail as `.fuki_box:after`/`:before` border triangles.
    fn update_fuki_tail(&mut self, outer: Id, f: &Pm, offset: f32) {
        let st = self.dom.node(outer).style.clone();
        let border = st.border.map(|b| b.0).or_else(|| st.extra.get("border-width").and_then(|v| crate::dom::parse_px(v, 16.))).unwrap_or(0.);
        let bcol = st.extra.get("border-color").and_then(|v| crate::dom::parse_color(v)).or(st.border.map(|b| b.1)).unwrap_or([0, 0, 0, 255]);
        let bg = st.bg_color.unwrap_or([0, 0, 0, 0]);
        let rgba = |c: [u8; 4], a: Option<f32>| format!("rgba({}, {}, {}, {})", c[0], c[1], c[2], a.unwrap_or(c[3] as f32 / 255.));
        let (sw, sh) = (int(g(f, "sippo_width")), int(g(f, "sippo_height")));
        let sippo = g(f, "sippo");
        let vertical = sippo == "top" || sippo == "bottom";
        let at = offset + if vertical { int(g(f, "sippo_left")) } else { int(g(f, "sippo_top")) };
        let (place, key) = match sippo {
            "top" => ("bottom:100%;", "bottom"),
            "bottom" => ("top:100%;", "top"),
            "left" => ("right:100%;", "right"),
            "right" => ("left:100%;", "left"),
            _ => ("", ""),
        };
        if key.is_empty() {
            self.set_tmp_style("");
            return;
        }
        let pos = if vertical { format!("left:{at}px;") } else { format!("top:{at}px;") };
        let base = format!(".fuki_box:after,.fuki_box:before{{border: solid transparent;content:'';height:0;width:0;pointer-events:none;position:absolute;{pos}{place}}}");
        let clear = rgba(bcol, Some(0.));
        let css = if vertical {
            format!(
                ".fuki_box:after{{border-color:{clear};border-top-width:{sh}px;border-bottom-width:{sh}px;border-left-width:{sw}px;border-right-width:{sw}px;margin-left:{}px;border-{key}-color:{};}}\
                 .fuki_box:before{{border-color:{clear};border-top-width:{}px;border-bottom-width:{}px;border-left-width:{}px;border-right-width:{}px;margin-left:{}px;margin-{key}:{border}px;border-{key}-color:{};}}",
                -sw,
                rgba(bg, None),
                sh + border,
                sh + border,
                sw + border,
                sw + border,
                -(sw + border),
                rgba(bcol, None)
            )
        } else {
            format!(
                ".fuki_box:after{{border-color:{clear};border-top-width:{sw}px;border-bottom-width:{sw}px;border-left-width:{}px;border-right-width:{}px;margin-top:{}px;border-{key}-color:{};}}\
                 .fuki_box:before{{border-color:{clear};border-top-width:{}px;border-bottom-width:{}px;border-left-width:{}px;border-right-width:{}px;margin-top:{}px;margin-{key}:{border}px;border-{key}-color:{};}}",
                sh - 2.,
                sh - 2.,
                -(sw + 2.),
                rgba(bg, None),
                sw + border,
                sw + border,
                sh + border - 2.,
                sh + border - 2.,
                -(sw + border + 2.),
                rgba(bcol, None)
            )
        };
        self.set_tmp_style(&format!("{base}\n{css}"));
    }
}
