//! Explicit Linux/CoreCLR-8 Thread surface and bounded per-domain pool policy.
//! Public validation and culture/apartment contracts are based on the pinned
//! dotnet/runtime v8.0.22 sources (MIT) in validation/dev14/threading-profile-source.
//! Worker growth is deliberately an embedding FIFO policy, not CLR hill climbing.
use super::*;

const MAX_POOL_THREADS: usize = i16::MAX as usize;

#[derive(Clone, Copy)]
pub(super) struct PoolLimits {
    pub(super) min_worker: usize,
    pub(super) max_worker: usize,
    pub(super) min_io: usize,
    pub(super) max_io: usize,
}

impl Default for PoolLimits {
    fn default() -> Self {
        Self {
            min_worker: thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .clamp(1, MAX_POOL_THREADS),
            max_worker: MAX_POOL_THREADS,
            min_io: 1,
            max_io: 1000,
        }
    }
}

fn unsupported(method: &ExternalMethod) -> Trap {
    Error::Unsupported(format!(
        "threading profile {}::{}, {:?}",
        method.owner.token, method.name, method.signature
    ))
    .into()
}

impl Runtime {
    /// Consume one pending request only at an actual interruptible boundary.
    /// Repeated Interrupt calls before delivery coalesce, as on CoreCLR.
    pub(crate) fn thread_check_interrupt(&mut self) -> Result<()> {
        let id = self.thread_id;
        if let Some(info) = self.threading.threads.get_mut(&id) {
            if info.interrupt_pending {
                info.interrupt_pending = false;
                return Err(managed(
                    "System.Threading.ThreadInterruptedException",
                    "Thread was interrupted from a waiting state.",
                ));
            }
        }
        Ok(())
    }

    /// Park an operation that may be interrupted. The caller checks its own
    /// completion before entering again; a committed acquisition is never lost
    /// just because an Interrupt request arrived after another waiter won.
    pub(crate) fn thread_wait_park(&mut self, timeout: Option<Duration>) -> Result<()> {
        self.thread_check_interrupt()?;
        self.thread_wait_park_uninterruptible(timeout)
    }

    /// Monitor.Wait must reacquire its original lock even after interruption.
    /// This retains the observable waiting state while deferring delivery.
    pub(crate) fn thread_wait_park_uninterruptible(
        &mut self,
        timeout: Option<Duration>,
    ) -> Result<()> {
        let id = self.thread_id;
        if let Some(info) = self.threading.threads.get_mut(&id) {
            info.wait_depth = info
                .wait_depth
                .checked_add(1)
                .ok_or_else(|| Error::ResourceLimit("thread wait nesting overflow".into()))?;
        }
        let result = self.thread_park(timeout);
        if let Some(info) = self.threading.threads.get_mut(&id) {
            info.wait_depth = info.wait_depth.saturating_sub(1);
        }
        result
    }

    fn thread_shape(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
        instance: bool,
        parameters: &[&str],
        returned: &str,
    ) -> bool {
        if !method.owner.is_builtin() || !method.owner.generic_args.is_empty() {
            return false;
        }
        let mut resolved = Vec::new();
        for name in parameters {
            let ty = if let Some(element) = name.strip_suffix('&') {
                let element = self.builtin_type(element);
                let Ok(ty) = self.compound_type(element, CompoundTypeKind::ByRef) else {
                    return false;
                };
                ty
            } else {
                self.builtin_type(name)
            };
            resolved.push(ty);
        }
        let returned = self.builtin_type(returned);
        self.async_signature_shape(method, args, instance, 0, &resolved, &returned)
    }

