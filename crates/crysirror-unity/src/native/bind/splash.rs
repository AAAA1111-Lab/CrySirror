// SPDX-License-Identifier: MPL-2.0
//! Standalone splash playback from serialized PlayerSettings (class 129).
use super::{auto, core::screen_size, material, on, props};
use crate::native::{Engine, R, Shared, host, math::boolean, render::DrawPart};
use crysirror_dotnet::clr::Runtime;
use crysirror_scene::projected_mesh::{Part, Vertex};
use glam::Vec2;
const TY: &str = "UnityEngine.Rendering.SplashScreen";
#[derive(Default)]
pub(crate) struct Splash {
    start: f64,
    color: [f32; 4],
    background: Option<i32>,
    logos: Vec<(i32, f64)>,
    zoom: f32,
    pending: bool,
}
impl Splash {
    fn active(&self, now: f64) -> Option<(i32, f32)> {
        let mut elapsed = (now - self.start).max(0.);
        for &(id, t) in &self.logos {
            if elapsed < t {
                return Some((id, (elapsed / t) as f32));
            }
            elapsed -= t;
        }
        None
    }
}
fn panel(
    texture: Option<i32>,
    center: Vec2,
    size: Vec2,
    uv: [f32; 4],
    color: [f32; 4],
) -> DrawPart {
    let vertices = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]]
        .map(|[s, t]| {
            let p = center + size * (Vec2::new(s, t) - Vec2::splat(0.5));
            Vertex {
                position: [p.x, p.y, 0., 1.],
                color,
                uv: [uv[0] + (uv[2] - uv[0]) * s, uv[1] + (uv[3] - uv[1]) * t],
                varyings: vec![],
            }
        })
        .to_vec();
    DrawPart {
        texture,
        label: Some("SplashScreen".into()),
        part: Part {
            vertices,
            indices: vec![0, 1, 2, 0, 2, 3],
            texture: None,
            program: None,
            depth_test: false,
            depth_write: false,
            blend: None,
            add: [0.; 3],
            linear: true,
        },
    }
}
pub(crate) fn draw(e: &Engine, vm: &mut Runtime, size: Vec2) -> R<Vec<DrawPart>> {
    let now = e.clock()?.realtime;
    let (bg, color, logo, t, zoom) = {
        let mut gfx = e.gfx()?;
        let s = &mut gfx.splash;
        if !std::mem::take(&mut s.pending) {
            return Ok(vec![]);
        }
        let Some((id, t)) = s.active(now) else {
            return Ok(vec![]);
        };
        (s.background, s.color, id, t, s.zoom)
    };
    let mut out = vec![panel(
        bg,
        size * 0.5,
        size,
        [0., 0., 1., 1.],
        if bg.is_some() { [1.; 4] } else { color },
    )];
    let sprite = material::sprite(e, vm, logo)?;
    let uv = material::sprite_uv(e, &sprite, false)?;
    let dims = Vec2::new(sprite.rect[2], sprite.rect[3]).max(Vec2::ONE);
    let scale = (size / dims).min_element() * 0.5 * (1. + zoom * t);
    let alpha = (t.min(1. - t) * 8.).clamp(0., 1.);
    out.push(panel(
        sprite.texture,
        size * 0.5,
        dims * scale,
        [uv.x, 1. - uv.w, uv.z, 1. - uv.y],
        [1., 1., 1., alpha],
    ));
    Ok(out)
}
pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    on(vm, e, TY, &["Begin"], 0, true, |e, vm, _| {
        let (f, file) = auto::static_fields(e, TY)?;
        let mut s = Splash {
            start: e.clock()?.realtime,
            ..Default::default()
        };
        if f.bool("m_ShowUnitySplashScreen").unwrap_or(false) {
            let resolve = |vm: &mut Runtime, p| -> R<Option<i32>> {
                let obj = props::resolve_pointer(e, vm, file, p)?;
                Ok(e.world()?.try_id(&obj))
            };
            let size = screen_size(e);
            let key = if size.x >= size.y {
                "m_SplashScreenBackgroundLandscape"
            } else {
                "m_SplashScreenBackgroundPortrait"
            };
            s.background = resolve(vm, f.pptr(key))?;
            s.color = f
                .components("m_SplashScreenBackgroundColor")
                .and_then(|v| v.try_into().ok())
                .unwrap_or([0., 0., 0., 1.]);
            s.zoom = f.float("m_SplashScreenLogoAnimationZoom").unwrap_or(0.) as f32;
            for item in f.array("m_SplashScreenLogos").unwrap_or_default() {
                let crate::managed::Value::Struct(entry) = item else {
                    return Err(host("invalid splash logo record"));
                };
                if let Some(id) = resolve(vm, entry.pptr("logo"))? {
                    s.logos
                        .push((id, entry.float("duration").unwrap_or(2.).max(0.)))
                }
            }
            if f.bool("m_ShowUnitySplashLogo").unwrap_or(false) {
                e.warn("Built-in Unity splash logo unavailable without a serialized logo sprite");
            }
        }
        e.gfx()?.splash = s;
        Ok(None)
    });
    on(vm, e, TY, &["get_isFinished"], 0, true, |e, _, _| {
        let now = e.clock()?.realtime;
        Ok(boolean(e.gfx()?.splash.active(now).is_none()))
    });
    on(vm, e, TY, &["Draw"], 0, true, |e, _, _| {
        let now = e.clock()?.realtime;
        let mut g = e.gfx()?;
        g.splash.pending = g.splash.active(now).is_some();
        Ok(None)
    });
}
#[test]
fn logo_boundaries() {
    let s = Splash {
        start: 1.,
        logos: vec![(23, 2.), (42, 4.)],
        ..Default::default()
    };
    assert_eq!(s.active(2.), Some((23, 0.5)));
    assert_eq!(s.active(3.), Some((42, 0.)));
    assert_eq!(s.active(7.), None);
}
