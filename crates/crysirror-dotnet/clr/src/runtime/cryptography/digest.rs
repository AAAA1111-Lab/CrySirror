//! Allocation-bounded, portable streaming digest primitives.
//!
//! The serialized state is an explicitly versioned byte format. It never contains
//! Rust layout, host pointers, native endianness, or an address into input memory.

#[path = "digest/keccak.rs"]
mod keccak;
#[path = "digest/md5.rs"]
mod md5;
#[path = "digest/sha1.rs"]
mod sha1;
#[path = "digest/sha2.rs"]
mod sha2;

use std::fmt;

pub(super) const ENCODED_LEN: usize = 400;
pub(super) const HMAC_ENCODED_LEN: usize = ENCODED_LEN * 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum Algorithm {
    Md5 = 1,
    Sha1 = 2,
    Sha256 = 3,
    Sha384 = 4,
    Sha512 = 5,
    Sha3_256 = 6,
    Sha3_384 = 7,
    Sha3_512 = 8,
    Shake128 = 9,
    Shake256 = 10,
}

impl Algorithm {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        let names = [
            (Self::Md5, "MD5", "MD5"),
            (Self::Sha1, "SHA1", "SHA-1"),
            (Self::Sha256, "SHA256", "SHA-256"),
            (Self::Sha384, "SHA384", "SHA-384"),
            (Self::Sha512, "SHA512", "SHA-512"),
            (Self::Sha3_256, "SHA3-256", "SHA3_256"),
            (Self::Sha3_384, "SHA3-384", "SHA3_384"),
            (Self::Sha3_512, "SHA3-512", "SHA3_512"),
            (Self::Shake128, "SHAKE128", "SHAKE-128"),
            (Self::Shake256, "SHAKE256", "SHAKE-256"),
        ];
        names.into_iter().find_map(|(algorithm, a, b)| {
            (name.eq_ignore_ascii_case(a) || name.eq_ignore_ascii_case(b))
                .then_some(algorithm)
        })
    }

    fn from_id(id: u8) -> Option<Self> {
        Some(match id {
            1 => Self::Md5,
            2 => Self::Sha1,
            3 => Self::Sha256,
            4 => Self::Sha384,
            5 => Self::Sha512,
            6 => Self::Sha3_256,
            7 => Self::Sha3_384,
            8 => Self::Sha3_512,
            9 => Self::Shake128,
            10 => Self::Shake256,
            _ => return None,
        })
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Md5 => "MD5",
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
            Self::Sha384 => "SHA384",
            Self::Sha512 => "SHA512",
            Self::Sha3_256 => "SHA3-256",
            Self::Sha3_384 => "SHA3-384",
            Self::Sha3_512 => "SHA3-512",
            Self::Shake128 => "SHAKE128",
            Self::Shake256 => "SHAKE256",
        }
    }

    pub(super) fn output_len(self) -> Option<usize> {
        Some(match self {
            Self::Md5 => 16,
            Self::Sha1 => 20,
            Self::Sha256 | Self::Sha3_256 => 32,
            Self::Sha384 | Self::Sha3_384 => 48,
            Self::Sha512 | Self::Sha3_512 => 64,
            Self::Shake128 | Self::Shake256 => return None,
        })
    }

    pub(super) fn block_len(self) -> usize {
        match self {
            Self::Md5 | Self::Sha1 | Self::Sha256 => 64,
            Self::Sha384 | Self::Sha512 => 128,
            Self::Sha3_256 | Self::Shake256 => 136,
            Self::Sha3_384 => 104,
            Self::Sha3_512 => 72,
            Self::Shake128 => 168,
        }
    }

    pub(super) fn is_xof(self) -> bool {
        matches!(self, Self::Shake128 | Self::Shake256)
    }

    fn is_sponge(self) -> bool {
        matches!(
            self,
            Self::Sha3_256 | Self::Sha3_384 | Self::Sha3_512 | Self::Shake128 | Self::Shake256
        )
    }

    fn state_words(self) -> usize {
        match self {
            Self::Md5 => 4,
            Self::Sha1 => 5,
            Self::Sha256 | Self::Sha384 | Self::Sha512 => 8,
            _ => 25,
        }
    }

    fn valid_length(self, length: u128) -> bool {
        match self {
            Self::Md5 | Self::Sha1 | Self::Sha256 => length <= u128::from(u64::MAX / 8),
            Self::Sha384 | Self::Sha512 => length <= u128::MAX / 8,
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DigestError {
    InvalidAlgorithm,
    InvalidState,
    InvalidOutputLength,
    Finalized,
    LengthOverflow,
    AllocationFailed,
}

impl fmt::Display for DigestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidAlgorithm => "unsupported digest algorithm for this operation",
            Self::InvalidState => "invalid serialized digest state",
            Self::InvalidOutputLength => "invalid digest output length",
            Self::Finalized => "digest state has entered the squeezing phase",
            Self::LengthOverflow => "digest input length exceeds its encoded bit length",
            Self::AllocationFailed => "digest output allocation failed",
        })
    }
}

