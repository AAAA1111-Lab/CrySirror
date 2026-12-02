//! Invariant JSON wire syntax with the runtime's actual local time-zone service.
use super::*;

fn digits(bytes: &[u8]) -> Option<i32> {
    if bytes.is_empty() {
        return None;
    }
    bytes.iter().try_fold(0i32, |number, digit| {
        if !digit.is_ascii_digit() {
            return None;
        }
        number
            .checked_mul(10)?
            .checked_add(i32::from(*digit - b'0'))
    })
}

fn date(text: &[u8]) -> Option<(i64, Option<i32>, bool)> {
    if !(10..=42).contains(&text.len()) || text[4] != b'-' || text[7] != b'-' {
        return None;
    }
    let mut ticks = date_ticks(
        digits(&text[..4])?,
        digits(&text[5..7])?,
        digits(&text[8..10])?,
    )
    .ok()?;
    if text.len() == 10 {
        return Some((ticks, None, false));
    }
    if text.len() < 16 || text[10] != b'T' || text[13] != b':' {
        return None;
    }
    let hour = digits(&text[11..13])?;
    let minute = digits(&text[14..16])?;
    if hour > 23 || minute > 59 {
        return None;
    }
    ticks += i64::from(hour) * HOUR + i64::from(minute) * MINUTE;
    let mut at = 16;
    if text.get(at) == Some(&b':') {
        if text.len() < 19 {
            return None;
        }
        let second = digits(&text[17..19])?;
        if second > 59 {
            return None;
        }
        ticks += i64::from(second) * SECOND;
        at = 19;
        if text.get(at) == Some(&b'.') {
            at += 1;
            let start = at;
            while text.get(at).is_some_and(u8::is_ascii_digit) {
                at += 1;
            }
            let count = at - start;
            if count > 16 {
                return None;
            }
            let precision = count.min(7);
            let fraction = if precision == 0 {
                0
            } else {
                digits(&text[start..start + precision])?
            };
            ticks += i64::from(fraction) * 10i64.pow((7 - precision) as u32);
        }
    }
    if at == text.len() {
        return Some((ticks, None, false));
    }
    if text[at] == b'Z' && at + 1 == text.len() {
        return Some((ticks, Some(0), true));
    }
    if !matches!(text[at], b'+' | b'-') {
        return None;
    }
    let sign = if text[at] == b'-' { -1 } else { 1 };
    let rest = &text[at + 1..];
    let hours = digits(rest.get(..2)?)?;
    let minutes = match rest.len() {
        2 => 0,
        5 if rest[2] == b':' => digits(&rest[3..5])?,
        _ => return None,
    };
    if hours > 14 || minutes > 59 || hours == 14 && minutes != 0 {
        return None;
    }
    let offset = sign * (hours * 60 + minutes);
    let utc = ticks.checked_sub(i64::from(offset) * MINUTE)?;
    if !(0..=MAX_DATE).contains(&utc) {
        return None;
    }
    Some((ticks, Some(offset), false))
}

fn duration_syntax(text: &str) -> bool {
    let bytes = text.strip_prefix('-').unwrap_or(text).as_bytes();
    let Some(colon) = bytes.iter().position(|byte| *byte == b':') else {
        return false;
    };
    if colon < 2 || bytes.len() < colon + 6 || bytes[colon + 3] != b':' {
        return false;
    }
    if colon != 2 {
        if colon < 4 || bytes[colon - 3] != b'.' || digits(&bytes[..colon - 3]).is_none() {
            return false;
        }
    }
    if digits(&bytes[colon - 2..colon]).is_none()
        || digits(&bytes[colon + 1..colon + 3]).is_none()
        || digits(&bytes[colon + 4..colon + 6]).is_none()
    {
        return false;
    }
    let suffix = &bytes[colon + 6..];
    suffix.is_empty()
        || suffix[0] == b'.' && (2..=8).contains(&suffix.len()) && digits(&suffix[1..]).is_some()
}

impl Runtime {
    pub(crate) fn json_time_text(&mut self, value: &Value) -> Result<Option<String>> {
        let Ok(record) = self.time_record(value) else {
            return Ok(None);
        };
        let name = self.base_type_name(&record.ty)?;
        let ticks = self.time_get(value, TICKS)?;
        if name == "System.TimeSpan" {
            return span_text(ticks, "c").map(Some);
        }
        let kind = self.time_get(value, KIND)? as i32;
        let offset = if name == "System.DateTimeOffset" {
            Some(self.time_get(value, OFFSET)? as i32)
        } else if kind == 2 {
            Some(self.local_offset_for_wall_prefer(ticks,
                self.time_get(value, OFFSET)? != 0)?)
        } else {
            None
        };
        let mut result = date_text(ticks, "O", kind, offset)?;
        // A round-trip string has exactly seven fractional digits. JSON trims
        // only the redundant trailing fraction, preserving the suffix verbatim.
        let suffix = result[27..].to_owned();
        result.truncate(27);
        while result.ends_with('0') {
            result.pop();
        }
        if result.ends_with('.') {
            result.pop();
        }
        result.push_str(&suffix);
        Ok(Some(result))
    }

    pub(crate) fn json_time_parse(&mut self, name: &str, input: &[u16]) -> Result<Option<Value>> {
        if !is_time_value(name) {
            return Ok(None);
        }
        if input.iter().any(|unit| *unit > 127) {
            return Ok(None);
        }
        let text: String = input.iter().map(|unit| *unit as u8 as char).collect();
        if name == "System.TimeSpan" {
            // JSON uses the invariant UTF-8 constant-format parser, not the
            // culture-aware TimeSpan.Parse grammar or whitespace trimming.
            if text.len() > 26 || !duration_syntax(&text) {
                return Ok(None);
            }
            return Ok(parse_span(&text, Some("c"))
                .ok()
                .map(|ticks| self.time_value(name, ticks, 0, 0)));
        }
        let Some((ticks, offset, zulu)) = date(text.as_bytes()) else {
            return Ok(None);
        };
        if name == "System.DateTime" {
            if let Some(minutes) = offset.filter(|_| !zulu) {
                let (wall, _, ambiguous) = self.local_from_utc(ticks - i64::from(minutes) * MINUTE)?;
                return Ok(Some(self.time_value(name, wall, 2, i32::from(ambiguous))));
            }
            return Ok(Some(self.time_value(name, ticks, i32::from(zulu), 0)));
        }
        let offset = match offset { Some(offset) => offset, None => self.local_offset_for_wall(ticks)? };
        if !(0..=MAX_DATE).contains(&(ticks - i64::from(offset) * MINUTE)) { return Ok(None); }
        Ok(Some(self.time_value(name, ticks, 0, offset)))
    }
}
