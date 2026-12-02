//! Bounded DER codecs for two-prime PKCS#1, SubjectPublicKeyInfo and PKCS#8.
use super::{
    math::{Failure, Result, Work},
    Parameters, Secret,
};
const RSA_OID: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
#[derive(Clone, Copy, Debug)]
pub(super) enum Format {
    Public,
    Private,
    Spki,
    Pkcs8,
}
// A two-prime key within the supported 16,384-bit ceiling fits comfortably
// inside this bound. Trailing input is excluded before making a host copy.
const MAX_KEY_DER: usize = 32 * 1024;
pub(super) fn object_length(prefix: &[u8], source_length: usize) -> Result<usize> {
    if prefix.first() != Some(&0x30) {
        return Err(Failure::Invalid);
    }
    let first = *prefix.get(1).ok_or(Failure::Invalid)?;
    let (header, length) = if first < 128 {
        (2, first as usize)
    } else {
        let count = (first & 127) as usize;
        if count == 0 || count > std::mem::size_of::<usize>() || prefix.get(2) == Some(&0) {
            return Err(Failure::Invalid);
        }
        let mut length = 0usize;
        for i in 0..count {
            length = length
                .checked_mul(256)
                .and_then(|v| prefix.get(2 + i).and_then(|b| v.checked_add(*b as usize)))
                .ok_or(Failure::Invalid)?;
        }
        if length < 128 {
            return Err(Failure::Invalid);
        }
        (2 + count, length)
    };
    let total = header.checked_add(length).ok_or(Failure::Invalid)?;
    if total > source_length || total > MAX_KEY_DER {
        return Err(Failure::Invalid);
    }
    Ok(total)
}
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }
    fn item(&mut self, tag: u8) -> Result<&'a [u8]> {
        if self.data.get(self.at) != Some(&tag) {
            return Err(Failure::Invalid);
        }
        self.at += 1;
        let first = *self.data.get(self.at).ok_or(Failure::Invalid)?;
        self.at += 1;
        let len = if first < 128 {
            first as usize
        } else {
            let n = (first & 127) as usize;
            if n == 0 || n > std::mem::size_of::<usize>() || self.data.get(self.at) == Some(&0) {
                return Err(Failure::Invalid);
            }
            let mut len = 0usize;
            for _ in 0..n {
                len = len
                    .checked_mul(256)
                    .and_then(|v| {
                        self.data
                            .get(self.at)
                            .and_then(|b| v.checked_add(*b as usize))
                    })
                    .ok_or(Failure::Invalid)?;
                self.at += 1;
            }
            if len < 128 {
                return Err(Failure::Invalid);
            }
            len
        };
        let end = self.at.checked_add(len).ok_or(Failure::Invalid)?;
        let value = self.data.get(self.at..end).ok_or(Failure::Invalid)?;
        self.at = end;
        Ok(value)
    }
    fn done(&self) -> Result<()> {
        if self.at == self.data.len() {
            Ok(())
        } else {
            Err(Failure::Invalid)
        }
    }
    fn integer(&mut self, work: &mut Work) -> Result<Secret> {
        let value = self.item(2)?;
        if value.is_empty()
            || value[0] & 128 != 0
            || value.len() > 1 && value[0] == 0 && value[1] & 128 == 0
        {
            return Err(Failure::Invalid);
        }
        let value = if value.len() > 1 && value[0] == 0 {
            &value[1..]
        } else {
            value
        };
        if value.len() > 2048 {
            return Err(Failure::Invalid);
        }
        let mut out = Secret(work.bytes(value.len())?);
        out.0.copy_from_slice(value);
        Ok(out)
    }
}
fn algorithm(data: &[u8]) -> Result<()> {
    let mut r = Reader::new(data);
    if r.item(6)? != RSA_OID {
        return Err(Failure::Invalid);
    }
    if r.at < r.data.len() && !r.item(5)?.is_empty() {
        return Err(Failure::Invalid);
    }
    r.done()
}
fn key(data: &[u8], private: bool, work: &mut Work) -> Result<Parameters> {
    let mut outer = Reader::new(data);
    let seq = outer.item(0x30)?;
    outer.done()?;
    let mut r = Reader::new(seq);
    let mut p = Parameters::empty();
    if private && r.item(2)? != [0] {
        return Err(Failure::Invalid);
    }
    for i in 0..if private { 8 } else { 2 } {
        p.0[i] = Some(r.integer(work)?);
    }
    r.done()?;
    Ok(p)
}
pub(super) fn decode(data: &[u8], format: Format, work: &mut Work) -> Result<(Parameters, usize)> {
    work.charge(data.len())?;
    let mut outer = Reader::new(data);
    let body = outer.item(0x30)?;
    let consumed = outer.at;
    let p = match format {
        Format::Public => key(&data[..consumed], false, work)?,
        Format::Private => key(&data[..consumed], true, work)?,
        Format::Spki => {
            let mut r = Reader::new(body);
            algorithm(r.item(0x30)?)?;
            let bits = r.item(3)?;
            if bits.first() != Some(&0) {
                return Err(Failure::Invalid);
            }
            let p = key(&bits[1..], false, work)?;
            r.done()?;
            p
        }
        Format::Pkcs8 => {
            let mut r = Reader::new(body);
            if r.item(2)? != [0] {
                return Err(Failure::Invalid);
            }
            algorithm(r.item(0x30)?)?;
            let p = key(r.item(4)?, true, work)?;
            if r.at < r.data.len() {
                r.item(0xa0)?;
            }
            r.done()?;
            p
        }
    };
    Ok((p, consumed))
}
fn tlv(tag: u8, data: &[u8], work: &mut Work) -> Result<Secret> {
    let length = data.len();
    let n = if length < 128 {
        0
    } else {
        ((usize::BITS - length.leading_zeros()) as usize).div_ceil(8)
    };
    let total = length.checked_add(n + 2).ok_or(Failure::Allocation)?;
    let mut out = Secret(work.bytes(total)?);
    out.0[0] = tag;
    if n == 0 {
        out.0[1] = length as u8;
    } else {
        out.0[1] = 0x80 | n as u8;
        for i in 0..n {
            out.0[2 + i] = (length >> ((n - 1 - i) * 8)) as u8;
        }
    }
    out.0[n + 2..].copy_from_slice(data);
    Ok(out)
}
fn join(values: &[Secret], work: &mut Work) -> Result<Secret> {
    let n = values.iter().try_fold(0usize, |n, v| {
        n.checked_add(v.0.len()).ok_or(Failure::Allocation)
    })?;
    let mut out = Secret(work.bytes(n)?);
    let mut at = 0;
    for value in values {
        out.0[at..at + value.0.len()].copy_from_slice(&value.0);
        at += value.0.len();
    }
    Ok(out)
}
fn sequence(values: &[Secret], work: &mut Work) -> Result<Secret> {
    let body = join(values, work)?;
    tlv(0x30, &body.0, work)
}
fn integer(value: &[u8], work: &mut Work) -> Result<Secret> {
    let offset = value
        .iter()
        .position(|b| *b != 0)
        .unwrap_or(value.len().saturating_sub(1));
    let value = &value[offset..];
    if value.is_empty() {
        return tlv(2, &[0], work);
    }
    if value[0] & 128 == 0 {
        return tlv(2, value, work);
    }
    let mut positive = Secret(work.bytes(value.len() + 1)?);
    positive.0[1..].copy_from_slice(value);
    tlv(2, &positive.0, work)
}
pub(super) fn encode(p: &Parameters, format: Format, work: &mut Work) -> Result<Secret> {
    let private = matches!(format, Format::Private | Format::Pkcs8);
    let mut parts = Vec::new();
    if private {
        parts.push(tlv(2, &[0], work)?);
    }
    for i in 0..if private { 8 } else { 2 } {
        parts.push(integer(&p.0[i].as_ref().ok_or(Failure::Invalid)?.0, work)?);
    }
    let key = sequence(&parts, work)?;
    match format {
        Format::Public | Format::Private => Ok(key),
        Format::Spki | Format::Pkcs8 => {
            let alg = sequence(&[tlv(6, RSA_OID, work)?, tlv(5, &[], work)?], work)?;
            if private {
                sequence(&[tlv(2, &[0], work)?, alg, tlv(4, &key.0, work)?], work)
            } else {
                let mut bitstring = Secret(work.bytes(key.0.len() + 1)?);
                bitstring.0[1..].copy_from_slice(&key.0);
                sequence(&[alg, tlv(3, &bitstring.0, work)?], work)
            }
        }
    }
}
