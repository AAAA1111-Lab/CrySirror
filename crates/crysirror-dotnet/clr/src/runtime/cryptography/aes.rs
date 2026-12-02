//! AES-128/192/256 primitive. Substitution is calculated in GF(2^8), without
//! secret-indexed lookup tables. No native crypto library or Rust dependency.
pub(super) struct Aes {
    round_keys: [u8; 240],
    rounds: usize,
}
#[inline]
fn mul(mut a: u8, mut b: u8) -> u8 {
    let mut out = 0;
    for _ in 0..8 {
        out ^= a & 0u8.wrapping_sub(b & 1);
        a = (a << 1) ^ (0x1b & 0u8.wrapping_sub(a >> 7));
        b >>= 1;
    }
    out
}
fn inverse(x: u8) -> u8 {
    let x2 = mul(x, x);
    let x4 = mul(x2, x2);
    let x8 = mul(x4, x4);
    let x16 = mul(x8, x8);
    let x32 = mul(x16, x16);
    let x64 = mul(x32, x32);
    let x128 = mul(x64, x64);
    mul(mul(mul(x2, x4), mul(x8, x16)), mul(mul(x32, x64), x128))
}
fn sub(x: u8) -> u8 {
    let x = inverse(x);
    x ^ x.rotate_left(1) ^ x.rotate_left(2) ^ x.rotate_left(3) ^ x.rotate_left(4) ^ 0x63
}
fn unsub(x: u8) -> u8 {
    inverse(x.rotate_left(1) ^ x.rotate_left(3) ^ x.rotate_left(6) ^ 0x05)
}
impl Aes {
    pub(super) fn new(key: &[u8]) -> Option<Self> {
        let nk = match key.len() {
            16 => 4,
            24 => 6,
            32 => 8,
            _ => return None,
        };
        let rounds = nk + 6;
        let mut out = Self {
            round_keys: [0; 240],
            rounds,
        };
        out.round_keys[..key.len()].copy_from_slice(key);
        let mut rcon = 1u8;
        for i in nk..4 * (rounds + 1) {
            let mut t = [0; 4];
            t.copy_from_slice(&out.round_keys[(i - 1) * 4..i * 4]);
            if i % nk == 0 {
                t.rotate_left(1);
                for b in &mut t {
                    *b = sub(*b);
                }
                t[0] ^= rcon;
                rcon = mul(rcon, 2);
            } else if nk > 6 && i % nk == 4 {
                for b in &mut t {
                    *b = sub(*b);
                }
            }
            for (j, b) in t.into_iter().enumerate() {
                out.round_keys[i * 4 + j] = out.round_keys[(i - nk) * 4 + j] ^ b;
            }
        }
        Some(out)
    }
    fn key(&self, state: &mut [u8; 16], round: usize) {
        for (s, k) in state
            .iter_mut()
            .zip(&self.round_keys[round * 16..round * 16 + 16])
        {
            *s ^= *k;
        }
    }
    fn shift(s: &mut [u8; 16], back: bool) {
        let old = *s;
        for row in 0..4 {
            for col in 0..4 {
                s[row + 4 * col] = old[row + 4 * ((col + if back { 4 - row } else { row }) % 4)];
            }
        }
    }
    fn mix(s: &mut [u8; 16], back: bool) {
        for c in s.chunks_exact_mut(4) {
            let a = [c[0], c[1], c[2], c[3]];
            for j in 0..4 {
                c[j] = if back {
                    mul(a[j], 14)
                        ^ mul(a[(j + 1) % 4], 11)
                        ^ mul(a[(j + 2) % 4], 13)
                        ^ mul(a[(j + 3) % 4], 9)
                } else {
                    mul(a[j], 2) ^ mul(a[(j + 1) % 4], 3) ^ a[(j + 2) % 4] ^ a[(j + 3) % 4]
                };
            }
        }
    }
    pub(super) fn encrypt(&self, mut state: [u8; 16]) -> [u8; 16] {
        self.key(&mut state, 0);
        for round in 1..=self.rounds {
            for b in &mut state {
                *b = sub(*b);
            }
            Self::shift(&mut state, false);
            if round != self.rounds {
                Self::mix(&mut state, false);
            }
            self.key(&mut state, round);
        }
        state
    }
    pub(super) fn decrypt(&self, mut state: [u8; 16]) -> [u8; 16] {
        self.key(&mut state, self.rounds);
        for round in (0..self.rounds).rev() {
            Self::shift(&mut state, true);
            for b in &mut state {
                *b = unsub(*b);
            }
            self.key(&mut state, round);
            if round != 0 {
                Self::mix(&mut state, true);
            }
        }
        state
    }
}
impl Drop for Aes {
    fn drop(&mut self) {
        for b in &mut self.round_keys {
            unsafe {
                std::ptr::write_volatile(b, 0);
            }
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}
