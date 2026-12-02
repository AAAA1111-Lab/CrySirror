//! RFC 1950/1952 framing around the bounded, incremental RFC 1951 engine.
use super::codec::{self, CodecError, Decoder, Encoder, Limits, StateReader, StateWriter};
type Result<T> = std::result::Result<T, CodecError>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Format {
    Raw,
    Zlib,
    Gzip,
}
impl Format {
    fn number(self) -> u8 {
        match self {
            Self::Raw => 0,
            Self::Zlib => 1,
            Self::Gzip => 2,
        }
    }
    fn from(n: u8) -> Result<Self> {
        match n {
            0 => Ok(Self::Raw),
            1 => Ok(Self::Zlib),
            2 => Ok(Self::Gzip),
            _ => Err(bad("invalid frame format")),
        }
    }
}
fn bad(s: &'static str) -> CodecError {
    CodecError::InvalidData(s)
}
pub(super) struct FrameChunk {
    pub bytes: Vec<u8>,
    pub need_input: bool,
    pub done: bool,
}
pub(super) struct FrameDecoder {
    pub format: Format,
    raw: Decoder,
    input: Vec<u8>,
    at: usize,
    phase: u8,
    flags: u8,
    remaining: usize,
    header_crc: u32,
    checksum: u32,
    member_size: u32,
    before_member: usize,
    pub total: usize,
    pub work: u64,
    pub consumed: usize,
    truncated: bool,
    pub failed_output: Vec<u8>,
    needs_input: bool,
}
impl FrameDecoder {
    pub fn new(format: Format) -> Self {
        Self {
            format,
            raw: Decoder::new(),
            input: Vec::new(),
            at: 0,
            phase: if format == Format::Raw { 6 } else { 0 },
            flags: 0,
            remaining: 0,
            header_crc: !0,
            checksum: if format == Format::Zlib { 1 } else { !0 },
            member_size: 0,
            before_member: 0,
            total: 0,
            work: 0,
            consumed: 0,
            truncated: false,
            failed_output: Vec::new(),
            needs_input: true,
        }
    }
    fn compact(&mut self) -> Result<()> {
        if self.at > 0 {
            let consumed = self
                .consumed
                .checked_add(self.at)
                .ok_or(CodecError::OutputLimit)?;
            self.input.drain(..self.at);
            self.consumed = consumed;
            self.at = 0;
        }
        Ok(())
    }
    pub fn feed(&mut self, bytes: &[u8]) -> Result<()> {
        self.compact()?;
        self.input
            .try_reserve(bytes.len())
            .map_err(|_| CodecError::Allocation)?;
        self.input.extend_from_slice(bytes);
        self.needs_input = false;
        Ok(())
    }
    fn charge(&mut self, n: usize, limits: Limits) -> Result<()> {
        self.work = self
            .work
            .checked_add(n as u64)
            .ok_or(CodecError::WorkLimit)?;
        if self.work > limits.max_work {
            Err(CodecError::WorkLimit)
        } else {
            Ok(())
        }
    }
    fn exact(&mut self, n: usize, header: bool, limits: Limits) -> Result<Vec<u8>> {
        if n > self.input.len() - self.at {
            return Err(CodecError::NeedInput);
        }
        self.charge(n, limits)?;
        let bytes = self.input[self.at..self.at + n].to_vec();
        self.at += n;
        if header {
            self.header_crc = codec::crc32_update(self.header_crc, &bytes);
        }
        Ok(bytes)
    }
    fn header(&mut self, limits: Limits) -> Result<()> {
        match self.phase {
            0 if self.format == Format::Zlib => {
                let h = self.exact(2, false, limits)?;
                if h[0] & 15 != 8
                    || h[0] >> 4 > 7
                    || (u16::from(h[0]) * 256 + u16::from(h[1])) % 31 != 0
                {
                    return Err(bad("invalid zlib header"));
                }
                if h[1] & 32 != 0 {
                    return Err(bad("zlib preset dictionary is not supported"));
                }
                self.phase = 6;
            }
            0 => {
                let available = &self.input[self.at..];
                if available.len() >= 2 && (available[0] != 31 || available[1] != 139)
                    || available.len() >= 3 && available[2] != 8
                    || available.len() >= 4 && available[3] & 0xe0 != 0
                {
                    return Err(bad("invalid gzip header"));
                }
                let h = self.exact(10, true, limits)?;
                if h[0] != 31 || h[1] != 139 || h[2] != 8 || h[3] & 0xe0 != 0 {
                    return Err(bad("invalid gzip header"));
                }
                self.flags = h[3];
                self.phase = 1;
            }
            1 => {
                if self.flags & 4 != 0 {
                    let h = self.exact(2, true, limits)?;
                    self.remaining = u16::from_le_bytes([h[0], h[1]]) as usize;
                }
                self.phase = 2;
            }
            2 => {
                if self.remaining > 0 {
                    let n = self.remaining.min(self.input.len() - self.at);
                    if n == 0 {
                        return Err(CodecError::NeedInput);
                    }
                    self.charge(n, limits)?;
                    self.header_crc =
                        codec::crc32_update(self.header_crc, &self.input[self.at..self.at + n]);
                    self.at += n;
                    self.remaining -= n;
                }
                if self.remaining == 0 {
                    self.phase = 3;
                }
            }
            3 | 4 => {
                let flag = if self.phase == 3 { 8 } else { 16 };
                if self.flags & flag == 0 {
                    self.phase += 1;
                    return Ok(());
                }
                if self.at == self.input.len() {
                    return Err(CodecError::NeedInput);
                }
                let end = self.input[self.at..]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|p| p + 1);
                let n = end.unwrap_or(self.input.len() - self.at);
                self.charge(n, limits)?;
                self.header_crc =
                    codec::crc32_update(self.header_crc, &self.input[self.at..self.at + n]);
                self.at += n;
                if end.is_some() {
                    self.phase += 1;
                }
            }
            5 => {
                if self.flags & 2 != 0 {
                    let crc = self.exact(2, false, limits)?;
                    if u16::from_le_bytes([crc[0], crc[1]]) != !self.header_crc as u16 {
                        return Err(bad("gzip header CRC mismatch"));
                    }
                }
                self.phase = 6;
            }
            _ => return Err(bad("invalid framing phase")),
        }
        Ok(())
    }
    pub fn read(&mut self, max: usize, eof: bool, limits: Limits) -> Result<FrameChunk> {
        self.read_policy(max, eof, limits, true)
    }
    pub fn read_policy(
        &mut self,
        max: usize,
        eof: bool,
        limits: Limits,
        strict: bool,
    ) -> Result<FrameChunk> {
        let mut bytes = Vec::new();
        let mut need_input = false;
        while bytes.len() < max && self.phase != 9 {
            let operation = if self.phase <= 5 {
                self.header(limits)
            } else if self.phase == 6 {
                if self.at != self.input.len() {
                    self.raw.feed(&self.input[self.at..])?;
                    self.consumed = self
                        .consumed
                        .checked_add(self.at)
                        .ok_or(CodecError::OutputLimit)?;
                    self.at = self.input.len();
                    // Compressed byte ownership moves to raw. Frame accounting
                    // adds only exact consumed raw bytes when the member ends.
                    self.input.clear();
                    self.at = 0;
                }
                let prior_work = self.raw.work;
                let raw_limits = Limits {
                    max_output: limits.max_output.saturating_sub(self.before_member),
                    max_work: prior_work.saturating_add(limits.max_work.saturating_sub(self.work)),
                };
                let result = self.raw.read(max - bytes.len(), raw_limits);
                self.charge((self.raw.work - prior_work) as usize, limits)?;
                let chunk = match result {
                    Ok(chunk) => chunk,
                    Err(error) => {
                        bytes
                            .try_reserve(self.raw.failed_output.len())
                            .map_err(|_| CodecError::Allocation)?;
                        bytes.append(&mut self.raw.failed_output);
                        self.failed_output = bytes;
                        return Err(error);
                    }
                };
                self.checksum = if self.format == Format::Zlib {
                    codec::adler32_update(self.checksum, &chunk.bytes)
                } else {
                    codec::crc32_update(self.checksum, &chunk.bytes)
                };
                self.member_size = self.member_size.wrapping_add(chunk.bytes.len() as u32);
                self.total = self
                    .total
                    .checked_add(chunk.bytes.len())
                    .ok_or(CodecError::OutputLimit)?;
                bytes
                    .try_reserve(chunk.bytes.len())
                    .map_err(|_| CodecError::Allocation)?;
                bytes.extend(chunk.bytes);
                if chunk.done {
                    self.consumed = self
                        .consumed
                        .checked_add(self.raw.consumed()?)
                        .ok_or(CodecError::OutputLimit)?;
                    self.input = self.raw.take_unused()?;
                    self.at = 0;
                    self.phase = if self.format == Format::Raw { 9 } else { 7 };
                    Ok(())
                } else if chunk.need_input {
                    Err(CodecError::NeedInput)
                } else {
                    Ok(())
                }
            } else if self.phase == 7 {
                let count = if self.format == Format::Zlib { 4 } else { 8 };
                match self.exact(count, false, limits) {
                    Ok(tail) => {
                        if self.format == Format::Zlib {
                            if u32::from_be_bytes(tail[..4].try_into().unwrap()) != self.checksum {
                                self.failed_output = bytes;
                                return Err(bad("zlib Adler-32 mismatch"));
                            }
                            self.phase = 9;
                        } else {
                            if u32::from_le_bytes(tail[..4].try_into().unwrap()) != !self.checksum {
                                self.failed_output = bytes;
                                return Err(bad("gzip CRC-32 mismatch"));
                            }
                            if u32::from_le_bytes(tail[4..].try_into().unwrap()) != self.member_size
                            {
                                self.failed_output = bytes;
                                return Err(bad("gzip ISIZE mismatch"));
                            }
                            self.phase = 8;
                        }
                        Ok(())
                    }
                    Err(error) => Err(error),
                }
            } else if self.phase == 8 {
                if self.at == self.input.len() {
                    if eof {
                        self.phase = 9;
                        Ok(())
                    } else {
                        Err(CodecError::NeedInput)
                    }
                } else if !strict
                    && (self.input[self.at] != 31
                        || self.input.len() - self.at >= 2
                            && self.input[self.at..self.at + 2] != [31, 139])
                {
                    // CLR's gzip reader stops at non-member trailing bytes.
                    self.phase = 9;
                    Ok(())
                } else if !strict && self.input.len() - self.at == 1 && !eof {
                    Err(CodecError::NeedInput)
                } else {
                    self.raw = Decoder::new();
                    self.before_member = self.total;
                    self.checksum = !0;
                    self.member_size = 0;
                    self.header_crc = !0;
                    self.phase = 0;
                    Ok(())
                }
            } else {
                return Err(bad("invalid frame decoder"));
            };
            match operation {
                Err(CodecError::NeedInput) => {
                    // Normal partial reads return output promptly. A later Read
                    // validates a trailer; consumers reading to EOF see errors.
                    if eof {
                        if !strict {
                            self.phase = 9;
                            self.truncated = true;
                            break;
                        }
                        if bytes.is_empty() {
                            return Err(bad("truncated compressed stream"));
                        }
                        break;
                    }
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
        self.needs_input = need_input;
        Ok(FrameChunk {
            bytes,
            need_input,
            done: self.phase == 9,
        })
    }
    pub fn is_done(&self) -> bool {
        self.phase == 9 && !self.truncated
    }
    pub fn is_truncated(&self) -> bool {
        self.truncated
    }
    pub fn wants_input(&self) -> bool {
        self.needs_input && self.phase != 9
    }
    pub fn save(&self) -> Result<Vec<u8>> {
        let mut w = StateWriter::new();
        w.byte(self.format.number());
        w.byte(self.phase);
        w.byte(self.flags);
        w.byte(u8::from(self.truncated));
        w.byte(u8::from(self.needs_input));
        for n in [
            self.at,
            self.remaining,
            self.before_member,
            self.total,
            self.consumed,
        ] {
            w.number(n as u64);
        }
        for n in [self.header_crc, self.checksum, self.member_size] {
            w.number(u64::from(n));
        }
        w.number(self.work);
        w.bytes(&self.input)?;
        w.bytes(&self.raw.save()?)?;
        Ok(w.data)
    }
    pub fn restore(bytes: &[u8]) -> Result<Self> {
        let mut r = StateReader::new(bytes);
        let format = Format::from(r.byte()?)?;
        let phase = r.byte()?;
        let flags = r.byte()?;
        let truncated = r.byte()? != 0;
        let needs_input = r.byte()? != 0;
        let at = r.size()?;
        let remaining = r.size()?;
        let before_member = r.size()?;
        let total = r.size()?;
        let consumed = r.size()?;
        let header_crc = r.number()? as u32;
        let checksum = r.number()? as u32;
        let member_size = r.number()? as u32;
        let work = r.number()?;
        let input = r.bytes()?.to_vec();
        let raw = Decoder::restore(r.bytes()?)?;
        if !r.done() || phase > 9 || at > input.len() || before_member > total {
            return Err(bad("invalid frame state"));
        }
        Ok(Self {
            format,
            raw,
            input,
            at,
            phase,
            flags,
            remaining,
            header_crc,
            checksum,
            member_size,
            before_member,
            total,
            work,
            consumed,
            truncated,
            failed_output: Vec::new(),
            needs_input,
        })
    }
}
pub(super) struct FrameEncoder {
    format: Format,
    raw: Encoder,
    started: bool,
    checksum: u32,
    size: u32,
    pub work: u64,
}
impl FrameEncoder {
    pub fn new(format: Format) -> Self {
        Self {
            format,
            raw: Encoder::new(),
            started: false,
            checksum: if format == Format::Zlib { 1 } else { !0 },
            size: 0,
            work: 0,
        }
    }
    fn header(&mut self, output: &mut Vec<u8>) {
        if self.started {
            return;
        }
        self.started = true;
        match self.format {
            Format::Raw => {}
            Format::Zlib => output.extend_from_slice(&[0x78, 0x9c]),
            Format::Gzip => output.extend_from_slice(&[31, 139, 8, 0, 0, 0, 0, 0, 0, 255]),
        }
    }
    pub fn write(&mut self, input: &[u8], level: u8, limits: Limits) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.header(&mut out);
        let result = self.raw.write(input, level, limits);
        self.work = self.raw.work;
        let bytes = result?;
        out.try_reserve(bytes.len())
            .map_err(|_| CodecError::Allocation)?;
        out.extend(bytes);
        self.checksum = if self.format == Format::Zlib {
            codec::adler32_update(self.checksum, input)
        } else {
            codec::crc32_update(self.checksum, input)
        };
        self.size = self.size.wrapping_add(input.len() as u32);
        Ok(out)
    }
    pub fn flush(&mut self, limits: Limits) -> Result<Vec<u8>> {
        // Flushing a brand new compressor does not create its header.
        if !self.started {
            return Ok(Vec::new());
        }
        let result = self.raw.flush(limits);
        self.work = self.raw.work;
        result
    }
    pub fn finish(&mut self, limits: Limits) -> Result<Vec<u8>> {
        if self.raw.finished {
            return Ok(Vec::new());
        }
        if !self.started {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        self.header(&mut out);
        let result = self.raw.finish(limits);
        self.work = self.raw.work;
        out.extend(result?);
        match self.format {
            Format::Raw => {}
            Format::Zlib => out.extend_from_slice(&self.checksum.to_be_bytes()),
            Format::Gzip => {
                out.extend_from_slice(&(!self.checksum).to_le_bytes());
                out.extend_from_slice(&self.size.to_le_bytes());
            }
        }
        Ok(out)
    }
    pub fn save(&self) -> Result<Vec<u8>> {
        let mut w = StateWriter::new();
        w.byte(self.format.number());
        w.byte(u8::from(self.started));
        w.number(u64::from(self.checksum));
        w.number(u64::from(self.size));
        w.bytes(&self.raw.save()?)?;
        Ok(w.data)
    }
    pub fn restore(bytes: &[u8]) -> Result<Self> {
        let mut r = StateReader::new(bytes);
        let format = Format::from(r.byte()?)?;
        let started = r.byte()? != 0;
        let checksum = r.number()? as u32;
        let size = r.number()? as u32;
        let raw = Encoder::restore(r.bytes()?)?;
        if !r.done() {
            return Err(bad("invalid encoder framing state"));
        }
        let work = raw.work;
        Ok(Self {
            format,
            raw,
            started,
            checksum,
            size,
            work,
        })
    }
}
