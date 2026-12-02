// SPDX-License-Identifier: MPL-2.0
//! The parts of the game's style sheets the engine's effects depend on.
//!
//! TyranoScript animates with CSS: `$.trans` adds `animated <name>` and
//! lets `tyrano/css/animate.css` (shipped with each game) run the
//! `@keyframes <name>`. This reads `@keyframes` blocks (offsets, the
//! `opacity`, `transform` and `visibility` declarations and per-frame
//! `animation-timing-function`) and plain rules' declarations by selector,
//! so effects follow the game's own copy of the sheets.
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Len {
    Px(f32),
    /// Percent of the element's own size (translate) .
    Pct(f32),
}

impl Len {
    pub fn px(&self, size: f32) -> f32 {
        match self {
            Len::Px(v) => *v,
            Len::Pct(p) => p * size / 100.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct FrameTransform {
    pub translate: Option<(Len, Len)>,
    pub scale: Option<(f32, f32)>,
    pub rotate: Option<f32>,
    /// `perspective(...) rotate3d/rotateX/Y` collapse to a scale on the
    /// other axis (a 2D projection of the flip).
    pub rotate_x: Option<f32>,
    pub rotate_y: Option<f32>,
    pub skew: Option<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Frame {
    pub offset: f32,
    pub opacity: Option<f32>,
    pub transform: Option<FrameTransform>,
    pub visible: Option<bool>,
    pub timing: Option<Timing>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Timing {
    Linear,
    Bezier(f32, f32, f32, f32),
    Steps(u32, bool),
    /// A Penner curve ([`PENNER`]) as jQuery Easing implements it.
    Penner(&'static str),
    /// An anime.js curve ([`anime_easing`]).
    Anime(AnimeEasing),
}

/// The anime.js 3.2.1 curve families (`easeIn`/`Out`/`InOut`/`OutIn` ×
/// family, `steps(n)`, `spring(mass, stiffness, damping, velocity)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnimeEasing {
    /// (family, direction 0 in / 1 out / 2 in-out / 3 out-in, elastic
    /// amplitude and period).
    Curve(AnimeFamily, u8, f64, f64),
    Steps(f64),
    /// (mass, stiffness, damping, velocity, duration ms).
    Spring([f64; 4], f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimeFamily {
    Sine,
    Circ,
    Back,
    Bounce,
    Elastic,
    /// `t^n` (Quad 2 … Quint 5, Expo 6).
    Power(u8),
}

/// The arguments in an easing's parentheses (`parseFloat` each).
fn anime_args(s: &str) -> Vec<f64> {
    let Some(open) = s.find('(') else { return Vec::new() };
    let inner = s[open + 1..].split(')').next().unwrap_or("");
    inner.split(',').map(|a| crate::dom::parse_float(a.trim()).unwrap_or(f64::NAN)).collect()
}

/// An anime.js easing by its name; `None` where anime.js has no such
/// easing (it throws). `cubicBezier(…)` is a CSS Bézier; `linear` linear.
pub fn anime_easing(name: &str) -> Option<Timing> {
    let name = name.trim();
    let head = name.split('(').next().unwrap_or("");
    let args = anime_args(name);
    let arg = |i: usize, d: f64| args.get(i).copied().filter(|v| !v.is_nan()).unwrap_or(d);
    let clamp = |v: f64, lo: f64, hi: f64| v.max(lo).min(hi);
    Some(match head {
        "linear" => Timing::Linear,
        "cubicBezier" => Timing::Bezier(arg(0, 0.) as f32, arg(1, 0.) as f32, arg(2, 0.) as f32, arg(3, 0.) as f32),
        "steps" => Timing::Anime(AnimeEasing::Steps(arg(0, 10.))),
        "spring" => {
            let p = [clamp(arg(0, 1.), 0.1, 100.), clamp(arg(1, 100.), 0.1, 100.), clamp(arg(2, 10.), 0.1, 100.), clamp(arg(3, 0.), 0.1, 100.)];
            Timing::Anime(AnimeEasing::Spring(p, spring_duration(p)))
        }
        _ => {
            let (dir, family) = if let Some(f) = head.strip_prefix("easeInOut") {
                (2, f)
            } else if let Some(f) = head.strip_prefix("easeOutIn") {
                (3, f)
            } else if let Some(f) = head.strip_prefix("easeIn") {
                (0, f)
            } else if let Some(f) = head.strip_prefix("easeOut") {
                (1, f)
            } else {
                return None;
            };
            let family = match family {
                "Sine" => AnimeFamily::Sine,
                "Circ" => AnimeFamily::Circ,
                "Back" => AnimeFamily::Back,
                "Bounce" => AnimeFamily::Bounce,
                "Elastic" => AnimeFamily::Elastic,
                "Quad" => AnimeFamily::Power(2),
                "Cubic" => AnimeFamily::Power(3),
                "Quart" => AnimeFamily::Power(4),
                "Quint" => AnimeFamily::Power(5),
                "Expo" => AnimeFamily::Power(6),
                _ => return None,
            };
            Timing::Anime(AnimeEasing::Curve(family, dir, clamp(arg(0, 1.), 1., 10.), clamp(arg(1, 0.5), 0.1, 2.)))
        }
    })
}

/// The spring's position at `t` seconds (anime's `g`).
fn spring_at(p: [f64; 4], t: f64) -> f64 {
    let [m, k, c, v] = p;
    let w0 = (k / m).sqrt();
    let zeta = c / (2. * (k * m).sqrt());
    let wd = if zeta < 1. { w0 * (1. - zeta * zeta).sqrt() } else { 0. };
    let b = if zeta < 1. { (zeta * w0 - v) / wd } else { -v + w0 };
    let x = if zeta < 1. { (-t * zeta * w0).exp() * (wd * t).cos() + b * (-t * zeta * w0).exp() * (wd * t).sin() } else { (1. + b * t) * (-t * w0).exp() };
    1. - x
}

/// anime's settle duration of a spring (ms): sixths of a second until the
/// curve reads exactly 1 sixteen times running.
fn spring_duration(p: [f64; 4]) -> f64 {
    let (mut t, mut n) = (0f64, 0);
    for _ in 0..100_000 {
        t += 1. / 6.;
        if spring_at(p, t) == 1. {
            n += 1;
            if n >= 16 {
                break;
            }
        } else {
            n = 0;
        }
    }
    t * (1. / 6.) * 1e3
}

impl AnimeEasing {
    pub fn at(&self, p: f64) -> f64 {
        match *self {
            AnimeEasing::Steps(n) => (p.clamp(1e-6, 1.) * n).ceil() * (1. / n),
            AnimeEasing::Spring(params, duration) => {
                if p == 0. || p == 1. {
                    p
                } else {
                    spring_at(params, duration * p / 1e3)
                }
            }
            AnimeEasing::Curve(family, dir, amp, period) => {
                let e = |t: f64| -> f64 {
                    match family {
                        AnimeFamily::Sine => 1. - (t * std::f64::consts::PI / 2.).cos(),
                        AnimeFamily::Circ => 1. - (1. - t * t).sqrt(),
                        AnimeFamily::Back => t * t * (3. * t - 2.),
                        AnimeFamily::Bounce => {
                            let mut k = 4i32;
                            let mut b;
                            loop {
                                k -= 1;
                                b = 2f64.powi(k);
                                if t >= (b - 1.) / 11. || k <= -64 {
                                    break;
                                }
                            }
                            1. / 4f64.powi(3 - k) - 7.5625 * ((3. * b - 2.) / 22. - t).powi(2)
                        }
                        AnimeFamily::Elastic => {
                            if t == 0. || t == 1. {
                                t
                            } else {
                                let tau = 2. * std::f64::consts::PI;
                                -amp * 2f64.powf(10. * (t - 1.)) * ((t - 1. - period / tau * (1. / amp).asin()) * tau / period).sin()
                            }
                        }
                        AnimeFamily::Power(n) => t.powi(n as i32),
                    }
                };
                match dir {
                    0 => e(p),
                    1 => 1. - e(1. - p),
                    2 => if p < 0.5 { e(2. * p) / 2. } else { 1. - e(-2. * p + 2.) / 2. },
                    _ => if p < 0.5 { (1. - e(1. - 2. * p)) / 2. } else { (e(2. * p - 1.) + 1.) / 2. },
                }
            }
        }
    }

    /// The tween duration anime.js uses (springs replace it).
    pub fn duration(&self, requested: f64) -> f64 {
        match self {
            AnimeEasing::Spring(_, d) => *d,
            _ => requested,
        }
    }
}

impl Timing {
    pub const EASE: Timing = Timing::Bezier(0.25, 0.1, 0.25, 1.);

    pub fn parse(s: &str) -> Option<Timing> {
        let s = s.trim();
        Some(match s {
            "linear" => Timing::Linear,
            "ease" => Timing::EASE,
            "ease-in" => Timing::Bezier(0.42, 0., 1., 1.),
            "ease-out" => Timing::Bezier(0., 0., 0.58, 1.),
            "ease-in-out" => Timing::Bezier(0.42, 0., 0.58, 1.),
            "step-start" => Timing::Steps(1, true),
            "step-end" => Timing::Steps(1, false),
            _ => {
                let (name, args) = s.split_once('(')?;
                let args: Vec<&str> = args.trim_end_matches(')').split(',').map(str::trim).collect();
                match name.trim() {
                    "cubic-bezier" if args.len() == 4 => {
                        let v: Vec<f32> = args.iter().filter_map(|a| a.parse().ok()).collect();
                        if v.len() != 4 {
                            return None;
                        }
                        Timing::Bezier(v[0], v[1], v[2], v[3])
                    }
                    "steps" => Timing::Steps(args.first()?.parse().ok()?, args.get(1).is_some_and(|a| a.starts_with("start") || *a == "jump-start")),
                    _ => return None,
                }
            }
        })
    }

    /// Progress at `t` in 0..=1.
    pub fn at(&self, t: f32) -> f32 {
        let t = t.clamp(0., 1.);
        match *self {
            Timing::Linear => t,
            Timing::Steps(n, start) => {
                let n = n.max(1) as f32;
                let k = if start { (t * n).ceil() } else { (t * n).floor() };
                (k / n).min(1.)
            }
            Timing::Bezier(x1, y1, x2, y2) => bezier(x1, y1, x2, y2, t),
            Timing::Penner(n) => penner(n, t).unwrap_or(t),
            Timing::Anime(a) => a.at(t as f64) as f32,
        }
    }
}

/// The Penner easing curves by their jQuery Easing names.
pub const PENNER: &[&str] = &[
    "easeInQuad", "easeOutQuad", "easeInOutQuad", "easeInCubic", "easeOutCubic", "easeInOutCubic", "easeInQuart", "easeOutQuart", "easeInOutQuart", "easeInQuint", "easeOutQuint", "easeInOutQuint", "easeInSine", "easeOutSine", "easeInOutSine", "easeInExpo", "easeOutExpo", "easeInOutExpo", "easeInCirc", "easeOutCirc", "easeInOutCirc", "easeInElastic", "easeOutElastic", "easeInOutElastic", "easeInBack", "easeOutBack", "easeInOutBack", "easeInBounce", "easeOutBounce", "easeInOutBounce",
];

/// Robert Penner's easing equation `name` at progress `p` (0..=1).
pub fn penner(name: &str, p: f32) -> Option<f32> {
    let p = p.clamp(0., 1.);
    use std::f32::consts::PI;
    let out_bounce = |x: f32| {
        let (n1, d1) = (7.5625, 2.75);
        if x < 1. / d1 {
            n1 * x * x
        } else if x < 2. / d1 {
            let x = x - 1.5 / d1;
            n1 * x * x + 0.75
        } else if x < 2.5 / d1 {
            let x = x - 2.25 / d1;
            n1 * x * x + 0.9375
        } else {
            let x = x - 2.625 / d1;
            n1 * x * x + 0.984375
        }
    };
    let (c1, c3) = (1.70158f32, 2.70158f32);
    let c2 = c1 * 1.525;
    let c4 = (2. * PI) / 3.;
    let c5 = (2. * PI) / 4.5;
    Some(match name {
        "easeInQuad" => p * p,
        "easeOutQuad" => 1. - (1. - p) * (1. - p),
        "easeInOutQuad" => if p < 0.5 { 2. * p * p } else { 1. - (-2. * p + 2.).powi(2) / 2. },
        "easeInCubic" => p.powi(3),
        "easeOutCubic" => 1. - (1. - p).powi(3),
        "easeInOutCubic" => if p < 0.5 { 4. * p.powi(3) } else { 1. - (-2. * p + 2.).powi(3) / 2. },
        "easeInQuart" => p.powi(4),
        "easeOutQuart" => 1. - (1. - p).powi(4),
        "easeInOutQuart" => if p < 0.5 { 8. * p.powi(4) } else { 1. - (-2. * p + 2.).powi(4) / 2. },
        "easeInQuint" => p.powi(5),
        "easeOutQuint" => 1. - (1. - p).powi(5),
        "easeInOutQuint" => if p < 0.5 { 16. * p.powi(5) } else { 1. - (-2. * p + 2.).powi(5) / 2. },
        "easeInSine" => 1. - (p * PI / 2.).cos(),
        "easeOutSine" => (p * PI / 2.).sin(),
        "easeInOutSine" => -((PI * p).cos() - 1.) / 2.,
        "easeInExpo" => if p == 0. { 0. } else { 2f32.powf(10. * p - 10.) },
        "easeOutExpo" => if p == 1. { 1. } else { 1. - 2f32.powf(-10. * p) },
        "easeInOutExpo" => {
            if p == 0. || p == 1. {
                p
            } else if p < 0.5 {
                2f32.powf(20. * p - 10.) / 2.
            } else {
                (2. - 2f32.powf(-20. * p + 10.)) / 2.
            }
        }
        "easeInCirc" => 1. - (1. - p * p).sqrt(),
        "easeOutCirc" => (1. - (p - 1.).powi(2)).sqrt(),
        "easeInOutCirc" => if p < 0.5 { (1. - (1. - (2. * p).powi(2)).sqrt()) / 2. } else { ((1. - (-2. * p + 2.).powi(2)).sqrt() + 1.) / 2. },
        "easeInBack" => c3 * p.powi(3) - c1 * p * p,
        "easeOutBack" => 1. + c3 * (p - 1.).powi(3) + c1 * (p - 1.).powi(2),
        "easeInOutBack" => {
            if p < 0.5 {
                ((2. * p).powi(2) * ((c2 + 1.) * 2. * p - c2)) / 2.
            } else {
                ((2. * p - 2.).powi(2) * ((c2 + 1.) * (p * 2. - 2.) + c2) + 2.) / 2.
            }
        }
        "easeInElastic" => if p == 0. || p == 1. { p } else { -(2f32.powf(10. * p - 10.)) * ((p * 10. - 10.75) * c4).sin() },
        "easeOutElastic" => if p == 0. || p == 1. { p } else { 2f32.powf(-10. * p) * ((p * 10. - 0.75) * c4).sin() + 1. },
        "easeInOutElastic" => {
            if p == 0. || p == 1. {
                p
            } else if p < 0.5 {
                -(2f32.powf(20. * p - 10.) * ((20. * p - 11.125) * c5).sin()) / 2.
            } else {
                (2f32.powf(-20. * p + 10.) * ((20. * p - 11.125) * c5).sin()) / 2. + 1.
            }
        }
        "easeInBounce" => 1. - out_bounce(1. - p),
        "easeOutBounce" => out_bounce(p),
        "easeInOutBounce" => if p < 0.5 { (1. - out_bounce(1. - 2. * p)) / 2. } else { (1. + out_bounce(2. * p - 1.)) / 2. },
        _ => return None,
    })
}

/// CSS cubic-bezier: solve x(u) = t, return y(u).
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let c = |a: f32, b: f32, u: f32| 3. * a * u * (1. - u) * (1. - u) + 3. * b * u * u * (1. - u) + u * u * u;
    let (mut lo, mut hi) = (0f32, 1f32);
    let mut u = t;
    for _ in 0..40 {
        let x = c(x1, x2, u);
        if (x - t).abs() < 1e-5 {
            break;
        }
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
        u = (lo + hi) / 2.;
    }
    c(y1, y2, u)
}

/// An `@font-face`: the family and its source URLs (document-relative).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontFace {
    pub family: String,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    pub keyframes: BTreeMap<String, Arc<Vec<Frame>>>,
    pub font_faces: Vec<FontFace>,
    /// Selector → declarations, in sheet order (later rules last).
    pub rules: Vec<(String, Vec<(String, String)>)>,
}

fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find("/*") {
        out.push_str(&rest[..p]);
        match rest[p + 2..].find("*/") {
            Some(e) => rest = &rest[p + 2 + e + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The body of the block opening at `open` (`{` index) and the index after it.
fn block(s: &str, open: usize) -> (&str, usize) {
    let mut depth = 0;
    for (i, c) in s[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return (&s[open + 1..open + i], open + i + 1);
                }
            }
            _ => {}
        }
    }
    (&s[open + 1..], s.len())
}

pub fn declarations(body: &str) -> Vec<(String, String)> {
    body.split(';')
        .filter_map(|d| {
            let (k, v) = d.split_once(':')?;
            let v = v.trim().trim_end_matches("!important").trim();
            Some((k.trim().to_ascii_lowercase(), v.to_string()))
        })
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

fn parse_len(s: &str) -> Len {
    let s = s.trim();
    if let Some(p) = s.strip_suffix('%') {
        Len::Pct(p.trim().parse().unwrap_or(0.))
    } else {
        Len::Px(s.trim_end_matches("px").trim().parse().unwrap_or(0.))
    }
}

fn angle(s: &str) -> f32 {
    let s = s.trim();
    if let Some(v) = s.strip_suffix("deg") {
        v.trim().parse().unwrap_or(0.)
    } else if let Some(v) = s.strip_suffix("rad") {
        v.trim().parse::<f32>().unwrap_or(0.).to_degrees()
    } else if let Some(v) = s.strip_suffix("turn") {
        v.trim().parse::<f32>().unwrap_or(0.) * 360.
    } else {
        s.parse().unwrap_or(0.)
    }
}

pub fn parse_frame_transform(v: &str) -> FrameTransform {
    let mut t = FrameTransform::default();
    if v.trim() == "none" {
        t.translate = Some((Len::Px(0.), Len::Px(0.)));
        t.scale = Some((1., 1.));
        t.rotate = Some(0.);
        return t;
    }
    let mut rest = v;
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim().to_string();
        let Some(close) = rest[open..].find(')') else { break };
        let args: Vec<&str> = rest[open + 1..open + close].split(',').map(str::trim).collect();
        let a = |i: usize| args.get(i).copied().unwrap_or("0");
        match name.as_str() {
            "translate" | "translate3d" => t.translate = Some((parse_len(a(0)), parse_len(if args.len() > 1 { a(1) } else { "0" }))),
            "translateX" => t.translate = Some((parse_len(a(0)), t.translate.take().map_or(Len::Px(0.), |p| p.1))),
            "translateY" => t.translate = Some((t.translate.take().map_or(Len::Px(0.), |p| p.0), parse_len(a(0)))),
            "scale" | "scale3d" => {
                let x: f32 = a(0).parse().unwrap_or(1.);
                let y: f32 = if args.len() > 1 { a(1).parse().unwrap_or(x) } else { x };
                t.scale = Some((x, y));
            }
            "scaleX" => t.scale = Some((a(0).parse().unwrap_or(1.), t.scale.map_or(1., |s| s.1))),
            "scaleY" => t.scale = Some((t.scale.map_or(1., |s| s.0), a(0).parse().unwrap_or(1.))),
            "rotate" | "rotateZ" => t.rotate = Some(angle(a(0))),
            "rotate3d" => {
                let (x, y, z): (f32, f32, f32) = (a(0).parse().unwrap_or(0.), a(1).parse().unwrap_or(0.), a(2).parse().unwrap_or(0.));
                let deg = angle(a(3));
                if z.abs() >= x.abs().max(y.abs()) {
                    t.rotate = Some(deg * z.signum());
                } else if x.abs() >= y.abs() {
                    t.rotate_x = Some(deg);
                } else {
                    t.rotate_y = Some(deg);
                }
            }
            "rotateX" => t.rotate_x = Some(angle(a(0))),
            "rotateY" => t.rotate_y = Some(angle(a(0))),
            "skew" => t.skew = Some((angle(a(0)), if args.len() > 1 { angle(a(1)) } else { 0. })),
            "skewX" => t.skew = Some((angle(a(0)), t.skew.map_or(0., |s| s.1))),
            "skewY" => t.skew = Some((t.skew.map_or(0., |s| s.0), angle(a(0)))),
            _ => {}
        }
        rest = &rest[open + close + 1..];
    }
    t
}

impl Sheet {
    pub fn parse(src: &str) -> Sheet {
        Self::parse_at(src, "")
    }

    /// Parse a sheet served from `dir` (its `url()`s are relative to it).
    /// `@media` blocks are not applied.
    pub fn parse_at(src: &str, dir: &str) -> Sheet {
        Self::parse_in(src, dir, None)
    }

    /// Parse a sheet for a page whose viewport is `viewport` CSS pixels:
    /// `@media` blocks whose query matches it are applied in place.
    pub fn parse_in(src: &str, dir: &str, viewport: Option<[f32; 2]>) -> Sheet {
        let s = strip_comments(src);
        let mut sheet = Sheet::default();
        sheet.parse_into(&s, dir, viewport);
        sheet
    }

    fn parse_into(&mut self, s: &str, dir: &str, viewport: Option<[f32; 2]>) {
        let sheet = self;
        let mut i = 0;
        while let Some(rel) = s[i..].find('{') {
            let open = i + rel;
            let head = s[i..open].trim().to_string();
            let (body, end) = block(&s, open);
            i = end;
            if let Some(name) = head.strip_prefix("@keyframes").or_else(|| head.strip_prefix("@-webkit-keyframes")) {
                let name = name.trim().to_string();
                if head.starts_with("@-webkit") && sheet.keyframes.contains_key(&name) {
                    continue;
                }
                sheet.keyframes.insert(name, Arc::new(parse_keyframes(body)));
            } else if head.starts_with("@font-face") {
                let decls = declarations(body);
                let family = decls.iter().find(|(k, _)| k == "font-family").map(|(_, v)| v.trim_matches(['"', '\'', ' ']).to_string()).unwrap_or_default();
                let mut sources = Vec::new();
                for (k, v) in &decls {
                    if k != "src" {
                        continue;
                    }
                    let mut rest = v.as_str();
                    while let Some(p) = rest.find("url(") {
                        let r = &rest[p + 4..];
                        let e = r.find(')').unwrap_or(r.len());
                        let u = r[..e].trim().trim_matches(['"', '\'']);
                        let u = u.split(['?', '#']).next().unwrap_or("");
                        if !u.is_empty() && !u.starts_with("data:") {
                            let full = if dir.is_empty() || u.starts_with('/') { u.trim_start_matches("./").to_string() } else { format!("{dir}/{u}") };
                            sources.push(full);
                        }
                        rest = &r[e..];
                    }
                }
                if !family.is_empty() {
                    sheet.font_faces.push(FontFace { family, sources });
                }
            } else if let Some(q) = head.strip_prefix("@media") {
                if viewport.is_some_and(|v| media_matches(q, v)) {
                    sheet.parse_into(body, dir, viewport);
                }
            } else if head.starts_with('@') {
                // @supports, @page, …: their inner rules are not applied.
                continue;
            } else {
                let decls = declarations(body);
                for sel in head.split(',') {
                    sheet.rules.push((sel.trim().to_string(), decls.clone()));
                }
            }
        }
    }

    pub fn merge(&mut self, other: Sheet) {
        self.keyframes.extend(other.keyframes);
        self.font_faces.extend(other.font_faces);
        self.rules.extend(other.rules);
    }

    /// Declarations of rules whose selector is exactly `sel`.
    pub fn rule(&self, sel: &str) -> Vec<(String, String)> {
        self.rules.iter().filter(|(s, _)| s == sel).flat_map(|(_, d)| d.clone()).collect()
    }
}

/// A media query list against a screen of `viewport` CSS pixels: media
/// types `all`/`screen` (`only`, `not`), and `min-`/`max-` `width`/`height`,
/// `orientation`. Any other feature does not match.
pub fn media_matches(query: &str, viewport: [f32; 2]) -> bool {
    query.split(',').any(|q| {
        let q = q.trim().to_ascii_lowercase();
        let (not, q) = match q.strip_prefix("not ") {
            Some(r) => (true, r.trim().to_string()),
            None => (false, q.strip_prefix("only ").unwrap_or(&q).trim().to_string()),
        };
        let ok = q.split(" and ").all(|part| {
            let part = part.trim();
            if let Some(f) = part.strip_prefix('(').and_then(|p| p.strip_suffix(')')) {
                let (k, v) = f.split_once(':').map_or((f.trim(), ""), |(k, v)| (k.trim(), v.trim()));
                let px = || crate::dom::parse_px(v, 16.);
                match k {
                    "min-width" => px().is_some_and(|x| viewport[0] >= x),
                    "max-width" => px().is_some_and(|x| viewport[0] <= x),
                    "min-height" => px().is_some_and(|x| viewport[1] >= x),
                    "max-height" => px().is_some_and(|x| viewport[1] <= x),
                    "orientation" => (v == "landscape") == (viewport[0] >= viewport[1]),
                    _ => false,
                }
            } else {
                matches!(part, "" | "all" | "screen")
            }
        });
        ok != not
    })
}

fn parse_keyframes(body: &str) -> Vec<Frame> {
    let mut frames = Vec::new();
    let mut i = 0;
    while let Some(rel) = body[i..].find('{') {
        let open = i + rel;
        let head = body[i..open].trim().to_string();
        let (inner, end) = block(body, open);
        i = end;
        let decls = declarations(inner);
        for sel in head.split(',') {
            let offset = match sel.trim() {
                "from" => 0.,
                "to" => 1.,
                p => p.trim_end_matches('%').trim().parse::<f32>().unwrap_or(0.) / 100.,
            };
            let mut f = Frame { offset, ..Frame::default() };
            for (k, v) in &decls {
                match k.as_str() {
                    "opacity" => f.opacity = v.parse().ok(),
                    "transform" | "-webkit-transform" => {
                        if f.transform.is_none() || k == "transform" {
                            f.transform = Some(parse_frame_transform(v));
                        }
                    }
                    "visibility" => f.visible = Some(v != "hidden"),
                    "animation-timing-function" | "-webkit-animation-timing-function" => f.timing = Timing::parse(v),
                    _ => {}
                }
            }
            frames.push(f);
        }
    }
    frames.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    frames
}

/// The animated values at progress `p` (0..=1) of one iteration.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sample {
    pub opacity: Option<f32>,
    pub translate: Option<(f32, f32)>,
    pub scale: Option<(f32, f32)>,
    pub rotate: Option<f32>,
    pub visible: Option<bool>,
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Sample keyframes per CSS: each property interpolates between the
/// nearest frames that set it (missing ends take the element's own value,
/// here identity / the base opacity), with the timing of the earlier frame.
pub fn sample(frames: &[Frame], p: f32, size: [f32; 2], base_opacity: f32, default: Timing) -> Sample {
    let mut out = Sample::default();
    let pick = |get: &dyn Fn(&Frame) -> Option<f32>, base: f32| -> Option<f32> {
        if !frames.iter().any(|f| get(f).is_some()) {
            return None;
        }
        let mut prev = (0f32, base, default);
        for f in frames {
            if let Some(v) = get(f) {
                if f.offset >= p {
                    let span = f.offset - prev.0;
                    let t = if span <= 0. { 1. } else { (p - prev.0) / span };
                    return Some(lerp(prev.1, v, prev.2.at(t)));
                }
                prev = (f.offset, v, f.timing.unwrap_or(default));
            } else if f.offset <= p
                && let Some(t) = f.timing
            {
                prev.2 = t;
            }
        }
        let span = 1. - prev.0;
        let t = if span <= 0. { 1. } else { (p - prev.0) / span };
        Some(lerp(prev.1, base, prev.2.at(t)))
    };
    out.opacity = pick(&|f| f.opacity, base_opacity);
    let tr = |f: &Frame, axis: usize| f.transform.as_ref().and_then(|t| t.translate.as_ref()).map(|(x, y)| if axis == 0 { x.px(size[0]) } else { y.px(size[1]) });
    let tx = pick(&|f| tr(f, 0), 0.);
    let ty = pick(&|f| tr(f, 1), 0.);
    if tx.is_some() || ty.is_some() {
        out.translate = Some((tx.unwrap_or(0.), ty.unwrap_or(0.)));
    }
    // rotateX/rotateY project as a squash of the other axis.
    let sx = pick(&|f| f.transform.as_ref().and_then(|t| t.scale.map(|s| s.0).or(t.rotate_y.map(|d| d.to_radians().cos()))), 1.);
    let sy = pick(&|f| f.transform.as_ref().and_then(|t| t.scale.map(|s| s.1).or(t.rotate_x.map(|d| d.to_radians().cos()))), 1.);
    if sx.is_some() || sy.is_some() {
        out.scale = Some((sx.unwrap_or(1.), sy.unwrap_or(1.)));
    }
    out.rotate = pick(&|f| f.transform.as_ref().and_then(|t| t.rotate), 0.);
    out.visible = frames.iter().filter(|f| f.offset <= p).filter_map(|f| f.visible).last();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframes_and_sampling() {
        let s = Sheet::parse(
            "/* x */ .animated { animation-duration: 1s; } @-webkit-keyframes fadeIn { from { opacity: 0 } to { opacity: 1 } }\n@keyframes fadeIn { from { opacity: 0; } to { opacity: 1; } }\n@keyframes slideInLeft { from { transform: translate3d(-100%, 0, 0); visibility: visible; } to { transform: translate3d(0, 0, 0); } }",
        );
        let f = &s.keyframes["fadeIn"];
        assert_eq!(sample(f, 0.5, [100., 100.], 1., Timing::Linear).opacity, Some(0.5));
        let sl = &s.keyframes["slideInLeft"];
        assert_eq!(sample(sl, 0., [200., 50.], 1., Timing::Linear).translate, Some((-200., 0.)));
        assert_eq!(sample(sl, 1., [200., 50.], 1., Timing::Linear).translate, Some((0., 0.)));
        assert_eq!(s.rule(".animated"), [("animation-duration".to_string(), "1s".to_string())]);
        assert!((Timing::EASE.at(0.5) - 0.8024).abs() < 0.01);
    }
}
