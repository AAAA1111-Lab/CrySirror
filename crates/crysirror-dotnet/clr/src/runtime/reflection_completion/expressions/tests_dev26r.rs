use super::*;
use evaluate::EvalError;

fn empty(vm: &mut Runtime) -> Value {
    vm.expr_node("System.Linq.Expressions.DefaultExpression", &[], DEFAULT,
        TypeHandle::builtin(1), Vec::new(), Vec::new()).unwrap()
}
fn protected(vm: &mut Runtime, body: Value, cleanup: Value) -> Value {
    let handlers = vm.expr_array("System.Linq.Expressions.CatchBlock", Vec::new()).unwrap();
    vm.expr_node("System.Linq.Expressions.TryExpression", &[], TRY,
        TypeHandle::builtin(1), vec![body, cleanup, Value::Null], vec![(K_HANDLERS, handlers)]).unwrap()
}

#[test]
fn dev26r_expression_exception_scopes_restore_after_work_and_depth_limits() {
    for depth_failure in [false, true] {
        let mut vm = Runtime::with_config(RuntimeConfig {
            max_frames: 12, max_steps: if depth_failure { None } else { Some(50) },
            gc_stress: true, ..RuntimeConfig::default()
        });
        let nothing = empty(&mut vm);
        let _nothing = vm.heap.root(nothing.as_object().unwrap()).unwrap();
        let node = if depth_failure {
            let mut node = nothing.clone();
            for _ in 0..30 { node = protected(&mut vm, node, nothing.clone()); }
            node
        } else {
            let infinite = vm.expr_node("System.Linq.Expressions.LoopExpression", &[], LOOP,
                TypeHandle::builtin(1), vec![nothing.clone()],
                vec![(K_LABEL, Value::Null), (K_CONTINUE, Value::Null)]).unwrap();
            protected(&mut vm, infinite, nothing.clone())
        };
        vm.transient_roots.clear();
        let result = vm.expr_eval(&node, &Value::Null, 0);
        assert!(matches!(result, Err(EvalError::Trap(Trap::Error(Error::ResourceLimit(_))))
            | Err(EvalError::Unwind { error: Trap::Error(Error::ResourceLimit(_)), .. })), "{result:?}");
        assert!(vm.interpreted_handlers.is_empty());
        assert!(vm.filter_boundaries.is_empty());
        assert!(vm.pending_exception.is_none());
        assert!(vm.transient_roots.is_empty());
        assert!(vm.thread_statics.values().all(HashMap::is_empty));
        vm.config.max_steps = None;
        assert!(vm.expr_eval(&nothing, &Value::Null, 0).is_ok());
    }
}

#[test]
fn dev26r_mixed_eh_public_invocations_leave_no_search_state() {
    let mut vm = Runtime::with_config(RuntimeConfig { gc_stress: true, ..RuntimeConfig::default() });
    let assembly = vm.load_assembly(include_bytes!("../../../../tests/fixtures/MixedEhDev26rFixture.dll")).unwrap();
    for method in ["CilToExpression", "ExpressionToEmit", "EmitToInterpreted", "FilterFailureEmitToCil", "ReplacedEmitToExpression"] {
        let result = vm.invoke_static(assembly, "MixedEhDev26rFixtures.Cases", method, &[]);
        assert!(result.is_ok(), "{method}: {result:?}");
        assert!(vm.frames.is_empty(), "{method}");
        assert!(vm.interpreted_handlers.is_empty(), "{method}");
        assert!(vm.filter_boundaries.is_empty(), "{method}");
        assert!(vm.pending_exception.is_none(), "{method}");
        assert!(vm.transient_roots.is_empty(), "{method}");
    }
}

#[test]
fn dev26r_lightcompiler_filter_frame_capacity_has_independent_padding_control() {
    // These two independent fixed-CLR probes differ only by a preceding array
    // expression which raises the interpreter's maximum frame stack capacity.
    // Both raw official-runtime observations and deterministic DLLs are retained.
    let probes: [(&[u8], &str, &str); 2] = [
        (include_bytes!("../../../../validation/dev26r/mixed-eh-development/lightcompiler-probe/Probe.dll"),
         "0=TQFC;1=TQFR;2=TQFC;3=TQFR;4=TQFC;5=TQFR;6=TQFC;7=TQFR;8=TQFC;9=TQFC;10=TQFC;11=TQFC;12=TQFC;13=TQFC;14=TQFC;15=TQFC;",
         include_str!("../../../../validation/dev26r/mixed-eh-development/lightcompiler-probe/observations.json")),
        (include_bytes!("../../../../validation/dev26r/mixed-eh-development/lightcompiler-padding-probe/Probe.dll"),
         "0=TQFC;1=TQFC;2=TQFC;3=TQFC;4=TQFC;5=TQFC;6=TQFC;7=TQFC;8=TQFC;9=TQFC;10=TQFC;11=TQFC;12=TQFC;13=TQFC;14=TQFC;15=TQFC;",
         include_str!("../../../../validation/dev26r/mixed-eh-development/lightcompiler-padding-probe/observations.json")),
    ];
    for stress in [false, true] {
        for (bytes, expected, reference) in probes {
            assert!(reference.contains(expected));
            let mut vm = Runtime::with_config(RuntimeConfig { gc_stress: stress, ..RuntimeConfig::default() });
            let assembly = vm.load_assembly(bytes).unwrap();
            let value = vm.invoke_static(assembly, "LightCompilerProbe.Cases", "Probe", &[]).unwrap().unwrap();
            assert_eq!(vm.get_string(value.as_object().unwrap()).unwrap(), expected);
            assert!(vm.interpreted_handlers.is_empty());
            assert!(vm.filter_boundaries.is_empty());
            assert!(vm.pending_exception.is_none());
        }
    }
}
