use super::*;

pub(super) fn utf16(point: u32) -> Vec<u16> {
    if point < 0x10000 {
        vec![point as u16]
    } else {
        let value = point - 0x10000;
        vec![
            0xd800 + (value >> 10) as u16,
            0xdc00 + (value & 1023) as u16,
        ]
    }
}
pub(super) fn utf8(point: u32) -> Vec<u8> {
    if point < 0x80 {
        vec![point as u8]
    } else if point < 0x800 {
        vec![0xc0 | (point >> 6) as u8, 0x80 | (point & 63) as u8]
    } else if point < 0x10000 {
        vec![
            0xe0 | (point >> 12) as u8,
            0x80 | ((point >> 6) & 63) as u8,
            0x80 | (point & 63) as u8,
        ]
    } else {
        vec![
            0xf0 | (point >> 18) as u8,
            0x80 | ((point >> 12) & 63) as u8,
            0x80 | ((point >> 6) & 63) as u8,
            0x80 | (point & 63) as u8,
        ]
    }
}
// (OperationStatus, scalar, consumed). Invalid and incomplete prefixes always
// return U+FFFD; consumption follows the maximal valid prefix of a scalar.
pub(super) fn decode_utf8(bytes: &[u8]) -> (i32, u32, usize) {
    let Some(&a) = bytes.first() else {
        return (2, 0xfffd, 0);
    };
    if a < 0x80 {
        return (0, u32::from(a), 1);
    }
    let width = match a {
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return (3, 0xfffd, 1),
    };
    let mut point = u32::from(a & ((1 << (7 - width)) - 1));
    for i in 1..width {
        let Some(&b) = bytes.get(i) else {
            return (2, 0xfffd, i);
        };
        if !(0x80..=0xbf).contains(&b)
            || i == 1
                && (a == 0xe0 && b < 0xa0
                    || a == 0xed && b >= 0xa0
                    || a == 0xf0 && b < 0x90
                    || a == 0xf4 && b >= 0x90)
        {
            return (3, 0xfffd, i);
        }
        point = (point << 6) | u32::from(b & 63);
    }
    (0, point, width)
}
pub(super) fn decode_last_utf8(bytes: &[u8]) -> (i32, u32, usize) {
    let Some(&last) = bytes.last() else {
        return (2, 0xfffd, 0);
    };
    if last < 0x80 {
        return (0, u32::from(last), 1);
    }
    if last & 0x40 != 0 {
        return decode_utf8(&[last]);
    }
    for distance in 2..=4 {
        let Some(index) = bytes.len().checked_sub(distance) else {
            break;
        };
        if bytes[index] & 0xc0 != 0x80 {
            let result = decode_utf8(&bytes[index..]);
            return if result.2 == distance {
                result
            } else {
                (3, 0xfffd, 1)
            };
        }
    }
    (3, 0xfffd, 1)
}
pub(super) fn decode_utf16(units: &[u16], last: bool) -> (i32, u32, usize) {
    if units.is_empty() {
        return (2, 0xfffd, 0);
    }
    if last {
        let end = units[units.len() - 1];
        if low(end) {
            if units.len() > 1 {
                if let Some(p) = pair(units[units.len() - 2], end) {
                    return (0, p, 2);
                }
            }
            (3, 0xfffd, 1)
        } else if high(end) {
            (2, 0xfffd, 1)
        } else {
            (0, u32::from(end), 1)
        }
    } else {
        let first = units[0];
        if high(first) {
            if units.len() == 1 {
                return (2, 0xfffd, 1);
            }
            pair(first, units[1])
                .map(|p| (0, p, 2))
                .unwrap_or((3, 0xfffd, 1))
        } else if low(first) {
            (3, 0xfffd, 1)
        } else {
            (0, u32::from(first), 1)
        }
    }
}

impl Runtime {
    pub(super) fn text_span_output(&self, value: &Value, expected: &TypeHandle) -> Result<()> {
        let Value::ByRef(address) = value else {
            return Err(invalid(
                "text primitive out argument is not a managed reference",
            ));
        };
        self.validate_memory_view_output(address, Some(expected))
    }

    pub(super) fn text_span(&self, value: &Value, element: u32, writable: bool) -> Result<usize> {
        let (ty, _, _, length) = self.span_parts(value)?;
        if ty.generic_args != [TypeHandle::builtin(element)]
            || self.base_type_name(&ty)?
                != if writable {
                    "System.Span`1"
                } else {
                    "System.ReadOnlySpan`1"
                }
        {
            return Err(invalid("incorrect text span type"));
        }
        self.span_validate(value)?;
        Ok(length as usize)
    }
    pub(super) fn text_span_read(
        &self,
        value: &Value,
        element: u32,
        last: bool,
    ) -> Result<Vec<u32>> {
        let length = self.text_span(value, element, false)?;
        let count = length.min(if element == 3 { 2 } else { 4 });
        let start = if last { length - count } else { 0 };
        (start..start + count)
            .map(|index| {
                let address = self.span_element_address(value, index as i32)?;
                self.read_byref(&address)?.as_i32().map(|unit| unit as u32)
            })
            .collect()
    }
    pub(super) fn text_span_write(
        &mut self,
        value: &Value,
        element: u32,
        units: &[u32],
    ) -> Result<bool> {
        let length = self.text_span(value, element, true)?;
        if length < units.len() {
            return Ok(false);
        }
        let values = units
            .iter()
            .map(|unit| Value::I32(*unit as i32))
            .collect::<Vec<_>>();
        self.span_write_values(value, 0, &values)?;
        Ok(true)
    }
}
