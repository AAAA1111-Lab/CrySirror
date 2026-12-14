// SPDX-License-Identifier: MPL-2.0
#![cfg(feature = "managed-runtime")]
use crysirror_dotnet::clr::{Runtime, RuntimeConfig, Value};

#[test]
#[ignore = "NET_PRIMITIVES_DLL compiled from fixtures/NetPrimitives.cs"]
fn address_values_do_not_require_socket_access() {
    let image = std::fs::read(std::env::var_os("NET_PRIMITIVES_DLL").unwrap()).unwrap();
    for (label, mut vm) in [
        ("standalone", Runtime::new()),
        (
            "embedded",
            Runtime::with_game_config(RuntimeConfig::default()),
        ),
    ] {
        let id = vm.load_assembly(&image).unwrap();
        for method in ["Addresses", "Endpoints", "Buffers", "Invalid", "Web"] {
            eprintln!("{label} {method}");
            let result = vm.invoke_static(id, "NetPrimitives", method, &[]).unwrap();
            assert_eq!(result, Some(Value::I32(0)), "{method}");
        }
    }
}

#[test]
#[ignore = "requires MONO_NET_DIR containing the BCL and MONO_NET_DLL compiled from NetMono.cs"]
fn mono_network_values_with_selected_system() {
    let dir = std::path::PathBuf::from(std::env::var_os("MONO_NET_DIR").unwrap());
    let mut vm = Runtime::with_game_config(RuntimeConfig::default());
    for library in [
        "mscorlib.dll",
        "System.Core.dll",
        "System.dll",
        "System.Xml.dll",
    ] {
        let id = vm
            .load_assembly(&std::fs::read(dir.join(library)).unwrap())
            .unwrap();
        if matches!(library, "System.dll" | "System.Xml.dll") {
            vm.select_managed_framework_assembly(id).unwrap();
        }
    }
    let id = vm
        .load_assembly(&std::fs::read(std::env::var_os("MONO_NET_DLL").unwrap()).unwrap())
        .unwrap();
    for method in ["Addresses", "Endpoints", "Web"] {
        eprintln!("Mono {method}");
        assert_eq!(
            vm.invoke_static(id, "NetMono", method, &[]).unwrap(),
            Some(Value::I32(0)),
            "{method}"
        );
    }
}
