//! Host attachment retirement at real native thread exit. TLS destruction
//! publishes atomic markers only: it never takes the domain/gate lock, runs IL,
//! joins another thread, or keeps a destroyed runtime alive.
use super::*;
use std::cell::RefCell;
use std::sync::Weak;

struct Attachment {
    gate: Weak<DomainGate>,
    id: u64,
    exited: Arc<AtomicBool>,
    pending: Weak<AtomicBool>,
    changed: Weak<Condvar>,
    armed: bool,
}
impl Drop for Attachment {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        self.exited.store(true, Ordering::Release);
        // Upgrade only the tiny notification cells, never the domain. A
        // shutdown race cannot make this TLS destructor the last strong gate
        // owner and accidentally destroy the managed heap here.
        if let (Some(pending), Some(changed)) = (self.pending.upgrade(), self.changed.upgrade()) {
            pending.store(true, Ordering::Release);
            changed.notify_all();
        }
    }
}
thread_local! {
    static ATTACHMENTS: RefCell<Vec<Attachment>> = const { RefCell::new(Vec::new()) };
}

impl DomainGate {
    pub(super) fn register_host_lifetime(
        self: &Arc<Self>,
        state: &mut GateState,
        id: u64,
    ) -> Result<()> {
        let exited = state
            .host_lifetimes
            .entry(id)
            .or_insert_with(|| Arc::new(AtomicBool::new(false)))
            .clone();
        let result = ATTACHMENTS
            .try_with(|attachments| {
                let mut attachments = attachments
                    .try_borrow_mut()
                    .map_err(|_| Error::Host("reentrant native host TLS registration".into()))?;
                attachments.retain(|entry| entry.gate.strong_count() != 0);
                if let Some(entry) = attachments
                    .iter_mut()
                    .find(|entry| entry.gate.ptr_eq(&Arc::downgrade(self)))
                {
                    if entry.id == id && Arc::ptr_eq(&entry.exited, &exited) {
                        return Ok(());
                    }
                    entry.armed = false;
                    *entry = Attachment {
                        gate: Arc::downgrade(self),
                        id,
                        exited: exited.clone(),
                        pending: Arc::downgrade(&self.host_exits_pending),
                        changed: Arc::downgrade(&self.changed),
                        armed: true,
                    };
                } else {
                    attachments
                        .try_reserve(1)
                        .map_err(|e| Error::ResourceLimit(e.to_string()))?;
                    attachments.push(Attachment {
                        gate: Arc::downgrade(self),
                        id,
                        exited: exited.clone(),
                        pending: Arc::downgrade(&self.host_exits_pending),
                        changed: Arc::downgrade(&self.changed),
                        armed: true,
                    });
                }
                Ok(())
            })
            .unwrap_or_else(|_| {
                Err(Error::Host(
                    "native thread TLS teardown has already begun".into(),
                ))
            });
        if result.is_err() {
            // An infallible into_shared during a later TLS destructor can still
            // publish its domain safely; it is immediately queued for cleanup.
            exited.store(true, Ordering::Release);
            self.host_exits_pending.store(true, Ordering::Release);
            self.changed.notify_all();
        }
        result
    }

    pub(super) fn unregister_host_lifetime(self: &Arc<Self>, id: u64) {
        let _ = ATTACHMENTS.try_with(|attachments| {
            if let Ok(mut entries) = attachments.try_borrow_mut() {
                if let Some(index) = entries
                    .iter()
                    .position(|entry| entry.id == id && entry.gate.ptr_eq(&Arc::downgrade(self)))
                {
                    entries[index].armed = false;
                    entries.swap_remove(index);
                }
            }
        });
    }
}

impl Runtime {
    pub(super) fn retire_host_state(&mut self, id: u64) {
        self.thread_statics.remove(&id);
        self.type_init_waits.remove(&id);
        self.host_contexts.remove(&id);
        self.synchronization.thread_exited(id);
        self.wait_handles.thread_exited(id);
        self.thread_local_thread_exited(id);
        if let Some(info) = self.threading.threads.get_mut(&id) {
            info.status = ThreadStatus::Stopped;
            info.root = None;
        }
    }

    pub(crate) fn retire_exited_host_threads(&mut self) -> Result<()> {
        let gate = self.thread_gate.clone();
        if !gate.host_exits_pending.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let mut state = gate.lock();
        let mut retired = Vec::new();
        if let Err(error) = retired.try_reserve(state.host_lifetimes.len()) {
            gate.host_exits_pending.store(true, Ordering::Release);
            return Err(Error::ResourceLimit(error.to_string()));
        }
        for (&id, exited) in &state.host_lifetimes {
            if exited.load(Ordering::Acquire) {
                retired.push(id);
            }
        }
        for id in &retired {
            state.host_lifetimes.remove(id);
            state.host_ids.retain(|_, attached| attached != id);
            state.ready.retain(|ready| ready != id);
            state.roots.remove(id);
            state.blocked.remove(id);
        }
        drop(state);
        for &id in &retired {
            self.retire_host_state(id);
        }
        if !retired.is_empty() {
            self.thread_notify();
        }
        Ok(())
    }
}
