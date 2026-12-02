//! Algorithms follow dotnet/runtime v8.0.22 Complex.cs (MIT), independently
//! checked against CoreCLR. Preserve branch and arithmetic grouping deliberately.
//! Portions copyright (c) .NET Foundation and Contributors.
//! The upstream permission notice is retained in docs/COMPLEX_DEV20_LICENSE.txt.
use super::*;

// LLVM is permitted to choose either NaN payload for ordinary f64 arithmetic.
// Make the fixed managed reference profile's operand choice explicit, so the
// bits do not depend on register allocation, target instructions, or opt-level.
fn quiet(n: f64) -> f64 {
    f64::from_bits(n.to_bits() | 0x0008_0000_0000_0000)
}
fn binary(a: f64, b: f64, operation: impl FnOnce(f64, f64) -> f64) -> f64 {
    if a.is_nan() {
        quiet(a)
    } else if b.is_nan() {
        quiet(b)
    } else {
        let result = operation(a, b);
        if result.is_nan() {
            NAN
        } else {
            result
        }
    }
}
pub(super) fn add(a: f64, b: f64) -> f64 {
    binary(a, b, |a, b| a + b)
}
pub(super) fn sub(a: f64, b: f64) -> f64 {
    binary(a, b, |a, b| a - b)
}
fn mul(a: f64, b: f64) -> f64 {
    binary(a, b, |a, b| a * b)
}
fn div(a: f64, b: f64) -> f64 {
    binary(a, b, |a, b| a / b)
}

