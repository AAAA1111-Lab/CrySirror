// SPDX-License-Identifier: MPL-2.0
#![cfg(feature = "managed-runtime")]
use crysirror_dotnet::clr::{Runtime, Value};

#[test]
#[ignore = "CIVIL_DLL and CIVIL_REFERENCE from the same .NET 8 harness"]
fn civil_time() {
    let image = std::fs::read(std::env::var_os("CIVIL_DLL").unwrap()).unwrap();
    let reference = std::fs::read_to_string(std::env::var_os("CIVIL_REFERENCE").unwrap()).unwrap();
    for (policy, mut vm) in [
        ("standalone", Runtime::new()),
        ("embedded", Runtime::with_game_config(Default::default())),
    ] {
        let id = vm.load_assembly(&image).unwrap();
        let mut failures = std::collections::BTreeSet::new();
        let mut count = 0;
        for line in reference.lines() {
            let mut it = line.split_ascii_whitespace();
            let op: i32 = it.next().unwrap().parse().unwrap();
            let i: i32 = it.next().unwrap().parse().unwrap();
            let expected: i64 = it.next().unwrap().parse().unwrap();
            assert_eq!((op, i), (count / 10, count % 10));
            let got = vm.invoke_static(id, "CivilTime", "Probe", &[Value::I32(op), Value::I32(i)]);
            if !matches!(&got,Ok(Some(Value::I64(n))) if *n==expected) && failures.insert(op) {
                eprintln!("{policy} expected {line}, got {got:?}");
            }
            count += 1;
        }
        eprintln!("{policy} {count} cases, failed groups {failures:?}");
        assert_eq!(count, 1350);
        assert!(failures.is_empty());
    }
}