impl std::error::Error for DigestError {}

#[derive(Clone)]
pub(super) struct Digest {
    algorithm: Algorithm,
    total_len: u128,
    state: [u64; 25],
    buffer: [u8; 168],
    buffered: usize,
    squeezing: bool,
    squeeze_pos: usize,
}

impl Digest {
    pub(super) fn new(algorithm: Algorithm) -> Self {
        let mut state = [0; 25];
        match algorithm {
            Algorithm::Md5 => state[..4].copy_from_slice(&[
                0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476,
            ]),
            Algorithm::Sha1 => state[..5].copy_from_slice(&[
                0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0,
            ]),
            Algorithm::Sha256 => state[..8].copy_from_slice(&[
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ]),
            Algorithm::Sha384 => state[..8].copy_from_slice(&[
                0xcbbb9d5dc1059ed8, 0x629a292a367cd507,
                0x9159015a3070dd17, 0x152fecd8f70e5939,
                0x67332667ffc00b31, 0x8eb44a8768581511,
                0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4,
            ]),
            Algorithm::Sha512 => state[..8].copy_from_slice(&[
                0x6a09e667f3bcc908, 0xbb67ae8584caa73b,
                0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
                0x510e527fade682d1, 0x9b05688c2b3e6c1f,
                0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
            ]),
            _ => {}
        }
        Self {
            algorithm, total_len: 0, state, buffer: [0; 168], buffered: 0,
            squeezing: false, squeeze_pos: 0,
        }
    }

    pub(super) fn algorithm(&self) -> Algorithm { self.algorithm }

    pub(super) fn update(&mut self, mut input: &[u8]) -> Result<(), DigestError> {
        if self.squeezing {
            return Err(DigestError::Finalized);
        }
        let next_len = self.total_len.checked_add(input.len() as u128)
            .filter(|&length| self.algorithm.valid_length(length))
            .ok_or(DigestError::LengthOverflow)?;
        let block_len = self.algorithm.block_len();
        if self.buffered != 0 {
            let count = (block_len - self.buffered).min(input.len());
            self.buffer[self.buffered..self.buffered + count].copy_from_slice(&input[..count]);
            self.buffered += count;
            input = &input[count..];
            if self.buffered == block_len {
                process_block(self.algorithm, &mut self.state, &self.buffer[..block_len]);
                self.buffer.fill(0);
                self.buffered = 0;
            }
        }
        while input.len() >= block_len {
            process_block(self.algorithm, &mut self.state, &input[..block_len]);
            input = &input[block_len..];
        }
        if !input.is_empty() {
            self.buffer[..input.len()].copy_from_slice(input);
            self.buffered = input.len();
        }
        self.total_len = next_len;
        Ok(())
    }

    /// Snapshot the fixed-size digest without changing the accumulating state.
    pub(super) fn finish(&self) -> Result<Vec<u8>, DigestError> {
        let length = self.algorithm.output_len().ok_or(DigestError::InvalidOutputLength)?;
        let mut result = allocate(length)?;
        let mut copy = self.clone();
        if copy.algorithm.is_sponge() {
            copy.finalize_sponge(0x06);
            copy.read_sponge(&mut result);
        } else {
            copy.finalize_merkle_damgard();
            match copy.algorithm {
                Algorithm::Md5 => {
                    for (word, out) in copy.state[..4].iter().zip(result.chunks_exact_mut(4)) {
                        out.copy_from_slice(&(*word as u32).to_le_bytes());
                    }
                }
                Algorithm::Sha1 | Algorithm::Sha256 => {
                    for (word, out) in copy.state.iter().zip(result.chunks_exact_mut(4)) {
                        out.copy_from_slice(&(*word as u32).to_be_bytes());
                    }
                }
                _ => {
                    for (word, out) in copy.state.iter().zip(result.chunks_exact_mut(8)) {
                        out.copy_from_slice(&word.to_be_bytes());
                    }
                }
            }
        }
        Ok(result)
    }

    /// Snapshot `length` bytes; a fixed-size algorithm requires its exact size.
    pub(super) fn digest(&self, length: usize) -> Result<Vec<u8>, DigestError> {
        if let Some(expected) = self.algorithm.output_len() {
            if length != expected { return Err(DigestError::InvalidOutputLength); }
            return self.finish();
        }
        let mut result = allocate(length)?;
        let mut copy = self.clone();
        copy.squeeze(&mut result)?;
        Ok(result)
    }