impl C {
    pub(super) const ZERO: Self = Self { re: 0.0, im: 0.0 };
    pub(super) const ONE: Self = Self { re: 1.0, im: 0.0 };
    pub(super) const I: Self = Self { re: 0.0, im: 1.0 };
    pub(super) const NAN: Self = Self { re: NAN, im: NAN };
    pub(super) fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    pub(super) fn add(self, b: Self) -> Self {
        Self::new(add(self.re, b.re), add(self.im, b.im))
    }
    pub(super) fn sub(self, b: Self) -> Self {
        Self::new(sub(self.re, b.re), sub(self.im, b.im))
    }
    pub(super) fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }
    pub(super) fn mul(self, b: Self) -> Self {
        Self::new(
            sub(mul(self.re, b.re), mul(self.im, b.im)),
            add(mul(self.im, b.re), mul(self.re, b.im)),
        )
    }
    pub(super) fn mul_real(self, b: f64, left: bool) -> Self {
        let product = |a| if left { mul(b, a) } else { mul(a, b) };
        if !self.re.is_finite() {
            if !self.im.is_finite() {
                return Self::NAN;
            }
            return Self::new(product(self.re), NAN);
        }
        if !self.im.is_finite() {
            return Self::new(NAN, product(self.im));
        }
        Self::new(product(self.re), product(self.im))
    }
    pub(super) fn div(self, b: Self) -> Self {
        let (a, b, c, d) = (self.re, self.im, b.re, b.im);
        if d.abs() < c.abs() {
            let r = div(d, c);
            let denominator = add(mul(d, r), c);
            Self::new(
                div(add(mul(b, r), a), denominator),
                div(sub(b, mul(a, r)), denominator),
            )
        } else {
            let r = div(c, d);
            let denominator = add(mul(c, r), d);
            Self::new(
                div(add(mul(a, r), b), denominator),
                div(sub(mul(r, b), a), denominator),
            )
        }
    }
    pub(super) fn div_real(self, b: f64) -> Self {
        if b == 0.0 {
            return Self::NAN;
        }
        if !self.re.is_finite() {
            if !self.im.is_finite() {
                return Self::NAN;
            }
            return Self::new(div(self.re, b), NAN);
        }
        if !self.im.is_finite() {
            return Self::new(NAN, div(self.im, b));
        }
        Self::new(div(self.re, b), div(self.im, b))
    }
    pub(super) fn real_div(a: f64, b: Self) -> Self {
        let (c, d) = (b.re, b.im);
        if d.abs() < c.abs() {
            let r = div(d, c);
            let denominator = add(mul(d, r), c);
            Self::new(div(a, denominator), div(mul(-a, r), denominator))
        } else {
            let r = div(c, d);
            let denominator = add(mul(c, r), d);
            Self::new(div(mul(a, r), denominator), div(-a, denominator))
        }
    }
    pub(super) fn abs(self) -> f64 {
        hypot(self.re, self.im)
    }
    pub(super) fn phase(self) -> f64 {
        if self.re.is_nan() {
            quiet(self.re)
        } else if self.im.is_nan() {
            quiet(self.im)
        } else {
            self.im.atan2(self.re)
        }
    }
    pub(super) fn eq(self, b: Self) -> bool {
        self.re == b.re && self.im == b.im
    }
    pub(super) fn equals(self, b: Self) -> bool {
        (self.re == b.re || self.re.is_nan() && b.re.is_nan())
            && (self.im == b.im || self.im.is_nan() && b.im.is_nan())
    }
    pub(super) fn log(self) -> Self {
        Self::new(self.abs().ln(), self.phase())
    }
    pub(super) fn sin(self) -> Self {
        let p = self.im.exp();
        let q = 1.0 / p;
        let sinh = (p - q) * 0.5;
        let cosh = (p + q) * 0.5;
        Self::new(self.re.sin() * cosh, self.re.cos() * sinh)
    }
    pub(super) fn cos(self) -> Self {
        let p = self.im.exp();
        let q = 1.0 / p;
        let sinh = (p - q) * 0.5;
        let cosh = (p + q) * 0.5;
        Self::new(self.re.cos() * cosh, -self.re.sin() * sinh)
    }
    pub(super) fn tan(self) -> Self {
        let x = 2.0 * self.re;
        let y = 2.0 * self.im;
        let p = y.exp();
        let q = 1.0 / p;
        let cosh = (p + q) * 0.5;
        if self.im.abs() <= 4.0 {
            let sinh = (p - q) * 0.5;
            let d = x.cos() + cosh;
            Self::new(x.sin() / d, sinh / d)
        } else {
            let d = 1.0 + x.cos() / cosh;
            Self::new(x.sin() / cosh / d, y.tanh() / d)
        }
    }
    pub(super) fn asin(self, acos: bool) -> Self {
        let (b, bp, mut v) = asin_internal(self.re.abs(), self.im.abs());
        let mut u = if acos {
            if bp < 0.0 {
                b.acos()
            } else {
                (1.0 / bp).atan()
            }
        } else if bp < 0.0 {
            b.asin()
        } else {
            bp.atan()
        };
        if self.re < 0.0 {
            u = if acos { std::f64::consts::PI - u } else { -u };
        }
        if if acos { self.im > 0.0 } else { self.im < 0.0 } {
            v = -v;
        }
        Self::new(u, v)
    }
    pub(super) fn sqrt(self) -> Self {
        if self.im == 0.0 {
            return if self.re < 0.0 {
                Self::new(0.0, (-self.re).sqrt())
            } else {
                Self::new(self.re.sqrt(), 0.0)
            };
        }
        let (mut re, mut im) = (self.re, self.im);
        let mut rescale = false;
        let threshold = f64::MAX / (2.0f64.sqrt() + 1.0);
        if re.abs() >= threshold || im.abs() >= threshold {
            if im.is_infinite() && !re.is_nan() {
                return Self::new(f64::INFINITY, im);
            }
            re *= 0.25;
            im *= 0.25;
            rescale = true;
        }
        let (mut x, mut y);
        if re >= 0.0 {
            x = ((hypot(re, im) + re) * 0.5).sqrt();
            y = im / (2.0 * x);
        } else {
            y = ((hypot(re, im) - re) * 0.5).sqrt();
            if im < 0.0 {
                y = -y;
            }
            x = im / (2.0 * y);
        }
        if rescale {
            x *= 2.0;
            y *= 2.0;
        }
        Self::new(x, y)
    }
    pub(super) fn pow(self, p: Self) -> Self {
        if p.eq(Self::ZERO) {
            return Self::ONE;
        }
        if self.eq(Self::ZERO) {
            return Self::ZERO;
        }
        let rho = self.abs();
        let theta = self.phase();
        let new_rho = p.re * theta + p.im * rho.ln();
        let t = rho.powf(p.re) * std::f64::consts::E.powf(-p.im * theta);
        Self::new(t * new_rho.cos(), t * new_rho.sin())
    }
    pub(super) fn predicate(self, name: &str) -> bool {
        let integer = self.re.is_finite() && self.re.trunc() == self.re;
        match name {
            "IsCanonical" => true,
            "IsFinite" => self.re.is_finite() && self.im.is_finite(),
            "IsInfinity" => self.re.is_infinite() || self.im.is_infinite(),
            "IsNaN" => !self.predicate("IsInfinity") && !self.predicate("IsFinite"),
            "IsComplexNumber" => self.re != 0.0 && self.im != 0.0,
            "IsImaginaryNumber" => self.re == 0.0 && !self.im.is_nan(),
            "IsRealNumber" => self.im == 0.0 && !self.re.is_nan(),
            "IsInteger" => self.im == 0.0 && integer,
            "IsEvenInteger" => self.im == 0.0 && integer && self.re % 2.0 == 0.0,
            "IsOddInteger" => self.im == 0.0 && integer && self.re % 2.0 != 0.0,
            "IsNegative" => self.im == 0.0 && self.re.is_sign_negative(),
            "IsPositive" => self.im == 0.0 && !self.re.is_sign_negative(),
            "IsNegativeInfinity" => self.im == 0.0 && self.re == f64::NEG_INFINITY,
            "IsPositiveInfinity" => self.im == 0.0 && self.re == f64::INFINITY,
            "IsNormal" => self.re.is_normal() && (self.im == 0.0 || self.im.is_normal()),
            "IsSubnormal" => self.re.is_subnormal() || self.im.is_subnormal(),
            "IsZero" => self.re == 0.0 && self.im == 0.0,
            _ => false,
        }
    }
    pub(super) fn magnitude(self, y: Self, min: bool, number: bool) -> Self {
        let ax = self.abs();
        let ay = y.abs();
        if (if min { ax < ay } else { ax > ay }) || (if number { ay.is_nan() } else { ax.is_nan() })
        {
            return self;
        }
        if ax == ay {
            let choose_max = if y.re.is_sign_negative() {
                if y.im.is_sign_negative() {
                    true
                } else {
                    !self.re.is_sign_negative()
                }
            } else if y.im.is_sign_negative() {
                !self.re.is_sign_negative()
            } else {
                false
            };
            return if choose_max != min { self } else { y };
        }
        y
    }
}
fn hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    let (small, large) = if a < b { (a, b) } else { (b, a) };
    if small == 0.0 {
        large
    } else if large == f64::INFINITY && !small.is_nan() {
        f64::INFINITY
    } else if small.is_nan() {
        quiet(small)
    } else if large.is_nan() {
        quiet(large)
    } else {
        let r = small / large;
        large * (1.0 + r * r).sqrt()
    }
}
fn log1p(x: f64) -> f64 {
    let xp1 = 1.0 + x;
    if xp1 == 1.0 {
        x
    } else if x < 0.75 {
        x * xp1.ln() / (xp1 - 1.0)
    } else {
        xp1.ln()
    }
}
fn asin_internal(x: f64, y: f64) -> (f64, f64, f64) {
    if x > f64::MAX.sqrt() / 2.0 || y > f64::MAX.sqrt() / 2.0 {
        let (small, big) = if x < y { (x, y) } else { (y, x) };
        let ratio = small / big;
        return (
            -1.0,
            x / y,
            2.0f64.ln() + big.ln() + 0.5 * log1p(ratio * ratio),
        );
    }
    let r = hypot(x + 1.0, y);
    let s = hypot(x - 1.0, y);
    let a = (r + s) * 0.5;
    let b = x / a;
    let bp = if b > 0.75 {
        if x <= 1.0 {
            let amx = (y * y / (r + (x + 1.0)) + (s + (1.0 - x))) * 0.5;
            x / ((a + x) * amx).sqrt()
        } else {
            let t = (1.0 / (r + (x + 1.0)) + 1.0 / (s + (x - 1.0))) * 0.5;
            x / y / ((a + x) * t).sqrt()
        }
    } else {
        -1.0
    };
    let v = if a < 1.5 {
        if x < 1.0 {
            let t = (1.0 / (r + (x + 1.0)) + 1.0 / (s + (1.0 - x))) * 0.5;
            let am1 = y * y * t;
            log1p(am1 + y * (t * (a + 1.0)).sqrt())
        } else {
            let am1 = (y * y / (r + (x + 1.0)) + (s + (x - 1.0))) * 0.5;
            log1p(am1 + (am1 * (a + 1.0)).sqrt())
        }
    } else {
        (a + ((a - 1.0) * (a + 1.0)).sqrt()).ln()
    };
    (b, bp, v)
}
