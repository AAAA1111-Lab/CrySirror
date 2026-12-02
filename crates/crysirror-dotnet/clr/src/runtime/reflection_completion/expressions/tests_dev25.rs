use super::*;
use evaluate::EvalError;

#[test]
fn expression_loop_and_nested_graph_respect_work_and_callback_depth_limits() {
    let mut vm = Runtime::with_config(RuntimeConfig {
        max_steps: Some(40),
        max_frames: 12,
        gc_stress: true,
        ..RuntimeConfig::default()
    });
    let empty = vm
        .expr_node(
            "System.Linq.Expressions.DefaultExpression",
            &[],
            DEFAULT,
            TypeHandle::builtin(1),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    let infinite = vm
        .expr_node(
            "System.Linq.Expressions.LoopExpression",
            &[],
            LOOP,
            TypeHandle::builtin(1),
            vec![empty.clone()],
            vec![(K_LABEL, Value::Null), (K_CONTINUE, Value::Null)],
        )
        .unwrap();
    vm.transient_roots.clear();
    assert!(matches!(
        vm.expr_eval(&infinite, &Value::Null, 0),
        Err(EvalError::Trap(Trap::Error(Error::ResourceLimit(_))))
    ));
    assert!(vm.transient_roots.is_empty());
    assert!(vm.thread_statics.values().all(HashMap::is_empty));
    vm.config.gc_stress = false;
    vm.config.max_steps = None;
    let mut node = vm
        .expr_node(
            "System.Linq.Expressions.DefaultExpression",
            &[],
            DEFAULT,
            TypeHandle::builtin(1),
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
    for _ in 0..40 {
        let parameters = vm.expr_array(PARAM, Vec::new()).unwrap();
        node = vm
            .expr_node(
                "System.Linq.Expressions.BlockExpression",
                &[],
                BLOCK,
                TypeHandle::builtin(1),
                vec![node],
                vec![(K_PARAMETERS, parameters)],
            )
            .unwrap();
    }
    vm.transient_roots.clear();
    assert!(matches!(
        vm.expr_eval(&node, &Value::Null, 0),
        Err(EvalError::Trap(Trap::Error(Error::ResourceLimit(_))))
    ));
    assert!(vm.transient_roots.is_empty());
    assert!(vm.thread_statics.values().all(HashMap::is_empty));
}

#[test]
fn private_expression_entry_cannot_be_forged_as_a_guest_generic_method() {
    let mut vm = Runtime::new();
    let owner = vm.builtin_type(INTERNAL);
    let e = ExternalMethod {
        owner,
        name: "Invoke".into(),
        assembly: usize::MAX,
        method_token: Some(DELEGATE_TOKEN),
        method_args: vec![TypeHandle::builtin(8)],
        signature: MethodSig {
            has_this: true,
            explicit_this: false,
            calling_convention: 0,
            sentinel: None,
            generic_arity: 1,
            params: Vec::new(),
            return_type: TypeSig::MVar(0),
        },
    };
    let before = vm.heap.stats();
    let result = vm.expression_call(&e, &[Value::Null]).unwrap();
    assert!(
        matches!(result, Err(Trap::Error(Error::Unsupported(_)))),
        "{result:?}"
    );
    assert_eq!(vm.heap.stats(), before);
    assert!(vm.transient_roots.is_empty());
}
