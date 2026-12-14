// SPDX-License-Identifier: MPL-2.0
#![cfg(feature = "managed-runtime")]

use crysirror_dotnet::clr::{Runtime, RuntimeConfig, Value};

#[test]
#[ignore = "PRIMITIVE_PARSE_DLL compiled from fixtures/primitive_parse.py output"]
fn parse_matrix_and_edges() {
    let image = std::fs::read(std::env::var_os("PRIMITIVE_PARSE_DLL").unwrap()).unwrap();
    for (name, mut vm) in [
        ("standalone", Runtime::new()),
        (
            "embedded",
            Runtime::with_game_config(RuntimeConfig::default()),
        ),
    ] {
        let id = vm.load_assembly(&image).unwrap();
        for method in ["Matrix", "Edges"] {
            eprintln!("{name} {method}");
            let result = vm.invoke_static(id, "PrimitiveParse", method, &[]).unwrap();
            assert_eq!(result, Some(Value::I32(0)), "{name} {method}");
        }
    }
}