    /// Enter SHAKE squeezing once, then continue at the saved output position.
    pub(super) fn squeeze(&mut self, output: &mut [u8]) -> Result<(), DigestError> {
        if !self.algorithm.is_xof() { return Err(DigestError::InvalidAlgorithm); }
        if !self.squeezing { self.finalize_sponge(0x1f); }
        self.read_sponge(output);
        Ok(())
    }

    fn finalize_merkle_damgard(&mut self) {
        let block_len = self.algorithm.block_len();
        let length_len = if block_len == 128 { 16 } else { 8 };
        self.buffer[self.buffered] = 0x80;
        self.buffered += 1;
        if self.buffered > block_len - length_len {
            process_block(self.algorithm, &mut self.state, &self.buffer[..block_len]);
            self.buffer.fill(0);
        }
        let bit_length = self.total_len * 8;
        if self.algorithm == Algorithm::Md5 {
            self.buffer[block_len - 8..block_len]
                .copy_from_slice(&(bit_length as u64).to_le_bytes());
        } else if length_len == 8 {
            self.buffer[block_len - 8..block_len]
                .copy_from_slice(&(bit_length as u64).to_be_bytes());
        } else {
            self.buffer[block_len - 16..block_len].copy_from_slice(&bit_length.to_be_bytes());
        }
        process_block(self.algorithm, &mut self.state, &self.buffer[..block_len]);
    }

    fn finalize_sponge(&mut self, suffix: u8) {
        let rate = self.algorithm.block_len();
        self.buffer[self.buffered] ^= suffix;
        self.buffer[rate - 1] ^= 0x80;
        process_block(self.algorithm, &mut self.state, &self.buffer[..rate]);
        self.buffer.fill(0);
        self.buffered = 0;
        self.squeezing = true;
        self.squeeze_pos = 0;
    }

    fn read_sponge(&mut self, output: &mut [u8]) {
        let rate = self.algorithm.block_len();
        for out in output {
            if self.squeeze_pos == rate {
                keccak::permute(&mut self.state);
                self.squeeze_pos = 0;
            }
            *out = (self.state[self.squeeze_pos / 8] >> ((self.squeeze_pos % 8) * 8)) as u8;
            self.squeeze_pos += 1;
        }
    }

    pub(super) fn encode(&self) -> [u8; ENCODED_LEN] {
        let mut output = [0; ENCODED_LEN];
        output[..4].copy_from_slice(b"D26H");
        output[4] = 1;
        output[5] = self.algorithm as u8;
        output[6] = u8::from(self.squeezing);
        output[8..24].copy_from_slice(&self.total_len.to_le_bytes());
        output[24..26].copy_from_slice(&(self.buffered as u16).to_le_bytes());
        output[26..28].copy_from_slice(&(self.squeeze_pos as u16).to_le_bytes());
        for (word, out) in self.state.iter().zip(output[32..232].chunks_exact_mut(8)) {
            out.copy_from_slice(&word.to_le_bytes());
        }
        output[232..].copy_from_slice(&self.buffer);
        output
    }

    pub(super) fn decode(input: &[u8]) -> Result<Self, DigestError> {
        if input.len() != ENCODED_LEN || &input[..4] != b"D26H" || input[4] != 1
            || input[6] > 1 || input[7] != 0 || input[28..32] != [0; 4]
        { return Err(DigestError::InvalidState); }
        let algorithm = Algorithm::from_id(input[5]).ok_or(DigestError::InvalidState)?;
        let total_len = u128::from_le_bytes(input[8..24].try_into().map_err(|_| DigestError::InvalidState)?);
        let buffered = usize::from(u16::from_le_bytes([input[24], input[25]]));
        let squeeze_pos = usize::from(u16::from_le_bytes([input[26], input[27]]));
        let squeezing = input[6] == 1;
        let block_len = algorithm.block_len();
        if !algorithm.valid_length(total_len) || buffered >= block_len
            || (squeezing && (!algorithm.is_xof() || buffered != 0 || squeeze_pos > block_len))
            || (!squeezing && (squeeze_pos != 0 || buffered as u128 != total_len % block_len as u128))
        { return Err(DigestError::InvalidState); }
        let mut state = [0; 25];
        for (word, bytes) in state.iter_mut().zip(input[32..232].chunks_exact(8)) {
            *word = u64::from_le_bytes(bytes.try_into().map_err(|_| DigestError::InvalidState)?);
        }
        let mut buffer = [0; 168];
        buffer.copy_from_slice(&input[232..]);
        if state[algorithm.state_words()..].iter().any(|&v| v != 0)
            || (matches!(algorithm, Algorithm::Md5 | Algorithm::Sha1 | Algorithm::Sha256)
                && state[..algorithm.state_words()].iter().any(|&v| v > u64::from(u32::MAX)))
            || buffer[buffered..].iter().any(|&v| v != 0)
            || (!squeezing && total_len < block_len as u128 && state != Self::new(algorithm).state)
        { return Err(DigestError::InvalidState); }
        Ok(Self { algorithm, total_len, state, buffer, buffered, squeezing, squeeze_pos })
    }
}

