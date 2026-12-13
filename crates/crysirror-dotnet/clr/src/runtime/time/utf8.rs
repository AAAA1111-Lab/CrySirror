// SPDX-License-Identifier: MPL-2.0
//! Invariant, prefix-based UTF-8 date and duration formats. DateTimeOffset
//! stores local clock ticks plus signed minutes. RFC 1123 uses UTC for
//! DateTimeOffset and the supplied wall time for DateTime.
use super::*;
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
fn zone(offset: i32) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let n = offset.unsigned_abs();
    format!("{sign}{:02}:{:02}", n / 60, n % 60)
}
fn span_code(s: u8) -> Result<&'static str> {
    Ok(match s {
        0 | b'c' | b't' | b'T' => "c",
        b'G' => "G",
        b'g' => "g",
        _ => return Err(format_error()),
    })
}
pub(in crate::runtime) fn format(
    vm: &mut Runtime,
    name: &str,
    value: &Value,
    s: u8,
) -> VmResult<String> {
    if name == "System.TimeSpan" {
        return Ok(span_text(vm.timespan_ticks(value)?, span_code(s)?)?);
    }
    let dto = name == "System.DateTimeOffset";
    let (mut t, kind) = vm.time_value_parts(value)?;
    let off = vm.time_get(value, OFFSET)? as i32;
    if dto && matches!(s, b'R' | b'l') {
        t -= i64::from(off) * MINUTE
    }
    let (y, m, d) = date_parts(t)?;
    let clock = format!(
        "{:02}:{:02}:{:02}",
        t / HOUR % 24,
        t / MINUTE % 60,
        t / SECOND % 60
    );
    Ok(match s {
        0 if dto => format!("{m:02}/{d:02}/{y:04} {clock} {}", zone(off)),
        0 | b'G' => format!("{m:02}/{d:02}/{y:04} {clock}"),
        b'O' => {
            let suffix = if dto {
                zone(off)
            } else {
                match kind {
                    1 => "Z".to_owned(),
                    2 => zone(vm.local_offset_for_wall_prefer(t, off != 0)?),
                    _ => String::new(),
                }
            };
            format!("{y:04}-{m:02}-{d:02}T{clock}.{:07}{suffix}", t % SECOND)
        }
        b'R' | b'l' => {
            let mut r = format!(
                "{}, {d:02} {} {y:04} {clock} GMT",
                DAYS[(t / DAY % 7) as usize],
                MONTHS[m as usize - 1]
            );
            if s == b'l' {
                r.make_ascii_lowercase()
            }
            r
        }
        _ => return Err(format_error().into()),
    })
}

fn num(b: &[u8]) -> Option<i64> {
    if b.is_empty() {
        return None;
    }
    b.iter().try_fold(0i64, |a, c| {
        if c.is_ascii_digit() {
            a.checked_mul(10)?.checked_add((c - b'0') as i64)
        } else {
            None
        }
    })
}

fn duration(input: &[u8], fmt: &str) -> Option<(i64, usize)> {
    let start = input
        .iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count();
    let negative = input.get(start) == Some(&b'-');
    let begin = start + usize::from(negative);
    let end = begin
        + input[begin..]
            .iter()
            .take_while(|&&b| b.is_ascii_digit() || b == b'.' || b == b':')
            .count();
    let mut s = &input[begin..end];
    let mut has_fraction = false;
    let mut fraction = 0;
    let mut days = 0;
    let mut explicit = false;
    if let Some(i) = s.iter().rposition(|&b| b == b'.')
        && s[..i].contains(&b':')
    {
        has_fraction = true;
        let part = &s[i + 1..];
        if part.len() > 7 {
            return None;
        }
        fraction = num(part)? * 10i64.pow(7 - part.len() as u32);
        s = &s[..i];
    } else if fmt == "G" {
        return None;
    }
    if fmt == "c"
        && let Some(i) = s.iter().position(|&b| b == b'.')
    {
        days = num(&s[..i])?;
        explicit = true;
        s = &s[i + 1..];
    }
    let mut fields = [0i64; 4];
    let mut count = 0;
    for piece in s.split(|&c| c == b':') {
        *fields.get_mut(count)? = num(piece)?;
        count += 1;
    }
    let (h, m, sec) = match &fields[..count] {
        [d, h, m, sec] if fmt != "c" => {
            days = *d;
            (*h, *m, *sec)
        }
        _ if fmt == "G" => return None,
        [h, m, sec] => (*h, *m, *sec),
        _ if has_fraction => return None,
        [h, m] => (*h, *m, 0),
        [d] if !explicit => {
            days = *d;
            (0, 0, 0)
        }
        _ => return None,
    };
    if h >= 24 || m >= 60 || sec >= 60 {
        return None;
    }
    let ticks = i128::from(days) * i128::from(DAY)
        + i128::from(h * HOUR + m * MINUTE + sec * SECOND + fraction);
    Some((
        i64::try_from(if negative { -ticks } else { ticks }).ok()?,
        end,
    ))
}