    pub(super) fn thread_classic_signature(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<()> {
        let key = self.external_key(method)?;
        let p = key
            .parameter_types
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let (instance, returned) = match method.name.as_str() {
            "get_CurrentThread" if p.is_empty() => (false, "System.Threading.Thread"),
            "Sleep" if p == ["System.Int32"] || p == ["System.TimeSpan"] => (false, "System.Void"),
            "Yield" if p.is_empty() => (false, "System.Boolean"),
            "MemoryBarrier" if p.is_empty() => (false, "System.Void"),
            "SpinWait" if p == ["System.Int32"] => (false, "System.Void"),
            ".ctor"
                if matches!(
                    p.first(),
                    Some(
                        &"System.Threading.ThreadStart"
                            | &"System.Threading.ParameterizedThreadStart"
                    )
                ) && (p.len() == 1 || p.len() == 2 && p[1] == "System.Int32") =>
            {
                (true, "System.Void")
            }
            "get_ManagedThreadId" if p.is_empty() => (true, "System.Int32"),
            "get_IsThreadPoolThread" | "get_IsAlive" | "get_IsBackground" if p.is_empty() => {
                (true, "System.Boolean")
            }
            "get_ThreadState" if p.is_empty() => (true, "System.Threading.ThreadState"),
            "get_Name" if p.is_empty() => (true, "System.String"),
            "set_Name" if p == ["System.String"] => (true, "System.Void"),
            "set_IsBackground" if p == ["System.Boolean"] => (true, "System.Void"),
            "Start" | "UnsafeStart" if p.is_empty() || p == ["System.Object"] => {
                (true, "System.Void")
            }
            "Join" if p.is_empty() => (true, "System.Void"),
            "Join" if p == ["System.Int32"] || p == ["System.TimeSpan"] => (true, "System.Boolean"),
            _ => return Err(unsupported(method)),
        };
        if !self.thread_shape(method, args, instance, &p, returned) {
            return Err(unsupported(method));
        }
        Ok(())
    }

    pub(super) fn thread_profile_call(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !matches!(
            method.name.as_str(),
            "Interrupt"
                | "Abort"
                | "ResetAbort"
                | "Suspend"
                | "Resume"
                | "GetApartmentState"
                | "SetApartmentState"
                | "TrySetApartmentState"
                | "get_ApartmentState"
                | "set_ApartmentState"
                | "get_Priority"
                | "set_Priority"
                | "get_CurrentCulture"
                | "get_CurrentUICulture"
                | "set_CurrentCulture"
                | "set_CurrentUICulture"
        ) {
            return None;
        }
        Some((|| {
            let key = self.external_key(method)?;
            let p = key
                .parameter_types
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            let (instance, returned) = match method.name.as_str() {
                "Interrupt" | "Suspend" | "Resume" if p.is_empty() => (true, "System.Void"),
                "Abort" if p.is_empty() || p == ["System.Object"] => (true, "System.Void"),
                "ResetAbort" if p.is_empty() => (false, "System.Void"),
                "GetApartmentState" | "get_ApartmentState" if p.is_empty() => {
                    (true, "System.Threading.ApartmentState")
                }
                "SetApartmentState" | "set_ApartmentState"
                    if p == ["System.Threading.ApartmentState"] =>
                {
                    (true, "System.Void")
                }
                "TrySetApartmentState" if p == ["System.Threading.ApartmentState"] => {
                    (true, "System.Boolean")
                }
                "get_Priority" if p.is_empty() => (true, "System.Threading.ThreadPriority"),
                "set_Priority" if p == ["System.Threading.ThreadPriority"] => (true, "System.Void"),
                "get_CurrentCulture" | "get_CurrentUICulture" if p.is_empty() => {
                    (true, "System.Globalization.CultureInfo")
                }
                "set_CurrentCulture" | "set_CurrentUICulture"
                    if p == ["System.Globalization.CultureInfo"] =>
                {
                    (true, "System.Void")
                }
                _ => return Err(unsupported(method)),
            };
            if !self.thread_shape(method, args, instance, &p, returned) {
                return Err(unsupported(method));
            }
            let id = if instance {
                self.thread_value_id(&args[0])?
            } else {
                self.thread_id
            };
            let name = method.name.as_str();
            if matches!(name, "Abort" | "ResetAbort" | "Suspend" | "Resume") {
                return Err(managed("System.PlatformNotSupportedException", "Asynchronous thread abort/suspension is unavailable in the selected CoreCLR/Linux profile.").into());
            }
            let info = self
                .threading
                .threads
                .get(&id)
                .ok_or_else(|| invalid("Thread state no longer exists"))?;
            match name {
                "Interrupt" => {
                    if info.status != ThreadStatus::Stopped {
                        self.threading
                            .threads
                            .get_mut(&id)
                            .unwrap()
                            .interrupt_pending = true;
                        self.thread_notify();
                    }
                    Ok(None)
                }
                "GetApartmentState" | "get_ApartmentState" => Ok(Some(Value::I32(2))),
                "SetApartmentState" | "TrySetApartmentState" | "set_ApartmentState" => {
                    let state = args[1].as_i32()?;
                    if !(0..=2).contains(&state) {
                        return Err(self.completion_parameter_error(
                            "System.ArgumentOutOfRangeException",
                            "state",
                        ));
                    }
                    if state != 2 && name == "SetApartmentState" {
                        return Err(managed(
                            "System.PlatformNotSupportedException",
                            "COM apartments are unavailable on this Linux profile.",
                        )
                        .into());
                    }
                    Ok((name == "TrySetApartmentState")
                        .then_some(Value::I32(i32::from(state == 2))))
                }
                "get_Priority" | "set_Priority" => {
                    if info.status == ThreadStatus::Stopped {
                        return Err(managed(
                            "System.Threading.ThreadStateException",
                            "Thread has stopped.",
                        )
                        .into());
                    }
                    if name == "set_Priority" && !(0..=4).contains(&args[1].as_i32()?) {
                        return Err(managed(
                            "System.ArgumentOutOfRangeException",
                            "Thread priority is outside its enum range.",
                        )
                        .into());
                    }
                    Err(Error::Unsupported("Thread priority requires a real native scheduler-priority backend; no logical-only priority is reported or accepted".into()).into())
                }
                "get_CurrentCulture" | "get_CurrentUICulture" => {
                    if id != self.thread_id {
                        return Err(managed(
                            "System.InvalidOperationException",
                            "Culture can be read only on the current thread.",
                        )
                        .into());
                    }
                    Ok(Some(self.globalization_get_current_culture(
                        name == "get_CurrentUICulture",
                    )?))
                }
                "set_CurrentCulture" | "set_CurrentUICulture" => {
                    let ui = name == "set_CurrentUICulture";
                    if matches!(args[1], Value::Null) {
                        return Err(self
                            .completion_parameter_error("System.ArgumentNullException", "value"));
                    }
                    if id != self.thread_id && info.status != ThreadStatus::Unstarted {
                        return Err(managed(
                            "System.InvalidOperationException",
                            "Culture can be changed only on the current or an unstarted thread.",
                        )
                        .into());
                    }
                    if id == self.thread_id {
                        self.globalization_set_current_culture(ui, args[1].clone())?;
                    } else {
                        let ty = self.value_type(&args[1])?;
                        if !ty.is_builtin()
                            || self.base_type_name(&ty)? != "System.Globalization.CultureInfo"
                        {
                            return Err(Error::Unsupported(
                                "custom CultureInfo on an unstarted thread".into(),
                            )
                            .into());
                        }
                        let object = args[0].as_object()?;
                        self.heap.mutate_data(object, |data| {
                            let ObjectData::Instance { ty, fields } = data else {
                                return Err(invalid("Thread storage"));
                            };
                            fields.insert(
                                FieldHandle::new(
                                    usize::MAX,
                                    if ui {
                                        THREAD_UI_CULTURE
                                    } else {
                                        THREAD_CULTURE
                                    },
                                    ty.clone(),
                                ),
                                args[1].clone(),
                            );
                            Ok(())
                        })?;
                    }
                    Ok(None)
                }
                _ => Err(unsupported(method)),
            }
        })())
    }

    pub(super) fn thread_apply_start_cultures(&mut self, object: ObjectRef) -> Result<()> {
        for (token, ui) in [(THREAD_CULTURE, false), (THREAD_UI_CULTURE, true)] {
            let value = match self.heap.get(object)? {
                ObjectData::Instance { ty, fields } => fields
                    .get(&FieldHandle::new(usize::MAX, token, ty.clone()))
                    .cloned()
                    .unwrap_or(Value::Null),
                _ => return Err(invalid("Thread storage")),
            };
            if !matches!(value, Value::Null) {
                self.globalization_set_current_culture(ui, value)
                    .map_err(|trap| self.public_error(trap))?;
            }
        }
        Ok(())
    }

    pub(in crate::runtime) fn thread_pool_ensure_capacity(&mut self, additional_jobs: usize) -> Result<()> {
        let queued = self
            .threading
            .pool_jobs
            .len()
            .checked_add(additional_jobs)
            .ok_or_else(|| Error::ResourceLimit("thread pool queue size overflow".into()))?;
        while queued
            > self
                .threading
                .pool_workers
                .saturating_sub(self.threading.pool_busy)
            && self.threading.pool_workers < self.threading.pool_limits.max_worker
        {
            let id = self.thread_gate.allocate_id()?;
            self.threading.pool_workers += 1;
            let started = Self::native_worker(
                self.thread_gate.clone(),
                id,
                true,
                |runtime| runtime.thread_pool_loop(),
                Some(format!("unity-clr-pool-{id}")),
                None,
            );
            if let Err(error) = started {
                self.threading.pool_workers -= 1;
                return Err(error);
            }
        }
        Ok(())
    }

    pub(super) fn thread_pool_classic_signature(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
    ) -> VmResult<()> {
        let key = self.external_key(method)?;
        let p = key
            .parameter_types
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let valid_overload = match method.name.as_str() {
            "QueueUserWorkItem" => {
                p == ["System.Threading.WaitCallback"]
                    || p == ["System.Threading.WaitCallback", "System.Object"]
            }
            "UnsafeQueueUserWorkItem" => p == ["System.Threading.WaitCallback", "System.Object"],
            _ => false,
        };
        if !valid_overload || !self.thread_shape(method, args, false, &p, "System.Boolean") {
            return Err(unsupported(method));
        }
        Ok(())
    }

    pub(super) fn thread_pool_profile_call(
        &mut self,
        method: &ExternalMethod,
        args: &[Value],
    ) -> Option<VmResult<Option<Value>>> {
        if !matches!(
            method.name.as_str(),
            "GetMinThreads"
                | "GetMaxThreads"
                | "GetAvailableThreads"
                | "SetMinThreads"
                | "SetMaxThreads"
                | "get_ThreadCount"
                | "get_PendingWorkItemCount"
                | "get_CompletedWorkItemCount"
        ) {
            return None;
        }
        Some((|| {
            let name = method.name.as_str();
            let (p, r): (&[&str], &str) = match name {
                "GetMinThreads" | "GetMaxThreads" | "GetAvailableThreads" => {
                    (&["System.Int32&", "System.Int32&"], "System.Void")
                }
                "SetMinThreads" | "SetMaxThreads" => {
                    (&["System.Int32", "System.Int32"], "System.Boolean")
                }
                "get_ThreadCount" => (&[], "System.Int32"),
                _ => (&[], "System.Int64"),
            };
            if !self.thread_shape(method, args, false, p, r) {
                return Err(unsupported(method));
            }
            let limits = self.threading.pool_limits;
            match name {
                "GetMinThreads" | "GetMaxThreads" | "GetAvailableThreads" => {
                    let (worker, io) = match name {
                        "GetMinThreads" => (limits.min_worker, limits.min_io),
                        "GetMaxThreads" => (limits.max_worker, limits.max_io),
                        _ => (
                            limits.max_worker.saturating_sub(self.threading.pool_busy),
                            limits.max_io,
                        ),
                    };
                    let (Value::ByRef(worker_ref), Value::ByRef(io_ref)) = (&args[0], &args[1])
                    else {
                        return Err(invalid(
                            "ThreadPool output parameters require managed addresses",
                        )
                        .into());
                    };
                    self.write_byref(worker_ref, Value::I32(worker as i32))?;
                    self.write_byref(io_ref, Value::I32(io as i32))?;
                    Ok(None)
                }
                "SetMinThreads" => {
                    let worker = args[0].as_i32()?;
                    let io = args[1].as_i32()?;
                    if worker < 0
                        || io < 0
                        || worker as usize > limits.max_worker
                        || io as usize > limits.max_io
                    {
                        return Ok(Some(Value::I32(0)));
                    }
                    self.threading.pool_limits.min_worker = (worker as usize).max(1);
                    self.threading.pool_limits.min_io = (io as usize).max(1);
                    self.thread_notify();
                    Ok(Some(Value::I32(1)))
                }
                "SetMaxThreads" => {
                    let worker = args[0].as_i32()?;
                    let io = args[1].as_i32()?;
                    if worker <= 0
                        || io <= 0
                        || (worker as usize) < limits.min_worker
                        || (io as usize) < limits.min_io
                    {
                        return Ok(Some(Value::I32(0)));
                    }
                    self.threading.pool_limits.max_worker = (worker as usize).min(MAX_POOL_THREADS);
                    self.threading.pool_limits.max_io = (io as usize).min(MAX_POOL_THREADS);
                    self.thread_pool_ensure_capacity(0)?;
                    self.thread_notify();
                    Ok(Some(Value::I32(1)))
                }
                "get_ThreadCount" => Ok(Some(Value::I32(
                    self.threading.pool_workers.min(i32::MAX as usize) as i32,
                ))),
                "get_PendingWorkItemCount" => Ok(Some(Value::I64(
                    self.threading.pool_jobs.len().min(i64::MAX as usize) as i64,
                ))),
                "get_CompletedWorkItemCount" => Ok(Some(Value::I64(
                    self.threading.pool_completed.min(i64::MAX as u64) as i64,
                ))),
                _ => Err(unsupported(method)),
            }
        })())
    }
}

#[cfg(test)]
mod tests;
