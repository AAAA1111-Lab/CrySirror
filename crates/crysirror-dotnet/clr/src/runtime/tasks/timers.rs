//! Traced timer controls with real pool callbacks and explicit drain completion.
//! The public Timer wrapper is weakly tracked, just as its finalizable holder is
//! separate from the scheduled callback in CoreCLR. TimeProvider timers retain
//! their wrapper while scheduled, as required by that API.
use super::*;
#[cfg(test)]
mod tests;
const TIMER: &str = "System.Threading.Timer";
const PROVIDER_TIMER: &str = "System.TimeProvider+SystemTimeProviderTimer";
const CONTROL: u32 = 0xfe05_0001;
const CALLBACK: u32 = 0xfe05_0002;
const STATE: u32 = 0xfe05_0003;
const PERIOD: u32 = 0xfe05_0004;
const GENERATION: u32 = 0xfe05_0005;
const RUNNING: u32 = 0xfe05_0006;
const NOTIFY: u32 = 0xfe05_0007;
const EVER_FIRED: u32 = 0xfe05_0008;
const KEEP_WRAPPER: u32 = 0xfe05_0009;

impl Runtime {
    pub(crate) fn task_release_unreachable_timers(&mut self) -> Result<()> {
        let dead: Vec<_> = self
            .task_scheduler
            .timer_owners
            .iter()
            .filter(|(owner, _)| !self.heap.is_live(**owner))
            .map(|(owner, control)| (*owner, *control))
            .collect();
        for (owner, control) in dead {
            self.task_scheduler.timer_owners.remove(&owner);
            if self.heap.is_live(control) {
                self.async_set(&Value::Object(control), DISPOSED, Value::I32(1))?;
                self.async_remove_timers_for(&Value::Object(control))?;
                if self.async_i32(&Value::Object(control), RUNNING, 0)? == 0 {
                    self.timer_clear_callbacks(control)?;
                }
            }
        }
        Ok(())
    }

    fn timer_clear_callbacks(&mut self, control: ObjectRef) -> Result<()> {
        for token in [CALLBACK, STATE, EXECUTION_CONTEXT, KEEP_WRAPPER] {
            self.async_set(&Value::Object(control), token, Value::Null)?;
        }
        Ok(())
    }

    pub(super) fn timer_create(
        &mut self,
        wrapper: ObjectRef,
        callback: Value,
        state: Value,
        due: i64,
        period: i64,
        keep: bool,
    ) -> VmResult<()> {
        if matches!(callback, Value::Null) {
            return Err(self.completion_parameter_error("System.ArgumentNullException", "callback"));
        }
        let _wrapper = self.heap.root(wrapper)?;
        let ty = self.builtin_type("UnityClr.TimerControl");
        let control = self.new_object(&ty)?;
        let _control = self.heap.root(control)?;
        let context = self.capture_execution_context()?;
        for (token, value) in [
            (CALLBACK, callback),
            (STATE, state),
            (PERIOD, Value::I64(period)),
            (GENERATION, Value::I64(0)),
            (RUNNING, Value::I32(0)),
            (EXECUTION_CONTEXT, context),
            (
                KEEP_WRAPPER,
                if keep {
                    Value::Object(wrapper)
                } else {
                    Value::Null
                },
            ),
        ] {
            self.async_set(&Value::Object(control), token, value)?;
        }
        self.async_set(&Value::Object(wrapper), CONTROL, Value::Object(control))?;
        if !keep {
            self.task_scheduler.timer_owners.insert(wrapper, control);
        }
        self.timer_change_control(control, due, period)?;
        Ok(())
    }

    pub(super) fn timer_control(&self, wrapper: &Value) -> Result<ObjectRef> {
        self.async_get(wrapper, CONTROL)?.as_object()
    }

    fn timer_schedule_tick(&mut self, control: ObjectRef, due: i64, generation: i64) -> Result<()> {
        let work = self.async_work(
            TIMER_TICK,
            Value::Object(control),
            Value::I64(generation),
            Value::Null,
        )?;
        self.async_set(&Value::Object(work), POOL_DISPATCH, Value::I32(1))?;
        self.async_schedule_timer(
            crate::platform::instant_now()? + Duration::from_millis(due as u64),
            work,
        )
    }

