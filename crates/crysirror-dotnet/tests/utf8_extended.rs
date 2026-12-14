// SPDX-License-Identifier: MPL-2.0
#![cfg(feature = "managed-runtime")]
use crysirror_dotnet::clr::{Runtime, Value};

// Reference rows are emitted by the same DLL on CoreCLR with TZ=UTC.
#[test]
#[ignore = "UTF8_EXTENDED_DLL and UTF8_EXTENDED_REFERENCE generated with .NET 8"]
fn utf8_extended() {
    let image = std::fs::read(std::env::var_os("UTF8_EXTENDED_DLL").unwrap()).unwrap();
    let reference =
        std::fs::read_to_string(std::env::var_os("UTF8_EXTENDED_REFERENCE").unwrap()).unwrap();
    for (policy, mut vm) in [
        ("standalone", Runtime::new()),
        ("embedded", Runtime::with_game_config(Default::default())),
    ] {
        let id = vm.load_assembly(&image).unwrap();
        let mut counts = [[0; 6]; 2];
        let mut failures = 0;
        for line in reference.lines() {
            let mut it = line.split_ascii_whitespace();
            let op = it.next().unwrap();
            let k: usize = it.next().unwrap().parse().unwrap();
            let index: i32 = it.next().unwrap().parse().unwrap();
            let expected: i64 = it.next().unwrap().parse().unwrap();
            let result = vm
                .invoke_static(
                    id,
                    "Utf8Extended",
                    op,
                    &[Value::I32(k as i32), Value::I32(index)],
                )
                .unwrap_or_else(|e| panic!("{policy} {line}: {e}"));
            if result != Some(Value::I64(expected)) {
                if failures < 25 {
                    eprintln!("{policy} mismatch {line}, got {result:?}");
                }
                failures += 1;
            }
            counts[usize::from(op == "Parse")][k] += 1;
        }
        eprintln!("{policy} formatting and parsing per type {counts:?}");
        assert!(counts.iter().flatten().all(|&n| n > 0));
        assert_eq!(failures, 0);
    }
}
