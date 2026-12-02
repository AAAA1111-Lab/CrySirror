//! Dependency-free RFC 1951 codec. All work and output growth have explicit
//! admission checks. The incremental decoder retains at most a 32 KiB window
//! plus the caller's bounded input chunk; it never buffers expanded content.

#[derive(Clone, Copy, Debug)]
pub(in crate::runtime) struct Limits {
    pub max_output: usize,
    pub max_work: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum CodecError {
    InvalidData(&'static str),
    OutputLimit,
    WorkLimit,
    Allocation,
    /// Internal incremental signal. Full-buffer entry points translate this
    /// into InvalidData, so incomplete streams cannot pass ZIP validation.
    NeedInput,
}
type Result<T> = std::result::Result<T, CodecError>;
#[derive(Debug)]
pub(in crate::runtime) struct Decoded {
    pub bytes: Vec<u8>,
    pub consumed: usize,
    pub work: u64,
}
#[derive(Debug)]
pub(in crate::runtime) struct Encoded {
    pub bytes: Vec<u8>,
    pub work: u64,
}
pub(in crate::runtime) struct Chunk {
    pub bytes: Vec<u8>,
    pub need_input: bool,
    pub done: bool,
}
fn bad(message: &'static str) -> CodecError {
    CodecError::InvalidData(message)
}
fn reserve<T>(v: &mut Vec<T>, additional: usize) -> Result<()> {
    v.try_reserve(additional)
        .map_err(|_| CodecError::Allocation)
}
fn charge(work: &mut u64, amount: u64, limit: u64) -> Result<()> {
    *work = work.checked_add(amount).ok_or(CodecError::WorkLimit)?;
    if *work > limit {
        Err(CodecError::WorkLimit)
    } else {
        Ok(())
    }
}
const LENGTHS: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_BITS: [usize; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DISTANCES: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DISTANCE_BITS: [usize; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

#[derive(Clone)]
struct Huffman {
    counts: [u16; 16],
    first: [u16; 16],
    offsets: [u16; 16],
    symbols: Vec<u16>,
}
impl Huffman {
    fn new(lengths: &[u8], allow_single: bool) -> Result<Self> {
        let mut counts = [0u16; 16];
        for &n in lengths {
            if n > 15 {
                return Err(bad("Huffman length exceeds 15"));
            }
            counts[n as usize] += 1;
        }
        counts[0] = 0;
        let mut left = 1i32;
        for &count in &counts[1..] {
            left = (left << 1) - i32::from(count);
            if left < 0 {
                return Err(bad("oversubscribed Huffman tree"));
            }
        }
        let size: usize = counts.iter().map(|&n| n as usize).sum();
        if size == 0 || (left != 0 && !(allow_single && size == 1 && counts[1] == 1)) {
            return Err(bad("incomplete Huffman tree"));
        }
        let mut first = [0u16; 16];
        let mut offsets = [0u16; 16];
        for n in 1..16 {
            first[n] = (first[n - 1] + counts[n - 1]) << 1;
            offsets[n] = offsets[n - 1] + counts[n - 1];
        }
        let mut symbols = Vec::new();
        reserve(&mut symbols, size)?;
        symbols.resize(size, 0);
        let mut next = offsets;
        for (symbol, &n) in lengths.iter().enumerate() {
            if n != 0 {
                symbols[next[n as usize] as usize] = symbol as u16;
                next[n as usize] += 1;
            }
        }
        Ok(Self {
            counts,
            first,
            offsets,
            symbols,
        })
    }
    fn read(&self, d: &mut Decoder, limit: u64) -> Result<u16> {
        let mut code = 0u16;
        for n in 1..16 {
            code = (code << 1) | d.bits(1, limit)? as u16;
            if code >= self.first[n] && code - self.first[n] < self.counts[n] {
                return Ok(self.symbols[(self.offsets[n] + code - self.first[n]) as usize]);
            }
        }
        Err(bad("invalid Huffman code"))
    }
}
fn fixed_lengths() -> (Vec<u8>, Vec<u8>) {
    let mut literal = vec![8; 288];
    literal[144..256].fill(9);
    literal[256..280].fill(7);
    (literal, vec![5; 32])
}

/// State is serializable to traced managed bytes. No native object identity or
/// reference is retained outside the managed heap between Stream callbacks.
pub(in crate::runtime) struct Decoder {
    input: Vec<u8>,
    bit: usize,
    consumed: usize,
    window: Vec<u8>,
    next: usize,
    phase: u8, // 0 block header, 1 stored bytes, 2 Huffman, 3 copy, 4 done
    last: bool,
    remaining: usize,
    distance: usize,
    literal_lengths: Vec<u8>,
    distance_lengths: Vec<u8>,
    literal: Option<Huffman>,
    distances: Option<Huffman>,
    pub total: usize,
    pub work: u64,
    pub failed_output: Vec<u8>,
}
impl Decoder {
    pub fn new() -> Self {
        Self {
            input: Vec::new(),
            bit: 0,
            consumed: 0,
            window: Vec::new(),
            next: 0,
            phase: 0,
            last: false,
            remaining: 0,
            distance: 0,
            literal_lengths: Vec::new(),
            distance_lengths: Vec::new(),
            literal: None,
            distances: None,
            total: 0,
            work: 0,
            failed_output: Vec::new(),
        }
    }
    pub fn feed(&mut self, bytes: &[u8]) -> Result<()> {
        self.compact()?;
        reserve(&mut self.input, bytes.len())?;
        self.input.extend_from_slice(bytes);
        Ok(())
    }
    fn compact(&mut self) -> Result<()> {
        let n = self.bit / 8;
        if n > 0 {
            let consumed = self
                .consumed
                .checked_add(n)
                .ok_or(CodecError::OutputLimit)?;
            self.input.drain(..n);
            self.consumed = consumed;
            self.bit %= 8;
        }
        Ok(())
    }
    fn bits(&mut self, n: usize, limit: u64) -> Result<u32> {
        if n > self.input.len().saturating_mul(8).saturating_sub(self.bit) {
            return Err(CodecError::NeedInput);
        }
        charge(&mut self.work, n as u64 + 1, limit)?;
        let mut result = 0;
        for i in 0..n {
            result |= u32::from((self.input[self.bit / 8] >> (self.bit % 8)) & 1) << i;
            self.bit += 1;
        }
        Ok(result)
    }
    fn align(&mut self) {
        self.bit = (self.bit + 7) & !7;
    }
    fn header(&mut self, limits: Limits) -> Result<()> {
        let last = self.bits(1, limits.max_work)? != 0;
        let kind = self.bits(2, limits.max_work)?;
        let (literals, distances) = match kind {
            0 => {
                self.align();
                let count = self.bits(16, limits.max_work)? as usize;
                let complement = self.bits(16, limits.max_work)? as usize;
                if count ^ complement != 0xffff {
                    return Err(bad("invalid stored block complement"));
                }
                self.remaining = count;
                self.last = last;
                self.phase = 1;
                return Ok(());
            }
            1 => fixed_lengths(),
            2 => {
                let nl = self.bits(5, limits.max_work)? as usize + 257;
                let nd = self.bits(5, limits.max_work)? as usize + 1;
                let nc = self.bits(4, limits.max_work)? as usize + 4;
                if nl > 286 {
                    return Err(bad("reserved literal alphabet size"));
                }
                const ORDER: [usize; 19] = [
                    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
                ];
                let mut lengths = [0; 19];
                for &at in &ORDER[..nc] {
                    lengths[at] = self.bits(3, limits.max_work)? as u8;
                }
                let codes = Huffman::new(&lengths, false)?;
                let mut lengths = Vec::new();
                reserve(&mut lengths, nl + nd)?;
                while lengths.len() < nl + nd {
                    let symbol = codes.read(self, limits.max_work)?;
                    if symbol <= 15 {
                        lengths.push(symbol as u8);
                        continue;
                    }
                    let (value, count) = match symbol {
                        16 => (
                            *lengths
                                .last()
                                .ok_or_else(|| bad("repeat has no previous length"))?,
                            self.bits(2, limits.max_work)? as usize + 3,
                        ),
                        17 => (0, self.bits(3, limits.max_work)? as usize + 3),
                        18 => (0, self.bits(7, limits.max_work)? as usize + 11),
                        _ => return Err(bad("invalid length alphabet symbol")),
                    };
                    if count > nl + nd - lengths.len() {
                        return Err(bad("code repeat exceeds alphabet"));
                    }
                    lengths.resize(lengths.len() + count, value);
                }
                if lengths[256] == 0 {
                    return Err(bad("missing end-of-block code"));
                }
                (lengths[..nl].to_vec(), lengths[nl..].to_vec())
            }
            _ => return Err(bad("reserved block type")),
        };
        self.literal = Some(Huffman::new(&literals, true)?);
        self.distances = if distances.iter().all(|&n| n == 0) {
            None
        } else {
            Some(Huffman::new(&distances, true)?)
        };
        self.literal_lengths = literals;
        self.distance_lengths = distances;
        self.last = last;
        self.phase = 2;
        Ok(())
    }
    fn emit(&mut self, out: &mut Vec<u8>, byte: u8, limits: Limits) -> Result<()> {
        if self.total >= limits.max_output {
            return Err(CodecError::OutputLimit);
        }
        charge(&mut self.work, 1, limits.max_work)?;
        reserve(out, 1)?;
        if self.window.len() < 32768 {
            reserve(&mut self.window, 1)?;
            self.window.push(byte);
        } else {
            self.window[self.next] = byte;
        }
        self.next = (self.next + 1) & 32767;
        self.total += 1;
        out.push(byte);
        Ok(())
    }
    fn step(&mut self, out: &mut Vec<u8>, limits: Limits) -> Result<()> {
        match self.phase {
            0 => self.header(limits),
            1 => {
                if self.remaining == 0 {
                    self.phase = if self.last { 4 } else { 0 };
                    return Ok(());
                }
                let byte = self.bits(8, limits.max_work)? as u8;
                self.emit(out, byte, limits)?;
                self.remaining -= 1;
                Ok(())
            }
            2 => {
                // Moving the immutable table out avoids aliasing the bit cursor.
                let literals = self
                    .literal
                    .take()
                    .ok_or_else(|| bad("missing literal tree"))?;
                let symbol = literals.read(self, limits.max_work);
                self.literal = Some(literals);
                match symbol? {
                    byte @ 0..=255 => self.emit(out, byte as u8, limits),
                    256 => {
                        self.phase = if self.last { 4 } else { 0 };
                        Ok(())
                    }
                    code @ 257..=285 => {
                        let at = code as usize - 257;
                        let count =
                            LENGTHS[at] + self.bits(LENGTH_BITS[at], limits.max_work)? as usize;
                        let distances = self
                            .distances
                            .take()
                            .ok_or_else(|| bad("length without distance alphabet"))?;
                        let symbol = distances.read(self, limits.max_work);
                        self.distances = Some(distances);
                        let at = symbol? as usize;
                        if at >= 30 {
                            return Err(bad("reserved distance code"));
                        }
                        let distance =
                            DISTANCES[at] + self.bits(DISTANCE_BITS[at], limits.max_work)? as usize;
                        if distance > self.window.len() {
                            return Err(bad("distance outside initialized window"));
                        }
                        self.remaining = count;
                        self.distance = distance;
                        self.phase = 3;
                        Ok(())
                    }
                    _ => Err(bad("reserved length code")),
                }
            }
            3 => {
                let at = if self.window.len() < 32768 {
                    self.window.len() - self.distance
                } else {
                    (self.next + 32768 - self.distance) & 32767
                };
                let byte = self.window[at];
                self.emit(out, byte, limits)?;
                self.remaining -= 1;
                if self.remaining == 0 {
                    self.phase = 2;
                }
                Ok(())
            }
            4 => Ok(()),
            _ => Err(bad("invalid decoder state")),
        }
    }
    pub fn read(&mut self, max: usize, limits: Limits) -> Result<Chunk> {
        let mut bytes = Vec::new();
        let mut need_input = false;
        while self.phase != 4 && bytes.len() < max {
            let start = self.bit;
            match self.step(&mut bytes, limits) {
                Err(CodecError::NeedInput) => {
                    self.bit = start;
                    need_input = true;
                    break;
                }
                Err(error) => {
                    self.failed_output = bytes;
                    return Err(error);
                }
                Ok(()) => {}
            }
        }
        self.compact()?;
        self.consumed()?;
        Ok(Chunk {
            bytes,
            need_input,
            done: self.phase == 4,
        })
    }
    pub fn consumed(&self) -> Result<usize> {
        self.consumed
            .checked_add((self.bit + 7) / 8)
            .ok_or(CodecError::OutputLimit)
    }
    pub fn take_unused(&mut self) -> Result<Vec<u8>> {
        self.align();
        self.compact()?;
        Ok(std::mem::take(&mut self.input))
    }
    pub fn save(&self) -> Result<Vec<u8>> {
        let mut w = StateWriter::new();
        w.byte(self.phase);
        w.byte(u8::from(self.last));
        for n in [
            self.bit,
            self.consumed,
            self.next,
            self.remaining,
            self.distance,
            self.total,
        ] {
            w.number(n as u64);
        }
        w.number(self.work);
        for bytes in [
            &self.input,
            &self.window,
            &self.literal_lengths,
            &self.distance_lengths,
        ] {
            w.bytes(bytes)?;
        }
        Ok(w.data)
    }
    pub fn restore(bytes: &[u8]) -> Result<Self> {
        let mut r = StateReader::new(bytes);
        let phase = r.byte()?;
        let last = r.byte()? != 0;
        let bit = r.size()?;
        let consumed = r.size()?;
        let next = r.size()?;
        let remaining = r.size()?;
        let distance = r.size()?;
        let total = r.size()?;
        let work = r.number()?;
        let input = r.bytes()?.to_vec();
        let window = r.bytes()?.to_vec();
        let literal_lengths = r.bytes()?.to_vec();
        let distance_lengths = r.bytes()?.to_vec();
        if !r.done()
            || phase > 4
            || bit > input.len().saturating_mul(8)
            || window.len() > 32768
            || next >= 32768
            || literal_lengths.len() > 288
            || distance_lengths.len() > 32
            || phase == 3 && (remaining == 0 || distance == 0 || distance > window.len())
        {
            return Err(bad("invalid serialized decoder"));
        }
        let literal = if literal_lengths.is_empty() {
            None
        } else {
            Some(Huffman::new(&literal_lengths, true)?)
        };
        let distances = if distance_lengths.iter().all(|&n| n == 0) {
            None
        } else {
            Some(Huffman::new(&distance_lengths, true)?)
        };
        Ok(Self {
            input,
            bit,
            consumed,
            window,
            next,
            phase,
            last,
            remaining,
            distance,
            literal_lengths,
            distance_lengths,
            literal,
            distances,
            total,
            work,
            failed_output: Vec::new(),
        })
    }
}

pub(in crate::runtime) fn inflate_raw(input: &[u8], limits: Limits) -> Result<Decoded> {
    let mut decoder = Decoder::new();
    let mut position = 0;
    let mut bytes = Vec::new();
    loop {
        let chunk = decoder.read(8192, limits)?;
        reserve(&mut bytes, chunk.bytes.len())?;
        bytes.extend_from_slice(&chunk.bytes);
        if chunk.done {
            return Ok(Decoded {
                bytes,
                consumed: decoder.consumed()?,
                work: decoder.work,
            });
        }
        if chunk.need_input {
            if position == input.len() {
                return Err(bad("truncated DEFLATE stream"));
            }
            let end = position.saturating_add(8192).min(input.len());
            decoder.feed(&input[position..end])?;
            position = end;
        }
    }
}

pub(in crate::runtime) fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    crc
}
pub(in crate::runtime) fn crc32(bytes: &[u8]) -> u32 {
    !crc32_update(!0, bytes)
}
pub(in crate::runtime) fn adler32_update(adler: u32, bytes: &[u8]) -> u32 {
    let mut a = adler & 0xffff;
    let mut b = adler >> 16;
    for chunk in bytes.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

pub(in crate::runtime) struct Encoder {
    history: Vec<u8>,
    bits: u32,
    count: u8,
    pub work: u64,
    pub total_output: usize,
    pub finished: bool,
}
impl Encoder {
    pub fn new() -> Self {
        Self {
            history: Vec::new(),
            bits: 0,
            count: 0,
            work: 0,
            total_output: 0,
            finished: false,
        }
    }
    fn output(&mut self, out: &mut Vec<u8>, byte: u8, limits: Limits) -> Result<()> {
        if self.total_output >= limits.max_output {
            return Err(CodecError::OutputLimit);
        }
        charge(&mut self.work, 1, limits.max_work)?;
        reserve(out, 1)?;
        out.push(byte);
        self.total_output += 1;
        Ok(())
    }
    fn bits(&mut self, out: &mut Vec<u8>, value: u32, count: u8, limits: Limits) -> Result<()> {
        self.bits |= value << self.count;
        self.count += count;
        while self.count >= 8 {
            self.output(out, self.bits as u8, limits)?;
            self.bits >>= 8;
            self.count -= 8;
        }
        Ok(())
    }
    fn align(&mut self, out: &mut Vec<u8>, limits: Limits) -> Result<()> {
        if self.count > 0 {
            self.bits(out, 0, 8 - self.count, limits)?;
        }
        Ok(())
    }
    fn code(&mut self, out: &mut Vec<u8>, symbol: usize, limits: Limits) -> Result<()> {
        let (value, n) = match symbol {
            0..=143 => (symbol as u32 + 0x30, 8),
            144..=255 => (symbol as u32 - 144 + 0x190, 9),
            256..=279 => (symbol as u32 - 256, 7),
            280..=287 => (symbol as u32 - 280 + 0xc0, 8),
            _ => return Err(bad("invalid encoder symbol")),
        };
        self.bits(out, value.reverse_bits() >> (32 - n), n, limits)
    }
    fn pair(
        &mut self,
        out: &mut Vec<u8>,
        length: usize,
        distance: usize,
        limits: Limits,
    ) -> Result<()> {
        let at = (0..29)
            .rev()
            .find(|&n| length >= LENGTHS[n])
            .ok_or_else(|| bad("invalid match length"))?;
        self.code(out, 257 + at, limits)?;
        self.bits(
            out,
            (length - LENGTHS[at]) as u32,
            LENGTH_BITS[at] as u8,
            limits,
        )?;
        let at = (0..30)
            .rev()
            .find(|&n| distance >= DISTANCES[n])
            .ok_or_else(|| bad("invalid match distance"))?;
        self.bits(out, (at as u32).reverse_bits() >> 27, 5, limits)?;
        self.bits(
            out,
            (distance - DISTANCES[at]) as u32,
            DISTANCE_BITS[at] as u8,
            limits,
        )
    }
    fn remember(&mut self, input: &[u8]) -> Result<()> {
        let keep = input.len().min(32768);
        if input.len() >= 32768 {
            self.history.clear();
        } else if self.history.len() + keep > 32768 {
            self.history.drain(..self.history.len() + keep - 32768);
        }
        reserve(&mut self.history, keep)?;
        self.history.extend_from_slice(&input[input.len() - keep..]);
        Ok(())
    }
    fn block(
        &mut self,
        out: &mut Vec<u8>,
        input: &[u8],
        level: u8,
        final_block: bool,
        limits: Limits,
    ) -> Result<()> {
        charge(&mut self.work, input.len() as u64 + 1, limits.max_work)?;
        if level == 0 {
            if input.len() > 65535 {
                return Err(bad("stored block exceeds 65535"));
            }
            self.bits(out, u32::from(final_block), 3, limits)?;
            self.align(out, limits)?;
            let n = input.len() as u16;
            for byte in n
                .to_le_bytes()
                .into_iter()
                .chain((!n).to_le_bytes())
                .chain(input.iter().copied())
            {
                self.output(out, byte, limits)?;
            }
            self.remember(input)?;
            return Ok(());
        }
        self.bits(out, u32::from(final_block) | 2, 3, limits)?;
        let mut data = Vec::new();
        reserve(&mut data, self.history.len() + input.len())?;
        data.extend_from_slice(&self.history);
        data.extend_from_slice(input);
        let start = self.history.len();
        let mut heads = [-1i32; 4096];
        let mut previous = Vec::new();
        reserve(&mut previous, data.len())?;
        previous.resize(data.len(), -1i32);
        fn hash(bytes: &[u8], p: usize) -> usize {
            ((usize::from(bytes[p]) * 251 + usize::from(bytes[p + 1])) * 251
                + usize::from(bytes[p + 2]))
                & 4095
        }
        for p in 0..start {
            if p + 2 < data.len() {
                let h = hash(&data, p);
                previous[p] = heads[h];
                heads[h] = p as i32;
            }
        }
        let mut p = start;
        let effort = match level {
            1 => 4,
            2 => 32,
            _ => 128,
        };
        while p < data.len() {
            let mut best = 0;
            let mut distance = 0;
            if p + 2 < data.len() {
                let mut candidate = heads[hash(&data, p)];
                let mut attempts = 0;
                while candidate >= 0 && attempts < effort {
                    let q = candidate as usize;
                    if p - q > 32768 {
                        break;
                    }
                    charge(&mut self.work, 1, limits.max_work)?;
                    let max = 258.min(data.len() - p);
                    let mut n = 0;
                    while n < max && data[q + n] == data[p + n] {
                        charge(&mut self.work, 1, limits.max_work)?;
                        n += 1;
                    }
                    if n > best {
                        best = n;
                        distance = p - q;
                        if best == max {
                            break;
                        }
                    }
                    candidate = previous[q];
                    attempts += 1;
                }
            }
            let count = if best >= 3 {
                self.pair(out, best, distance, limits)?;
                best
            } else {
                self.code(out, data[p] as usize, limits)?;
                1
            };
            for at in p..p + count {
                if at + 2 < data.len() {
                    let h = hash(&data, at);
                    previous[at] = heads[h];
                    heads[h] = at as i32;
                }
            }
            p += count;
        }
        self.code(out, 256, limits)?;
        self.remember(input)?;
        Ok(())
    }
    pub fn write(&mut self, input: &[u8], level: u8, limits: Limits) -> Result<Vec<u8>> {
        if self.finished {
            return Err(bad("encoder is finished"));
        }
        if level > 3 {
            return Err(bad("invalid compression level"));
        }
        let mut out = Vec::new();
        for chunk in input.chunks(8192) {
            self.block(&mut out, chunk, level, false, limits)?;
        }
        Ok(out)
    }
    pub fn flush(&mut self, limits: Limits) -> Result<Vec<u8>> {
        if self.finished {
            return Err(bad("encoder is finished"));
        }
        let mut out = Vec::new();
        self.block(&mut out, &[], 0, false, limits)?;
        Ok(out)
    }
    pub fn finish(&mut self, limits: Limits) -> Result<Vec<u8>> {
        if self.finished {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        self.block(&mut out, &[], 1, true, limits)?;
        self.align(&mut out, limits)?;
        self.finished = true;
        Ok(out)
    }
    pub fn save(&self) -> Result<Vec<u8>> {
        let mut w = StateWriter::new();
        w.number(self.bits as u64);
        w.byte(self.count);
        w.number(self.work);
        w.number(self.total_output as u64);
        w.byte(u8::from(self.finished));
        w.bytes(&self.history)?;
        Ok(w.data)
    }
    pub fn restore(bytes: &[u8]) -> Result<Self> {
        let mut r = StateReader::new(bytes);
        let bits = r.number()?;
        let count = r.byte()?;
        let work = r.number()?;
        let total_output = r.size()?;
        let finished = r.byte()? != 0;
        let history = r.bytes()?.to_vec();
        if !r.done() || count > 7 || bits >= (1u64 << count) || history.len() > 32768 {
            return Err(bad("invalid encoder state"));
        }
        Ok(Self {
            bits: bits as u32,
            count,
            work,
            total_output,
            finished,
            history,
        })
    }
}
pub(in crate::runtime) fn deflate_raw(input: &[u8], level: u8, limits: Limits) -> Result<Encoded> {
    let mut encoder = Encoder::new();
    let mut bytes = encoder.write(input, level, limits)?;
    let tail = encoder.finish(limits)?;
    reserve(&mut bytes, tail.len())?;
    bytes.extend(tail);
    Ok(Encoded {
        bytes,
        work: encoder.work,
    })
}

pub(super) struct StateWriter {
    pub data: Vec<u8>,
}
impl StateWriter {
    pub fn new() -> Self {
        Self { data: Vec::new() }
    }
    pub fn byte(&mut self, b: u8) {
        self.data.push(b);
    }
    pub fn number(&mut self, n: u64) {
        self.data.extend_from_slice(&n.to_le_bytes());
    }
    pub fn bytes(&mut self, bytes: &[u8]) -> Result<()> {
        reserve(
            &mut self.data,
            bytes.len().checked_add(8).ok_or(CodecError::Allocation)?,
        )?;
        self.number(bytes.len() as u64);
        self.data.extend_from_slice(bytes);
        Ok(())
    }
}
pub(super) struct StateReader<'a> {
    data: &'a [u8],
    position: usize,
}
impl<'a> StateReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }
    pub fn byte(&mut self) -> Result<u8> {
        let value = *self
            .data
            .get(self.position)
            .ok_or_else(|| bad("truncated codec state"))?;
        self.position += 1;
        Ok(value)
    }
    pub fn number(&mut self) -> Result<u64> {
        let mut bytes = [0; 8];
        for byte in &mut bytes {
            *byte = self.byte()?;
        }
        Ok(u64::from_le_bytes(bytes))
    }
    pub fn size(&mut self) -> Result<usize> {
        usize::try_from(self.number()?).map_err(|_| bad("codec state size overflow"))
    }
    pub fn bytes(&mut self) -> Result<&'a [u8]> {
        let n = self.size()?;
        if n > self.data.len().saturating_sub(self.position) {
            return Err(bad("truncated codec state bytes"));
        }
        let value = &self.data[self.position..self.position + n];
        self.position += n;
        Ok(value)
    }
    pub fn done(&self) -> bool {
        self.position == self.data.len()
    }
}

#[cfg(test)]
mod position_tests {
    use super::*;
    #[test]
    fn dev30_compression_stream_position_overflow_is_a_checked_resource_failure() {
        // Models a long-running stream at the native address-space boundary,
        // including 32-bit hosts, without allocating a huge source buffer.
        let mut decoder = Decoder::new();
        decoder.consumed = usize::MAX;
        decoder.feed(&[3, 0]).unwrap();
        assert!(matches!(
            decoder.read(
                1,
                Limits {
                    max_output: 0,
                    max_work: 1000
                }
            ),
            Err(CodecError::OutputLimit)
        ));
    }
}