    pub(super) fn timer_change_control(
        &mut self,
        control: ObjectRef,
        due: i64,
        period: i64,
    ) -> VmResult<bool> {
        let value = Value::Object(control);
        if self.async_i32(&value, DISPOSED, 0)? != 0 {
            return Ok(false);
        }
        let generation = match self.async_get(&value, GENERATION)? {
            Value::I64(v) => v.wrapping_add(1),
            _ => 1,
        };
        let mut pending = Vec::new();
        for timer in std::mem::take(&mut self.task_scheduler.timers) {
            if self.async_get(&Value::Object(timer.1.object()), PAYLOAD)? != value {
                pending.push(timer);
            }
        }
        self.task_scheduler.timers = pending;
        self.async_set(&value, GENERATION, Value::I64(generation))?;
        self.async_set(&value, PERIOD, Value::I64(period))?;
        if due >= 0 {
            self.timer_schedule_tick(control, due, generation)?;
        }
        Ok(true)
    }

    pub(super) fn timer_was_fired(&self, wrapper: &Value) -> Result<bool> {
        let control = self.timer_control(wrapper)?;
        Ok(self.async_i32(&Value::Object(control), EVER_FIRED, 0)? != 0)
    }

    pub(super) fn timer_fire(&mut self, work: ObjectRef) -> VmResult<()> {
        let control = self.async_get(&Value::Object(work), PAYLOAD)?.as_object()?;
        let value = Value::Object(control);
        if self.async_i32(&value, DISPOSED, 0)? != 0 {
            return Ok(());
        }
        let _control = self.heap.root(control)?;
        let running = self
            .async_i32(&value, RUNNING, 0)?
            .checked_add(1)
            .ok_or_else(|| managed("System.OutOfMemoryException", "too many timer callbacks"))?;
        self.async_set(&value, RUNNING, Value::I32(running))?;
        let callback = self.async_get(&value, CALLBACK)?;
        let state = self.async_get(&value, STATE)?;
        let context = self.async_get(&value, EXECUTION_CONTEXT)?;
        let outcome = self.with_execution_context(context, |runtime| {
            runtime.async_invoke_delegate(callback, vec![state])
        });
        self.complete_with_cleanup(outcome, std::slice::from_ref(&value), |runtime| {
            let running = runtime.async_i32(&value, RUNNING, 0)? - 1;
            runtime.async_set(&value, RUNNING, Value::I32(running))?;
            if running == 0 && runtime.async_i32(&value, DISPOSED, 0)? != 0 {
                runtime.timer_finish_dispose(control)?;
            }
            Ok(())
        })
        .map(|_| ())
    }

    /// A timer tick is committed when the driver queues it. Change affects
    /// future ticks; a callback already queued may still run. Dispose cancels
    /// both scheduled and queued callbacks and drains the running callbacks.
    pub(super) fn timer_mark_queued(&mut self, work: ObjectRef) -> Result<()> {
        let value = Value::Object(work);
        let kind = self.async_i32(&value, KIND, -1)?;
        let payload = self.async_get(&value, PAYLOAD)?;
        if kind == CANCEL_SOURCE {
            self.async_set(&payload, CANCEL_TIMER_QUEUED, Value::I32(1))?;
        } else if kind == TIMER_TICK {
            self.async_set(&payload, EVER_FIRED, Value::I32(1))?;
            let period = self.async_get(&payload, PERIOD)?.as_i64()?;
            if period > 0 && self.async_i32(&payload, DISPOSED, 0)? == 0 {
                let generation = self.async_get(&payload, GENERATION)?.as_i64()?;
                self.timer_schedule_tick(payload.as_object()?, period, generation)?;
            }
        }
        Ok(())
    }

    fn timer_finish_dispose(&mut self, control: ObjectRef) -> VmResult<()> {
        let notify = self.async_get(&Value::Object(control), NOTIFY)?;
        self.timer_clear_callbacks(control)?;
        if !matches!(notify, Value::Null) {
            let ty = self.value_type(&notify)?;
            let task = self.builtin_type("System.Threading.Tasks.Task");
            if self.type_assignable(&ty, &task)? {
                self.async_complete(notify.as_object()?, SUCCEEDED, Value::Null, Value::Null)?;
            } else {
                self.timer_signal_wait_handle(notify.as_object()?)?;
            }
        }
        Ok(())
    }

