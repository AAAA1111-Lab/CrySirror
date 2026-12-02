//! CoreCLR 8 supplementary ordinal casing uses its bundled Unicode 15.0 table,
//! while normal culture casing uses the host ICU version. Derived from Unicode
//! 15.0.0 UnicodeData.txt; source hash and Unicode license are preserved under
//! validation/dev13/globalization-sources/ (UNICODE-LICENSE.txt).
pub(super) fn upper(point: u32) -> u32 {
    const RANGES: &[(u32, u32, i32)] = &[
        (0x10428, 0x1044f, -40),
        (0x104d8, 0x104fb, -40),
        (0x10597, 0x105a1, -39),
        (0x105a3, 0x105b1, -39),
        (0x105b3, 0x105b9, -39),
        (0x105bb, 0x105bc, -39),
        (0x10cc0, 0x10cf2, -64),
        (0x118c0, 0x118df, -32),
        (0x16e60, 0x16e7f, -32),
        (0x1e922, 0x1e943, -34),
    ];
    RANGES
        .iter()
        .find(|&&(start, end, _)| point >= start && point <= end)
        .map(|&(_, _, offset)| (point as i64 + i64::from(offset)) as u32)
        .unwrap_or(point)
}
