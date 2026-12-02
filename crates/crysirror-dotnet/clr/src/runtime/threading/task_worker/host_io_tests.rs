use super::*;
#[test]
fn host_io_unlocked_reacquires_domain_after_panic() {
    let mut vm = Runtime::new();
    let result = catch_unwind(AssertUnwindSafe(|| {
        vm.run_host_io_unlocked(|| panic!("host IO test unwind"))
    }));
    assert!(result.is_err());
    assert!(vm.domain.is_some());
    assert_eq!(vm.thread_gate.lock().owner, Some(vm.thread_id));
    let object = vm.string("domain restored").unwrap();
    assert!(vm.heap.is_live(object));
}
#[cfg(not(feature = "single-threaded"))]
#[test]
fn host_io_pending_releases_gate_and_publishes_guest_roots() {
    use std::sync::mpsc;
    let mut vm = Runtime::new();
    let object = vm.string("held by parked managed frame").unwrap();
    vm.transient_roots.push(Value::Object(object));
    let (done, wait) = mpsc::channel();
    vm.spawn_background_runtime_worker("host IO root observer", &[], move |other| {
        other.collect_garbage()?;
        let live = other.heap.is_live(object);
        done.send(live).unwrap();
        Ok(())
    })
    .unwrap();
    let live = vm
        .run_host_io_unlocked(|| wait.recv_timeout(Duration::from_secs(5)))
        .unwrap()
        .unwrap();
    assert!(live);
    assert!(vm.domain.is_some());
    assert!(vm.heap.is_live(object));
    vm.transient_roots.clear();
    vm.collect_garbage().unwrap();
    assert!(!vm.heap.is_live(object));
}
#[cfg(not(feature = "single-threaded"))]
#[test]
fn host_io_dedicated_pending_worker_does_not_consume_sole_pool_slot() {
    use std::sync::mpsc;
    let mut vm = Runtime::new();
    vm.threading.pool_limits.max_worker = 1;
    let (release, blocked) = mpsc::channel();
    let (finished, done) = mpsc::channel();
    vm.spawn_background_runtime_worker("pending native IO", &[], move |worker| {
        worker
            .run_host_io_unlocked(|| blocked.recv_timeout(Duration::from_secs(5)))
            .unwrap()
            .unwrap();
        finished.send(()).unwrap();
        Ok(())
    })
    .unwrap();
    vm.queue_thread_pool(&[], move |pool| {
        assert!(pool.is_thread_pool_thread());
        release.send(()).unwrap();
        Ok(())
    })
    .unwrap();
    vm.run_host_io_unlocked(|| done.recv_timeout(Duration::from_secs(5)))
        .unwrap()
        .unwrap();
    assert_eq!(vm.threading.pool_workers, 1);
}