fn process_block(algorithm: Algorithm, state: &mut [u64; 25], block: &[u8]) {
    match algorithm {
        Algorithm::Md5 => md5::compress(state, block),
        Algorithm::Sha1 => sha1::compress(state, block),
        Algorithm::Sha256 => sha2::compress256(state, block),
        Algorithm::Sha384 | Algorithm::Sha512 => sha2::compress512(state, block),
        _ => keccak::absorb(state, block),
    }
}

fn allocate(length: usize) -> Result<Vec<u8>, DigestError> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(length).map_err(|_| DigestError::AllocationFailed)?;
    bytes.resize(length, 0);
    Ok(bytes)
}

/// A normalized key and its two compressed pads, reusable by KDF iterations.
#[derive(Clone)]
pub(super) struct PreparedHmac { inner: Digest, outer: Digest }

impl PreparedHmac {
    pub(super) fn new(algorithm: Algorithm, key: &[u8]) -> Result<Self, DigestError> {
        if algorithm.is_xof() { return Err(DigestError::InvalidAlgorithm); }
        let block_len = algorithm.block_len();
        let mut key_block = [0; 168];
        if key.len() > block_len {
            let mut hash = Digest::new(algorithm);
            hash.update(key)?;
            let reduced = hash.finish()?;
            key_block[..reduced.len()].copy_from_slice(&reduced);
        } else {
            key_block[..key.len()].copy_from_slice(key);
        }
        let mut inner = Digest::new(algorithm);
        let mut outer = Digest::new(algorithm);
        for v in &mut key_block[..block_len] { *v ^= 0x36; }
        inner.update(&key_block[..block_len])?;
        for v in &mut key_block[..block_len] { *v ^= 0x36 ^ 0x5c; }
        outer.update(&key_block[..block_len])?;
        Ok(Self { inner, outer })
    }

    pub(super) fn begin(&self) -> Hmac {
        Hmac { inner: self.inner.clone(), outer: self.outer.clone() }
    }

    pub(super) fn mac(&self, input: &[u8]) -> Result<Vec<u8>, DigestError> {
        let mut value = self.begin();
        value.update(input)?;
        value.finish()
    }
}

#[derive(Clone)]
pub(super) struct Hmac { inner: Digest, outer: Digest }

impl Hmac {
    pub(super) fn new(algorithm: Algorithm, key: &[u8]) -> Result<Self, DigestError> {
        Ok(PreparedHmac::new(algorithm, key)?.begin())
    }

    pub(super) fn algorithm(&self) -> Algorithm { self.inner.algorithm }

    pub(super) fn update(&mut self, input: &[u8]) -> Result<(), DigestError> {
        self.inner.update(input)
    }

    pub(super) fn finish(&self) -> Result<Vec<u8>, DigestError> {
        let hash = self.inner.finish()?;
        let mut outer = self.outer.clone();
        outer.update(&hash)?;
        outer.finish()
    }

    pub(super) fn encode(&self) -> [u8; HMAC_ENCODED_LEN] {
        let mut result = [0; HMAC_ENCODED_LEN];
        result[..ENCODED_LEN].copy_from_slice(&self.inner.encode());
        result[ENCODED_LEN..].copy_from_slice(&self.outer.encode());
        result
    }

    pub(super) fn decode(input: &[u8]) -> Result<Self, DigestError> {
        if input.len() != HMAC_ENCODED_LEN { return Err(DigestError::InvalidState); }
        let inner = Digest::decode(&input[..ENCODED_LEN])?;
        let outer = Digest::decode(&input[ENCODED_LEN..])?;
        if inner.algorithm != outer.algorithm || inner.algorithm.is_xof()
            || inner.total_len < inner.algorithm.block_len() as u128
            || outer.total_len != outer.algorithm.block_len() as u128
        { return Err(DigestError::InvalidState); }
        Ok(Self { inner, outer })
    }
}

#[cfg(test)]
#[path = "digest/tests.rs"]
mod tests;
