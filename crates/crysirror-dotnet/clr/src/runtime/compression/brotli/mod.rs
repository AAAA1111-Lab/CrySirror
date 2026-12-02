//! RFC 7932 incremental decoder and a conforming uncompressed-metablock encoder.
//! The decoder core is licensed separately; see LICENSE-BROTLI and UPSTREAM.json.
mod vendor;
use vendor::alloc::{Account, BudgetAlloc, Failure, Shared};
use vendor::{BrotliDecompressStream, BrotliResult, BrotliState, HuffmanCode};

pub(super) const CHUNK: usize = 8192;
type Core = BrotliState<BudgetAlloc<u8>, BudgetAlloc<u32>, BudgetAlloc<HuffmanCode>>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Error {
    Invalid(i32),
    StateLimit,
    Allocation,
    WorkLimit,
    OutputLimit,
}
impl From<Failure> for Error {
    fn from(e: Failure) -> Self {
        match e {
            Failure::StateLimit => Self::StateLimit,
            Failure::Allocation => Self::Allocation,
            Failure::WorkLimit => Self::WorkLimit,
            Failure::OutputLimit => Self::OutputLimit,
        }
    }
}
pub(super) struct Decoder {
    core: Core,
    account: Shared,
    input: [u8; CHUNK],
    input_at: usize,
    input_len: usize,
    scratch: [u8; CHUNK],
    total: usize,
    pub done: bool,
    pub needs_input: bool,
    pub consumed: u64,
    pub failed_output_len: usize,
}
pub(super) struct Chunk {
    pub bytes: Vec<u8>,
    pub need_input: bool,
    pub done: bool,
}
impl Drop for Decoder {
    fn drop(&mut self) {
        // The inline reservation is released once; typed memories release their
        // own reservations when Core is subsequently dropped.
        self.account.lock().unwrap_or_else(|e| e.into_inner()).live -= Self::fixed_size();
    }
}
impl Decoder {
    pub fn fixed_size() -> usize {
        // Arc's refcounts are accounted as two machine words. Map/allocator
        // bookkeeping, static RFC dictionary and stack frames are not RSS units.
        std::mem::size_of::<Self>()
            + std::mem::size_of::<std::sync::Mutex<Account>>()
            + 2 * std::mem::size_of::<usize>()
    }
    pub fn new(max_state: usize, max_output: usize) -> Result<Self, Error> {
        let account = Account::new(Self::fixed_size(), max_state, max_output)?;
        let core = Core::new_strict(
            BudgetAlloc::new(&account),
            BudgetAlloc::new(&account),
            BudgetAlloc::new(&account),
        );
        Ok(Self {
            core,
            account,
            input: [0; CHUNK],
            input_at: 0,
            input_len: 0,
            scratch: [0; CHUNK],
            total: 0,
            done: false,
            needs_input: true,
            consumed: 0,
            failed_output_len: 0,
        })
    }
    pub fn work(&self) -> u64 {
        self.account.lock().unwrap_or_else(|e| e.into_inner()).work
    }
    #[cfg(test)]
    pub fn memory(&self) -> (usize, usize) {
        let a = self.account.lock().unwrap_or_else(|e| e.into_inner());
        (a.live, a.peak)
    }
    #[cfg(test)]
    pub fn set_work_limit(&mut self, max: u64) {
        self.account
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .max_work = max;
    }
    pub fn set_limits(
        &mut self,
        max_state: usize,
        max_output: usize,
        max_work: u64,
    ) -> Result<(), Error> {
        let mut a = self.account.lock().unwrap_or_else(|e| e.into_inner());
        a.max_live = max_state;
        a.max_output = max_output;
        a.max_work = max_work;
        if a.live > max_state {
            a.failure = Some(Failure::StateLimit);
        } else if a.announced > max_output as u64 {
            a.failure = Some(Failure::OutputLimit);
        }
        if let Some(e) = a.failure {
            Err(e.into())
        } else {
            Ok(())
        }
    }
    #[cfg(test)]
    pub fn metrics(&self) -> (u64, u128, u8, u32) {
        (
            self.core.observed_dictionary_uses,
            self.core.observed_transforms,
            self.core.observed_context_modes,
            self.core.window_bits,
        )
    }
    pub fn has_input(&self) -> bool {
        self.input_at < self.input_len
    }
    pub fn failed_output(&self) -> &[u8] {
        &self.scratch[..self.failed_output_len]
    }
    pub fn feed(&mut self, data: &[u8]) -> Result<(), Error> {
        if self.input_at != self.input_len || data.len() > CHUNK {
            return Err(Error::Invalid(-20));
        }
        let mut a = self.account.lock().unwrap_or_else(|e| e.into_inner());
        if !a.charge(data.len()) {
            return Err(a.failure.unwrap().into());
        }
        self.input[..data.len()].copy_from_slice(data);
        self.input_at = 0;
        self.input_len = data.len();
        self.needs_input = false;
        Ok(())
    }
    pub fn read(&mut self, max: usize) -> Result<Chunk, Error> {
        if self.done {
            return Ok(Chunk {
                bytes: Vec::new(),
                need_input: false,
                done: true,
            });
        }
        let mut available_in = self.input_len - self.input_at;
        let before = self.input_at;
        let mut available_out = max.min(CHUNK);
        let mut written = 0;
        let status = BrotliDecompressStream(
            &mut available_in,
            &mut self.input_at,
            &self.input[..self.input_len],
            &mut available_out,
            &mut written,
            &mut self.scratch[..max.min(CHUNK)],
            &mut self.total,
            &mut self.core,
        );
        self.consumed = self
            .consumed
            .checked_add((self.input_at - before) as u64)
            .ok_or(Error::OutputLimit)?;
        let account = self.account.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = account.failure {
            return Err(e.into());
        }
        drop(account);
        self.done = matches!(status, BrotliResult::ResultSuccess);
        self.needs_input = matches!(status, BrotliResult::NeedsMoreInput);
        if matches!(status, BrotliResult::ResultFailure) {
            self.failed_output_len = written;
            return Err(Error::Invalid(self.core.error_code as i32));
        }
        let mut bytes = Vec::new();
        bytes
            .try_reserve_exact(written)
            .map_err(|_| Error::Allocation)?;
        bytes.extend_from_slice(&self.scratch[..written]);
        Ok(Chunk {
            bytes,
            need_input: self.needs_input,
            done: self.done,
        })
    }
}

