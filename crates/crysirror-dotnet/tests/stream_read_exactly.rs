// SPDX-License-Identifier: MPL-2.0
#![cfg(feature = "managed-runtime")]

use crysirror_dotnet::clr::{Runtime, RuntimeConfig, Value};

#[test]
#[ignore = "requires STREAM_READ_EXACTLY_DLL built from fixtures/StreamReadExactly.cs for .NET 8"]
fn exact_reads_and_packed_stream_buffers_agree_with_net8() {
    let path = std::env::var_os("STREAM_READ_EXACTLY_DLL").unwrap();
    let image = std::fs::read(path).unwrap();
    for mut vm in [
        Runtime::new(),
        Runtime::with_game_config(RuntimeConfig::default()),
    ] {
        let id = vm.load_assembly(&image).unwrap();
        let result = vm
            .invoke_static(id, "StreamReadExactly", "Memory", &[])
            .unwrap();
        assert_eq!(result, Some(Value::I32(0)));
    }
    // This path exercises actual FileStream reads in the standalone policy.
    // Embedded hosts continue to own their storage capability.
    let mut vm = Runtime::new();
    let id = vm.load_assembly(&image).unwrap();
    let path = std::env::temp_dir().join(format!(
        "crys-span-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&path).unwrap();
    let file = path.join("data");
    let argument = Value::Object(vm.string(file.to_str().unwrap()).unwrap());
    let result = vm.invoke_static(id, "StreamReadExactly", "FileTransfers", &[argument]);
    drop(vm);
    let saved = std::fs::read(&file);
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_dir(path);
    assert_eq!(result.unwrap(), Some(Value::I32(0)));
    assert_eq!(saved.unwrap(), [3, 0, 253, 17]);
}
