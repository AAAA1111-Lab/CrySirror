use super::*;

const POLICY: u32 = 0xf970_0020;
const OWNERS: u32 = 0xf970_0021;
const READ: u32 = 0xf970_0022;
const WRITE: u32 = 0xf970_0023;
const UPGRADE: u32 = 0xf970_0024;
const READ_WAIT: i32 = 1;
const WRITE_WAIT: i32 = 2;
const UPGRADE_WAIT: i32 = 3;
const UPGRADE_WRITE_WAIT: i32 = 5;

fn ownership_error() -> Error {
    managed(
        "System.Threading.SynchronizationLockException",
        "The current thread does not own this lock mode, or the lock is in use",
    )
}
fn recursion_error() -> Error {
    managed(
        "System.Threading.LockRecursionException",
        "This lock-mode transition or recursive entry is not permitted",
    )
}

impl Runtime {
    fn rw_owners(&self, object: ObjectRef) -> Result<Vec<ObjectRef>> {
        let mut owners = Vec::new();
        let mut next = self.sync_get(object, OWNERS)?;
        while let Value::Object(owner) = next {
            owners.push(owner);
            next = self.sync_get(owner, NEXT)?;
        }
        Ok(owners)
    }
    fn rw_owner(&self, object: ObjectRef) -> Result<Option<ObjectRef>> {
        for owner in self.rw_owners(object)? {
            if self.sync_i64(owner, THREAD)? == self.thread_id as i64 {
                return Ok(Some(owner));
            }
        }
        Ok(None)
    }
    fn rw_counts(&self, object: ObjectRef) -> Result<[i32; 3]> {
        if let Some(owner) = self.rw_owner(object)? {
            Ok([
                self.sync_i32(owner, READ)?,
                self.sync_i32(owner, WRITE)?,
                self.sync_i32(owner, UPGRADE)?,
            ])
        } else {
            Ok([0, 0, 0])
        }
    }
    fn rw_waiting(&self, object: ObjectRef, mode: i32) -> Result<i32> {
        let mut count = 0;
        for waiter in self.sync_waiters(object)? {
            if self.sync_i32(waiter, MODE)? == mode && self.sync_i32(waiter, STATUS)? == PENDING {
                count += 1;
            }
        }
        Ok(count)
    }
    fn rw_validate_entry(&self, object: ObjectRef, mode: i32) -> Result<()> {
        let [read, write, upgrade] = self.rw_counts(object)?;
        let recursive = self.sync_i32(object, POLICY)? != 0;
        let invalid = if recursive {
            match mode {
                READ_WAIT => false,
                WRITE_WAIT => write == 0 && upgrade == 0 && read > 0,
                UPGRADE_WAIT => upgrade == 0 && write == 0 && read > 0,
                _ => true,
            }
        } else {
            match mode {
                READ_WAIT => read > 0 || write > 0,
                WRITE_WAIT => write > 0 || read > 0,
                UPGRADE_WAIT => read > 0 || write > 0 || upgrade > 0,
                _ => true,
            }
        };
        if invalid {
            Err(recursion_error())
        } else {
            Ok(())
        }
    }
    fn rw_try_acquire(&mut self, object: ObjectRef, mode: i32) -> Result<bool> {
        let [read, write, upgrade] = self.rw_counts(object)?;
        let already = match mode {
            READ_WAIT => read > 0 || write > 0 || upgrade > 0,
            WRITE_WAIT => write > 0,
            UPGRADE_WAIT => upgrade > 0 || write > 0,
            _ => false,
        };
        if !already {
            for owner in self.rw_owners(object)? {
                if self.sync_i64(owner, THREAD)? == self.thread_id as i64 {
                    continue;
                }
                if self.sync_i32(owner, WRITE)? > 0 {
                    return Ok(false);
                }
                if mode == WRITE_WAIT
                    && (self.sync_i32(owner, READ)? > 0 || self.sync_i32(owner, UPGRADE)? > 0)
                {
                    return Ok(false);
                }
                if mode == UPGRADE_WAIT && self.sync_i32(owner, UPGRADE)? > 0 {
                    return Ok(false);
                }
            }
            if matches!(mode, READ_WAIT | UPGRADE_WAIT)
                && (self.rw_waiting(object, WRITE_WAIT)? > 0
                    || self.rw_waiting(object, UPGRADE_WRITE_WAIT)? > 0)
            {
                return Ok(false);
            }
        }
        let owner = if let Some(owner) = self.rw_owner(object)? {
            owner
        } else {
            let ty = self.builtin_type("UnityClr.ReaderWriterOwner");
            let owner = self.new_object(&ty)?;
            self.sync_set(owner, THREAD, Value::I64(self.thread_id as i64))?;
            self.sync_set(owner, NEXT, self.sync_get(object, OWNERS)?)?;
            self.sync_set(object, OWNERS, Value::Object(owner))?;
            owner
        };
        let key = match mode {
            READ_WAIT => READ,
            WRITE_WAIT => WRITE,
            _ => UPGRADE,
        };
        let count = self
            .sync_i32(owner, key)?
            .checked_add(1)
            .ok_or_else(|| Error::ResourceLimit("lock recursion counter overflow".into()))?;
        self.sync_set(owner, key, Value::I32(count))?;
        Ok(true)
    }
    fn rw_exit(&mut self, object: ObjectRef, mode: i32) -> Result<()> {
        let owner = self.rw_owner(object)?.ok_or_else(ownership_error)?;
        let key = match mode {
            READ_WAIT => READ,
            WRITE_WAIT => WRITE,
            _ => UPGRADE,
        };
        let count = self.sync_i32(owner, key)?;
        if count < 1 {
            return Err(ownership_error());
        }
        self.sync_set(owner, key, Value::I32(count - 1))?;
        if self.rw_counts(object)? == [0, 0, 0] {
            let mut previous = None;
            for item in self.rw_owners(object)? {
                if item == owner {
                    let next = self.sync_get(owner, NEXT)?;
                    if let Some(previous) = previous {
                        self.sync_set(previous, NEXT, next)?;
                    } else {
                        self.sync_set(object, OWNERS, next)?;
                    }
                    self.sync_set(owner, NEXT, Value::Null)?;
                    break;
                }
                previous = Some(item);
            }
        }
        self.thread_notify();
        Ok(())
    }
    pub(super) fn sync_rw_call(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
        params: &[TypeHandle],
        object: ObjectRef,
    ) -> VmResult<Option<Value>> {
        let name = method.name.as_str();
        match name {
            ".ctor" => {
                let policy = args.get(1).map(Value::as_i32).transpose()?.unwrap_or(0);
                self.sync_set(object, POLICY, Value::I32(i32::from(policy == 1)))?;
                self.sync_set(object, DISPOSED, Value::I32(0))?;
                Ok(None)
            }
            "Dispose" => {
                if self.sync_i32(object, DISPOSED)? != 0 {
                    return Ok(None);
                }
                if self.rw_counts(object)? != [0, 0, 0]
                    || !matches!(self.sync_get(object, HEAD)?, Value::Null)
                {
                    return Err(ownership_error().into());
                }
                self.sync_set(object, DISPOSED, Value::I32(1))?;
                Ok(None)
            }
            "get_RecursionPolicy" => Ok(Some(Value::I32(self.sync_i32(object, POLICY)?))),
            "get_CurrentReadCount" => {
                let mut count = 0;
                for owner in self.rw_owners(object)? {
                    count += i32::from(self.sync_i32(owner, READ)? > 0);
                }
                Ok(Some(Value::I32(count)))
            }
            "get_WaitingReadCount" | "get_WaitingWriteCount" | "get_WaitingUpgradeCount" => {
                Ok(Some(Value::I32(self.rw_waiting(
                    object,
                    match name {
                        "get_WaitingReadCount" => READ_WAIT,
                        "get_WaitingWriteCount" => WRITE_WAIT,
                        _ => UPGRADE_WAIT,
                    },
                )?)))
            }
            "get_RecursiveReadCount"
            | "get_RecursiveWriteCount"
            | "get_RecursiveUpgradeCount"
            | "get_IsReadLockHeld"
            | "get_IsWriteLockHeld"
            | "get_IsUpgradeableReadLockHeld" => {
                let counts = self.rw_counts(object)?;
                let count = counts[if name.contains("Write") {
                    1
                } else if name.contains("Upgrade") {
                    2
                } else {
                    0
                }];
                Ok(Some(Value::I32(if name.starts_with("get_Is") {
                    i32::from(count > 0)
                } else {
                    count
                })))
            }
            _ => {
                let mode = if name.contains("Upgradeable") {
                    UPGRADE_WAIT
                } else if name.contains("Write") {
                    WRITE_WAIT
                } else {
                    READ_WAIT
                };
                if name.starts_with("Exit") {
                    self.rw_exit(object, mode)?;
                    return Ok(None);
                }
                let trying = name.starts_with("Try");
                let timeout = if trying {
                    let timespan = params.first().is_some_and(|p| {
                        self.base_type_name(p).ok().as_deref() == Some("System.TimeSpan")
                    });
                    self.sync_timeout(&args[1], timespan)?
                } else {
                    -1
                };
                self.sync_open(object)?;
                self.rw_validate_entry(object, mode)?;
                let acquired = if self.rw_try_acquire(object, mode)? {
                    true
                } else if timeout == 0 {
                    false
                } else {
                    let wait_mode = if mode == WRITE_WAIT && self.rw_counts(object)?[2] > 0 {
                        UPGRADE_WRITE_WAIT
                    } else {
                        mode
                    };
                    // Reject unsupported waiting before linking a waiter into
                    // the lock; immediate acquisition/zero attempts are above.
                    crate::platform::require_blocking_waits()?;
                    let deadline = if timeout < 0 {
                        None
                    } else {
                        Some(crate::platform::deadline_after(Duration::from_millis(
                            timeout as u64,
                        ))?)
                    };
                    let waiter = self.sync_new_waiter(object, wait_mode, &Value::Null)?;
                    let _root = self.heap.root(waiter)?;
                    let result = (|| -> VmResult<bool> {
                        loop {
                            if self.rw_try_acquire(object, mode)? {
                                return Ok(true);
                            }
                            let remaining = deadline.map(crate::platform::remaining).transpose()?;
                            if remaining.is_some_and(|r| r.is_zero()) {
                                return Ok(false);
                            }
                            self.thread_wait_park(remaining)?;
                        }
                    })();
                    self.sync_finish_wait(
                        waiter,
                        match &result {
                            Ok(true) => SUCCEEDED,
                            Ok(false) => TIMED_OUT,
                            Err(_) => HOST_FAILED,
                        },
                        Value::Null,
                    )?;
                    result?
                };
                Ok(trying.then_some(Value::I32(i32::from(acquired))))
            }
        }
    }
}
