// SPDX-License-Identifier: MPL-2.0
//! `Unity.IntegerTime.RationalTime` arithmetic: a tick count at a rational
//! rate {long count, uint numerator, uint denominator}. Results are exact
//! where a 32-bit rate can hold them and otherwise fall back to the default
//! rate. How the player rounds inexact conversions is not verified; the
//! nearest tick is used.
use super::{Runtime, Shared, on, release2023};
use crate::native::{Engine, R, host, math::{boolean, deref, put}};
use crysirror_dotnet::clr::Value;

const TIME: &str = "Unity.IntegerTime.RationalTime";
const RATE: &str = "Unity.IntegerTime.RationalTime/TicksPerSecond";
const OPS: &str = "Unity.IntegerTime.RationalTimeExtensions";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rate(u32, u32);

const DEFAULT: Rate = Rate(release2023::RATIONAL_TICKS, 1);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Time(i64, Rate);

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 { a.max(1) } else { gcd(b, a % b) }
}

impl Rate {
    fn valid(self) -> bool {
        self.0 != 0 && self.1 != 0
    }

    fn simplified(num: u128, den: u128) -> Option<Self> {
        let g = gcd(num, den);
        let rate = Self(u32::try_from(num / g).ok()?, u32::try_from(den / g).ok()?);
        rate.valid().then_some(rate)
    }
}

/// `value / unit`, to the nearest integer, halves away from zero.
fn nearest(value: i128, unit: i128) -> Option<i64> {
    let half = unit / 2 * value.signum();
    i64::try_from((value + half) / unit).ok()
}

impl Time {
    fn valid(self) -> bool {
        self.1.valid()
    }

    fn at(self, rate: Rate) -> Option<Self> {
        let up = i128::from(self.1.1) * i128::from(rate.0);
        let down = i128::from(self.1.0) * i128::from(rate.1);
        let g = gcd(up.unsigned_abs(), down.unsigned_abs()) as i128;
        Some(Self(nearest(i128::from(self.0).checked_mul(up / g)?, down / g)?, rate))
    }

    /// Both times at the slowest rate holding either exactly.
    fn aligned(self, other: Self) -> Option<(Self, Self)> {
        let (a, b) = (self.1, other.1);
        if a == b {
            return Some((self, other));
        }
        let lcm = |a: u32, b: u32| u128::from(a) / gcd(a.into(), b.into()) * u128::from(b);
        let rate = Rate::simplified(lcm(a.0, b.0), gcd(a.1.into(), b.1.into())).unwrap_or(DEFAULT);
        Some((self.at(rate)?, other.at(rate)?))
    }

    fn sum(self, other: Self, sign: i64) -> Option<Self> {
        let (a, b) = self.aligned(other)?;
        Some(Self(a.0.checked_add(b.0.checked_mul(sign)?)?, a.1))
    }

    /// The product, or the quotient, of the two times in seconds.
    fn product(self, other: Self, divide: bool) -> Option<Self> {
        let seconds = |t: Self| (i128::from(t.0) * i128::from(t.1.1), i128::from(t.1.0));
        let (a, b) = (seconds(self), seconds(other));
        let b = if divide { (b.1 * b.0.signum(), b.0.abs()) } else { b };
        if b.1 == 0 {
            return None;
        }
        let reduce = |n: i128, d: i128| {
            let g = gcd(n.unsigned_abs(), d.unsigned_abs()) as i128;
            (n / g, d / g)
        };
        let ((n1, d1), (n2, d2)) = (reduce(a.0, b.1), reduce(b.0, a.1));
        let (n, d) = reduce(n1.checked_mul(n2)?, d1.checked_mul(d2)?);
        if let (Ok(count), Ok(ticks)) = (i64::try_from(n), u32::try_from(d)) {
            return Some(Self(count, Rate(ticks, 1)));
        }
        Some(Self(nearest(n.checked_mul(DEFAULT.0.into())?, d)?, DEFAULT))
    }

    fn seconds(self) -> f64 {
        self.0 as f64 * f64::from(self.1.1) / f64::from(self.1.0)
    }
}

fn record(e: &Engine, vm: &mut Runtime, ty: &str, v: &Value, size: usize) -> R<Vec<u8>> {
    let v = deref(vm, v)?;
    let ty = e.managed_type(vm, ty)?;
    let image = vm.native_value_image(&ty, &v)?;
    if image.len() != size { Err(host("RationalTime layout")) } else { Ok(image) }
}

