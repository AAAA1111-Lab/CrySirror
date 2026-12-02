//! TimeProvider virtual calls, timer callback identities, and provider-backed
//! Task/CTS operations. Guest providers run managed code with normal dispatch.
use super::*;
const PROVIDER: &str = "System.TimeProvider";
const SYSTEM_PROVIDER: &str = "System.TimeProvider+SystemTimeProvider";
const PROVIDER_TIMER: &str = "System.TimeProvider+SystemTimeProviderTimer";
const SYSTEM: u32 = 0xfe06_0001;

impl Runtime {
    pub(super) fn completion_arm_provider_timer(
        &mut self,
        output: ObjectRef,
        work: ObjectRef,
        provider: Value,
        milliseconds: i64,
        original_span: Option<Value>,
    ) -> VmResult<()> {
        let _output = self.heap.root(output)?;
        let _work = self.heap.root(work)?;
        let kind = self.async_i32(&Value::Object(work), KIND, -1)?;
        let bridge = match kind {
            WAIT_TIMEOUT => WAIT_TIMER_BRIDGE,
            DELAY => DELAY_TIMER_BRIDGE,
            CANCEL_SOURCE => CTS_TIMER_BRIDGE,
            _ => return Err(invalid("provider timer work kind").into()),
        };
        self.async_set(
            &Value::Object(output),
            PROVIDER_CALLBACK,
            Value::Object(work),
        )?;
        self.async_set(
            &Value::Object(output),
            PROVIDER_CALLBACK_KIND,
            Value::I32(bridge as i32),
        )?;
        let owner = self.builtin_type(PROVIDER);
        let callback_type = self.builtin_type("System.Threading.TimerCallback");
        let mut method = MethodHandle::new(usize::MAX, bridge);
        method
            .type_args
            .push(self.value_type(&Value::Object(output))?);
        let callback = self.heap.allocate(ObjectData::Delegate {
            ty: callback_type.clone(),
            invocations: vec![DelegateTarget {
                method,
                target: Value::Null,
            }],
        })?;
        let _callback = self.heap.root(callback)?;
        let span = self.builtin_type("System.TimeSpan");
        let timer = self.builtin_type("System.Threading.ITimer");
        let due = original_span
            .unwrap_or_else(|| self.time_value("System.TimeSpan", milliseconds * 10_000, 0, 0));
        let period = self.time_value("System.TimeSpan", -10_000, 0, 0);
        let result = self
            .with_context_flow_suppressed(|runtime| {
                runtime.async_interface_call(
                    provider,
                    owner,
                    "CreateTimer",
                    &[callback_type, TypeHandle::builtin(28), span.clone(), span],
                    timer,
                    &[Value::Object(callback), Value::Object(output), due, period],
                )
            })?
            .ok_or_else(|| invalid("TimeProvider.CreateTimer returned void"))?;
        self.async_set(&Value::Object(output), COMPLETION_TIMER, result)?;
        if kind != CANCEL_SOURCE && self.async_status(output)? >= SUCCEEDED {
            self.completion_cleanup_timer(output)?;
        }
        Ok(())
    }

