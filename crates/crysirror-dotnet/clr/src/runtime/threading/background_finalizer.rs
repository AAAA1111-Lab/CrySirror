//! Dedicated finalizer thread. This must not use native_worker/thread_pool_loop:
//! those workers retain a strong domain handle while idle.
use super::*;
use crate::runtime::finalization::FinalizerSignal;
use std::sync::Weak;

struct SignalCompletion(Arc<FinalizerSignal>);
impl Drop for SignalCompletion {
    fn drop(&mut self) {
        self.0.finish();
    }
}

impl DomainGate {
    pub(super) fn close_finalizer(&self, state: &GateState) {
        if let Some(signal) = state.finalizer_signal.as_ref().and_then(Weak::upgrade) {
            signal.close();
        }
    }
}

impl Runtime {
    pub(in crate::runtime) fn start_background_finalizer(
        &mut self,
        signal: Arc<FinalizerSignal>,
    ) -> Result<u64> {
        crate::platform::require_native_threads()?;
        let id = self.thread_gate.allocate_id()?;
        let weak_gate = Arc::downgrade(&self.thread_gate);
        self.thread_gate.lock().finalizer_signal = Some(Arc::downgrade(&signal));
        let worker_signal = signal.clone();
        let started = thread::Builder::new()
            .name(format!("unity-clr-finalizer-{id}"))
            .spawn(move || Self::background_finalizer_main(weak_gate, id, worker_signal));
        if let Err(error) = started {
            self.thread_gate.lock().finalizer_signal = None;
            signal.close();
            return Err(Error::Host(format!(
                "could not start dedicated finalizer OS thread: {error}"
            )));
        }
        Ok(id)
    }

    fn background_finalizer_main(
        weak_gate: Weak<DomainGate>,
        id: u64,
        signal: Arc<FinalizerSignal>,
    ) {
        let _completion = SignalCompletion(signal.clone());
        while signal.wait() {
            // Upgrade only for actual queued work; drop this Arc and the
            // Runtime before sleeping so an idle worker cannot retain a domain.
            let Some(gate) = weak_gate.upgrade() else {
                break;
            };
            let state = gate.lock();
            if state.closing {
                break;
            }
            let (mut state, domain) = gate.acquire(state, id);
            state.active_native.insert(thread::current().id());
            drop(state);
            let mut runtime = Runtime::from_thread_domain(gate, domain, id, false, true, false);
            let result = catch_unwind(AssertUnwindSafe(|| {
                runtime.thread_status_check()?;
                if runtime.config.finalizer_mode != FinalizerMode::Background {
                    return Err(Error::Unsupported(
                        "cannot change finalizer mode after the background worker starts".into(),
                    ));
                }
                runtime.thread_object(id, false, false)?;
                if let Some(info) = runtime.threading.threads.get_mut(&id) {
                    info.background = true;
                    if info.name.is_none() {
                        info.name = Some("Finalizer".encode_utf16().collect());
                    }
                }
                runtime.drain_finalizers_here().map(|_| ())
            }));
            runtime.finish_background_finalizer_batch();
            let failure = match result {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(format!(
                    "background finalizer failure; runtime is closed: {error}"
                )),
                Err(_) => Some("dedicated finalizer thread panicked; runtime is closed".into()),
            };
            if let Some(reason) = failure {
                runtime.poison_domain(reason);
                runtime.thread_finish(None);
                break;
            }
            if runtime.thread_gate.lock().closing {
                runtime.thread_finish(None);
                break;
            }
            // CoreCLR retains this physical thread's ThreadStatic/AsyncLocal
            // state across batches. These shared-domain context slots already
            // participate in precise GC roots, including between batches.
            let execution = runtime.execution_context.clone();
            let synchronization = runtime.synchronization_context.clone();
            runtime
                .host_contexts
                .insert(id, (execution, synchronization));
            drop(runtime);
        }
    }
}
