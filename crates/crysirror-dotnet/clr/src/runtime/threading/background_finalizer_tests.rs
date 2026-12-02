//! Deterministic lifecycle probes for the Rust Background host profile.
use super::*;
use crate::runtime::finalization::FinalizerSignal;
use std::sync::mpsc;

const TYPE: &str = "BackgroundFinalizerFixtures.Cases";
fn runtime(stress: bool) -> (Runtime, usize) {
    let mut vm = Runtime::with_config(RuntimeConfig {
        gc_stress: stress,
        max_steps: Some(2_000_000),
        finalizer_mode: FinalizerMode::Background,
        ..RuntimeConfig::default()
    });
    let a = vm
        .load_assembly(include_bytes!(
            "../../../tests/fixtures/BackgroundFinalizerFixture.dll"
        ))
        .unwrap();
    (vm, a)
}
fn call(vm: &mut Runtime, a: usize, name: &str, args: &[Value]) -> Option<Value> {
    vm.invoke_static(a, TYPE, name, args)
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}
fn signal(vm: &Runtime) -> Arc<FinalizerSignal> {
    vm.thread_gate
        .lock()
        .finalizer_signal
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap()
}
fn wait_blocked(gate: &DomainGate, id: u64) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !gate.lock().blocked.contains(&id) && Instant::now() < deadline {
        thread::yield_now();
    }
    assert!(
        gate.lock().blocked.contains(&id),
        "context {id} did not park"
    );
}

#[test]
fn idle_finalizer_owns_only_signal_and_does_not_keep_gate_or_host_bindings_alive() {
    for stress in [false, true] {
        let (mut vm, a) = runtime(stress);
        let sentinel = Arc::new(());
        let weak_sentinel = Arc::downgrade(&sentinel);
        vm.bind(
            MethodKey::new(
                "BackgroundFinalizerFixtures.Bridge",
                "Entered",
                &["System.Int32"],
                true,
            ),
            move |_, _| {
                let _ = &sentinel;
                Ok(None)
            },
        );
        call(&mut vm, a, "HostNew", &[Value::I32(1)]);
        vm.collect_garbage().unwrap();
        vm.run_pending_finalizers().unwrap();
        let signal = signal(&vm);
        let weak_gate = Arc::downgrade(&vm.thread_gate);
        assert!(
            !vm.has_thread_work(),
            "idle finalizer made pending Task waits appear runnable"
        );
        vm.wait_for_foreground_threads().unwrap();
        let shared = vm.into_shared();
        drop(shared);
        assert!(
            signal.wait_finished(Duration::from_secs(5)),
            "idle finalizer did not exit after last owner was dropped"
        );
        assert!(
            weak_gate.upgrade().is_none(),
            "idle finalizer retained DomainGate"
        );
        assert!(
            weak_sentinel.upgrade().is_none(),
            "idle finalizer retained managed domain bindings"
        );
    }
}