fn rate_at(b: &[u8]) -> Rate {
    let word = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    Rate(word(0), word(4))
}

fn time(e: &Engine, vm: &mut Runtime, v: &Value) -> R<Time> {
    let b = record(e, vm, TIME, v, 16)?;
    Ok(Time(i64::from_le_bytes(b[..8].try_into().unwrap()), rate_at(&b[8..])))
}

fn rate(e: &Engine, vm: &mut Runtime, v: &Value) -> R<Rate> {
    Ok(rate_at(&record(e, vm, RATE, v, 8)?))
}

/// Unrepresentable results are the invalid time.
fn answer(e: &Engine, vm: &mut Runtime, out: &Value, t: Option<Time>) -> R<Option<Value>> {
    let t = t.unwrap_or(Time(0, Rate(0, 0)));
    let mut image = t.0.to_le_bytes().to_vec();
    image.extend(t.1.0.to_le_bytes());
    image.extend(t.1.1.to_le_bytes());
    let ty = e.managed_type(vm, TIME)?;
    let v = vm.native_value_from_image(&ty, &image)?;
    put(vm, out, v)?;
    Ok(None)
}

pub(super) fn install(vm: &mut Runtime, e: &Shared) {
    if !e.since(2022, 1) {
        return;
    }
    on(vm, e, TIME, &["FromDouble_Injected"], 3, true, |e, vm, a| {
        let seconds = a[0].as_f64()?;
        let rate = rate(e, vm, &a[1])?;
        let ticks = (seconds * f64::from(rate.0) / f64::from(rate.1)).round();
        let fits = rate.valid() && ticks.abs() < i64::MAX as f64;
        answer(e, vm, &a[2], fits.then_some(Time(ticks as i64, rate)))
    });
    on(vm, e, RATE, &["IsValid_Injected"], 1, true, |e, vm, a| Ok(boolean(rate(e, vm, &a[0])?.valid())));
    on(vm, e, OPS, &["IsValid_Injected"], 1, true, |e, vm, a| Ok(boolean(time(e, vm, &a[0])?.valid())));
    on(vm, e, OPS, &["ToDouble_Injected"], 1, true, |e, vm, a| {
        let t = time(e, vm, &a[0])?;
        Ok(Some(Value::F64(if t.valid() { t.seconds() } else { f64::NAN })))
    });
    on(vm, e, OPS, &["Convert_Injected"], 3, true, |e, vm, a| {
        let (t, r) = (time(e, vm, &a[0])?, rate(e, vm, &a[1])?);
        let t = if t.valid() && r.valid() { t.at(r) } else { None };
        answer(e, vm, &a[2], t)
    });
    type Op = fn(Time, Time) -> Option<Time>;
    let ops: [(&str, Op); 4] = [
        ("Add_Injected", |a, b| a.sum(b, 1)),
        ("Subtract_Injected", |a, b| a.sum(b, -1)),
        ("Multiply_Injected", |a, b| a.product(b, false)),
        ("Divide_Injected", |a, b| a.product(b, true)),
    ];
    for (name, op) in ops {
        on(vm, e, OPS, &[name], 3, true, move |e, vm, a| {
            let (l, r) = (time(e, vm, &a[0])?, time(e, vm, &a[1])?);
            let t = if l.valid() && r.valid() { op(l, r) } else { None };
            answer(e, vm, &a[2], t)
        });
    }
}

#[test]
fn rational_times_stay_exact_across_rates() {
    let film = Time(24, Rate(24, 1));
    let ntsc = Time(30, Rate(30_000, 1001));
    assert_eq!(film.at(DEFAULT), Some(Time(DEFAULT.0.into(), DEFAULT)));
    assert_eq!(film.sum(Time(30, Rate(30, 1)), 1).map(Time::seconds), Some(2.));
    let sum = film.sum(ntsc, -1).unwrap();
    assert!((sum.seconds() - (1. - 1.001)).abs() < 1e-12, "{sum:?}");
    assert_eq!(film.product(Time(5, Rate(2, 1)), false), Some(Time(5, Rate(2, 1))));
    assert_eq!(film.product(Time(-4, Rate(1, 1)), true), Some(Time(-1, Rate(4, 1))));
    assert_eq!(film.product(Time(0, Rate(1, 1)), true), None);
}