/// Encoding levels are accepted by the managed API, but this selected encoder
/// uses the RFC's uncompressed representation for every level. It never claims
/// compressed output byte identity or compression ratio parity with CoreCLR.
#[derive(Default)]
pub(super) struct Encoder {
    started: bool,
    finished: bool,
}
impl Encoder {
    pub fn write(&mut self, input: &[u8]) -> Result<Vec<u8>, Error> {
        if self.finished {
            return Err(Error::Invalid(-20));
        }
        if input.is_empty() {
            return Ok(Vec::new());
        }
        if input.len() > CHUNK {
            return Err(Error::Invalid(-20));
        }
        let mut out = Vec::new();
        out.try_reserve_exact(input.len() + 3)
            .map_err(|_| Error::Allocation)?;
        // WBITS=16 is a single zero bit, omitted after the first metablock.
        let prefix_bits = usize::from(!self.started);
        let header = (((input.len() - 1) as u32) << (3 + prefix_bits)) | (1 << (19 + prefix_bits));
        out.extend_from_slice(&header.to_le_bytes()[..3]);
        out.extend_from_slice(input);
        self.started = true;
        Ok(out)
    }
    pub fn finish(&mut self) -> Result<Vec<u8>, Error> {
        if self.finished {
            return Ok(Vec::new());
        }
        self.finished = true;
        Ok(vec![if self.started { 3 } else { 6 }])
    }
}

#[cfg(test)]
mod tests;
