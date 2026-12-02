// Runner protocol and character-class behavior adapted from dotnet/runtime v8.0.22.
// Copyright (c) .NET Foundation and Contributors. MIT: docs/REGEX_RUNNER_DEV20_LICENSE.txt.
//! The serialized UTF-16 character-class format consumed by generated runners.
//! Subtractions use an iterative walk so guest text cannot exhaust the host stack.
use super::*;

fn index() -> Error {
    managed(
        "System.IndexOutOfRangeException",
        "Regex character class index",
    )
}
fn at(text: &[u16], index: usize) -> Result<u16> {
    text.get(index).copied().ok_or_else(self::index)
}
fn whitespace(ch: u16) -> bool {
    matches!(ch, 0x9..=0xd | 0x20 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}
pub(super) fn word(ch: u16, ecma: bool) -> bool {
    if ecma {
        return matches!(ch, 48..=57 | 65..=90 | 97..=122 | 95 | 0x130);
    }
    matches!(ch, 0x200c | 0x200d)
        || matches!(
            text_primitives::unicode_category(u32::from(ch)),
            0..=5 | 8 | 18
        )
}
fn category(ch: u16, set: &[u16]) -> Result<bool> {
    let category = i32::from(text_primitives::unicode_category(u32::from(ch)));
    let mut i = 0;
    while i < set.len() {
        let current = i32::from(set[i] as i16);
        if current == 0 {
            i += 1;
            let first = i32::from(at(set, i)? as i16);
            let positive = first > 0;
            let mut result = !positive;
            loop {
                let current = i32::from(at(set, i)? as i16);
                if current == 0 {
                    break;
                }
                if positive {
                    result |= category == current - 1;
                } else {
                    result &= category != -1 - current;
                }
                i += 1;
            }
            if result {
                return Ok(true);
            }
        } else if current == 100 {
            if whitespace(ch) {
                return Ok(true);
            }
        } else if current == -100 {
            if !whitespace(ch) {
                return Ok(true);
            }
        } else if current > 0 {
            if category == current - 1 {
                return Ok(true);
            }
        } else if category != -1 - current {
            return Ok(true);
        }
        i += 1;
    }
    Ok(false)
}
pub(super) fn contains(vm: &mut Runtime, ch: u16, set: &[u16]) -> Result<bool> {
    let mut start = 0usize;
    let mut invert = false;
    loop {
        charge(vm, 1)?;
        let ranges = usize::from(at(set, start + 1)?);
        let categories = usize::from(at(set, start + 2)?);
        let begin = start + 3;
        let end = begin + ranges + categories;
        let mut low = begin;
        let mut high = begin + ranges;
        while low != high {
            let mid = (low + high) / 2;
            if ch < at(set, mid)? {
                high = mid;
            } else {
                low = mid + 1;
            }
        }
        let mut matched = low & 1 == start & 1;
        if !matched && categories != 0 {
            let segment = set
                .get(begin + ranges..end)
                .ok_or_else(|| range("Regex character class categories"))?;
            charge(vm, segment.len())?;
            matched = category(ch, segment)?;
        }
        if at(set, start)? == 1 {
            matched = !matched;
        }
        if !matched || set.len() <= end {
            return Ok(matched ^ invert);
        }
        invert = !invert;
        start = end;
    }
}
pub(super) fn old(vm: &mut Runtime, ch: u16, set: &[u16], categories: &[u16]) -> Result<bool> {
    let negate = set.starts_with(&[0, 0]);
    let ranges = if negate { &set[2..] } else { set };
    let count = 3usize
        .checked_add(ranges.len())
        .and_then(|n| n.checked_add(categories.len()))
        .ok_or_else(|| managed("System.OutOfMemoryException", "Regex character class"))?;
    vm.heap.check_string_allocation(count)?;
    charge(vm, count)?;
    let mut class = Vec::new();
    class
        .try_reserve_exact(count)
        .map_err(|_| managed("System.OutOfMemoryException", "Regex character class"))?;
    class.extend([
        u16::from(negate),
        ranges.len() as u16,
        categories.len() as u16,
    ]);
    class.extend_from_slice(ranges);
    class.extend_from_slice(categories);
    contains(vm, ch, &class)
}
