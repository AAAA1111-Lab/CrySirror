//! Portable AEAD primitives. All byte-order conversions are explicit.
//! GCM follows NIST SP 800-38D; CCM follows RFC 3610; ChaCha20-Poly1305
//! follows RFC 8439. These routines have no OS or native-library dependency.
use super::aes::Aes;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode { Gcm, Ccm, ChaCha }

/// Best-effort erasure of owned key and unauthenticated-plaintext buffers.
/// Managed callers also clear the persistent key before disposing the object.
pub(super) struct Secret(pub(super) Vec<u8>);
impl Drop for Secret {
    fn drop(&mut self) { wipe(&mut self.0); }
}
fn wipe(bytes: &mut [u8]) {
    for b in bytes { unsafe { std::ptr::write_volatile(b, 0); } }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Failure { Length, Authentication, Allocation }

fn scratch(input: &[u8]) -> Result<Secret, Failure> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(input.len()).map_err(|_| Failure::Allocation)?;
    bytes.extend_from_slice(input);
    Ok(Secret(bytes))
}

pub(super) fn valid_lengths(mode: Mode, key: usize, nonce: usize, text: usize, aad: usize, tag: usize) -> bool {
    let text = text as u128;
    let aad = aad as u128;
    match mode {
        Mode::Gcm => matches!(key, 16 | 24 | 32) && nonce == 12 && (12..=16).contains(&tag)
            && text <= (1u128 << 36) - 32 && aad <= u64::MAX as u128 / 8,
        Mode::Ccm => matches!(key, 16 | 24 | 32) && (7..=13).contains(&nonce)
            && matches!(tag, 4 | 6 | 8 | 10 | 12 | 14 | 16)
            && text < (1u128 << (8 * (15 - nonce))) && aad <= u64::MAX as u128,
        Mode::ChaCha => key == 32 && nonce == 12 && tag == 16
            && text <= u32::MAX as u128 * 64 && aad <= u64::MAX as u128,
    }
}