    pub(super) fn provider_timer_callback(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<Option<Value>> {
        if args.len() != 1 || e.owner.generic_args.len() != 1 {
            return Err(unsupported(e));
        }
        if matches!(args[0], Value::Null) {
            return Err(managed(
                "System.NullReferenceException",
                "timer callback state is null",
            )
            .into());
        }
        let expected = e.owner.generic_args[0].clone();
        let actual = self.value_type(&args[0])?;
        let bridge = match self.base_type_name(&e.owner)?.as_str() {
            "UnityClr.WaitTimerCallback" => WAIT_TIMER_BRIDGE,
            "UnityClr.DelayTimerCallback" => DELAY_TIMER_BRIDGE,
            "UnityClr.CancellationTimerCallback" => CTS_TIMER_BRIDGE,
            _ => return Err(unsupported(e)),
        };
        if actual != expected
            || self.async_i32(&args[0], PROVIDER_CALLBACK_KIND, 0)? != bridge as i32
        {
            return Err(managed(
                "System.InvalidCastException",
                "timer callback state is not the expected promise",
            )
            .into());
        }
        if bridge == CTS_TIMER_BRIDGE {
            self.async_notify_cancellation(args[0].as_object()?, false)?;
        } else if let Value::Object(work) = self.async_get(&args[0], PROVIDER_CALLBACK)? {
            self.async_execute_work(work)?;
        }
        Ok(None)
    }

    fn provider_system(&mut self) -> Result<Value> {
        let provider = self.builtin_type(PROVIDER);
        let key = field(&provider, SYSTEM);
        if let Some(value) = self.statics.get(&key) {
            return Ok(value.clone());
        }
        let ty = self.builtin_type(SYSTEM_PROVIDER);
        let object = self.new_object(&ty)?;
        let value = Value::Object(object);
        self.statics.insert(key, value.clone());
        Ok(value)
    }

    pub(crate) fn time_provider_call(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !e.owner.is_builtin() {
            return None;
        }
        let name = self.base_type_name(&e.owner).ok()?;
        if !matches!(name.as_str(), PROVIDER | SYSTEM_PROVIDER) {
            return None;
        }
        if matches!(
            e.name.as_str(),
            "GetType" | "ToString" | "GetHashCode" | "Equals"
        ) {
            return None;
        }
        Some((|| {
            let provider = self.builtin_type(PROVIDER);
            let span = self.builtin_type("System.TimeSpan");
            let utc = self.builtin_type("System.DateTimeOffset");
            let timer = self.builtin_type("System.Threading.ITimer");
            let callback = self.builtin_type("System.Threading.TimerCallback");
            let long = TypeHandle::builtin(10);
            let (parameters, result, instance) = match e.name.as_str() {
                ".ctor" => (vec![], TypeHandle::builtin(1), true),
                "get_System" if name == PROVIDER => (vec![], provider.clone(), false),
                "GetUtcNow" => (vec![], utc, true),
                "get_TimestampFrequency" | "GetTimestamp" => (vec![], long.clone(), true),
                "GetElapsedTime" if e.signature.params.len() == 1 => {
                    (vec![long.clone()], span.clone(), true)
                }
                "GetElapsedTime" if e.signature.params.len() == 2 => {
                    (vec![long.clone(), long.clone()], span.clone(), true)
                }
                "CreateTimer" => (
                    vec![
                        callback,
                        TypeHandle::builtin(28),
                        span.clone(),
                        span.clone(),
                    ],
                    timer,
                    true,
                ),
                _ => return Err(unsupported(e)),
            };
            if e.signature.has_this != instance
                || !self.completion_contract(e, args, &parameters, &result)
                || !e.owner.generic_args.is_empty()
            {
                return Err(unsupported(e));
            }
            Ok(match e.name.as_str() {
                ".ctor" => None,
                "get_System" => Some(self.provider_system()?),
                "GetUtcNow" => {
                    Some(self.time_value("System.DateTimeOffset", time::utc_now()?, 0, 0))
                }
                "get_TimestampFrequency" => Some(Value::I64(1_000_000_000)),
                "GetTimestamp" => Some(Value::I64(time::timestamp()?)),
                "GetElapsedTime" => {
                    let end = if args.len() == 3 {
                        args[2].as_i64()?
                    } else {
                        self.async_interface_call(
                            args[0].clone(),
                            provider.clone(),
                            "GetTimestamp",
                            &[],
                            long.clone(),
                            &[],
                        )?
                        .ok_or_else(|| invalid("TimeProvider.GetTimestamp returned void"))?
                        .as_i64()?
                    };
                    let frequency = self
                        .async_interface_call(
                            args[0].clone(),
                            provider,
                            "get_TimestampFrequency",
                            &[],
                            long,
                            &[],
                        )?
                        .ok_or_else(|| invalid("TimeProvider.TimestampFrequency returned void"))?
                        .as_i64()?;
                    if frequency <= 0 {
                        return Err(managed(
                            "System.InvalidOperationException",
                            "TimeProvider.TimestampFrequency must be positive",
                        )
                        .into());
                    }
                    let ticks = (end.wrapping_sub(args[1].as_i64()?) as f64
                        * (10_000_000.0 / frequency as f64)) as i64;
                    Some(self.time_value("System.TimeSpan", ticks, 0, 0))
                }
                "CreateTimer" => {
                    if matches!(args[1], Value::Null) {
                        return Err(self.completion_parameter_error(
                            "System.ArgumentNullException",
                            "callback",
                        ));
                    }
                    let due = self.completion_timeout(&args[3], "dueTime")?;
                    let period = self.completion_timeout(&args[4], "period")?;
                    let ty = self.builtin_type(PROVIDER_TIMER);
                    let wrapper = self.new_object(&ty)?;
                    self.timer_create(
                        wrapper,
                        args[1].clone(),
                        args[2].clone(),
                        due,
                        period,
                        true,
                    )?;
                    Some(Value::Object(wrapper))
                }
                _ => unreachable!(),
            })
        })())
    }

    pub(super) fn provider_task_operation(
        &mut self,
        e: &ExternalMethod,
        args: &[Value],
        owner: &str,
    ) -> Option<VmResult<Option<Value>>> {
        let cts = owner == "System.Threading.CancellationTokenSource";
        let task_delay =
            owner == "System.Threading.Tasks.Task" && e.name == "Delay" && !e.signature.has_this;
        let ctor =
            cts && e.name == ".ctor" && e.signature.has_this && e.signature.params.len() == 2;
        let change = cts
            && e.name == "CancelAfter"
            && e.signature.has_this
            && args
                .first()
                .and_then(|v| self.async_get(v, COMPLETION_TIMER).ok())
                .is_some_and(|v| !matches!(v, Value::Null));
        let has_provider = e.signature.params.get(1).is_some_and(|sig| {
            self.resolve_sig(e.assembly, sig, &[], &[])
                .ok()
                .and_then(|ty| self.base_type_name(&ty).ok())
                .is_some_and(|n| n == PROVIDER)
        });
        if !change && !(has_provider && (ctor || task_delay)) {
            return None;
        }
        Some((|| {
            let span = self.builtin_type("System.TimeSpan");
            let provider = self.builtin_type(PROVIDER);
            let token_type = self.builtin_type("System.Threading.CancellationToken");
            if change {
                let parameter = if e.signature.params == [TypeSig::I4] {
                    TypeHandle::builtin(8)
                } else {
                    span
                };
                if !self.completion_contract(e, args, &[parameter], &TypeHandle::builtin(1)) {
                    return Err(unsupported(e));
                }
                if self.async_i32(&args[0], DISPOSED, 0)? != 0 {
                    return Err(managed(
                        "System.ObjectDisposedException",
                        "CancellationTokenSource is disposed",
                    )
                    .into());
                }
                let milliseconds = self.async_milliseconds(e, 0, &args[1], true)?;
                if self.async_i32(&args[0], CANCELED, 0)? == 0 {
                    let timer = self.async_get(&args[0], COMPLETION_TIMER)?;
                    let due = self.time_value("System.TimeSpan", milliseconds * 10_000, 0, 0);
                    let period = self.time_value("System.TimeSpan", -10_000, 0, 0);
                    let timer_type = self.builtin_type("System.Threading.ITimer");
                    let span = self.builtin_type("System.TimeSpan");
                    self.async_interface_call(
                        timer,
                        timer_type,
                        "Change",
                        &[span.clone(), span],
                        TypeHandle::builtin(2),
                        &[due, period],
                    )?;
                }
                return Ok(None);
            }
            let mut parameters = vec![span, provider];
            if task_delay && e.signature.params.len() == 3 {
                parameters.push(token_type.clone());
            }
            let returned = if ctor {
                TypeHandle::builtin(1)
            } else {
                self.builtin_type("System.Threading.Tasks.Task")
            };
            if !self.completion_contract(e, args, &parameters, &returned)
                || !e.owner.generic_args.is_empty()
            {
                return Err(unsupported(e));
            }
            let offset = usize::from(ctor);
            let milliseconds = self.completion_timeout(&args[offset], "delay")?;
            if matches!(args[offset + 1], Value::Null) {
                return Err(
                    self.completion_parameter_error("System.ArgumentNullException", "timeProvider")
                );
            }
            if ctor {
                if self.timespan_ticks(&args[1])? == 0 {
                    self.async_set(&args[0], CANCELED, Value::I32(1))?;
                } else {
                    let actual = self.value_type(&args[2])?;
                    let native = self.base_type_name(&actual)? == SYSTEM_PROVIDER;
                    self.async_set(
                        &args[0],
                        PROVIDER_NATIVE_TIMER,
                        Value::I32(i32::from(native)),
                    )?;
                    let work =
                        self.async_work(CANCEL_SOURCE, args[0].clone(), Value::Null, Value::Null)?;
                    self.completion_arm_provider_timer(
                        args[0].as_object()?,
                        work,
                        args[2].clone(),
                        milliseconds,
                        Some(args[1].clone()),
                    )?;
                }
                return Ok(None);
            }
            let token = if parameters.len() == 3 {
                self.async_token_value(&args[2])?
            } else {
                self.async_struct(token_type, &[])
            };
            let output = self.async_new_task(None)?;
            let _output = self.heap.root(output)?;
            self.async_set(&Value::Object(output), POOL_DISPATCH, Value::I32(1))?;
            if self.async_token_cancelled(&token)? {
                self.async_set(&Value::Object(output), CANCELLATION_TOKEN, token)?;
                self.async_complete(output, CANCELLED, Value::Null, Value::Null)?;
            } else if milliseconds == 0 {
                self.async_complete(output, SUCCEEDED, Value::Null, Value::Null)?;
            } else {
                if milliseconds > 0 {
                    let work =
                        self.async_work(DELAY, Value::Object(output), Value::Null, Value::Null)?;
                    self.completion_arm_provider_timer(
                        output,
                        work,
                        args[1].clone(),
                        milliseconds,
                        None,
                    )?;
                }
                if self.async_status(output)? < SUCCEEDED
                    && !matches!(self.async_get(&token, SOURCE)?, Value::Null)
                {
                    let work = self.async_work(
                        WAIT_CANCEL,
                        Value::Object(output),
                        token.clone(),
                        Value::Null,
                    )?;
                    self.async_set(
                        &Value::Object(output),
                        SOURCE,
                        self.async_get(&token, SOURCE)?,
                    )?;
                    self.async_set(
                        &Value::Object(output),
                        CANCELLATION_WORK,
                        Value::Object(work),
                    )?;
                    self.async_register_work(&token, work)?;
                }
            }
            Ok(Some(Value::Object(output)))
        })())
    }
}
