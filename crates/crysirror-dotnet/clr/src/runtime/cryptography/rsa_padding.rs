//! RFC 8017 encodings. Invalid decryption encodings share one failure result.
use super::super::digest::{Algorithm, Digest};
use super::{
    math::{Failure, Result, Work},
    Secret,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Encryption {
    Pkcs1,
    Oaep(Algorithm),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Signature {
    Pkcs1,
    Pss,
}

pub(super) fn hash(algorithm: Algorithm, data: &[u8], work: &mut Work) -> Result<Secret> {
    work.product(data.len().checked_add(64).ok_or(Failure::Budget)?, 8)?;
    let mut state = Digest::new(algorithm);
    state.update(data).map_err(|_| Failure::Invalid)?;
    Ok(Secret(state.finish().map_err(|_| Failure::Invalid)?))
}
fn xor_mask(algorithm: Algorithm, output: &mut [u8], seed: &[u8], work: &mut Work) -> Result<()> {
    let length = algorithm.output_len().ok_or(Failure::Invalid)?;
    let blocks = output.len().div_ceil(length);
    if blocks > u32::MAX as usize {
        return Err(Failure::Invalid);
    }
    for (i, chunk) in output.chunks_mut(length).enumerate() {
        work.charge(seed.len().checked_add(64).ok_or(Failure::Budget)?)?;
        let mut digest = Digest::new(algorithm);
        digest.update(seed).map_err(|_| Failure::Invalid)?;
        digest
            .update(&(i as u32).to_be_bytes())
            .map_err(|_| Failure::Invalid)?;
        let mask = Secret(digest.finish().map_err(|_| Failure::Invalid)?);
        for (a, b) in chunk.iter_mut().zip(&mask.0) {
            *a ^= b;
        }
    }
    Ok(())
}
pub(super) fn encrypt(
    padding: Encryption,
    message: &[u8],
    k: usize,
    work: &mut Work,
    random: &mut dyn FnMut(&mut [u8]) -> Result<()>,
) -> Result<Secret> {
    let mut encoded = Secret(work.bytes(k)?);
    match padding {
        Encryption::Pkcs1 => {
            if k < 11 || message.len() > k - 11 {
                return Err(Failure::Invalid);
            }
            encoded.0[1] = 2;
            let delimiter = k - message.len() - 1;
            random(&mut encoded.0[2..delimiter])?;
            for byte in &mut encoded.0[2..delimiter] {
                while *byte == 0 {
                    work.charge(1)?;
                    random(std::slice::from_mut(byte))?;
                }
            }
            encoded.0[delimiter + 1..].copy_from_slice(message);
        }
        Encryption::Oaep(algorithm) => {
            let h = algorithm.output_len().ok_or(Failure::Invalid)?;
            if k < 2 * h + 2 || message.len() > k - 2 * h - 2 {
                return Err(Failure::Invalid);
            }
            let label = hash(algorithm, &[], work)?;
            let (leading, db) = encoded.0.split_at_mut(h + 1);
            let seed = &mut leading[1..];
            random(seed)?;
            db[..h].copy_from_slice(&label.0);
            let delimiter = db.len() - message.len() - 1;
            db[delimiter] = 1;
            db[delimiter + 1..].copy_from_slice(message);
            xor_mask(algorithm, db, seed, work)?;
            xor_mask(algorithm, seed, db, work)?;
        }
    }
    Ok(encoded)
}
fn equal(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in a.iter().zip(b) {
        diff |= a ^ b;
    }
    diff == 0
}
pub(super) fn decrypt(padding: Encryption, mut encoded: Secret, work: &mut Work) -> Result<Secret> {
    let k = encoded.0.len();
    work.charge(k)?;
    let delimiter = match padding {
        Encryption::Pkcs1 => {
            if k < 11 {
                return Err(Failure::Invalid);
            }
            let mut bad = encoded.0[0] | (encoded.0[1] ^ 2);
            let mut seeking = 1usize;
            let mut index = 0usize;
            for i in 2..k {
                let zero = usize::from(encoded.0[i] == 0);
                let take = seeking & zero;
                let mask = take.wrapping_neg();
                index = (index & !mask) | (i & mask);
                seeking &= zero ^ 1;
            }
            bad |= u8::from(seeking != 0 || index < 10);
            if bad != 0 {
                return Err(Failure::Invalid);
            }
            index
        }
        Encryption::Oaep(algorithm) => {
            let h = algorithm.output_len().ok_or(Failure::Invalid)?;
            if k < 2 * h + 2 {
                return Err(Failure::Invalid);
            }
            let label = hash(algorithm, &[], work)?;
            let mut bad = encoded.0[0];
            let (leading, db) = encoded.0.split_at_mut(h + 1);
            let seed = &mut leading[1..];
            xor_mask(algorithm, seed, db, work)?;
            xor_mask(algorithm, db, seed, work)?;
            for (a, b) in db[..h].iter().zip(&label.0) {
                bad |= a ^ b;
            }
            let mut seeking = 1usize;
            let mut index = 0usize;
            for i in h..db.len() {
                let zero = usize::from(db[i] == 0);
                let one = usize::from(db[i] == 1);
                let take = seeking & one;
                let mask = take.wrapping_neg();
                index = (index & !mask) | (i & mask);
                bad |= (seeking & ((zero | one) ^ 1)) as u8;
                seeking &= one ^ 1;
            }
            bad |= seeking as u8;
            if bad != 0 {
                return Err(Failure::Invalid);
            }
            h + 1 + index
        }
    };
    let data = &encoded.0[delimiter + 1..];
    let mut out = Secret(work.bytes(data.len())?);
    out.0.copy_from_slice(data);
    Ok(out)
}
fn digest_info(algorithm: Algorithm) -> Result<&'static [u8]> {
    Ok(match algorithm {
        Algorithm::Md5 => &[
            0x30, 0x20, 0x30, 0x0c, 0x06, 0x08, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02, 0x05,
            0x05, 0x00, 0x04, 0x10,
        ],
        Algorithm::Sha1 => &[
            0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04,
            0x14,
        ],
        Algorithm::Sha256 => &[
            0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x01, 0x05, 0x00, 0x04, 0x20,
        ],
        Algorithm::Sha384 => &[
            0x30, 0x41, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x02, 0x05, 0x00, 0x04, 0x30,
        ],
        Algorithm::Sha512 => &[
            0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02,
            0x03, 0x05, 0x00, 0x04, 0x40,
        ],
        _ => return Err(Failure::Invalid),
    })
}
pub(super) fn sign(
    padding: Signature,
    algorithm: Algorithm,
    message_hash: &[u8],
    modulus_bits: usize,
    work: &mut Work,
    random: &mut dyn FnMut(&mut [u8]) -> Result<()>,
) -> Result<Secret> {
    let h = algorithm.output_len().ok_or(Failure::Invalid)?;
    if message_hash.len() != h {
        return Err(Failure::Invalid);
    }
    match padding {
        Signature::Pkcs1 => {
            let info = digest_info(algorithm)?;
            let k = modulus_bits.div_ceil(8);
            if k < info.len() + h + 11 {
                return Err(Failure::Invalid);
            }
            let mut out = Secret(work.bytes(k)?);
            out.0[1] = 1;
            let start = k - info.len() - h;
            out.0[2..start - 1].fill(0xff);
            out.0[start..start + info.len()].copy_from_slice(info);
            out.0[k - h..].copy_from_slice(message_hash);
            Ok(out)
        }
        Signature::Pss => {
            let bits = modulus_bits.checked_sub(1).ok_or(Failure::Invalid)?;
            let len = bits.div_ceil(8);
            if len < 2 * h + 2 {
                return Err(Failure::Invalid);
            }
            let mut out = Secret(work.bytes(len)?);
            let mut salt = Secret(work.bytes(h)?);
            random(&mut salt.0)?;
            let mut m = Secret(work.bytes(8 + 2 * h)?);
            m.0[8..8 + h].copy_from_slice(message_hash);
            m.0[8 + h..].copy_from_slice(&salt.0);
            let digest = hash(algorithm, &m.0, work)?;
            let db_len = len - h - 1;
            out.0[db_len - h - 1] = 1;
            out.0[db_len - h..db_len].copy_from_slice(&salt.0);
            xor_mask(algorithm, &mut out.0[..db_len], &digest.0, work)?;
            out.0[0] &= 0xff >> (len * 8 - bits);
            out.0[db_len..len - 1].copy_from_slice(&digest.0);
            out.0[len - 1] = 0xbc;
            Ok(out)
        }
    }
}
pub(super) fn verify(
    padding: Signature,
    algorithm: Algorithm,
    message_hash: &[u8],
    encoded: &[u8],
    modulus_bits: usize,
    work: &mut Work,
) -> Result<bool> {
    let h = algorithm.output_len().ok_or(Failure::Invalid)?;
    if message_hash.len() != h {
        return Ok(false);
    }
    match padding {
        Signature::Pkcs1 => {
            let expected = sign(
                padding,
                algorithm,
                message_hash,
                modulus_bits,
                work,
                &mut |_| Err(Failure::Invalid),
            )?;
            Ok(equal(&expected.0, encoded))
        }
        Signature::Pss => {
            let bits = modulus_bits.checked_sub(1).ok_or(Failure::Invalid)?;
            let len = bits.div_ceil(8);
            if len < 2 * h + 2 || encoded.len() < len {
                return Ok(false);
            }
            let extra = encoded.len() - len;
            let mut bad = encoded[..extra].iter().fold(0u8, |x, b| x | b);
            let encoded = &encoded[extra..];
            bad |= encoded[len - 1] ^ 0xbc;
            let unused = len * 8 - bits;
            bad |= encoded[0] & !(0xff >> unused);
            let db_len = len - h - 1;
            let digest = &encoded[db_len..len - 1];
            let mut db = Secret(work.bytes(db_len)?);
            db.0.copy_from_slice(&encoded[..db_len]);
            xor_mask(algorithm, &mut db.0, digest, work)?;
            db.0[0] &= 0xff >> unused;
            for b in &db.0[..db_len - h - 1] {
                bad |= b;
            }
            bad |= db.0[db_len - h - 1] ^ 1;
            let mut m = Secret(work.bytes(8 + 2 * h)?);
            m.0[8..8 + h].copy_from_slice(message_hash);
            m.0[8 + h..].copy_from_slice(&db.0[db_len - h..]);
            let expected = hash(algorithm, &m.0, work)?;
            for (a, b) in expected.0.iter().zip(digest) {
                bad |= a ^ b;
            }
            Ok(bad == 0)
        }
    }
}