    fn timer_signal_wait_handle(&mut self, object: ObjectRef) -> VmResult<()> {
        let method = ExternalMethod {
            owner: self.builtin_type("System.Threading.EventWaitHandle"),
            name: "Set".into(),
            signature: MethodSig {
                has_this: true,
                explicit_this: false,
                generic_arity: 0,
                return_type: TypeSig::Bool,
                params: vec![],
                calling_convention: 0,
                sentinel: None,
            },
            assembly: usize::MAX,
            method_args: vec![],
            method_token: None,
        };
        self.wait_handle_call(&method, &[Value::Object(object)])
            .ok_or_else(|| invalid("timer event signaling dispatch"))??;
        Ok(())
    }

    fn timer_dispose(
        &mut self,
        control: ObjectRef,
        notify: Option<Value>,
        asynchronous: bool,
    ) -> VmResult<Option<Value>> {
        let value = Value::Object(control);
        let canceled = self.async_i32(&value, DISPOSED, 0)? != 0;
        if notify.is_some() && canceled {
            return Ok(Some(Value::I32(0)));
        }
        if !canceled {
            self.async_set(&value, DISPOSED, Value::I32(1))?;
            self.async_remove_timers_for(&value)?;
        }
        if let Some(notify) = notify {
            self.async_set(&value, NOTIFY, notify)?;
            if self.async_i32(&value, RUNNING, 0)? == 0 {
                self.timer_finish_dispose(control)?;
            }
            return Ok(Some(Value::I32(1)));
        }
        if asynchronous {
            let returned = self.builtin_type("System.Threading.Tasks.ValueTask");
            let previous = self.async_get(&value, NOTIFY)?;
            if !matches!(previous, Value::Null) {
                let ty = self.value_type(&previous)?;
                let task_type = self.builtin_type("System.Threading.Tasks.Task");
                if !self.type_assignable(&ty, &task_type)? {
                    let task = self.async_new_task(None)?;
                    let error = self.completion_error(
                        "System.InvalidOperationException",
                        "The timer has already been closed using a wait handle.",
                    )?;
                    self.async_complete(task, FAULTED, Value::Null, Value::Object(error))?;
                    return Ok(Some(
                        self.async_struct(returned, &[(TASK, Value::Object(task))]),
                    ));
                }
            }
            if self.async_i32(&value, RUNNING, 0)? == 0 {
                self.timer_clear_callbacks(control)?;
                return Ok(Some(self.async_struct(returned, &[])));
            }
            let task = if matches!(previous, Value::Null) {
                let task = self.async_new_task(None)?;
                self.async_set(&Value::Object(task), ASYNC_CONTINUATIONS, Value::I32(1))?;
                self.async_set(&value, NOTIFY, Value::Object(task))?;
                Value::Object(task)
            } else {
                previous
            };
            return Ok(Some(self.async_struct(returned, &[(TASK, task)])));
        }
        if self.async_i32(&value, RUNNING, 0)? == 0 {
            self.timer_clear_callbacks(control)?;
        }
        Ok(None)
    }

    fn timer_interval(&mut self, value: &Value, ty: &TypeHandle, parameter: &str) -> VmResult<i64> {
        let milliseconds = if *ty == TypeHandle::builtin(8) {
            i64::from(value.as_i32()?)
        } else if *ty == TypeHandle::builtin(9) {
            let value = value.as_i32()? as u32;
            if value == u32::MAX {
                -1
            } else {
                i64::from(value)
            }
        } else if *ty == TypeHandle::builtin(10) {
            value.as_i64()?
        } else if self.base_type_name(ty)? == "System.TimeSpan" {
            return self.completion_timeout(value, parameter);
        } else {
            return Err(invalid("unvalidated timer interval type").into());
        };
        if !(-1..=4_294_967_294).contains(&milliseconds) {
            return Err(
                self.completion_parameter_error("System.ArgumentOutOfRangeException", parameter)
            );
        }
        Ok(milliseconds)
    }

