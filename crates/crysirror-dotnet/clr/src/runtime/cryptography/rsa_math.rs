//! RSA-specific unsigned arithmetic. No host cryptography provider is invoked.
//! Fixed-width Montgomery exponentiation is used for private exponents; this
//! source-level property is not a machine-code constant-time certification.
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failure {
    Invalid,
    Allocation,
    Budget,
    Entropy,
}
pub(super) type Result<T> = std::result::Result<T, Failure>;
pub(super) struct Work {
    pub used: u64,
    limit: Option<u64>,
}
impl Work {
    pub fn new(limit: Option<u64>) -> Self {
        Self { used: 0, limit }
    }
    pub fn charge(&mut self, n: usize) -> Result<()> {
        self.used = self
            .used
            .checked_add(u64::try_from(n).map_err(|_| Failure::Budget)?)
            .ok_or(Failure::Budget)?;
        if self.limit.is_some_and(|limit| self.used > limit) {
            return Err(Failure::Budget);
        }
        Ok(())
    }
    pub fn product(&mut self, a: usize, b: usize) -> Result<()> {
        self.charge(a.checked_mul(b).ok_or(Failure::Budget)?)
    }
    fn words(&mut self, count: usize) -> Result<Vec<u32>> {
        self.charge(count)?;
        let mut v = Vec::new();
        v.try_reserve_exact(count)
            .map_err(|_| Failure::Allocation)?;
        v.resize(count, 0);
        Ok(v)
    }
    pub fn bytes(&mut self, count: usize) -> Result<Vec<u8>> {
        self.charge(count)?;
        let mut v = Vec::new();
        v.try_reserve_exact(count)
            .map_err(|_| Failure::Allocation)?;
        v.resize(count, 0);
        Ok(v)
    }
}

