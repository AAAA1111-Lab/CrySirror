// SPDX-License-Identifier: MPL-2.0
#![cfg(feature = "managed-runtime")]
use crysirror_dotnet::clr::{Runtime, RuntimeConfig, Value};

#[test]
fn game_domain_lock_and_typed_attribute_queries() {
    let mut vm = Runtime::with_game_config(RuntimeConfig::default());
    let id = vm
        .load_assembly(include_bytes!("fixtures/StartupQueries.dll.bytes"))
        .unwrap();
    for (method, expected) in [
        ("LockAndRelease", 1),
        ("ReadAttribute", 27),
        ("ResourceSegment", 1),
        ("ReadTypeShape", 1),
    ] {
        assert_eq!(
            vm.invoke_static(id, "StartupQueries", method, &[]).unwrap(),
            Some(Value::I32(expected))
        );
    }
}