fn date_clock(year: i64, month: i64, day: i64, b: &[u8]) -> Option<i64> {
    if b.len() != 8 || b[2] != b':' || b[5] != b':' {
        return None;
    }
    let (h, m, s) = (num(&b[..2])?, num(&b[3..5])?, num(&b[6..])?);
    if h >= 24 || m >= 60 || s >= 60 {
        return None;
    }
    Some(
        date_ticks(year as i32, month as i32, day as i32).ok()?
            + h * HOUR
            + m * MINUTE
            + s * SECOND,
    )
}

fn offset(b: &[u8]) -> Option<i32> {
    if b.len() < 6 || b[3] != b':' {
        return None;
    }
    let h = num(&b[1..3])?;
    let m = num(&b[4..6])?;
    if m >= 60 || h * 60 + m > 840 {
        return None;
    }
    Some(
        (h * 60 + m) as i32
            * match b[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            },
    )
}

// Return wall ticks, explicit offset (if present), DateTime kind and consumed count.
fn calendar(b: &[u8], s: u8, dto: bool) -> Option<(i64, Option<i32>, i32, usize)> {
    match s {
        0 | b'G' => {
            if b.len() < 19 || b[2] != b'/' || b[5] != b'/' || b[10] != b' ' {
                return None;
            }
            let t = date_clock(num(&b[6..10])?, num(&b[..2])?, num(&b[3..5])?, &b[11..19])?;
            if s == 0 && dto {
                if b.get(19) != Some(&b' ') {
                    return None;
                }
                Some((t, Some(offset(&b[20..])?), 0, 26))
            } else {
                Some((t, None, 0, 19))
            }
        }
        b'O' => {
            if b.len() < 27 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[19] != b'.' {
                return None;
            }
            let t = date_clock(num(&b[..4])?, num(&b[5..7])?, num(&b[8..10])?, &b[11..19])?
                + num(&b[20..27])?;
            match b.get(27) {
                Some(b'Z') => Some((t, Some(0), 1, 28)),
                Some(b'+' | b'-') => Some((t, Some(offset(&b[27..])?), 2, 33)),
                _ => Some((t, None, 0, 27)),
            }
        }
        b'R' | b'l' => {
            let eq = |a: &[u8], word: &str| {
                if s == b'l' {
                    a.iter()
                        .copied()
                        .eq(word.bytes().map(|c| c.to_ascii_lowercase()))
                } else {
                    a == word.as_bytes()
                }
            };
            if b.len() < 29
                || &b[3..5] != b", "
                || b[7] != b' '
                || b[11] != b' '
                || b[16] != b' '
                || !eq(&b[25..29], " GMT")
            {
                return None;
            }
            let m = MONTHS.iter().position(|month| eq(&b[8..11], month))? + 1;
            let t = date_clock(num(&b[12..16])?, m as i64, num(&b[5..7])?, &b[17..25])?;
            if !eq(&b[..3], DAYS[(t / DAY % 7) as usize]) {
                return None;
            }
            Some((t, Some(0), 0, 29))
        }
        _ => None,
    }
}
pub(in crate::runtime) fn parse(
    vm: &mut Runtime,
    name: &str,
    b: &[u8],
    s: u8,
) -> VmResult<Option<(Value, usize)>> {
    if name == "System.TimeSpan" {
        return Ok(duration(b, span_code(s)?).map(|(t, n)| (vm.time_value(name, t, 0, 0), n)));
    }
    if !matches!(s, 0 | b'G' | b'O' | b'R' | b'l') {
        return Err(format_error().into());
    }
    let dto = name == "System.DateTimeOffset";
    let Some((t, off, kind, n)) = calendar(b, s, dto) else {
        return Ok(None);
    };
    let offset = match off {
        Some(v) => v,
        None => vm.local_offset_for_wall(t)?,
    };
    let utc = t - i64::from(offset) * MINUTE;
    if !(0..=MAX_DATE).contains(&utc) {
        return Ok(None);
    }
    let value = if dto {
        vm.time_value(name, t, 0, offset)
    } else if kind == 2 {
        let (wall, _, ambiguous) = vm.local_from_utc(utc)?;
        vm.time_value(name, wall, kind, i32::from(ambiguous))
    } else {
        vm.time_value(name, t, kind, 0)
    };
    Ok(Some((value, n)))
}
