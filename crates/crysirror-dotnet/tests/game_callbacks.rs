// SPDX-License-Identifier: MPL-2.0
#![cfg(feature = "managed-runtime")]
use crysirror_dotnet::clr::{Runtime, Value};
use std::sync::Arc;

#[test]
#[ignore = "GAME_CALLBACK_DLL and GAME_CALLBACK_REFERENCE from .NET 8"]
fn game_callbacks() {
    let image = std::fs::read(std::env::var_os("GAME_CALLBACK_DLL").unwrap()).unwrap();
    let expected =
        std::fs::read_to_string(std::env::var_os("GAME_CALLBACK_REFERENCE").unwrap()).unwrap();
    assert_eq!(expected.lines().count(), 4);
    let mut first = None;
    for _ in 0..2 {
        let mut vm = Runtime::with_game_config(Default::default());
        let id = vm.load_assembly(&image).unwrap();
        for (i, line) in expected.lines().enumerate() {
            let mut it = line.split_ascii_whitespace();
            for name in ["RoundTrip", "Nulls", "Multicast", "Generic"] {
                let value = it.next().unwrap().parse::<i32>().unwrap();
                let actual = vm
                    .invoke_static(id, "GameCallbacks", name, &[Value::I32(i as i32)])
                    .unwrap();
                assert_eq!(actual, Some(Value::I32(value)), "{name} {i}");
            }
        }
        let ty = vm.find_type(id, "Map").unwrap();
        let handle = vm
            .register_game_callback(
                &ty,
                Arc::new(|_, args| Ok(Some(Value::I32(args[0].as_i32()? + 100)))),
            )
            .unwrap();
        // The registry must not leak arbitrary guest delegates. An explicit
        // consumer root keeps one alive, then stops doing so when detached.
        let weak = vm
            .invoke_static(id, "GameCallbacks", "Temporary", &[])
            .unwrap()
            .unwrap()
            .as_native_int()
            .unwrap();
        let root = vm.root(vm.game_callback(weak, &ty).unwrap()).unwrap();
        vm.collect_garbage().unwrap();
        assert_eq!(vm.game_callback(weak, &ty).unwrap(), root.object());
        drop(root);
        vm.collect_garbage().unwrap();
        assert!(vm.game_callback(weak, &ty).is_err());
        assert!(vm.game_callback(handle, &ty).is_ok());
        assert_eq!(
            vm.invoke_static(id, "GameCallbacks", "RoundTrip", &[Value::I32(3)])
                .unwrap(),
            Some(Value::I32(21))
        );
        if let Some(foreign) = first {
            assert_ne!(foreign, handle);
            assert!(vm.game_callback(foreign, &ty).is_err());
            assert!(
                vm.invoke_static(
                    id,
                    "GameCallbacks",
                    "InvokeHost",
                    &[Value::NativeInt(foreign), Value::I32(42)]
                )
                .is_err()
            );
        }
        first = Some(handle);
        let ptr = Value::NativeInt(handle);
        assert_eq!(
            vm.invoke_static(
                id,
                "GameCallbacks",
                "InvokeHost",
                &[ptr.clone(), Value::I32(42)]
            )
            .unwrap(),
            Some(Value::I32(142))
        );
        assert_eq!(
            vm.invoke_static(id, "GameCallbacks", "RejectType", &[ptr])
                .unwrap(),
            Some(Value::I32(8))
        );
    }
}
