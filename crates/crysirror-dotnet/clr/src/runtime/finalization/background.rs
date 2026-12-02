//! Notification state deliberately independent of the managed domain. An idle
//! finalizer OS thread holds only this state and a `Weak<DomainGate>`.
use super::*;
use std::sync::{Condvar, Mutex};

#[derive(Default)]
struct SignalState {
    requested: bool,
    closed: bool,
    finished: bool,
}

#[derive(Default)]
pub(in crate::runtime) struct FinalizerSignal {
    state: Mutex<SignalState>,
    changed: Condvar,
}

impl FinalizerSignal {
    pub(in crate::runtime) fn request(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if !state.closed {
            state.requested = true;
            self.changed.notify_all();
        }
    }

    pub(in crate::runtime) fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.closed = true;
        self.changed.notify_all();
    }

    pub(in crate::runtime) fn wait(&self) -> bool {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        while !state.requested && !state.closed {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
        if state.closed {
            return false;
        }
        state.requested = false;
        true
    }

    pub(in crate::runtime) fn finish(&self) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.finished = true;
        state.closed = true;
        self.changed.notify_all();
    }

    #[cfg(test)]
    pub(in crate::runtime) fn wait_finished(&self, timeout: std::time::Duration) -> bool {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        self.changed
            .wait_timeout_while(state, timeout, |state| !state.finished)
            .unwrap_or_else(|error| error.into_inner())
            .0
            .finished
    }
}

pub(super) struct BackgroundFinalizer {
    pub(super) id: u64,
    pub(super) signal: Arc<FinalizerSignal>,
}

impl Drop for FinalizationState {
    fn drop(&mut self) {
        if let Some(background) = &self.background {
            // Never join here: this may be the worker's own final Gate release.
            background.signal.close();
        }
    }
}

impl Runtime {
    pub(super) fn prepare_background_finalizer(&mut self) -> Result<()> {
        if self.config.finalizer_mode == FinalizerMode::HostPump {
            if self.finalization.background.is_some() {
                return Err(Error::Unsupported(
                    "cannot change finalizer mode after the background worker starts".into(),
                ));
            }
            return Ok(());
        }
        self.thread_status_check()?;
        if self.finalization.background.is_none() {
            if self.finalization.running.is_some() {
                return Err(Error::Unsupported(
                    "cannot enable background finalization during a HostPump drain".into(),
                ));
            }
            let signal = Arc::new(FinalizerSignal::default());
            let id = self.start_background_finalizer(signal.clone())?;
            self.finalization.background = Some(BackgroundFinalizer { id, signal });
        }
        Ok(())
    }

    pub(super) fn request_background_finalization(&self) {
        if !self.finalization.pending.is_empty() {
            if let Some(background) = &self.finalization.background {
                background.signal.request();
            }
        }
    }

    pub(super) fn wait_for_background_finalizers(&mut self) -> Result<usize> {
        self.prepare_background_finalizer()?;
        let background = self
            .finalization
            .background
            .as_ref()
            .expect("background finalizer started");
        if background.id == self.thread_id {
            return Ok(0);
        }
        let completed = self.finalization.completed;
        loop {
            self.thread_status_check()?;
            if self.finalization.pending.is_empty() && self.finalization.running.is_none() {
                return Ok(self.finalization.completed.saturating_sub(completed));
            }
            self.request_background_finalization();
            // The same permit protects the queue and running flag. Parking
            // publishes caller roots and transfers that permit to the worker.
            self.thread_park(None)?;
        }
    }

    pub(in crate::runtime) fn finish_background_finalizer_batch(&mut self) {
        // Also restores the invariant after a contained Rust unwind.
        self.finalization.running = None;
        self.thread_notify();
    }

    pub(in crate::runtime) fn is_background_finalizer_thread(&self, id: u64) -> bool {
        self.finalization
            .background
            .as_ref()
            .is_some_and(|background| background.id == id)
    }

    pub(in crate::runtime) fn has_background_finalizer_work(&self) -> bool {
        self.finalization.background.is_some()
            && (!self.finalization.pending.is_empty() || self.finalization.running.is_some())
    }
}