pub(super) struct Nat(pub Vec<u32>);
struct RandomBytes(Vec<u8>);
impl std::ops::Deref for RandomBytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}
impl std::ops::DerefMut for RandomBytes {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}
impl Drop for RandomBytes {
    fn drop(&mut self) {
        for byte in &mut self.0 {
            unsafe {
                std::ptr::write_volatile(byte, 0);
            }
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}
impl Drop for Nat {
    fn drop(&mut self) {
        for x in &mut self.0 {
            unsafe { std::ptr::write_volatile(x, 0) };
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}
impl Nat {
    pub fn small(n: u32) -> Self {
        Self(if n == 0 { Vec::new() } else { vec![n] })
    }
    pub fn from_be(bytes: &[u8], work: &mut Work) -> Result<Self> {
        let mut words = work.words(bytes.len().div_ceil(4))?;
        for (i, byte) in bytes.iter().rev().enumerate() {
            words[i / 4] |= u32::from(*byte) << (i % 4 * 8);
        }
        let mut n = Self(words);
        n.trim();
        Ok(n)
    }
    pub fn to_be(&self, count: usize, work: &mut Work) -> Result<Vec<u8>> {
        if self.bits() > count.checked_mul(8).ok_or(Failure::Invalid)? {
            return Err(Failure::Invalid);
        }
        let mut out = work.bytes(count)?;
        for (i, byte) in out.iter_mut().rev().enumerate() {
            *byte = (self.0.get(i / 4).copied().unwrap_or(0) >> (i % 4 * 8)) as u8;
        }
        Ok(out)
    }
    pub fn copy(&self, work: &mut Work) -> Result<Self> {
        let mut words = work.words(self.0.len())?;
        words.copy_from_slice(&self.0);
        Ok(Self(words))
    }
    fn trim(&mut self) {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }
    pub fn bits(&self) -> usize {
        self.0.last().map_or(0, |w| {
            (self.0.len() - 1) * 32 + (32 - w.leading_zeros()) as usize
        })
    }
    pub fn is_zero(&self) -> bool {
        self.0.is_empty()
    }
    pub fn is_one(&self) -> bool {
        self.0 == [1]
    }
    pub fn is_odd(&self) -> bool {
        self.0.first().is_some_and(|x| x & 1 != 0)
    }
    pub fn compare(&self, b: &Self) -> Ordering {
        self.0
            .len()
            .cmp(&b.0.len())
            .then_with(|| self.0.iter().rev().cmp(b.0.iter().rev()))
    }
    fn bit(&self, bit: usize) -> u32 {
        self.0.get(bit / 32).copied().unwrap_or(0) >> (bit % 32) & 1
    }
    pub fn add(&self, b: &Self, work: &mut Work) -> Result<Self> {
        let n = self.0.len().max(b.0.len());
        let mut out = Self(work.words(n + 1)?);
        let mut carry = 0u64;
        for i in 0..n {
            let v = self.0.get(i).copied().unwrap_or(0) as u64
                + b.0.get(i).copied().unwrap_or(0) as u64
                + carry;
            out.0[i] = v as u32;
            carry = v >> 32;
        }
        out.0[n] = carry as u32;
        out.trim();
        Ok(out)
    }
    pub fn sub(&self, b: &Self, work: &mut Work) -> Result<Self> {
        if self.compare(b) == Ordering::Less {
            return Err(Failure::Invalid);
        }
        let mut out = self.copy(work)?;
        out.sub_assign(b);
        Ok(out)
    }
    fn sub_assign(&mut self, b: &Self) {
        let mut borrow = 0u64;
        for i in 0..self.0.len() {
            let left = self.0[i] as u64;
            let right = b.0.get(i).copied().unwrap_or(0) as u64 + borrow;
            self.0[i] = left.wrapping_sub(right) as u32;
            borrow = u64::from(left < right);
        }
        self.trim();
    }
    fn shr_one(&mut self) {
        let mut carry = 0;
        for word in self.0.iter_mut().rev() {
            let next = *word << 31;
            *word = (*word >> 1) | carry;
            carry = next;
        }
        self.trim();
    }
    fn shl_one(&mut self, work: &mut Work) -> Result<()> {
        work.charge(self.0.len())?;
        let mut carry = 0;
        for word in &mut self.0 {
            let next = *word >> 31;
            *word = (*word << 1) | carry;
            carry = next;
        }
        if carry != 0 {
            self.0.try_reserve(1).map_err(|_| Failure::Allocation)?;
            self.0.push(carry);
        }
        Ok(())
    }
    pub fn mul(&self, b: &Self, work: &mut Work) -> Result<Self> {
        work.product(self.0.len(), b.0.len())?;
        let mut out = Self(
            work.words(
                self.0
                    .len()
                    .checked_add(b.0.len())
                    .ok_or(Failure::Allocation)?,
            )?,
        );
        for (i, a) in self.0.iter().enumerate() {
            let mut carry = 0u64;
            for (j, b) in b.0.iter().enumerate() {
                let v = *a as u64 * *b as u64 + out.0[i + j] as u64 + carry;
                out.0[i + j] = v as u32;
                carry = v >> 32;
            }
            out.0[i + b.0.len()] = carry as u32;
        }
        out.trim();
        Ok(out)
    }
    pub fn rem(&self, modulus: &Self, work: &mut Work) -> Result<Self> {
        if modulus.is_zero() {
            return Err(Failure::Invalid);
        }
        if self.compare(modulus) == Ordering::Less {
            return self.copy(work);
        }
        let mut out = Self::small(0);
        for bit in (0..self.bits()).rev() {
            out.shl_one(work)?;
            if self.bit(bit) != 0 {
                if out.0.is_empty() {
                    out.0.try_reserve(1).map_err(|_| Failure::Allocation)?;
                    out.0.push(1);
                } else {
                    out.0[0] |= 1;
                }
            }
            work.charge(modulus.0.len())?;
            if out.compare(modulus) != Ordering::Less {
                out.sub_assign(modulus);
            }
        }
        Ok(out)
    }
    pub fn rem_small(&self, d: u32, work: &mut Work) -> Result<u32> {
        if d == 0 {
            return Err(Failure::Invalid);
        }
        work.charge(self.0.len())?;
        let mut rem = 0u64;
        for v in self.0.iter().rev() {
            rem = ((rem << 32) | *v as u64) % d as u64;
        }
        Ok(rem as u32)
    }
    fn div_small(&self, d: u32, work: &mut Work) -> Result<Self> {
        let mut out = self.copy(work)?;
        let mut rem = 0u64;
        for v in out.0.iter_mut().rev() {
            let num = (rem << 32) | *v as u64;
            *v = (num / d as u64) as u32;
            rem = num % d as u64;
        }
        if rem != 0 {
            return Err(Failure::Invalid);
        }
        out.trim();
        Ok(out)
    }
    pub fn sub_mod(&self, b: &Self, m: &Self, work: &mut Work) -> Result<Self> {
        if self.compare(b) != Ordering::Less {
            self.sub(b, work)
        } else {
            let delta = b.sub(self, work)?;
            m.sub(&delta, work)
        }
    }
    pub fn inverse(&self, modulus: &Self, work: &mut Work) -> Result<Option<Self>> {
        if !modulus.is_odd() || modulus.is_one() {
            return Err(Failure::Invalid);
        }
        let mut u = self.rem(modulus, work)?;
        let mut v = modulus.copy(work)?;
        let mut x = Self::small(1);
        let mut y = Self::small(0);
        while !u.is_one() && !v.is_one() {
            if u.is_zero() || v.is_zero() {
                return Ok(None);
            }
            while !u.is_odd() {
                work.charge(modulus.0.len())?;
                u.shr_one();
                if x.is_odd() {
                    x = x.add(modulus, work)?;
                }
                x.shr_one();
            }
            while !v.is_odd() {
                work.charge(modulus.0.len())?;
                v.shr_one();
                if y.is_odd() {
                    y = y.add(modulus, work)?;
                }
                y.shr_one();
            }
            work.charge(modulus.0.len())?;
            if u.compare(&v) != Ordering::Less {
                u.sub_assign(&v);
                x = x.sub_mod(&y, modulus, work)?;
            } else {
                v.sub_assign(&u);
                y = y.sub_mod(&x, modulus, work)?;
            }
        }
        Ok(Some(if u.is_one() { x } else { y }))
    }
}

pub(super) struct Montgomery {
    modulus: Nat,
    rr: Nat,
    one: Nat,
    n0: u32,
    n: usize,
}
impl Drop for Montgomery {
    fn drop(&mut self) {
        unsafe {
            std::ptr::write_volatile(&mut self.n0, 0);
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}
impl Montgomery {
    pub fn new(modulus: &Nat, work: &mut Work) -> Result<Self> {
        if !modulus.is_odd() || modulus.is_one() {
            return Err(Failure::Invalid);
        }
        let n = modulus.0.len();
        let mut inverse = 1u32;
        for _ in 0..5 {
            inverse = inverse.wrapping_mul(2u32.wrapping_sub(modulus.0[0].wrapping_mul(inverse)));
        }
        let mut rr = Nat::small(1);
        for _ in 0..n.checked_mul(64).ok_or(Failure::Budget)? {
            rr.shl_one(work)?;
            if rr.compare(modulus) != Ordering::Less {
                rr.sub_assign(modulus);
            }
        }
        rr.0.resize(n, 0);
        let modulus = modulus.copy(work)?;
        let mut engine = Self {
            modulus,
            rr,
            one: Nat::small(0),
            n0: inverse.wrapping_neg(),
            n,
        };
        engine.one = engine.multiply(&Nat::small(1), &engine.rr, work)?;
        Ok(engine)
    }
    pub fn multiply(&self, a: &Nat, b: &Nat, work: &mut Work) -> Result<Nat> {
        work.product(self.n, self.n.checked_mul(2).ok_or(Failure::Budget)?)?;
        let mut t = Nat(work.words(
            self.n
                .checked_mul(2)
                .and_then(|v| v.checked_add(2))
                .ok_or(Failure::Allocation)?,
        )?);
        for i in 0..self.n {
            let mut carry = 0u64;
            let ai = a.0.get(i).copied().unwrap_or(0) as u64;
            for j in 0..self.n {
                let v = ai * b.0.get(j).copied().unwrap_or(0) as u64 + t.0[i + j] as u64 + carry;
                t.0[i + j] = v as u32;
                carry = v >> 32;
            }
            t.0[i + self.n] = carry as u32;
        }
        for i in 0..self.n {
            let m = t.0[i].wrapping_mul(self.n0) as u64;
            let mut carry = 0u64;
            for j in 0..self.n {
                let v = m * self.modulus.0[j] as u64 + t.0[i + j] as u64 + carry;
                t.0[i + j] = v as u32;
                carry = v >> 32;
            }
            for j in i + self.n..2 * self.n + 2 {
                let v = t.0[j] as u64 + carry;
                t.0[j] = v as u32;
                carry = v >> 32;
            }
        }
        let mut result = Nat(work.words(self.n)?);
        result.0.copy_from_slice(&t.0[self.n..2 * self.n]);
        // Select the reduced value without a secret-dependent branch.
        let mut minus = Nat(work.words(self.n)?);
        let mut borrow = 0u64;
        for i in 0..self.n {
            let a = result.0[i] as u64;
            let b = self.modulus.0[i] as u64 + borrow;
            minus.0[i] = a.wrapping_sub(b) as u32;
            borrow = u64::from(a < b);
        }
        let use_minus = u32::from(t.0[2 * self.n] != 0 || borrow == 0).wrapping_neg();
        for i in 0..self.n {
            result.0[i] ^= (result.0[i] ^ minus.0[i]) & use_minus;
        }
        Ok(result)
    }
    pub fn product(&self, a: &Nat, b: &Nat, work: &mut Work) -> Result<Nat> {
        let ar = a.rem(&self.modulus, work)?;
        let br = b.rem(&self.modulus, work)?;
        let am = self.multiply(&ar, &self.rr, work)?;
        let bm = self.multiply(&br, &self.rr, work)?;
        let c = self.multiply(&am, &bm, work)?;
        let mut out = self.multiply(&c, &Nat::small(1), work)?;
        out.trim();
        Ok(out)
    }
    pub fn pow(&self, base: &Nat, exp: &Nat, secret: bool, work: &mut Work) -> Result<Nat> {
        let base = base.rem(&self.modulus, work)?;
        let base = self.multiply(&base, &self.rr, work)?;
        let mut value = self.one.copy(work)?;
        let bits = if secret { self.n * 32 } else { exp.bits() };
        if exp.bits() > bits {
            return Err(Failure::Invalid);
        }
        for bit in (0..bits).rev() {
            let square = self.multiply(&value, &value, work)?;
            if secret {
                let product = self.multiply(&square, &base, work)?;
                let mask = exp.bit(bit).wrapping_neg();
                value = square;
                for i in 0..self.n {
                    value.0[i] ^= (value.0[i] ^ product.0[i]) & mask;
                }
            } else if exp.bit(bit) != 0 {
                value = self.multiply(&square, &base, work)?;
            } else {
                value = square;
            }
        }
        let mut out = self.multiply(&value, &Nat::small(1), work)?;
        out.trim();
        Ok(out)
    }
}

pub(super) struct Key {
    pub n: Nat,
    pub e: Nat,
    pub d: Option<Nat>,
    pub p: Option<Nat>,
    pub q: Option<Nat>,
    pub dp: Option<Nat>,
    pub dq: Option<Nat>,
    pub qi: Option<Nat>,
}
impl Key {
    pub fn public(&self, input: &Nat, work: &mut Work) -> Result<Nat> {
        if input.compare(&self.n) != Ordering::Less {
            return Err(Failure::Invalid);
        }
        Montgomery::new(&self.n, work)?.pow(input, &self.e, false, work)
    }
    pub fn validate(&self, work: &mut Work) -> Result<()> {
        if !self.n.is_odd()
            || !self.e.is_odd()
            || self.e.bits() < 2
            || self.e.compare(&self.n) != Ordering::Less
        {
            return Err(Failure::Invalid);
        }
        if let Some(d) = &self.d {
            let (Some(p), Some(q), Some(dp), Some(dq), Some(qi)) =
                (&self.p, &self.q, &self.dp, &self.dq, &self.qi)
            else {
                return Err(Failure::Invalid);
            };
            if !p.is_odd()
                || !q.is_odd()
                || p.is_one()
                || q.is_one()
                || p.compare(q) == Ordering::Equal
                || d.is_zero()
                || d.compare(&self.n) != Ordering::Less
            {
                return Err(Failure::Invalid);
            }
            if p.mul(q, work)?.compare(&self.n) != Ordering::Equal {
                return Err(Failure::Invalid);
            }
            let pm = p.sub(&Nat::small(1), work)?;
            let qm = q.sub(&Nat::small(1), work)?;
            if d.rem(&pm, work)?.compare(dp) != Ordering::Equal
                || d.rem(&qm, work)?.compare(dq) != Ordering::Equal
                || !self.e.mul(dp, work)?.rem(&pm, work)?.is_one()
                || !self.e.mul(dq, work)?.rem(&qm, work)?.is_one()
                || !q.mul(qi, work)?.rem(p, work)?.is_one()
            {
                return Err(Failure::Invalid);
            }
        } else if self.p.is_some()
            || self.q.is_some()
            || self.dp.is_some()
            || self.dq.is_some()
            || self.qi.is_some()
        {
            return Err(Failure::Invalid);
        }
        Ok(())
    }
    pub fn private(
        &self,
        input: &Nat,
        work: &mut Work,
        random: &mut dyn FnMut(&mut [u8]) -> Result<()>,
    ) -> Result<Nat> {
        if self.d.is_none() || input.compare(&self.n) != Ordering::Less {
            return Err(Failure::Invalid);
        }
        let (Some(p), Some(q), Some(dp), Some(dq), Some(qi)) =
            (&self.p, &self.q, &self.dp, &self.dq, &self.qi)
        else {
            return Err(Failure::Invalid);
        };
        let mn = Montgomery::new(&self.n, work)?;
        let (r, rinv) = loop {
            let mut bytes = RandomBytes(work.bytes(self.n.bits().div_ceil(8))?);
            random(&mut bytes)?;
            let r = Nat::from_be(&bytes, work)?;
            if r.is_zero() || r.is_one() || r.compare(&self.n) != Ordering::Less {
                continue;
            }
            if let Some(inverse) = r.inverse(&self.n, work)? {
                break (r, inverse);
            }
        };
        let re = mn.pow(&r, &self.e, false, work)?;
        let blinded = mn.product(input, &re, work)?;
        let mp = Montgomery::new(p, work)?;
        let mq = Montgomery::new(q, work)?;
        let m1 = mp.pow(&blinded, dp, true, work)?;
        let m2 = mq.pow(&blinded, dq, true, work)?;
        let m2p = m2.rem(p, work)?;
        let delta = m1.sub_mod(&m2p, p, work)?;
        let h = mp.product(&delta, qi, work)?;
        let combined = m2.add(&q.mul(&h, work)?, work)?;
        let output = mn.product(&combined, &rinv, work)?;
        // Reject a faulty CRT/key result before any plaintext/signature escapes.
        if mn.pow(&output, &self.e, false, work)?.compare(input) != Ordering::Equal {
            return Err(Failure::Invalid);
        }
        Ok(output)
    }
}

fn probable_prime(
    n: &Nat,
    work: &mut Work,
    random: &mut dyn FnMut(&mut [u8]) -> Result<()>,
) -> Result<bool> {
    if !n.is_odd() || n.bits() < 3 {
        return Ok(false);
    }
    // Cheap trial division precedes every modular exponentiation.
    for d in (3..2000u32).step_by(2) {
        if n.rem_small(d, work)? == 0 {
            return Ok(false);
        }
    }
    let minus = n.sub(&Nat::small(1), work)?;
    let mut d = minus.copy(work)?;
    let mut s = 0;
    while !d.is_odd() {
        d.shr_one();
        s += 1;
    }
    let mont = Montgomery::new(n, work)?;
    for _ in 0..64 {
        let a = loop {
            let mut bytes = RandomBytes(work.bytes(n.bits().div_ceil(8))?);
            random(&mut bytes)?;
            let excess = bytes.len() * 8 - n.bits();
            if excess != 0 {
                bytes[0] &= 0xff >> excess;
            }
            let a = Nat::from_be(&bytes, work)?;
            if a.bits() >= 2 && a.compare(&minus) == Ordering::Less {
                break a;
            }
        };
        let mut x = mont.pow(&a, &d, false, work)?;
        if x.is_one() || x.compare(&minus) == Ordering::Equal {
            continue;
        }
        let mut witness = true;
        for _ in 1..s {
            x = mont.product(&x, &x, work)?;
            if x.compare(&minus) == Ordering::Equal {
                witness = false;
                break;
            }
            if x.is_one() {
                return Ok(false);
            }
        }
        if witness {
            return Ok(false);
        }
    }
    Ok(true)
}

fn prime(
    bits: usize,
    work: &mut Work,
    random: &mut dyn FnMut(&mut [u8]) -> Result<()>,
) -> Result<Nat> {
    loop {
        let mut bytes = RandomBytes(work.bytes(bits.div_ceil(8))?);
        random(&mut bytes)?;
        let excess = bytes.len() * 8 - bits;
        bytes[0] &= 0xff >> excess;
        bytes[0] |= 1 << (7 - excess);
        if excess < 7 {
            bytes[0] |= 1 << (6 - excess);
        } else {
            bytes[1] |= 0x80;
        }
        let last = bytes.len() - 1;
        bytes[last] |= 1;
        let n = Nat::from_be(&bytes, work)?;
        if n.rem_small(65537, work)? != 1 && probable_prime(&n, work, random)? {
            return Ok(n);
        }
    }
}

pub(super) fn generate(
    bits: usize,
    work: &mut Work,
    random: &mut dyn FnMut(&mut [u8]) -> Result<()>,
) -> Result<Key> {
    if !(512..=16384).contains(&bits) || bits % 8 != 0 {
        return Err(Failure::Invalid);
    }
    let p = prime(bits.div_ceil(2), work, random)?;
    let q = loop {
        let candidate = prime(bits / 2, work, random)?;
        let gap = if candidate.compare(&p) == Ordering::Less {
            p.sub(&candidate, work)?
        } else {
            candidate.sub(&p, work)?
        };
        if gap.bits() > bits / 2 - 100 {
            break candidate;
        }
    };
    let n = p.mul(&q, work)?;
    let pm = p.sub(&Nat::small(1), work)?;
    let qm = q.sub(&Nat::small(1), work)?;
    let phi = pm.mul(&qm, work)?;
    let remainder = phi.rem_small(65537, work)?;
    let inverse = Nat::small(remainder)
        .inverse(&Nat::small(65537), work)?
        .ok_or(Failure::Invalid)?
        .0[0];
    let numerator = phi
        .mul(&Nat::small(65537 - inverse), work)?
        .add(&Nat::small(1), work)?;
    let d = numerator.div_small(65537, work)?;
    let dp = d.rem(&pm, work)?;
    let dq = d.rem(&qm, work)?;
    let qi = q.inverse(&p, work)?.ok_or(Failure::Invalid)?;
    Ok(Key {
        n,
        e: Nat::small(65537),
        d: Some(d),
        p: Some(p),
        q: Some(q),
        dp: Some(dp),
        dq: Some(dq),
        qi: Some(qi),
    })
}
