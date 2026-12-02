use super::*;

// This is an embedding lifecycle regression, not a CoreCLR equivalence case:
// unity-clr delivers an unhandled guest-thread error to its embedding owner.
// CoreCLR would terminate its process for that unhandled thread exception.
#[test]
fn barrier_host_abort_keeps_the_post_phase_waiter_snapshot_rooted() {
    for stress in [false, true] {
        let mut runtime = Runtime::with_config(RuntimeConfig {
            gc_stress: stress,
            max_steps: Some(250_000),
            ..RuntimeConfig::default()
        });
        let assembly = runtime
            .load_assembly(include_bytes!(
                "../../../validation/dev10/sync-cross-review-host-gc.dll"
            ))
            .unwrap();
        assert_eq!(
            runtime.invoke_static(assembly, "SyncCrossReview", "Setup", &[]),
            Ok(None)
        );
        // The other participant commits the phase, then its post-phase action
        // starts a failing worker and parks until this host releases it. The
        // host's RESERVED waiter is detached by the host-error cleanup path.
        let expected = runtime
            .invoke_static(assembly, "SyncCrossReview", "Wait", &[])
            .expect_err("the injected worker failure must reach the host");
        assert!(
            matches!(expected, Error::Host(ref message) if message.contains("sync-cross-review-expected-worker-error")),
            "unexpected initial error: {expected:?}, GC stress={stress}"
        );
        runtime.collect_garbage().unwrap();
        assert_eq!(
            runtime.invoke_static(assembly, "SyncCrossReview", "Release", &[]),
            Ok(None)
        );
        // Previously this returned a second, unrelated InvalidHandle: the
        // phase action resumed with a native snapshot of a collected waiter.
        assert_eq!(
            runtime.invoke_static(assembly, "SyncCrossReview", "Observe", &[]),
            Ok(Some(Value::I32(1))),
            "phase completion must survive the detached waiter, GC stress={stress}"
        );
        runtime.collect_garbage().unwrap();
        assert_eq!(
            runtime.invoke_static(assembly, "SyncCrossReview", "Observe", &[]),
            Ok(Some(Value::I32(1)))
        );
    }
}