#[test]
fn closing_a_pending_background_queue_never_runs_guest_il_from_drop() {
    for stress in [false, true] {
        let (mut vm, a) = runtime(stress);
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = calls.clone();
        vm.bind(
            MethodKey::new(
                "BackgroundFinalizerFixtures.Bridge",
                "Observe",
                &[
                    "System.Object",
                    "System.Int32",
                    "System.Int32",
                    "System.Int32",
                    "System.Int32",
                ],
                true,
            ),
            move |_, _| {
                seen.fetch_add(1, Ordering::SeqCst);
                Ok(None)
            },
        );
        call(&mut vm, a, "HostNew", &[Value::I32(1)]);
        vm.collect_garbage().unwrap();
        let signal = signal(&vm);
        let weak_gate = Arc::downgrade(&vm.thread_gate);
        drop(vm);
        assert!(signal.wait_finished(Duration::from_secs(5)));
        assert!(weak_gate.upgrade().is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }
}

#[test]
fn a_drain_waits_for_the_running_finalizer_and_parked_graph_survives_another_hosts_gc() {
    for stress in [false, true] {
        let (mut vm, a) = runtime(stress);
        call(&mut vm, a, "HostSetMode", &[Value::I32(5)]);
        let object = call(&mut vm, a, "HostNew", &[Value::I32(1)])
            .unwrap()
            .as_object()
            .unwrap();
        let root = vm.root(object).unwrap();
        let child = call(&mut vm, a, "HostChild", &[Value::Object(object)])
            .unwrap()
            .as_object()
            .unwrap();
        let (entered, entry) = mpsc::channel();
        vm.bind(
            MethodKey::new(
                "BackgroundFinalizerFixtures.Bridge",
                "Entered",
                &["System.Int32"],
                true,
            ),
            move |vm, _| {
                entered.send(vm.thread_id).unwrap();
                Ok(None)
            },
        );
        drop(root);
        vm.collect_garbage().unwrap();
        let shared = vm.into_shared();
        let finalizer_id = entry.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_blocked(&shared.gate, finalizer_id);
        shared
            .with_runtime(|vm| {
                assert_eq!(vm.pending_finalizer_count(), 0);
                vm.collect_garbage()?;
                assert!(vm.heap.is_live(object) && vm.heap.is_live(child));
                Ok(())
            })
            .unwrap();
        let drainer = shared.clone();
        let (started, start) = mpsc::channel();
        let (done, finish) = mpsc::channel();
        let waiter = thread::spawn(move || {
            let result = drainer.with_runtime(|vm| {
                started.send(vm.thread_id).unwrap();
                vm.run_pending_finalizers()
            });
            done.send(result).unwrap();
        });
        let waiter_id = start.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_blocked(&shared.gate, waiter_id);
        assert!(finish.try_recv().is_err());
        shared
            .with_runtime(|vm| {
                call(vm, a, "HostSignal", &[]);
                Ok(())
            })
            .unwrap();
        assert_eq!(
            finish
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap(),
            1
        );
        waiter.join().unwrap();
        shared
            .with_runtime(|vm| {
                vm.collect_garbage()?;
                assert!(!vm.heap.is_live(object) && !vm.heap.is_live(child));
                Ok(())
            })
            .unwrap();
    }
}

#[test]
fn last_owner_shutdown_wakes_a_finalizer_parked_in_a_managed_wait() {
    for stress in [false, true] {
        let (mut vm, a) = runtime(stress);
        call(&mut vm, a, "HostSetMode", &[Value::I32(5)]);
        let (entered, entry) = mpsc::channel();
        vm.bind(
            MethodKey::new(
                "BackgroundFinalizerFixtures.Bridge",
                "Entered",
                &["System.Int32"],
                true,
            ),
            move |vm, _| {
                entered.send(vm.thread_id).unwrap();
                Ok(None)
            },
        );
        call(&mut vm, a, "HostNew", &[Value::I32(1)]);
        vm.collect_garbage().unwrap();
        let signal = signal(&vm);
        let weak_gate = Arc::downgrade(&vm.thread_gate);
        let shared = vm.into_shared();
        let id = entry.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_blocked(&shared.gate, id);
        drop(shared);
        assert!(signal.wait_finished(Duration::from_secs(5)));
        assert!(weak_gate.upgrade().is_none());
    }
}

#[test]
fn closing_does_not_join_or_interrupt_a_blocked_native_finalizer_callback() {
    for stress in [false, true] {
        let (mut vm, a) = runtime(stress);
        let (entered, entry) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let released = Mutex::new(released);
        vm.bind(
            MethodKey::new(
                "BackgroundFinalizerFixtures.Bridge",
                "Observe",
                &[
                    "System.Object",
                    "System.Int32",
                    "System.Int32",
                    "System.Int32",
                    "System.Int32",
                ],
                true,
            ),
            move |_, _| {
                entered.send(()).unwrap();
                released
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(5))
                    .unwrap();
                Ok(None)
            },
        );
        call(&mut vm, a, "HostNew", &[Value::I32(1)]);
        vm.collect_garbage().unwrap();
        let signal = signal(&vm);
        let weak_gate = Arc::downgrade(&vm.thread_gate);
        let shared = vm.into_shared();
        entry.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(shared);
        assert!(
            !signal.wait_finished(Duration::from_millis(20)),
            "shutdown interrupted a native callback"
        );
        assert!(weak_gate.upgrade().is_some());
        release.send(()).unwrap();
        assert!(signal.wait_finished(Duration::from_secs(5)));
        assert!(weak_gate.upgrade().is_none());
    }
}

#[test]
fn the_finalizer_itself_can_drop_the_last_host_owner_without_waiting_for_itself() {
    for stress in [false, true] {
        let (mut vm, a) = runtime(stress);
        let owner = Arc::new(Mutex::new(None::<SharedRuntime>));
        let callback_owner = owner.clone();
        let (dropped, done) = mpsc::channel();
        vm.bind(
            MethodKey::new(
                "BackgroundFinalizerFixtures.Bridge",
                "Observe",
                &[
                    "System.Object",
                    "System.Int32",
                    "System.Int32",
                    "System.Int32",
                    "System.Int32",
                ],
                true,
            ),
            move |_, _| {
                drop(callback_owner.lock().unwrap().take());
                dropped.send(()).unwrap();
                Ok(None)
            },
        );
        call(&mut vm, a, "HostNew", &[Value::I32(1)]);
        vm.collect_garbage().unwrap();
        let signal = signal(&vm);
        let weak_gate = Arc::downgrade(&vm.thread_gate);
        // Assignment evaluates its right-hand side first. Lock the slot before
        // releasing the domain permit, so the finalizer cannot observe None
        // between into_shared publishing the domain and storing its owner.
        {
            let mut owner_slot = owner.lock().unwrap();
            *owner_slot = Some(vm.into_shared());
        }
        done.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(signal.wait_finished(Duration::from_secs(5)));
        assert!(weak_gate.upgrade().is_none());
        assert!(owner.lock().unwrap().is_none());
    }
}
