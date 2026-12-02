//! SpinLock/SpinWait value semantics over the exclusive managed-domain permit.
//!
//! The observable owner/count, validation order and yielding thresholds follow
//! the pinned .NET 8.0.22 sources in validation/dev14/spin-primitives-source
//! (dotnet/runtime, MIT). Contention releases the domain permit; no guest code
//! executes concurrently and no native busy loop can monopolize the domain.
use super::*;
use std::sync::atomic::{fence, Ordering};

const SPIN_OWNER: u32 = 0xf970_0201;
const SPIN_COUNT: u32 = 0xf970_0202;
const TRACKING_DISABLED: i32 = i32::MIN;
const YIELD_THRESHOLD: i32 = 10;
const SLEEP_THRESHOLD: i32 = 20;

fn single_processor() -> bool {
    std::thread::available_parallelism().is_ok_and(|count| count.get() == 1)
}

impl Runtime {
    pub(crate) fn spin_default(&self, ty: &TypeHandle) -> Option<Value> {
        let token = match self.base_type_name(ty).ok()?.as_str() {
            "System.Threading.SpinLock" => SPIN_OWNER,
            "System.Threading.SpinWait" => SPIN_COUNT,
            _ => return None,
        };
        let mut record = StructValue::new(ty.clone());
        record.fields.insert(field(ty, token), Value::I32(0));
        Some(Value::Struct(Box::new(record)))
    }

    fn spin_record(&self, receiver: &Value) -> Result<StructValue> {
        match self.deref(receiver)? {
            Value::Struct(record) => Ok(*record),
            Value::Object(object) => match self.heap.get(object)? {
                ObjectData::Boxed {
                    value: Value::Struct(record),
                    ..
                } => Ok((**record).clone()),
                _ => Err(invalid("spin receiver is not a boxed value")),
            },
            _ => Err(invalid("spin receiver is not a managed value")),
        }
    }

    fn spin_get(&self, receiver: &Value, token: u32) -> Result<i32> {
        let record = self.spin_record(receiver)?;
        record
            .fields
            .get(&field(&record.ty, token))
            .map(Value::as_i32)
            .unwrap_or(Ok(0))
    }

    fn spin_set(&mut self, receiver: &Value, token: u32, value: i32) -> Result<()> {
        let mut record = self.spin_record(receiver)?;
        record
            .fields
            .insert(field(&record.ty, token), Value::I32(value));
        match receiver {
            Value::ByRef(reference) => self.write_byref(reference, Value::Struct(Box::new(record))),
            Value::Object(object) => match self.heap.get_mut(*object)? {
                ObjectData::Boxed { value, .. } => {
                    *value = Value::Struct(Box::new(record));
                    Ok(())
                }
                _ => Err(invalid("spin mutation requires a managed address")),
            },
            _ => Err(invalid("spin mutation requires a managed address")),
        }
    }

    fn spin_work(&mut self) -> Result<()> {
        self.steps = self
            .steps
            .checked_add(1)
            .ok_or_else(|| Error::ResourceLimit("spin work counter overflow".into()))?;
        if self
            .config
            .max_steps
            .is_some_and(|maximum| self.steps > maximum)
        {
            return Err(Error::ResourceLimit(
                "spin wait exhausted the execution budget".into(),
            ));
        }
        self.thread_status_check()
    }

