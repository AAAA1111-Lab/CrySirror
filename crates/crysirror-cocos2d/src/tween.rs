// SPDX-License-Identifier: MPL-2.0
//! `tweenfunc` of cocos2d-x 3.17.2 (`2d/CCTweenFunction.cpp`, MIT), the
//! curves behind every `Ease*` action and `TweenType`.
use std::f32::consts::{FRAC_PI_2, PI};

const PI_X_2: f32 = PI * 2.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ease {
    Linear,
    SineIn,
    SineOut,
    SineInOut,
    QuadIn,
    QuadOut,
    QuadInOut,
    CubicIn,
    CubicOut,
    CubicInOut,
    QuartIn,
    QuartOut,
    QuartInOut,
    QuintIn,
    QuintOut,
    QuintInOut,
    ExpoIn,
    ExpoOut,
    ExpoInOut,
    CircIn,
    CircOut,
    CircInOut,
    ElasticIn(f32),
    ElasticOut(f32),
    ElasticInOut(f32),
    BackIn,
    BackOut,
    BackInOut,
    BounceIn,
    BounceOut,
    BounceInOut,
    /// `EaseIn/EaseOut/EaseInOut` with a rate.
    RateIn(f32),
    RateOut(f32),
    RateInOut(f32),
    /// `EaseBezierAction` control points p0..p3.
    Bezier([f32; 4]),
    /// `EaseQuadraticAction*` (the separate quadratic family).
    QuadraticIn,
    QuadraticOut,
    QuadraticInOut,
    /// `customEase`: the odd entries of an eight-value parameter list.
    Custom([f32; 8]),
}

fn bounce_time(mut t: f32) -> f32 {
    if t < 1. / 2.75 {
        return 7.5625 * t * t;
    } else if t < 2. / 2.75 {
        t -= 1.5 / 2.75;
        return 7.5625 * t * t + 0.75;
    } else if t < 2.5 / 2.75 {
        t -= 2.25 / 2.75;
        return 7.5625 * t * t + 0.9375;
    }
    t -= 2.625 / 2.75;
    7.5625 * t * t + 0.984375
}

pub fn bezierat(a: f32, b: f32, c: f32, d: f32, t: f32) -> f32 {
    (1. - t).powf(3.) * a + 3. * t * (1. - t).powf(2.) * b + 3. * t.powf(2.) * (1. - t) * c + t.powf(3.) * d
}

impl Ease {
    /// The curve of `reverse()` on the matching `Ease*` action class.
    pub fn reversed(self) -> Ease {
        use Ease::*;
        match self {
            SineIn => SineOut, SineOut => SineIn,
            QuadIn => QuadOut, QuadOut => QuadIn,
            CubicIn => CubicOut, CubicOut => CubicIn,
            QuartIn => QuartOut, QuartOut => QuartIn,
            QuintIn => QuintOut, QuintOut => QuintIn,
            ExpoIn => ExpoOut, ExpoOut => ExpoIn,
            CircIn => CircOut, CircOut => CircIn,
            ElasticIn(p) => ElasticOut(p), ElasticOut(p) => ElasticIn(p),
            BackIn => BackOut, BackOut => BackIn,
            BounceIn => BounceOut, BounceOut => BounceIn,
            QuadraticIn => QuadraticOut, QuadraticOut => QuadraticIn,
            RateIn(r) => RateIn(1. / r),
            RateOut(r) => RateOut(1. / r),
            Bezier([a, b, c, d]) => Bezier([d, c, b, a]),
            other => other,
        }
    }

