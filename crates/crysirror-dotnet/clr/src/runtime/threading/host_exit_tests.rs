//! Native host attachment policy probes. These do not pretend that the Rust
//! SharedRuntime API is a CLR public API or add host observations to CLR counts.
use super::*;
use std::sync::mpsc;
const TYPE: &str = "HostExitFixtures.Cases";
fn runtime(stress: bool) -> (Runtime, usize) {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: stress,
        max_steps: Some(3_000_000),
        ..RuntimeConfig::default()
    });
    let a = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/HostExitFixture.dll"
        ))
        .unwrap();
    (vm, a)
}
fn call(vm: &mut Runtime, a: usize, name: &str, args: &[Value]) -> Option<Value> {
    vm.invoke_static(a, TYPE, name, args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}
fn populate(shared: &SharedRuntime, a: usize, tracked: bool) -> (u64, ObjectRef, RootedObject) {
    shared
        .with_runtime(|vm| {
            let payload = call(vm, a, "HostPopulate", &[Value::I32(i32::from(tracked))])
                .unwrap()
                .as_object()?;
            let thread = call(vm, a, "HostThread", &[]).unwrap().as_object()?;
            Ok((vm.thread_id, payload, vm.heap.root(thread)?))
        })
        .unwrap()
}

#[test]
fn native_exit_cleans_tls_ambient_context_and_thread_root_but_preserves_tracked_values() {
    for stress in [false, true] {
        for tracked in [false, true] {
            let (vm, a) = runtime(stress);
            let shared = vm.into_shared();
            let worker = shared.clone();
            let (ready, receive) = mpsc::channel();
            let (stop, wait) = mpsc::channel();
            let thread = thread::spawn(move || {
                let values = populate(&worker, a, tracked);
                drop(worker);
                ready.send(values).unwrap();
                wait.recv().unwrap();
            });
            let (id, payload, thread_root) = receive.recv_timeout(Duration::from_secs(2)).unwrap();
            shared
                .with_runtime(|vm| {
                    vm.collect_garbage()?;
                    assert!(vm.heap.is_live(payload));
                    Ok(())
                })
                .unwrap();
            stop.send(()).unwrap();
            thread.join().unwrap();
            shared
                .with_runtime(|vm| {
                    assert!(!vm.thread_statics.contains_key(&id));
                    assert!(!vm.host_contexts.contains_key(&id));
                    assert!(!vm.type_init_waits.contains_key(&id));
                    assert!(vm.threading.threads[&id].status == ThreadStatus::Stopped);
                    assert!(vm.threading.threads[&id].root.is_none());
                    let state = call(vm, a, "HostState", &[Value::Object(thread_root.object())])
                        .unwrap()
                        .as_i32()?;
                    assert_ne!(state & 16, 0);
                    vm.collect_garbage()?;
                    assert_eq!(vm.heap.is_live(payload), tracked);
                    assert_eq!(
                        call(vm, a, "HostTrackedCount", &[Value::I32(0)]),
                        Some(Value::I32(i32::from(tracked)))
                    );
                    call(vm, a, "HostDispose", &[]);
                    vm.collect_garbage()?;
                    assert!(!vm.heap.is_live(payload));
                    Ok(())
                })
                .unwrap();
            assert!(!shared
                .gate
                .lock()
                .host_ids
                .values()
                .any(|value| *value == id));
        }
    }
}

#[test]
fn native_tls_destructor_does_not_wait_for_a_locked_gate() {
    let (vm, a) = runtime(false);
    let shared = vm.into_shared();
    let worker = shared.clone();
    let (ready, receive) = mpsc::channel();
    let (stop, wait) = mpsc::channel();
    let thread = thread::spawn(move || {
        let values = populate(&worker, a, false);
        drop(worker);
        ready.send(values).unwrap();
        wait.recv().unwrap();
    });
    let (id, _, _) = receive.recv_timeout(Duration::from_secs(2)).unwrap();
    let state = shared.gate.lock();
    stop.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    // is_finished only reports completion of the thread's main function; TLS
    // destructors may still be running. Observe the destructor's own atomic
    // publications while the gate remains locked instead of racing that gap.
    while (!state.host_lifetimes[&id].load(Ordering::Acquire)
        || !shared.gate.host_exits_pending.load(Ordering::Acquire))
        && Instant::now() < deadline
    {
        thread::yield_now();
    }
    let completed = state.host_lifetimes[&id].load(Ordering::Acquire)
        && shared.gate.host_exits_pending.load(Ordering::Acquire);
    assert!(shared.gate.host_exits_pending.load(Ordering::Acquire));
    assert!(state.host_lifetimes[&id].load(Ordering::Acquire));
    drop(state);
    thread.join().unwrap();
    assert!(completed, "native TLS destructor blocked on the gate");
}

#[test]
fn an_already_owned_guard_retires_host_roots_before_its_next_gc_snapshot() {
    for stress in [false, true] {
        let (vm, a) = runtime(stress);
        let shared = vm.into_shared();
        let worker = shared.clone();
        let (ready, receive) = mpsc::channel();
        let (stop, wait) = mpsc::channel();
        let thread = thread::spawn(move || {
            let values = populate(&worker, a, false);
            drop(worker);
            ready.send(values).unwrap();
            wait.recv().unwrap();
        });
        let (id, payload, _) = receive.recv_timeout(Duration::from_secs(2)).unwrap();
        let mut guard = shared.lock().unwrap();
        stop.send(()).unwrap();
        thread.join().unwrap();
        assert!(guard.thread_statics.contains_key(&id));
        guard.collect_garbage().unwrap();
        assert!(!guard.thread_statics.contains_key(&id));
        assert!(!guard.heap.is_live(payload));
    }
}

#[test]
fn explicit_detach_then_reattach_gets_a_fresh_lifetime_and_natural_exit_cleans_it() {
    for stress in [false, true] {
        let (vm, a) = runtime(stress);
        let shared = vm.into_shared();
        let worker = shared.clone();
        let (ready, receive) = mpsc::channel();
        let (stop, wait) = mpsc::channel();
        let thread = thread::spawn(move || {
            let (old, old_value, _) = populate(&worker, a, false);
            worker.detach_current_thread().unwrap();
            let (new, new_value, _) = populate(&worker, a, false);
            assert_ne!(old, new);
            drop(worker);
            ready.send((old, old_value, new, new_value)).unwrap();
            wait.recv().unwrap();
        });
        let (old, old_value, new, new_value) =
            receive.recv_timeout(Duration::from_secs(2)).unwrap();
        shared
            .with_runtime(|vm| {
                vm.collect_garbage()?;
                assert!(!vm.heap.is_live(old_value) && vm.heap.is_live(new_value));
                assert!(!vm.thread_statics.contains_key(&old));
                Ok(())
            })
            .unwrap();
        stop.send(()).unwrap();
        thread.join().unwrap();
        shared
            .with_runtime(|vm| {
                vm.collect_garbage()?;
                assert!(!vm.heap.is_live(new_value));
                assert!(!vm.thread_statics.contains_key(&new));
                Ok(())
            })
            .unwrap();
    }
}

#[test]
fn native_exit_wakes_infinite_mutex_and_monitor_waits_without_another_host_pump() {
    for stress in [false, true] {
        for monitor in [false, true] {
            let (mut vm, a) = runtime(stress);
            let lock = call(&mut vm, a, "HostMutex", &[])
                .unwrap()
                .as_object()
                .unwrap();
            let _root = vm.heap.root(lock).unwrap();
            let shared = vm.into_shared();
            let owner = shared.clone();
            let (owned, ownership) = mpsc::channel();
            let (stop, wait) = mpsc::channel();
            let thread = thread::spawn(move || {
                owner
                    .with_runtime(|vm| {
                        call(
                            vm,
                            a,
                            if monitor {
                                "HostMonitorEnter"
                            } else {
                                "HostAcquire"
                            },
                            &[Value::Object(lock)],
                        );
                        Ok(())
                    })
                    .unwrap();
                drop(owner);
                owned.send(()).unwrap();
                wait.recv().unwrap();
            });
            ownership.recv_timeout(Duration::from_secs(2)).unwrap();
            let waiter = shared.clone();
            let (started, start) = mpsc::channel();
            let (done, finished) = mpsc::channel();
            let waiting = thread::spawn(move || {
                let result = waiter.with_runtime(|vm| {
                    started.send(vm.thread_id).unwrap();
                    vm.invoke_static(
                        a,
                        TYPE,
                        if monitor {
                            "HostMonitorAcquire"
                        } else {
                            "HostAbandoned"
                        },
                        &[Value::Object(lock)],
                    )
                });
                done.send(result).unwrap();
            });
            let id = start.recv_timeout(Duration::from_secs(2)).unwrap();
            let deadline = Instant::now() + Duration::from_secs(2);
            while !shared.gate.lock().blocked.contains(&id) && Instant::now() < deadline {
                thread::yield_now();
            }
            let blocked = shared.gate.lock().blocked.contains(&id);
            stop.send(()).unwrap();
            thread.join().unwrap();
            let result = finished.recv_timeout(Duration::from_secs(2));
            if result.is_err() {
                let mut state = shared.gate.lock();
                state.closing = true;
                shared.gate.changed.notify_all();
            }
            waiting.join().unwrap();
            assert!(blocked, "waiter never parked");
            assert_eq!(result.unwrap().unwrap(), Some(Value::I32(1)));
            if !monitor {
                shared
                    .with_runtime(|vm| {
                        assert_eq!(
                            call(vm, a, "HostAbandoned", &[Value::Object(lock)]),
                            Some(Value::I32(0))
                        );
                        Ok(())
                    })
                    .unwrap();
            }
        }
    }
}

#[test]
fn natural_exit_cleanup_remains_possible_after_close_and_does_not_consume_worker_error() {
    let (vm, a) = runtime(false);
    let shared = vm.into_shared();
    let worker = shared.clone();
    let (ready, receive) = mpsc::channel();
    let (stop, wait) = mpsc::channel();
    let thread = thread::spawn(move || {
        let values = populate(&worker, a, false);
        drop(worker);
        ready.send(values).unwrap();
        wait.recv().unwrap();
    });
    let (id, payload, _) = receive.recv_timeout(Duration::from_secs(2)).unwrap();
    shared
        .with_runtime(|vm| {
            vm.threading
                .host_failures
                .push_back(Error::Host("preserved host-exit error".into()));
            vm.poison_domain("host-exit close".into());
            Ok(())
        })
        .unwrap();
    stop.send(()).unwrap();
    thread.join().unwrap();
    let mut cleanup = shared.lock_context(false, true).unwrap();
    assert!(!cleanup.thread_statics.contains_key(&id));
    assert_eq!(
        cleanup.threading.host_failures.front(),
        Some(&Error::Host("preserved host-exit error".into()))
    );
    // Guest admission is closed, but exact cleanup can be checked without
    // consuming its public error or attempting to run any managed code.
    cleanup.heap.collect(&[]).unwrap();
    assert!(!cleanup.heap.is_live(payload));
}

#[test]
fn thread_local_exit_token_does_not_extend_a_destroyed_domain() {
    let weak = thread::spawn(|| {
        let shared = Runtime::new().into_shared();
        let weak = Arc::downgrade(&shared.gate);
        drop(shared);
        assert!(weak.upgrade().is_none());
        weak
    })
    .join()
    .unwrap();
    assert!(weak.upgrade().is_none());
}