    pub(crate) fn timer_runtime_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !e.owner.is_builtin() {
            return None;
        }
        let name = self.base_type_name(&e.owner).ok()?;
        let direct = matches!(name.as_str(), TIMER | PROVIDER_TIMER);
        let inherited = matches!(
            name.as_str(),
            "System.Threading.ITimer" | "System.IDisposable" | "System.IAsyncDisposable"
        ) && e.signature.has_this
            && args
                .first()
                .and_then(|v| self.value_type(v).ok())
                .and_then(|ty| self.base_type_name(&ty).ok())
                .is_some_and(|n| matches!(n.as_str(), TIMER | PROVIDER_TIMER));
        if !direct && !inherited {
            return None;
        }
        if matches!(
            e.name.as_str(),
            "GetType" | "ToString" | "GetHashCode" | "Equals"
        ) {
            return None;
        }
        Some((|| {
            // Binding an interface slot is stricter than recognizing a Timer
            // receiver. A forged IDisposable.Change must never reschedule it.
            match name.as_str() {
                "System.IDisposable" if e.name != "Dispose" || !e.signature.params.is_empty() => {
                    return Err(unsupported(e));
                }
                "System.IAsyncDisposable"
                    if e.name != "DisposeAsync" || !e.signature.params.is_empty() =>
                {
                    return Err(unsupported(e));
                }
                "System.Threading.ITimer"
                    if !matches!(e.name.as_str(), "Change" | "Dispose" | "DisposeAsync") =>
                {
                    return Err(unsupported(e));
                }
                _ => {}
            }
            let callback = self.builtin_type("System.Threading.TimerCallback");
            let span = self.builtin_type("System.TimeSpan");
            let wait = self.builtin_type("System.Threading.WaitHandle");
            let value_task = self.builtin_type("System.Threading.Tasks.ValueTask");
            let parameters = e
                .signature
                .params
                .iter()
                .map(|p| self.resolve_sig(e.assembly, p, &e.owner.generic_args, &e.method_args))
                .collect::<Result<Vec<_>>>()?;
            let result = match e.name.as_str() {
                ".ctor" if name == TIMER && e.signature.has_this => TypeHandle::builtin(1),
                "Change" if e.signature.has_this => TypeHandle::builtin(2),
                "Dispose" if e.signature.has_this => {
                    if parameters.is_empty() {
                        TypeHandle::builtin(1)
                    } else {
                        TypeHandle::builtin(2)
                    }
                }
                "DisposeAsync" if e.signature.has_this => value_task,
                "get_ActiveCount" if name == TIMER && !e.signature.has_this => {
                    TypeHandle::builtin(10)
                }
                _ => return Err(unsupported(e)),
            };
            if !self.completion_contract(e, args, &parameters, &result)
                || !e.owner.generic_args.is_empty()
            {
                return Err(unsupported(e));
            }
            if e.name == "get_ActiveCount" {
                if !parameters.is_empty() {
                    return Err(unsupported(e));
                }
                return Ok(Some(Value::I64(self.task_scheduler.timers.len() as i64)));
            }
            if e.name == ".ctor" && parameters == [callback.clone()] {
                self.timer_create(
                    args[0].as_object()?,
                    args[1].clone(),
                    args[0].clone(),
                    -1,
                    -1,
                    false,
                )?;
                return Ok(None);
            }
            if e.name == ".ctor" || e.name == "Change" {
                let offset = if e.name == ".ctor" { 2 } else { 0 };
                if parameters.len() != offset + 2
                    || (offset == 2 && parameters[..2] != [callback, TypeHandle::builtin(28)])
                    || parameters[offset] != parameters[offset + 1]
                    || ![
                        TypeHandle::builtin(8),
                        TypeHandle::builtin(9),
                        TypeHandle::builtin(10),
                        span.clone(),
                    ]
                    .contains(&parameters[offset])
                    || (inherited
                        && name == "System.Threading.ITimer"
                        && parameters[offset] != span)
                {
                    return Err(unsupported(e));
                }
                let due = self.timer_interval(&args[offset + 1], &parameters[offset], "dueTime")?;
                let period =
                    self.timer_interval(&args[offset + 2], &parameters[offset], "period")?;
                if offset == 2 {
                    self.timer_create(
                        args[0].as_object()?,
                        args[1].clone(),
                        args[2].clone(),
                        due,
                        period,
                        false,
                    )?;
                    return Ok(None);
                }
                let control = self.timer_control(&args[0])?;
                return self
                    .timer_change_control(control, due, period)
                    .map(|ok| Some(Value::I32(i32::from(ok))));
            }
            let control = self.timer_control(&args[0])?;
            if e.name == "DisposeAsync" && parameters.is_empty() {
                return self.timer_dispose(control, None, true);
            }
            if e.name == "Dispose" && parameters.is_empty() {
                return self.timer_dispose(control, None, false);
            }
            if e.name == "Dispose" && name == TIMER && parameters == [wait] {
                if matches!(args[1], Value::Null) {
                    return Err(self.completion_parameter_error(
                        "System.ArgumentNullException",
                        "notifyObject",
                    ));
                }
                return self.timer_dispose(control, Some(args[1].clone()), false);
            }
            Err(unsupported(e))
        })())
    }
}