    pub fn apply(self, time: f32) -> f32 {
        let mut t = time;
        match self {
            Ease::Linear => t,
            Ease::SineIn => -1. * (t * FRAC_PI_2).cos() + 1.,
            Ease::SineOut => (t * FRAC_PI_2).sin(),
            Ease::SineInOut => -0.5 * ((PI * t).cos() - 1.),
            Ease::QuadIn => t * t,
            Ease::QuadOut => -1. * t * (t - 2.),
            Ease::QuadInOut => {
                t *= 2.;
                if t < 1. {
                    return 0.5 * t * t;
                }
                t -= 1.;
                -0.5 * (t * (t - 2.) - 1.)
            }
            Ease::CubicIn => t * t * t,
            Ease::CubicOut => {
                t -= 1.;
                t * t * t + 1.
            }
            Ease::CubicInOut => {
                t *= 2.;
                if t < 1. {
                    return 0.5 * t * t * t;
                }
                t -= 2.;
                0.5 * (t * t * t + 2.)
            }
            Ease::QuartIn => t * t * t * t,
            Ease::QuartOut => {
                t -= 1.;
                -(t * t * t * t - 1.)
            }
            Ease::QuartInOut => {
                t *= 2.;
                if t < 1. {
                    return 0.5 * t * t * t * t;
                }
                t -= 2.;
                -0.5 * (t * t * t * t - 2.)
            }
            Ease::QuintIn => t * t * t * t * t,
            Ease::QuintOut => {
                t -= 1.;
                t * t * t * t * t + 1.
            }
            Ease::QuintInOut => {
                t *= 2.;
                if t < 1. {
                    return 0.5 * t * t * t * t * t;
                }
                t -= 2.;
                0.5 * (t * t * t * t * t + 2.)
            }
            Ease::ExpoIn => if t == 0. { 0. } else { 2f32.powf(10. * (t / 1. - 1.)) - 1. * 0.001 },
            Ease::ExpoOut => if t == 1. { 1. } else { -2f32.powf(-10. * t / 1.) + 1. },
            Ease::ExpoInOut => {
                if t == 0. || t == 1. {
                    return t;
                }
                if t < 0.5 {
                    return 0.5 * 2f32.powf(10. * (t * 2. - 1.));
                }
                0.5 * (-2f32.powf(-10. * (t * 2. - 1.)) + 2.)
            }
            Ease::CircIn => -1. * ((1. - t * t).sqrt() - 1.),
            Ease::CircOut => {
                t -= 1.;
                (1. - t * t).sqrt()
            }
            Ease::CircInOut => {
                t *= 2.;
                if t < 1. {
                    return -0.5 * ((1. - t * t).sqrt() - 1.);
                }
                t -= 2.;
                0.5 * ((1. - t * t).sqrt() + 1.)
            }
            Ease::ElasticIn(period) => {
                if t == 0. || t == 1. {
                    return t;
                }
                let s = period / 4.;
                t -= 1.;
                -2f32.powf(10. * t) * ((t - s) * PI_X_2 / period).sin()
            }
            Ease::ElasticOut(period) => {
                if t == 0. || t == 1. {
                    return t;
                }
                let s = period / 4.;
                2f32.powf(-10. * t) * ((t - s) * PI_X_2 / period).sin() + 1.
            }
            Ease::ElasticInOut(mut period) => {
                if t == 0. || t == 1. {
                    return t;
                }
                t *= 2.;
                if period == 0. {
                    period = 0.3 * 1.5;
                }
                let s = period / 4.;
                t -= 1.;
                if t < 0. {
                    -0.5 * 2f32.powf(10. * t) * ((t - s) * PI_X_2 / period).sin()
                } else {
                    2f32.powf(-10. * t) * ((t - s) * PI_X_2 / period).sin() * 0.5 + 1.
                }
            }
            Ease::BackIn => {
                let o = 1.70158;
                t * t * ((o + 1.) * t - o)
            }
            Ease::BackOut => {
                let o = 1.70158;
                t -= 1.;
                t * t * ((o + 1.) * t + o) + 1.
            }
            Ease::BackInOut => {
                let o = 1.70158 * 1.525;
                t *= 2.;
                if t < 1. {
                    (t * t * ((o + 1.) * t - o)) / 2.
                } else {
                    t -= 2.;
                    (t * t * ((o + 1.) * t + o)) / 2. + 1.
                }
            }
            Ease::BounceIn => 1. - bounce_time(1. - t),
            Ease::BounceOut => bounce_time(t),
            Ease::BounceInOut => {
                if t < 0.5 {
                    t *= 2.;
                    (1. - bounce_time(1. - t)) * 0.5
                } else {
                    bounce_time(t * 2. - 1.) * 0.5 + 0.5
                }
            }
            Ease::RateIn(rate) => t.powf(rate),
            Ease::RateOut(rate) => t.powf(1. / rate),
            Ease::RateInOut(rate) => {
                t *= 2.;
                if t < 1. { 0.5 * t.powf(rate) } else { 1.0 - 0.5 * (2. - t).powf(rate) }
            }
            Ease::Bezier([a, b, c, d]) => bezierat(a, b, c, d, t),
            Ease::QuadraticIn => t.powf(2.),
            Ease::QuadraticOut => -t * (t - 2.),
            Ease::QuadraticInOut => {
                t *= 2.;
                if t < 1. {
                    t * t * 0.5
                } else {
                    t -= 1.;
                    -0.5 * (t * (t - 2.) - 1.)
                }
            }
            Ease::Custom(p) => {
                let tt = 1. - t;
                p[1] * tt * tt * tt + 3. * p[3] * t * tt * tt + 3. * p[5] * t * t * tt + p[7] * t * t * t
            }
        }
    }

    /// The `reverse()` of an `Ease*` action: the mirrored curve kind.
    pub fn reverse(self) -> Ease {
        use Ease::*;
        match self {
            SineIn => SineOut,
            SineOut => SineIn,
            QuadIn => QuadOut,
            QuadOut => QuadIn,
            CubicIn => CubicOut,
            CubicOut => CubicIn,
            QuartIn => QuartOut,
            QuartOut => QuartIn,
            QuintIn => QuintOut,
            QuintOut => QuintIn,
            ExpoIn => ExpoOut,
            ExpoOut => ExpoIn,
            CircIn => CircOut,
            CircOut => CircIn,
            ElasticIn(p) => ElasticOut(p),
            ElasticOut(p) => ElasticIn(p),
            BackIn => BackOut,
            BackOut => BackIn,
            BounceIn => BounceOut,
            BounceOut => BounceIn,
            RateIn(r) => RateIn(1. / r),
            RateOut(r) => RateOut(1. / r),
            Bezier([a, b, c, d]) => Bezier([d, c, b, a]),
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_hit_their_endpoints_and_known_midpoints() {
        for e in [Ease::SineInOut, Ease::QuadInOut, Ease::CubicOut, Ease::BounceOut, Ease::BackOut, Ease::ElasticOut(0.3), Ease::RateInOut(2.)] {
            assert!(e.apply(0.).abs() < 1e-5, "{e:?}");
            assert!((e.apply(1.) - 1.).abs() < 1e-5, "{e:?}");
        }
        assert!((Ease::QuadIn.apply(0.5) - 0.25).abs() < 1e-6);
        assert!((Ease::BounceOut.apply(0.5) - 0.765625).abs() < 1e-5);
        // expoEaseIn keeps the upstream -0.001 offset.
        assert!((Ease::ExpoIn.apply(1.) - 0.999).abs() < 1e-6);
    }
}
