// SPDX-License-Identifier: MPL-2.0
//! cocos2d math types: `Vec2`, `Size`, `Rect`, `Quaternion` and the
//! column-major `Mat4` of cocos2d-x 3.x (`math/Mat4.cpp`), whose
//! translation lives in `m[12..15]`. Pre-3.0 releases use the 2D
//! `CCAffineTransform`; `Mat4::from_affine` embeds it the same way the 3.x
//! `CGAffineToGL` conversion does.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Vec2 = Vec2 { x: 0., y: 0. };
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn is_zero(self) -> bool {
        self.x == 0. && self.y == 0.
    }
    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn distance(self, other: Vec2) -> f32 {
        (self - other).length()
    }
}

impl std::ops::Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }
}
impl std::ops::Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }
}
impl std::ops::Mul<f32> for Vec2 {
    type Output = Vec2;
    fn mul(self, s: f32) -> Vec2 {
        Vec2::new(self.x * s, self.y * s)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const ZERO: Size = Size { width: 0., height: 0. };
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub origin: Vec2,
    pub size: Size,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { origin: Vec2::new(x, y), size: Size::new(w, h) }
    }
    pub fn min_x(&self) -> f32 {
        self.origin.x
    }
    pub fn max_x(&self) -> f32 {
        self.origin.x + self.size.width
    }
    pub fn min_y(&self) -> f32 {
        self.origin.y
    }
    pub fn max_y(&self) -> f32 {
        self.origin.y + self.size.height
    }
    /// `Rect::containsPoint`: closed on all four edges.
    pub fn contains_point(&self, p: Vec2) -> bool {
        p.x >= self.min_x() && p.x <= self.max_x() && p.y >= self.min_y() && p.y <= self.max_y()
    }
    /// `Rect::intersectsRect`.
    pub fn intersects(&self, r: &Rect) -> bool {
        !(self.max_x() < r.min_x() || r.max_x() < self.min_x() || self.max_y() < r.min_y() || r.max_y() < self.min_y())
    }
    /// `RectApplyTransform`: the bounding box of the transformed corners.
    pub fn apply(&self, m: &Mat4) -> Rect {
        let corners = [
            Vec2::new(self.min_x(), self.min_y()),
            Vec2::new(self.max_x(), self.min_y()),
            Vec2::new(self.min_x(), self.max_y()),
            Vec2::new(self.max_x(), self.max_y()),
        ]
        .map(|p| m.transform_point(p));
        let (mut lx, mut ly, mut hx, mut hy) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in corners {
            lx = lx.min(p.x);
            ly = ly.min(p.y);
            hx = hx.max(p.x);
            hy = hy.max(p.y);
        }
        Rect::new(lx, ly, hx - lx, hy - ly)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quaternion {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Default for Quaternion {
    fn default() -> Self {
        Self { x: 0., y: 0., z: 0., w: 1. }
    }
}

pub fn degrees_to_radians(d: f32) -> f32 {
    d * 0.017_453_292_5 // CC_DEGREES_TO_RADIANS uses (float)M_PI / 180
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat4 {
    pub m: [f32; 16],
}

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4 { m: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.] };

    pub fn translation(x: f32, y: f32, z: f32) -> Self {
        let mut t = Self::IDENTITY;
        t.m[12] = x;
        t.m[13] = y;
        t.m[14] = z;
        t
    }

    /// `Mat4::createRotation(const Quaternion&)`.
    pub fn rotation(q: Quaternion) -> Self {
        let (x2, y2, z2) = (q.x + q.x, q.y + q.y, q.z + q.z);
        let (xx2, yy2, zz2) = (q.x * x2, q.y * y2, q.z * z2);
        let (xy2, xz2, yz2) = (q.x * y2, q.x * z2, q.y * z2);
        let (wx2, wy2, wz2) = (q.w * x2, q.w * y2, q.w * z2);
        Mat4 {
            m: [
                1. - yy2 - zz2, xy2 + wz2, xz2 - wy2, 0.,
                xy2 - wz2, 1. - xx2 - zz2, yz2 + wx2, 0.,
                xz2 + wy2, yz2 - wx2, 1. - xx2 - yy2, 0.,
                0., 0., 0., 1.,
            ],
        }
    }

    /// The 3.x `CGAffineToGL` embedding of a 2D affine `[a b c d tx ty]`.
    pub fn from_affine([a, b, c, d, tx, ty]: [f32; 6]) -> Self {
        Mat4 { m: [a, b, 0., 0., c, d, 0., 0., 0., 0., 1., 0., tx, ty, 0., 1.] }
    }

    pub fn affine(&self) -> [f32; 6] {
        [self.m[0], self.m[1], self.m[4], self.m[5], self.m[12], self.m[13]]
    }

    pub fn transform_point(&self, p: Vec2) -> Vec2 {
        let m = &self.m;
        Vec2::new(m[0] * p.x + m[4] * p.y + m[12], m[1] * p.x + m[5] * p.y + m[13])
    }

    /// `Mat4::inverse`; a singular matrix yields identity as in `getInversed`.
    pub fn inverse(&self) -> Mat4 {
        let m = &self.m;
        let a0 = m[0] * m[5] - m[1] * m[4];
        let a1 = m[0] * m[6] - m[2] * m[4];
        let a2 = m[0] * m[7] - m[3] * m[4];
        let a3 = m[1] * m[6] - m[2] * m[5];
        let a4 = m[1] * m[7] - m[3] * m[5];
        let a5 = m[2] * m[7] - m[3] * m[6];
        let b0 = m[8] * m[13] - m[9] * m[12];
        let b1 = m[8] * m[14] - m[10] * m[12];
        let b2 = m[8] * m[15] - m[11] * m[12];
        let b3 = m[9] * m[14] - m[10] * m[13];
        let b4 = m[9] * m[15] - m[11] * m[13];
        let b5 = m[10] * m[15] - m[11] * m[14];
        let det = a0 * b5 - a1 * b4 + a2 * b3 + a3 * b2 - a4 * b1 + a5 * b0;
        if det.abs() <= 2e-37 {
            return Mat4::IDENTITY;
        }
        let r = [
            m[5] * b5 - m[6] * b4 + m[7] * b3,
            -m[1] * b5 + m[2] * b4 - m[3] * b3,
            m[13] * a5 - m[14] * a4 + m[15] * a3,
            -m[9] * a5 + m[10] * a4 - m[11] * a3,
            -m[4] * b5 + m[6] * b2 - m[7] * b1,
            m[0] * b5 - m[2] * b2 + m[3] * b1,
            -m[12] * a5 + m[14] * a2 - m[15] * a1,
            m[8] * a5 - m[10] * a2 + m[11] * a1,
            m[4] * b4 - m[5] * b2 + m[7] * b0,
            -m[0] * b4 + m[1] * b2 - m[3] * b0,
            m[12] * a4 - m[13] * a2 + m[15] * a0,
            -m[8] * a4 + m[9] * a2 - m[11] * a0,
            -m[4] * b3 + m[5] * b1 - m[6] * b0,
            m[0] * b3 - m[1] * b1 + m[2] * b0,
            -m[12] * a3 + m[13] * a1 - m[14] * a0,
            m[8] * a3 - m[9] * a1 + m[10] * a0,
        ];
        Mat4 { m: r.map(|v| v / det) }
    }
}

impl std::ops::Mul for Mat4 {
    type Output = Mat4;
    /// Column-major product `self * o` (`MathUtil::multiplyMatrix`).
    fn mul(self, o: Mat4) -> Mat4 {
        let (a, b) = (&self.m, &o.m);
        let mut r = [0f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                r[col * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[col * 4 + k]).sum();
            }
        }
        Mat4 { m: r }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_and_product_round_trip() {
        let m = Mat4::translation(10., 20., 0.) * Mat4::from_affine([2., 0.5, -0.25, 3., 0., 0.]);
        let p = Vec2::new(3., -4.);
        let q = m.inverse().transform_point(m.transform_point(p));
        assert!((q.x - p.x).abs() < 1e-4 && (q.y - p.y).abs() < 1e-4);
        assert_eq!(Rect::new(0., 0., 2., 2.).apply(&Mat4::translation(1., 1., 0.)), Rect::new(1., 1., 2., 2.));
    }
}
