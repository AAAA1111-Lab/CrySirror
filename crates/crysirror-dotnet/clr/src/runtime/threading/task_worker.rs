//! Dedicated background runtime workers. LongRunning tasks and the single
//! timer coordinator do not consume ThreadPool callback slots. Managed IL
//! still uses the same domain gate.
use super::*;

impl Runtime {
    /// Execute host work without retaining the managed domain gate. The closure
    /// must not access guest storage; its inputs and outputs are owned native data.
    /// Roots and domain ownership are restored even when the closure unwinds.
    pub(in crate::runtime) fn run_host_io_unlocked<T>(
        &mut self,
        work: impl FnOnce() -> T,
    ) -> Result<T> {
        self.thread_status_check()?;
        self.sync_native_before_handoff()?;
        let gate = self.thread_gate.clone();
        {
            let mut state = gate.lock();
            state.roots.insert(self.thread_id, self.thread_roots());
            state.blocked.insert(self.thread_id);
            state.available = self.domain.take();
            state.owner = None;
            state.native_owner = None;
            gate.changed.notify_all();
        }
        let result = catch_unwind(AssertUnwindSafe(work));
        {
            let state = gate.lock();
            let (state, domain) = gate.acquire(state, self.thread_id);
            self.domain = Some(domain);
            drop(state);
        }
        let synchronized = self.sync_native_after_handoff();
        match result {
            Ok(value) => {
                synchronized?;
                self.thread_status_check()?;
                Ok(value)
            }
            Err(error) => {
                if let Err(sync_error) = synchronized {
                    self.poison_domain(format!(
                        "native storage synchronization failed while restoring panicked host IO: {sync_error}"
                    ));
                }
                std::panic::resume_unwind(error)
            }
        }
    }
    pub(crate) fn spawn_task_worker<F>(&mut self, roots: &[Value], work: F) -> Result<()>
    where
        F: FnOnce(&mut Runtime) -> Result<()> + Send + 'static,
    {
        self.spawn_background_runtime_worker(".NET Long Running Task", roots, work)
    }
    pub(crate) fn spawn_background_runtime_worker<F>(
        &mut self,
        name: &str,
        roots: &[Value],
        work: F,
    ) -> Result<()>
    where
        F: FnOnce(&mut Runtime) -> Result<()> + Send + 'static,
    {
        self.thread_status_check()?;
        crate::platform::require_native_threads()?;
        let mut objects = Vec::new();
        for value in roots {
            value.visit_object_refs(|object| objects.push(object));
        }
        objects.sort_by_key(|object| (object.heap_id, object.slot, object.generation));
        objects.dedup();
        let rooted = objects
            .into_iter()
            .map(|object| self.heap.root(object))
            .collect::<Result<Vec<_>>>()?;
        let id = self.thread_gate.allocate_id()?;
        let managed_name: Vec<u16> = name.encode_utf16().collect();
        // Publish this worker before returning to a caller that may immediately
        // wait on its Task. The new OS thread cannot acquire this domain until
        // that caller parks; registering only inside the callback therefore
        // makes has_thread_work incorrectly report an idle domain.
        self.thread_object(id, false, false)?;
        let info = self
            .threading
            .threads
            .get_mut(&id)
            .expect("new worker entry");
        info.background = true;
        info.name = Some(managed_name);
        let result = Self::native_worker(
            self.thread_gate.clone(),
            id,
            false,
            move |runtime| {
                let _roots = rooted;
                work(runtime)
            },
            Some(name.to_owned()),
            None,
        );
        if result.is_err() {
            // Failed creation must leave no running-thread claim or root.
            self.threading.threads.remove(&id);
        }
        result
    }
}

#[cfg(test)]
mod host_io_tests;