    fn spin_timeout(&mut self, value: &Value, timespan: bool) -> VmResult<i64> {
        let milliseconds = if timespan {
            (self.timespan_ticks(value)? as f64 / 10_000.0) as i64
        } else {
            i64::from(value.as_i32()?)
        };
        if !(-1..=i64::from(i32::MAX)).contains(&milliseconds) {
            return Err(self.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                if timespan {
                    "timeout"
                } else {
                    "millisecondsTimeout"
                },
            ));
        }
        Ok(milliseconds)
    }

    fn spin_pause(&mut self, count: i32, sleep_threshold: i32) -> Result<()> {
        self.spin_work()?;
        let yields = single_processor()
            || count >= YIELD_THRESHOLD
                && (sleep_threshold >= 0 && count >= sleep_threshold
                    || (count - YIELD_THRESHOLD) % 2 == 0);
        if yields {
            if sleep_threshold >= 0 && count >= sleep_threshold {
                self.thread_check_interrupt()?;
                crate::platform::require_blocking_waits()?;
                let deadline = crate::platform::deadline_after(Duration::from_millis(1))?;
                loop {
                    let remaining =
                        deadline.saturating_duration_since(crate::platform::instant_now()?);
                    if remaining.is_zero() {
                        break;
                    }
                    self.thread_wait_park(Some(remaining))?;
                    self.thread_check_interrupt()?;
                }
            } else {
                let yields_so_far = if count >= YIELD_THRESHOLD {
                    (count - YIELD_THRESHOLD) / 2
                } else {
                    count
                };
                if yields_so_far % 5 == 4 {
                    // SpinOnce(-1) disables Sleep(1), not its periodic Sleep(0).
                    self.thread_wait_park(Some(Duration::ZERO))?;
                    self.thread_check_interrupt()?;
                } else {
                    self.thread_park(Some(Duration::ZERO))?;
                    std::thread::yield_now();
                }
            }
        } else {
            // Host-specific optimal pause calibration is a performance detail.
            // The bounded pause remains below the first public yield threshold.
            for _ in 0..(1u32 << count.clamp(0, 6)) {
                std::hint::spin_loop();
            }
            self.thread_safepoint()?;
        }
        Ok(())
    }

    fn spin_lock_enter(&mut self, receiver: &Value, flag: &Value, timeout: i64) -> VmResult<()> {
        let Value::ByRef(flag_reference) = flag else {
            return Err(invalid("SpinLock lockTaken requires a managed bool address").into());
        };
        if self.read_byref(flag_reference)?.as_i32()? != 0 {
            self.write_byref(flag_reference, Value::I32(0))?;
            return Err(managed(
                "System.ArgumentException",
                "lockTaken must initially be false",
            )
            .into());
        }
        if timeout < -1 {
            return Err(self.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                "millisecondsTimeout",
            ));
        }
        let initial = self.spin_get(receiver, SPIN_OWNER)?;
        if initial >= 0 && initial == self.thread_id as i32 {
            return Err(managed(
                "System.Threading.LockRecursionException",
                "SpinLock does not permit recursive acquisition",
            )
            .into());
        }
        let mut deadline = None;
        let mut spin_count = 0i32;
        loop {
            let owner = self.spin_get(receiver, SPIN_OWNER)?;
            let tracking = owner >= 0;
            let available = if tracking { owner == 0 } else { owner & 1 == 0 };
            if available {
                self.spin_set(
                    receiver,
                    SPIN_OWNER,
                    if tracking {
                        self.thread_id as i32
                    } else {
                        owner | 1
                    },
                )?;
                fence(Ordering::SeqCst);
                self.write_byref(flag_reference, Value::I32(1))?;
                return Ok(());
            }
            if timeout == 0 {
                return Ok(());
            }
            if timeout > 0 && deadline.is_none() {
                deadline = Some(crate::platform::deadline_after(Duration::from_millis(
                    timeout as u64,
                ))?);
            }
            if deadline
                .map(crate::platform::deadline_elapsed)
                .transpose()?
                .unwrap_or(false)
            {
                return Ok(());
            }
            // Match the interruptible Sleep stages of the selected SpinWait
            // slow path. Busy spinning/yielding does not consume an interrupt.
            self.spin_pause(spin_count, if initial >= 0 { SLEEP_THRESHOLD } else { 40 })?;
            spin_count = if spin_count == i32::MAX {
                YIELD_THRESHOLD
            } else {
                spin_count + 1
            };
        }
    }

    fn spin_until(&mut self, condition: &Value, timeout: i64) -> VmResult<bool> {
        if timeout < -1 {
            return Err(self.completion_parameter_error(
                "System.ArgumentOutOfRangeException",
                "millisecondsTimeout",
            ));
        }
        if matches!(condition, Value::Null) {
            return Err(
                self.completion_parameter_error("System.ArgumentNullException", "condition")
            );
        }
        // On clock-capable targets the finite timeout includes time spent in
        // the first guest predicate, matching the selected CLR implementation.
        // A restricted host may still evaluate an immediately true predicate;
        // only a false result that needs a finite wait requires its clock.
        let mut deadline = if timeout > 0 && crate::HostPlatform::current().clock_backend {
            Some(crate::platform::deadline_after(Duration::from_millis(
                timeout as u64,
            ))?)
        } else {
            None
        };
        let mut count = 0i32;
        loop {
            self.spin_work()?;
            let result = self
                .async_invoke_delegate(condition.clone(), vec![])?
                .ok_or_else(|| invalid("SpinUntil predicate returned void"))?
                .as_i32()?;
            if result != 0 {
                return Ok(true);
            }
            if timeout == 0 {
                return Ok(false);
            }
            if timeout > 0 && deadline.is_none() {
                deadline = Some(crate::platform::deadline_after(Duration::from_millis(
                    timeout as u64,
                ))?);
            }
            self.spin_pause(count, SLEEP_THRESHOLD)?;
            count = if count == i32::MAX {
                YIELD_THRESHOLD
            } else {
                count + 1
            };
            if timeout > 0
                && (count >= YIELD_THRESHOLD || single_processor())
                && deadline
                    .map(crate::platform::deadline_elapsed)
                    .transpose()?
                    .unwrap_or(false)
            {
                return Ok(false);
            }
        }
    }

    pub(super) fn spin_call(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !method.owner.is_builtin() {
            return None;
        }
        let name = self.base_type_name(&method.owner).ok()?;
        let lock = match name.as_str() {
            "System.Threading.SpinLock" => true,
            "System.Threading.SpinWait" => false,
            _ => return None,
        };
        Some((|| {
            let boolean = TypeHandle::builtin(2);
            let int = TypeHandle::builtin(8);
            let void = TypeHandle::builtin(1);
            let span = self.builtin_type("System.TimeSpan");
            let flag = self.compound_type(boolean.clone(), CompoundTypeKind::ByRef)?;
            let mut predicate = self.builtin_type("System.Func`1");
            predicate.generic_args.push(boolean.clone());
            let signature = &method.signature;
            if !method.owner.generic_args.is_empty() {
                return Err(unsupported(method));
            }
            let (instance, parameters, returned) =
                match (lock, method.name.as_str(), signature.params.len()) {
                    (true, ".ctor", 1) => (true, vec![boolean.clone()], void.clone()),
                    (
                        true,
                        "get_IsHeld"
                        | "get_IsHeldByCurrentThread"
                        | "get_IsThreadOwnerTrackingEnabled",
                        0,
                    ) => (true, vec![], boolean.clone()),
                    (true, "Enter" | "TryEnter", 1) => (true, vec![flag.clone()], void.clone()),
                    (true, "TryEnter", 2) => {
                        let Ok(first) =
                            self.resolve_sig(method.assembly, &signature.params[0], &[], &[])
                        else {
                            return Err(unsupported(method));
                        };
                        if first != int && first != span {
                            return Err(unsupported(method));
                        }
                        (true, vec![first, flag], void.clone())
                    }
                    (true, "Exit", 0) => (true, vec![], void.clone()),
                    (true, "Exit", 1) => (true, vec![boolean.clone()], void.clone()),
                    (false, "get_Count", 0) => (true, vec![], int.clone()),
                    (false, "get_NextSpinWillYield", 0) => (true, vec![], boolean.clone()),
                    (false, "Reset" | "SpinOnce", 0) => (true, vec![], void.clone()),
                    (false, "SpinOnce", 1) => (true, vec![int.clone()], void.clone()),
                    (false, "SpinUntil", 1) => (false, vec![predicate.clone()], void.clone()),
                    (false, "SpinUntil", 2) => {
                        let Ok(timeout) =
                            self.resolve_sig(method.assembly, &signature.params[1], &[], &[])
                        else {
                            return Err(unsupported(method));
                        };
                        if timeout != int && timeout != span {
                            return Err(unsupported(method));
                        }
                        (false, vec![predicate.clone(), timeout], boolean.clone())
                    }
                    (_, "GetType", 0) => (true, vec![], self.builtin_type("System.Type")),
                    (_, "ToString", 0) => (true, vec![], TypeHandle::builtin(14)),
                    (_, "GetHashCode", 0) => (true, vec![], int.clone()),
                    (_, "Equals", 1) => (true, vec![TypeHandle::builtin(28)], boolean.clone()),
                    _ => return Err(unsupported(method)),
                };
            if !self.async_signature_shape(method, args, instance, 0, &parameters, &returned) {
                return Err(unsupported(method));
            }
            if instance && self.value_type(&self.deref(&args[0])?)? != method.owner {
                return Err(unsupported(method));
            }
            let mark = self.transient_roots.len();
            self.transient_roots.extend_from_slice(args);
            let result = (|| {
                if matches!(
                    method.name.as_str(),
                    "GetType" | "GetHashCode" | "Equals" | "ToString"
                ) {
                    return self.object_call(method, args);
                }
                if !instance {
                    let timeout = if args.len() == 1 {
                        -1
                    } else {
                        self.spin_timeout(&args[1], parameters[1] == span)?
                    };
                    let yes = self.spin_until(&args[0], timeout)?;
                    return Ok((returned == boolean).then_some(Value::I32(i32::from(yes))));
                }
                let receiver = &args[0];
                if lock {
                    let owner = self.spin_get(receiver, SPIN_OWNER)?;
                    let tracking = owner >= 0;
                    match method.name.as_str() {
                        ".ctor" => self.spin_set(
                            receiver,
                            SPIN_OWNER,
                            if args[1].as_i32()? != 0 {
                                0
                            } else {
                                TRACKING_DISABLED
                            },
                        )?,
                        "get_IsHeld" => {
                            return Ok(Some(Value::I32(i32::from(if tracking {
                                owner != 0
                            } else {
                                owner & 1 != 0
                            }))))
                        }
                        "get_IsThreadOwnerTrackingEnabled" => {
                            return Ok(Some(Value::I32(i32::from(tracking))))
                        }
                        "get_IsHeldByCurrentThread" => {
                            if !tracking {
                                return Err(state("Thread ownership tracking is disabled").into());
                            }
                            return Ok(Some(Value::I32(i32::from(owner == self.thread_id as i32))));
                        }
                        "Enter" | "TryEnter" => {
                            let timeout = if method.name == "Enter" {
                                -1
                            } else if args.len() == 2 {
                                0
                            } else if parameters[0] == span {
                                self.spin_timeout(&args[1], true)?
                            } else {
                                i64::from(args[1].as_i32()?)
                            };
                            self.spin_lock_enter(receiver, args.last().unwrap(), timeout)?;
                        }
                        "Exit" => {
                            if tracking && owner != self.thread_id as i32 {
                                return Err(managed(
                                    "System.Threading.SynchronizationLockException",
                                    "The current thread does not own this SpinLock",
                                )
                                .into());
                            }
                            let barrier =
                                args.get(1).map(Value::as_i32).transpose()?.unwrap_or(1) != 0;
                            if barrier {
                                fence(Ordering::SeqCst);
                            }
                            self.spin_set(
                                receiver,
                                SPIN_OWNER,
                                if tracking {
                                    0
                                } else if barrier {
                                    owner.wrapping_sub(1)
                                } else {
                                    owner & !1
                                },
                            )?;
                            self.thread_notify();
                        }
                        _ => return Err(unsupported(method)),
                    }
                } else {
                    let count = self.spin_get(receiver, SPIN_COUNT)?;
                    match method.name.as_str() {
                        "get_Count" => return Ok(Some(Value::I32(count))),
                        "get_NextSpinWillYield" => {
                            return Ok(Some(Value::I32(i32::from(
                                count >= YIELD_THRESHOLD || single_processor(),
                            ))))
                        }
                        "Reset" => self.spin_set(receiver, SPIN_COUNT, 0)?,
                        "SpinOnce" => {
                            let threshold = args
                                .get(1)
                                .map(Value::as_i32)
                                .transpose()?
                                .unwrap_or(SLEEP_THRESHOLD);
                            if threshold < -1 {
                                return Err(self.completion_parameter_error(
                                    "System.ArgumentOutOfRangeException",
                                    "sleep1Threshold",
                                ));
                            }
                            let threshold = if threshold >= 0 {
                                threshold.max(YIELD_THRESHOLD)
                            } else {
                                -1
                            };
                            self.spin_pause(count, threshold)?;
                            self.spin_set(
                                receiver,
                                SPIN_COUNT,
                                if count == i32::MAX {
                                    YIELD_THRESHOLD
                                } else {
                                    count + 1
                                },
                            )?;
                        }
                        _ => return Err(unsupported(method)),
                    }
                }
                Ok(None)
            })();
            self.transient_roots.truncate(mark);
            result
        })())
    }
}