fn equal(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= unsafe { std::ptr::read_volatile(x) ^ std::ptr::read_volatile(y) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    diff == 0
}

pub(super) fn encrypt(mode: Mode, key: &[u8], nonce: &[u8], plaintext: &[u8], aad: &[u8], tag: usize) -> Result<(Secret, Vec<u8>), Failure> {
    if !valid_lengths(mode, key.len(), nonce.len(), plaintext.len(), aad.len(), tag) { return Err(Failure::Length); }
    let (output, mac) = match mode {
        Mode::Gcm => {
            let aes = Aes::new(key).unwrap();
            let output = gcm_ctr(&aes, nonce, plaintext)?;
            let mac = gcm_tag(&aes, nonce, &output.0, aad);
            (output, mac)
        }
        Mode::Ccm => {
            let aes = Aes::new(key).unwrap();
            let mac = ccm_tag(&aes, nonce, plaintext, aad, tag);
            (ccm_ctr(&aes, nonce, plaintext)?, mac)
        }
        Mode::ChaCha => {
            let output = chacha_ctr(key, nonce, plaintext)?;
            let mac = chacha_tag(key, nonce, &output.0, aad);
            (output, mac)
        }
    };
    Ok((output, mac[..tag].to_vec()))
}

pub(super) fn decrypt(mode: Mode, key: &[u8], nonce: &[u8], ciphertext: &[u8], aad: &[u8], tag: &[u8]) -> Result<Secret, Failure> {
    if !valid_lengths(mode, key.len(), nonce.len(), ciphertext.len(), aad.len(), tag.len()) { return Err(Failure::Length); }
    match mode {
        Mode::Gcm => {
            let aes = Aes::new(key).unwrap();
            if !equal(&gcm_tag(&aes, nonce, ciphertext, aad)[..tag.len()], tag) { return Err(Failure::Authentication); }
            gcm_ctr(&aes, nonce, ciphertext)
        }
        Mode::Ccm => {
            let aes = Aes::new(key).unwrap();
            let plaintext = ccm_ctr(&aes, nonce, ciphertext)?;
            if !equal(&ccm_tag(&aes, nonce, &plaintext.0, aad, tag.len())[..tag.len()], tag) { return Err(Failure::Authentication); }
            Ok(plaintext)
        }
        Mode::ChaCha => {
            if !equal(&chacha_tag(key, nonce, ciphertext, aad), tag) { return Err(Failure::Authentication); }
            chacha_ctr(key, nonce, ciphertext)
        }
    }
}

fn gmul(x: u128, mut v: u128) -> u128 {
    let mut z = 0;
    for bit in (0..128).rev() {
        z ^= v & 0u128.wrapping_sub((x >> bit) & 1);
        v = (v >> 1) ^ (0xe1000000000000000000000000000000u128 & 0u128.wrapping_sub(v & 1));
    }
    z
}
fn ghash_data(y: &mut u128, h: u128, input: &[u8]) {
    for chunk in input.chunks(16) {
        let mut block = [0u8; 16];
        block[..chunk.len()].copy_from_slice(chunk);
        *y = gmul(*y ^ u128::from_be_bytes(block), h);
    }
}
fn gcm_tag(aes: &Aes, nonce: &[u8], text: &[u8], aad: &[u8]) -> [u8; 16] {
    let h = u128::from_be_bytes(aes.encrypt([0; 16]));
    let mut y = 0;
    ghash_data(&mut y, h, aad);
    ghash_data(&mut y, h, text);
    y = gmul(y ^ ((aad.len() as u128 * 8) << 64) ^ (text.len() as u128 * 8), h);
    let mut j0 = [0u8; 16];
    j0[..12].copy_from_slice(nonce);
    j0[15] = 1;
    (y ^ u128::from_be_bytes(aes.encrypt(j0))).to_be_bytes()
}
fn gcm_ctr(aes: &Aes, nonce: &[u8], input: &[u8]) -> Result<Secret, Failure> {
    let mut output = scratch(input)?;
    let mut counter = [0u8; 16];
    counter[..12].copy_from_slice(nonce);
    for (i, chunk) in output.0.chunks_mut(16).enumerate() {
        counter[12..].copy_from_slice(&((i as u32) + 2).to_be_bytes());
        let mut stream = aes.encrypt(counter);
        for (v, k) in chunk.iter_mut().zip(stream) { *v ^= k; }
        wipe(&mut stream);
    }
    Ok(output)
}

struct CbcMac<'a> { aes: &'a Aes, state: [u8; 16], block: [u8; 16], used: usize }
impl<'a> CbcMac<'a> {
    fn new(aes: &'a Aes) -> Self { Self { aes, state: [0; 16], block: [0; 16], used: 0 } }
    fn update(&mut self, data: &[u8]) {
        for &b in data {
            self.block[self.used] = b;
            self.used += 1;
            if self.used == 16 { self.flush(); }
        }
    }
    fn flush(&mut self) {
        for i in 0..16 { self.state[i] ^= self.block[i]; }
        self.state = self.aes.encrypt(self.state);
        self.block = [0; 16]; self.used = 0;
    }
    fn pad(&mut self) { if self.used != 0 { self.flush(); } }
}
impl Drop for CbcMac<'_> {
    fn drop(&mut self) { wipe(&mut self.state); wipe(&mut self.block); }
}
fn ccm_counter(nonce: &[u8], value: u64) -> [u8; 16] {
    let l = 15 - nonce.len();
    let mut block = [0; 16];
    block[0] = (l - 1) as u8;
    block[1..1 + nonce.len()].copy_from_slice(nonce);
    block[16 - l..].copy_from_slice(&value.to_be_bytes()[8 - l..]);
    block
}
fn ccm_ctr(aes: &Aes, nonce: &[u8], input: &[u8]) -> Result<Secret, Failure> {
    let mut output = scratch(input)?;
    for (i, chunk) in output.0.chunks_mut(16).enumerate() {
        let mut stream = aes.encrypt(ccm_counter(nonce, i as u64 + 1));
        for (v, k) in chunk.iter_mut().zip(stream) { *v ^= k; }
        wipe(&mut stream);
    }
    Ok(output)
}
fn ccm_tag(aes: &Aes, nonce: &[u8], text: &[u8], aad: &[u8], tag: usize) -> [u8; 16] {
    let mut b0 = ccm_counter(nonce, text.len() as u64);
    b0[0] |= (((tag - 2) / 2) << 3) as u8 | if aad.is_empty() { 0 } else { 0x40 };
    let mut mac = CbcMac::new(aes);
    mac.update(&b0);
    if !aad.is_empty() {
        let n = aad.len() as u64;
        if n < 0xff00 { mac.update(&(n as u16).to_be_bytes()); }
        else if n <= u32::MAX as u64 { mac.update(&[0xff, 0xfe]); mac.update(&(n as u32).to_be_bytes()); }
        else { mac.update(&[0xff, 0xff]); mac.update(&n.to_be_bytes()); }
        mac.update(aad); mac.pad();
    }
    mac.update(text); mac.pad();
    let mut result = aes.encrypt(ccm_counter(nonce, 0));
    for (v, k) in result.iter_mut().zip(mac.state) { *v ^= k; }
    result
}

