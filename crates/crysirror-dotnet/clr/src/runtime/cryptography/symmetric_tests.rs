use super::*;
fn hex(s: &str) -> Vec<u8> {
    s.as_bytes()
        .chunks_exact(2)
        .map(|p| {
            let d = |b: u8| if b <= b'9' { b - b'0' } else { b - b'A' + 10 };
            d(p[0]) * 16 + d(p[1])
        })
        .collect()
}
#[test]
fn aes_primitive_matches_48_independent_coreclr_vectors_in_both_directions() {
    const DATA: &str = include_str!(
        "../../../validation/dev27/aes-boundary-reference/Release-PrimitiveVectors.txt"
    );
    let mut count = 0;
    for line in DATA.lines() {
        let row: Vec<_> = line.split('\t').collect();
        assert_eq!(row.len(), 3);
        let key = hex(row[0]);
        let input: [u8; 16] = hex(row[1]).try_into().unwrap();
        let output: [u8; 16] = hex(row[2]).try_into().unwrap();
        let aes = aes::Aes::new(&key).unwrap();
        assert_eq!(aes.encrypt(input), output);
        assert_eq!(aes.decrypt(output), input);
        count += 1;
    }
    assert_eq!(count, 48);
}
#[test]
fn aes_empty_padding_and_destination_failure_match_independent_clr() {
    const GOLD: &str =
        include_str!("../../../validation/dev27/aes-boundary-reference/Release-Run.txt");
    for (assembly, bytes) in [
        (
            "Release",
            include_bytes!("../../../validation/dev27/aes-boundary-reference/ProbeRelease.dll")
                .as_slice(),
        ),
        (
            "Debug",
            include_bytes!("../../../validation/dev27/aes-boundary-reference/ProbeDebug.dll")
                .as_slice(),
        ),
    ] {
        for gc_stress in [false, true] {
            let mut vm = Runtime::with_config(RuntimeConfig {
                gc_stress,
                max_steps: Some(8_000_000),
                ..Default::default()
            });
            let a = vm.load_assembly(bytes).unwrap();
            let v = vm
                .invoke_static(a, "AesBoundaryDev27.Cases", "Run", &[])
                .unwrap()
                .unwrap();
            assert_eq!(
                vm.get_string(v.as_object().unwrap()).unwrap(),
                GOLD,
                "{assembly} gc={gc_stress}"
            );
        }
    }
}

#[test]
fn crypto_stream_rejects_impossible_transform_counts_without_rust_panics() {
    const GOLD: &str =
        include_str!("../../../validation/dev27/crypto-stream-boundary-reference/Release-Run.txt");
    for (assembly, bytes) in [
        (
            "Release",
            include_bytes!(
                "../../../validation/dev27/crypto-stream-boundary-reference/ProbeRelease.dll"
            )
            .as_slice(),
        ),
        (
            "Debug",
            include_bytes!(
                "../../../validation/dev27/crypto-stream-boundary-reference/ProbeDebug.dll"
            )
            .as_slice(),
        ),
    ] {
        for gc_stress in [false, true] {
            let mut vm = Runtime::with_config(RuntimeConfig {
                gc_stress,
                max_steps: Some(8_000_000),
                ..Default::default()
            });
            let a = vm.load_assembly(bytes).unwrap();
            let v = vm
                .invoke_static(a, "StreamBoundaryDev27.Cases", "Run", &[])
                .unwrap()
                .unwrap();
            assert_eq!(
                vm.get_string(v.as_object().unwrap()).unwrap(),
                GOLD,
                "{assembly} gc={gc_stress}"
            );
        }
    }
}
