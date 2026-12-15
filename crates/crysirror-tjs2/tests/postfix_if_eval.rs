// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. A copy is available at https://mozilla.org/MPL/2.0/.
use crysirror_tjs2::{
    compile_source_to_bytecode,
    runtime::{Runtime, Variant},
};

fn run(source: &str) -> Variant {
    let file = compile_source_to_bytecode("postfix-if-eval.tjs", source).unwrap();
    Runtime::new().execute_file(&file).unwrap()
}

#[test]
fn discarded_postfix_if_eval_runs_statement_mode() {
    let result = run(r#"
        var hit = 0;
        "if (true) hit = 6;"! if true;
        "if (true) hit = 99;"! if false;
        return hit;
    "#);
    assert!(matches!(result, Variant::Integer(6)), "{result:?}");
}

#[test]
fn expression_postfix_eval_keeps_expression_result() {
    let result = run(r#"
        var v = "20 + 22"!;
        return v;
    "#);
    assert!(matches!(result, Variant::Integer(42)), "{result:?}");
}