fn quarter(v: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    v[a] = v[a].wrapping_add(v[b]); v[d] = (v[d] ^ v[a]).rotate_left(16);
    v[c] = v[c].wrapping_add(v[d]); v[b] = (v[b] ^ v[c]).rotate_left(12);
    v[a] = v[a].wrapping_add(v[b]); v[d] = (v[d] ^ v[a]).rotate_left(8);
    v[c] = v[c].wrapping_add(v[d]); v[b] = (v[b] ^ v[c]).rotate_left(7);
}
fn chacha_block(key: &[u8], nonce: &[u8], counter: u32) -> [u8; 64] {
    let mut state = [0u32; 16];
    state[..4].copy_from_slice(&[0x61707865, 0x3320646e, 0x79622d32, 0x6b206574]);
    for (i, chunk) in key.chunks_exact(4).enumerate() { state[4 + i] = u32::from_le_bytes(chunk.try_into().unwrap()); }
    state[12] = counter;
    for (i, chunk) in nonce.chunks_exact(4).enumerate() { state[13 + i] = u32::from_le_bytes(chunk.try_into().unwrap()); }
    let mut v = state;
    for _ in 0..10 {
        quarter(&mut v, 0, 4, 8, 12); quarter(&mut v, 1, 5, 9, 13);
        quarter(&mut v, 2, 6, 10, 14); quarter(&mut v, 3, 7, 11, 15);
        quarter(&mut v, 0, 5, 10, 15); quarter(&mut v, 1, 6, 11, 12);
        quarter(&mut v, 2, 7, 8, 13); quarter(&mut v, 3, 4, 9, 14);
    }
    let mut result = [0u8; 64];
    for i in 0..16 {
        result[i * 4..i * 4 + 4].copy_from_slice(&v[i].wrapping_add(state[i]).to_le_bytes());
        unsafe { std::ptr::write_volatile(&mut state[i], 0); std::ptr::write_volatile(&mut v[i], 0); }
    }
    result
}
fn chacha_ctr(key: &[u8], nonce: &[u8], input: &[u8]) -> Result<Secret, Failure> {
    let mut output = scratch(input)?;
    for (i, chunk) in output.0.chunks_mut(64).enumerate() {
        let mut stream = chacha_block(key, nonce, i as u32 + 1);
        for (v, k) in chunk.iter_mut().zip(stream) { *v ^= k; }
        wipe(&mut stream);
    }
    Ok(output)
}

