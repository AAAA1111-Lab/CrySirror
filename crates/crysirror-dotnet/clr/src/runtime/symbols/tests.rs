use super::*;

#[cfg(not(feature = "single-threaded"))]
#[test]
fn diagnostic_scopes_survive_overlapping_host_contexts_and_clear_after_last_exit() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    let mut runtime = Runtime::new();
    let assembly = runtime
        .load_assembly(include_bytes!("../../../tests/fixtures/EdgeCases.dll"))
        .unwrap();
    let entries = Arc::new(AtomicUsize::new(0));
    let stage = Arc::new(AtomicUsize::new(0));
    let callback_entries = entries.clone();
    let callback_stage = stage.clone();
    runtime.bind(
        MethodKey::new("Fixtures.EdgeHost", "Collect", &[], true),
        move |vm, _| {
            let entry = callback_entries.fetch_add(1, Ordering::SeqCst);
            let deadline = Instant::now() + Duration::from_secs(10);
            match entry {
                0 => {
                    callback_stage.store(1, Ordering::SeqCst);
                    while callback_stage.load(Ordering::SeqCst) < 2 {
                        if Instant::now() > deadline {
                            return Err(Error::Host(
                                "second diagnostic context did not enter".into(),
                            ));
                        }
                        vm.thread_park(Some(Duration::from_millis(1)))?;
                    }
                    Err(managed("System.InvalidOperationException", "scope-first"))
                }
                1 => {
                    callback_stage.store(2, Ordering::SeqCst);
                    while callback_stage.load(Ordering::SeqCst) < 3 {
                        if Instant::now() > deadline {
                            return Err(Error::Host(
                                "first diagnostic context did not complete".into(),
                            ));
                        }
                        vm.thread_park(Some(Duration::from_millis(1)))?;
                    }
                    Err(managed("System.InvalidOperationException", "scope-last"))
                }
                _ => Err(managed(
                    "System.InvalidOperationException",
                    "ordinary-after-scopes",
                )),
            }
        },
    );
    let shared = runtime.into_shared();
    let mut workers = Vec::new();
    for _ in 0..2 {
        let shared = shared.clone();
        let stage = stage.clone();
        workers.push(std::thread::spawn(move || {
            let mut runtime = shared.lock().unwrap();
            let error = runtime
                .invoke_static_diagnostic(
                    assembly,
                    "Fixtures.EdgeCases",
                    "ValueStackRootDuringHostGC",
                    &[],
                    false,
                )
                .unwrap_err();
            if matches!(&error.error, Error::Managed { message, .. } if message == "scope-first") {
                stage.store(3, Ordering::SeqCst);
            }
            error
        }));
    }
    let mut observed = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect::<Vec<_>>();
    observed.sort_by_key(|error| {
        error
            .managed_chain
            .first()
            .map(|record| record.message.clone())
    });
    assert_eq!(observed.len(), 2);
    for (error, message) in observed.iter().zip(["scope-first", "scope-last"]) {
        assert!(!error.chain_truncated);
        assert_eq!(error.managed_chain.len(), 1, "{error:?}");
        let exception = &error.managed_chain[0];
        assert_eq!(exception.message, message);
        assert!(!exception.frames.is_empty(), "{exception:?}");
        assert!(!exception.frames_truncated, "{exception:?}");
        assert!(exception
            .frames
            .iter()
            .any(|frame| frame.method_name == "ValueStackRootDuringHostGC"));
    }
    shared
        .with_runtime(|runtime| {
            assert!(runtime.symbols.exception_frames.is_empty());
            assert!(
                matches!(runtime.invoke_static(assembly, "Fixtures.EdgeCases",
            "ValueStackRootDuringHostGC", &[]), Err(Error::Managed { message, .. })
            if message == "ordinary-after-scopes")
            );
            assert!(
                runtime.symbols.exception_frames.is_empty(),
                "ordinary calls retained diagnostic frame caches"
            );
            Ok(())
        })
        .unwrap();
}
