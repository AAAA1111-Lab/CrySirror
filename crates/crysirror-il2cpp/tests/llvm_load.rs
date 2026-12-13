// SPDX-License-Identifier: MPL-2.0
#![cfg(all(feature = "runtime", target_os = "macos", target_arch = "aarch64"))]
use std::time::{Duration, Instant};
use unity_clr::{Runtime, Value};

#[test]
#[ignore = "requires system clang and a fresh private CRYSIRROR_CLR_LLVM_CACHE"]
fn cold_definitions_do_not_starve_hot_arithmetic() {
    let mut vm = Runtime::with_game_config(Default::default());
    vm.llvm_image(b"throughput", b"synthetic");
    let cold = if std::env::var_os("LLVM_LOAD_PREFIX").is_some() {
        0
    } else {
        192
    };
    let mut hot = Vec::new();
    for index in 0..cold + 32 {
        let mut body = vec![2, 0x20];
        body.extend((index as i32 + 1).to_le_bytes());
        body.extend([0x58, 3, 0x61, 0x2a]);
        let h = vm.define_scalar_il(2, true, 2, body).unwrap();
        vm.llvm_origin(&h, "Load.dll", 0x06000001 + index, 0x1000 + index * 16);
        if index < cold {
            assert_eq!(
                vm.invoke(h, &[Value::I32(0), Value::I32(0)]).unwrap(),
                Some(Value::I32(index as i32 + 1))
            );
        } else {
            hot.push((h, index as i32 + 1));
        }
    }
    let start = Instant::now();
    let mut samples = vec![];
    let mut ready = None;
    for frame in 0i32..4000 {
        let tick = Instant::now();
        for i in 0..32 {
            let x: i32 = (frame * 32 + i).wrapping_mul(130019);
            for (h, n) in &hot {
                assert_eq!(
                    vm.invoke(h.clone(), &[Value::I32(x), Value::I32(!x)])
                        .unwrap(),
                    Some(Value::I32(x.wrapping_add(*n) ^ !x))
                );
            }
        }
        samples.push(tick.elapsed());
        let (build, hit, _, _, reject) = vm.llvm_stats().unwrap();
        assert_eq!(reject, 0);
        if build + hit == 32 && ready.is_none() {
            ready = Some((frame, start.elapsed()));
        }
        if ready.is_some_and(|(f, _)| frame > f + 300) || start.elapsed() > Duration::from_secs(3) {
            break;
        }
    }
    if let Some((at, _)) = ready {
        let mut steady = samples[at as usize + 1..].to_vec();
        steady.sort();
        let n = steady.len();
        if n > 0 {
            eprintln!(
                "steady batches={n} p50={:?} p95={:?} p99={:?} max={:?}",
                steady[n / 2],
                steady[n * 95 / 100],
                steady[n * 99 / 100],
                steady[n - 1]
            );
        }
    }
    samples.sort();
    let n = samples.len();
    let stats = vm.llvm_stats().unwrap();
    eprintln!(
        "prefix={cold} ready={ready:?} stats={stats:?} batches={n} p50={:?} p95={:?} p99={:?} max={:?}",
        samples[n / 2],
        samples[n * 95 / 100],
        samples[n * 99 / 100],
        samples[n - 1]
    );
    assert_eq!(stats.0 + stats.1, 32);
    assert!(stats.3 > 100_000);
}

#[test]
#[ignore = "requires system clang and a private CRYSIRROR_CLR_LLVM_CACHE"]
fn locals_keep_the_values_loaded_before_overwrite() {
    let mut vm = Runtime::with_game_config(Default::default());
    vm.llvm_image(b"locals", b"synthetic");
    // x + initialized L3 -> L4; push L4; overwrite L4 with y;
    // subtract the new L4 from the saved value.
    let h = vm
        .define_scalar_il_with_locals(
            2,
            true,
            2,
            5,
            vec![
                2, 0x11, 3, 0x58, 0x13, 4, 0x11, 4, 3, 0x13, 4, 0x11, 4, 0x59, 0x2a,
            ],
        )
        .unwrap();
    vm.llvm_origin(&h, "Load.dll", 0x060001ab, 0x5380);
    let start = Instant::now();
    let mut i = 0i32;
    while vm.llvm_stats().unwrap().3 < 4096 {
        let x = i.wrapping_mul(138561);
        let y = !x;
        assert_eq!(
            vm.invoke(h.clone(), &[Value::I32(x), Value::I32(y)])
                .unwrap(),
            Some(Value::I32(x.wrapping_sub(y)))
        );
        assert_eq!(vm.steps_executed(), 10);
        i += 1;
        if i % 1024 == 0 {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        }
    }
}