// Five 26-bit limbs keep every product within u64 on 32- and 64-bit hosts.
struct Poly1305 { r: [u64; 5], h: [u64; 5], s: [u64; 4] }
impl Poly1305 {
    fn new(key: &[u8]) -> Self {
        let word = |i| u32::from_le_bytes(key[i..i + 4].try_into().unwrap()) as u64;
        Self {
            r: [word(0) & 0x3ffffff, (word(3) >> 2) & 0x3ffff03,
                (word(6) >> 4) & 0x3ffc0ff, (word(9) >> 6) & 0x3f03fff,
                (word(12) >> 8) & 0x00fffff],
            h: [0; 5], s: [word(16), word(20), word(24), word(28)],
        }
    }
    fn block(&mut self, block: &[u8; 16]) {
        let word = |i| u32::from_le_bytes(block[i..i + 4].try_into().unwrap()) as u64;
        let h = &mut self.h;
        h[0] += word(0) & 0x3ffffff;
        h[1] += (word(3) >> 2) & 0x3ffffff;
        h[2] += (word(6) >> 4) & 0x3ffffff;
        h[3] += (word(9) >> 6) & 0x3ffffff;
        h[4] += (word(12) >> 8) | (1 << 24);
        let mut d = [0u64; 5];
        for i in 0..5 {
            for j in 0..5 {
                let k = (i + 5 - j) % 5;
                d[i] += h[j] * self.r[k] * if j > i { 5 } else { 1 };
            }
        }
        for i in 0..4 { d[i + 1] += d[i] >> 26; h[i] = d[i] & 0x3ffffff; }
        h[4] = d[4] & 0x3ffffff;
        h[0] += (d[4] >> 26) * 5;
        h[1] += h[0] >> 26; h[0] &= 0x3ffffff;
    }
    fn padded(&mut self, input: &[u8]) {
        for chunk in input.chunks(16) {
            let mut block = [0u8; 16];
            block[..chunk.len()].copy_from_slice(chunk); self.block(&block);
        }
    }
    fn finish(&mut self) -> [u8; 16] {
        let h = &mut self.h;
        for i in 1..4 { let c = h[i] >> 26; h[i] &= 0x3ffffff; h[i + 1] += c; }
        let c = h[4] >> 26; h[4] &= 0x3ffffff; h[0] += c * 5;
        let c = h[0] >> 26; h[0] &= 0x3ffffff; h[1] += c;
        let mut g = [0u64; 5];
        g[0] = h[0] + 5;
        for i in 1..5 { g[i] = h[i] + (g[i - 1] >> 26); g[i - 1] &= 0x3ffffff; }
        g[4] = g[4].wrapping_sub(1 << 26);
        let mask = (g[4] >> 63).wrapping_sub(1);
        for i in 0..5 { h[i] = (h[i] & !mask) | (g[i] & mask); }
        let words = [(h[0] | h[1] << 26) & 0xffffffff,
            ((h[1] >> 6) | (h[2] << 20)) & 0xffffffff,
            ((h[2] >> 12) | (h[3] << 14)) & 0xffffffff,
            ((h[3] >> 18) | (h[4] << 8)) & 0xffffffff];
        let mut result = [0u8; 16]; let mut carry = 0;
        for i in 0..4 {
            let n = words[i] + self.s[i] + carry;
            result[i * 4..i * 4 + 4].copy_from_slice(&(n as u32).to_le_bytes());
            carry = n >> 32;
        }
        result
    }
}
impl Drop for Poly1305 {
    fn drop(&mut self) {
        for word in self.r.iter_mut().chain(&mut self.h).chain(&mut self.s) {
            unsafe { std::ptr::write_volatile(word, 0); }
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}
fn chacha_tag(key: &[u8], nonce: &[u8], text: &[u8], aad: &[u8]) -> [u8; 16] {
    let mut block = chacha_block(key, nonce, 0);
    let mut mac = Poly1305::new(&block[..32]);
    wipe(&mut block);
    mac.padded(aad); mac.padded(text);
    let mut lengths = [0; 16];
    lengths[..8].copy_from_slice(&(aad.len() as u64).to_le_bytes());
    lengths[8..].copy_from_slice(&(text.len() as u64).to_le_bytes());
    mac.block(&lengths);
    mac.finish()
}
