// Fixed official CoreCLR 8.0.22 DigitShapes locale metadata.
// Metadata SHA256: d75503a9bf4305ec6e659a39deb71b73398b742649964d56dd168f0dc7e04e96
// Unicode 15 decimal digits; license retained in validation/dev13/globalization-sources/.
// UnicodeData SHA256: 806e9aed65037197f1ec85e12be6e8cd870fc5608b4de0fffd990f689f376a73
// Regenerate with tools/generate-dev33-number-data.py.
pub(super) fn digit_substitution(name: &str) -> i32 {
    match name {
        "ar" | "ar-001" | "ar-AE" | "ar-BH" | "ar-DJ" | "ar-EG" | "ar-ER" | "ar-IL" | "ar-IQ" | "ar-JO" | "ar-KM" | "ar-KW" | "ar-LB" | "ar-MR" | "ar-OM" | "ar-PS" | "ar-QA" | "ar-SA" | "ar-SD" | "ar-SO" | "ar-SS" | "ar-SY" | "ar-TD" | "ar-YE" | "fa" | "fa-IR" | "ku" => 0,
        "dz" | "dz-BT" | "km" | "km-KH" | "ks" | "ks-Arab" | "ks-Arab-IN" | "lrc" | "lrc-IQ" | "lrc-IR" | "my" | "my-MM" | "mzn" | "mzn-IR" | "ne-IN" | "nqo" | "nqo-GN" | "pa-Arab" | "pa-Arab-PK" | "ps" | "ps-AF" | "sd" | "sd-Arab" | "sd-Arab-PK" | "ur-IN" | "uz-Arab" | "uz-Arab-AF" => 2,
        _ => 1,
    }
}
pub(super) fn decimal_digit(point: u32) -> i32 {
    const ZERO: &[u32] = &[
        0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6,
        0xc66, 0xce6, 0xd66, 0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0,
        0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90, 0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620,
        0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0, 0xff10, 0x104a0, 0x10d30, 0x11066,
        0x110f0, 0x11136, 0x111d0, 0x112f0, 0x11450, 0x114d0, 0x11650, 0x116c0, 0x11730, 0x118e0,
        0x11950, 0x11c50, 0x11d50, 0x11da0, 0x11f50, 0x16a60, 0x16ac0, 0x16b50, 0x1d7ce, 0x1d7d8,
        0x1d7e2, 0x1d7ec, 0x1d7f6, 0x1e140, 0x1e2f0, 0x1e4f0, 0x1e950, 0x1fbf0,
    ];
    ZERO.iter().find(|&&n| point >= n && point <= n + 9)
        .map(|&n| (point - n) as i32).unwrap_or(-1)
}
