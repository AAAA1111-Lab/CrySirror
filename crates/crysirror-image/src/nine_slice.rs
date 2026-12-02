// SPDX-License-Identifier: MPL-2.0
//! Nine-slice ("9-patch") partition of an image region for stretching to a
//! destination size: corners keep their size, edges stretch along one
//! axis and the centre along both. When the destination is smaller than
//! both caps of an axis, the caps shrink proportionally and the centre
//! disappears. Used by engine scalable sprites (cocos2d `Scale9Sprite`).

/// One slice: `src` and `dst` as `[x, y, width, height]`, both y-down from
/// the region's / destination's top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slice {
    pub src: [f32; 4],
    pub dst: [f32; 4],
}

/// The non-empty slices of a `size` region with insets `[left, top, right,
/// bottom]` stretched to `dest`, row by row from the top.
pub fn slices(size: [f32; 2], insets: [f32; 4], dest: [f32; 2]) -> Vec<Slice> {
    let [w, h] = size;
    let [l, t, r, b] = insets.map(|v| v.max(0.));
    let fit = |caps: f32, extent: f32| if caps > extent && caps > 0. { extent / caps } else { 1. };
    let (kx, ky) = (fit(l + r, dest[0]), fit(t + b, dest[1]));
    let cols = [(0., l, 0., l * kx), (l, w - l - r, l * kx, dest[0] - (l + r) * kx), (w - r, r, dest[0] - r * kx, r * kx)];
    let rows = [(0., t, 0., t * ky), (t, h - t - b, t * ky, dest[1] - (t + b) * ky), (h - b, b, dest[1] - b * ky, b * ky)];
    let mut out = Vec::with_capacity(9);
    for &(sy, sh, dy, dh) in &rows {
        for &(sx, sw, dx, dw) in &cols {
            if sw > 0. && sh > 0. && dw > 0. && dh > 0. {
                out.push(Slice { src: [sx, sy, sw, sh], dst: [dx, dy, dw, dh] });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_edges_and_centre_only() {
        let s = slices([30., 30.], [10., 10., 10., 10.], [100., 50.]);
        assert_eq!(s.len(), 9);
        assert_eq!(s[0], Slice { src: [0., 0., 10., 10.], dst: [0., 0., 10., 10.] });
        assert_eq!(s[4], Slice { src: [10., 10., 10., 10.], dst: [10., 10., 80., 30.] });
        assert_eq!(s[8], Slice { src: [20., 20., 10., 10.], dst: [90., 40., 10., 10.] });
    }

    #[test]
    fn shrinks_caps_below_their_size() {
        let s = slices([30., 30.], [10., 10., 10., 10.], [10., 30.]);
        assert!(s.iter().all(|x| x.dst[0] + x.dst[2] <= 10.0 + 1e-4));
        assert_eq!(s.len(), 6);
    }
}
