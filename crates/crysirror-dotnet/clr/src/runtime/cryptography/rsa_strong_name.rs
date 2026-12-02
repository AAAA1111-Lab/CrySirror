//! Crate-private PE signature bridge. Only public-key arithmetic is performed.
//! Reuses the managed implementation's bounded arithmetic and streaming hash.
use super::super::digest::{Algorithm, Digest};
use super::{math, padding};
use crate::{Error, Result};

pub(crate) fn strong_name_sha1(parts: &[&[u8]]) -> Result<[u8; 20]> {
    let mut state = Digest::new(Algorithm::Sha1);
    for part in parts {
        state.update(part).map_err(|error| Error::BadImage(error.to_string()))?;
    }
    state.finish().map_err(|error| Error::BadImage(error.to_string()))?
        .try_into().map_err(|_| Error::BadImage("strong-name SHA-1 output length".into()))
}

pub(crate) fn strong_name_rsa_sha1(
    modulus_be: &[u8], exponent: u32, signature_be: &[u8], hash: &[u8; 20],
    max_work: u64,
) -> Result<(bool, u64)> {
    let mut work = math::Work::new(Some(max_work));
    let result = (|| {
        if !(64..=2048).contains(&modulus_be.len()) || modulus_be.len() != signature_be.len() {
            return Ok(false);
        }
        let key = math::Key {
            n: math::Nat::from_be(modulus_be, &mut work)?,
            e: math::Nat::from_be(&exponent.to_be_bytes(), &mut work)?,
            d: None, p: None, q: None, dp: None, dq: None, qi: None,
        };
        key.validate(&mut work)?;
        let input = math::Nat::from_be(signature_be, &mut work)?;
        let encoded = key.public(&input, &mut work)?.to_be(modulus_be.len(), &mut work)?;
        padding::verify(padding::Signature::Pkcs1, Algorithm::Sha1, hash, &encoded,
                        key.n.bits(), &mut work)
    })();
    match result {
        Ok(valid) => Ok((valid, work.used)),
        Err(math::Failure::Invalid) => Ok((false, work.used)),
        Err(math::Failure::Allocation) => Err(Error::ResourceLimit("strong-name RSA scratch allocation failed".into())),
        Err(math::Failure::Budget) => Err(Error::ResourceLimit("strong-name RSA verification work budget exhausted".into())),
        Err(math::Failure::Entropy) => Err(Error::BadImage("unexpected entropy request during public verification".into())),
    }
}
