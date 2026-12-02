use super::*;

impl Runtime {
    pub(super) fn sync_event_call(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
        params: &[TypeHandle],
        object: ObjectRef,
        primitive: Primitive,
    ) -> VmResult<Option<Value>> {
        let countdown = primitive == Primitive::Countdown;
        match method.name.as_str() {
            ".ctor" => {
                if countdown {
                    let count = args[1].as_i32()?;
                    if count < 0 {
                        return Err(range("initialCount must be nonnegative").into());
                    }
                    self.sync_set(object, COUNT, Value::I32(count))?;
                    self.sync_set(object, INITIAL, Value::I32(count))?;
                } else {
                    let set = args.get(1).map(Value::as_i32).transpose()?.unwrap_or(0) != 0;
                    let spin = args.get(2).map(Value::as_i32).transpose()?.unwrap_or(35);
                    if !(0..=2047).contains(&spin) {
                        return Err(range("spinCount must be between zero and 2047").into());
                    }
                    let spin = if std::thread::available_parallelism().is_ok_and(|n| n.get() == 1) {
                        1
                    } else {
                        spin
                    };
                    self.sync_set(object, COUNT, Value::I32(i32::from(!set)))?;
                    self.sync_set(object, SPIN, Value::I32(spin))?;
                }
                self.sync_set(object, DISPOSED, Value::I32(0))?;
                Ok(None)
            }
            "get_IsSet" => Ok(Some(Value::I32(i32::from(
                self.sync_i32(object, COUNT)? == 0,
            )))),
            "get_CurrentCount" => Ok(Some(Value::I32(self.sync_i32(object, COUNT)?))),
            "get_InitialCount" => Ok(Some(Value::I32(self.sync_i32(object, INITIAL)?))),
            "get_SpinCount" => Ok(Some(Value::I32(self.sync_i32(object, SPIN)?))),
            "get_WaitHandle" => {
                let set = self.sync_i32(object, COUNT)? == 0;
                Ok(Some(self.sync_wait_handle(object, set)?))
            }
            "Set" => {
                // The selected CoreCLR Set deliberately remains harmless after
                // Dispose, including updating the observable IsSet bit.
                self.sync_set(object, COUNT, Value::I32(0))?;
                self.sync_event_signal(object)?;
                Ok(None)
            }
            "Reset" => {
                self.sync_open(object)?;
                let count = if countdown {
                    args.get(1)
                        .map(Value::as_i32)
                        .transpose()?
                        .unwrap_or(self.sync_i32(object, INITIAL)?)
                } else {
                    1
                };
                if count < 0 {
                    return Err(range("count must be nonnegative").into());
                }
                self.sync_no_pending(object, "Reset")?;
                self.sync_set(object, COUNT, Value::I32(count))?;
                if countdown {
                    self.sync_set(object, INITIAL, Value::I32(count))?;
                }
                self.sync_update_handle(object, count == 0)?;
                Ok(None)
            }
            "Signal" => {
                let amount = args.get(1).map(Value::as_i32).transpose()?.unwrap_or(1);
                if amount < 1 {
                    return Err(range("signalCount must be positive").into());
                }
                self.sync_open(object)?;
                let count = self.sync_i32(object, COUNT)?;
                if amount > count {
                    return Err(state("The countdown count would become negative").into());
                }
                self.sync_set(object, COUNT, Value::I32(count - amount))?;
                if count == amount {
                    self.sync_event_signal(object)?;
                }
                Ok(Some(Value::I32(i32::from(count == amount))))
            }
            "AddCount" | "TryAddCount" => {
                let amount = args.get(1).map(Value::as_i32).transpose()?.unwrap_or(1);
                if amount < 1 {
                    return Err(range("signalCount must be positive").into());
                }
                self.sync_open(object)?;
                let count = self.sync_i32(object, COUNT)?;
                if count == 0 {
                    return if method.name == "TryAddCount" {
                        Ok(Some(Value::I32(0)))
                    } else {
                        Err(state("The countdown has already completed").into())
                    };
                }
                let next = count
                    .checked_add(amount)
                    .ok_or_else(|| state("The countdown count would overflow"))?;
                self.sync_set(object, COUNT, Value::I32(next))?;
                Ok((method.name == "TryAddCount").then_some(Value::I32(1)))
            }
            "Wait" => {
                if countdown
                    && params.first() == Some(&TypeHandle::builtin(8))
                    && args[1].as_i32()? < -1
                {
                    return Err(range("millisecondsTimeout must be at least -1").into());
                }
                let wait = self.sync_wait_arguments(args, params, object, false)?;
                let result = if self.sync_i32(object, COUNT)? == 0 {
                    true
                } else if wait.timeout == 0 {
                    false
                } else {
                    crate::platform::require_blocking_waits()?;
                    let waiter = self.sync_new_waiter(object, EVENT_WAIT, &wait.token)?;
                    self.sync_wait_for_result(waiter, wait.timeout, wait.token)?
                };
                Ok(wait.has_timeout.then_some(Value::I32(i32::from(result))))
            }
            "Dispose" => {
                if self.sync_i32(object, DISPOSED)? != 0 {
                    return Ok(None);
                }
                let disposing = args[1].as_i32()? != 0;
                if countdown && !disposing {
                    return Ok(None);
                }
                self.sync_no_pending(object, "Dispose")?;
                self.sync_set(object, DISPOSED, Value::I32(1))?;
                if disposing {
                    self.sync_close_handle(object)?;
                }
                Ok(None)
            }
            _ => Err(unsupported(method)),
        }
    }
    fn sync_event_signal(&mut self, object: ObjectRef) -> VmResult<()> {
        self.sync_update_handle(object, true)?;
        for waiter in self.sync_waiters(object)? {
            self.sync_finish_wait(waiter, SUCCEEDED, Value::Null)?;
        }
        self.thread_notify();
        Ok(())
    }
}
