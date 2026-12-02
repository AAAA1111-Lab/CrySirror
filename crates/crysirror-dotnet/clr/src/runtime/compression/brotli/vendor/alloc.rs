//! Local std-only allocator interface. This is Unity CLR integration code.
//! Allocation admission measures live typed Vec capacities, not process RSS.
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};

pub trait SliceWrapper<T> {
    fn slice(&self) -> &[T];
    fn len(&self) -> usize {
        self.slice().len()
    }
}
pub trait SliceWrapperMut<T>: SliceWrapper<T> {
    fn slice_mut(&mut self) -> &mut [T];
}
pub trait Allocator<T> {
    type AllocatedMemory: SliceWrapperMut<T> + Default;
    fn alloc_cell(&mut self, len: usize) -> Self::AllocatedMemory;
    fn free_cell(&mut self, data: Self::AllocatedMemory);
    fn charge(&mut self, work: usize) -> bool;
    fn announce(&mut self, output: usize, metadata: bool) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    StateLimit,
    Allocation,
    WorkLimit,
    OutputLimit,
}

#[derive(Debug)]
pub struct Account {
    pub live: usize,
    pub peak: usize,
    pub max_live: usize,
    pub work: u64,
    pub max_work: u64,
    pub announced: u64,
    pub max_output: usize,
    pub failure: Option<Failure>,
}
pub type Shared = Arc<Mutex<Account>>;

impl Account {
    pub fn new(fixed: usize, max_live: usize, max_output: usize) -> Result<Shared, Failure> {
        if fixed > max_live {
            return Err(Failure::StateLimit);
        }
        Ok(Arc::new(Mutex::new(Self {
            live: fixed,
            peak: fixed,
            max_live,
            work: 0,
            max_work: u64::MAX,
            announced: 0,
            max_output,
            failure: None,
        })))
    }
    fn fail(&mut self, why: Failure) -> bool {
        if self.failure.is_none() {
            self.failure = Some(why);
        }
        false
    }
    pub fn reserve(&mut self, bytes: usize) -> bool {
        if self.failure.is_some() {
            return false;
        }
        match self.live.checked_add(bytes) {
            Some(n) if n <= self.max_live => {
                self.live = n;
                self.peak = self.peak.max(n);
                true
            }
            _ => self.fail(Failure::StateLimit),
        }
    }
    pub fn charge(&mut self, units: usize) -> bool {
        if self.failure.is_some() {
            return false;
        }
        match self.work.checked_add(units as u64) {
            Some(n) if n <= self.max_work => {
                self.work = n;
                true
            }
            _ => self.fail(Failure::WorkLimit),
        }
    }
    pub fn announce(&mut self, output: usize, metadata: bool) -> bool {
        if !self.charge(output) {
            return false;
        }
        if metadata {
            return true;
        }
        match self.announced.checked_add(output as u64) {
            Some(n) if n <= self.max_output as u64 => {
                self.announced = n;
                true
            }
            _ => self.fail(Failure::OutputLimit),
        }
    }
}

pub struct Memory<T> {
    data: Vec<T>,
    account: Option<Shared>,
    bytes: usize,
}
impl<T> Default for Memory<T> {
    fn default() -> Self {
        Self {
            data: Vec::new(),
            account: None,
            bytes: 0,
        }
    }
}
impl<T> SliceWrapper<T> for Memory<T> {
    fn slice(&self) -> &[T] {
        &self.data
    }
}
impl<T> SliceWrapperMut<T> for Memory<T> {
    fn slice_mut(&mut self) -> &mut [T] {
        &mut self.data
    }
}
impl<T> Drop for Memory<T> {
    fn drop(&mut self) {
        if let Some(account) = &self.account {
            let mut a = account.lock().unwrap_or_else(|e| e.into_inner());
            a.live -= self.bytes;
        }
    }
}
pub struct BudgetAlloc<T> {
    pub account: Shared,
    marker: PhantomData<T>,
}
impl<T> BudgetAlloc<T> {
    pub fn new(account: &Shared) -> Self {
        Self {
            account: account.clone(),
            marker: PhantomData,
        }
    }
}
impl<T: Default + Clone> Allocator<T> for BudgetAlloc<T> {
    type AllocatedMemory = Memory<T>;
    fn alloc_cell(&mut self, len: usize) -> Memory<T> {
        let mut a = self.account.lock().unwrap_or_else(|e| e.into_inner());
        let Some(bytes) = len.checked_mul(std::mem::size_of::<T>()) else {
            a.fail(Failure::StateLimit);
            return Memory::default();
        };
        if !a.charge(bytes) || !a.reserve(bytes) {
            return Memory::default();
        }
        let mut data = Vec::new();
        if data.try_reserve_exact(len).is_err() {
            a.live -= bytes;
            a.fail(Failure::Allocation);
            return Memory::default();
        }
        let capacity_bytes = data.capacity().saturating_mul(std::mem::size_of::<T>());
        if capacity_bytes > bytes && !a.reserve(capacity_bytes - bytes) {
            a.live -= bytes;
            return Memory::default();
        }
        data.resize(len, T::default());
        Memory {
            data,
            account: Some(self.account.clone()),
            bytes: capacity_bytes,
        }
    }
    fn free_cell(&mut self, data: Memory<T>) {
        drop(data);
    }
    fn charge(&mut self, units: usize) -> bool {
        self.account
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .charge(units)
    }
    fn announce(&mut self, output: usize, metadata: bool) -> bool {
        self.account
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .announce(output, metadata)
    }
}
